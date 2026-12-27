//! Safe filesystem normalization, symlink/reparse point checks, dual-target pre-validation,
//! managed directory scanning, and scoped pruning helpers for `xtask` (`design.md` §2.3.5).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::{MANAGED_SUBDIRS, XtaskError};

/// Classified on-disk entry encountered while scanning managed output subdirectories.
pub(crate) enum DiskEntry {
    /// Regular file with its raw on-disk byte contents.
    File(Vec<u8>),
    /// Directory, symbolic link, Windows reparse point, or other non-regular entry.
    NonFile,
}

/// Classification of the target file path during `check_rust_protocol_abi`.
pub(crate) enum RustAbiDiskState {
    /// Target file does not exist inside a verified non-symlink parent directory.
    Missing,
    /// Target exists as a non-symlink regular file with the returned raw byte contents.
    RegularFile(Vec<u8>),
    /// Target exists as a non-symlink directory or other non-regular filesystem entry.
    NonRegularFile,
}

/// Strips trailing path separators and trailing `.` components from non-root paths
/// (including Windows verbatim `\\?\...\.` paths) so `symlink_metadata` inspects the
/// target entry itself instead of dereferencing a trailing link or junction.
pub(crate) fn normalize_path_for_lstat(path: &Path) -> PathBuf {
    let mut components: Vec<Component<'_>> = path.components().collect();
    while components.len() > 1 && matches!(components.last(), Some(Component::CurDir)) {
        components.pop();
    }
    components.into_iter().collect()
}

/// Returns `true` on Windows if `metadata` has `FILE_ATTRIBUTE_REPARSE_POINT` (`0x0400`),
/// covering NTFS junctions, mount points, and symbolic links (`CODE-005`, `CODE-006`).
#[cfg(windows)]
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

/// Returns `false` on non-Windows targets where reparse attributes do not exist.
#[cfg(not(windows))]
fn is_reparse_point(_metadata: &fs::Metadata) -> bool {
    false
}

/// Returns `true` if `metadata` represents a symbolic link or (on Windows) a reparse point.
pub(crate) fn is_symlink_or_reparse(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink() || is_reparse_point(metadata)
}

/// Verifies `path`, when present, is a non-symlink/non-reparse real directory.
fn validate_optional_real_directory(path: &Path) -> Result<(), XtaskError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_symlink_or_reparse(&metadata) => Err(XtaskError::SymlinkRejected {
            path: path.to_path_buf(),
        }),
        Ok(metadata) if !metadata.is_dir() => Err(XtaskError::Io {
            path: path.to_path_buf(),
            source: io::Error::new(
                io::ErrorKind::InvalidInput,
                "managed output path exists and is not a directory",
            ),
        }),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(XtaskError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Pre-validates `<out_dir>` and every managed subdirectory (`schemas/`, `ts/`) before writing
/// or pruning so symlink, junction, or regular-file conflicts abort with zero side effects.
pub(crate) fn validate_out_dir_for_write(out_dir: &Path) -> Result<PathBuf, XtaskError> {
    let normalized_out_dir = normalize_path_for_lstat(out_dir);
    validate_optional_real_directory(&normalized_out_dir)?;

    // Reject if the deepest already-existing ancestor is a non-directory file so `create_dir_all`
    // cannot fail mid-operation after a sibling target was already validated.
    for ancestor in normalized_out_dir.ancestors().skip(1) {
        if ancestor.as_os_str().is_empty() {
            break;
        }
        match fs::metadata(ancestor) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err(XtaskError::Io {
                    path: ancestor.to_path_buf(),
                    source: io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "ancestor of output directory is not a directory",
                    ),
                });
            }
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => {
                return Err(XtaskError::Io {
                    path: ancestor.to_path_buf(),
                    source,
                });
            }
        }
    }

    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        validate_optional_real_directory(&dir_path)?;
    }

    Ok(normalized_out_dir)
}

/// Resolves and validates the parent directory of `normalized_path`, requiring an existing
/// non-symlink/non-reparse directory.
fn validate_rust_abi_parent(normalized_path: &Path) -> Result<PathBuf, XtaskError> {
    let raw_parent = normalized_path.parent().ok_or_else(|| XtaskError::Io {
        path: normalized_path.to_path_buf(),
        source: io::Error::new(
            io::ErrorKind::InvalidInput,
            "Rust protocol ABI target path has no parent directory",
        ),
    })?;
    let effective_parent = if raw_parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        raw_parent
    };
    let normalized_parent = normalize_path_for_lstat(effective_parent);

    let parent_metadata =
        fs::symlink_metadata(&normalized_parent).map_err(|source| XtaskError::Io {
            path: normalized_parent.clone(),
            source,
        })?;
    if is_symlink_or_reparse(&parent_metadata) {
        return Err(XtaskError::SymlinkRejected {
            path: normalized_parent,
        });
    }
    if !parent_metadata.is_dir() {
        return Err(XtaskError::Io {
            path: normalized_parent,
            source: io::Error::new(
                io::ErrorKind::InvalidInput,
                "parent of Rust protocol ABI file is not a directory",
            ),
        });
    }

    Ok(normalized_parent)
}

/// Pre-validates a single Rust protocol ABI target path for writing: parent must be an existing
/// non-symlink directory, and target (when present) must be a non-symlink regular file.
pub(crate) fn validate_rust_abi_for_write(path: &Path) -> Result<PathBuf, XtaskError> {
    let normalized_path = normalize_path_for_lstat(path);
    let _parent = validate_rust_abi_parent(&normalized_path)?;

    match fs::symlink_metadata(&normalized_path) {
        Ok(metadata) if is_symlink_or_reparse(&metadata) => Err(XtaskError::SymlinkRejected {
            path: normalized_path,
        }),
        Ok(metadata) if !metadata.is_file() => Err(XtaskError::Io {
            path: normalized_path,
            source: io::Error::new(
                io::ErrorKind::InvalidInput,
                "Rust protocol ABI target path exists and is not a regular file",
            ),
        }),
        Ok(_) => Ok(normalized_path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(normalized_path),
        Err(source) => Err(XtaskError::Io {
            path: normalized_path,
            source,
        }),
    }
}

/// Inspects a single Rust protocol ABI target path for drift checking: validates non-symlink
/// existing directory parent, rejects symlink/reparse target, and classifies regular vs non-file.
pub(crate) fn inspect_rust_abi_for_check(
    path: &Path,
) -> Result<(PathBuf, RustAbiDiskState), XtaskError> {
    let normalized_path = normalize_path_for_lstat(path);
    let _parent = validate_rust_abi_parent(&normalized_path)?;

    match fs::symlink_metadata(&normalized_path) {
        Ok(metadata) if is_symlink_or_reparse(&metadata) => Err(XtaskError::SymlinkRejected {
            path: normalized_path,
        }),
        Ok(metadata) if metadata.is_file() => {
            let file_bytes = fs::read(&normalized_path).map_err(|source| XtaskError::Io {
                path: normalized_path.clone(),
                source,
            })?;
            Ok((normalized_path, RustAbiDiskState::RegularFile(file_bytes)))
        }
        Ok(_) => Ok((normalized_path, RustAbiDiskState::NonRegularFile)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Ok((normalized_path, RustAbiDiskState::Missing))
        }
        Err(source) => Err(XtaskError::Io {
            path: normalized_path,
            source,
        }),
    }
}

/// Unlinks a symbolic link or Windows reparse point entry itself without touching its target.
#[cfg(windows)]
fn remove_symlink_or_reparse(path: &Path, metadata: &fs::Metadata) -> io::Result<()> {
    use std::os::windows::fs::{FileTypeExt, MetadataExt};

    // Directory symlinks and NTFS junctions carry `FILE_ATTRIBUTE_DIRECTORY` and must be
    // removed with `remove_dir` (which unlinks the reparse entry without deleting target files).
    // File symlinks must be removed with `remove_file`.
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0010;
    let is_directory_link = metadata.file_type().is_symlink_dir()
        || (is_reparse_point(metadata)
            && (metadata.file_attributes() & FILE_ATTRIBUTE_DIRECTORY) != 0);
    if is_directory_link {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    }
}

/// Unlinks a Unix symbolic link without touching its target.
#[cfg(not(windows))]
fn remove_symlink_or_reparse(path: &Path, _metadata: &fs::Metadata) -> io::Result<()> {
    fs::remove_file(path)
}

/// Recursively collects managed directory entries into `entries_by_relative_path` without following links.
pub(crate) fn collect_managed_entries(
    dir_path: &Path,
    relative_prefix: &str,
    entries_by_relative_path: &mut BTreeMap<String, DiskEntry>,
) -> Result<(), XtaskError> {
    let mut pending_dirs = vec![(dir_path.to_path_buf(), relative_prefix.to_string())];

    while let Some((current_dir, current_prefix)) = pending_dirs.pop() {
        let dir_entries = fs::read_dir(&current_dir).map_err(|source| XtaskError::Io {
            path: current_dir.clone(),
            source,
        })?;

        for entry_result in dir_entries {
            let entry = entry_result.map_err(|source| XtaskError::Io {
                path: current_dir.clone(),
                source,
            })?;
            let entry_path = entry.path();
            let entry_name =
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| XtaskError::InvalidFilename {
                        path: entry_path.clone(),
                    })?;
            let relative_path = format!("{current_prefix}/{entry_name}");
            let metadata = fs::symlink_metadata(&entry_path).map_err(|source| XtaskError::Io {
                path: entry_path.clone(),
                source,
            })?;

            if is_symlink_or_reparse(&metadata) {
                // Never descend into or read through symlinks or Windows reparse points (`CODE-006`).
                entries_by_relative_path.insert(relative_path, DiskEntry::NonFile);
            } else if metadata.is_dir() {
                // Record unexpected empty subdirectories so `check` catches them, and descend
                // into non-empty subdirectories so nested files are reported explicitly.
                let mut child_iter =
                    fs::read_dir(&entry_path).map_err(|source| XtaskError::Io {
                        path: entry_path.clone(),
                        source,
                    })?;
                if child_iter.next().is_some() {
                    pending_dirs.push((entry_path, relative_path));
                } else {
                    entries_by_relative_path.insert(relative_path, DiskEntry::NonFile);
                }
            } else if metadata.is_file() {
                let file_bytes = fs::read(&entry_path).map_err(|source| XtaskError::Io {
                    path: entry_path.clone(),
                    source,
                })?;
                entries_by_relative_path.insert(relative_path, DiskEntry::File(file_bytes));
            } else {
                entries_by_relative_path.insert(relative_path, DiskEntry::NonFile);
            }
        }
    }

    Ok(())
}

/// Prunes stale files, unexpected subdirectories, links, and non-regular entries inside `dir_path`.
pub(crate) fn prune_stale_in_dir(
    dir_path: &Path,
    relative_prefix: &str,
    expected_keys: &BTreeSet<&str>,
    pruned_entries: &mut Vec<String>,
) -> Result<(), XtaskError> {
    let dir_entries = fs::read_dir(dir_path).map_err(|source| XtaskError::Io {
        path: dir_path.to_path_buf(),
        source,
    })?;

    for entry_result in dir_entries {
        let entry = entry_result.map_err(|source| XtaskError::Io {
            path: dir_path.to_path_buf(),
            source,
        })?;
        let entry_path = entry.path();
        let entry_name =
            entry
                .file_name()
                .into_string()
                .map_err(|_| XtaskError::InvalidFilename {
                    path: entry_path.clone(),
                })?;
        let relative_path = format!("{relative_prefix}/{entry_name}");
        let metadata = fs::symlink_metadata(&entry_path).map_err(|source| XtaskError::Io {
            path: entry_path.clone(),
            source,
        })?;

        if is_symlink_or_reparse(&metadata) {
            // Unlink symlinks, directory symlinks, and NTFS junctions safely without touching targets (`CODE-005`).
            remove_symlink_or_reparse(&entry_path, &metadata).map_err(|source| XtaskError::Io {
                path: entry_path.clone(),
                source,
            })?;
            pruned_entries.push(relative_path);
        } else if metadata.is_dir() {
            // None of the expected outputs live in nested subdirectories under `schemas/` or `ts/`.
            remove_dir_tree_safely(&entry_path)?;
            pruned_entries.push(relative_path);
        } else if !metadata.is_file() || !expected_keys.contains(relative_path.as_str()) {
            fs::remove_file(&entry_path).map_err(|source| XtaskError::Io {
                path: entry_path.clone(),
                source,
            })?;
            pruned_entries.push(relative_path);
        }
    }

    Ok(())
}

/// Iteratively removes an unmanaged real directory tree while unlinking any nested
/// symbolic links or Windows reparse points without descending into their targets.
fn remove_dir_tree_safely(root_dir: &Path) -> Result<(), XtaskError> {
    let mut stack = vec![(root_dir.to_path_buf(), false)];

    while let Some((current_dir, children_removed)) = stack.pop() {
        if children_removed {
            fs::remove_dir(&current_dir).map_err(|source| XtaskError::Io {
                path: current_dir,
                source,
            })?;
            continue;
        }

        stack.push((current_dir.clone(), true));

        let dir_entries = fs::read_dir(&current_dir).map_err(|source| XtaskError::Io {
            path: current_dir.clone(),
            source,
        })?;
        for entry_result in dir_entries {
            let entry = entry_result.map_err(|source| XtaskError::Io {
                path: current_dir.clone(),
                source,
            })?;
            let child_path = entry.path();
            let metadata = fs::symlink_metadata(&child_path).map_err(|source| XtaskError::Io {
                path: child_path.clone(),
                source,
            })?;

            if is_symlink_or_reparse(&metadata) {
                remove_symlink_or_reparse(&child_path, &metadata).map_err(|source| {
                    XtaskError::Io {
                        path: child_path,
                        source,
                    }
                })?;
            } else if metadata.is_dir() {
                stack.push((child_path, false));
            } else {
                fs::remove_file(&child_path).map_err(|source| XtaskError::Io {
                    path: child_path,
                    source,
                })?;
            }
        }
    }

    Ok(())
}

/// Appends a forward-slash `relative_path` onto `base_dir` using native path separators.
pub(crate) fn join_relative_path(base_dir: &Path, relative_path: &str) -> PathBuf {
    let mut full_path = base_dir.to_path_buf();
    for segment in relative_path.split('/') {
        full_path.push(segment);
    }
    full_path
}

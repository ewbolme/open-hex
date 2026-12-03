//! Native-only reproducible `.openhex` archive packager (`REV-014`, `REV-037`, `REV-039`, `REV-054`, `REV-074`, `REV-090`).

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

use crate::MAX_ARCHIVE_COMPRESSED_BYTES;
use crate::error::{ErrorCode, ScenarioError};
use crate::loader;
use crate::source::{PackSource, is_symlink_or_reparse, normalize_path_for_lstat};
use crate::types::PackSummary;

const ZIP_DEFLATE_LEVEL: i64 = 6;
const ZIP_UNIX_FILE_PERMISSIONS: u32 = 0o644;
const TEMP_FILE_MAX_ATTEMPTS: usize = 64;

static TEMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// RAII cleanup guard for a sibling temporary archive file (`REV-014`, `REV-037`).
///
/// The guard removes `path` on drop unless [`Self::disarm`] is called after a
/// successful rename. All open handles to `path` MUST be dropped before this guard
/// drops so cleanup succeeds on Windows without `ERROR_SHARING_VIOLATION` (`REV-090`).
struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    const fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    const fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Validates `root` once via an in-memory `PackSource` and atomically writes a reproducible
/// `.openhex` archive to `out_path`.
pub(crate) fn pack_dir_to_openhex(
    root: &Path,
    out_path: &Path,
) -> Result<PackSummary, ScenarioError> {
    let normalized_root = normalize_path_for_lstat(root);
    let output_parent = validate_paths_and_containment(&normalized_root, out_path)?;

    // Ingest `root` ONCE and validate that exact snapshot to prevent TOCTOU drift (`REV-014`).
    let pack_source = PackSource::from_dir(&normalized_root)?;
    let loaded_scenario = loader::load_from_pack_source(pack_source.clone())?;

    // Write the deterministic ZIP archive to a unique sibling temporary file inside `output_parent`,
    // enforce the compressed-size cap, sync to disk, and drop the `File` handle BEFORE rename.
    let (mut temp_guard, temp_file) = create_sibling_temp_file(output_parent)?;
    let (entry_count, archive_bytes) =
        write_deterministic_zip(temp_file, &pack_source, MAX_ARCHIVE_COMPRESSED_BYTES as u64)?;

    // `temp_file` was consumed and explicitly dropped inside `write_deterministic_zip`,
    // preventing Windows `ERROR_SHARING_VIOLATION` during atomic replacement (`REV-090`).
    std::fs::rename(temp_guard.path(), out_path).map_err(|_| {
        ScenarioError::new(
            ErrorCode::IoError,
            "failed to move temporary archive into output path",
        )
    })?;
    temp_guard.disarm();

    Ok(PackSummary {
        out_path: out_path.to_string_lossy().into_owned(),
        entry_count,
        archive_bytes,
        bundle_hash: loaded_scenario.bundle_hash,
        warnings: loaded_scenario.warnings,
    })
}

/// Splits `out_path` into its normalized parent directory and target file name (`REV-054`).
///
/// Rejects empty paths, trailing path separators, trailing `.` segments, and paths without a
/// final filename component so downstream `symlink_metadata(out_path)` inspects the target entry
/// itself rather than following a trailing directory indicator.
fn split_out_path(out_path: &Path) -> Result<(&Path, &OsStr), ScenarioError> {
    let raw_bytes = out_path.as_os_str().as_encoded_bytes();
    if raw_bytes.is_empty() {
        return Err(ScenarioError::new(
            ErrorCode::UsageError,
            "output path must not be empty",
        ));
    }

    let ends_with_separator = raw_bytes
        .last()
        .is_some_and(|&byte| byte == b'/' || (cfg!(windows) && byte == b'\\'));
    let ends_with_dot_segment = raw_bytes == b"."
        || raw_bytes.ends_with(b"/.")
        || (cfg!(windows) && raw_bytes.ends_with(b"\\."));
    if ends_with_separator || ends_with_dot_segment {
        return Err(ScenarioError::new(
            ErrorCode::UsageError,
            "output path must specify a file name",
        ));
    }

    let Some(file_name) = out_path.file_name() else {
        return Err(ScenarioError::new(
            ErrorCode::UsageError,
            "output path must specify a file name",
        ));
    };

    let parent_dir = match out_path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => {
            return Err(ScenarioError::new(
                ErrorCode::UsageError,
                "output path must specify a file name",
            ));
        }
    };

    Ok((parent_dir, file_name))
}

/// Validates `out_path` and `root` before any directory ingestion occurs (`REV-037`, `REV-054`).
///
/// Ensures `out_path` is not a symlink, reparse point, directory, or special file; ensures
/// `root` is a real directory (not a symlink or Windows NTFS junction); and rejects any
/// `out_path` that resolves inside `root` (whether its parent directory exists yet or not).
fn validate_paths_and_containment<'a>(
    root: &Path,
    out_path: &'a Path,
) -> Result<&'a Path, ScenarioError> {
    let (parent_dir, file_name) = split_out_path(out_path)?;
    // Normalize `root` via shared `source::normalize_path_for_lstat` so trailing separators and
    // trailing `.` segments (including Windows verbatim `\\?\...\.`) never bypass lstat (`CODE-004`).
    let normalized_root = normalize_path_for_lstat(root);

    // Reject existing symlinks, Windows reparse points, directories, or special files at `out_path`.
    // `split_out_path` already rejected trailing separators and `.` segments on `out_path`.
    match std::fs::symlink_metadata(out_path) {
        Ok(out_metadata) => {
            if is_symlink_or_reparse(&out_metadata) {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must not be a symlink or reparse point",
                ));
            }
            if out_metadata.is_dir() {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must not be a directory",
                ));
            }
            if !out_metadata.is_file() {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must be a regular file",
                ));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err(ScenarioError::new(
                ErrorCode::IoError,
                "failed to inspect output path",
            ));
        }
    }

    // Validate `root` exists and is a real directory (not a symlink or Windows reparse point).
    let root_metadata = std::fs::symlink_metadata(&normalized_root).map_err(|_| {
        ScenarioError::new(
            ErrorCode::IoError,
            "scenario directory does not exist or cannot be accessed",
        )
    })?;
    if is_symlink_or_reparse(&root_metadata) {
        return Err(ScenarioError::new(
            ErrorCode::SymlinkRejected,
            "scenario directory must not be a symlink or reparse point",
        ));
    }
    if !root_metadata.is_dir() {
        return Err(ScenarioError::new(
            ErrorCode::UsageError,
            "scenario input path must be a directory",
        ));
    }
    let canonical_root = std::fs::canonicalize(&normalized_root).map_err(|_| {
        ScenarioError::new(
            ErrorCode::IoError,
            "failed to resolve scenario directory path",
        )
    })?;

    // Verify `parent_dir` exists and is a directory, and reject any `out_path` resolving inside `root`.
    match std::fs::metadata(parent_dir) {
        Ok(parent_metadata) => {
            if !parent_metadata.is_dir() {
                return Err(ScenarioError::new(
                    ErrorCode::IoError,
                    "output parent path is not a directory",
                ));
            }
            let canonical_parent = std::fs::canonicalize(parent_dir).map_err(|_| {
                ScenarioError::new(
                    ErrorCode::IoError,
                    "failed to resolve output parent directory",
                )
            })?;
            let canonical_out = canonical_parent.join(file_name);
            if canonical_out.starts_with(&canonical_root) {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must not reside inside scenario directory",
                ));
            }
        }
        Err(_) => {
            if is_missing_parent_inside_root(parent_dir, &canonical_root) {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must not reside inside scenario directory",
                ));
            }
            return Err(ScenarioError::new(
                ErrorCode::IoError,
                "output parent directory does not exist or cannot be accessed",
            ));
        }
    }

    Ok(parent_dir)
}

/// Checks whether a non-existent `parent_dir` path would fall inside `canonical_root`
/// by resolving its deepest existing ancestor without upward `..` traversal in the tail.
fn is_missing_parent_inside_root(parent_dir: &Path, canonical_root: &Path) -> bool {
    let mut current_path = parent_dir;
    let mut has_parent_dir_in_tail = false;

    while let Some(next_parent) = current_path.parent() {
        if matches!(
            current_path.components().next_back(),
            Some(Component::ParentDir)
        ) {
            has_parent_dir_in_tail = true;
        }
        let candidate_ancestor = if next_parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            next_parent
        };
        if let Ok(canonical_ancestor) = std::fs::canonicalize(candidate_ancestor) {
            return !has_parent_dir_in_tail && canonical_ancestor.starts_with(canonical_root);
        }
        if next_parent.as_os_str().is_empty() || next_parent == current_path {
            break;
        }
        current_path = next_parent;
    }

    false
}

/// Creates a unique sibling temporary file in `parent_dir` using `create_new(true)` (`REV-014`, `REV-037`).
fn create_sibling_temp_file(parent_dir: &Path) -> Result<(TempFileGuard, File), ScenarioError> {
    let process_id = std::process::id();
    let timestamp_nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    for _ in 0..TEMP_FILE_MAX_ATTEMPTS {
        let sequence = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let temp_name = format!(".openhex-tmp-{process_id}-{timestamp_nanos}-{sequence}.tmp");
        let temp_path = parent_dir.join(temp_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(temp_file) => return Ok((TempFileGuard::new(temp_path), temp_file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(ScenarioError::new(
                    ErrorCode::IoError,
                    "failed to create temporary archive file in output directory",
                ));
            }
        }
    }

    Err(ScenarioError::new(
        ErrorCode::IoError,
        "failed to allocate a unique temporary archive filename",
    ))
}

/// Writes deterministic, file-only ZIP entries from `pack_source` into `temp_file`, enforces
/// `max_archive_bytes`, flushes and syncs `temp_file`, and explicitly drops the file handle
/// before returning (`REV-054`, `REV-074`, `REV-090`).
fn write_deterministic_zip(
    temp_file: File,
    pack_source: &PackSource,
    max_archive_bytes: u64,
) -> Result<(u32, u64), ScenarioError> {
    // Pin compression level, fixed DOS epoch (1980-01-01 00:00:00), Unix 0644 permissions,
    // System::Unix, and `large_file(false)` so repeated packs emit byte-identical archives
    // with zero extended UTC or ZIP64 extra fields.
    let entry_options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(ZIP_DEFLATE_LEVEL))
        .last_modified_time(DateTime::default())
        .unix_permissions(ZIP_UNIX_FILE_PERMISSIONS)
        .system(System::Unix)
        .large_file(false);

    let mut zip_writer = ZipWriter::new(temp_file);
    let mut entry_count: u32 = 0;

    // `pack_source.entries()` yields canonical forward-slash paths in lexicographical order, files only.
    for (relative_path, entry_bytes) in pack_source.entries() {
        entry_count = entry_count.checked_add(1).ok_or_else(|| {
            ScenarioError::new(
                ErrorCode::EntryLimitExceeded,
                "scenario pack exceeds maximum entry count limit",
            )
        })?;
        zip_writer
            .start_file(relative_path, entry_options)
            .map_err(|_| {
                ScenarioError::new(
                    ErrorCode::IoError,
                    "failed to write entry header into temporary archive",
                )
            })?;
        zip_writer.write_all(entry_bytes).map_err(|_| {
            ScenarioError::new(
                ErrorCode::IoError,
                "failed to write entry payload into temporary archive",
            )
        })?;
    }

    let mut finished_file = zip_writer.finish().map_err(|_| {
        ScenarioError::new(ErrorCode::IoError, "failed to finalize temporary archive")
    })?;
    finished_file
        .flush()
        .map_err(|_| ScenarioError::new(ErrorCode::IoError, "failed to flush temporary archive"))?;

    let archive_bytes = finished_file
        .metadata()
        .map_err(|_| {
            ScenarioError::new(
                ErrorCode::IoError,
                "failed to inspect temporary archive size",
            )
        })?
        .len();

    if archive_bytes > max_archive_bytes {
        // Explicit drop closes the handle before the caller's `TempFileGuard` removes it.
        drop(finished_file);
        return Err(ScenarioError::new(
            ErrorCode::SizeLimitExceeded,
            "packed archive exceeds maximum compressed size limit",
        ));
    }

    finished_file.sync_all().map_err(|_| {
        ScenarioError::new(
            ErrorCode::IoError,
            "failed to sync temporary archive to disk",
        )
    })?;

    // Explicitly close the file handle BEFORE `std::fs::rename` (`REV-090`).
    drop(finished_file);

    Ok((entry_count, archive_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let pid = std::process::id();
            let seq = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("open_hex_pack_unit_{label}_{pid}_{nanos}_{seq}"));
            std::fs::create_dir_all(&path).expect("create unit test temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn split_out_path_normalizes_bare_filename_and_rejects_invalid_targets() {
        let (parent, name) = split_out_path(Path::new("mod.openhex")).expect("bare filename");
        assert_eq!(parent, Path::new("."));
        assert_eq!(name, OsStr::new("mod.openhex"));

        for bad in ["", ".", "..", "/", "dir/", "dir/.", "dir/.."] {
            let err = split_out_path(Path::new(bad)).expect_err("must reject invalid output path");
            assert_eq!(err.code, ErrorCode::UsageError);
        }
    }

    #[test]
    fn windows_handle_close_allows_atomic_overwrite_and_size_cap_cleans_up_temp() {
        let tmp = TestDir::new("atomic_replace");
        let out_path = tmp.path().join("target.openhex");
        std::fs::write(&out_path, b"original-sentinel").expect("write existing target");

        let mut files = BTreeMap::new();
        files.insert(
            "scenario.json".to_owned(),
            b"{\"hello\":\"world\"}".to_vec(),
        );
        let source = PackSource::from_verified_files(files);

        // First: trigger SizeLimitExceeded and confirm temp file is deleted & target untouched.
        let temp_path_snapshot = {
            let (guard, file) = create_sibling_temp_file(tmp.path()).expect("create temp");
            let temp_path = guard.path().to_path_buf();
            let err = write_deterministic_zip(file, &source, 16)
                .expect_err("exceeding archive cap must fail");
            assert_eq!(err.code, ErrorCode::SizeLimitExceeded);
            temp_path
        };
        assert!(
            !temp_path_snapshot.exists(),
            "RAII guard must remove sibling temp file after handle closes"
        );
        assert_eq!(
            std::fs::read(&out_path).expect("read original"),
            b"original-sentinel",
            "existing output file must remain untouched on failure"
        );

        // Second: write valid archive and atomically replace existing regular target.
        let (mut guard, file) = create_sibling_temp_file(tmp.path()).expect("create temp");
        let (count, bytes) =
            write_deterministic_zip(file, &source, MAX_ARCHIVE_COMPRESSED_BYTES as u64)
                .expect("write zip");
        assert_eq!(count, 1);
        std::fs::rename(guard.path(), &out_path).expect("replace existing output on Windows");
        guard.disarm();

        let replaced = std::fs::read(&out_path).expect("read replaced");
        assert_eq!(replaced.len() as u64, bytes);
        assert_ne!(replaced.as_slice(), b"original-sentinel");
    }
}

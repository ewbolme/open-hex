//! Native-only reproducible `.openhex` archive packager (`REV-014`, `REV-037`, `REV-039`, `REV-054`, `REV-074`, `REV-090`).

use std::ffi::OsStr;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

use crate::MAX_ARCHIVE_COMPRESSED_BYTES;
use crate::error::{ErrorCode, ScenarioError};
use crate::loader;
use crate::source::PackSource;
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
    let parent = validate_paths_and_containment(&normalized_root, out_path)?;

    // Ingest `root` ONCE and validate that exact snapshot to prevent TOCTOU drift (`REV-014`).
    let source = PackSource::from_dir(&normalized_root)?;
    let loaded = loader::load_from_pack_source(source.clone())?;

    // Write the deterministic ZIP archive to a unique sibling temporary file inside `parent`,
    // enforce the compressed-size cap, sync to disk, and drop the `File` handle BEFORE rename.
    let (mut temp_guard, temp_file) = create_sibling_temp_file(parent)?;
    let (entry_count, archive_bytes) =
        write_deterministic_zip(temp_file, &source, MAX_ARCHIVE_COMPRESSED_BYTES as u64)?;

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
        bundle_hash: loaded.bundle_hash,
        warnings: loaded.warnings,
    })
}

/// Splits `out_path` into its normalized parent directory and target file name (`REV-054`).
fn split_out_path(out_path: &Path) -> Result<(&Path, &OsStr), ScenarioError> {
    let raw_bytes = out_path.as_os_str().as_encoded_bytes();
    if raw_bytes.is_empty() {
        return Err(ScenarioError::new(
            ErrorCode::UsageError,
            "output path must not be empty",
        ));
    }

    let ends_with_sep = raw_bytes
        .last()
        .is_some_and(|&b| b == b'/' || (cfg!(windows) && b == b'\\'));
    let ends_with_dot_segment = raw_bytes == b"."
        || raw_bytes.ends_with(b"/.")
        || (cfg!(windows) && raw_bytes.ends_with(b"\\."));
    if ends_with_sep || ends_with_dot_segment {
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

    let parent = match out_path.parent() {
        Some(p) if p.as_os_str().is_empty() => Path::new("."),
        Some(p) => p,
        None => {
            return Err(ScenarioError::new(
                ErrorCode::UsageError,
                "output path must specify a file name",
            ));
        }
    };

    Ok((parent, file_name))
}

/// Strips trailing path separators and trailing `.` components from non-root paths so
/// `std::fs::symlink_metadata` inspects the path entry itself rather than dereferencing a
/// symlink or Windows NTFS junction (`REV-014`).
fn normalize_path_for_lstat(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Validates `out_path` and `root` before any directory ingestion occurs (`REV-037`, `REV-054`).
fn validate_paths_and_containment<'a>(
    root: &Path,
    out_path: &'a Path,
) -> Result<&'a Path, ScenarioError> {
    let (parent, file_name) = split_out_path(out_path)?;
    let normalized_root = normalize_path_for_lstat(root);

    // Reject existing symlinks, Windows reparse points, directories, or special files at `out_path`.
    match std::fs::symlink_metadata(out_path) {
        Ok(meta) => {
            if is_symlink_or_reparse(&meta) {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must not be a symlink or reparse point",
                ));
            }
            if meta.is_dir() {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must not be a directory",
                ));
            }
            if !meta.is_file() {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must be a regular file",
                ));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err(ScenarioError::new(
                ErrorCode::IoError,
                "failed to inspect output path",
            ));
        }
    }

    // Validate `root` exists and is a real directory (not a symlink or Windows reparse point).
    let root_meta = std::fs::symlink_metadata(&normalized_root).map_err(|_| {
        ScenarioError::new(
            ErrorCode::IoError,
            "scenario directory does not exist or cannot be accessed",
        )
    })?;
    if is_symlink_or_reparse(&root_meta) {
        return Err(ScenarioError::new(
            ErrorCode::SymlinkRejected,
            "scenario directory must not be a symlink or reparse point",
        ));
    }
    if !root_meta.is_dir() {
        return Err(ScenarioError::new(
            ErrorCode::UsageError,
            "scenario input path must be a directory",
        ));
    }
    let canon_root = std::fs::canonicalize(&normalized_root).map_err(|_| {
        ScenarioError::new(
            ErrorCode::IoError,
            "failed to resolve scenario directory path",
        )
    })?;

    // Verify `parent` exists and is a directory, and reject any `out_path` resolving inside `root`.
    match std::fs::metadata(parent) {
        Ok(parent_meta) => {
            if !parent_meta.is_dir() {
                return Err(ScenarioError::new(
                    ErrorCode::IoError,
                    "output parent path is not a directory",
                ));
            }
            let canon_parent = std::fs::canonicalize(parent).map_err(|_| {
                ScenarioError::new(
                    ErrorCode::IoError,
                    "failed to resolve output parent directory",
                )
            })?;
            let canon_out = canon_parent.join(file_name);
            if canon_out.starts_with(&canon_root) {
                return Err(ScenarioError::new(
                    ErrorCode::UsageError,
                    "output path must not reside inside scenario directory",
                ));
            }
        }
        Err(_) => {
            if is_missing_parent_inside_root(parent, &canon_root) {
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

    Ok(parent)
}

/// Checks whether a non-existent `parent` directory path would fall inside `canon_root`
/// by resolving its deepest existing ancestor without upward `..` traversal in the tail.
fn is_missing_parent_inside_root(parent: &Path, canon_root: &Path) -> bool {
    let mut current = parent;
    let mut has_parent_dir_in_tail = false;

    while let Some(next_parent) = current.parent() {
        if matches!(current.components().next_back(), Some(Component::ParentDir)) {
            has_parent_dir_in_tail = true;
        }
        let candidate = if next_parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            next_parent
        };
        if let Ok(canon_ancestor) = std::fs::canonicalize(candidate) {
            return !has_parent_dir_in_tail && canon_ancestor.starts_with(canon_root);
        }
        if next_parent.as_os_str().is_empty() || next_parent == current {
            break;
        }
        current = next_parent;
    }

    false
}

/// Returns `true` if `meta` represents a symbolic link or (on Windows) a reparse point.
fn is_symlink_or_reparse(meta: &Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

/// Creates a unique sibling temporary file in `parent` using `create_new(true)` (`REV-014`, `REV-037`).
fn create_sibling_temp_file(parent: &Path) -> Result<(TempFileGuard, File), ScenarioError> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();

    for _ in 0..TEMP_FILE_MAX_ATTEMPTS {
        let seq = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let temp_name = format!(".openhex-tmp-{pid}-{nanos}-{seq}.tmp");
        let temp_path = parent.join(temp_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => return Ok((TempFileGuard::new(temp_path), file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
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

/// Writes deterministic, file-only ZIP entries from `source` into `file`, checks `max_archive_bytes`,
/// flushes and syncs `file`, and explicitly drops `file` before returning (`REV-054`, `REV-074`, `REV-090`).
fn write_deterministic_zip(
    file: File,
    source: &PackSource,
    max_archive_bytes: u64,
) -> Result<(u32, u64), ScenarioError> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(ZIP_DEFLATE_LEVEL))
        .last_modified_time(DateTime::default())
        .unix_permissions(ZIP_UNIX_FILE_PERMISSIONS)
        .system(System::Unix)
        .large_file(false);

    let mut zip = ZipWriter::new(file);
    let mut entry_count: u32 = 0;

    // `source.entries()` yields canonical forward-slash paths in lexicographical order, files only.
    for (rel_path, bytes) in source.entries() {
        entry_count = entry_count.checked_add(1).ok_or_else(|| {
            ScenarioError::new(
                ErrorCode::EntryLimitExceeded,
                "scenario pack exceeds maximum entry count limit",
            )
        })?;
        zip.start_file(rel_path, options).map_err(|_| {
            ScenarioError::new(
                ErrorCode::IoError,
                "failed to write entry header into temporary archive",
            )
        })?;
        zip.write_all(bytes).map_err(|_| {
            ScenarioError::new(
                ErrorCode::IoError,
                "failed to write entry payload into temporary archive",
            )
        })?;
    }

    let mut file = zip.finish().map_err(|_| {
        ScenarioError::new(ErrorCode::IoError, "failed to finalize temporary archive")
    })?;
    file.flush()
        .map_err(|_| ScenarioError::new(ErrorCode::IoError, "failed to flush temporary archive"))?;

    let archive_bytes = file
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
        drop(file);
        return Err(ScenarioError::new(
            ErrorCode::SizeLimitExceeded,
            "packed archive exceeds maximum compressed size limit",
        ));
    }

    file.sync_all().map_err(|_| {
        ScenarioError::new(
            ErrorCode::IoError,
            "failed to sync temporary archive to disk",
        )
    })?;

    // Explicitly close the file handle BEFORE `std::fs::rename` (`REV-090`).
    drop(file);

    Ok((entry_count, archive_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::io::Read;
    use zip::ZipArchive;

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
    fn validate_paths_rejects_nested_out_and_missing_parent_and_existing_dir() {
        let tmp = TestDir::new("containment");
        let pack_root = tmp.path().join("scenario_dir");
        std::fs::create_dir_all(pack_root.join("sub")).expect("create pack dirs");

        // Fresh path directly inside root -> UsageError (Exit 3).
        let err = validate_paths_and_containment(&pack_root, &pack_root.join("fresh.openhex"))
            .expect_err("fresh nested output rejected");
        assert_eq!(err.code, ErrorCode::UsageError);

        // Existing regular file inside root -> UsageError (Exit 3, not Exit 2 stray file).
        let existing_inside = pack_root.join("existing.openhex");
        std::fs::write(&existing_inside, b"keep").expect("write existing file");
        let err = validate_paths_and_containment(&pack_root, &existing_inside)
            .expect_err("existing nested output rejected");
        assert_eq!(err.code, ErrorCode::UsageError);

        // Non-existent nested subdir inside root -> UsageError (Exit 3).
        let err = validate_paths_and_containment(
            &pack_root,
            &pack_root.join("missing_sub").join("nested.openhex"),
        )
        .expect_err("nested missing subdir rejected");
        assert_eq!(err.code, ErrorCode::UsageError);

        // Missing parent outside root -> IoError (Exit 3).
        let err = validate_paths_and_containment(
            &pack_root,
            &tmp.path().join("no_such_dir").join("out.openhex"),
        )
        .expect_err("missing parent rejected");
        assert_eq!(err.code, ErrorCode::IoError);

        // Existing directory as out_path -> UsageError (Exit 3).
        let out_dir = tmp.path().join("out_is_dir");
        std::fs::create_dir_all(&out_dir).expect("create out dir");
        let err = validate_paths_and_containment(&pack_root, &out_dir)
            .expect_err("directory output rejected");
        assert_eq!(err.code, ErrorCode::UsageError);

        // Sibling path with shared string prefix outside root -> allowed!
        let sibling_dir = tmp.path().join("scenario_dir_out");
        std::fs::create_dir_all(&sibling_dir).expect("create sibling dir");
        let sibling_out = sibling_dir.join("ok.openhex");
        let parent = validate_paths_and_containment(&pack_root, &sibling_out)
            .expect("sibling prefix path allowed");
        assert_eq!(parent, sibling_dir.as_path());
    }

    #[test]
    fn deterministic_zip_is_byte_identical_with_pinned_unix_metadata_and_no_extra_fields() {
        let tmp = TestDir::new("repro_zip");
        let mut files = BTreeMap::new();
        files.insert("b/data.json".to_owned(), b"{\"k\":1}\n".to_vec());
        files.insert("a.toml".to_owned(), b"scenario_id = \"test\"\n".to_vec());
        let source = PackSource::from_verified_files(files);

        let out_a = tmp.path().join("a.openhex");
        let out_b = tmp.path().join("b.openhex");

        for out in [&out_a, &out_b] {
            let (mut guard, file) = create_sibling_temp_file(tmp.path()).expect("create temp");
            let (count, bytes) =
                write_deterministic_zip(file, &source, MAX_ARCHIVE_COMPRESSED_BYTES as u64)
                    .expect("write zip");
            assert_eq!(count, 2);
            assert!(bytes > 0);
            std::fs::rename(guard.path(), out).expect("rename temp into out");
            guard.disarm();
        }

        let bytes_a = std::fs::read(&out_a).expect("read a");
        let bytes_b = std::fs::read(&out_b).expect("read b");
        assert_eq!(bytes_a, bytes_b, "repeated packs must be byte-identical");

        let mut archive = ZipArchive::new(io::Cursor::new(bytes_a)).expect("open zip");
        assert_eq!(archive.len(), 2);

        let expected_names = ["a.toml", "b/data.json"];
        for (idx, expected_name) in expected_names.iter().enumerate() {
            let mut entry = archive.by_index(idx).expect("read entry");
            assert_eq!(
                entry.name().expect("valid utf8 name").as_ref(),
                *expected_name
            );
            assert!(!entry.is_dir());
            assert_eq!(entry.compression(), CompressionMethod::Deflated);
            assert_eq!(entry.system(), System::Unix);
            assert_eq!(entry.last_modified(), Some(DateTime::DEFAULT));
            assert_eq!(entry.unix_mode(), Some(0o100_644));
            assert_eq!(
                entry.extra_data_fields().count(),
                0,
                "must emit zero extended UTC or ZIP64 extra fields"
            );
            assert!(
                entry.extra_data().is_none_or(|data| data.is_empty()),
                "must emit zero raw extra field bytes"
            );
            let mut content = Vec::new();
            entry.read_to_end(&mut content).expect("read payload");
            assert!(!content.is_empty());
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

    #[test]
    fn normalize_path_for_lstat_strips_trailing_separators_and_dot_segments() {
        assert_eq!(
            normalize_path_for_lstat(Path::new("my_link/")),
            PathBuf::from("my_link")
        );
        assert_eq!(
            normalize_path_for_lstat(Path::new("my_link/.")),
            PathBuf::from("my_link")
        );
        assert_eq!(
            normalize_path_for_lstat(Path::new("my_link/./.")),
            PathBuf::from("my_link")
        );
        assert_eq!(
            normalize_path_for_lstat(Path::new("my_link///")),
            PathBuf::from("my_link")
        );
        assert_eq!(normalize_path_for_lstat(Path::new(".")), PathBuf::from("."));
        assert_eq!(
            normalize_path_for_lstat(Path::new("./")),
            PathBuf::from(".")
        );
        #[cfg(windows)]
        {
            assert_eq!(
                normalize_path_for_lstat(Path::new(r"my_link\")),
                PathBuf::from("my_link")
            );
            assert_eq!(
                normalize_path_for_lstat(Path::new(r"my_link\.")),
                PathBuf::from("my_link")
            );
            assert_eq!(
                normalize_path_for_lstat(Path::new(r"C:\")),
                PathBuf::from(r"C:\")
            );
        }
    }
}

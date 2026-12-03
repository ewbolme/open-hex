//! In-memory `PackSource` ingestion (directory and `.openhex`/`.zip`) and path containment.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Cursor, Read};

use zip::ZipArchive;

use crate::error::{ErrorCode, ScenarioError};
use crate::{
    MAX_ARCHIVE_COMPRESSED_BYTES, MAX_ARCHIVE_ENTRIES, MAX_SINGLE_FILE_BYTES,
    MAX_TOTAL_DECOMPRESSED_BYTES,
};

/// Optional root metadata filenames allowlisted alongside manifest/domain/asset files.
pub(crate) const ROOT_METADATA_ALLOWLIST: &[&str] = &["LICENSE", "NOTICE", "README.md"];
/// Canonical TOML root manifest filename.
pub(crate) const MANIFEST_TOML: &str = "scenario.toml";
/// Canonical JSON root manifest filename.
pub(crate) const MANIFEST_JSON: &str = "scenario.json";

const ZIP_EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const ZIP_CDH_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const ZIP64_LOCATOR_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x07];
const ZIP64_EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x06];
const ZIP_EOCD_MIN_LEN: usize = 22;
const ZIP_CDH_MIN_LEN: usize = 46;
const ZIP_MAX_COMMENT_LEN: usize = 65_535;
const ZIP64_LOCATOR_LEN: usize = 20;
const ZIP64_EOCD_MIN_LEN: usize = 56;
const ZIP_U16_SENTINEL: u16 = 0xFFFF;
const ZIP_U32_SENTINEL: u32 = 0xFFFF_FFFF;

/// Validates and normalizes a pack-relative forward-slash path (`CINV-5`, `REV-014`, `REV-037`).
///
/// Rejects empty strings, leading/trailing `/`, empty segments (`a//b`), ASCII/C1 control chars,
/// `\`, `:`, NUL bytes, and `.` / `..` segments without reflecting the rejected input (`REV-048`,
/// `REV-071`).
pub(crate) fn validate_rel_path(raw: &str) -> Result<String, ScenarioError> {
    if raw.is_empty() || raw.starts_with('/') || raw.ends_with('/') {
        return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
    }

    if raw.chars().any(|c| c.is_control() || c == '\\' || c == ':') {
        return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
    }

    for segment in raw.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
        }
    }

    Ok(raw.to_owned())
}

/// Target-agnostic in-memory snapshot of all validated regular files in a scenario pack.
#[derive(Debug, Clone)]
pub(crate) struct PackSource {
    files: BTreeMap<String, Vec<u8>>,
    all_file_paths: BTreeSet<String>,
}

impl PackSource {
    /// Constructs a `PackSource` from already-validated `(normalized_rel_path, bytes)` entries.
    #[allow(dead_code)]
    pub(crate) fn from_verified_files(files: BTreeMap<String, Vec<u8>>) -> Self {
        let all_file_paths = files.keys().cloned().collect();
        Self {
            files,
            all_file_paths,
        }
    }

    /// Ingests a `.openhex` / `.zip` archive from memory enforcing all containment caps.
    #[allow(dead_code)]
    pub(crate) fn from_zip_bytes(bytes: &[u8]) -> Result<Self, ScenarioError> {
        Self::from_zip_bytes_with_manifest_gate(bytes, |_, _| Ok(()))
    }

    /// Ingests a `.openhex` / `.zip` archive from memory, inflating and validating the root
    /// manifest via `validate_manifest` BEFORE inflating remaining entries (`REV-090`).
    pub(crate) fn from_zip_bytes_with_manifest_gate<F>(
        bytes: &[u8],
        validate_manifest: F,
    ) -> Result<Self, ScenarioError>
    where
        F: FnOnce(&str, &[u8]) -> Result<(), ScenarioError>,
    {
        if bytes.len() > MAX_ARCHIVE_COMPRESSED_BYTES {
            return Err(ScenarioError::from_code(ErrorCode::SizeLimitExceeded));
        }

        // Pre-check ALL ZIP / ZIP64 EOCD candidates (`<= MAX_ARCHIVE_ENTRIES`) and raw Central
        // Directory duplicate names BEFORE calling `ZipArchive::with_config` (`REV-003`).
        precheck_zip_eocd_entry_count(bytes)?;

        // Reject prepended-prefix archives (`ArchiveOffset::Known(0)`) so `ZipArchive` cannot
        // desynchronize from EOCD/CD bounds checks.
        let zip_cfg = zip::read::Config {
            archive_offset: zip::read::ArchiveOffset::Known(0),
        };
        let mut archive =
            ZipArchive::with_config(zip_cfg, Cursor::new(bytes)).map_err(map_zip_error)?;
        let entry_count = archive.len();
        if entry_count > MAX_ARCHIVE_ENTRIES {
            return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
        }
        if archive.has_duplicate_names() {
            return Err(ScenarioError::from_code(ErrorCode::DuplicateEntry));
        }

        // Pass 1: inspect metadata of every entry WITHOUT decompressing payloads.
        let mut registry = PathRegistry::default();
        let mut dir_entries: Vec<(usize, String)> = Vec::new();
        let mut file_entries: Vec<(usize, String)> = Vec::new();
        let mut toml_manifest: Option<(usize, String)> = None;
        let mut json_manifest: Option<(usize, String)> = None;

        for idx in 0..entry_count {
            let entry = archive.by_index_raw(idx).map_err(map_zip_error)?;

            if entry.is_symlink() {
                return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
            }
            if let Some(mode) = entry.unix_mode() {
                let file_type = mode & 0o170_000;
                if file_type != 0 && file_type != 0o100_000 && file_type != 0o040_000 {
                    return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
                }
            }

            let raw_name = std::str::from_utf8(entry.name_raw())
                .map_err(|_| ScenarioError::from_code(ErrorCode::PathInvalid))?;

            let is_unix_dir = entry
                .unix_mode()
                .is_some_and(|mode| (mode & 0o170_000) == 0o040_000);

            if entry.is_dir() || raw_name.ends_with('/') || is_unix_dir {
                // Strip strictly a single trailing `/` (rejecting `"assets//"` per `REV-054`).
                let Some(stripped) = raw_name.strip_suffix('/') else {
                    return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
                };
                let norm_dir = validate_rel_path(stripped)?;
                if entry.size() != 0 {
                    return Err(ScenarioError::new(
                        ErrorCode::ParseError,
                        "ZIP directory entry must have zero payload size",
                    )
                    .with_file(norm_dir));
                }
                registry.register_dir(&norm_dir)?;
                dir_entries.push((idx, norm_dir));
            } else {
                let norm_path = validate_rel_path(raw_name)?;
                registry.register_file(&norm_path)?;
                if norm_path == MANIFEST_TOML {
                    toml_manifest = Some((idx, norm_path.clone()));
                } else if norm_path == MANIFEST_JSON {
                    json_manifest = Some((idx, norm_path.clone()));
                }
                file_entries.push((idx, norm_path));
            }
        }

        // Enforce `scenario.toml` XOR `scenario.json` before inflating any entry (`REV-090`).
        let (manifest_idx, manifest_path) = match (toml_manifest, json_manifest) {
            (Some(_), Some(_)) => {
                return Err(ScenarioError::from_code(ErrorCode::AmbiguousManifest));
            }
            (None, None) => {
                return Err(ScenarioError::from_code(ErrorCode::MissingManifest));
            }
            (Some(found), None) | (None, Some(found)) => found,
        };

        // Pass 2: inflate ONLY the root manifest with bounded `Read::take` and run the gate.
        let mut total_decompressed: u64 = 0;
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();

        {
            let cap = MAX_SINGLE_FILE_BYTES.min(MAX_TOTAL_DECOMPRESSED_BYTES);
            let manifest_bytes =
                read_zip_file_bounded(&mut archive, manifest_idx, cap, &manifest_path)?;
            total_decompressed = total_decompressed.saturating_add(manifest_bytes.len() as u64);
            validate_manifest(&manifest_path, &manifest_bytes)?;
            files.insert(manifest_path, manifest_bytes);
        }

        // Pass 3: verify ZIP directory entries inflate to 0 bytes, then inflate remaining files.
        for (dir_idx, norm_dir) in dir_entries {
            let mut dir_entry = archive.by_index(dir_idx).map_err(map_zip_error)?;
            verify_empty_stream(&mut dir_entry, &norm_dir)?;
        }

        for (file_idx, norm_path) in file_entries {
            if file_idx == manifest_idx {
                continue;
            }
            let remaining = MAX_TOTAL_DECOMPRESSED_BYTES.saturating_sub(total_decompressed);
            let cap = MAX_SINGLE_FILE_BYTES.min(remaining);
            let buf = read_zip_file_bounded(&mut archive, file_idx, cap, &norm_path)?;
            total_decompressed = total_decompressed.saturating_add(buf.len() as u64);
            files.insert(norm_path, buf);
        }

        Ok(Self::from_verified_files(files))
    }

    /// Native-only ingestion of an unpacked scenario directory into an in-memory `PackSource`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn from_dir(root: &std::path::Path) -> Result<Self, ScenarioError> {
        use std::collections::VecDeque;
        use std::ffi::OsString;
        use std::fs;
        use std::path::PathBuf;

        // Strip trailing path separators and trailing `.` components before `symlink_metadata`
        // so `load_from_dir("link/")` or `load_from_dir("link/.")` cannot dereference a symlink
        // or Windows NTFS junction (`REV-014`).
        let normalized_root = normalize_path_for_lstat(root);
        let root_meta = fs::symlink_metadata(&normalized_root).map_err(|_| {
            ScenarioError::new(ErrorCode::IoError, "failed to read scenario directory")
        })?;
        if root_meta.file_type().is_symlink() || is_reparse_point(&root_meta) {
            return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
        }
        if !root_meta.file_type().is_dir() {
            return Err(ScenarioError::new(
                ErrorCode::IoError,
                "scenario directory path is not a directory",
            ));
        }

        let mut registry = PathRegistry::default();
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut entry_count: usize = 0;
        let mut total_bytes: u64 = 0;

        // Bounded iterative BFS worklist (`REV-014`, zero recursion).
        let mut worklist: VecDeque<(PathBuf, String)> = VecDeque::new();
        worklist.push_back((normalized_root, String::new()));

        while let Some((dir_path, dir_rel)) = worklist.pop_front() {
            let read_dir = fs::read_dir(&dir_path).map_err(|_| {
                let err =
                    ScenarioError::new(ErrorCode::IoError, "failed to read directory entries");
                if dir_rel.is_empty() {
                    err
                } else {
                    err.with_file(dir_rel.clone())
                }
            })?;

            // Bound directory entry collection strictly to `MAX_ARCHIVE_ENTRIES - entry_count + 1`
            // so even hostile directories cannot cause unbounded allocation before sorting.
            let remaining_slots = MAX_ARCHIVE_ENTRIES.saturating_sub(entry_count);
            let mut batch: Vec<(OsString, PathBuf)> = Vec::new();
            for item in read_dir {
                let dir_entry = item.map_err(|_| {
                    ScenarioError::new(ErrorCode::IoError, "failed to iterate directory entries")
                })?;
                if batch.len() >= remaining_slots {
                    return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
                }
                batch.push((dir_entry.file_name(), dir_entry.path()));
            }
            batch.sort_by(|(a, _), (b, _)| a.cmp(b));

            for (name_os, child_path) in batch {
                entry_count = entry_count.saturating_add(1);
                if entry_count > MAX_ARCHIVE_ENTRIES {
                    return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
                }

                let meta = fs::symlink_metadata(&child_path).map_err(|_| {
                    ScenarioError::new(ErrorCode::IoError, "failed to read entry metadata")
                })?;
                if meta.file_type().is_symlink() || is_reparse_point(&meta) {
                    return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
                }

                // Build relpath segment-by-segment from `OsStr::to_str()` so literal `\` on
                // Unix fails `validate_rel_path` rather than silently rewriting (`REV-037`).
                let seg_str = name_os
                    .to_str()
                    .ok_or_else(|| ScenarioError::from_code(ErrorCode::PathInvalid))?;
                if seg_str.contains('/') {
                    return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
                }
                let raw_rel = if dir_rel.is_empty() {
                    seg_str.to_owned()
                } else {
                    format!("{dir_rel}/{seg_str}")
                };

                if meta.file_type().is_dir() {
                    let norm_dir = validate_rel_path(&raw_rel)?;
                    registry.register_dir(&norm_dir)?;
                    worklist.push_back((child_path, norm_dir));
                } else if meta.file_type().is_file() {
                    let norm_path = validate_rel_path(&raw_rel)?;
                    registry.register_file(&norm_path)?;

                    let remaining = MAX_TOTAL_DECOMPRESSED_BYTES.saturating_sub(total_bytes);
                    let cap = MAX_SINGLE_FILE_BYTES.min(remaining);
                    let mut file = fs::File::open(&child_path).map_err(|_| {
                        ScenarioError::new(ErrorCode::IoError, "failed to open scenario file")
                            .with_file(norm_path.clone())
                    })?;
                    let open_meta = file.metadata().map_err(|_| {
                        ScenarioError::new(
                            ErrorCode::IoError,
                            "failed to read opened file metadata",
                        )
                        .with_file(norm_path.clone())
                    })?;
                    if !open_meta.file_type().is_file() || is_reparse_point(&open_meta) {
                        return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
                    }

                    let buf = read_bounded(&mut file, cap, Some(&norm_path), ErrorCode::IoError)?;
                    total_bytes = total_bytes.saturating_add(buf.len() as u64);
                    files.insert(norm_path, buf);
                } else {
                    // Unix FIFOs, sockets, block/char devices, and other special files.
                    return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
                }
            }
        }

        Ok(Self::from_verified_files(files))
    }

    /// Borrows the remaining byte buffer for `rel_path`, if not yet evicted by [`Self::take`].
    #[allow(dead_code)]
    pub(crate) fn get(&self, rel_path: &str) -> Option<&[u8]> {
        self.files.get(rel_path).map(Vec::as_slice)
    }

    /// Moves and evicts the byte buffer for `rel_path` without cloning (`REV-003`, `REV-054`).
    ///
    /// The path remains recorded in [`Self::all_file_paths`] for post-parse stray-file checking.
    pub(crate) fn take(&mut self, rel_path: &str) -> Option<Vec<u8>> {
        self.files.remove(rel_path)
    }

    /// Returns `true` if `rel_path` existed as a regular file in the ingested pack.
    #[allow(dead_code)]
    pub(crate) fn contains_file(&self, rel_path: &str) -> bool {
        self.all_file_paths.contains(rel_path)
    }

    /// Returns the immutable sorted set of all normalized regular file paths originally ingested.
    #[allow(dead_code)]
    pub(crate) fn all_file_paths(&self) -> &BTreeSet<String> {
        &self.all_file_paths
    }

    /// Iterates over all remaining `(normalized_rel_path, bytes)` entries in lexicographical order.
    #[allow(dead_code)]
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.files.iter().map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    /// Returns the total count of regular files originally ingested into this pack source.
    #[allow(dead_code)]
    pub(crate) fn file_count(&self) -> usize {
        self.all_file_paths.len()
    }
}

/// Tracks normalized file and directory paths to enforce duplicate, ASCII case-insensitive,
/// and file-vs-directory path-prefix collision rejection (`REV-014`, `REV-054`).
#[derive(Default)]
struct PathRegistry {
    files: BTreeSet<String>,
    file_lower: BTreeMap<String, String>,
    explicit_dirs: BTreeSet<String>,
    dir_lower: BTreeMap<String, String>,
}

impl PathRegistry {
    fn register_dir(&mut self, norm_dir: &str) -> Result<(), ScenarioError> {
        if self.explicit_dirs.contains(norm_dir) {
            return Err(ScenarioError::from_code(ErrorCode::DuplicateEntry).with_file(norm_dir));
        }

        for prefix in parent_prefixes(norm_dir).chain(std::iter::once(norm_dir)) {
            let lower = prefix.to_ascii_lowercase();
            if let Some(existing_file) = self.file_lower.get(&lower) {
                if existing_file == prefix {
                    return Err(ScenarioError::new(
                        ErrorCode::PathInvalid,
                        "file and directory path prefix collision",
                    )
                    .with_file(norm_dir));
                }
                return Err(ScenarioError::from_code(ErrorCode::CaseCollision).with_file(norm_dir));
            }
            if let Some(existing_dir) = self.dir_lower.get(&lower)
                && existing_dir != prefix
            {
                return Err(ScenarioError::from_code(ErrorCode::CaseCollision).with_file(norm_dir));
            }
        }

        for prefix in parent_prefixes(norm_dir).chain(std::iter::once(norm_dir)) {
            self.dir_lower
                .entry(prefix.to_ascii_lowercase())
                .or_insert_with(|| prefix.to_owned());
        }
        self.explicit_dirs.insert(norm_dir.to_owned());
        Ok(())
    }

    fn register_file(&mut self, norm_path: &str) -> Result<(), ScenarioError> {
        if self.files.contains(norm_path) {
            return Err(ScenarioError::from_code(ErrorCode::DuplicateEntry).with_file(norm_path));
        }

        let lower_file = norm_path.to_ascii_lowercase();
        if self.file_lower.contains_key(&lower_file) {
            return Err(ScenarioError::from_code(ErrorCode::CaseCollision).with_file(norm_path));
        }

        if let Some(existing_dir) = self.dir_lower.get(&lower_file) {
            if existing_dir == norm_path {
                return Err(ScenarioError::new(
                    ErrorCode::PathInvalid,
                    "file and directory path prefix collision",
                )
                .with_file(norm_path));
            }
            return Err(ScenarioError::from_code(ErrorCode::CaseCollision).with_file(norm_path));
        }

        for parent in parent_prefixes(norm_path) {
            let lower_parent = parent.to_ascii_lowercase();
            if let Some(existing_file) = self.file_lower.get(&lower_parent) {
                if existing_file == parent {
                    return Err(ScenarioError::new(
                        ErrorCode::PathInvalid,
                        "file and directory path prefix collision",
                    )
                    .with_file(norm_path));
                }
                return Err(ScenarioError::from_code(ErrorCode::CaseCollision).with_file(norm_path));
            }
            if let Some(existing_dir) = self.dir_lower.get(&lower_parent)
                && existing_dir != parent
            {
                return Err(ScenarioError::from_code(ErrorCode::CaseCollision).with_file(norm_path));
            }
        }

        for parent in parent_prefixes(norm_path) {
            self.dir_lower
                .entry(parent.to_ascii_lowercase())
                .or_insert_with(|| parent.to_owned());
        }
        self.files.insert(norm_path.to_owned());
        self.file_lower.insert(lower_file, norm_path.to_owned());
        Ok(())
    }
}

fn parent_prefixes(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .filter_map(|(slash_idx, _)| path.get(..slash_idx))
}

/// Pre-checks ALL standard ZIP and ZIP64 EOCD candidates in the 64 KiB + 22 byte tail window
/// (`pos + 22 + comment_len <= bytes.len()`) for entry counts (`<= MAX_ARCHIVE_ENTRIES`) and raw
/// Central Directory duplicate filenames BEFORE invoking `ZipArchive::with_config` (`REV-003`).
///
/// Inspecting every candidate prevents a trailing 22-byte fake EOCD from masking an earlier real
/// EOCD with `> MAX_ARCHIVE_ENTRIES` or duplicate entries before `ZipArchive` allocates.
fn precheck_zip_eocd_entry_count(bytes: &[u8]) -> Result<(), ScenarioError> {
    if bytes.len() < ZIP_EOCD_MIN_LEN {
        return Err(ScenarioError::new(
            ErrorCode::ParseError,
            "invalid or truncated ZIP archive",
        ));
    }

    let search_start = bytes
        .len()
        .saturating_sub(ZIP_EOCD_MIN_LEN + ZIP_MAX_COMMENT_LEN);
    let last_possible = bytes.len() - ZIP_EOCD_MIN_LEN;

    let mut found_any_candidate = false;

    for pos in (search_start..=last_possible).rev() {
        if bytes.get(pos..pos + 4) != Some(&ZIP_EOCD_SIG) {
            continue;
        }
        let Some(comment_len) = read_u16_le(bytes, pos + 20) else {
            continue;
        };
        let Some(eocd_end) = pos
            .checked_add(ZIP_EOCD_MIN_LEN)
            .and_then(|v| v.checked_add(usize::from(comment_len)))
        else {
            continue;
        };
        if eocd_end > bytes.len() {
            continue;
        }

        found_any_candidate = true;
        let is_exact_tail = eocd_end == bytes.len();

        let (
            Some(this_disk),
            Some(cd_start_disk),
            Some(disk_entries),
            Some(total_entries),
            Some(std_cd_size),
            Some(std_cd_offset),
        ) = (
            read_u16_le(bytes, pos + 4),
            read_u16_le(bytes, pos + 6),
            read_u16_le(bytes, pos + 8),
            read_u16_le(bytes, pos + 10),
            read_u32_le(bytes, pos + 12),
            read_u32_le(bytes, pos + 16),
        )
        else {
            continue;
        };
        let is_single_disk = this_disk == 0 && cd_start_disk == 0 && disk_entries == total_entries;

        let mut resolved_total_entries = u64::from(total_entries);
        let mut resolved_cd_size = u64::from(std_cd_size);
        let mut resolved_cd_offset = u64::from(std_cd_offset);
        let mut found_zip64 = false;

        // Inspect ZIP64 EOCD Locator immediately preceding this EOCD candidate, if present.
        if let Some(locator_pos) = pos.checked_sub(ZIP64_LOCATOR_LEN)
            && bytes.get(locator_pos..locator_pos + 4) == Some(&ZIP64_LOCATOR_SIG)
            && let Some(z64_off_u64) = read_u64_le(bytes, locator_pos + 8)
        {
            if let Ok(z64_off) = usize::try_from(z64_off_u64)
                && z64_off
                    .checked_add(ZIP64_EOCD_MIN_LEN)
                    .is_some_and(|end| end <= pos)
                && bytes.get(z64_off..z64_off + 4) == Some(&ZIP64_EOCD_SIG)
            {
                let (Some(z64_disk), Some(z64_total), Some(z64_cd_size), Some(z64_cd_offset)) = (
                    read_u64_le(bytes, z64_off + 24),
                    read_u64_le(bytes, z64_off + 32),
                    read_u64_le(bytes, z64_off + 40),
                    read_u64_le(bytes, z64_off + 48),
                ) else {
                    return Err(ScenarioError::new(
                        ErrorCode::ParseError,
                        "corrupt ZIP64 end of central directory",
                    ));
                };
                let max_entries_u64 = MAX_ARCHIVE_ENTRIES as u64;
                if z64_disk > max_entries_u64 || z64_total > max_entries_u64 {
                    return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
                }
                if (disk_entries != ZIP_U16_SENTINEL
                    && usize::from(disk_entries) > MAX_ARCHIVE_ENTRIES)
                    || (total_entries != ZIP_U16_SENTINEL
                        && usize::from(total_entries) > MAX_ARCHIVE_ENTRIES)
                {
                    return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
                }
                if total_entries == ZIP_U16_SENTINEL {
                    resolved_total_entries = z64_total;
                }
                if std_cd_size == ZIP_U32_SENTINEL {
                    resolved_cd_size = z64_cd_size;
                }
                if std_cd_offset == ZIP_U32_SENTINEL {
                    resolved_cd_offset = z64_cd_offset;
                }
                found_zip64 = true;
            } else if is_exact_tail
                && (disk_entries == ZIP_U16_SENTINEL
                    || total_entries == ZIP_U16_SENTINEL
                    || std_cd_size == ZIP_U32_SENTINEL
                    || std_cd_offset == ZIP_U32_SENTINEL)
            {
                return Err(ScenarioError::new(
                    ErrorCode::ParseError,
                    "corrupt ZIP64 end of central directory",
                ));
            }
        }

        let cd_bounds_fit_before_eocd = usize::try_from(resolved_cd_offset)
            .ok()
            .and_then(|off| {
                usize::try_from(resolved_cd_size)
                    .ok()
                    .and_then(|sz| off.checked_add(sz))
            })
            .is_some_and(|cd_end| cd_end <= pos);

        // Enforce entry count cap on every plausible candidate (`cd_bounds_fit_before_eocd`,
        // ZIP64-backed, or exact-tail EOCD) before `ZipArchive` can ever allocate for it.
        if found_zip64 || cd_bounds_fit_before_eocd || is_exact_tail {
            if !found_zip64
                && (usize::from(disk_entries) > MAX_ARCHIVE_ENTRIES
                    || usize::from(total_entries) > MAX_ARCHIVE_ENTRIES)
            {
                return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
            }

            let expected_entries = usize::try_from(resolved_total_entries)
                .map_err(|_| ScenarioError::from_code(ErrorCode::EntryLimitExceeded))?;
            if expected_entries > MAX_ARCHIVE_ENTRIES {
                return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
            }

            if cd_bounds_fit_before_eocd {
                if expected_entries == 0 {
                    if is_exact_tail && is_single_disk && pos == 0 && resolved_cd_size == 0 {
                        return Ok(());
                    }
                } else {
                    let cd_valid = scan_raw_cd_for_duplicates(
                        bytes,
                        resolved_cd_offset,
                        resolved_cd_size,
                        expected_entries,
                    )?;
                    // Stop scanning ONLY once we have validated a genuine single-disk exact-tail
                    // EOCD whose Central Directory parses cleanly (so `ZipArchive` will open it
                    // directly and never fall back to earlier bytes).
                    if is_exact_tail && is_single_disk && cd_valid {
                        return Ok(());
                    }
                }
            }
        }
    }

    if !found_any_candidate {
        return Err(ScenarioError::new(
            ErrorCode::ParseError,
            "invalid or corrupt ZIP archive",
        ));
    }

    Ok(())
}

/// Scans raw Central Directory headers to reject exact duplicate filenames before `ZipArchive`
/// can silently deduplicate them. Returns `Ok(true)` if all `expected_entries` CDH records parsed
/// cleanly within `cd_offset..cd_offset + cd_size`, or `Ok(false)` if this candidate's CD was not
/// a valid Central Directory.
fn scan_raw_cd_for_duplicates(
    bytes: &[u8],
    cd_offset_u64: u64,
    cd_size_u64: u64,
    expected_entries: usize,
) -> Result<bool, ScenarioError> {
    let Ok(cd_offset) = usize::try_from(cd_offset_u64) else {
        return Ok(false);
    };
    let Ok(cd_size) = usize::try_from(cd_size_u64) else {
        return Ok(false);
    };
    let Some(cd_end) = cd_offset.checked_add(cd_size) else {
        return Ok(false);
    };
    let Some(cd_slice) = bytes.get(cd_offset..cd_end) else {
        return Ok(false);
    };

    let mut seen_raw_names: BTreeSet<&[u8]> = BTreeSet::new();
    let mut cursor: usize = 0;

    for _ in 0..expected_entries {
        if cursor
            .checked_add(ZIP_CDH_MIN_LEN)
            .is_none_or(|end| end > cd_slice.len())
        {
            return Ok(false);
        }
        if cd_slice.get(cursor..cursor + 4) != Some(&ZIP_CDH_SIG) {
            return Ok(false);
        }
        let (Some(name_len), Some(extra_len), Some(comment_len)) = (
            read_u16_le(cd_slice, cursor + 28),
            read_u16_le(cd_slice, cursor + 30),
            read_u16_le(cd_slice, cursor + 32),
        ) else {
            return Ok(false);
        };
        let name_start = cursor + ZIP_CDH_MIN_LEN;
        let Some(name_end) = name_start.checked_add(usize::from(name_len)) else {
            return Ok(false);
        };
        let Some(next_cursor) = name_end
            .checked_add(usize::from(extra_len))
            .and_then(|v| v.checked_add(usize::from(comment_len)))
        else {
            return Ok(false);
        };
        if next_cursor > cd_slice.len() {
            return Ok(false);
        }
        let Some(raw_name_bytes) = cd_slice.get(name_start..name_end) else {
            return Ok(false);
        };

        if !seen_raw_names.insert(raw_name_bytes) {
            let raw_str = std::str::from_utf8(raw_name_bytes)
                .map_err(|_| ScenarioError::from_code(ErrorCode::PathInvalid))?;
            let candidate = raw_str.strip_suffix('/').unwrap_or(raw_str);
            let norm = validate_rel_path(candidate)?;
            return Err(ScenarioError::from_code(ErrorCode::DuplicateEntry).with_file(norm));
        }

        cursor = next_cursor;
    }

    Ok(true)
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let slice = bytes.get(offset..end)?;
    let arr: [u8; 2] = slice.try_into().ok()?;
    Some(u16::from_le_bytes(arr))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Option<u64> {
    let end = offset.checked_add(8)?;
    let slice = bytes.get(offset..end)?;
    let arr: [u8; 8] = slice.try_into().ok()?;
    Some(u64::from_le_bytes(arr))
}

/// Reads a single ZIP file entry strictly bounded by `cap` (`Read::take(cap + 1)`) without
/// trusting untrusted header `uncompressed_size` (`REV-003`, `REV-018`).
///
/// When `zip 9.9` aborts early with `InvalidData` because a ZIP bomb spoofed a smaller
/// `uncompressed_size` in its header, probes the raw stream into `io::sink()` bounded by `cap + 1`
/// (zero heap allocation) so oversized payloads still report `ErrorCode::SizeLimitExceeded`.
fn read_zip_file_bounded(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    idx: usize,
    cap: u64,
    norm_path: &str,
) -> Result<Vec<u8>, ScenarioError> {
    let (compression, compressed_size, io_err_kind) = {
        let mut entry = archive.by_index(idx).map_err(map_zip_error)?;
        let compression = entry.compression();
        let compressed_size = entry.compressed_size();
        let mut buf = Vec::new();
        let limit = cap.saturating_add(1);
        match (&mut entry).take(limit).read_to_end(&mut buf) {
            Ok(_) => {
                if (buf.len() as u64) > cap {
                    return Err(
                        ScenarioError::from_code(ErrorCode::SizeLimitExceeded).with_file(norm_path)
                    );
                }
                return Ok(buf);
            }
            Err(io_err) => (compression, compressed_size, io_err.kind()),
        }
    };

    if io_err_kind == io::ErrorKind::InvalidData {
        match compression {
            zip::CompressionMethod::Stored => {
                if compressed_size > cap {
                    return Err(
                        ScenarioError::from_code(ErrorCode::SizeLimitExceeded).with_file(norm_path)
                    );
                }
            }
            zip::CompressionMethod::Deflated => {
                if let Ok(raw) = archive.by_index_raw(idx) {
                    let mut limited =
                        flate2::read::DeflateDecoder::new(raw).take(cap.saturating_add(1));
                    if let Ok(inflated) = io::copy(&mut limited, &mut io::sink())
                        && inflated > cap
                    {
                        return Err(ScenarioError::from_code(ErrorCode::SizeLimitExceeded)
                            .with_file(norm_path));
                    }
                }
            }
            _ => {}
        }
    }

    Err(ScenarioError::new(
        ErrorCode::ParseError,
        "failed to decompress ZIP archive entry",
    )
    .with_file(norm_path))
}

/// Reads at most `cap` bytes from `reader` using `Read::take(cap + 1)` without trusting any
/// untrusted header size (`REV-003`).
#[cfg(not(target_arch = "wasm32"))]
fn read_bounded<R: Read>(
    reader: &mut R,
    cap: u64,
    validated_file: Option<&str>,
    read_err_code: ErrorCode,
) -> Result<Vec<u8>, ScenarioError> {
    let mut buf = Vec::new();
    let limit = cap.saturating_add(1);
    reader.take(limit).read_to_end(&mut buf).map_err(|_| {
        let err = match read_err_code {
            ErrorCode::IoError => {
                ScenarioError::new(ErrorCode::IoError, "failed to read scenario file")
            }
            _ => ScenarioError::new(
                ErrorCode::ParseError,
                "failed to decompress ZIP archive entry",
            ),
        };
        match validated_file {
            Some(file) => err.with_file(file),
            None => err,
        }
    })?;

    if (buf.len() as u64) > cap {
        let err = ScenarioError::from_code(ErrorCode::SizeLimitExceeded);
        return Err(match validated_file {
            Some(file) => err.with_file(file),
            None => err,
        });
    }

    Ok(buf)
}

/// Verifies that a ZIP directory entry stream yields zero decompressed bytes.
fn verify_empty_stream<R: Read>(reader: &mut R, norm_dir: &str) -> Result<(), ScenarioError> {
    let mut probe = Vec::new();
    reader.take(1).read_to_end(&mut probe).map_err(|_| {
        ScenarioError::new(ErrorCode::ParseError, "failed to read ZIP directory entry")
            .with_file(norm_dir)
    })?;
    if !probe.is_empty() {
        return Err(ScenarioError::new(
            ErrorCode::ParseError,
            "ZIP directory entry must have zero payload size",
        )
        .with_file(norm_dir));
    }
    Ok(())
}

/// Maps `zip::result::ZipError` to a fixed non-reflecting `ScenarioError` (`REV-071`).
fn map_zip_error(err: zip::result::ZipError) -> ScenarioError {
    match err {
        zip::result::ZipError::UnsupportedArchive(_) => ScenarioError::new(
            ErrorCode::UnsupportedFormat,
            "unsupported ZIP archive feature or compression method",
        ),
        _ => ScenarioError::new(ErrorCode::ParseError, "invalid or corrupt ZIP archive"),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn normalize_path_for_lstat(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::{Component, PathBuf};

    let mut comps: Vec<Component<'_>> = path.components().collect();
    while comps.len() > 1 && matches!(comps.last(), Some(Component::CurDir)) {
        comps.pop();
    }
    comps.into_iter().collect::<PathBuf>()
}

#[cfg(all(not(target_arch = "wasm32"), windows))]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
fn is_reparse_point(_meta: &std::fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::{PackSource, precheck_zip_eocd_entry_count, validate_rel_path};
    use crate::MAX_ARCHIVE_ENTRIES;
    use crate::error::ErrorCode;

    fn build_zip(entries: &[(&str, &[u8], Option<u32>, bool)]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            for &(name, data, mode, is_dir) in entries {
                let mut opts =
                    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
                if let Some(m) = mode {
                    opts = opts.unix_permissions(m);
                }
                if is_dir {
                    writer.add_directory(name, opts).unwrap();
                } else {
                    writer.start_file(name, opts).unwrap();
                    writer.write_all(data).unwrap();
                }
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn validate_rel_path_rejects_disallowed_forms_without_reflection() {
        let bad_paths = [
            "",
            "/map.json",
            "map.json/",
            "a//b.json",
            ".",
            "..",
            "a/./b.json",
            "a/../b.json",
            "a\\b.json",
            "C:/map.json",
            "https://user:sk-canary@host/v1",
            "bad\0name.json",
            "bad\x1bname.json",
            "bad\x7fname.json",
            "bad\nname.json",
        ];
        for bad in bad_paths {
            let err = validate_rel_path(bad).unwrap_err();
            assert_eq!(err.code, ErrorCode::PathInvalid, "path={bad:?}");
            assert!(err.file.is_none(), "must not reflect raw path {bad:?}");
            assert!(!err.to_string().contains("sk-canary"));
        }

        assert_eq!(validate_rel_path("map.json").unwrap(), "map.json");
        assert_eq!(
            validate_rel_path("assets/ui/atlas.png").unwrap(),
            "assets/ui/atlas.png"
        );
    }

    #[test]
    fn zip_directory_entries_and_prefix_and_case_collisions() {
        // Valid directory entry + child file.
        let ok_zip = build_zip(&[
            ("scenario.toml", b"ok", None, false),
            ("assets/", b"", None, true),
            ("assets/ui.png", b"png", None, false),
        ]);
        let src = PackSource::from_zip_bytes(&ok_zip).unwrap();
        assert!(src.contains_file("scenario.toml"));
        assert!(src.contains_file("assets/ui.png"));
        assert!(!src.contains_file("assets"));
        assert_eq!(src.file_count(), 2);

        // Double trailing slash directory entry (`REV-054`).
        let mut raw_bad_dir = Cursor::new(Vec::new());
        {
            let mut w = ZipWriter::new(&mut raw_bad_dir);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            w.start_file("scenario.toml", opts).unwrap();
            w.write_all(b"ok").unwrap();
            w.start_file("assets//", opts).unwrap();
            w.finish().unwrap();
        }
        let err = PackSource::from_zip_bytes(&raw_bad_dir.into_inner()).unwrap_err();
        assert_eq!(err.code, ErrorCode::PathInvalid);

        // File vs directory path prefix collision (`assets` vs `assets/ui.png`) in both orders.
        let collide1 = build_zip(&[
            ("scenario.toml", b"ok", None, false),
            ("assets", b"file", None, false),
            ("assets/ui.png", b"png", None, false),
        ]);
        assert_eq!(
            PackSource::from_zip_bytes(&collide1).unwrap_err().code,
            ErrorCode::PathInvalid
        );

        let collide2 = build_zip(&[
            ("scenario.toml", b"ok", None, false),
            ("assets/ui.png", b"png", None, false),
            ("assets", b"file", None, false),
        ]);
        assert_eq!(
            PackSource::from_zip_bytes(&collide2).unwrap_err().code,
            ErrorCode::PathInvalid
        );

        // Case collision across files and directory prefixes.
        let case_zip = build_zip(&[
            ("scenario.toml", b"ok", None, false),
            ("Map.json", b"{}", None, false),
            ("map.json", b"{}", None, false),
        ]);
        assert_eq!(
            PackSource::from_zip_bytes(&case_zip).unwrap_err().code,
            ErrorCode::CaseCollision
        );

        let dir_case_zip = build_zip(&[
            ("scenario.toml", b"ok", None, false),
            ("Assets/a.png", b"1", None, false),
            ("assets/b.png", b"2", None, false),
        ]);
        assert_eq!(
            PackSource::from_zip_bytes(&dir_case_zip).unwrap_err().code,
            ErrorCode::CaseCollision
        );

        // Symlink rejection.
        let mut symlink_buf = Cursor::new(Vec::new());
        {
            let mut w = ZipWriter::new(&mut symlink_buf);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            w.start_file("scenario.toml", opts).unwrap();
            w.write_all(b"ok").unwrap();
            w.add_symlink("link.json", "target.json", opts).unwrap();
            w.finish().unwrap();
        }
        assert_eq!(
            PackSource::from_zip_bytes(&symlink_buf.into_inner())
                .unwrap_err()
                .code,
            ErrorCode::SymlinkRejected
        );
    }

    #[test]
    fn zip_manifest_gate_runs_before_inflating_remaining_entries() {
        // Put a corrupt-CRC or unsupported entry alongside a gated manifest:
        // failing inside `validate_manifest` must abort BEFORE Pass 3 touches the other entry.
        let mut bytes = build_zip(&[
            ("scenario.toml", b"bad_version", None, false),
            ("other.json", b"payload_that_gets_corrupted", None, false),
        ]);
        // Corrupt the compressed stream of `other.json` without corrupting its local/CD headers
        // or `scenario.toml`. Find `other.json` payload or just verify the gate error wins.
        // Even simpler: corrupt the CRC32 in `other.json`'s central/local header? Wait —
        // let's directly tamper with the last byte of `other.json`'s payload!
        if let Some(pos) = bytes
            .windows(b"other.json".len())
            .position(|w| w == b"other.json")
        {
            let payload_byte_idx = pos + b"other.json".len() + 2;
            if let Some(slot) = bytes.get_mut(payload_byte_idx) {
                *slot ^= 0xFF;
            }
        }
        // Without gate rejection, inflating `other.json` fails with ParseError (corrupt stream).
        assert_eq!(
            PackSource::from_zip_bytes(&bytes).unwrap_err().code,
            ErrorCode::ParseError
        );
        // With gate rejection, `VersionMismatch` fires BEFORE `other.json` is inflated!
        let err = PackSource::from_zip_bytes_with_manifest_gate(&bytes, |path, data| {
            assert_eq!(path, "scenario.toml");
            assert_eq!(data, b"bad_version");
            Err(crate::error::ScenarioError::from_code(
                ErrorCode::VersionMismatch,
            ))
        })
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::VersionMismatch);
    }

    #[test]
    fn zip_eocd_and_zip64_eocd_precheck_rejects_excess_entries() {
        // Minimal crafted 22-byte standard EOCD claiming MAX_ARCHIVE_ENTRIES + 1 entries.
        let mut eocd = [0u8; 22];
        eocd[0..4].copy_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        let over = (MAX_ARCHIVE_ENTRIES as u16) + 1;
        eocd[8..10].copy_from_slice(&over.to_le_bytes());
        eocd[10..12].copy_from_slice(&over.to_le_bytes());
        assert_eq!(
            precheck_zip_eocd_entry_count(&eocd).unwrap_err().code,
            ErrorCode::EntryLimitExceeded
        );

        // Minimal crafted ZIP64 EOCD + Locator + EOCD claiming u64::MAX entries.
        let mut z64 = vec![0u8; 56 + 20 + 22];
        // ZIP64 EOCD at offset 0
        z64[0..4].copy_from_slice(&[0x50, 0x4b, 0x06, 0x06]);
        z64[24..32].copy_from_slice(&(u64::MAX).to_le_bytes());
        z64[32..40].copy_from_slice(&(u64::MAX).to_le_bytes());
        // ZIP64 Locator at offset 56
        z64[56..60].copy_from_slice(&[0x50, 0x4b, 0x06, 0x07]);
        z64[64..72].copy_from_slice(&0u64.to_le_bytes());
        // Standard EOCD at offset 76 with 0xFFFF sentinel
        z64[76..80].copy_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        z64[84..86].copy_from_slice(&0xFFFFu16.to_le_bytes());
        z64[86..88].copy_from_slice(&0xFFFFu16.to_le_bytes());
        assert_eq!(
            precheck_zip_eocd_entry_count(&z64).unwrap_err().code,
            ErrorCode::EntryLimitExceeded
        );
    }

    #[test]
    fn zip_rejects_directory_entry_with_nonzero_payload() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut w = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            w.start_file("scenario.toml", opts).unwrap();
            w.write_all(b"ok").unwrap();
            w.start_file("assets/", opts).unwrap();
            w.write_all(b"illegal_payload").unwrap();
            w.finish().unwrap();
        }
        let err = PackSource::from_zip_bytes(&cursor.into_inner()).unwrap_err();
        assert_eq!(err.code, ErrorCode::ParseError);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn from_dir_ingests_nested_files_and_rejects_invalid_roots() {
        let base =
            std::env::temp_dir().join(format!("open_hex_source_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sub")).unwrap();
        std::fs::write(base.join("scenario.toml"), b"manifest").unwrap();
        std::fs::write(base.join("sub").join("map.json"), b"{}").unwrap();

        let src = PackSource::from_dir(&base).unwrap();
        assert_eq!(src.file_count(), 2);
        assert_eq!(src.get("scenario.toml"), Some(b"manifest".as_slice()));
        assert_eq!(src.get("sub/map.json"), Some(b"{}".as_slice()));

        // Regular file as root -> IoError.
        let file_err = PackSource::from_dir(&base.join("scenario.toml")).unwrap_err();
        assert_eq!(file_err.code, ErrorCode::IoError);

        // Missing root -> IoError.
        let missing_err = PackSource::from_dir(&base.join("does_not_exist")).unwrap_err();
        assert_eq!(missing_err.code, ErrorCode::IoError);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn zip_rejects_spoofed_uncompressed_size_and_raw_duplicate_cd_entries() {
        // 1. 64 MiB + 4 KiB deflated file with LFH + CDH uncompressed_size patched to 16 -> SizeLimitExceeded.
        let mut bloated = vec![b' '; (crate::MAX_SINGLE_FILE_BYTES as usize) + 4_096];
        let n = bloated.len();
        bloated[n - 2..].copy_from_slice(b"{}");

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut w = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            w.start_file("scenario.toml", opts).unwrap();
            w.write_all(b"ok").unwrap();
            w.start_file("data/map.json", opts).unwrap();
            w.write_all(&bloated).unwrap();
            w.finish().unwrap();
        }
        let mut zip_bytes = cursor.into_inner();
        let needle = b"data/map.json";
        let lfh = zip_bytes
            .windows(4)
            .enumerate()
            .find(|&(i, w)| {
                w == [0x50, 0x4b, 0x03, 0x04]
                    && zip_bytes.get(i + 30..i + 30 + needle.len()) == Some(needle.as_slice())
            })
            .unwrap()
            .0;
        let cdh = zip_bytes
            .windows(4)
            .enumerate()
            .find(|&(i, w)| {
                w == [0x50, 0x4b, 0x01, 0x02]
                    && zip_bytes.get(i + 46..i + 46 + needle.len()) == Some(needle.as_slice())
            })
            .unwrap()
            .0;
        let spoofed = 16u32.to_le_bytes();
        zip_bytes[lfh + 22..lfh + 26].copy_from_slice(&spoofed);
        zip_bytes[cdh + 24..cdh + 28].copy_from_slice(&spoofed);

        let err = PackSource::from_zip_bytes(&zip_bytes).unwrap_err();
        assert_eq!(err.code, ErrorCode::SizeLimitExceeded);

        // 2. Spoofed small uncompressed_size whose actual payload is still <= cap -> ParseError.
        let mut small_cursor = Cursor::new(Vec::new());
        {
            let mut w = ZipWriter::new(&mut small_cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            w.start_file("scenario.toml", opts).unwrap();
            w.write_all(b"ok").unwrap();
            w.start_file("data/map.json", opts).unwrap();
            w.write_all(&[b'a'; 128]).unwrap();
            w.finish().unwrap();
        }
        let mut small_bytes = small_cursor.into_inner();
        let lfh = small_bytes
            .windows(4)
            .enumerate()
            .find(|&(i, w)| {
                w == [0x50, 0x4b, 0x03, 0x04]
                    && small_bytes.get(i + 30..i + 30 + needle.len()) == Some(needle.as_slice())
            })
            .unwrap()
            .0;
        let cdh = small_bytes
            .windows(4)
            .enumerate()
            .find(|&(i, w)| {
                w == [0x50, 0x4b, 0x01, 0x02]
                    && small_bytes.get(i + 46..i + 46 + needle.len()) == Some(needle.as_slice())
            })
            .unwrap()
            .0;
        small_bytes[lfh + 22..lfh + 26].copy_from_slice(&spoofed);
        small_bytes[cdh + 24..cdh + 28].copy_from_slice(&spoofed);
        assert_eq!(
            PackSource::from_zip_bytes(&small_bytes).unwrap_err().code,
            ErrorCode::ParseError
        );

        // 3. Raw-patched duplicate Central Directory entry -> DuplicateEntry (not silently deduplicated).
        let mut dup_cursor = Cursor::new(Vec::new());
        {
            let mut w = ZipWriter::new(&mut dup_cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            w.start_file("scenario.toml", opts).unwrap();
            w.write_all(b"ok").unwrap();
            w.start_file("data/map.json", opts).unwrap();
            w.write_all(b"{}").unwrap();
            w.start_file("data/map.jsoX", opts).unwrap();
            w.write_all(b"{}").unwrap();
            w.finish().unwrap();
        }
        let mut dup_bytes = dup_cursor.into_inner();
        let pat = b"data/map.jsoX";
        for i in 0..dup_bytes.len().saturating_sub(pat.len()) {
            if &dup_bytes[i..i + pat.len()] == pat {
                dup_bytes[i + pat.len() - 1] = b'n';
            }
        }
        let err = PackSource::from_zip_bytes(&dup_bytes).unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateEntry);
        assert_eq!(err.file.as_deref(), Some("data/map.json"));

        // 4. 1-byte prepended prefix before duplicate-entry ZIP must NOT succeed (`BLOCKER-1`).
        let mut prefixed = Vec::with_capacity(dup_bytes.len() + 1);
        prefixed.push(0x00);
        prefixed.extend_from_slice(&dup_bytes);
        let prefix_err = PackSource::from_zip_bytes(&prefixed).unwrap_err();
        assert!(matches!(
            prefix_err.code,
            ErrorCode::ParseError | ErrorCode::DuplicateEntry
        ));

        // 5. Trailing 22-byte fake EOCD must NOT mask earlier duplicate-entry or >1024-entry EOCD.
        let mut fake_eocd = [0u8; 22];
        fake_eocd[0..4].copy_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        fake_eocd[8..10].copy_from_slice(&1u16.to_le_bytes());
        fake_eocd[10..12].copy_from_slice(&1u16.to_le_bytes());
        fake_eocd[16..20].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());

        let mut dup_with_fake = dup_bytes.clone();
        dup_with_fake.extend_from_slice(&fake_eocd);
        assert_eq!(
            PackSource::from_zip_bytes(&dup_with_fake).unwrap_err().code,
            ErrorCode::DuplicateEntry
        );

        let mut huge_eocd_with_fake = vec![0u8; 44];
        huge_eocd_with_fake[0..4].copy_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        let over = (MAX_ARCHIVE_ENTRIES as u16) + 1;
        huge_eocd_with_fake[8..10].copy_from_slice(&over.to_le_bytes());
        huge_eocd_with_fake[10..12].copy_from_slice(&over.to_le_bytes());
        huge_eocd_with_fake[22..44].copy_from_slice(&fake_eocd);
        assert_eq!(
            precheck_zip_eocd_entry_count(&huge_eocd_with_fake)
                .unwrap_err()
                .code,
            ErrorCode::EntryLimitExceeded
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn normalize_path_for_lstat_strips_trailing_separators_and_dot() {
        use std::path::Path;

        assert_eq!(
            super::normalize_path_for_lstat(Path::new("my_link/")),
            Path::new("my_link")
        );
        assert_eq!(
            super::normalize_path_for_lstat(Path::new("my_link/.")),
            Path::new("my_link")
        );
        assert_eq!(
            super::normalize_path_for_lstat(Path::new("my_link/./.")),
            Path::new("my_link")
        );
        assert_eq!(
            super::normalize_path_for_lstat(Path::new(".")),
            Path::new(".")
        );
        #[cfg(windows)]
        {
            assert_eq!(
                super::normalize_path_for_lstat(Path::new(r"C:\tmp\my_link\")),
                Path::new(r"C:\tmp\my_link")
            );
            assert_eq!(
                super::normalize_path_for_lstat(Path::new(r"\\?\C:\tmp\my_link\.")),
                Path::new(r"\\?\C:\tmp\my_link")
            );
        }
    }
}

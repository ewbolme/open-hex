//! In-memory `PackSource` ingestion (directory and `.openhex`/`.zip`) and path containment.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Cursor, Read};

use zip::ZipArchive;

use crate::error::{ErrorCode, ScenarioError};
use crate::{
    MAX_ARCHIVE_COMPRESSED_BYTES, MAX_ARCHIVE_ENTRIES, MAX_REL_PATH_BYTES, MAX_REL_PATH_SEGMENTS,
    MAX_SINGLE_FILE_BYTES, MAX_TOTAL_DECOMPRESSED_BYTES,
};

/// Optional root metadata filenames allowlisted alongside manifest/domain/asset files.
pub(crate) const ROOT_METADATA_ALLOWLIST: &[&str] = &["LICENSE", "NOTICE", "README.md"];
/// Canonical TOML root manifest filename.
pub(crate) const MANIFEST_TOML: &str = "scenario.toml";
/// Canonical JSON root manifest filename.
pub(crate) const MANIFEST_JSON: &str = "scenario.json";

/// ZIP End of Central Directory (EOCD) record 4-byte signature (`PK\x05\x06`).
const ZIP_EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
/// ZIP Central Directory Header (CDH) 4-byte signature (`PK\x01\x02`).
const ZIP_CDH_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
/// ZIP64 End of Central Directory Locator 4-byte signature (`PK\x06\x07`).
const ZIP64_LOCATOR_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x07];
/// ZIP64 End of Central Directory record 4-byte signature (`PK\x06\x06`).
const ZIP64_EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x06, 0x06];

const ZIP_EOCD_MIN_LEN: usize = 22;
const ZIP_CDH_MIN_LEN: usize = 46;
const ZIP_MAX_COMMENT_LEN: usize = 65_535;
const ZIP64_LOCATOR_LEN: usize = 20;
const ZIP64_EOCD_MIN_LEN: usize = 56;
const ZIP64_EOCD_HEADER_LEN: usize = 12;
const ZIP64_EOCD_MIN_RECORD_SIZE: u64 = 44;
const ZIP_U16_SENTINEL: u16 = 0xFFFF;
const ZIP_U32_SENTINEL: u32 = 0xFFFF_FFFF;

/// Cumulative cap on Central Directory headers inspected across all candidate EOCDs (`CODE-002`).
///
/// Permits up to two full `MAX_ARCHIVE_ENTRIES` scans (for example, a trailing decoy EOCD
/// preceding a genuine full archive EOCD) while bounding worst-case pre-scan work linearly.
const MAX_PRECHECK_CDHS_SCANNED: usize = MAX_ARCHIVE_ENTRIES * 2;

/// POSIX `st_mode` bitmask and entry-type constants stored in ZIP Unix external attributes.
const UNIX_FILE_TYPE_MASK: u32 = 0o170_000;
const UNIX_REGULAR_FILE_TYPE: u32 = 0o100_000;
const UNIX_DIRECTORY_TYPE: u32 = 0o040_000;

/// Returns `true` for control, separator, drive-prefix, Unicode Bidi, or invisible format
/// characters forbidden in pack-relative paths (`CINV-5`, `REV-055`, `CODE-001`).
fn is_disallowed_rel_path_char(ch: char) -> bool {
    ch.is_control()
        || ch == '\\'
        || ch == ':'
        || matches!(
            ch,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Validates and normalizes a pack-relative forward-slash path (`CINV-5`, `REV-014`, `REV-037`).
///
/// Enforces `MAX_REL_PATH_BYTES` and `MAX_REL_PATH_SEGMENTS` (`CODE-001`) and rejects empty
/// strings, leading/trailing `/`, empty segments (`a//b`), ASCII/C1 control characters, Unicode
/// Bidi override/isolate and zero-width/BOM characters, `\`, `:`, NUL bytes, and `.` / `..`
/// segments without ever reflecting the rejected input (`REV-048`, `REV-071`).
pub(crate) fn validate_rel_path(raw_path: &str) -> Result<String, ScenarioError> {
    if raw_path.is_empty()
        || raw_path.len() > MAX_REL_PATH_BYTES
        || raw_path.starts_with('/')
        || raw_path.ends_with('/')
    {
        return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
    }

    if raw_path.contains('\\') {
        return Err(ScenarioError::new(
            ErrorCode::PathInvalid,
            "invalid relative path: backslash separators are not allowed (use forward slashes or build archives with 'open-hex-scenario pack')",
        ));
    }

    if raw_path.chars().any(is_disallowed_rel_path_char) {
        return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
    }

    let mut segment_count: usize = 0;
    for segment in raw_path.split('/') {
        segment_count = segment_count.saturating_add(1);
        if segment == "." || segment == ".." {
            return Err(ScenarioError::new(
                ErrorCode::PathInvalid,
                "invalid relative path: '.' and '..' path segments are not allowed (avoid archiving '.' directly or build archives with 'open-hex-scenario pack')",
            ));
        }
        if segment_count > MAX_REL_PATH_SEGMENTS || segment.is_empty() {
            return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
        }
    }

    Ok(raw_path.to_owned())
}

/// Target-agnostic in-memory snapshot of all validated regular files in a scenario pack.
#[derive(Debug, Clone)]
pub(crate) struct PackSource {
    files: BTreeMap<String, Vec<u8>>,
    all_file_paths: BTreeSet<String>,
}

/// Metadata index produced by Pass 1 of ZIP ingestion before any payload is decompressed.
struct ZipEntryIndex {
    manifest_entry_index: usize,
    manifest_path: String,
    dir_entries: Vec<(usize, String)>,
    file_entries: Vec<(usize, String)>,
}

impl PackSource {
    /// Constructs a `PackSource` from already-validated `(normalized_rel_path, bytes)` entries.
    pub(crate) fn from_verified_files(files: BTreeMap<String, Vec<u8>>) -> Self {
        let all_file_paths = files.keys().cloned().collect();
        Self {
            files,
            all_file_paths,
        }
    }

    /// Ingests a `.openhex` / `.zip` archive from memory, inflating and validating the root
    /// manifest via `validate_manifest` BEFORE inflating remaining entries (`REV-090`).
    pub(crate) fn from_zip_bytes_with_manifest_gate<F>(
        archive_bytes: &[u8],
        validate_manifest: F,
    ) -> Result<Self, ScenarioError>
    where
        F: FnOnce(&str, &[u8]) -> Result<(), ScenarioError>,
    {
        if archive_bytes.len() > MAX_ARCHIVE_COMPRESSED_BYTES {
            return Err(ScenarioError::from_code(ErrorCode::SizeLimitExceeded));
        }

        // Pre-check ALL ZIP / ZIP64 EOCD candidates (`<= MAX_ARCHIVE_ENTRIES`) and raw Central
        // Directory duplicate/oversized names BEFORE calling `ZipArchive::with_config` (`REV-003`).
        precheck_zip_eocd_entry_count(archive_bytes)?;

        // Reject prepended-prefix archives (`ArchiveOffset::Known(0)`) so `ZipArchive` cannot
        // desynchronize from EOCD/CD bounds checks.
        let zip_config = zip::read::Config {
            archive_offset: zip::read::ArchiveOffset::Known(0),
        };
        let mut archive = ZipArchive::with_config(zip_config, Cursor::new(archive_bytes))
            .map_err(map_zip_error)?;
        if archive.len() > MAX_ARCHIVE_ENTRIES {
            return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
        }
        if archive.has_duplicate_names() {
            return Err(ScenarioError::from_code(ErrorCode::DuplicateEntry));
        }

        // Pass 1: inspect metadata of every entry WITHOUT decompressing payloads.
        let entry_index = index_zip_entries(&mut archive)?;

        // Pass 2: inflate ONLY the root manifest with bounded `Read::take` and run the gate.
        let mut total_decompressed: u64 = 0;
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();

        {
            let manifest_cap = MAX_SINGLE_FILE_BYTES.min(MAX_TOTAL_DECOMPRESSED_BYTES);
            let manifest_bytes = read_zip_file_bounded(
                &mut archive,
                entry_index.manifest_entry_index,
                manifest_cap,
                &entry_index.manifest_path,
            )?;
            total_decompressed = total_decompressed.saturating_add(manifest_bytes.len() as u64);
            validate_manifest(&entry_index.manifest_path, &manifest_bytes)?;
            files.insert(entry_index.manifest_path, manifest_bytes);
        }

        // Pass 3: verify ZIP directory entries inflate to 0 bytes, then inflate remaining files.
        for (dir_entry_index, normalized_dir) in entry_index.dir_entries {
            let mut dir_entry = archive.by_index(dir_entry_index).map_err(map_zip_error)?;
            verify_empty_stream(&mut dir_entry, &normalized_dir)?;
        }

        for (file_entry_index, normalized_path) in entry_index.file_entries {
            if file_entry_index == entry_index.manifest_entry_index {
                continue;
            }
            let remaining_budget = MAX_TOTAL_DECOMPRESSED_BYTES.saturating_sub(total_decompressed);
            let max_entry_bytes = MAX_SINGLE_FILE_BYTES.min(remaining_budget);
            let file_bytes = read_zip_file_bounded(
                &mut archive,
                file_entry_index,
                max_entry_bytes,
                &normalized_path,
            )?;
            total_decompressed = total_decompressed.saturating_add(file_bytes.len() as u64);
            files.insert(normalized_path, file_bytes);
        }

        Ok(Self::from_verified_files(files))
    }

    /// Native-only ingestion of an unpacked scenario directory into an in-memory `PackSource`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn from_dir(root: &std::path::Path) -> Result<Self, ScenarioError> {
        use std::fs;

        // Strip trailing path separators and trailing `.` components before `symlink_metadata`
        // so `load_from_dir("link/")` or `load_from_dir("link/.")` cannot dereference a symlink
        // or Windows NTFS junction (`REV-014`, `CODE-004`).
        let normalized_root = normalize_path_for_lstat(root);
        let root_metadata = fs::symlink_metadata(&normalized_root).map_err(|_| {
            ScenarioError::new(ErrorCode::IoError, "failed to read scenario directory")
        })?;
        if is_symlink_or_reparse(&root_metadata) {
            return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
        }
        if !root_metadata.file_type().is_dir() {
            return Err(ScenarioError::new(
                ErrorCode::IoError,
                "scenario directory path is not a directory",
            ));
        }

        // Bounded iterative BFS worklist (`REV-014`, zero recursion).
        let mut ingestion = DirIngestionState::new(normalized_root);
        while let Some((dir_path, dir_rel_path)) = ingestion.worklist.pop_front() {
            let remaining_slots = MAX_ARCHIVE_ENTRIES.saturating_sub(ingestion.entry_count);
            let sorted_entries =
                read_sorted_dir_entries(&dir_path, &dir_rel_path, remaining_slots)?;
            for (entry_name, child_path) in sorted_entries {
                ingestion.ingest_dir_entry(&dir_rel_path, entry_name, child_path)?;
            }
        }

        Ok(Self::from_verified_files(ingestion.files))
    }

    /// Moves and evicts the byte buffer for `rel_path` without cloning (`REV-003`, `REV-054`).
    ///
    /// The path remains recorded in [`Self::all_file_paths`] for post-parse stray-file checking.
    pub(crate) fn take(&mut self, rel_path: &str) -> Option<Vec<u8>> {
        self.files.remove(rel_path)
    }

    /// Returns `true` if `rel_path` existed as a regular file in the ingested pack.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn contains_file(&self, rel_path: &str) -> bool {
        self.all_file_paths.contains(rel_path)
    }

    /// Returns the immutable sorted set of all normalized regular file paths originally ingested.
    pub(crate) fn all_file_paths(&self) -> &BTreeSet<String> {
        &self.all_file_paths
    }

    /// Iterates over all remaining `(normalized_rel_path, bytes)` entries in lexicographical order.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.files
            .iter()
            .map(|(rel_path, bytes)| (rel_path.as_str(), bytes.as_slice()))
    }
}

/// Inspects metadata of every ZIP entry without decompressing payloads, enforcing symlink/special
/// mode rejection, path containment, `PathRegistry` collision checks, and manifest XOR (`REV-090`).
fn index_zip_entries(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
) -> Result<ZipEntryIndex, ScenarioError> {
    let entry_count = archive.len();
    let mut registry = PathRegistry::default();
    let mut dir_entries: Vec<(usize, String)> = Vec::new();
    let mut file_entries: Vec<(usize, String)> = Vec::new();
    let mut toml_manifest: Option<(usize, String)> = None;
    let mut json_manifest: Option<(usize, String)> = None;

    for entry_index in 0..entry_count {
        let entry = archive.by_index_raw(entry_index).map_err(map_zip_error)?;

        if entry.is_symlink() {
            return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
        }
        if let Some(unix_mode) = entry.unix_mode() {
            let file_type = unix_mode & UNIX_FILE_TYPE_MASK;
            if file_type != 0
                && file_type != UNIX_REGULAR_FILE_TYPE
                && file_type != UNIX_DIRECTORY_TYPE
            {
                return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
            }
        }

        let raw_name = std::str::from_utf8(entry.name_raw())
            .map_err(|_| ScenarioError::from_code(ErrorCode::PathInvalid))?;

        let is_unix_dir = entry
            .unix_mode()
            .is_some_and(|mode| (mode & UNIX_FILE_TYPE_MASK) == UNIX_DIRECTORY_TYPE);

        if entry.is_dir() || raw_name.ends_with('/') || is_unix_dir {
            // Strip strictly a single trailing `/` (rejecting `"assets//"` per `REV-054`).
            let Some(stripped_dir) = raw_name.strip_suffix('/') else {
                return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
            };
            let normalized_dir = validate_rel_path(stripped_dir)?;
            if entry.size() != 0 {
                return Err(ScenarioError::new(
                    ErrorCode::ParseError,
                    "ZIP directory entry must have zero payload size",
                )
                .with_file(normalized_dir));
            }
            registry.register_dir(&normalized_dir)?;
            dir_entries.push((entry_index, normalized_dir));
        } else {
            let normalized_path = validate_rel_path(raw_name)?;
            registry.register_file(&normalized_path)?;
            if normalized_path == MANIFEST_TOML {
                toml_manifest = Some((entry_index, normalized_path.clone()));
            } else if normalized_path == MANIFEST_JSON {
                json_manifest = Some((entry_index, normalized_path.clone()));
            }
            file_entries.push((entry_index, normalized_path));
        }
    }

    // Enforce `scenario.toml` XOR `scenario.json` before inflating any entry (`REV-090`).
    let (manifest_entry_index, manifest_path) = match (toml_manifest, json_manifest) {
        (Some(_), Some(_)) => {
            return Err(ScenarioError::from_code(ErrorCode::AmbiguousManifest));
        }
        (None, None) => {
            return Err(ScenarioError::from_code(ErrorCode::MissingManifest));
        }
        (Some(found), None) | (None, Some(found)) => found,
    };

    Ok(ZipEntryIndex {
        manifest_entry_index,
        manifest_path,
        dir_entries,
        file_entries,
    })
}

/// Mutable breadth-first state for native directory ingestion (`PackSource::from_dir`).
#[cfg(not(target_arch = "wasm32"))]
struct DirIngestionState {
    registry: PathRegistry,
    files: BTreeMap<String, Vec<u8>>,
    worklist: std::collections::VecDeque<(std::path::PathBuf, String)>,
    entry_count: usize,
    total_bytes: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl DirIngestionState {
    fn new(normalized_root: std::path::PathBuf) -> Self {
        let mut worklist = std::collections::VecDeque::new();
        worklist.push_back((normalized_root, String::new()));
        Self {
            registry: PathRegistry::default(),
            files: BTreeMap::new(),
            worklist,
            entry_count: 0,
            total_bytes: 0,
        }
    }

    /// Validates and ingests a single directory child entry without following symlinks or
    /// Windows reparse points (`REV-014`, `REV-037`).
    fn ingest_dir_entry(
        &mut self,
        parent_rel_path: &str,
        entry_name: std::ffi::OsString,
        child_path: std::path::PathBuf,
    ) -> Result<(), ScenarioError> {
        use std::fs;

        self.entry_count = self.entry_count.saturating_add(1);
        if self.entry_count > MAX_ARCHIVE_ENTRIES {
            return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
        }

        let entry_metadata = fs::symlink_metadata(&child_path)
            .map_err(|_| ScenarioError::new(ErrorCode::IoError, "failed to read entry metadata"))?;
        if is_symlink_or_reparse(&entry_metadata) {
            return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
        }

        // Build relpath segment-by-segment from `OsStr::to_str()` so literal `\` on
        // Unix fails `validate_rel_path` rather than silently rewriting (`REV-037`).
        let segment_str = entry_name
            .to_str()
            .ok_or_else(|| ScenarioError::from_code(ErrorCode::PathInvalid))?;
        if segment_str.contains('/') {
            return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
        }
        let raw_rel_path = if parent_rel_path.is_empty() {
            segment_str.to_owned()
        } else {
            format!("{parent_rel_path}/{segment_str}")
        };

        if entry_metadata.file_type().is_dir() {
            let normalized_dir = validate_rel_path(&raw_rel_path)?;
            self.registry.register_dir(&normalized_dir)?;
            self.worklist.push_back((child_path, normalized_dir));
            Ok(())
        } else if entry_metadata.file_type().is_file() {
            let normalized_path = validate_rel_path(&raw_rel_path)?;
            self.registry.register_file(&normalized_path)?;

            let remaining_budget = MAX_TOTAL_DECOMPRESSED_BYTES.saturating_sub(self.total_bytes);
            let max_file_bytes = MAX_SINGLE_FILE_BYTES.min(remaining_budget);
            let mut file = fs::File::open(&child_path).map_err(|_| {
                ScenarioError::new(ErrorCode::IoError, "failed to open scenario file")
                    .with_file(normalized_path.clone())
            })?;
            // Re-verify metadata on the opened handle to narrow TOCTOU swaps to special files
            // or Windows reparse points.
            let opened_metadata = file.metadata().map_err(|_| {
                ScenarioError::new(ErrorCode::IoError, "failed to read opened file metadata")
                    .with_file(normalized_path.clone())
            })?;
            if !opened_metadata.file_type().is_file() || is_symlink_or_reparse(&opened_metadata) {
                return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
            }

            let file_bytes = read_bounded(&mut file, max_file_bytes, &normalized_path)?;
            self.total_bytes = self.total_bytes.saturating_add(file_bytes.len() as u64);
            self.files.insert(normalized_path, file_bytes);
            Ok(())
        } else {
            // Unix FIFOs, sockets, block/char devices, and other special files.
            Err(ScenarioError::from_code(ErrorCode::SymlinkRejected))
        }
    }
}

/// Reads and lexicographically sorts immediate children of `dir_path`, enforcing `remaining_slots`
/// before sorting so hostile directories cannot cause unbounded allocation (`REV-014`).
#[cfg(not(target_arch = "wasm32"))]
fn read_sorted_dir_entries(
    dir_path: &std::path::Path,
    dir_rel_path: &str,
    remaining_slots: usize,
) -> Result<Vec<(std::ffi::OsString, std::path::PathBuf)>, ScenarioError> {
    let dir_iter = std::fs::read_dir(dir_path).map_err(|_| {
        let err = ScenarioError::new(ErrorCode::IoError, "failed to read directory entries");
        if dir_rel_path.is_empty() {
            err
        } else {
            err.with_file(dir_rel_path.to_owned())
        }
    })?;

    let mut sorted_entries: Vec<(std::ffi::OsString, std::path::PathBuf)> = Vec::new();
    for dir_item in dir_iter {
        let dir_entry = dir_item.map_err(|_| {
            ScenarioError::new(ErrorCode::IoError, "failed to iterate directory entries")
        })?;
        if sorted_entries.len() >= remaining_slots {
            return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
        }
        sorted_entries.push((dir_entry.file_name(), dir_entry.path()));
    }
    sorted_entries.sort_by(|(left_name, _), (right_name, _)| left_name.cmp(right_name));
    Ok(sorted_entries)
}

/// Entry classification stored on each node of the [`PathRegistry`] segment trie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathEntryKind {
    /// Directory created implicitly as a parent prefix of a deeper file or directory.
    ImplicitDir,
    /// Directory registered explicitly via a directory entry.
    ExplicitDir,
    /// Regular file leaf entry.
    File,
}

/// Single segment node in the [`PathRegistry`] arena trie.
#[derive(Debug)]
struct PathTrieNode {
    /// Original-case segment text as first registered (empty for the synthetic root node `0`).
    canonical_segment: String,
    kind: PathEntryKind,
    /// Child node IDs keyed by ASCII-lowercased segment text for case-insensitive collision checks.
    children: BTreeMap<String, usize>,
}

/// Segment-level trie enforcing exact duplicate, ASCII case-insensitive, and file-vs-directory
/// path-prefix collision rejection in strictly `O(path_bytes)` time and memory (`CODE-001`,
/// `REV-014`, `REV-054`).
struct PathRegistry {
    nodes: Vec<PathTrieNode>,
}

impl Default for PathRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl PathRegistry {
    fn new() -> Self {
        Self {
            nodes: vec![PathTrieNode {
                canonical_segment: String::new(),
                kind: PathEntryKind::ImplicitDir,
                children: BTreeMap::new(),
            }],
        }
    }

    fn register_dir(&mut self, normalized_dir: &str) -> Result<(), ScenarioError> {
        self.register_entry(normalized_dir, PathEntryKind::ExplicitDir)
    }

    fn register_file(&mut self, normalized_path: &str) -> Result<(), ScenarioError> {
        self.register_entry(normalized_path, PathEntryKind::File)
    }

    /// Atomically validates and registers `normalized_path` as `target_kind`.
    ///
    /// Phase 1 walks only already-present prefix nodes without mutating the trie, rejecting any
    /// case collision, duplicate entry, or file-vs-directory prefix conflict. Phase 2 commits the
    /// remaining suffix nodes or upgrades an `ImplicitDir` terminal node to `ExplicitDir`.
    fn register_entry(
        &mut self,
        normalized_path: &str,
        target_kind: PathEntryKind,
    ) -> Result<(), ScenarioError> {
        let mut current_node_id: usize = 0;
        let mut segments = normalized_path.split('/').peekable();
        let mut insertion_parent_id: usize = 0;
        let mut remaining_segments: Vec<&str> = Vec::new();
        let mut upgrade_dir_node_id: Option<usize> = None;

        while let Some(segment) = segments.next() {
            let is_final_segment = segments.peek().is_none();
            let lower_segment = segment.to_ascii_lowercase();
            let Some(current_node) = self.nodes.get(current_node_id) else {
                return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
            };

            let Some(&child_node_id) = current_node.children.get(&lower_segment) else {
                // First unseen segment: no deeper path in this branch can collide.
                insertion_parent_id = current_node_id;
                remaining_segments.push(segment);
                remaining_segments.extend(segments);
                break;
            };

            let Some(child_node) = self.nodes.get(child_node_id) else {
                return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
            };

            if child_node.canonical_segment != segment {
                return Err(
                    ScenarioError::from_code(ErrorCode::CaseCollision).with_file(normalized_path)
                );
            }

            if is_final_segment {
                match (target_kind, child_node.kind) {
                    (PathEntryKind::ExplicitDir, PathEntryKind::ImplicitDir) => {
                        upgrade_dir_node_id = Some(child_node_id);
                    }
                    (PathEntryKind::ExplicitDir, PathEntryKind::ExplicitDir)
                    | (PathEntryKind::File, PathEntryKind::File) => {
                        return Err(ScenarioError::from_code(ErrorCode::DuplicateEntry)
                            .with_file(normalized_path));
                    }
                    (PathEntryKind::ExplicitDir, PathEntryKind::File)
                    | (
                        PathEntryKind::File,
                        PathEntryKind::ImplicitDir | PathEntryKind::ExplicitDir,
                    )
                    | (PathEntryKind::ImplicitDir, _) => {
                        return Err(ScenarioError::new(
                            ErrorCode::PathInvalid,
                            "file and directory path prefix collision",
                        )
                        .with_file(normalized_path));
                    }
                }
            } else if child_node.kind == PathEntryKind::File {
                return Err(ScenarioError::new(
                    ErrorCode::PathInvalid,
                    "file and directory path prefix collision",
                )
                .with_file(normalized_path));
            } else {
                current_node_id = child_node_id;
            }
        }

        if let Some(dir_node_id) = upgrade_dir_node_id {
            if let Some(dir_node) = self.nodes.get_mut(dir_node_id) {
                dir_node.kind = PathEntryKind::ExplicitDir;
            }
            return Ok(());
        }

        let mut parent_node_id = insertion_parent_id;
        let final_remaining_index = remaining_segments.len().saturating_sub(1);
        for (segment_offset, segment) in remaining_segments.into_iter().enumerate() {
            let node_kind = if segment_offset == final_remaining_index {
                target_kind
            } else {
                PathEntryKind::ImplicitDir
            };
            let new_node_id = self.nodes.len();
            self.nodes.push(PathTrieNode {
                canonical_segment: segment.to_owned(),
                kind: node_kind,
                children: BTreeMap::new(),
            });
            if let Some(parent_node) = self.nodes.get_mut(parent_node_id) {
                parent_node
                    .children
                    .insert(segment.to_ascii_lowercase(), new_node_id);
            }
            parent_node_id = new_node_id;
        }

        Ok(())
    }
}

/// Parsed fields of a candidate standard 22-byte ZIP EOCD record.
struct EocdCandidate {
    offset: usize,
    is_exact_tail: bool,
    is_single_disk: bool,
    disk_entries: u16,
    total_entries: u16,
    standard_cd_size: u32,
    standard_cd_offset: u32,
}

/// Resolved Central Directory entry count, span, and ZIP64 strict-validity metadata after
/// inspecting any preceding ZIP64 record.
struct ResolvedEocd {
    total_entries: u64,
    central_dir_size: u64,
    central_dir_offset: u64,
    has_zip64: bool,
    zip64_allows_early_return: bool,
    zip64_eocd_start: Option<usize>,
}

/// Pre-checks ALL standard ZIP and ZIP64 EOCD candidates in the 64 KiB + 22 byte tail window
/// (`offset + 22 + comment_len <= archive_bytes.len()`) for entry counts (`<= MAX_ARCHIVE_ENTRIES`),
/// raw Central Directory duplicate filenames, and oversized entry names BEFORE invoking
/// `ZipArchive::with_config` (`REV-003`, `CODE-002`).
///
/// Deduplicates scanned `(cd_offset, cd_size, expected_entries)` spans and bounds cumulative CDH
/// inspections across all candidates to `MAX_PRECHECK_CDHS_SCANNED` so hostile tails packed with
/// decoy EOCDs cannot trigger quadratic scanning.
fn precheck_zip_eocd_entry_count(archive_bytes: &[u8]) -> Result<(), ScenarioError> {
    if archive_bytes.len() < ZIP_EOCD_MIN_LEN {
        return Err(ScenarioError::new(
            ErrorCode::ParseError,
            "invalid or truncated ZIP archive",
        ));
    }

    let search_start = archive_bytes
        .len()
        .saturating_sub(ZIP_EOCD_MIN_LEN + ZIP_MAX_COMMENT_LEN);
    let last_possible_offset = archive_bytes.len() - ZIP_EOCD_MIN_LEN;

    let mut found_any_candidate = false;
    let mut scanned_cd_spans: BTreeSet<(u64, u64, usize)> = BTreeSet::new();
    let mut total_cdhs_scanned: usize = 0;

    for eocd_offset in (search_start..=last_possible_offset).rev() {
        let Some(candidate) = parse_eocd_candidate(archive_bytes, eocd_offset) else {
            continue;
        };
        found_any_candidate = true;
        if inspect_eocd_candidate(
            archive_bytes,
            &candidate,
            &mut scanned_cd_spans,
            &mut total_cdhs_scanned,
        )? {
            return Ok(());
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

/// Attempts to parse a standard 22-byte EOCD candidate at `eocd_offset`.
fn parse_eocd_candidate(archive_bytes: &[u8], eocd_offset: usize) -> Option<EocdCandidate> {
    if archive_bytes.get(eocd_offset..eocd_offset + 4) != Some(&ZIP_EOCD_SIG) {
        return None;
    }
    let comment_length = read_u16_le(archive_bytes, eocd_offset + 20)?;
    let eocd_end = eocd_offset
        .checked_add(ZIP_EOCD_MIN_LEN)
        .and_then(|end| end.checked_add(usize::from(comment_length)))?;
    if eocd_end > archive_bytes.len() {
        return None;
    }

    let this_disk = read_u16_le(archive_bytes, eocd_offset + 4)?;
    let cd_start_disk = read_u16_le(archive_bytes, eocd_offset + 6)?;
    let disk_entries = read_u16_le(archive_bytes, eocd_offset + 8)?;
    let total_entries = read_u16_le(archive_bytes, eocd_offset + 10)?;
    let standard_cd_size = read_u32_le(archive_bytes, eocd_offset + 12)?;
    let standard_cd_offset = read_u32_le(archive_bytes, eocd_offset + 16)?;

    Some(EocdCandidate {
        offset: eocd_offset,
        is_exact_tail: eocd_end == archive_bytes.len(),
        is_single_disk: this_disk == 0 && cd_start_disk == 0 && disk_entries == total_entries,
        disk_entries,
        total_entries,
        standard_cd_size,
        standard_cd_offset,
    })
}

/// Resolves an optional ZIP64 EOCD Locator + ZIP64 EOCD record immediately preceding `candidate`.
fn resolve_zip64_eocd(
    archive_bytes: &[u8],
    candidate: &EocdCandidate,
) -> Result<ResolvedEocd, ScenarioError> {
    let mut resolved = ResolvedEocd {
        total_entries: u64::from(candidate.total_entries),
        central_dir_size: u64::from(candidate.standard_cd_size),
        central_dir_offset: u64::from(candidate.standard_cd_offset),
        has_zip64: false,
        zip64_allows_early_return: true,
        zip64_eocd_start: None,
    };

    let has_sentinel = candidate.disk_entries == ZIP_U16_SENTINEL
        || candidate.total_entries == ZIP_U16_SENTINEL
        || candidate.standard_cd_size == ZIP_U32_SENTINEL
        || candidate.standard_cd_offset == ZIP_U32_SENTINEL;

    let Some(locator_offset) = candidate.offset.checked_sub(ZIP64_LOCATOR_LEN) else {
        if candidate.is_exact_tail && has_sentinel {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "corrupt ZIP64 end of central directory",
            ));
        }
        return Ok(resolved);
    };
    if archive_bytes.get(locator_offset..locator_offset + 4) != Some(&ZIP64_LOCATOR_SIG) {
        if candidate.is_exact_tail && has_sentinel {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "corrupt ZIP64 end of central directory",
            ));
        }
        return Ok(resolved);
    }

    let (Some(disk_with_zip64_eocd), Some(zip64_eocd_offset_u64), Some(total_disks)) = (
        read_u32_le(archive_bytes, locator_offset + 4),
        read_u64_le(archive_bytes, locator_offset + 8),
        read_u32_le(archive_bytes, locator_offset + 16),
    ) else {
        resolved.zip64_allows_early_return = false;
        return Ok(resolved);
    };

    if let Ok(zip64_eocd_offset) = usize::try_from(zip64_eocd_offset_u64)
        && zip64_eocd_offset
            .checked_add(ZIP64_EOCD_MIN_LEN)
            .is_some_and(|record_end| record_end <= candidate.offset)
        && archive_bytes.get(zip64_eocd_offset..zip64_eocd_offset + 4) == Some(&ZIP64_EOCD_SIG)
    {
        let (
            Some(record_size),
            Some(this_disk),
            Some(cd_start_disk),
            Some(zip64_disk_entries),
            Some(zip64_total_entries),
            Some(zip64_cd_size),
            Some(zip64_cd_offset),
        ) = (
            read_u64_le(archive_bytes, zip64_eocd_offset + 4),
            read_u32_le(archive_bytes, zip64_eocd_offset + 16),
            read_u32_le(archive_bytes, zip64_eocd_offset + 20),
            read_u64_le(archive_bytes, zip64_eocd_offset + 24),
            read_u64_le(archive_bytes, zip64_eocd_offset + 32),
            read_u64_le(archive_bytes, zip64_eocd_offset + 40),
            read_u64_le(archive_bytes, zip64_eocd_offset + 48),
        )
        else {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "corrupt ZIP64 end of central directory",
            ));
        };

        let max_entries_u64 = MAX_ARCHIVE_ENTRIES as u64;
        if zip64_disk_entries > max_entries_u64 || zip64_total_entries > max_entries_u64 {
            return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
        }
        if (candidate.disk_entries != ZIP_U16_SENTINEL
            && usize::from(candidate.disk_entries) > MAX_ARCHIVE_ENTRIES)
            || (candidate.total_entries != ZIP_U16_SENTINEL
                && usize::from(candidate.total_entries) > MAX_ARCHIVE_ENTRIES)
        {
            return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
        }

        if candidate.total_entries == ZIP_U16_SENTINEL {
            resolved.total_entries = zip64_total_entries;
        }
        if candidate.standard_cd_size == ZIP_U32_SENTINEL {
            resolved.central_dir_size = zip64_cd_size;
        }
        if candidate.standard_cd_offset == ZIP_U32_SENTINEL {
            resolved.central_dir_offset = zip64_cd_offset;
        }
        resolved.has_zip64 = true;

        let locator_is_single_disk = disk_with_zip64_eocd == 0 && total_disks == 1;
        let zip64_record_is_adjacent = record_size >= ZIP64_EOCD_MIN_RECORD_SIZE
            && usize::try_from(record_size).ok().and_then(|sz| {
                zip64_eocd_offset
                    .checked_add(ZIP64_EOCD_HEADER_LEN)?
                    .checked_add(sz)
            }) == Some(locator_offset);
        let zip64_eocd_is_single_disk =
            this_disk == 0 && cd_start_disk == 0 && zip64_disk_entries == zip64_total_entries;
        let std_zip64_consistent = (candidate.total_entries == ZIP_U16_SENTINEL
            || u64::from(candidate.total_entries) == zip64_total_entries)
            && (candidate.disk_entries == ZIP_U16_SENTINEL
                || u64::from(candidate.disk_entries) == zip64_disk_entries)
            && (candidate.standard_cd_size == ZIP_U32_SENTINEL
                || u64::from(candidate.standard_cd_size) == zip64_cd_size)
            && (candidate.standard_cd_offset == ZIP_U32_SENTINEL
                || u64::from(candidate.standard_cd_offset) == zip64_cd_offset);

        let zip64_strictly_valid = locator_is_single_disk
            && zip64_record_is_adjacent
            && zip64_eocd_is_single_disk
            && std_zip64_consistent;
        resolved.zip64_allows_early_return = zip64_strictly_valid;
        resolved.zip64_eocd_start = zip64_strictly_valid.then_some(zip64_eocd_offset);
    } else {
        resolved.zip64_allows_early_return = false;
        if candidate.is_exact_tail && has_sentinel {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "corrupt ZIP64 end of central directory",
            ));
        }
    }

    Ok(resolved)
}

/// Validates a single EOCD candidate and scans its raw Central Directory if not previously seen.
///
/// Returns `Ok(true)` ONLY once a genuine single-disk exact-tail EOCD (and strictly valid
/// adjacent ZIP64 EOCD + Locator, if present) with an adjacent, zero-trailing-byte, cleanly parsed
/// Central Directory has been validated (meaning `ZipArchive` will open it directly and earlier
/// tail bytes need not be scanned).
fn inspect_eocd_candidate(
    archive_bytes: &[u8],
    candidate: &EocdCandidate,
    scanned_cd_spans: &mut BTreeSet<(u64, u64, usize)>,
    total_cdhs_scanned: &mut usize,
) -> Result<bool, ScenarioError> {
    let resolved = resolve_zip64_eocd(archive_bytes, candidate)?;

    let central_dir_end = usize::try_from(resolved.central_dir_offset)
        .ok()
        .and_then(|cd_offset| {
            usize::try_from(resolved.central_dir_size)
                .ok()
                .and_then(|cd_size| cd_offset.checked_add(cd_size))
        });
    let expected_eocd_start = resolved.zip64_eocd_start.unwrap_or(candidate.offset);
    let cd_bounds_fit_before_eocd =
        central_dir_end.is_some_and(|cd_end| cd_end <= candidate.offset);

    // Enforce entry count cap on every plausible candidate (`cd_bounds_fit_before_eocd`,
    // ZIP64-backed, or exact-tail EOCD) before `ZipArchive` can ever allocate for it.
    if !(resolved.has_zip64 || cd_bounds_fit_before_eocd || candidate.is_exact_tail) {
        return Ok(false);
    }

    if !resolved.has_zip64
        && (usize::from(candidate.disk_entries) > MAX_ARCHIVE_ENTRIES
            || usize::from(candidate.total_entries) > MAX_ARCHIVE_ENTRIES)
    {
        return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
    }

    let expected_entries = usize::try_from(resolved.total_entries)
        .map_err(|_| ScenarioError::from_code(ErrorCode::EntryLimitExceeded))?;
    if expected_entries > MAX_ARCHIVE_ENTRIES {
        return Err(ScenarioError::from_code(ErrorCode::EntryLimitExceeded));
    }

    if !cd_bounds_fit_before_eocd {
        return Ok(false);
    }

    let cd_is_adjacent_to_eocd = central_dir_end == Some(expected_eocd_start);

    if expected_entries == 0 {
        let is_empty_archive_tail = candidate.is_exact_tail
            && candidate.is_single_disk
            && resolved.zip64_allows_early_return
            && cd_is_adjacent_to_eocd
            && expected_eocd_start == 0
            && resolved.central_dir_offset == 0
            && resolved.central_dir_size == 0;
        return Ok(is_empty_archive_tail);
    }

    let span_key = (
        resolved.central_dir_offset,
        resolved.central_dir_size,
        expected_entries,
    );
    if !scanned_cd_spans.insert(span_key) {
        // Repeated tail EOCD pointing at an already-verified Central Directory span: skip rescan.
        return Ok(false);
    }

    let cd_strictly_valid = scan_raw_cd_for_duplicates(
        archive_bytes,
        resolved.central_dir_offset,
        resolved.central_dir_size,
        expected_entries,
        total_cdhs_scanned,
    )?;

    Ok(candidate.is_exact_tail
        && candidate.is_single_disk
        && resolved.zip64_allows_early_return
        && cd_is_adjacent_to_eocd
        && cd_strictly_valid)
}

/// Scans raw Central Directory headers to reject oversized entry names and exact duplicate
/// filenames before `ZipArchive` can silently deduplicate them (`REV-003`, `CODE-002`).
///
/// Advances `total_cdhs_scanned` on every header inspected and fails closed with
/// `ErrorCode::ParseError` once `MAX_PRECHECK_CDHS_SCANNED` is exceeded. Returns `Ok(true)` only
/// if all `expected_entries` CDH records parsed cleanly with zero trailing unparsed CD bytes and
/// strictly valid single-disk/local-header bounds, or `Ok(false)` otherwise.
fn scan_raw_cd_for_duplicates(
    archive_bytes: &[u8],
    cd_offset_u64: u64,
    cd_size_u64: u64,
    expected_entries: usize,
    total_cdhs_scanned: &mut usize,
) -> Result<bool, ScenarioError> {
    let Ok(cd_offset) = usize::try_from(cd_offset_u64) else {
        return Ok(false);
    };
    let Ok(cd_size) = usize::try_from(cd_size_u64) else {
        return Ok(false);
    };
    let Some(central_dir_end) = cd_offset.checked_add(cd_size) else {
        return Ok(false);
    };
    let Some(central_dir_bytes) = archive_bytes.get(cd_offset..central_dir_end) else {
        return Ok(false);
    };

    let mut seen_raw_names: BTreeSet<&[u8]> = BTreeSet::new();
    let mut cursor: usize = 0;
    let mut all_cdhs_strictly_valid = true;

    for _ in 0..expected_entries {
        *total_cdhs_scanned = total_cdhs_scanned.saturating_add(1);
        if *total_cdhs_scanned > MAX_PRECHECK_CDHS_SCANNED {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "ZIP archive exceeds central directory pre-scan budget",
            ));
        }

        if cursor
            .checked_add(ZIP_CDH_MIN_LEN)
            .is_none_or(|header_end| header_end > central_dir_bytes.len())
        {
            return Ok(false);
        }
        if central_dir_bytes.get(cursor..cursor + 4) != Some(&ZIP_CDH_SIG) {
            return Ok(false);
        }
        let (
            Some(name_length_u16),
            Some(extra_length_u16),
            Some(comment_length_u16),
            Some(disk_number_start),
            Some(local_header_offset),
        ) = (
            read_u16_le(central_dir_bytes, cursor + 28),
            read_u16_le(central_dir_bytes, cursor + 30),
            read_u16_le(central_dir_bytes, cursor + 32),
            read_u16_le(central_dir_bytes, cursor + 34),
            read_u32_le(central_dir_bytes, cursor + 42),
        )
        else {
            return Ok(false);
        };

        if disk_number_start != 0
            || (local_header_offset != ZIP_U32_SENTINEL
                && u64::from(local_header_offset) >= cd_offset_u64)
        {
            all_cdhs_strictly_valid = false;
        }

        let name_length = usize::from(name_length_u16);
        let name_start = cursor + ZIP_CDH_MIN_LEN;
        let Some(name_end) = name_start.checked_add(name_length) else {
            return Ok(false);
        };
        let Some(next_cursor) = name_end
            .checked_add(usize::from(extra_length_u16))
            .and_then(|after_extra| after_extra.checked_add(usize::from(comment_length_u16)))
        else {
            return Ok(false);
        };
        if next_cursor > central_dir_bytes.len() {
            return Ok(false);
        }

        // Enforce path byte-length cap BEFORE inserting into `seen_raw_names`, allowing one extra
        // byte for a directory entry's trailing `/` (`CODE-002`).
        if name_length > MAX_REL_PATH_BYTES + 1 {
            return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
        }
        let Some(raw_name_bytes) = central_dir_bytes.get(name_start..name_end) else {
            return Ok(false);
        };
        if name_length > MAX_REL_PATH_BYTES && !raw_name_bytes.ends_with(b"/") {
            return Err(ScenarioError::from_code(ErrorCode::PathInvalid));
        }

        if !seen_raw_names.insert(raw_name_bytes) {
            let raw_name = std::str::from_utf8(raw_name_bytes)
                .map_err(|_| ScenarioError::from_code(ErrorCode::PathInvalid))?;
            let stripped_candidate = raw_name.strip_suffix('/').unwrap_or(raw_name);
            let normalized_path = validate_rel_path(stripped_candidate)?;
            return Err(
                ScenarioError::from_code(ErrorCode::DuplicateEntry).with_file(normalized_path)
            );
        }

        cursor = next_cursor;
    }

    Ok(cursor == central_dir_bytes.len() && all_cdhs_strictly_valid)
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let slice = bytes.get(offset..end)?;
    let fixed_bytes: [u8; 2] = slice.try_into().ok()?;
    Some(u16::from_le_bytes(fixed_bytes))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let fixed_bytes: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(fixed_bytes))
}

fn read_u64_le(bytes: &[u8], offset: usize) -> Option<u64> {
    let end = offset.checked_add(8)?;
    let slice = bytes.get(offset..end)?;
    let fixed_bytes: [u8; 8] = slice.try_into().ok()?;
    Some(u64::from_le_bytes(fixed_bytes))
}

/// Reads a single ZIP file entry strictly bounded by `max_bytes` (`Read::take(max_bytes + 1)`)
/// without trusting untrusted header `uncompressed_size` (`REV-003`, `REV-018`).
///
/// When `zip 9.9` aborts early with `InvalidData` because a ZIP bomb spoofed a smaller
/// `uncompressed_size` in its header, probes the raw stream into `io::sink()` bounded by
/// `max_bytes + 1` (zero heap allocation) so oversized payloads still report
/// `ErrorCode::SizeLimitExceeded`.
fn read_zip_file_bounded(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    entry_index: usize,
    max_bytes: u64,
    normalized_path: &str,
) -> Result<Vec<u8>, ScenarioError> {
    let (compression, compressed_size, io_error_kind) = {
        let mut entry = archive.by_index(entry_index).map_err(map_zip_error)?;
        let compression = entry.compression();
        let compressed_size = entry.compressed_size();
        let mut file_bytes = Vec::new();
        let read_limit = max_bytes.saturating_add(1);
        match (&mut entry).take(read_limit).read_to_end(&mut file_bytes) {
            Ok(_) => {
                if (file_bytes.len() as u64) > max_bytes {
                    return Err(ScenarioError::from_code(ErrorCode::SizeLimitExceeded)
                        .with_file(normalized_path));
                }
                return Ok(file_bytes);
            }
            Err(io_error) => (compression, compressed_size, io_error.kind()),
        }
    };

    if io_error_kind == io::ErrorKind::InvalidData {
        match compression {
            zip::CompressionMethod::Stored => {
                if compressed_size > max_bytes {
                    return Err(ScenarioError::from_code(ErrorCode::SizeLimitExceeded)
                        .with_file(normalized_path));
                }
            }
            zip::CompressionMethod::Deflated => {
                if let Ok(raw_entry) = archive.by_index_raw(entry_index) {
                    let mut limited_stream = flate2::read::DeflateDecoder::new(raw_entry)
                        .take(max_bytes.saturating_add(1));
                    if let Ok(inflated_bytes) = io::copy(&mut limited_stream, &mut io::sink())
                        && inflated_bytes > max_bytes
                    {
                        return Err(ScenarioError::from_code(ErrorCode::SizeLimitExceeded)
                            .with_file(normalized_path));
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
    .with_file(normalized_path))
}

/// Reads at most `max_bytes` bytes from `reader` using `Read::take(max_bytes + 1)` without
/// trusting any untrusted file size (`REV-003`, `CODE-006`).
#[cfg(not(target_arch = "wasm32"))]
fn read_bounded<R: Read>(
    reader: &mut R,
    max_bytes: u64,
    validated_file: &str,
) -> Result<Vec<u8>, ScenarioError> {
    let mut buffer = Vec::new();
    let read_limit = max_bytes.saturating_add(1);
    reader
        .take(read_limit)
        .read_to_end(&mut buffer)
        .map_err(|_| {
            ScenarioError::new(ErrorCode::IoError, "failed to read scenario file")
                .with_file(validated_file)
        })?;

    if (buffer.len() as u64) > max_bytes {
        return Err(
            ScenarioError::from_code(ErrorCode::SizeLimitExceeded).with_file(validated_file)
        );
    }

    Ok(buffer)
}

/// Verifies that a ZIP directory entry stream yields zero decompressed bytes.
fn verify_empty_stream<R: Read>(reader: &mut R, normalized_dir: &str) -> Result<(), ScenarioError> {
    let mut probe = Vec::new();
    reader.take(1).read_to_end(&mut probe).map_err(|_| {
        ScenarioError::new(ErrorCode::ParseError, "failed to read ZIP directory entry")
            .with_file(normalized_dir)
    })?;
    if !probe.is_empty() {
        return Err(ScenarioError::new(
            ErrorCode::ParseError,
            "ZIP directory entry must have zero payload size",
        )
        .with_file(normalized_dir));
    }
    Ok(())
}

/// Maps `zip::result::ZipError` to a fixed non-reflecting `ScenarioError` (`REV-071`).
fn map_zip_error(zip_error: zip::result::ZipError) -> ScenarioError {
    match zip_error {
        zip::result::ZipError::UnsupportedArchive(_) => ScenarioError::new(
            ErrorCode::UnsupportedFormat,
            "unsupported ZIP archive feature or compression method",
        ),
        _ => ScenarioError::new(ErrorCode::ParseError, "invalid or corrupt ZIP archive"),
    }
}

/// Strips trailing path separators and trailing `.` components from non-root paths so
/// `std::fs::symlink_metadata` inspects the entry itself rather than dereferencing a symlink
/// or Windows NTFS junction, including Windows verbatim `\\?\...\.` paths (`REV-014`, `CODE-004`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn normalize_path_for_lstat(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::{Component, PathBuf};

    let mut components: Vec<Component<'_>> = path.components().collect();
    while components.len() > 1 && matches!(components.last(), Some(Component::CurDir)) {
        components.pop();
    }
    components.into_iter().collect::<PathBuf>()
}

/// Returns `true` if `metadata` describes a symbolic link or (on Windows) a reparse point such
/// as an NTFS directory junction (`REV-014`, `CODE-004`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_symlink_or_reparse(metadata: &std::fs::Metadata) -> bool {
    metadata.file_type().is_symlink() || is_reparse_point(metadata)
}

#[cfg(all(not(target_arch = "wasm32"), windows))]
fn is_reparse_point(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
fn is_reparse_point(_metadata: &std::fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::{
        PathRegistry, ZIP_CDH_SIG, ZIP_EOCD_SIG, ZIP_U16_SENTINEL, ZIP_U32_SENTINEL,
        ZIP64_EOCD_SIG, ZIP64_LOCATOR_SIG, precheck_zip_eocd_entry_count, validate_rel_path,
    };
    use crate::error::ErrorCode;
    use crate::{MAX_ARCHIVE_ENTRIES, MAX_REL_PATH_BYTES, MAX_REL_PATH_SEGMENTS};

    fn make_cdh(name: &[u8], disk_number_start: u16, local_header_offset: u32) -> Vec<u8> {
        let mut cdh = vec![0u8; 46 + name.len()];
        cdh[0..4].copy_from_slice(&ZIP_CDH_SIG);
        cdh[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
        cdh[34..36].copy_from_slice(&disk_number_start.to_le_bytes());
        cdh[42..46].copy_from_slice(&local_header_offset.to_le_bytes());
        cdh[46..].copy_from_slice(name);
        cdh
    }

    fn make_standard_eocd(
        disk_entries: u16,
        total_entries: u16,
        cd_size: u32,
        cd_offset: u32,
    ) -> [u8; 22] {
        let mut eocd = [0u8; 22];
        eocd[0..4].copy_from_slice(&ZIP_EOCD_SIG);
        eocd[8..10].copy_from_slice(&disk_entries.to_le_bytes());
        eocd[10..12].copy_from_slice(&total_entries.to_le_bytes());
        eocd[12..16].copy_from_slice(&cd_size.to_le_bytes());
        eocd[16..20].copy_from_slice(&cd_offset.to_le_bytes());
        eocd
    }

    fn make_zip64_eocd(
        record_size: u64,
        this_disk: u32,
        cd_start_disk: u32,
        disk_entries: u64,
        total_entries: u64,
        cd_size: u64,
        cd_offset: u64,
    ) -> Vec<u8> {
        let mut z64 = vec![0u8; 56];
        z64[0..4].copy_from_slice(&ZIP64_EOCD_SIG);
        z64[4..12].copy_from_slice(&record_size.to_le_bytes());
        z64[16..20].copy_from_slice(&this_disk.to_le_bytes());
        z64[20..24].copy_from_slice(&cd_start_disk.to_le_bytes());
        z64[24..32].copy_from_slice(&disk_entries.to_le_bytes());
        z64[32..40].copy_from_slice(&total_entries.to_le_bytes());
        z64[40..48].copy_from_slice(&cd_size.to_le_bytes());
        z64[48..56].copy_from_slice(&cd_offset.to_le_bytes());
        z64
    }

    fn make_zip64_locator(
        disk_with_zip64_eocd: u32,
        zip64_eocd_offset: u64,
        total_disks: u32,
    ) -> [u8; 20] {
        let mut loc = [0u8; 20];
        loc[0..4].copy_from_slice(&ZIP64_LOCATOR_SIG);
        loc[4..8].copy_from_slice(&disk_with_zip64_eocd.to_le_bytes());
        loc[8..16].copy_from_slice(&zip64_eocd_offset.to_le_bytes());
        loc[16..20].copy_from_slice(&total_disks.to_le_bytes());
        loc
    }

    fn make_prefix_with_decoy_eocd() -> Vec<u8> {
        let over_limit = (MAX_ARCHIVE_ENTRIES as u16) + 1;
        let mut prefix = vec![0u8; 32];
        let decoy = make_standard_eocd(over_limit, over_limit, 0, 0);
        prefix[0..22].copy_from_slice(&decoy);
        prefix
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
            // Unicode Bidi override/isolate and zero-width/BOM characters.
            "dir/\u{061C}map.json",
            "dir/\u{200B}map.json",
            "dir/\u{200C}map.json",
            "dir/\u{200D}map.json",
            "dir/\u{200E}map.json",
            "dir/\u{200F}map.json",
            "dir/\u{202A}map.json",
            "dir/\u{202E}gpj.json",
            "dir/\u{2066}map.json",
            "dir/\u{2069}map.json",
            "\u{FEFF}map.json",
        ];
        for bad in bad_paths {
            let err = validate_rel_path(bad).unwrap_err();
            assert_eq!(err.code, ErrorCode::PathInvalid, "path={bad:?}");
            assert!(err.file.is_none(), "must not reflect raw path {bad:?}");
            assert!(!err.to_string().contains("sk-canary"));
        }

        // Exact length and segment boundaries pass; +1 fails closed without reflection.
        let exact_bytes_path = "a".repeat(MAX_REL_PATH_BYTES);
        assert_eq!(
            validate_rel_path(&exact_bytes_path).unwrap(),
            exact_bytes_path
        );

        let too_long_path = format!("sk-canary-{}", "a".repeat(MAX_REL_PATH_BYTES));
        let err = validate_rel_path(&too_long_path).unwrap_err();
        assert_eq!(err.code, ErrorCode::PathInvalid);
        assert!(err.file.is_none());
        assert!(!err.to_string().contains("sk-canary"));

        let exact_segments_path = vec!["a"; MAX_REL_PATH_SEGMENTS].join("/");
        assert_eq!(
            validate_rel_path(&exact_segments_path).unwrap(),
            exact_segments_path
        );

        let too_deep_path = vec!["a"; MAX_REL_PATH_SEGMENTS + 1].join("/");
        let err = validate_rel_path(&too_deep_path).unwrap_err();
        assert_eq!(err.code, ErrorCode::PathInvalid);
        assert!(err.file.is_none());

        assert_eq!(validate_rel_path("map.json").unwrap(), "map.json");
        assert_eq!(
            validate_rel_path("assets/ui/atlas.png").unwrap(),
            "assets/ui/atlas.png"
        );
    }

    #[test]
    fn path_registry_segment_trie_enforces_collisions_atomically_and_linearly() {
        let mut registry = PathRegistry::default();

        // Register nested file (creates implicit dirs `assets` and `assets/ui`).
        registry.register_file("assets/ui/atlas.png").unwrap();

        // Upgrading an implicit dir to explicit dir succeeds once, then rejects duplicates.
        registry.register_dir("assets").unwrap();
        assert_eq!(
            registry.register_dir("assets").unwrap_err().code,
            ErrorCode::DuplicateEntry
        );

        // Duplicate file and case collisions across leaf and parent segments.
        assert_eq!(
            registry
                .register_file("assets/ui/atlas.png")
                .unwrap_err()
                .code,
            ErrorCode::DuplicateEntry
        );
        assert_eq!(
            registry
                .register_file("assets/ui/ATLAS.png")
                .unwrap_err()
                .code,
            ErrorCode::CaseCollision
        );
        assert_eq!(
            registry
                .register_file("Assets/ui/other.png")
                .unwrap_err()
                .code,
            ErrorCode::CaseCollision
        );
        assert_eq!(
            registry.register_dir("assets/UI").unwrap_err().code,
            ErrorCode::CaseCollision
        );

        // File-vs-directory prefix collisions in both directions.
        assert_eq!(
            registry.register_file("assets/ui").unwrap_err().code,
            ErrorCode::PathInvalid
        );
        assert_eq!(
            registry
                .register_file("assets/ui/atlas.png/child")
                .unwrap_err()
                .code,
            ErrorCode::PathInvalid
        );
        assert_eq!(
            registry
                .register_dir("assets/ui/atlas.png")
                .unwrap_err()
                .code,
            ErrorCode::PathInvalid
        );

        // Failed registration must NOT leak partial implicit directories into the trie.
        assert_eq!(
            registry
                .register_file("assets/ui/atlas.png/sub/x")
                .unwrap_err()
                .code,
            ErrorCode::PathInvalid
        );
        let nodes_before_valid_sibling = registry.nodes.len();
        registry.register_file("assets/ui/icons.png").unwrap();
        assert_eq!(registry.nodes.len(), nodes_before_valid_sibling + 1);

        // Linear O(L) memory/time even on a 4,096-segment deep path tested directly.
        let mut deep_registry = PathRegistry::default();
        let deep_path = vec!["d"; 4_096].join("/");
        deep_registry.register_file(&deep_path).unwrap();
        // 1 synthetic root + 4,096 segment nodes = 4,097 nodes total.
        assert_eq!(deep_registry.nodes.len(), 4_097);
    }

    #[test]
    fn zip_eocd_and_zip64_eocd_precheck_rejects_excess_entries() {
        // Minimal crafted 22-byte standard EOCD claiming MAX_ARCHIVE_ENTRIES + 1 entries.
        let mut eocd = [0u8; 22];
        eocd[0..4].copy_from_slice(&ZIP_EOCD_SIG);
        let over_limit = (MAX_ARCHIVE_ENTRIES as u16) + 1;
        eocd[8..10].copy_from_slice(&over_limit.to_le_bytes());
        eocd[10..12].copy_from_slice(&over_limit.to_le_bytes());
        assert_eq!(
            precheck_zip_eocd_entry_count(&eocd).unwrap_err().code,
            ErrorCode::EntryLimitExceeded
        );

        // Minimal crafted ZIP64 EOCD + Locator + EOCD claiming u64::MAX entries.
        let mut zip64_blob = vec![0u8; 56 + 20 + 22];
        // ZIP64 EOCD at offset 0
        zip64_blob[0..4].copy_from_slice(&[0x50, 0x4b, 0x06, 0x06]);
        zip64_blob[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
        zip64_blob[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
        // ZIP64 Locator at offset 56
        zip64_blob[56..60].copy_from_slice(&[0x50, 0x4b, 0x06, 0x07]);
        zip64_blob[64..72].copy_from_slice(&0u64.to_le_bytes());
        // Standard EOCD at offset 76 with 0xFFFF sentinel
        zip64_blob[76..80].copy_from_slice(&ZIP_EOCD_SIG);
        zip64_blob[84..86].copy_from_slice(&0xFFFFu16.to_le_bytes());
        zip64_blob[86..88].copy_from_slice(&0xFFFFu16.to_le_bytes());
        assert_eq!(
            precheck_zip_eocd_entry_count(&zip64_blob).unwrap_err().code,
            ErrorCode::EntryLimitExceeded
        );
    }

    #[test]
    fn strictly_valid_adjacent_standard_and_zip64_eocd_permit_early_return() {
        // Strictly valid standard archive: prefix containing decoy EOCD + valid CD + adjacent EOCD.
        let mut standard_blob = make_prefix_with_decoy_eocd();
        let cd_offset = standard_blob.len() as u32;
        let cd = make_cdh(b"scenario.json", 0, 0);
        let cd_size = cd.len() as u32;
        standard_blob.extend_from_slice(&cd);
        standard_blob.extend_from_slice(&make_standard_eocd(1, 1, cd_size, cd_offset));
        assert!(precheck_zip_eocd_entry_count(&standard_blob).is_ok());

        // Strictly valid ZIP64 archive: prefix containing decoy EOCD + valid CD + adjacent ZIP64 EOCD + Locator + EOCD.
        let mut zip64_blob = make_prefix_with_decoy_eocd();
        let cd_offset = zip64_blob.len() as u64;
        let cd = make_cdh(b"scenario.json", 0, 0);
        let cd_size = cd.len() as u64;
        zip64_blob.extend_from_slice(&cd);
        let zip64_eocd_offset = zip64_blob.len() as u64;
        zip64_blob.extend_from_slice(&make_zip64_eocd(44, 0, 0, 1, 1, cd_size, cd_offset));
        zip64_blob.extend_from_slice(&make_zip64_locator(0, zip64_eocd_offset, 1));
        zip64_blob.extend_from_slice(&make_standard_eocd(
            ZIP_U16_SENTINEL,
            ZIP_U16_SENTINEL,
            ZIP_U32_SENTINEL,
            ZIP_U32_SENTINEL,
        ));
        assert!(precheck_zip_eocd_entry_count(&zip64_blob).is_ok());
    }

    #[test]
    fn non_adjacent_or_malformed_standard_tail_does_not_early_return_past_earlier_eocd() {
        // 1. Gap between CD end and EOCD blocks early return.
        let mut gap_blob = make_prefix_with_decoy_eocd();
        let cd_offset = gap_blob.len() as u32;
        let cd = make_cdh(b"scenario.json", 0, 0);
        let cd_size = cd.len() as u32;
        gap_blob.extend_from_slice(&cd);
        gap_blob.extend_from_slice(&[0u8; 4]);
        gap_blob.extend_from_slice(&make_standard_eocd(1, 1, cd_size, cd_offset));
        assert_eq!(
            precheck_zip_eocd_entry_count(&gap_blob).unwrap_err().code,
            ErrorCode::EntryLimitExceeded
        );

        // 2. Trailing unparsed bytes inside Central Directory blocks early return.
        let mut trailing_cd_blob = make_prefix_with_decoy_eocd();
        let cd_offset = trailing_cd_blob.len() as u32;
        let cd = make_cdh(b"scenario.json", 0, 0);
        trailing_cd_blob.extend_from_slice(&cd);
        trailing_cd_blob.extend_from_slice(&[0u8; 4]);
        let cd_size = (cd.len() + 4) as u32;
        trailing_cd_blob.extend_from_slice(&make_standard_eocd(1, 1, cd_size, cd_offset));
        assert_eq!(
            precheck_zip_eocd_entry_count(&trailing_cd_blob)
                .unwrap_err()
                .code,
            ErrorCode::EntryLimitExceeded
        );

        // 3. CDH with disk_number_start != 0 blocks early return.
        let mut multi_disk_cdh_blob = make_prefix_with_decoy_eocd();
        let cd_offset = multi_disk_cdh_blob.len() as u32;
        let cd = make_cdh(b"scenario.json", 1, 0);
        let cd_size = cd.len() as u32;
        multi_disk_cdh_blob.extend_from_slice(&cd);
        multi_disk_cdh_blob.extend_from_slice(&make_standard_eocd(1, 1, cd_size, cd_offset));
        assert_eq!(
            precheck_zip_eocd_entry_count(&multi_disk_cdh_blob)
                .unwrap_err()
                .code,
            ErrorCode::EntryLimitExceeded
        );

        // 4. CDH with local_header_offset >= cd_offset blocks early return.
        let mut bad_lho_blob = make_prefix_with_decoy_eocd();
        let cd_offset = bad_lho_blob.len() as u32;
        let cd = make_cdh(b"scenario.json", 0, cd_offset);
        let cd_size = cd.len() as u32;
        bad_lho_blob.extend_from_slice(&cd);
        bad_lho_blob.extend_from_slice(&make_standard_eocd(1, 1, cd_size, cd_offset));
        assert_eq!(
            precheck_zip_eocd_entry_count(&bad_lho_blob)
                .unwrap_err()
                .code,
            ErrorCode::EntryLimitExceeded
        );

        // 5. CDH with disk_number_start != 0 still catches duplicates immediately.
        let mut dup_blob = make_prefix_with_decoy_eocd();
        let cd_offset = dup_blob.len() as u32;
        let mut cd = make_cdh(b"scenario.json", 1, 0);
        cd.extend_from_slice(&make_cdh(b"scenario.json", 0, 0));
        let cd_size = cd.len() as u32;
        dup_blob.extend_from_slice(&cd);
        dup_blob.extend_from_slice(&make_standard_eocd(2, 2, cd_size, cd_offset));
        assert_eq!(
            precheck_zip_eocd_entry_count(&dup_blob).unwrap_err().code,
            ErrorCode::DuplicateEntry
        );
    }

    #[test]
    fn invalid_or_non_adjacent_zip64_blocks_early_return_and_still_enforces_entry_limit() {
        struct Zip64Spec {
            record_size: u64,
            gap_after_zip64: usize,
            overlap_into_locator: bool,
            z64_this_disk: u32,
            z64_cd_disk: u32,
            z64_disk_entries: u64,
            z64_total_entries: u64,
            loc_disk: u32,
            loc_total_disks: u32,
            std_disk_entries: u16,
            std_total_entries: u16,
            std_cd_size: Option<u32>,
            std_cd_offset: Option<u32>,
        }
        impl Default for Zip64Spec {
            fn default() -> Self {
                Self {
                    record_size: 44,
                    gap_after_zip64: 0,
                    overlap_into_locator: false,
                    z64_this_disk: 0,
                    z64_cd_disk: 0,
                    z64_disk_entries: 1,
                    z64_total_entries: 1,
                    loc_disk: 0,
                    loc_total_disks: 1,
                    std_disk_entries: ZIP_U16_SENTINEL,
                    std_total_entries: ZIP_U16_SENTINEL,
                    std_cd_size: None,
                    std_cd_offset: None,
                }
            }
        }

        let build_zip64_case = |spec: Zip64Spec| {
            let mut blob = make_prefix_with_decoy_eocd();
            let cd_offset = blob.len() as u64;
            let cd = make_cdh(b"scenario.json", 0, 0);
            let cd_size = cd.len() as u64;
            blob.extend_from_slice(&cd);
            let zip64_eocd_offset = blob.len() as u64;
            let mut z64 = make_zip64_eocd(
                spec.record_size,
                spec.z64_this_disk,
                spec.z64_cd_disk,
                spec.z64_disk_entries,
                spec.z64_total_entries,
                cd_size,
                cd_offset,
            );
            if spec.overlap_into_locator {
                // Keep 56-byte record bytes, but claim record_size extends past locator start.
                z64[4..12].copy_from_slice(&64u64.to_le_bytes());
            }
            blob.extend_from_slice(&z64);
            if spec.gap_after_zip64 > 0 {
                blob.resize(blob.len() + spec.gap_after_zip64, 0);
            }
            blob.extend_from_slice(&make_zip64_locator(
                spec.loc_disk,
                zip64_eocd_offset,
                spec.loc_total_disks,
            ));
            blob.extend_from_slice(&make_standard_eocd(
                spec.std_disk_entries,
                spec.std_total_entries,
                spec.std_cd_size.unwrap_or(cd_size as u32),
                spec.std_cd_offset.unwrap_or(cd_offset as u32),
            ));
            blob
        };

        let cases = [
            // Locator disk_with_zip64_eocd != 0
            build_zip64_case(Zip64Spec {
                loc_disk: 1,
                ..Zip64Spec::default()
            }),
            // Locator total_disks != 1
            build_zip64_case(Zip64Spec {
                loc_total_disks: 2,
                ..Zip64Spec::default()
            }),
            // record_size < 44
            build_zip64_case(Zip64Spec {
                record_size: 43,
                ..Zip64Spec::default()
            }),
            // Gap between ZIP64 EOCD and Locator
            build_zip64_case(Zip64Spec {
                gap_after_zip64: 4,
                ..Zip64Spec::default()
            }),
            // ZIP64 EOCD record_size overlaps Locator
            build_zip64_case(Zip64Spec {
                overlap_into_locator: true,
                ..Zip64Spec::default()
            }),
            // ZIP64 this_disk != 0
            build_zip64_case(Zip64Spec {
                z64_this_disk: 1,
                ..Zip64Spec::default()
            }),
            // ZIP64 cd_start_disk != 0
            build_zip64_case(Zip64Spec {
                z64_cd_disk: 1,
                ..Zip64Spec::default()
            }),
            // ZIP64 disk_entries != total_entries
            build_zip64_case(Zip64Spec {
                z64_disk_entries: 0,
                ..Zip64Spec::default()
            }),
            // Non-sentinel standard total_entries mismatch
            build_zip64_case(Zip64Spec {
                z64_disk_entries: 2,
                z64_total_entries: 2,
                std_disk_entries: 1,
                std_total_entries: 1,
                ..Zip64Spec::default()
            }),
            // Non-sentinel standard cd_size mismatch
            build_zip64_case(Zip64Spec {
                std_cd_size: Some(1),
                ..Zip64Spec::default()
            }),
            // Non-sentinel standard cd_offset mismatch
            build_zip64_case(Zip64Spec {
                std_cd_offset: Some(0),
                ..Zip64Spec::default()
            }),
        ];

        for blob in cases {
            assert_eq!(
                precheck_zip_eocd_entry_count(&blob).unwrap_err().code,
                ErrorCode::EntryLimitExceeded
            );
        }

        // Malformed/non-adjacent ZIP64 candidate itself exceeding MAX_ARCHIVE_ENTRIES still rejects.
        let over_limit = (MAX_ARCHIVE_ENTRIES as u64) + 1;
        let mut malformed_over_limit = Vec::new();
        malformed_over_limit
            .extend_from_slice(&make_zip64_eocd(0, 1, 2, over_limit, over_limit, 0, 0));
        malformed_over_limit.extend_from_slice(&[0u8; 8]);
        malformed_over_limit.extend_from_slice(&make_zip64_locator(1, 0, 2));
        malformed_over_limit.extend_from_slice(&make_standard_eocd(1, 1, 0, 0));
        assert_eq!(
            precheck_zip_eocd_entry_count(&malformed_over_limit)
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
            assert_eq!(
                super::normalize_path_for_lstat(Path::new(r"\\?\C:\tmp\my_link\.\.")),
                Path::new(r"\\?\C:\tmp\my_link")
            );
        }
    }
}

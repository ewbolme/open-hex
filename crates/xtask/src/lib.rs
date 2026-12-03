//! Workspace codegen and drift-check tasks for `packages/protocol-types`.
//!
//! Exports JSON Schema Draft 2020-12 and ESM TypeScript DTOs from
//! `scenario_schema` (`AssetManifest` and its nested types), computes the
//! deterministic length-framed SHA-256 `PROTOCOL_ABI_VERSION`, and verifies
//! exact byte-for-byte and file-set parity on disk.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use scenario_schema::{AssetManifest, AssetVersion, AtlasDef, SpriteRef};
use sha2::{Digest, Sha256};

/// Domain separation prefix for `PROTOCOL_ABI_VERSION` (`REV-036`, `REV-101`).
pub const PROTOCOL_ABI_DOMAIN: &[u8] = b"open-hex:protocol-abi:v1\0";

/// Subdirectories strictly managed (written, pruned, and drift-checked) under `out_dir` (`REV-036`).
pub const MANAGED_SUBDIRS: &[&str] = &["schemas", "ts"];

/// Complete in-memory result of a codegen run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedBundle {
    /// Lowercase 64-character SHA-256 hex digest over canonical schema + DTO outputs.
    pub protocol_abi_version: String,
    /// Canonical hash input files (`schemas/*.schema.json` and `ts-rs` DTO `.ts` files,
    /// explicitly excluding `ts/protocol_abi.ts` and `ts/index.ts`), sorted by forward-slash path.
    pub canonical_hash_inputs: BTreeMap<String, Vec<u8>>,
    /// All output files to emit under `<out_dir>`, keyed by forward-slash relative path.
    pub files: BTreeMap<String, Vec<u8>>,
}

/// Summary returned by [`write_generated`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenReport {
    pub protocol_abi_version: String,
    pub written_files: Vec<String>,
    pub pruned_entries: Vec<String>,
}

/// Individual file/directory discrepancy detected by [`check_generated`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriftKind {
    /// Expected generated file is missing from disk.
    Missing,
    /// On-disk file differs byte-for-byte from generated output.
    Modified { has_crlf: bool },
    /// Unexpected stale file or subdirectory exists inside `schemas/` or `ts/`.
    Extra,
}

/// A single drifted entry reported by [`check_generated`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftItem {
    pub rel_path: String,
    pub kind: DriftKind,
}

/// Result of comparing in-memory generated outputs against `<out_dir>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftReport {
    pub protocol_abi_version: String,
    pub expected_file_count: usize,
    pub items: Vec<DriftItem>,
}

impl DriftReport {
    /// Returns `true` when zero files are missing, modified, or extra.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns `true` if any modified file on disk contains CRLF (`\r\n`) bytes.
    #[must_use]
    pub fn has_crlf_drift(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.kind, DriftKind::Modified { has_crlf: true }))
    }

    /// Formats a plain-English report for developers (`REV-017`, `REV-058`).
    #[must_use]
    pub fn format_human_report(&self, out_dir: &Path) -> String {
        if self.is_clean() {
            return format!(
                "Protocol types are up to date ({} files verified in {}).\nPROTOCOL_ABI_VERSION = {}\n",
                self.expected_file_count,
                out_dir.display(),
                self.protocol_abi_version,
            );
        }

        let mut report = String::new();
        report.push_str(&format!(
            "Protocol types drift detected in {} ({} issue(s)):\n",
            out_dir.display(),
            self.items.len()
        ));

        for item in &self.items {
            match item.kind {
                DriftKind::Missing => {
                    report.push_str(&format!("  - missing: {}\n", item.rel_path));
                }
                DriftKind::Modified { has_crlf: true } => {
                    report.push_str(&format!(
                        "  - modified: {} (CRLF \\r\\n line endings detected; LF \\n is required)\n",
                        item.rel_path
                    ));
                }
                DriftKind::Modified { has_crlf: false } => {
                    report.push_str(&format!("  - modified: {}\n", item.rel_path));
                }
                DriftKind::Extra => {
                    report.push_str(&format!("  - extra (stale): {}\n", item.rel_path));
                }
            }
        }

        report.push_str("\nHow to fix:\n");
        report.push_str(
            "  Run `cargo run -p xtask -- codegen` to regenerate and sync all files in packages/protocol-types/generated/.\n",
        );

        if self.has_crlf_drift() {
            report.push_str(
                "  CRLF line-ending hint: One or more drifted files contain Windows CRLF (`\\r\\n`) bytes, whereas canonical generated outputs require LF (`\\n`).\n",
            );
            report.push_str(
                "  Ensure `.gitattributes` enforces `eol=lf` for `packages/protocol-types/generated/**`, check `git config core.autocrlf`, and re-run `cargo run -p xtask -- codegen`.\n",
            );
        }

        report
    }
}

/// Errors that can occur during codegen or drift-checking.
#[derive(Debug)]
pub enum XtaskError {
    /// Failed to serialize a generated JSON Schema document.
    SchemaSerialize(serde_json::Error),
    /// Failed to export a TypeScript DTO definition via `ts-rs`.
    TsExport {
        type_name: &'static str,
        source: ts_rs::ExportError,
    },
    /// A filesystem operation failed at `path`.
    Io { path: PathBuf, source: io::Error },
    /// A directory entry inside a managed output directory had a non-UTF-8 name.
    InvalidFilename { path: PathBuf },
    /// Refused to write into or prune a managed directory that is a symlink or reparse point.
    SymlinkRejected { path: PathBuf },
    /// Unable to resolve the workspace root directory from `CARGO_MANIFEST_DIR`.
    WorkspaceRootNotFound,
}

impl fmt::Display for XtaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SchemaSerialize(error) => {
                write!(
                    f,
                    "failed to serialize JSON Schema for AssetManifest: {error}"
                )
            }
            Self::TsExport { type_name, source } => {
                write!(f, "failed to export TypeScript DTO `{type_name}`: {source}")
            }
            Self::Io { path, source } => {
                write!(f, "I/O error at `{}`: {source}", path.display())
            }
            Self::InvalidFilename { path } => {
                write!(
                    f,
                    "encountered non-UTF-8 file or directory name at `{}`",
                    path.display()
                )
            }
            Self::SymlinkRejected { path } => {
                write!(
                    f,
                    "refusing to write or prune managed path `{}` because it is a symbolic link or reparse point",
                    path.display()
                )
            }
            Self::WorkspaceRootNotFound => {
                write!(f, "unable to locate workspace root from CARGO_MANIFEST_DIR")
            }
        }
    }
}

impl std::error::Error for XtaskError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::SchemaSerialize(error) => Some(error),
            Self::TsExport { source, .. } => Some(source),
            Self::Io { source, .. } => Some(source),
            Self::InvalidFilename { .. }
            | Self::SymlinkRejected { .. }
            | Self::WorkspaceRootNotFound => None,
        }
    }
}

/// Resolves the workspace root directory from `CARGO_MANIFEST_DIR` (`crates/xtask`).
///
/// # Returns
///
/// The absolute [`PathBuf`] two levels above `crates/xtask`.
///
/// # Errors
///
/// Returns [`XtaskError::WorkspaceRootNotFound`] if `CARGO_MANIFEST_DIR` does not
/// have at least two parent directory components.
pub fn workspace_root() -> Result<PathBuf, XtaskError> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or(XtaskError::WorkspaceRootNotFound)
}

/// Returns the default output directory: `<workspace_root>/packages/protocol-types/generated`.
///
/// # Returns
///
/// The default [`PathBuf`] where committed protocol schemas and TypeScript DTOs live.
///
/// # Errors
///
/// Returns [`XtaskError::WorkspaceRootNotFound`] if [`workspace_root`] cannot be resolved.
pub fn default_out_dir() -> Result<PathBuf, XtaskError> {
    Ok(workspace_root()?
        .join("packages")
        .join("protocol-types")
        .join("generated"))
}

/// Normalizes line endings to LF (`\n`) and guarantees a single trailing newline.
#[must_use]
pub fn normalize_lf(input: &str) -> String {
    let mut normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    if !normalized.ends_with('\n') {
        normalized.push('\n');
    }
    normalized
}

/// Computes `PROTOCOL_ABI_VERSION` over sorted `(forward_slash_rel_path, lf_bytes)` pairs
/// using domain separator [`PROTOCOL_ABI_DOMAIN`] and big-endian `u64` length framing
/// (`REV-002`, `REV-036`, `REV-101`).
#[must_use]
pub fn compute_protocol_abi_version(canonical_inputs: &BTreeMap<String, Vec<u8>>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(PROTOCOL_ABI_DOMAIN);
    for (rel_path, file_bytes) in canonical_inputs {
        hasher.update((rel_path.len() as u64).to_be_bytes());
        hasher.update(rel_path.as_bytes());
        hasher.update((file_bytes.len() as u64).to_be_bytes());
        hasher.update(file_bytes);
    }
    encode_lower_hex(&hasher.finalize())
}

fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut hex_output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        hex_output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        hex_output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    hex_output
}

fn export_ts_dto<T: ts_rs::TS + 'static>(
    ts_config: &ts_rs::Config,
    type_name: &'static str,
) -> Result<Vec<u8>, XtaskError> {
    let raw_ts = T::export_to_string(ts_config)
        .map_err(|source| XtaskError::TsExport { type_name, source })?;
    Ok(normalize_lf(&raw_ts).into_bytes())
}

/// Generates all schemas, TypeScript DTOs, `protocol_abi.ts`, and `index.ts` strictly in memory.
///
/// Uses programmatic `ts_rs::Config::default().with_import_extension(Some("js"))`
/// (`ts-rs` 12.0.1 prepends the leading `.` automatically, yielding `./AssetVersion.js`;
/// `REV-036`, `REV-058`) and performs zero filesystem I/O (never creates `bindings/`).
///
/// # Returns
///
/// A [`GeneratedBundle`] containing the deterministic `PROTOCOL_ABI_VERSION`,
/// canonical hash inputs, and complete LF-normalized output file map.
///
/// # Errors
///
/// Returns [`XtaskError::SchemaSerialize`] if JSON Schema serialization fails or
/// [`XtaskError::TsExport`] if `ts-rs` fails to export any DTO definition.
pub fn generate_in_memory() -> Result<GeneratedBundle, XtaskError> {
    let mut canonical_hash_inputs = BTreeMap::new();

    // 1. JSON Schema Draft 2020-12 for AssetManifest.
    let schema = schemars::schema_for!(AssetManifest);
    let schema_json = serde_json::to_string_pretty(&schema).map_err(XtaskError::SchemaSerialize)?;
    canonical_hash_inputs.insert(
        "schemas/AssetManifest.schema.json".to_string(),
        normalize_lf(&schema_json).into_bytes(),
    );

    // 2. TypeScript DTOs via programmatic ts-rs Config (REV-036, REV-058).
    // Note: ts-rs 12.0.1 prepends '.' automatically when formatting import extensions,
    // so passing `Some("js")` produces `./AssetVersion.js` (passing `".js"` would emit `..js`).
    let ts_config = ts_rs::Config::default().with_import_extension(Some("js"));
    canonical_hash_inputs.insert(
        "ts/AssetManifest.ts".to_string(),
        export_ts_dto::<AssetManifest>(&ts_config, "AssetManifest")?,
    );
    canonical_hash_inputs.insert(
        "ts/AssetVersion.ts".to_string(),
        export_ts_dto::<AssetVersion>(&ts_config, "AssetVersion")?,
    );
    canonical_hash_inputs.insert(
        "ts/AtlasDef.ts".to_string(),
        export_ts_dto::<AtlasDef>(&ts_config, "AtlasDef")?,
    );
    canonical_hash_inputs.insert(
        "ts/SpriteRef.ts".to_string(),
        export_ts_dto::<SpriteRef>(&ts_config, "SpriteRef")?,
    );

    // 3. Deterministic PROTOCOL_ABI_VERSION strictly over schema + DTO files.
    let protocol_abi_version = compute_protocol_abi_version(&canonical_hash_inputs);

    // 4. Assemble full output set including protocol_abi.ts and index.ts.
    let mut files = canonical_hash_inputs.clone();

    let protocol_abi_ts =
        format!("export const PROTOCOL_ABI_VERSION = \"{protocol_abi_version}\" as const;\n");
    files.insert(
        "ts/protocol_abi.ts".to_string(),
        protocol_abi_ts.into_bytes(),
    );

    let index_ts = "\
export type { AssetManifest } from \"./AssetManifest.js\";
export type { AssetVersion } from \"./AssetVersion.js\";
export type { AtlasDef } from \"./AtlasDef.js\";
export type { SpriteRef } from \"./SpriteRef.js\";
export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";
";
    files.insert("ts/index.ts".to_string(), index_ts.as_bytes().to_vec());

    Ok(GeneratedBundle {
        protocol_abi_version,
        canonical_hash_inputs,
        files,
    })
}

/// Generates all outputs and writes them under `<out_dir>`, pruning stale files
/// strictly inside `<out_dir>/schemas` and `<out_dir>/ts` (`REV-036`).
///
/// Before creating directories or pruning any entries, inspects `<out_dir>`,
/// `<out_dir>/schemas`, and `<out_dir>/ts` via `symlink_metadata` and refuses to
/// operate on symbolic links or Windows reparse points (such as NTFS junctions).
///
/// # Returns
///
/// A [`CodegenReport`] recording `protocol_abi_version`, all written relative paths,
/// and all pruned stale relative paths.
///
/// # Errors
///
/// Returns:
/// - [`XtaskError::SchemaSerialize`] or [`XtaskError::TsExport`] if in-memory codegen fails.
/// - [`XtaskError::SymlinkRejected`] if `<out_dir>`, `<out_dir>/schemas`, or `<out_dir>/ts`
///   is a symbolic link or Windows reparse point.
/// - [`XtaskError::InvalidFilename`] if a managed directory contains a non-UTF-8 entry name.
/// - [`XtaskError::Io`] if any filesystem metadata, directory creation, prune, or write fails.
pub fn write_generated(out_dir: &Path) -> Result<CodegenReport, XtaskError> {
    let bundle = generate_in_memory()?;
    let normalized_out_dir = normalize_path_for_lstat(out_dir);

    // Validate `<out_dir>` and ALL managed subdirectories BEFORE creating or pruning anything
    // so a symlinked or junctioned target aborts cleanly with zero side effects (`CODE-005`).
    reject_if_symlink_or_reparse(&normalized_out_dir)?;
    for subdir in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdir);
        reject_if_symlink_or_reparse(&dir_path)?;
    }

    for subdir in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdir);
        fs::create_dir_all(&dir_path).map_err(|source| XtaskError::Io {
            path: dir_path,
            source,
        })?;
    }

    let expected_keys: BTreeSet<&str> = bundle.files.keys().map(String::as_str).collect();

    // Prune stale/wrong-case entries and unexpected subdirectories before writing so
    // case-preserving filesystems (Windows NTFS) always materialize exact expected filenames.
    let mut pruned_entries = Vec::new();
    for subdir in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdir);
        prune_stale_in_dir(&dir_path, subdir, &expected_keys, &mut pruned_entries)?;
    }
    pruned_entries.sort();

    let mut written_files = Vec::with_capacity(bundle.files.len());
    for (rel_path, file_bytes) in &bundle.files {
        let full_path = join_rel_path(&normalized_out_dir, rel_path);
        if let Some(parent_dir) = full_path.parent() {
            fs::create_dir_all(parent_dir).map_err(|source| XtaskError::Io {
                path: parent_dir.to_path_buf(),
                source,
            })?;
        }
        fs::write(&full_path, file_bytes).map_err(|source| XtaskError::Io {
            path: full_path,
            source,
        })?;
        written_files.push(rel_path.clone());
    }

    Ok(CodegenReport {
        protocol_abi_version: bundle.protocol_abi_version,
        written_files,
        pruned_entries,
    })
}

/// Checks `<out_dir>/schemas` and `<out_dir>/ts` against freshly generated in-memory
/// outputs for exact file-set equality and byte-for-byte parity (`REV-036`, `REV-058`).
///
/// Symbolic links and Windows reparse points (such as NTFS junctions) are never traversed;
/// they are recorded as non-file drift entries (`DriftKind::Extra` or `DriftKind::Modified`)
/// so cyclic junctions terminate immediately (`CODE-006`).
///
/// # Returns
///
/// A [`DriftReport`] listing any missing, modified, or extra entries in sorted path order.
///
/// # Errors
///
/// Returns:
/// - [`XtaskError::SchemaSerialize`] or [`XtaskError::TsExport`] if in-memory codegen fails.
/// - [`XtaskError::InvalidFilename`] if a managed directory contains a non-UTF-8 entry name.
/// - [`XtaskError::Io`] if inspecting directories or reading managed files fails with an
///   error other than `NotFound` on `<out_dir>/schemas` or `<out_dir>/ts`.
pub fn check_generated(out_dir: &Path) -> Result<DriftReport, XtaskError> {
    let bundle = generate_in_memory()?;
    let normalized_out_dir = normalize_path_for_lstat(out_dir);
    let mut actual_entries = BTreeMap::new();

    for subdir in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdir);
        match fs::symlink_metadata(&dir_path) {
            Ok(metadata) if metadata.is_dir() && !is_symlink_or_reparse(&metadata) => {
                collect_managed_entries(&dir_path, subdir, &mut actual_entries)?;
            }
            Ok(_) => {
                // A non-directory, symbolic link, or Windows reparse point occupies
                // `schemas` or `ts`; record it without descending (`CODE-006`).
                actual_entries.insert((*subdir).to_string(), DiskEntry::NonFile);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(XtaskError::Io {
                    path: dir_path,
                    source,
                });
            }
        }
    }

    let mut drift_items = Vec::new();

    // Check expected files against on-disk entries (exact case-sensitive key lookup).
    for (rel_path, expected_bytes) in &bundle.files {
        match actual_entries.get(rel_path) {
            None => {
                drift_items.push(DriftItem {
                    rel_path: rel_path.clone(),
                    kind: DriftKind::Missing,
                });
            }
            Some(DiskEntry::File(actual_bytes)) => {
                if actual_bytes != expected_bytes {
                    let has_crlf = actual_bytes.windows(2).any(|window| window == b"\r\n");
                    drift_items.push(DriftItem {
                        rel_path: rel_path.clone(),
                        kind: DriftKind::Modified { has_crlf },
                    });
                }
            }
            Some(DiskEntry::NonFile) => {
                drift_items.push(DriftItem {
                    rel_path: rel_path.clone(),
                    kind: DriftKind::Modified { has_crlf: false },
                });
            }
        }
    }

    // Detect any stale extra files, unexpected directories, or links inside `schemas/` or `ts/`.
    for rel_path in actual_entries.keys() {
        if !bundle.files.contains_key(rel_path) {
            drift_items.push(DriftItem {
                rel_path: rel_path.clone(),
                kind: DriftKind::Extra,
            });
        }
    }

    drift_items.sort_by(|left, right| left.rel_path.cmp(&right.rel_path));

    Ok(DriftReport {
        protocol_abi_version: bundle.protocol_abi_version,
        expected_file_count: bundle.files.len(),
        items: drift_items,
    })
}

enum DiskEntry {
    File(Vec<u8>),
    NonFile,
}

/// Strips trailing path separators and trailing `.` components from non-root paths
/// (including Windows verbatim `\\?\...\.` paths) so `symlink_metadata` inspects the
/// target entry itself instead of dereferencing a trailing link or junction.
fn normalize_path_for_lstat(path: &Path) -> PathBuf {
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

#[cfg(not(windows))]
fn is_reparse_point(_metadata: &fs::Metadata) -> bool {
    false
}

/// Returns `true` if `metadata` represents a symbolic link or (on Windows) a reparse point.
fn is_symlink_or_reparse(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink() || is_reparse_point(metadata)
}

/// Inspects `path` via `symlink_metadata` and fails with [`XtaskError::SymlinkRejected`]
/// if it exists and is a symbolic link or Windows reparse point.
fn reject_if_symlink_or_reparse(path: &Path) -> Result<(), XtaskError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_symlink_or_reparse(&metadata) => Err(XtaskError::SymlinkRejected {
            path: path.to_path_buf(),
        }),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(XtaskError::Io {
            path: path.to_path_buf(),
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

#[cfg(not(windows))]
fn remove_symlink_or_reparse(path: &Path, _metadata: &fs::Metadata) -> io::Result<()> {
    fs::remove_file(path)
}

fn collect_managed_entries(
    dir_path: &Path,
    rel_prefix: &str,
    entries_by_rel_path: &mut BTreeMap<String, DiskEntry>,
) -> Result<(), XtaskError> {
    let mut pending_dirs = vec![(dir_path.to_path_buf(), rel_prefix.to_string())];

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
            let rel_path = format!("{current_prefix}/{entry_name}");
            let metadata = fs::symlink_metadata(&entry_path).map_err(|source| XtaskError::Io {
                path: entry_path.clone(),
                source,
            })?;

            if is_symlink_or_reparse(&metadata) {
                // Never descend into or read through symlinks or Windows reparse points (`CODE-006`).
                entries_by_rel_path.insert(rel_path, DiskEntry::NonFile);
            } else if metadata.is_dir() {
                // Record unexpected empty subdirectories so `check` catches them, and descend
                // into non-empty subdirectories so nested files are reported explicitly.
                let mut child_iter =
                    fs::read_dir(&entry_path).map_err(|source| XtaskError::Io {
                        path: entry_path.clone(),
                        source,
                    })?;
                if child_iter.next().is_some() {
                    pending_dirs.push((entry_path, rel_path));
                } else {
                    entries_by_rel_path.insert(rel_path, DiskEntry::NonFile);
                }
            } else if metadata.is_file() {
                let file_bytes = fs::read(&entry_path).map_err(|source| XtaskError::Io {
                    path: entry_path.clone(),
                    source,
                })?;
                entries_by_rel_path.insert(rel_path, DiskEntry::File(file_bytes));
            } else {
                entries_by_rel_path.insert(rel_path, DiskEntry::NonFile);
            }
        }
    }

    Ok(())
}

fn prune_stale_in_dir(
    dir_path: &Path,
    rel_prefix: &str,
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
        let rel_path = format!("{rel_prefix}/{entry_name}");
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
            pruned_entries.push(rel_path);
        } else if metadata.is_dir() {
            // None of the expected outputs live in nested subdirectories under `schemas/` or `ts/`.
            remove_dir_tree_safely(&entry_path)?;
            pruned_entries.push(rel_path);
        } else if !expected_keys.contains(rel_path.as_str()) {
            fs::remove_file(&entry_path).map_err(|source| XtaskError::Io {
                path: entry_path.clone(),
                source,
            })?;
            pruned_entries.push(rel_path);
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

fn join_rel_path(base_dir: &Path, rel_path: &str) -> PathBuf {
    let mut full_path = base_dir.to_path_buf();
    for segment in rel_path.split('/') {
        full_path.push(segment);
    }
    full_path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_path_for_lstat_strips_trailing_dot_segments() {
        assert_eq!(normalize_path_for_lstat(Path::new(".")), PathBuf::from("."));
        assert_eq!(
            normalize_path_for_lstat(Path::new("out/ts/.")),
            PathBuf::from("out/ts")
        );
        #[cfg(windows)]
        {
            assert_eq!(
                normalize_path_for_lstat(Path::new(r"\\?\C:\tmp\ts\.")),
                PathBuf::from(r"\\?\C:\tmp\ts")
            );
        }
    }
}

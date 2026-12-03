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
use std::path::{Path, PathBuf};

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

        let mut out = String::new();
        out.push_str(&format!(
            "Protocol types drift detected in {} ({} issue(s)):\n",
            out_dir.display(),
            self.items.len()
        ));

        for item in &self.items {
            match item.kind {
                DriftKind::Missing => {
                    out.push_str(&format!("  - missing: {}\n", item.rel_path));
                }
                DriftKind::Modified { has_crlf: true } => {
                    out.push_str(&format!(
                        "  - modified: {} (CRLF \\r\\n line endings detected; LF \\n is required)\n",
                        item.rel_path
                    ));
                }
                DriftKind::Modified { has_crlf: false } => {
                    out.push_str(&format!("  - modified: {}\n", item.rel_path));
                }
                DriftKind::Extra => {
                    out.push_str(&format!("  - extra (stale): {}\n", item.rel_path));
                }
            }
        }

        out.push_str("\nHow to fix:\n");
        out.push_str(
            "  Run `cargo run -p xtask -- codegen` to regenerate and sync all files in packages/protocol-types/generated/.\n",
        );

        if self.has_crlf_drift() {
            out.push_str(
                "  CRLF line-ending hint: One or more drifted files contain Windows CRLF (`\\r\\n`) bytes, whereas canonical generated outputs require LF (`\\n`).\n",
            );
            out.push_str(
                "  Ensure `.gitattributes` enforces `eol=lf` for `packages/protocol-types/generated/**`, check `git config core.autocrlf`, and re-run `cargo run -p xtask -- codegen`.\n",
            );
        }

        out
    }
}

/// Errors that can occur during codegen or drift-checking.
#[derive(Debug)]
pub enum XtaskError {
    SchemaSerialize(serde_json::Error),
    TsExport {
        type_name: &'static str,
        source: ts_rs::ExportError,
    },
    Io {
        path: PathBuf,
        source: io::Error,
    },
    InvalidFilename {
        path: PathBuf,
    },
    WorkspaceRootNotFound,
}

impl fmt::Display for XtaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SchemaSerialize(err) => {
                write!(
                    f,
                    "failed to serialize JSON Schema for AssetManifest: {err}"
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
            Self::WorkspaceRootNotFound => {
                write!(f, "unable to locate workspace root from CARGO_MANIFEST_DIR")
            }
        }
    }
}

impl std::error::Error for XtaskError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::SchemaSerialize(err) => Some(err),
            Self::TsExport { source, .. } => Some(source),
            Self::Io { source, .. } => Some(source),
            Self::InvalidFilename { .. } | Self::WorkspaceRootNotFound => None,
        }
    }
}

/// Resolves the workspace root directory from `CARGO_MANIFEST_DIR` (`crates/xtask`).
pub fn workspace_root() -> Result<PathBuf, XtaskError> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or(XtaskError::WorkspaceRootNotFound)
}

/// Returns the default output directory: `<workspace_root>/packages/protocol-types/generated`.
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
    for (rel_path, bytes) in canonical_inputs {
        hasher.update((rel_path.len() as u64).to_be_bytes());
        hasher.update(rel_path.as_bytes());
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    encode_lower_hex(&hasher.finalize())
}

fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn export_ts_dto<T: ts_rs::TS + 'static>(
    cfg: &ts_rs::Config,
    type_name: &'static str,
) -> Result<Vec<u8>, XtaskError> {
    let raw =
        T::export_to_string(cfg).map_err(|source| XtaskError::TsExport { type_name, source })?;
    Ok(normalize_lf(&raw).into_bytes())
}

/// Generates all schemas, TypeScript DTOs, `protocol_abi.ts`, and `index.ts` strictly in memory.
///
/// Uses programmatic `ts_rs::Config::default().with_import_extension(Some(".js"))`
/// (`REV-036`, `REV-058`) and performs zero filesystem I/O (never creates `bindings/`).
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
    let ts_cfg = ts_rs::Config::default().with_import_extension(Some("js"));
    canonical_hash_inputs.insert(
        "ts/AssetManifest.ts".to_string(),
        export_ts_dto::<AssetManifest>(&ts_cfg, "AssetManifest")?,
    );
    canonical_hash_inputs.insert(
        "ts/AssetVersion.ts".to_string(),
        export_ts_dto::<AssetVersion>(&ts_cfg, "AssetVersion")?,
    );
    canonical_hash_inputs.insert(
        "ts/AtlasDef.ts".to_string(),
        export_ts_dto::<AtlasDef>(&ts_cfg, "AtlasDef")?,
    );
    canonical_hash_inputs.insert(
        "ts/SpriteRef.ts".to_string(),
        export_ts_dto::<SpriteRef>(&ts_cfg, "SpriteRef")?,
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
pub fn write_generated(out_dir: &Path) -> Result<CodegenReport, XtaskError> {
    let bundle = generate_in_memory()?;

    for subdir in MANAGED_SUBDIRS {
        let dir_path = out_dir.join(subdir);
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
        let dir_path = out_dir.join(subdir);
        prune_stale_in_dir(&dir_path, subdir, &expected_keys, &mut pruned_entries)?;
    }
    pruned_entries.sort();

    let mut written_files = Vec::with_capacity(bundle.files.len());
    for (rel_path, bytes) in &bundle.files {
        let full_path = join_rel_path(out_dir, rel_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent).map_err(|source| XtaskError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        fs::write(&full_path, bytes).map_err(|source| XtaskError::Io {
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
pub fn check_generated(out_dir: &Path) -> Result<DriftReport, XtaskError> {
    let bundle = generate_in_memory()?;
    let mut actual_entries = BTreeMap::new();

    for subdir in MANAGED_SUBDIRS {
        let dir_path = out_dir.join(subdir);
        match fs::symlink_metadata(&dir_path) {
            Ok(meta) if meta.is_dir() => {
                collect_managed_entries(&dir_path, subdir, &mut actual_entries)?;
            }
            Ok(_) => {
                // Something non-directory occupies `schemas` or `ts`.
                actual_entries.insert((*subdir).to_string(), DiskEntry::NonFile);
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(XtaskError::Io {
                    path: dir_path,
                    source,
                });
            }
        }
    }

    let mut items = Vec::new();

    // Check expected files against on-disk entries (exact case-sensitive key lookup).
    for (rel_path, expected_bytes) in &bundle.files {
        match actual_entries.get(rel_path) {
            None => {
                items.push(DriftItem {
                    rel_path: rel_path.clone(),
                    kind: DriftKind::Missing,
                });
            }
            Some(DiskEntry::File(actual_bytes)) => {
                if actual_bytes != expected_bytes {
                    let has_crlf = actual_bytes.windows(2).any(|w| w == b"\r\n");
                    items.push(DriftItem {
                        rel_path: rel_path.clone(),
                        kind: DriftKind::Modified { has_crlf },
                    });
                }
            }
            Some(DiskEntry::NonFile) => {
                items.push(DriftItem {
                    rel_path: rel_path.clone(),
                    kind: DriftKind::Modified { has_crlf: false },
                });
            }
        }
    }

    // Detect any stale extra files or unexpected directories inside `schemas/` or `ts/`.
    for rel_path in actual_entries.keys() {
        if !bundle.files.contains_key(rel_path) {
            items.push(DriftItem {
                rel_path: rel_path.clone(),
                kind: DriftKind::Extra,
            });
        }
    }

    items.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    Ok(DriftReport {
        protocol_abi_version: bundle.protocol_abi_version,
        expected_file_count: bundle.files.len(),
        items,
    })
}

enum DiskEntry {
    File(Vec<u8>),
    NonFile,
}

fn collect_managed_entries(
    dir_path: &Path,
    rel_prefix: &str,
    out: &mut BTreeMap<String, DiskEntry>,
) -> Result<(), XtaskError> {
    let mut stack = vec![(dir_path.to_path_buf(), rel_prefix.to_string())];

    while let Some((current_dir, current_prefix)) = stack.pop() {
        let entries = fs::read_dir(&current_dir).map_err(|source| XtaskError::Io {
            path: current_dir.clone(),
            source,
        })?;

        for entry_res in entries {
            let entry = entry_res.map_err(|source| XtaskError::Io {
                path: current_dir.clone(),
                source,
            })?;
            let path = entry.path();
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| XtaskError::InvalidFilename { path: path.clone() })?;
            let rel_path = format!("{current_prefix}/{name}");
            let meta = fs::symlink_metadata(&path).map_err(|source| XtaskError::Io {
                path: path.clone(),
                source,
            })?;

            if meta.is_dir() && !meta.file_type().is_symlink() {
                // Record unexpected subdirectories (even if empty) so check catches them,
                // and also descend so nested files are reported explicitly.
                let mut has_children = false;
                let mut child_iter = fs::read_dir(&path).map_err(|source| XtaskError::Io {
                    path: path.clone(),
                    source,
                })?;
                if child_iter.next().is_some() {
                    has_children = true;
                }
                if has_children {
                    stack.push((path, rel_path));
                } else {
                    out.insert(rel_path, DiskEntry::NonFile);
                }
            } else if meta.is_file() && !meta.file_type().is_symlink() {
                let bytes = fs::read(&path).map_err(|source| XtaskError::Io {
                    path: path.clone(),
                    source,
                })?;
                out.insert(rel_path, DiskEntry::File(bytes));
            } else {
                out.insert(rel_path, DiskEntry::NonFile);
            }
        }
    }

    Ok(())
}

fn prune_stale_in_dir(
    dir_path: &Path,
    rel_prefix: &str,
    expected_keys: &BTreeSet<&str>,
    pruned: &mut Vec<String>,
) -> Result<(), XtaskError> {
    let entries = fs::read_dir(dir_path).map_err(|source| XtaskError::Io {
        path: dir_path.to_path_buf(),
        source,
    })?;

    for entry_res in entries {
        let entry = entry_res.map_err(|source| XtaskError::Io {
            path: dir_path.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| XtaskError::InvalidFilename { path: path.clone() })?;
        let rel_path = format!("{rel_prefix}/{name}");
        let meta = fs::symlink_metadata(&path).map_err(|source| XtaskError::Io {
            path: path.clone(),
            source,
        })?;

        if meta.file_type().is_symlink() {
            fs::remove_file(&path).map_err(|source| XtaskError::Io {
                path: path.clone(),
                source,
            })?;
            pruned.push(rel_path);
        } else if meta.is_dir() {
            // None of the expected outputs live in nested subdirectories under schemas/ or ts/.
            fs::remove_dir_all(&path).map_err(|source| XtaskError::Io {
                path: path.clone(),
                source,
            })?;
            pruned.push(rel_path);
        } else if !expected_keys.contains(rel_path.as_str()) {
            fs::remove_file(&path).map_err(|source| XtaskError::Io {
                path: path.clone(),
                source,
            })?;
            pruned.push(rel_path);
        }
    }

    Ok(())
}

fn join_rel_path(base: &Path, rel_path: &str) -> PathBuf {
    let mut full = base.to_path_buf();
    for segment in rel_path.split('/') {
        full.push(segment);
    }
    full
}

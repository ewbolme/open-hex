//! Workspace codegen and drift-check tasks for `packages/protocol-types`.
//!
//! Exports JSON Schema Draft 2020-12 and ESM TypeScript DTOs strictly for the
//! transitive closure of the twelve root wire DTOs (`AssetManifest`, `DomainEvent`,
//! `MemoryEnvelope`, `RoleTopology`, `TurnAction`, `FowView`, `TheaterFowSlice`,
//! `RenderSlice`, `ObserverView`, `TurnEventLog`, `CombatReport`, `CombatReportLog`),
//! rejects disallowed `bigint` tokens, computes the deterministic length-framed SHA-256
//! `PROTOCOL_ABI_VERSION`, and verifies exact byte-for-byte and file-set parity on disk.

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use fog_of_war::{
    CombatReport, CombatReportLog, FowView, ObserverView, RenderSlice, TheaterFowSlice,
    TurnEventLog,
};
use scenario_schema::AssetManifest;
use sha2::{Digest, Sha256};
use sim_core::{DomainEvent, MemoryEnvelope, RoleTopology, TurnAction};
use ts_rs::TypeVisitor;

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
    /// Generated TypeScript output contained a disallowed `bigint` type token.
    BigintTypeRejected { file: String },
    /// Unable to resolve the workspace root directory from `CARGO_MANIFEST_DIR`.
    WorkspaceRootNotFound,
}

impl fmt::Display for XtaskError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SchemaSerialize(error) => {
                write!(
                    formatter,
                    "failed to serialize JSON Schema document: {error}"
                )
            }
            Self::TsExport { type_name, source } => {
                write!(
                    formatter,
                    "failed to export TypeScript DTO `{type_name}`: {source}"
                )
            }
            Self::Io { path, source } => {
                write!(formatter, "I/O error at `{}`: {source}", path.display())
            }
            Self::InvalidFilename { path } => {
                write!(
                    formatter,
                    "encountered non-UTF-8 file or directory name at `{}`",
                    path.display()
                )
            }
            Self::SymlinkRejected { path } => {
                write!(
                    formatter,
                    "refusing to write or prune managed path `{}` because it is a symbolic link or reparse point",
                    path.display()
                )
            }
            Self::BigintTypeRejected { file } => {
                write!(
                    formatter,
                    "disallowed TypeScript `bigint` token detected in generated file `{file}`"
                )
            }
            Self::WorkspaceRootNotFound => {
                write!(
                    formatter,
                    "unable to locate workspace root from CARGO_MANIFEST_DIR"
                )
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
            | Self::BigintTypeRejected { .. }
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

/// Returns `true` when `character` is a valid JavaScript/TypeScript identifier character.
fn is_js_identifier_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

/// Returns `true` when generated TypeScript source `ts_source` contains a standalone `bigint`
/// type token outside identifier substrings.
#[must_use]
pub fn contains_bigint_token(ts_source: &str) -> bool {
    const TOKEN: &str = "bigint";
    for (start_index, _) in ts_source.match_indices(TOKEN) {
        let end_index = start_index + TOKEN.len();
        let preceded_by_ident = ts_source[..start_index]
            .chars()
            .next_back()
            .is_some_and(is_js_identifier_char);
        let followed_by_ident = ts_source[end_index..]
            .chars()
            .next()
            .is_some_and(is_js_identifier_char);
        if !preceded_by_ident && !followed_by_ident {
            return true;
        }
    }
    false
}

/// Validates that no generated `.ts` file in `files` contains a standalone `bigint` type token.
///
/// # Errors
///
/// Returns [`XtaskError::BigintTypeRejected`] naming the first offending `.ts` file path if a
/// `bigint` type token is detected.
pub fn validate_no_bigint_in_ts_files(files: &BTreeMap<String, Vec<u8>>) -> Result<(), XtaskError> {
    for (relative_path, file_bytes) in files {
        if !relative_path.ends_with(".ts") {
            continue;
        }
        let ts_source = String::from_utf8_lossy(file_bytes);
        if contains_bigint_token(&ts_source) {
            return Err(XtaskError::BigintTypeRejected {
                file: relative_path.clone(),
            });
        }
    }
    Ok(())
}

/// Computes `PROTOCOL_ABI_VERSION` over sorted `(forward_slash_relative_path, lf_bytes)` pairs
/// using domain separator [`PROTOCOL_ABI_DOMAIN`] and big-endian `u64` length framing
/// (`REV-002`, `REV-036`, `REV-101`).
#[must_use]
pub fn compute_protocol_abi_version(canonical_inputs: &BTreeMap<String, Vec<u8>>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(PROTOCOL_ABI_DOMAIN);
    for (relative_path, file_bytes) in canonical_inputs {
        hasher.update((relative_path.len() as u64).to_be_bytes());
        hasher.update(relative_path.as_bytes());
        hasher.update((file_bytes.len() as u64).to_be_bytes());
        hasher.update(file_bytes);
    }
    encode_lower_hex(&hasher.finalize())
}

/// Encodes raw digest `bytes` as a lowercase hexadecimal string.
fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut hex_output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        hex_output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        hex_output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    hex_output
}

/// Normalizes dictionary map object schemas emitted with a single `patternProperties` entry and
/// `additionalProperties: false` into the semantically equivalent Draft 2020-12 form using
/// `propertyNames` + typed `additionalProperties` value schema while preserving `schemars::Schema`
/// canonical key serialization order (`INV-7`).
fn normalize_map_object_map(object_map: &mut serde_json::Map<String, serde_json::Value>) {
    let is_object_type = match object_map.get("type") {
        Some(serde_json::Value::String(kind)) => kind == "object",
        Some(serde_json::Value::Array(kinds)) => {
            kinds.iter().any(|item| item.as_str() == Some("object"))
        }
        _ => false,
    };
    let is_single_pattern_map = is_object_type
        && !object_map.contains_key("properties")
        && object_map.get("additionalProperties") == Some(&serde_json::Value::Bool(false))
        && object_map
            .get("patternProperties")
            .and_then(serde_json::Value::as_object)
            .is_some_and(|patterns| patterns.len() == 1);

    if is_single_pattern_map
        && let Some(serde_json::Value::Object(patterns)) = object_map.remove("patternProperties")
        && let Some((key_pattern, value_schema)) = patterns.into_iter().next()
    {
        object_map.insert(
            "propertyNames".to_owned(),
            serde_json::json!({
                "type": "string",
                "pattern": key_pattern,
            }),
        );
        object_map.insert("additionalProperties".to_owned(), value_schema);
    }

    if let Some(serde_json::Value::Object(properties)) = object_map.get_mut("properties") {
        for property_schema in properties.values_mut() {
            if let Some(nested_map) = property_schema.as_object_mut() {
                normalize_map_object_map(nested_map);
            }
        }
    }
    if let Some(serde_json::Value::Object(defs)) = object_map.get_mut("$defs") {
        for def_schema in defs.values_mut() {
            if let Some(nested_map) = def_schema.as_object_mut() {
                normalize_map_object_map(nested_map);
            }
        }
    }
    if let Some(serde_json::Value::Object(additional)) = object_map.get_mut("additionalProperties")
    {
        normalize_map_object_map(additional);
    }
    if let Some(serde_json::Value::Object(items)) = object_map.get_mut("items") {
        normalize_map_object_map(items);
    }
    for combiner in ["oneOf", "anyOf", "allOf"] {
        if let Some(serde_json::Value::Array(branches)) = object_map.get_mut(combiner) {
            for branch_schema in branches {
                if let Some(nested_map) = branch_schema.as_object_mut() {
                    normalize_map_object_map(nested_map);
                }
            }
        }
    }
}

/// Serializes the JSON Schema Draft 2020-12 document for `T` with normalized LF line endings.
fn export_json_schema<T: schemars::JsonSchema>() -> Result<Vec<u8>, XtaskError> {
    let mut schema = schemars::schema_for!(T);
    if let Some(root_map) = schema.as_object_mut() {
        normalize_map_object_map(root_map);
    }
    let schema_json = serde_json::to_string_pretty(&schema).map_err(XtaskError::SchemaSerialize)?;
    Ok(normalize_lf(&schema_json).into_bytes())
}

/// Visitor that discovers and exports the transitive closure of `ts-rs` DTO definitions without
/// maintaining hardcoded duplicate type lists.
struct TsDtoCollector<'a> {
    ts_config: &'a ts_rs::Config,
    visited: BTreeSet<TypeId>,
    exported_dtos: BTreeMap<String, Vec<u8>>,
    error: Option<XtaskError>,
}

impl<'a> TsDtoCollector<'a> {
    /// Creates an empty collector bound to programmatic `ts_config`.
    fn new(ts_config: &'a ts_rs::Config) -> Self {
        Self {
            ts_config,
            visited: BTreeSet::new(),
            exported_dtos: BTreeMap::new(),
            error: None,
        }
    }

    /// Consumes the collector, returning the sorted map of `TypeName -> LF-normalized bytes`.
    fn finish(self) -> Result<BTreeMap<String, Vec<u8>>, XtaskError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        Ok(self.exported_dtos)
    }
}

impl TypeVisitor for TsDtoCollector<'_> {
    fn visit<T: ts_rs::TS + 'static + ?Sized>(&mut self) {
        if self.error.is_some() || !self.visited.insert(TypeId::of::<T>()) {
            return;
        }
        if let Some(output_path) = T::output_path()
            && let Some(type_name) = output_path.file_stem().and_then(|stem| stem.to_str())
        {
            match T::export_to_string(self.ts_config) {
                Ok(raw_ts) => {
                    self.exported_dtos
                        .insert(type_name.to_owned(), normalize_lf(&raw_ts).into_bytes());
                }
                Err(source) => {
                    self.error = Some(XtaskError::TsExport {
                        type_name: std::any::type_name::<T>(),
                        source,
                    });
                    return;
                }
            }
        }
        T::visit_generics(self);
        T::visit_dependencies(self);
    }
}

/// Generates all schemas, TypeScript DTOs, `protocol_abi.ts`, and `index.ts` strictly in memory.
///
/// Uses programmatic `ts_rs::Config::default().with_import_extension(Some("js"))`
/// (`ts-rs` 12.0.1 prepends the leading `.` automatically, yielding `./AssetVersion.js`;
/// `REV-036`, `REV-058`), exports strictly the transitive closure of the twelve root wire DTOs,
/// enforces native `bigint`-token rejection, and performs zero filesystem I/O (never creates
/// `bindings/`).
///
/// # Returns
///
/// A [`GeneratedBundle`] containing the deterministic `PROTOCOL_ABI_VERSION`,
/// canonical hash inputs, and complete LF-normalized output file map.
///
/// # Errors
///
/// Returns [`XtaskError::SchemaSerialize`] if JSON Schema serialization fails,
/// [`XtaskError::TsExport`] if `ts-rs` fails to export any DTO definition, or
/// [`XtaskError::BigintTypeRejected`] if any generated `.ts` file emits a `bigint` token.
pub fn generate_in_memory() -> Result<GeneratedBundle, XtaskError> {
    let mut canonical_hash_inputs = BTreeMap::new();

    // 1. JSON Schema Draft 2020-12 for the twelve root wire DTOs.
    canonical_hash_inputs.insert(
        "schemas/AssetManifest.schema.json".to_string(),
        export_json_schema::<AssetManifest>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/CombatReport.schema.json".to_string(),
        export_json_schema::<CombatReport>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/CombatReportLog.schema.json".to_string(),
        export_json_schema::<CombatReportLog>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/DomainEvent.schema.json".to_string(),
        export_json_schema::<DomainEvent>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/FowView.schema.json".to_string(),
        export_json_schema::<FowView>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/MemoryEnvelope.schema.json".to_string(),
        export_json_schema::<MemoryEnvelope>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/ObserverView.schema.json".to_string(),
        export_json_schema::<ObserverView>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/RenderSlice.schema.json".to_string(),
        export_json_schema::<RenderSlice>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/RoleTopology.schema.json".to_string(),
        export_json_schema::<RoleTopology>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/TheaterFowSlice.schema.json".to_string(),
        export_json_schema::<TheaterFowSlice>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/TurnAction.schema.json".to_string(),
        export_json_schema::<TurnAction>()?,
    );
    canonical_hash_inputs.insert(
        "schemas/TurnEventLog.schema.json".to_string(),
        export_json_schema::<TurnEventLog>()?,
    );

    // 2. Transitive TypeScript DTO closure via programmatic ts-rs Config (REV-036, REV-058).
    // Note: ts-rs 12.0.1 prepends '.' automatically when formatting import extensions,
    // so passing `Some("js")` produces `./AssetVersion.js` (passing `".js"` would emit `..js`).
    let ts_config = ts_rs::Config::default().with_import_extension(Some("js"));
    let mut collector = TsDtoCollector::new(&ts_config);
    collector.visit::<AssetManifest>();
    collector.visit::<CombatReport>();
    collector.visit::<CombatReportLog>();
    collector.visit::<DomainEvent>();
    collector.visit::<FowView>();
    collector.visit::<MemoryEnvelope>();
    collector.visit::<ObserverView>();
    collector.visit::<RenderSlice>();
    collector.visit::<RoleTopology>();
    collector.visit::<TheaterFowSlice>();
    collector.visit::<TurnAction>();
    collector.visit::<TurnEventLog>();
    let exported_dtos = collector.finish()?;

    for (type_name, ts_bytes) in &exported_dtos {
        canonical_hash_inputs.insert(format!("ts/{type_name}.ts"), ts_bytes.clone());
    }

    // 3. Deterministic PROTOCOL_ABI_VERSION strictly over schema + DTO files.
    let protocol_abi_version = compute_protocol_abi_version(&canonical_hash_inputs);

    // 4. Assemble full output set including protocol_abi.ts and sorted index.ts barrel.
    let mut files = canonical_hash_inputs.clone();

    let protocol_abi_ts =
        format!("export const PROTOCOL_ABI_VERSION = \"{protocol_abi_version}\" as const;\n");
    files.insert(
        "ts/protocol_abi.ts".to_string(),
        protocol_abi_ts.into_bytes(),
    );

    let mut index_ts = String::new();
    for type_name in exported_dtos.keys() {
        index_ts.push_str(&format!(
            "export type {{ {type_name} }} from \"./{type_name}.js\";\n"
        ));
    }
    index_ts.push_str("export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";\n");
    files.insert("ts/index.ts".to_string(), index_ts.into_bytes());

    // 5. Fail-closed bigint pipeline guard across all generated `.ts` files (`INV-6`).
    validate_no_bigint_in_ts_files(&files)?;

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
    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        reject_if_symlink_or_reparse(&dir_path)?;
    }

    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        fs::create_dir_all(&dir_path).map_err(|source| XtaskError::Io {
            path: dir_path,
            source,
        })?;
    }

    let expected_keys: BTreeSet<&str> = bundle.files.keys().map(String::as_str).collect();

    // Prune stale/wrong-case entries and unexpected subdirectories before writing so
    // case-preserving filesystems (Windows NTFS) always materialize exact expected filenames.
    let mut pruned_entries = Vec::new();
    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        prune_stale_in_dir(&dir_path, subdirectory, &expected_keys, &mut pruned_entries)?;
    }
    pruned_entries.sort();

    let mut written_files = Vec::with_capacity(bundle.files.len());
    for (relative_path, file_bytes) in &bundle.files {
        let full_path = join_relative_path(&normalized_out_dir, relative_path);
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
        written_files.push(relative_path.clone());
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

    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        match fs::symlink_metadata(&dir_path) {
            Ok(metadata) if metadata.is_dir() && !is_symlink_or_reparse(&metadata) => {
                collect_managed_entries(&dir_path, subdirectory, &mut actual_entries)?;
            }
            Ok(_) => {
                // A non-directory, symbolic link, or Windows reparse point occupies
                // `schemas` or `ts`; record it without descending (`CODE-006`).
                actual_entries.insert((*subdirectory).to_string(), DiskEntry::NonFile);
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
    for (relative_path, expected_bytes) in &bundle.files {
        match actual_entries.get(relative_path) {
            None => {
                drift_items.push(DriftItem {
                    rel_path: relative_path.clone(),
                    kind: DriftKind::Missing,
                });
            }
            Some(DiskEntry::File(actual_bytes)) => {
                if actual_bytes != expected_bytes {
                    let has_crlf = actual_bytes.windows(2).any(|window| window == b"\r\n");
                    drift_items.push(DriftItem {
                        rel_path: relative_path.clone(),
                        kind: DriftKind::Modified { has_crlf },
                    });
                }
            }
            Some(DiskEntry::NonFile) => {
                drift_items.push(DriftItem {
                    rel_path: relative_path.clone(),
                    kind: DriftKind::Modified { has_crlf: false },
                });
            }
        }
    }

    // Detect any stale extra files, unexpected directories, or links inside `schemas/` or `ts/`.
    for relative_path in actual_entries.keys() {
        if !bundle.files.contains_key(relative_path) {
            drift_items.push(DriftItem {
                rel_path: relative_path.clone(),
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

/// Classified on-disk entry encountered while scanning managed output subdirectories.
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

/// Recursively collects managed directory entries into `entries_by_relative_path` without following links.
fn collect_managed_entries(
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
fn prune_stale_in_dir(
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
fn join_relative_path(base_dir: &Path, relative_path: &str) -> PathBuf {
    let mut full_path = base_dir.to_path_buf();
    for segment in relative_path.split('/') {
        full_path.push(segment);
    }
    full_path
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies `normalize_path_for_lstat` strips trailing `.` segments while preserving `.` and verbatim prefixes.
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

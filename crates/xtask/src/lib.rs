//! Workspace codegen and drift-check tasks for `packages/protocol-types` and
//! `crates/tactical_executor/src/protocol_abi.rs`.
//!
//! Exports JSON Schema Draft 2020-12 and ESM TypeScript DTOs strictly for the
//! transitive closure of the forty-five root wire DTOs (twelve Cut 1–3 DTOs, nine
//! Cut 5 `tactical_executor` DTOs and twenty-four Cut 14 `wasm_bridge` DTOs), rejects
//! disallowed `bigint` tokens,
//! computes the deterministic length-framed SHA-256 `PROTOCOL_ABI_VERSION`,
//! syncs the Rust `PROTOCOL_ABI_VERSION` module without including it in
//! `canonical_hash_inputs`, and verifies exact byte-for-byte and file-set parity
//! on disk (`design.md` §2.3.5).

mod filesystem;
mod wasm_bridge_roots;

use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fog_of_war::{
    CombatReport, CombatReportLog, FowView, ObserverView, RenderSlice, TheaterFowSlice,
    TurnEventLog,
};
use scenario_schema::AssetManifest;
use sha2::{Digest, Sha256};
use sim_core::{DomainEvent, MemoryEnvelope, RoleTopology, TurnAction};
use tactical_executor::{
    AirDirectivePlan, EngineTransportRequest, EngineTransportResponse, NavalMissionPlan,
    OperationalPlan, Stage2aDeltaSummary, TacticalExecuteRequest, TacticalExecuteResponse,
    TheaterPlanBundle,
};
use ts_rs::TypeVisitor;

use crate::filesystem::{
    DiskEntry, RustAbiDiskState, collect_managed_entries, inspect_rust_abi_for_check,
    is_symlink_or_reparse, join_relative_path, normalize_path_for_lstat, prune_stale_in_dir,
    validate_out_dir_for_write, validate_rust_abi_for_write,
};
use crate::wasm_bridge_roots::register_wasm_bridge_roots;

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
    /// explicitly excluding `ts/protocol_abi.ts`, `ts/index.ts`, and Rust `protocol_abi.rs`),
    /// sorted by forward-slash path.
    pub canonical_hash_inputs: BTreeMap<String, Vec<u8>>,
    /// All output files to emit under `<out_dir>`, keyed by forward-slash relative path.
    pub files: BTreeMap<String, Vec<u8>>,
}

/// Summary returned by [`write_generated`] and [`write_rust_protocol_abi`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenReport {
    /// Deterministic 64-character lowercase hex `PROTOCOL_ABI_VERSION`.
    pub protocol_abi_version: String,
    /// Relative paths or target labels written during this operation.
    pub written_files: Vec<String>,
    /// Managed stale entries pruned during directory codegen (always empty for single-file Rust ABI writes).
    pub pruned_entries: Vec<String>,
}

/// Individual file/directory discrepancy detected by [`check_generated`] or [`check_rust_protocol_abi`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriftKind {
    /// Expected generated file is missing from disk.
    Missing,
    /// On-disk entry differs byte-for-byte from generated output or is a non-regular file.
    Modified {
        /// `true` when on-disk bytes contain Windows CRLF (`\r\n`) line endings.
        has_crlf: bool,
    },
    /// Unexpected stale file or subdirectory exists inside `schemas/` or `ts/`.
    Extra,
}

/// A single drifted entry reported by [`check_generated`] or [`check_rust_protocol_abi`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftItem {
    /// Relative path (or target filename) of the drifted entry.
    pub rel_path: String,
    /// Classification of the detected discrepancy.
    pub kind: DriftKind,
}

/// Result of comparing in-memory generated outputs against `<out_dir>` or a Rust ABI file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftReport {
    /// Deterministic 64-character lowercase hex `PROTOCOL_ABI_VERSION`.
    pub protocol_abi_version: String,
    /// Number of expected canonical files verified.
    pub expected_file_count: usize,
    /// Sorted list of detected drift items (empty when clean).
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

    /// Formats a plain-English report for developers (`REV-017`, `REV-058`, `design.md` §2.3.5).
    #[must_use]
    pub fn format_human_report(&self, target_path: &Path) -> String {
        if self.is_clean() {
            return format!(
                "Protocol types are up to date ({} file(s) verified in {}).\nPROTOCOL_ABI_VERSION = {}\n",
                self.expected_file_count,
                target_path.display(),
                self.protocol_abi_version,
            );
        }

        let mut report = String::new();
        report.push_str(&format!(
            "Protocol types drift detected in {} ({} issue(s)):\n",
            target_path.display(),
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
            "  Run `cargo run -p xtask -- codegen` to regenerate and sync packages/protocol-types/generated/ and crates/tactical_executor/src/protocol_abi.rs.\n",
        );

        if self.has_crlf_drift() {
            report.push_str(
                "  CRLF line-ending hint: One or more drifted files contain Windows CRLF (`\\r\\n`) bytes, whereas canonical generated outputs require LF (`\\n`).\n",
            );
            report.push_str(
                "  Ensure `.gitattributes` enforces `eol=lf` for `packages/protocol-types/generated/**` and `crates/tactical_executor/src/protocol_abi.rs`, check `git config core.autocrlf`, and re-run `cargo run -p xtask -- codegen`.\n",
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
        /// Rust type name whose `ts-rs` export failed.
        type_name: &'static str,
        /// Underlying `ts-rs` export error.
        source: ts_rs::ExportError,
    },
    /// A filesystem operation or path-kind policy check failed at `path`.
    Io {
        /// Offending filesystem path.
        path: PathBuf,
        /// Underlying I/O or validation error.
        source: io::Error,
    },
    /// A directory entry inside a managed output directory had a non-UTF-8 name.
    InvalidFilename {
        /// Path containing a non-UTF-8 filename component.
        path: PathBuf,
    },
    /// Refused to write into, inspect, or prune a path that is a symlink or reparse point.
    SymlinkRejected {
        /// Offending symbolic link or Windows reparse point path.
        path: PathBuf,
    },
    /// Generated TypeScript output contained a disallowed `bigint` type token.
    BigintTypeRejected {
        /// Relative `.ts` file path where a `bigint` token was detected.
        file: String,
    },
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
                    "xtask policy error: refusing to access symbolic link or reparse point `{}`; restore a regular file or non-symlink directory",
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

/// Returns the default Rust protocol ABI output file:
/// `<workspace_root>/crates/tactical_executor/src/protocol_abi.rs`.
///
/// # Returns
///
/// The default [`PathBuf`] where the synced Rust `PROTOCOL_ABI_VERSION` module lives.
///
/// # Errors
///
/// Returns [`XtaskError::WorkspaceRootNotFound`] if [`workspace_root`] cannot be resolved.
pub fn default_rust_abi_file() -> Result<PathBuf, XtaskError> {
    Ok(workspace_root()?
        .join("crates")
        .join("tactical_executor")
        .join("src")
        .join("protocol_abi.rs"))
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

/// Renders the canonical `rustfmt`-clean LF-normalized Rust `PROTOCOL_ABI_VERSION` module bytes.
fn render_rust_protocol_abi(protocol_abi_version: &str) -> Vec<u8> {
    format!(
        "//! Generated `PROTOCOL_ABI_VERSION` fingerprint synced with `packages/protocol-types` via `xtask`.\n\n\
         /// Canonical 64-character lowercase hex SHA-256 ABI version synced with `packages/protocol-types`.\n\
         pub const PROTOCOL_ABI_VERSION: &str =\n    \"{protocol_abi_version}\";\n"
    )
    .into_bytes()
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

/// Registers one root wire DTO into both the canonical JSON Schema map and the `ts-rs` collector.
fn register_root_wire_dto<T: schemars::JsonSchema + ts_rs::TS + 'static>(
    schema_name: &str,
    canonical_hash_inputs: &mut BTreeMap<String, Vec<u8>>,
    collector: &mut TsDtoCollector<'_>,
) -> Result<(), XtaskError> {
    canonical_hash_inputs.insert(
        format!("schemas/{schema_name}.schema.json"),
        export_json_schema::<T>()?,
    );
    collector.visit::<T>();
    Ok(())
}

/// Generates all schemas, TypeScript DTOs, `protocol_abi.ts`, and `index.ts` strictly in memory.
///
/// Uses programmatic `ts_rs::Config::default().with_import_extension(Some("js"))`
/// (`ts-rs` 12.0.1 prepends the leading `.` automatically, yielding `./AssetVersion.js`;
/// `REV-036`, `REV-058`), exports strictly the transitive closure of the forty-five root wire DTOs,
/// enforces native `bigint`-token rejection, excludes `protocol_abi.ts`, `index.ts`, and
/// `protocol_abi.rs` from `canonical_hash_inputs`, and performs zero filesystem I/O.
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
    let ts_config = ts_rs::Config::default().with_import_extension(Some("js"));
    let mut collector = TsDtoCollector::new(&ts_config);

    // Cut 1–3 root wire DTOs (12)
    register_root_wire_dto::<AssetManifest>(
        "AssetManifest",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<CombatReport>(
        "CombatReport",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<CombatReportLog>(
        "CombatReportLog",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<DomainEvent>(
        "DomainEvent",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<FowView>("FowView", &mut canonical_hash_inputs, &mut collector)?;
    register_root_wire_dto::<MemoryEnvelope>(
        "MemoryEnvelope",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<ObserverView>(
        "ObserverView",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<RenderSlice>(
        "RenderSlice",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<RoleTopology>(
        "RoleTopology",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<TheaterFowSlice>(
        "TheaterFowSlice",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<TurnAction>("TurnAction", &mut canonical_hash_inputs, &mut collector)?;
    register_root_wire_dto::<TurnEventLog>(
        "TurnEventLog",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;

    // Cut 5 net-new tactical_executor root wire DTOs (9)
    register_root_wire_dto::<AirDirectivePlan>(
        "AirDirectivePlan",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<EngineTransportRequest>(
        "EngineTransportRequest",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<EngineTransportResponse>(
        "EngineTransportResponse",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<NavalMissionPlan>(
        "NavalMissionPlan",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<OperationalPlan>(
        "OperationalPlan",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<Stage2aDeltaSummary>(
        "Stage2aDeltaSummary",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<TacticalExecuteRequest>(
        "TacticalExecuteRequest",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<TacticalExecuteResponse>(
        "TacticalExecuteResponse",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;
    register_root_wire_dto::<TheaterPlanBundle>(
        "TheaterPlanBundle",
        &mut canonical_hash_inputs,
        &mut collector,
    )?;

    // Cut 14 net-new wasm_bridge root wire DTOs (24)
    register_wasm_bridge_roots(&mut canonical_hash_inputs, &mut collector)?;

    let exported_dtos = collector.finish()?;
    for (type_name, ts_bytes) in &exported_dtos {
        canonical_hash_inputs.insert(format!("ts/{type_name}.ts"), ts_bytes.clone());
    }

    let protocol_abi_version = compute_protocol_abi_version(&canonical_hash_inputs);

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

    validate_no_bigint_in_ts_files(&files)?;

    Ok(GeneratedBundle {
        protocol_abi_version,
        canonical_hash_inputs,
        files,
    })
}

/// Writes a pre-generated [`GeneratedBundle`] into a pre-validated `normalized_out_dir`.
fn write_generated_from_bundle(
    normalized_out_dir: &Path,
    bundle: &GeneratedBundle,
) -> Result<CodegenReport, XtaskError> {
    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        fs::create_dir_all(&dir_path).map_err(|source| XtaskError::Io {
            path: dir_path,
            source,
        })?;
    }

    let expected_keys: BTreeSet<&str> = bundle.files.keys().map(String::as_str).collect();
    let mut pruned_entries = Vec::new();
    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        prune_stale_in_dir(&dir_path, subdirectory, &expected_keys, &mut pruned_entries)?;
    }
    pruned_entries.sort();

    let mut written_files = Vec::with_capacity(bundle.files.len());
    for (relative_path, file_bytes) in &bundle.files {
        let full_path = join_relative_path(normalized_out_dir, relative_path);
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
        protocol_abi_version: bundle.protocol_abi_version.clone(),
        written_files,
        pruned_entries,
    })
}

/// Writes the single Rust `PROTOCOL_ABI_VERSION` file for `bundle` to a pre-validated path.
fn write_rust_protocol_abi_from_bundle(
    normalized_abi_path: &Path,
    bundle: &GeneratedBundle,
) -> Result<CodegenReport, XtaskError> {
    let rust_bytes = render_rust_protocol_abi(&bundle.protocol_abi_version);
    fs::write(normalized_abi_path, &rust_bytes).map_err(|source| XtaskError::Io {
        path: normalized_abi_path.to_path_buf(),
        source,
    })?;
    let file_label = normalized_abi_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("protocol_abi.rs")
        .to_owned();

    Ok(CodegenReport {
        protocol_abi_version: bundle.protocol_abi_version.clone(),
        written_files: vec![file_label],
        pruned_entries: Vec::new(),
    })
}

/// Rejects symlink/reparse `<out_dir>` targets and scans all managed subdirectories into a map.
fn scan_managed_subdirectories(
    normalized_out_dir: &Path,
) -> Result<BTreeMap<String, DiskEntry>, XtaskError> {
    match fs::symlink_metadata(normalized_out_dir) {
        Ok(metadata) if is_symlink_or_reparse(&metadata) => {
            return Err(XtaskError::SymlinkRejected {
                path: normalized_out_dir.to_path_buf(),
            });
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(XtaskError::Io {
                path: normalized_out_dir.to_path_buf(),
                source,
            });
        }
    }

    let mut actual_entries = BTreeMap::new();
    for subdirectory in MANAGED_SUBDIRS {
        let dir_path = normalized_out_dir.join(subdirectory);
        match fs::symlink_metadata(&dir_path) {
            Ok(metadata) if metadata.is_dir() && !is_symlink_or_reparse(&metadata) => {
                collect_managed_entries(&dir_path, subdirectory, &mut actual_entries)?;
            }
            Ok(_) => {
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
    Ok(actual_entries)
}

/// Checks `<out_dir>` against a pre-generated [`GeneratedBundle`].
fn check_generated_from_bundle(
    out_dir: &Path,
    bundle: &GeneratedBundle,
) -> Result<DriftReport, XtaskError> {
    let normalized_out_dir = normalize_path_for_lstat(out_dir);
    let actual_entries = scan_managed_subdirectories(&normalized_out_dir)?;

    let mut drift_items = Vec::new();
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
        protocol_abi_version: bundle.protocol_abi_version.clone(),
        expected_file_count: bundle.files.len(),
        items: drift_items,
    })
}

/// Checks a single Rust `protocol_abi.rs` file against a pre-generated [`GeneratedBundle`].
fn check_rust_protocol_abi_from_bundle(
    path: &Path,
    bundle: &GeneratedBundle,
) -> Result<DriftReport, XtaskError> {
    let (normalized_path, disk_state) = inspect_rust_abi_for_check(path)?;
    let expected_bytes = render_rust_protocol_abi(&bundle.protocol_abi_version);
    let file_label = normalized_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("protocol_abi.rs")
        .to_owned();

    let mut items = Vec::new();
    match disk_state {
        RustAbiDiskState::Missing => items.push(DriftItem {
            rel_path: file_label,
            kind: DriftKind::Missing,
        }),
        RustAbiDiskState::RegularFile(actual_bytes) => {
            if actual_bytes != expected_bytes {
                let has_crlf = actual_bytes.windows(2).any(|window| window == b"\r\n");
                items.push(DriftItem {
                    rel_path: file_label,
                    kind: DriftKind::Modified { has_crlf },
                });
            }
        }
        RustAbiDiskState::NonRegularFile => items.push(DriftItem {
            rel_path: file_label,
            kind: DriftKind::Modified { has_crlf: false },
        }),
    }

    Ok(DriftReport {
        protocol_abi_version: bundle.protocol_abi_version.clone(),
        expected_file_count: 1,
        items,
    })
}

/// Generates all outputs and writes them under `<out_dir>`, pruning stale files
/// strictly inside `<out_dir>/schemas` and `<out_dir>/ts` (`REV-036`).
///
/// # Errors
///
/// Returns [`XtaskError::SymlinkRejected`] if `<out_dir>`, `<out_dir>/schemas`, or
/// `<out_dir>/ts` is a symbolic link or Windows reparse point, [`XtaskError::Io`] on
/// non-directory or filesystem errors, or codegen errors.
pub fn write_generated(out_dir: &Path) -> Result<CodegenReport, XtaskError> {
    let bundle = generate_in_memory()?;
    let normalized_out_dir = validate_out_dir_for_write(out_dir)?;
    write_generated_from_bundle(&normalized_out_dir, &bundle)
}

/// Checks `<out_dir>/schemas` and `<out_dir>/ts` against freshly generated in-memory
/// outputs for exact file-set equality and byte-for-byte parity (`REV-036`, `REV-058`).
///
/// # Errors
///
/// Returns [`XtaskError::SymlinkRejected`] if `<out_dir>` is a symbolic link or Windows reparse
/// point, codegen errors, [`XtaskError::InvalidFilename`], or [`XtaskError::Io`] on unreadable
/// entries.
pub fn check_generated(out_dir: &Path) -> Result<DriftReport, XtaskError> {
    let bundle = generate_in_memory()?;
    check_generated_from_bundle(out_dir, &bundle)
}

/// Writes the LF-normalized Rust `PROTOCOL_ABI_VERSION` module strictly to `path` without
/// scanning or pruning sibling `.rs` files in `path.parent()` (`design.md` §2.3.5).
///
/// # Errors
///
/// Returns [`XtaskError::SymlinkRejected`] if `path` or `path.parent()` is a symbolic link or
/// Windows reparse point, or [`XtaskError::Io`] on missing/non-directory parent or non-regular target.
pub fn write_rust_protocol_abi(path: &Path) -> Result<CodegenReport, XtaskError> {
    let bundle = generate_in_memory()?;
    let normalized_abi_path = validate_rust_abi_for_write(path)?;
    write_rust_protocol_abi_from_bundle(&normalized_abi_path, &bundle)
}

/// Checks `path` for byte-for-byte parity against the freshly generated Rust `PROTOCOL_ABI_VERSION`
/// module, reporting missing, modified, CRLF, or non-file drift (`design.md` §2.3.5).
///
/// # Errors
///
/// Returns [`XtaskError::SymlinkRejected`] if `path` or `path.parent()` is a symbolic link or
/// Windows reparse point, or [`XtaskError::Io`] on missing/non-directory parent or read failure.
pub fn check_rust_protocol_abi(path: &Path) -> Result<DriftReport, XtaskError> {
    let bundle = generate_in_memory()?;
    check_rust_protocol_abi_from_bundle(path, &bundle)
}

/// Pre-validates BOTH `out_dir` and optional `rust_abi_file` before performing any filesystem
/// mutation, then writes all active targets from one shared in-memory codegen pass
/// (`design.md` §2.3.5).
///
/// # Errors
///
/// Returns [`XtaskError`] before mutating either target if in-memory codegen or dual-target
/// pre-validation fails.
pub fn write_all_targets(
    out_dir: &Path,
    rust_abi_file: Option<&Path>,
) -> Result<(CodegenReport, Option<CodegenReport>), XtaskError> {
    let bundle = generate_in_memory()?;
    let normalized_out_dir = validate_out_dir_for_write(out_dir)?;
    let normalized_abi_path = match rust_abi_file {
        Some(path) => Some(validate_rust_abi_for_write(path)?),
        None => None,
    };

    let out_report = write_generated_from_bundle(&normalized_out_dir, &bundle)?;
    let rust_report = match normalized_abi_path {
        Some(path) => Some(write_rust_protocol_abi_from_bundle(&path, &bundle)?),
        None => None,
    };
    Ok((out_report, rust_report))
}

/// Verifies `out_dir` and optional `rust_abi_file` against one shared in-memory codegen pass
/// (`design.md` §2.3.5).
///
/// # Errors
///
/// Returns [`XtaskError`] on in-memory codegen, symlink policy, or filesystem read failures.
pub fn check_all_targets(
    out_dir: &Path,
    rust_abi_file: Option<&Path>,
) -> Result<(DriftReport, Option<DriftReport>), XtaskError> {
    let bundle = generate_in_memory()?;
    let out_report = check_generated_from_bundle(out_dir, &bundle)?;
    let rust_report = match rust_abi_file {
        Some(path) => Some(check_rust_protocol_abi_from_bundle(path, &bundle)?),
        None => None,
    };
    Ok((out_report, rust_report))
}

/// Unit tests verifying `xtask` path normalization helpers.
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

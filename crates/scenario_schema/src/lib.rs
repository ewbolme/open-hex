#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Authoritative scenario-pack schema, safe declarative loader, static validator,
//! canonical SHA-256 hasher, and reproducible `.openhex` packager for `open-hex`.

pub mod error;
mod hash;
mod loader;
#[cfg(not(target_arch = "wasm32"))]
mod pack;
mod source;
pub mod types;
mod validate;

pub use error::{AssetOverrideSection, ErrorCode, ScenarioError, ScenarioWarning};
pub use types::*;

/// Exact supported scenario schema version.
pub const SCHEMA_VERSION: &str = "1.0";
/// Exact supported simulation ruleset version.
pub const RULESET_VERSION: &str = "1.0";
/// Exact supported canonical hash algorithm version.
pub const CANONICAL_HASH_VERSION: &str = "1.0";
/// Exact supported major version for `AssetManifest`.
pub const SUPPORTED_ASSET_MANIFEST_MAJOR: u16 = 1;
/// Reserved v1 default material slug (never auto-populated into empty `MaterialMap`s).
pub const DEFAULT_MATERIAL_ID: &str = "raw_materials";

/// Maximum compressed `.openhex` / `.zip` archive size in bytes (256 MiB, `RSK-052`).
pub const MAX_ARCHIVE_COMPRESSED_BYTES: usize = 256 * 1024 * 1024;
/// Maximum total entry count (files + directories) in a pack (`RSK-052`).
pub const MAX_ARCHIVE_ENTRIES: usize = 1_024;
/// Maximum UTF-8 byte length of a normalized pack-relative path (`RSK-052`, `CODE-001`).
pub const MAX_REL_PATH_BYTES: usize = 1_024;
/// Maximum `/`-separated segment depth of a normalized pack-relative path (`RSK-052`, `CODE-001`).
pub const MAX_REL_PATH_SEGMENTS: usize = 32;
/// Maximum cumulative decompressed bytes across all entries in a pack (256 MiB, `RSK-052`).
pub const MAX_TOTAL_DECOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum decompressed bytes for any single file in a pack (64 MiB, `RSK-052`).
pub const MAX_SINGLE_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum hex count (`u32::from(width) * u32::from(height)`) on a scenario map (`RSK-052`).
pub const MAX_HEX_COUNT: usize = 1_048_576;
/// Maximum PNG atlas width or height in pixels (`RSK-052`).
pub const MAX_PNG_DIMENSION: u32 = 4_096;
/// Maximum nesting depth of `ConditionExpr` (leaf depth = 1, `RSK-052`).
pub const MAX_EVENT_CONDITION_DEPTH: u8 = 8;

/// Immutable static topology sanity ceiling on `RolesSpec::staff_cycle` stages (`RSK-041`).
///
/// `MAX_STAFF_STAGES = 16` provides forward-compatible headroom above v1's effective
/// 5-wave bound (3 `Strategic` archetypes plus `Report` and `Operational` theater waves).
/// Static validation checks `staff_cycle.len() <= MAX_STAFF_STAGES` prior to checking
/// `(phase, RoleArchetype)` uniqueness (`REV-092`). Runtime LLM budgets remain owned
/// by `llm_orchestrator` (Cut 7).
pub const MAX_STAFF_STAGES: usize = 16;
/// Maximum `TheaterBranchCommand` nodes / theater roles per `MajorPower` (`RSK-041`).
pub const MAX_THEATERS_PER_POWER: usize = 32;
/// Maximum `MajorPower` entries in a scenario (`RSK-041`).
pub const MAX_MAJOR_POWERS: usize = 32;
/// Maximum national R&D affinity in basis points (`20_000` bps = 200%).
pub const MAX_TECH_AFFINITY_BPS: u16 = 20_000;

/// Target-agnostic loader ingesting a `.openhex` / `.zip` byte buffer on native and `wasm32`.
///
/// Enforces archive containment caps, manifest-first version gating, strict declarative
/// JSON/TOML parsing (`#[serde(deny_unknown_fields)]` with duplicate-key rejection),
/// static graph and domain validation, PNG `IHDR`/sprite validation, canonical
/// normalization, and deterministic SHA-256 hashing.
///
/// # Returns
///
/// Returns a validated, canonically normalized [`LoadedScenario`] containing the
/// gameplay [`ScenarioBundle`], its deterministic [`ScenarioBundleHash`], non-gameplay
/// [`PackMetadata`], optional [`ValidatedAssets`], and any non-fatal [`ScenarioWarning`]s.
///
/// # Errors
///
/// Returns a strictly non-reflecting [`ScenarioError`] (`INV-2`) if:
/// - `bytes` exceeds [`MAX_ARCHIVE_COMPRESSED_BYTES`] or decompressed content exceeds
///   [`MAX_SINGLE_FILE_BYTES`] or [`MAX_TOTAL_DECOMPRESSED_BYTES`]
///   ([`ErrorCode::SizeLimitExceeded`]);
/// - the archive contains more than [`MAX_ARCHIVE_ENTRIES`] entries
///   ([`ErrorCode::EntryLimitExceeded`]);
/// - entry names violate relative-path containment caps ([`MAX_REL_PATH_BYTES`],
///   [`MAX_REL_PATH_SEGMENTS`], forbidden characters, or Unicode Bidi/invisible controls),
///   collide case-insensitively, duplicate entries, represent symlinks, or include
///   unreferenced stray files ([`ErrorCode::PathInvalid`], [`ErrorCode::CaseCollision`],
///   [`ErrorCode::DuplicateEntry`], [`ErrorCode::SymlinkRejected`], [`ErrorCode::StrayFile`]);
/// - the root manifest (`scenario.toml` XOR `scenario.json`) is missing, ambiguous, uses
///   an unsupported file extension, or mismatches exact schema, ruleset, canonical-hash,
///   or asset-manifest major versions ([`ErrorCode::MissingManifest`],
///   [`ErrorCode::AmbiguousManifest`], [`ErrorCode::UnsupportedFormat`],
///   [`ErrorCode::VersionMismatch`]);
/// - the ZIP container or any JSON/TOML module fails parsing or contains duplicate keys
///   or unknown fields ([`ErrorCode::ParseError`], [`ErrorCode::DuplicateKey`],
///   [`ErrorCode::UnknownField`]);
/// - static domain, topology, referential, or PNG/sprite asset checks fail
///   ([`ErrorCode::ValidationFailed`], [`ErrorCode::InvalidAsset`]).
pub fn load_from_zip_bytes(bytes: &[u8]) -> Result<LoadedScenario, ScenarioError> {
    loader::load_from_zip_bytes(bytes)
}

/// Native-only loader ingesting an unpacked scenario directory from disk.
///
/// Walks `root` iteratively with the same containment caps, relative-path rules,
/// manifest version gates, static validation, and canonical normalization as
/// [`load_from_zip_bytes`].
///
/// # Returns
///
/// Returns a validated, canonically normalized [`LoadedScenario`] whose `bundle` and
/// `bundle_hash` are bit-identical to loading an equivalent `.openhex` archive via
/// [`load_from_zip_bytes`].
///
/// # Errors
///
/// Returns a strictly non-reflecting [`ScenarioError`] (`INV-2`) if:
/// - `root` cannot be read or is not a plain directory ([`ErrorCode::IoError`]);
/// - `root` or any traversed entry is a symbolic link, Windows NTFS reparse point, or
///   special file ([`ErrorCode::SymlinkRejected`]);
/// - any path, entry-count, size-cap, manifest, version, parsing, static-validation,
///   stray-file, or asset check fails (see [`load_from_zip_bytes`] for the full list of
///   [`ErrorCode`] classes).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_from_dir(root: &std::path::Path) -> Result<LoadedScenario, ScenarioError> {
    loader::load_from_dir(root)
}

/// Computes the canonical SHA-256 `ScenarioBundleHash` over gameplay structures only
/// (excluding `PackFiles`, `PackMetadata`, `AssetManifest`, and PNG blobs).
///
/// # Precondition (`REV-075`)
///
/// `bundle` MUST be a canonically normalized [`ScenarioBundle`] produced by
/// [`load_from_zip_bytes`] or `load_from_dir`. Passing a manually mutated or
/// unnormalized `ScenarioBundle` (for example, containing zero-valued `MaterialMap`
/// entries, unsorted `fixed_attachments`/`TransferHexes`/`minor_mobilization_forces`,
/// no-op `CanonicalHexOverride` entries, or `InitialAlignment { bps: 0, .. }`) will
/// not match the canonical digest produced by the loader.
///
/// # Returns
///
/// Returns the deterministic 32-byte [`ScenarioBundleHash`] computed by streaming
/// compact JSON over `bundle` after the domain separator `b"open-hex:scenario-bundle:v1\0"`.
///
/// # Errors
///
/// Returns a strictly non-reflecting [`ScenarioError`] with [`ErrorCode::ParseError`] if
/// canonical JSON serialization of `bundle` fails unexpectedly.
pub fn compute_bundle_hash(bundle: &ScenarioBundle) -> Result<ScenarioBundleHash, ScenarioError> {
    hash::compute_bundle_hash(bundle)
}

/// Read-only validator checking that a [`ScenarioBundle`] satisfies all static domain rules
/// and canonical normalization invariants without mutating `bundle`.
///
/// # Returns
///
/// Returns `Ok(())` when `bundle` is statically valid and already canonically normalized.
///
/// # Errors
///
/// Returns a non-reflecting [`ScenarioError`] with [`ErrorCode::VersionMismatch`] if any
/// version header in `bundle.meta` mismatches the supported constants, or
/// [`ErrorCode::ValidationFailed`] if any static domain rule or canonical normalization
/// invariant is violated.
pub fn validate_canonical_bundle(bundle: &ScenarioBundle) -> Result<(), ScenarioError> {
    validate::validate_canonical_bundle(bundle)
}

/// Returns `true` if `value` satisfies the machine-matched key/flag string hygiene policy:
/// non-empty (not whitespace-only), at most 256 UTF-8 bytes, and free of control, Unicode Bidi,
/// zero-width space, BOM, ZWNJ (`U+200C`), and ZWJ (`U+200D`) characters.
pub fn is_valid_key_string(value: &str) -> bool {
    validate::is_valid_key_string(value)
}

/// Native-only reproducible `.openhex` packager (`REV-039`, decoupled from `feature = "cli"`).
///
/// Rejects `out_path` targets resolving inside `root`, ingests `root` once into an
/// in-memory `PackSource`, validates that exact snapshot (preventing TOCTOU drift), and
/// writes a deterministic Deflate-compressed ZIP archive atomically via a sibling
/// temporary file in `out_path.parent()`.
///
/// # Returns
///
/// Returns a [`PackSummary`] containing the destination path, packed file entry count,
/// compressed archive byte length, canonical [`ScenarioBundleHash`], and any non-fatal
/// [`ScenarioWarning`]s.
///
/// # Errors
///
/// On any error, `out_path` is left untouched (neither created nor modified). Returns a
/// strictly non-reflecting [`ScenarioError`] (`INV-2`) if:
/// - `out_path` resolves inside `root`, has an invalid path structure, or targets an
///   existing directory, symbolic link, Windows NTFS reparse point, or special file; or
///   `root` is not a directory ([`ErrorCode::UsageError`]);
/// - `root` itself or any entry discovered while traversing `root` is a symbolic link,
///   Windows NTFS reparse point, or special file ([`ErrorCode::SymlinkRejected`]);
/// - `out_path`'s parent directory does not exist, reading `root` fails, or writing /
///   atomically replacing `out_path` fails ([`ErrorCode::IoError`]);
/// - `root` fails any containment, manifest, version, parsing, static-validation,
///   stray-file, or asset rule enforced by [`load_from_dir`];
/// - the generated `.openhex` archive exceeds [`MAX_ARCHIVE_COMPRESSED_BYTES`]
///   ([`ErrorCode::SizeLimitExceeded`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn pack_dir_to_openhex(
    root: &std::path::Path,
    out_path: &std::path::Path,
) -> Result<PackSummary, ScenarioError> {
    pack::pack_dir_to_openhex(root, out_path)
}

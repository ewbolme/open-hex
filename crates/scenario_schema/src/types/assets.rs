//! Cross-language `AssetManifest` DTOs (`codegen`-gated via `schemars` + `ts-rs`, `REV-036`).
//!
//! Auto-export attributes are intentionally omitted (`REV-036`) so running `cargo test`
//! never writes stray TypeScript bindings inside `crates/scenario_schema`; `crates/xtask`
//! exports JSON Schema Draft 2020-12 and ESM TypeScript DTOs programmatically into
//! `packages/protocol-types/generated/`.
//!
//! Note: `schemars` and `ts-rs` embed item and field `///` rustdoc comments directly into
//! generated JSON Schema and TypeScript outputs (which feed `PROTOCOL_ABI_VERSION`). Keep
//! the `///` doc comments on the codegen structs below in sync with `cargo run -p xtask -- check`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Canonical `stamp_overrides` key set recognized in v1 validation (`REV-015`, `REV-043`).
pub const CANONICAL_STAMP_KEYS: &[&str] = &[
    "city",
    "capital",
    "port",
    "airfield",
    "depot",
    "fort",
    "mine",
    "civilian_factory",
    "military_factory",
    "rail",
    "road",
    "river",
    "strait",
    "field_hq",
];

// Note: keep `///` comments on codegen structs below unchanged unless regenerating
// `packages/protocol-types/generated/` via `cargo run -p xtask -- codegen`.

/// Cosmetic sprite-atlas override manifest (excluded from `ScenarioBundleHash`, `RSK-086`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AssetManifest {
    // Major asset schema version must equal `SUPPORTED_ASSET_MANIFEST_MAJOR` (1).
    pub asset_manifest_version: AssetVersion,
    // Named PNG sprite atlases keyed by atlas identifier.
    pub atlases: BTreeMap<String, AtlasDef>,
    // Optional sprite overrides keyed by `TerrainType::as_str`.
    #[serde(default)]
    pub terrain_overrides: BTreeMap<String, SpriteRef>,
    // Optional sprite overrides keyed by scenario `UnitTypeId`.
    #[serde(default)]
    pub unit_overrides: BTreeMap<String, SpriteRef>,
    // Optional sprite overrides keyed by `CANONICAL_STAMP_KEYS`.
    #[serde(default)]
    pub stamp_overrides: BTreeMap<String, SpriteRef>,
}

/// Semantic version pair for [`AssetManifest`] (`major == 1` required in v1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AssetVersion {
    pub major: u16,
    pub minor: u16,
}

/// PNG sprite atlas descriptor resolved relative to pack root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AtlasDef {
    // Pack-relative `.png` path resolved from archive/directory root.
    pub path: String,
    // Declared dimensions (`1..=MAX_PNG_DIMENSION`), verified against PNG `IHDR`.
    pub width: u32,
    pub height: u32,
}

/// Rectangular sprite slice inside an [`AtlasDef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpriteRef {
    // Key in `AssetManifest::atlases`; `w > 0`, `h > 0`, and slice must fit inside atlas bounds.
    pub atlas: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

//! Cross-language `AssetManifest` DTOs (`codegen`-gated via `schemars` + `ts-rs`, `REV-036`).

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

/// Cosmetic sprite-atlas override manifest (excluded from `ScenarioBundleHash`, `RSK-086`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AssetManifest {
    pub asset_manifest_version: AssetVersion,
    pub atlases: BTreeMap<String, AtlasDef>,
    #[serde(default)]
    pub terrain_overrides: BTreeMap<String, SpriteRef>,
    #[serde(default)]
    pub unit_overrides: BTreeMap<String, SpriteRef>,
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
    pub path: String,
    pub width: u32,
    pub height: u32,
}

/// Rectangular sprite slice inside an [`AtlasDef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpriteRef {
    pub atlas: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

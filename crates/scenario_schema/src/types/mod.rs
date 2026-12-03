//! Core public scenario data models, validated identifier newtypes, and canonical bundles.

pub mod assets;
pub mod economy_events;
pub mod factions;
pub mod map;
pub mod oob;

pub use assets::*;
pub use economy_events::*;
pub use factions::*;
pub use map::*;
pub use oob::*;

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{ErrorCode, ScenarioError, ScenarioWarning};

/// Returns `true` if `s` matches the domain identifier slug regex `^[a-z][a-z0-9_-]{0,63}$`.
pub fn is_valid_domain_slug(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= 64
        && first.is_ascii_lowercase()
        && rest
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

/// Returns `true` if `s` matches the material identifier slug regex `^[a-z][a-z0-9_]{0,31}$`.
pub fn is_valid_material_slug(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= 32
        && first.is_ascii_lowercase()
        && rest
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
}

/// Returns `true` if `s` matches the `scenario_id` slug regex `^[a-z][a-z0-9_-]{1,63}$`.
pub fn is_valid_scenario_id(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    bytes.len() >= 2
        && bytes.len() <= 64
        && first.is_ascii_lowercase()
        && rest
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

macro_rules! define_id_newtype {
    (
        $(#[$meta:meta])*
        pub struct $name:ident,
        validator = $validator:path,
        err_msg = $err_msg:literal
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// Validates and constructs a new identifier.
            pub fn new(value: impl Into<String>) -> Result<Self, ScenarioError> {
                let s = value.into();
                if $validator(&s) {
                    Ok(Self(s))
                } else {
                    Err(ScenarioError::new(ErrorCode::ValidationFailed, $err_msg))
                }
            }

            /// Returns the validated slug as a `&str`.
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Consumes the identifier and returns the inner `String`.
            pub fn into_inner(self) -> String {
                self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = ScenarioError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = ScenarioError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl FromStr for $name {
            type Err = ScenarioError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::new(s)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                self.as_str()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct IdVisitor;

                impl Visitor<'_> for IdVisitor {
                    type Value = $name;

                    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                        formatter.write_str($err_msg)
                    }

                    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                        if $validator(value) {
                            Ok($name(value.to_owned()))
                        } else {
                            Err(E::custom($err_msg))
                        }
                    }

                    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
                        if $validator(&value) {
                            Ok($name(value))
                        } else {
                            Err(E::custom($err_msg))
                        }
                    }
                }

                deserializer.deserialize_string(IdVisitor)
            }
        }
    };
}

define_id_newtype!(
    /// Validated material slug matching `^[a-z][a-z0-9_]{0,31}$` (`REV-072`).
    pub struct MaterialId,
    validator = is_valid_material_slug,
    err_msg = "invalid material identifier slug"
);

define_id_newtype!(
    /// Validated weather zone identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct WeatherZoneId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated sea zone identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct SeaZoneId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated faction side identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct SideId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated major power identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct MajorPowerId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated minor nation identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct MinorNationId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated unit type identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct UnitTypeId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated command node identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct CommandNodeId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated ground unit identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct UnitId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated naval ship identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct ShipId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated naval task force identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct TaskForceId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated air wing identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct AirWingId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated fixed attachment identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct AttachmentId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated convoy route identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct ConvoyRouteId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated hardware R&D tech track identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct TechTrackId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated declarative event identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct EventId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated event decision option identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct DecisionOptionId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated LLM staff cycle stage identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct StageId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated LLM staff role identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    pub struct RoleId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);

/// Deterministic map of material slugs to non-negative quantities (`>= 0`).
///
/// Explicit `0`-valued entries are stripped during canonical normalization after validation.
pub type MaterialMap = BTreeMap<MaterialId, i64>;

/// Campaign calendar parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarSpec {
    pub start_year: i32,
    pub start_month: u8,
    pub start_day: u8,
    pub days_per_round: u16,
    pub max_rounds: u32,
}

/// Authored 2D flat-top `odd-q` hex coordinate (`y = 0` North).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HexCoord {
    pub x: u16,
    pub y: u16,
}

impl HexCoord {
    /// Constructs a `HexCoord`.
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }

    /// Returns `(y, x)` for canonical row-major sorting.
    pub const fn row_major_key(self) -> (u16, u16) {
        (self.y, self.x)
    }

    /// Converts `(x, y)` into row-major `HexId(y * width + x)` if strictly within bounds.
    pub const fn checked_to_hex_id(self, width: u16, height: u16) -> Option<HexId> {
        if self.x >= width || self.y >= height {
            return None;
        }
        Some(HexId((self.y as u32) * (width as u32) + (self.x as u32)))
    }
}

/// Row-major dense hex index `y * width + x` (`REV-073`).
///
/// Serialized transparently so `BTreeMap<HexId, V>` emits base-10 string keys in
/// ascending numeric `HexId` order under `serde_json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HexId(pub u32);

impl fmt::Display for HexId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Reference to either a `MajorPower` or a `MinorNation`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NationId {
    Major { id: MajorPowerId },
    Minor { id: MinorNationId },
}

/// Root scenario pack manifest (`scenario.toml` XOR `scenario.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioManifest {
    pub scenario_id: String,
    pub display_name: String,
    pub schema_version: String,
    pub ruleset_version: String,
    pub canonical_hash_version: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub attribution: Option<String>,
    pub calendar: CalendarSpec,
    pub files: PackFiles,
}

/// Relative pack file paths for all declarative domain modules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackFiles {
    pub map: String,
    pub weather: String,
    pub factions: String,
    pub unit_types: String,
    pub oob: String,
    pub economy: String,
    pub tech: String,
    pub events: String,
    pub roles: String,
    #[serde(default)]
    pub assets: Option<String>,
}

/// Non-gameplay presentation and legal metadata (excluded from `ScenarioBundleHash`, `REV-072`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackMetadata {
    pub display_name: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub attribution: Option<String>,
}

/// Gameplay identity and calendar header included in `ScenarioBundle` and `ScenarioBundleHash`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioMeta {
    pub scenario_id: String,
    pub schema_version: String,
    pub ruleset_version: String,
    pub canonical_hash_version: String,
    pub calendar: CalendarSpec,
}

/// Lowercase 64-character hex SHA-256 digest wrapper (`REV-033`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScenarioBundleHash(pub [u8; 32]);

impl ScenarioBundleHash {
    /// Formats the digest as a 64-character lowercase hexadecimal string.
    pub fn to_hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            out.push(nibble_to_hex(byte >> 4));
            out.push(nibble_to_hex(byte & 0x0f));
        }
        out
    }

    /// Parses a strictly 64-character lowercase hexadecimal SHA-256 digest.
    pub fn from_hex(hex: &str) -> Result<Self, ScenarioError> {
        let raw = hex.as_bytes();
        if raw.len() != 64 {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "expected 64-character lowercase hex SHA-256 digest",
            ));
        }
        let (pairs, remainder) = raw.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "expected 64-character lowercase hex SHA-256 digest",
            ));
        }
        let mut bytes = [0u8; 32];
        for (dst, &[hi_b, lo_b]) in bytes.iter_mut().zip(pairs) {
            let (Some(hi), Some(lo)) = (hex_nibble(hi_b), hex_nibble(lo_b)) else {
                return Err(ScenarioError::new(
                    ErrorCode::ParseError,
                    "expected 64-character lowercase hex SHA-256 digest",
                ));
            };
            *dst = (hi << 4) | lo;
        }
        Ok(Self(bytes))
    }
}

const fn nibble_to_hex(n: u8) -> char {
    match n & 0x0f {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        9 => '9',
        10 => 'a',
        11 => 'b',
        12 => 'c',
        13 => 'd',
        14 => 'e',
        _ => 'f',
    }
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

impl fmt::Display for ScenarioBundleHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl Serialize for ScenarioBundleHash {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for ScenarioBundleHash {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct HashVisitor;

        impl Visitor<'_> for HashVisitor {
            type Value = ScenarioBundleHash;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a 64-character lowercase hex SHA-256 digest")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                ScenarioBundleHash::from_hex(value)
                    .map_err(|_| E::custom("expected 64-character lowercase hex SHA-256 digest"))
            }
        }

        deserializer.deserialize_str(HashVisitor)
    }
}

/// Validated cosmetic sprite manifest and raw verified PNG atlas blobs (excluded from hash).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedAssets {
    pub manifest: AssetManifest,
    pub png_blobs: BTreeMap<String, Vec<u8>>,
}

/// Canonical gameplay-only scenario bundle ready for `WorldState` initialization and hashing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioBundle {
    pub meta: ScenarioMeta,
    pub map: MapBundle,
    pub weather: WeatherSpec,
    pub factions: FactionsSpec,
    pub unit_types: UnitTypesSpec,
    pub oob: OobSpec,
    pub economy: EconomySpec,
    pub tech: TechSpec,
    pub events: EventsSpec,
    pub roles: RolesSpec,
}

/// Complete result returned by [`crate::load_from_zip_bytes`] and [`crate::load_from_dir`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedScenario {
    pub bundle: ScenarioBundle,
    pub bundle_hash: ScenarioBundleHash,
    pub metadata: PackMetadata,
    pub assets: Option<ValidatedAssets>,
    pub warnings: Vec<ScenarioWarning>,
}

/// Summary returned by [`crate::pack_dir_to_openhex`] (`REV-075`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackSummary {
    pub out_path: String,
    pub entry_count: u32,
    pub archive_bytes: u64,
    pub bundle_hash: ScenarioBundleHash,
    pub warnings: Vec<ScenarioWarning>,
}

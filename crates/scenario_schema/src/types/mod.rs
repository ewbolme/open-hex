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

/// Returns `true` if `candidate` matches the domain identifier slug regex `^[a-z][a-z0-9_-]{0,63}$`.
pub fn is_valid_domain_slug(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    let Some((&first_byte, remaining_bytes)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= 64
        && first_byte.is_ascii_lowercase()
        && remaining_bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_' || *byte == b'-'
        })
}

/// Returns `true` if `candidate` matches the material identifier slug regex `^[a-z][a-z0-9_]{0,31}$`.
pub fn is_valid_material_slug(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    let Some((&first_byte, remaining_bytes)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= 32
        && first_byte.is_ascii_lowercase()
        && remaining_bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_')
}

/// Returns `true` if `candidate` matches the `scenario_id` slug regex `^[a-z][a-z0-9_-]{1,63}$`.
pub fn is_valid_scenario_id(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    let Some((&first_byte, remaining_bytes)) = bytes.split_first() else {
        return false;
    };
    bytes.len() >= 2
        && bytes.len() <= 64
        && first_byte.is_ascii_lowercase()
        && remaining_bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_' || *byte == b'-'
        })
}

/// Generates a private-field, self-validating identifier newtype (`REV-072`) with
/// transparent string serialization and validating deserialization.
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
            ///
            /// # Returns
            ///
            /// Returns `Ok(Self)` wrapping the validated identifier string.
            ///
            /// # Errors
            ///
            /// Returns a strictly non-reflecting [`ScenarioError`] with
            /// [`ErrorCode::ValidationFailed`] if `value` does not satisfy this
            /// identifier type's canonical slug grammar (`REV-072`, `INV-2`).
            pub fn new(value: impl Into<String>) -> Result<Self, ScenarioError> {
                let candidate = value.into();
                if $validator(&candidate) {
                    Ok(Self(candidate))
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

            fn from_str(raw: &str) -> Result<Self, Self::Err> {
                Self::new(raw)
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
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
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
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct MaterialId,
    validator = is_valid_material_slug,
    err_msg = "invalid material identifier slug"
);

#[cfg(feature = "codegen")]
impl schemars::JsonSchema for MaterialId {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("MaterialId")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[a-z][a-z0-9_]{0,31}$",
        })
    }
}

define_id_newtype!(
    /// Validated weather zone identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct WeatherZoneId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated sea zone identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct SeaZoneId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
/// Implements `schemars::JsonSchema` for a validated domain slug newtype under `feature = "codegen"`.
#[cfg(feature = "codegen")]
macro_rules! impl_domain_id_json_schema {
    ($($name:ident),+ $(,)?) => {
        $(
            impl schemars::JsonSchema for $name {
                fn schema_name() -> std::borrow::Cow<'static, str> {
                    std::borrow::Cow::Borrowed(stringify!($name))
                }

                fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
                    schemars::json_schema!({
                        "type": "string",
                        "pattern": "^[a-z][a-z0-9_-]{0,63}$",
                    })
                }
            }
        )+
    };
}

define_id_newtype!(
    /// Validated faction side identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct SideId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated major power identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct MajorPowerId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated minor nation identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct MinorNationId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated unit type identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct UnitTypeId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated command node identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct CommandNodeId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated ground unit identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct UnitId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated naval ship identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct ShipId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated naval task force identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct TaskForceId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated air wing identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct AirWingId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated fixed attachment identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct AttachmentId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated convoy route identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct ConvoyRouteId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated hardware R&D tech track identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct TechTrackId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated declarative event identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct EventId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated event decision option identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct DecisionOptionId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated LLM staff cycle stage identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct StageId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);
define_id_newtype!(
    /// Validated LLM staff role identifier (`^[a-z][a-z0-9_-]{0,63}$`).
    #[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
    #[cfg_attr(feature = "codegen", ts(as = "String"))]
    pub struct RoleId,
    validator = is_valid_domain_slug,
    err_msg = "invalid domain identifier slug"
);

#[cfg(feature = "codegen")]
impl_domain_id_json_schema!(
    WeatherZoneId,
    SeaZoneId,
    SideId,
    MajorPowerId,
    MinorNationId,
    UnitTypeId,
    CommandNodeId,
    UnitId,
    ShipId,
    TaskForceId,
    AirWingId,
    AttachmentId,
    ConvoyRouteId,
    TechTrackId,
    EventId,
    DecisionOptionId,
    StageId,
    RoleId,
);

/// Deterministic map of material slugs to non-negative quantities (`>= 0`).
///
/// Explicit `0`-valued entries are stripped during canonical normalization after validation.
pub type MaterialMap = BTreeMap<MaterialId, i64>;

/// Campaign calendar parameters (validated against the proleptic Gregorian calendar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarSpec {
    /// Starting year in `1..=9999` (`REV-073`).
    pub start_year: i32,
    /// Starting month in `1..=12`.
    pub start_month: u8,
    /// Starting day in `1..=31`, validated against `start_year`/`start_month`.
    pub start_day: u8,
    /// Number of calendar days elapsed per turn (`>= 1`).
    pub days_per_round: u16,
    /// Maximum number of rounds in the campaign (`>= 1`).
    pub max_rounds: u32,
}

/// Authored 2D flat-top `odd-q` hex coordinate (`y = 0` North).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct HexCoord {
    /// 0-based column index (`0..width`).
    pub x: u16,
    /// 0-based row index (`0..height`, increasing southward).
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
    ///
    /// Returns `None` when `self.x >= width` or `self.y >= height`.
    pub const fn checked_to_hex_id(self, width: u16, height: u16) -> Option<HexId> {
        if self.x >= width || self.y >= height {
            return None;
        }
        // Widening to `u32` guarantees `y * width + x` never overflows because
        // `u16::MAX * u16::MAX + u16::MAX <= u32::MAX`.
        Some(HexId((self.y as u32) * (width as u32) + (self.x as u32)))
    }
}

/// Row-major dense hex index `y * width + x` (`REV-073`).
///
/// Serialized transparently so `BTreeMap<HexId, V>` emits base-10 string keys in
/// ascending numeric `HexId` order under `serde_json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(as = "u32"))]
#[serde(transparent)]
pub struct HexId(pub u32);

#[cfg(feature = "codegen")]
impl schemars::JsonSchema for HexId {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("HexId")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "integer",
            "minimum": 0,
            "maximum": u32::MAX,
        })
    }
}

impl fmt::Display for HexId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// Reference to either a `MajorPower` or a `MinorNation`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NationId {
    /// Reference to a playable major power.
    Major {
        /// Identifier in `FactionsSpec::major_powers`.
        id: MajorPowerId,
    },
    /// Reference to a minor nation.
    Minor {
        /// Identifier in `FactionsSpec::minor_nations`.
        id: MinorNationId,
    },
}

/// Root scenario pack manifest (`scenario.toml` XOR `scenario.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioManifest {
    /// Stable scenario slug matching `^[a-z][a-z0-9_-]{1,63}$`.
    pub scenario_id: String,
    /// Human-readable campaign title (excluded from `ScenarioBundleHash`).
    pub display_name: String,
    /// Required exact match against [`crate::SCHEMA_VERSION`].
    pub schema_version: String,
    /// Required exact match against [`crate::RULESET_VERSION`].
    pub ruleset_version: String,
    /// Required exact match against [`crate::CANONICAL_HASH_VERSION`].
    pub canonical_hash_version: String,
    /// Optional plain-text license notice (excluded from `ScenarioBundleHash`).
    #[serde(default)]
    pub license: Option<String>,
    /// Optional plain-text attribution notice (excluded from `ScenarioBundleHash`).
    #[serde(default)]
    pub attribution: Option<String>,
    /// Starting date and campaign turn limits.
    pub calendar: CalendarSpec,
    /// Explicit pack-relative paths to every declarative domain module.
    pub files: PackFiles,
}

/// Relative pack file paths for all declarative domain modules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackFiles {
    /// Relative path to `.json` or `.toml` map specification.
    pub map: String,
    /// Relative path to `.json` or `.toml` seasonal weather specification.
    pub weather: String,
    /// Relative path to `.json` or `.toml` 3-tier factions specification.
    pub factions: String,
    /// Relative path to `.json` or `.toml` unit type catalog.
    pub unit_types: String,
    /// Relative path to `.json` or `.toml` Orders of Battle and command trees.
    pub oob: String,
    /// Relative path to `.json` or `.toml` economy, deposits, and convoy specification.
    pub economy: String,
    /// Relative path to `.json` or `.toml` hardware R&D specification.
    pub tech: String,
    /// Relative path to `.json` or `.toml` declarative events specification.
    pub events: String,
    /// Relative path to `.json` or `.toml` LLM staff topology specification.
    pub roles: String,
    /// Optional relative path to `.json` or `.toml` cosmetic [`AssetManifest`].
    #[serde(default)]
    pub assets: Option<String>,
}

/// Non-gameplay presentation and legal metadata (excluded from `ScenarioBundleHash`, `REV-072`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackMetadata {
    /// Human-readable campaign title from `ScenarioManifest::display_name`.
    pub display_name: String,
    /// Optional plain-text license string from `ScenarioManifest::license`.
    #[serde(default)]
    pub license: Option<String>,
    /// Optional plain-text attribution string from `ScenarioManifest::attribution`.
    #[serde(default)]
    pub attribution: Option<String>,
}

/// Gameplay identity and calendar header included in `ScenarioBundle` and `ScenarioBundleHash`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioMeta {
    /// Validated scenario slug (`^[a-z][a-z0-9_-]{1,63}$`).
    pub scenario_id: String,
    /// Exact schema version (`SCHEMA_VERSION`).
    pub schema_version: String,
    /// Exact simulation ruleset version (`RULESET_VERSION`).
    pub ruleset_version: String,
    /// Exact canonical hash algorithm version (`CANONICAL_HASH_VERSION`).
    pub canonical_hash_version: String,
    /// Validated starting date and campaign turn limits.
    pub calendar: CalendarSpec,
}

/// Lowercase 64-character hex SHA-256 digest wrapper (`REV-033`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScenarioBundleHash(pub [u8; 32]);

impl ScenarioBundleHash {
    /// Formats the digest as a 64-character lowercase hexadecimal string.
    pub fn to_hex(&self) -> String {
        let mut hex_output = String::with_capacity(64);
        for byte in self.0 {
            hex_output.push(nibble_to_hex(byte >> 4));
            hex_output.push(nibble_to_hex(byte & 0x0f));
        }
        hex_output
    }

    /// Parses a strictly 64-character lowercase hexadecimal SHA-256 digest.
    ///
    /// # Returns
    ///
    /// Returns `Ok(ScenarioBundleHash)` containing the decoded 32-byte SHA-256 digest.
    ///
    /// # Errors
    ///
    /// Returns a strictly non-reflecting [`ScenarioError`] with [`ErrorCode::ParseError`]
    /// if `hex` is not exactly 64 bytes long or contains any character outside
    /// `'0'..='9'` and `'a'..='f'` (uppercase hexadecimal is rejected to enforce
    /// canonical lowercase representation).
    pub fn from_hex(hex: &str) -> Result<Self, ScenarioError> {
        let hex_bytes = hex.as_bytes();
        if hex_bytes.len() != 64 {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "expected 64-character lowercase hex SHA-256 digest",
            ));
        }
        let (byte_pairs, remainder) = hex_bytes.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(ScenarioError::new(
                ErrorCode::ParseError,
                "expected 64-character lowercase hex SHA-256 digest",
            ));
        }
        let mut digest_bytes = [0u8; 32];
        for (dest_byte, &[high_ascii, low_ascii]) in digest_bytes.iter_mut().zip(byte_pairs) {
            let (Some(high_nibble), Some(low_nibble)) =
                (hex_nibble(high_ascii), hex_nibble(low_ascii))
            else {
                return Err(ScenarioError::new(
                    ErrorCode::ParseError,
                    "expected 64-character lowercase hex SHA-256 digest",
                ));
            };
            *dest_byte = (high_nibble << 4) | low_nibble;
        }
        Ok(Self(digest_bytes))
    }
}

/// Converts a 4-bit nibble (`0..=15`) into its lowercase ASCII hex digit.
const fn nibble_to_hex(nibble: u8) -> char {
    match nibble & 0x0f {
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

/// Parses a single lowercase ASCII hexadecimal byte (`'0'..='9'` or `'a'..='f'`).
const fn hex_nibble(ascii_byte: u8) -> Option<u8> {
    match ascii_byte {
        b'0'..=b'9' => Some(ascii_byte - b'0'),
        b'a'..=b'f' => Some(ascii_byte - b'a' + 10),
        _ => None,
    }
}

impl fmt::Display for ScenarioBundleHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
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
    /// Sanitized asset manifest (unknown `major == 1` override keys stripped per `REV-015`).
    pub manifest: AssetManifest,
    /// Map from canonical pack-relative `.png` path to IHDR-verified PNG bytes.
    pub png_blobs: BTreeMap<String, Vec<u8>>,
}

/// Canonical gameplay-only scenario bundle ready for `WorldState` initialization and hashing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioBundle {
    /// Gameplay identity and calendar metadata.
    pub meta: ScenarioMeta,
    /// Canonical sparse map and sea-zone adjacency graph.
    pub map: MapBundle,
    /// Seasonal weather zone definitions and transition probabilities.
    pub weather: WeatherSpec,
    /// 3-tier `Side -> MajorPower -> MinorNation` faction hierarchy.
    pub factions: FactionsSpec,
    /// Ground, naval, and air unit type definitions.
    pub unit_types: UnitTypesSpec,
    /// Turn-0 command trees, unit placements, fixed attachments, and minor mobilization rosters.
    pub oob: OobSpec,
    /// Initial stockpiles, industrial rules, normalized resource deposits, and convoy routes.
    pub economy: EconomySpec,
    /// Hardware R&D technology tracks and zero-stripped national affinities.
    pub tech: TechSpec,
    /// Declarative campaign events, boolean trigger ASTs, and decision prompts.
    pub events: EventsSpec,
    /// Ordered LLM staff-cycle waves and per-power role bindings.
    pub roles: RolesSpec,
}

/// Complete result returned by [`crate::load_from_zip_bytes`] and native `load_from_dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedScenario {
    /// Validated, canonically normalized gameplay bundle.
    pub bundle: ScenarioBundle,
    /// Deterministic SHA-256 digest over `bundle` alone.
    pub bundle_hash: ScenarioBundleHash,
    /// Non-gameplay presentation and legal metadata (excluded from `bundle_hash`).
    pub metadata: PackMetadata,
    /// Optional validated cosmetic sprite manifest and PNG blobs (excluded from `bundle_hash`).
    pub assets: Option<ValidatedAssets>,
    /// Deterministically ordered non-fatal warnings emitted during validation.
    pub warnings: Vec<ScenarioWarning>,
}

/// Summary returned by native `pack_dir_to_openhex` (`REV-075`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackSummary {
    /// Destination archive path written to disk.
    pub out_path: String,
    /// Number of packed file entries written to the archive.
    pub entry_count: u32,
    /// Final compressed archive size in bytes.
    pub archive_bytes: u64,
    /// Canonical SHA-256 digest of the validated scenario bundle.
    pub bundle_hash: ScenarioBundleHash,
    /// Deterministically ordered non-fatal warnings emitted during pre-pack validation.
    pub warnings: Vec<ScenarioWarning>,
}

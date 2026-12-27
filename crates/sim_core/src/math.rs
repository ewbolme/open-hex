//! Checked fixed-point math, `SafeI64`, `VeterancyXp`, `MaterialMap` helpers, and SHA-256
//! digest wrappers (`CINV-1`, `RSK-024`, `RSK-051`, `RSK-097`).

use std::fmt;

use scenario_schema::{MaterialId, MaterialMap};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{SimError, SimErrorCode};
use crate::{BPS_SCALE, MAX_JS_SAFE_INT, MAX_VETERANCY_XP};

/// Signed 64-bit wire integer validated to the JSON-safe JavaScript ceiling
/// `-MAX_JS_SAFE_INT..=MAX_JS_SAFE_INT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(as = "f64"))]
pub struct SafeI64(i64);

impl SafeI64 {
    /// Constructs a validated `SafeI64`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::InvalidSafeInteger`] when `value` lies outside
    /// `-MAX_JS_SAFE_INT..=MAX_JS_SAFE_INT`.
    pub fn new(value: i64) -> Result<Self, SimError> {
        if (-MAX_JS_SAFE_INT..=MAX_JS_SAFE_INT).contains(&value) {
            Ok(Self(value))
        } else {
            Err(SimError::new(
                SimErrorCode::InvalidSafeInteger,
                "integer lies outside safe JavaScript integer bounds",
            ))
        }
    }

    /// Returns the underlying validated `i64`.
    pub const fn get(self) -> i64 {
        self.0
    }
}

impl Serialize for SafeI64 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.0)
    }
}

impl<'de> Deserialize<'de> for SafeI64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw_integer = i64::deserialize(deserializer)?;
        Self::new(raw_integer).map_err(|_| de::Error::custom("integer outside safe JS bounds"))
    }
}

#[cfg(feature = "codegen")]
impl schemars::JsonSchema for SafeI64 {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("SafeI64")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "integer",
            "minimum": -MAX_JS_SAFE_INT,
            "maximum": MAX_JS_SAFE_INT,
        })
    }
}

/// Discrete cumulative combat veterancy bands derived from [`VeterancyXp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VeterancyTier {
    /// Experience in `0..2_000`.
    Green,
    /// Experience in `2_000..4_000`.
    Regular,
    /// Experience in `4_000..6_000`.
    Seasoned,
    /// Experience in `6_000..8_000`.
    Veteran,
    /// Experience in `8_000..=10_000`.
    Elite,
}

/// Validated cumulative combat veterancy experience in `0..=MAX_VETERANCY_XP`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct VeterancyXp(u32);

impl VeterancyXp {
    /// Zero veterancy constant.
    pub const ZERO: Self = Self(0);

    /// Validates and constructs a [`VeterancyXp`] value.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `xp > MAX_VETERANCY_XP`.
    pub fn new(xp: u32) -> Result<Self, SimError> {
        if xp <= MAX_VETERANCY_XP {
            Ok(Self(xp))
        } else {
            Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "veterancy experience exceeds MAX_VETERANCY_XP",
            ))
        }
    }

    /// Returns the raw integer experience value in `0..=MAX_VETERANCY_XP`.
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Resolves the discrete [`VeterancyTier`] band for this experience value.
    pub const fn tier(self) -> VeterancyTier {
        match self.0 {
            0..=1_999 => VeterancyTier::Green,
            2_000..=3_999 => VeterancyTier::Regular,
            4_000..=5_999 => VeterancyTier::Seasoned,
            6_000..=7_999 => VeterancyTier::Veteran,
            _ => VeterancyTier::Elite,
        }
    }

    /// Adds `delta` experience points, saturating at [`crate::MAX_VETERANCY_XP`].
    pub const fn gain(self, delta: u32) -> Self {
        let summed = self.0.saturating_add(delta);
        if summed > MAX_VETERANCY_XP {
            Self(MAX_VETERANCY_XP)
        } else {
            Self(summed)
        }
    }

    /// Blends existing unit veterancy with replacement manpower/equipment using `u128`-widened
    /// integer arithmetic.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] if either strength exceeds `BPS_SCALE`, or
    /// [`SimErrorCode::InvalidStateTransition`] when both `current_strength_bps` and
    /// `added_strength_bps` are zero.
    pub fn dilute_with_replacements(
        self,
        current_strength_bps: u16,
        added_strength_bps: u16,
        replacement_xp: Self,
    ) -> Result<Self, SimError> {
        if current_strength_bps > BPS_SCALE || added_strength_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "strength basis points exceed BPS_SCALE",
            ));
        }
        if current_strength_bps == 0 && added_strength_bps == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot dilute veterancy when combined strength is zero",
            ));
        }

        let current_weight = u128::from(current_strength_bps);
        let added_weight = u128::from(added_strength_bps);
        let total_weight = current_weight + added_weight;
        let numerator =
            current_weight * u128::from(self.0) + added_weight * u128::from(replacement_xp.0);
        let blended = numerator / total_weight;
        let blended_u32 = u32::try_from(blended).map_err(|_| {
            SimError::new(
                SimErrorCode::IntegerOverflow,
                "diluted veterancy exceeds u32 bounds",
            )
        })?;
        Self::new(blended_u32)
    }
}

impl<'de> Deserialize<'de> for VeterancyXp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw_xp = u32::deserialize(deserializer)?;
        Self::new(raw_xp).map_err(|_| de::Error::custom("veterancy xp exceeds maximum"))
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

/// Canonical 32-byte SHA-256 digest of authoritative [`crate::WorldState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorldStateHash(pub [u8; 32]);

impl WorldStateHash {
    /// Formats the digest as an unprefixed 64-character lowercase hexadecimal string.
    pub fn to_hex(&self) -> String {
        DigestHex(self.0).to_hex()
    }

    /// Parses an unprefixed 64-character lowercase hexadecimal SHA-256 digest.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::SerializationError`] when `hex` is not 64 lowercase hex characters.
    pub fn from_hex(hex: &str) -> Result<Self, SimError> {
        DigestHex::from_hex(hex).map(|digest| Self(digest.0))
    }
}

impl fmt::Display for WorldStateHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

impl Serialize for WorldStateHash {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for WorldStateHash {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct HashVisitor;

        impl Visitor<'_> for HashVisitor {
            type Value = WorldStateHash;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a 64-character lowercase hex SHA-256 digest")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                WorldStateHash::from_hex(value)
                    .map_err(|_| E::custom("expected 64-character lowercase hex SHA-256 digest"))
            }
        }

        deserializer.deserialize_str(HashVisitor)
    }
}

/// Unprefixed lowercase 64-character hexadecimal SHA-256 digest wrapper for wire DTOs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(as = "String"))]
pub struct DigestHex(pub [u8; 32]);

impl DigestHex {
    /// Formats the digest as an unprefixed 64-character lowercase hexadecimal string.
    pub fn to_hex(&self) -> String {
        let mut hex_output = String::with_capacity(64);
        for byte in self.0 {
            hex_output.push(nibble_to_hex(byte >> 4));
            hex_output.push(nibble_to_hex(byte & 0x0f));
        }
        hex_output
    }

    /// Parses an unprefixed 64-character lowercase hexadecimal SHA-256 digest.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::SerializationError`] when `hex` is not 64 lowercase hex characters.
    pub fn from_hex(hex: &str) -> Result<Self, SimError> {
        let hex_bytes = hex.as_bytes();
        if hex_bytes.len() != 64 {
            return Err(SimError::new(
                SimErrorCode::SerializationError,
                "expected 64-character lowercase hex SHA-256 digest",
            ));
        }
        let (byte_pairs, remainder) = hex_bytes.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(SimError::new(
                SimErrorCode::SerializationError,
                "expected 64-character lowercase hex SHA-256 digest",
            ));
        }
        let mut digest_bytes = [0u8; 32];
        for (destination_byte, &[high_ascii, low_ascii]) in digest_bytes.iter_mut().zip(byte_pairs)
        {
            let (Some(high_nibble), Some(low_nibble)) =
                (hex_nibble(high_ascii), hex_nibble(low_ascii))
            else {
                return Err(SimError::new(
                    SimErrorCode::SerializationError,
                    "expected 64-character lowercase hex SHA-256 digest",
                ));
            };
            *destination_byte = (high_nibble << 4) | low_nibble;
        }
        Ok(Self(digest_bytes))
    }
}

impl fmt::Display for DigestHex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

impl Serialize for DigestHex {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for DigestHex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DigestVisitor;

        impl Visitor<'_> for DigestVisitor {
            type Value = DigestHex;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a 64-character lowercase hex SHA-256 digest")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                DigestHex::from_hex(value)
                    .map_err(|_| E::custom("expected 64-character lowercase hex SHA-256 digest"))
            }
        }

        deserializer.deserialize_str(DigestVisitor)
    }
}

#[cfg(feature = "codegen")]
impl schemars::JsonSchema for DigestHex {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("DigestHex")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[0-9a-f]{64}$",
        })
    }
}

/// Returns the stockpile quantity of `id` in `map`, treating absent keys as `0`.
pub fn material_amount(map: &MaterialMap, id: &MaterialId) -> i64 {
    map.get(id).copied().unwrap_or(0)
}

/// Validates that all entries in `map` are non-negative and strips explicit `0`-valued entries.
///
/// # Errors
///
/// Returns [`SimErrorCode::InvalidStateTransition`] when any quantity in `map` is negative,
/// leaving `map` unmodified.
pub fn normalize_material_map(map: &mut MaterialMap) -> Result<(), SimError> {
    if map.values().any(|&quantity| quantity < 0) {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "material map contains a negative quantity",
        ));
    }
    map.retain(|_, &mut quantity| quantity > 0);
    Ok(())
}

/// Atomically adds non-negative `delta` quantities into `dst` and strips zero entries.
///
/// # Errors
///
/// Leaves `dst` unchanged and returns [`SimErrorCode::InvalidStateTransition`] on negative
/// quantities or [`SimErrorCode::IntegerOverflow`] on `i64` overflow.
pub fn checked_add_materials(dst: &mut MaterialMap, delta: &MaterialMap) -> Result<(), SimError> {
    if dst.values().any(|&quantity| quantity < 0) || delta.values().any(|&quantity| quantity < 0) {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "material quantities must be non-negative",
        ));
    }

    let mut updated_entries: Vec<(MaterialId, i64)> = Vec::with_capacity(delta.len());
    for (material_id, &added_quantity) in delta {
        let current_quantity = material_amount(dst, material_id);
        let combined_quantity = current_quantity
            .checked_add(added_quantity)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "material stockpile addition overflowed i64",
                )
            })?;
        updated_entries.push((material_id.clone(), combined_quantity));
    }

    for (material_id, combined_quantity) in updated_entries {
        if combined_quantity > 0 {
            dst.insert(material_id, combined_quantity);
        } else {
            dst.remove(&material_id);
        }
    }
    dst.retain(|_, &mut quantity| quantity > 0);
    Ok(())
}

/// Atomically subtracts non-negative `delta` quantities from `dst` and strips zero entries.
///
/// # Errors
///
/// Leaves `dst` unchanged and returns [`SimErrorCode::InvalidStateTransition`] on negative
/// inputs or insufficient stockpile, or [`SimErrorCode::IntegerOverflow`] on overflow.
pub fn checked_sub_materials(dst: &mut MaterialMap, delta: &MaterialMap) -> Result<(), SimError> {
    if dst.values().any(|&quantity| quantity < 0) || delta.values().any(|&quantity| quantity < 0) {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "material quantities must be non-negative",
        ));
    }

    let mut updated_entries: Vec<(MaterialId, i64)> = Vec::with_capacity(delta.len());
    for (material_id, &subtracted_quantity) in delta {
        let current_quantity = material_amount(dst, material_id);
        let remaining_quantity = current_quantity
            .checked_sub(subtracted_quantity)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "material stockpile subtraction overflowed i64",
                )
            })?;
        if remaining_quantity < 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "insufficient material stockpile for subtraction",
            ));
        }
        updated_entries.push((material_id.clone(), remaining_quantity));
    }

    for (material_id, remaining_quantity) in updated_entries {
        if remaining_quantity > 0 {
            dst.insert(material_id, remaining_quantity);
        } else {
            dst.remove(&material_id);
        }
    }
    dst.retain(|_, &mut quantity| quantity > 0);
    Ok(())
}

/// Scales signed `value` by `bps / 10_000` with truncation toward zero via `i128` widening.
///
/// # Errors
///
/// Returns [`SimErrorCode::IntegerOverflow`] if the truncated result lies outside `i64::MIN..=i64::MAX`.
pub fn scale_bps_i64(value: i64, bps: i32) -> Result<i64, SimError> {
    let scaled = (i128::from(value) * i128::from(bps)) / i128::from(BPS_SCALE);
    i64::try_from(scaled).map_err(|_| {
        SimError::new(
            SimErrorCode::IntegerOverflow,
            "scaled i64 basis-point result exceeded i64 bounds",
        )
    })
}

/// Scales unsigned `value` by `bps / 10_000` with truncation toward zero via `u128` widening.
///
/// # Errors
///
/// Returns [`SimErrorCode::IntegerOverflow`] if the truncated result exceeds `u32::MAX`.
pub fn scale_bps_u32(value: u32, bps: u32) -> Result<u32, SimError> {
    let scaled = (u128::from(value) * u128::from(bps)) / u128::from(BPS_SCALE);
    u32::try_from(scaled).map_err(|_| {
        SimError::new(
            SimErrorCode::IntegerOverflow,
            "scaled u32 basis-point result exceeded u32 bounds",
        )
    })
}

/// Applies additive basis-point modifier `modifier_bps` to `base` (`base * (10_000 + modifier_bps) / 10_000`).
///
/// # Errors
///
/// Returns [`SimErrorCode::IntegerOverflow`] if the truncated result is negative or exceeds `u16::MAX`.
pub fn apply_modifier_bps_u16(base: u16, modifier_bps: i32) -> Result<u16, SimError> {
    let factor = i128::from(BPS_SCALE) + i128::from(modifier_bps);
    let scaled = (i128::from(base) * factor) / i128::from(BPS_SCALE);
    u16::try_from(scaled).map_err(|_| {
        SimError::new(
            SimErrorCode::IntegerOverflow,
            "modified u16 basis-point result exceeded u16 bounds",
        )
    })
}

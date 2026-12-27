//! Validated 16-character lowercase hexadecimal 64-bit match seed wire wrapper (`design.md` §2.2.2).

use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Transparent validated 16-character lowercase hexadecimal 64-bit match seed wire wrapper
/// (`^[0-9a-f]{16}$`) carrying full 64-bit seeds losslessly across JSON and TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(as = "String"))]
pub struct MatchSeedHex(String);

impl MatchSeedHex {
    /// Encodes a 64-bit match seed into its canonical 16-character lowercase hex wire wrapper.
    #[must_use]
    pub fn from_u64(seed: u64) -> Self {
        Self(format!("{seed:016x}"))
    }

    /// Decodes the wrapped 16-character lowercase hex match seed back into its exact `u64` value.
    #[must_use]
    pub fn to_u64(&self) -> u64 {
        u64::from_str_radix(&self.0, 16).unwrap_or(0)
    }

    /// Returns `true` iff `candidate` is exactly 16 lowercase ASCII hexadecimal digits.
    fn is_valid_hex(candidate: &str) -> bool {
        candidate.len() == 16
            && candidate
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    }
}

impl Serialize for MatchSeedHex {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for MatchSeedHex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// Serde visitor validating a 16-character lowercase hexadecimal match seed string.
        struct MatchSeedVisitor;

        impl Visitor<'_> for MatchSeedVisitor {
            type Value = MatchSeedHex;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a 16-character lowercase hexadecimal 64-bit match seed")
            }

            fn visit_str<E: de::Error>(self, raw_seed: &str) -> Result<Self::Value, E> {
                if MatchSeedHex::is_valid_hex(raw_seed) {
                    Ok(MatchSeedHex(raw_seed.to_owned()))
                } else {
                    Err(E::custom(
                        "expected a 16-character lowercase hexadecimal match seed",
                    ))
                }
            }
        }

        deserializer.deserialize_str(MatchSeedVisitor)
    }
}

#[cfg(feature = "codegen")]
impl schemars::JsonSchema for MatchSeedHex {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("MatchSeedHex")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[0-9a-f]{16}$",
        })
    }
}

//! Streaming zero-DOM raw-JSON version pre-checkers running ahead of `deny_unknown_fields` on
//! `SaveHeader` and `PbemTurnBundle` inputs (`G-4`, `INV-4`, `§2.4`).

use std::fmt;

use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use sim_core::{CANONICAL_HASH_VERSION, MEMORY_SCHEMA_VERSION, RULESET_VERSION, SCHEMA_VERSION};

use crate::PROTOCOL_VERSION;
use crate::error::{MatchProtocolError, MatchProtocolErrorCode};
use crate::scanner::KeyToken;

/// Implements no-op `Visitor` skip methods returning `$default` for non-matching JSON primitives
/// and nested containers.
macro_rules! impl_skip_visitor_methods {
    ($default:expr) => {
        fn visit_bool<E: de::Error>(self, _value: bool) -> Result<Self::Value, E> {
            Ok($default)
        }
        fn visit_i64<E: de::Error>(self, _value: i64) -> Result<Self::Value, E> {
            Ok($default)
        }
        fn visit_u64<E: de::Error>(self, _value: u64) -> Result<Self::Value, E> {
            Ok($default)
        }
        fn visit_f64<E: de::Error>(self, _value: f64) -> Result<Self::Value, E> {
            Ok($default)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok($default)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok($default)
        }
        fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
        where
            A: SeqAccess<'de>,
        {
            while sequence.next_element::<IgnoredAny>()?.is_some() {}
            Ok($default)
        }
    };
}

/// Returns the shared non-reflecting `IncompatibleVersion` error for version pre-check hits.
const fn incompatible_version_error() -> MatchProtocolError {
    MatchProtocolError::new(
        MatchProtocolErrorCode::IncompatibleVersion,
        "artifact version metadata does not match exact supported v1 versions",
    )
}

/// Maps a mandatory top-level version field key to its expected exact v1 constant.
fn expected_required_version(key: &str) -> Option<&'static str> {
    match key {
        "schema_version" => Some(SCHEMA_VERSION),
        "protocol_version" => Some(PROTOCOL_VERSION),
        "ruleset_version" => Some(RULESET_VERSION),
        "canonical_hash_version" => Some(CANONICAL_HASH_VERSION),
        _ => None,
    }
}

/// Decodes one JSON value as an exact-match version string check without allocating a DOM.
struct VersionMatchSeed<'expected>(&'expected str);

impl<'de> de::DeserializeSeed<'de> for VersionMatchSeed<'_> {
    type Value = bool;

    fn deserialize<D: de::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for VersionMatchSeed<'_> {
    type Value = bool;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a version value")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(value == self.0)
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(value == self.0)
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(false)
    }

    impl_skip_visitor_methods!(false);
}

/// Decodes `memory_envelope_count` strictly as a positive integer check without rejecting other
/// JSON types during pre-checking.
struct PositiveCountSeed;

impl<'de> de::DeserializeSeed<'de> for PositiveCountSeed {
    type Value = bool;

    fn deserialize<D: de::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for PositiveCountSeed {
    type Value = bool;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON count value")
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(value > 0)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(value > 0)
    }

    fn visit_str<E: de::Error>(self, _value: &str) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_bool<E: de::Error>(self, _value: bool) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_f64<E: de::Error>(self, _value: f64) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        while sequence.next_element::<IgnoredAny>()?.is_some() {}
        Ok(false)
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(false)
    }
}

/// Accumulates top-level `SaveHeader` version observations across every duplicate key occurrence.
struct SaveHeaderVersionVisitor {
    /// Set if any mandatory version field did not match its exact v1 constant.
    version_mismatch: bool,
    /// Set if any `memory_envelope_count` occurrence was strictly greater than zero.
    saw_positive_memory_count: bool,
    /// Set if any `memory_schema_version` occurrence was present.
    saw_memory_schema_version: bool,
    /// Remains `true` iff every seen `memory_schema_version` matched `MEMORY_SCHEMA_VERSION`.
    memory_schema_version_valid: bool,
}

impl<'de> Visitor<'de> for &mut SaveHeaderVersionVisitor {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON SaveHeader object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        while let Some(key_token) = map.next_key::<KeyToken>()? {
            if let Some(expected) = expected_required_version(&key_token.0) {
                if !map.next_value_seed(VersionMatchSeed(expected))? {
                    self.version_mismatch = true;
                }
            } else if key_token.0 == "memory_schema_version" {
                self.saw_memory_schema_version = true;
                if !map.next_value_seed(VersionMatchSeed(MEMORY_SCHEMA_VERSION))? {
                    self.memory_schema_version_valid = false;
                }
            } else if key_token.0 == "memory_envelope_count" {
                if map.next_value_seed(PositiveCountSeed)? {
                    self.saw_positive_memory_count = true;
                }
            } else {
                let _ = map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

/// Scans mandatory version fields inside a `PbemTurnBundleHeader` JSON object.
struct InnerHeaderVersionVisitor<'flag>(&'flag mut bool);

impl<'de> Visitor<'de> for InnerHeaderVersionVisitor<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON PbemTurnBundleHeader object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        while let Some(key_token) = map.next_key::<KeyToken>()? {
            if let Some(expected) = expected_required_version(&key_token.0) {
                if !map.next_value_seed(VersionMatchSeed(expected))? {
                    *self.0 = true;
                }
            } else {
                let _ = map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

/// Inspects a `PbemTurnBundle` `"header"` value when it is a JSON object, skipping other types.
struct BundleHeaderFieldSeed<'flag>(&'flag mut bool);

impl<'de> de::DeserializeSeed<'de> for BundleHeaderFieldSeed<'_> {
    type Value = ();

    fn deserialize<D: de::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for BundleHeaderFieldSeed<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a bundle header value")
    }

    fn visit_str<E: de::Error>(self, _value: &str) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        InnerHeaderVersionVisitor(self.0).visit_map(map)
    }

    impl_skip_visitor_methods!(());
}

/// Walks the root object of a `PbemTurnBundle`, forwarding `"header"` entries to
/// [`BundleHeaderFieldSeed`].
struct BundleRootVersionVisitor<'flag>(&'flag mut bool);

impl<'de> Visitor<'de> for BundleRootVersionVisitor<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON PbemTurnBundle object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        while let Some(key_token) = map.next_key::<KeyToken>()? {
            if key_token.0 == "header" {
                map.next_value_seed(BundleHeaderFieldSeed(self.0))?;
            } else {
                let _ = map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

/// Streams top-level `SaveHeader` version fields (checking every duplicate occurrence) ahead of
/// `deny_unknown_fields` (`design.md` §2.4 Step 3). Incomplete, malformed, or trailing-token JSON
/// falls through to `Ok(())` so strict parse reports `SerializationError`.
pub(crate) fn precheck_save_header_versions(bytes: &[u8]) -> Result<(), MatchProtocolError> {
    let mut state = SaveHeaderVersionVisitor {
        version_mismatch: false,
        saw_positive_memory_count: false,
        saw_memory_schema_version: false,
        memory_schema_version_valid: true,
    };
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    if deserializer.deserialize_map(&mut state).is_err() || deserializer.end().is_err() {
        return Ok(());
    }
    if state.version_mismatch
        || (state.saw_positive_memory_count
            && (!state.saw_memory_schema_version || !state.memory_schema_version_valid))
    {
        return Err(incompatible_version_error());
    }
    Ok(())
}

/// Streams top-level `PbemTurnBundle` `header` version fields (checking every duplicate
/// occurrence) ahead of `deny_unknown_fields` (`design.md` §2.4 Step 2). Incomplete, malformed, or
/// trailing-token JSON falls through to `Ok(())` so strict parse reports `SerializationError`.
pub(crate) fn precheck_pbem_bundle_versions(bytes: &[u8]) -> Result<(), MatchProtocolError> {
    let mut version_mismatch = false;
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    if deserializer
        .deserialize_map(BundleRootVersionVisitor(&mut version_mismatch))
        .is_err()
        || deserializer.end().is_err()
    {
        return Ok(());
    }
    if version_mismatch {
        return Err(incompatible_version_error());
    }
    Ok(())
}

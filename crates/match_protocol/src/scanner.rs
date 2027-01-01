//! Identifier/seed grammars, metadata byte caps, streaming zero-DOM `CINV-3` credential and URL
//! scanner, and raw-JSON version pre-checks (`G-4`, `INV-3`, `INV-4`, `§2.2.1`, `§2.4`).

use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use sim_core::{CANONICAL_HASH_VERSION, MEMORY_SCHEMA_VERSION, RULESET_VERSION, SCHEMA_VERSION};

use crate::error::{MatchProtocolError, MatchProtocolErrorCode};
use crate::wire::StaffDispatchRecord;
use crate::{
    MAX_DISPATCH_TEXT_BYTES, MAX_FALLBACK_CAUSE_BYTES, MAX_IDEMPOTENCY_KEY_BYTES,
    MAX_MATCH_ID_BYTES, MAX_PROVIDER_OR_MODEL_ID_BYTES, PROTOCOL_VERSION,
};

/// Canonical normalized forbidden JSON object keys (`ASCII lowercase`, `_` and `-` stripped).
const FORBIDDEN_KEYS: &[&str] = &[
    "apikey",
    "apikeyenv",
    "xapikey",
    "xgoogapikey",
    "authorization",
    "proxyauth",
    "bearer",
    "password",
    "passwd",
    "secret",
    "accesstoken",
    "refreshtoken",
    "authtoken",
    "clientsecret",
    "privatekey",
    "baseurl",
    "endpointurl",
    "proxyurl",
    "extraheaders",
];

/// Case-insensitive URL schemes, query secret parameters, and auth headers rejected in strings.
const FORBIDDEN_SUBSTRINGS: &[&str] = &[
    "http://",
    "https://",
    "ws://",
    "wss://",
    "?key=",
    "&key=",
    "?token=",
    "&token=",
    "?api_key=",
    "&api_key=",
    "?api-key=",
    "&api-key=",
    "?access_token=",
    "&access_token=",
    "authorization:",
    "bearer ",
    "api-key:",
    "x-api-key:",
    "x-goog-api-key:",
];

/// Case-insensitive boundary-anchored API-key prefixes rejected in strings.
const FORBIDDEN_KEY_PREFIXES: &[&str] = &["sk-", "aiza", "ghp_"];

/// Validates `match_id` against `^[A-Za-z0-9._-]{1,128}$` and `CINV-3` string scanning.
pub(crate) fn validate_match_id(match_id: &str) -> Result<(), MatchProtocolError> {
    if match_id.is_empty() || match_id.len() > MAX_MATCH_ID_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "match_id length must be between 1 and MAX_MATCH_ID_BYTES",
        ));
    }
    if !match_id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "match_id contains disallowed characters",
        ));
    }
    scan_string_value(match_id)
}

/// Validates `idempotency_key` against `^[A-Za-z0-9._:/-]{1,128}$` and `CINV-3` string scanning.
pub(crate) fn validate_idempotency_key(idempotency_key: &str) -> Result<(), MatchProtocolError> {
    if idempotency_key.is_empty() || idempotency_key.len() > MAX_IDEMPOTENCY_KEY_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "idempotency_key length must be between 1 and MAX_IDEMPOTENCY_KEY_BYTES",
        ));
    }
    if !idempotency_key.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'/' | b'-')
    }) {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "idempotency_key contains disallowed characters",
        ));
    }
    scan_string_value(idempotency_key)
}

/// Formats a canonical `u64` match seed as 16 lowercase hexadecimal characters.
pub(crate) fn format_match_seed(match_seed: u64) -> String {
    format!("{match_seed:016x}")
}

/// Parses an exact 16-character lowercase hexadecimal `match_seed` into `u64`.
pub(crate) fn parse_match_seed(seed_hex: &str) -> Result<u64, MatchProtocolError> {
    if seed_hex.len() != 16
        || !seed_hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "match_seed must be exactly 16 lowercase hexadecimal characters",
        ));
    }
    u64::from_str_radix(seed_hex, 16).map_err(|_| {
        MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "match_seed failed hexadecimal parsing",
        )
    })
}

/// Validates metadata byte caps and runs `CINV-3` string scanning across a staff dispatch record.
pub(crate) fn validate_dispatch_caps_and_scan(
    dispatch: &StaffDispatchRecord,
) -> Result<(), MatchProtocolError> {
    if dispatch.summary_text.len() > MAX_DISPATCH_TEXT_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "staff dispatch summary_text exceeds MAX_DISPATCH_TEXT_BYTES",
        ));
    }
    if dispatch.provenance.provider_id.len() > MAX_PROVIDER_OR_MODEL_ID_BYTES
        || dispatch.provenance.model_id.len() > MAX_PROVIDER_OR_MODEL_ID_BYTES
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "staff dispatch provider_id or model_id exceeds byte cap",
        ));
    }
    if dispatch
        .provenance
        .fallback_cause
        .as_ref()
        .is_some_and(|cause| cause.len() > MAX_FALLBACK_CAUSE_BYTES)
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "staff dispatch fallback_cause exceeds MAX_FALLBACK_CAUSE_BYTES",
        ));
    }
    scan_string_value(&dispatch.summary_text)?;
    scan_string_value(&dispatch.provenance.provider_id)?;
    scan_string_value(&dispatch.provenance.model_id)?;
    if let Some(fallback_cause) = &dispatch.provenance.fallback_cause {
        scan_string_value(fallback_cause)?;
    }
    Ok(())
}

/// Returns `true` iff `key` matches the canonical forbidden key set after ASCII-lowercasing and
/// stripping `_` and `-`.
pub(crate) fn is_forbidden_key(key: &str) -> bool {
    let mut normalized = String::with_capacity(key.len());
    for byte in key.bytes() {
        if byte == b'_' || byte == b'-' {
            continue;
        }
        normalized.push(byte.to_ascii_lowercase() as char);
    }
    FORBIDDEN_KEYS.contains(&normalized.as_str())
}

/// Returns `true` if `text` contains a URL-authority `userinfo@` pattern (`://[^/\s]*@` or
/// `//[^/\s]*@`).
fn contains_url_userinfo(text: &str) -> bool {
    for (byte_index, _) in text.match_indices("//") {
        let Some(after_slashes) = text.get(byte_index + 2..) else {
            continue;
        };
        for character in after_slashes.chars() {
            if character == '@' {
                return true;
            }
            if character == '/' || character.is_whitespace() {
                break;
            }
        }
    }
    false
}

/// Returns `true` if `lowered` contains any boundary-anchored API-key prefix (`sk-`, `aiza`,
/// `ghp_`) preceded by start-of-string or a non-ASCII-alphanumeric character.
fn contains_boundary_key_prefix(lowered: &str) -> bool {
    for prefix in FORBIDDEN_KEY_PREFIXES {
        let mut search_offset = 0usize;
        while let Some(tail) = lowered.get(search_offset..) {
            let Some(relative_index) = tail.find(prefix) else {
                break;
            };
            let match_start = search_offset.saturating_add(relative_index);
            let prior_char = lowered
                .get(..match_start)
                .and_then(|head| head.chars().next_back());
            if prior_char.is_none_or(|character| !character.is_ascii_alphanumeric()) {
                return true;
            }
            search_offset = match_start.saturating_add(prefix.len());
        }
    }
    false
}

/// Scans one decoded UTF-8 string value against all `CINV-3` URL, query-secret, auth-header,
/// API-key prefix, and `userinfo@` rules.
pub(crate) fn scan_string_value(value: &str) -> Result<(), MatchProtocolError> {
    let lowered = value.to_ascii_lowercase();
    if FORBIDDEN_SUBSTRINGS
        .iter()
        .any(|pattern| lowered.contains(pattern))
        || contains_boundary_key_prefix(&lowered)
        || contains_url_userinfo(value)
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::CredentialRejected,
            "string value contains a forbidden credential, auth header, or endpoint URL",
        ));
    }
    Ok(())
}

/// Returns the shared non-reflecting `CredentialRejected` error for scanner hits.
const fn credential_rejected_error() -> MatchProtocolError {
    MatchProtocolError::new(
        MatchProtocolErrorCode::CredentialRejected,
        "payload contains a forbidden credential key, secret pattern, or endpoint URL",
    )
}

/// Returns the shared non-reflecting `IncompatibleVersion` error for version pre-check hits.
const fn incompatible_version_error() -> MatchProtocolError {
    MatchProtocolError::new(
        MatchProtocolErrorCode::IncompatibleVersion,
        "artifact version metadata does not match exact supported v1 versions",
    )
}

/// Stateless streaming JSON scanner inspecting every key (and optionally every decoded string
/// value) without building a DOM or allowing duplicate-key last-key-wins shadowing.
struct StreamingJsonScanState {
    /// Set whenever any forbidden key or secret string value is observed.
    credential_rejected: bool,
    /// When `true`, every decoded JSON string value is also scanned with [`scan_string_value`].
    scan_values: bool,
}

impl StreamingJsonScanState {
    /// Records whether `key` matches the canonical forbidden key set.
    fn visit_key(&mut self, key: &str) {
        if is_forbidden_key(key) {
            self.credential_rejected = true;
        }
    }

    /// Records whether decoded string `value` triggers `CINV-3` value scanning.
    fn visit_string_value(&mut self, value: &str) {
        if self.scan_values && scan_string_value(value).is_err() {
            self.credential_rejected = true;
        }
    }
}

/// `serde::de::DeserializeSeed` capturing one map key without allocating a DOM.
struct KeyScanner<'state>(&'state mut StreamingJsonScanState);

impl<'de> Deserialize<'de> for KeyToken {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(KeyTokenVisitor)
    }
}

/// Owned key string decoded by serde so JSON escapes like `\u005f` are unescaped before scanning.
struct KeyToken(String);

/// Visitor decoding a JSON object key into [`KeyToken`].
struct KeyTokenVisitor;

impl Visitor<'_> for KeyTokenVisitor {
    type Value = KeyToken;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON object key string")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(KeyToken(value.to_owned()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(KeyToken(value))
    }
}

impl<'de> de::DeserializeSeed<'de> for KeyScanner<'_> {
    type Value = ();

    fn deserialize<D: de::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        let key_token = KeyToken::deserialize(deserializer)?;
        self.0.visit_key(&key_token.0);
        Ok(())
    }
}

/// `serde::de::DeserializeSeed` recursively scanning any JSON value in `O(nesting_depth)` space.
struct ValueScanner<'state>(&'state mut StreamingJsonScanState);

impl<'de> de::DeserializeSeed<'de> for ValueScanner<'_> {
    type Value = ();

    fn deserialize<D: de::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ValueScanner<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any valid JSON value")
    }

    fn visit_bool<E: de::Error>(self, _value: bool) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_i64<E: de::Error>(self, _value: i64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_u64<E: de::Error>(self, _value: u64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_f64<E: de::Error>(self, _value: f64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        self.0.visit_string_value(value);
        Ok(())
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        self.0.visit_string_value(&value);
        Ok(())
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        while seq.next_element_seed(ValueScanner(self.0))?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        while map.next_key_seed(KeyScanner(self.0))?.is_some() {
            map.next_value_seed(ValueScanner(self.0))?;
        }
        Ok(())
    }
}

/// Streams raw JSON `bytes` for forbidden keys across all nested objects, arrays, and duplicate
/// keys. Malformed UTF-8 or malformed JSON falls through to `Ok(())` so strict parse reports
/// `SerializationError`.
pub(crate) fn scan_raw_json_keys_fallthrough(bytes: &[u8]) -> Result<(), MatchProtocolError> {
    let mut state = StreamingJsonScanState {
        credential_rejected: false,
        scan_values: false,
    };
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let _ = de::DeserializeSeed::deserialize(ValueScanner(&mut state), &mut deserializer);
    if state.credential_rejected {
        return Err(credential_rejected_error());
    }
    Ok(())
}

/// Strictly parses `payload_utf8` as a single complete JSON value within `serde_json`'s default
/// depth limit (`127` max nested brackets), scanning every decoded key and string value.
///
/// Always reports `CredentialRejected` ahead of `SerializationError` using an explicit visitor
/// flag rather than conflating rejection through `serde_json::Error`.
pub(crate) fn scan_memory_payload_strict_json(
    payload_utf8: &str,
) -> Result<(), MatchProtocolError> {
    let mut state = StreamingJsonScanState {
        credential_rejected: false,
        scan_values: true,
    };
    let mut deserializer = serde_json::Deserializer::from_str(payload_utf8);
    let parse_result =
        de::DeserializeSeed::deserialize(ValueScanner(&mut state), &mut deserializer);
    if state.credential_rejected {
        return Err(credential_rejected_error());
    }
    if parse_result.is_err() || deserializer.end().is_err() {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::SerializationError,
            "memory envelope payload_utf8 must be a single valid JSON value within depth limit",
        ));
    }
    Ok(())
}

/// Decodes one JSON value as an exact-match version string comparison without building a DOM.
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

    fn visit_bool<E: de::Error>(self, _value: bool) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_i64<E: de::Error>(self, _value: i64) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_u64<E: de::Error>(self, _value: u64) -> Result<Self::Value, E> {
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

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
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

/// Decodes `memory_envelope_count` strictly as a positive integer check without failing on other
/// JSON types so strict parse handles syntax/type errors.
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

    fn visit_f64<E: de::Error>(self, _value: f64) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_bool<E: de::Error>(self, _value: bool) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_str<E: de::Error>(self, _value: &str) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(false)
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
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

/// Checks whether a top-level key name is one of the four mandatory exact-match v1 version fields.
fn expected_required_version(key: &str) -> Option<&'static str> {
    match key {
        "schema_version" => Some(SCHEMA_VERSION),
        "protocol_version" => Some(PROTOCOL_VERSION),
        "ruleset_version" => Some(RULESET_VERSION),
        "canonical_hash_version" => Some(CANONICAL_HASH_VERSION),
        _ => None,
    }
}

/// Streams top-level `SaveHeader` version fields (checking every duplicate occurrence) ahead of
/// `deny_unknown_fields` (`design.md` §2.4 Step 3). Malformed JSON falls through to `Ok(())`.
pub(crate) fn precheck_save_header_versions(bytes: &[u8]) -> Result<(), MatchProtocolError> {
    struct SaveHeaderVersionVisitor {
        version_mismatch: bool,
        saw_positive_memory_count: bool,
        saw_memory_schema_version: bool,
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

    let mut state = SaveHeaderVersionVisitor {
        version_mismatch: false,
        saw_positive_memory_count: false,
        saw_memory_schema_version: false,
        memory_schema_version_valid: true,
    };
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let _ = deserializer.deserialize_map(&mut state);
    if state.version_mismatch
        || (state.saw_positive_memory_count
            && (!state.saw_memory_schema_version || !state.memory_schema_version_valid))
    {
        return Err(incompatible_version_error());
    }
    Ok(())
}

/// Streams top-level `PbemTurnBundle` `header` version fields (checking every duplicate
/// occurrence) ahead of `deny_unknown_fields` (`design.md` §2.4 Step 2). Malformed JSON falls
/// through to `Ok(())`.
pub(crate) fn precheck_pbem_bundle_versions(bytes: &[u8]) -> Result<(), MatchProtocolError> {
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

    struct HeaderFieldSeed<'flag>(&'flag mut bool);

    impl<'de> de::DeserializeSeed<'de> for HeaderFieldSeed<'_> {
        type Value = ();

        fn deserialize<D: de::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            deserializer.deserialize_any(self)
        }
    }

    impl<'de> Visitor<'de> for HeaderFieldSeed<'_> {
        type Value = ();

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a bundle header value")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            InnerHeaderVersionVisitor(self.0).visit_map(map)
        }

        fn visit_bool<E: de::Error>(self, _value: bool) -> Result<Self::Value, E> {
            Ok(())
        }

        fn visit_i64<E: de::Error>(self, _value: i64) -> Result<Self::Value, E> {
            Ok(())
        }

        fn visit_u64<E: de::Error>(self, _value: u64) -> Result<Self::Value, E> {
            Ok(())
        }

        fn visit_f64<E: de::Error>(self, _value: f64) -> Result<Self::Value, E> {
            Ok(())
        }

        fn visit_str<E: de::Error>(self, _value: &str) -> Result<Self::Value, E> {
            Ok(())
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(())
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(())
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(())
        }
    }

    struct BundleRootVisitor<'flag>(&'flag mut bool);

    impl<'de> Visitor<'de> for BundleRootVisitor<'_> {
        type Value = ();

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a JSON PbemTurnBundle object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while let Some(key_token) = map.next_key::<KeyToken>()? {
                if key_token.0 == "header" {
                    map.next_value_seed(HeaderFieldSeed(self.0))?;
                } else {
                    let _ = map.next_value::<IgnoredAny>()?;
                }
            }
            Ok(())
        }
    }

    let mut version_mismatch = false;
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let _ = deserializer.deserialize_map(BundleRootVisitor(&mut version_mismatch));
    if version_mismatch {
        return Err(incompatible_version_error());
    }
    Ok(())
}

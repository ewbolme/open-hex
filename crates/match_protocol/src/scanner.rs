//! Identifier/seed grammars, metadata byte caps, and streaming zero-DOM `CINV-3` credential and
//! URL scanner (`G-4`, `INV-3`, `§2.2.1`, `§2.4`).

use std::fmt;

use serde::Deserialize;
use serde::de::{self, MapAccess, SeqAccess, Visitor};

use crate::error::{MatchProtocolError, MatchProtocolErrorCode};
use crate::wire::StaffDispatchRecord;
use crate::{
    MAX_DISPATCH_TEXT_BYTES, MAX_FALLBACK_CAUSE_BYTES, MAX_IDEMPOTENCY_KEY_BYTES,
    MAX_MATCH_ID_BYTES, MAX_PROVIDER_OR_MODEL_ID_BYTES,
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
const FORBIDDEN_KEY_PREFIXES: &[&str] = &["sk-", "aiza", "ghp_", "gsk_", "xai-", "github_pat_"];

/// Validates `match_id` against `^[A-Za-z0-9._-]{1,128}$` and `CINV-3` string scanning.
pub(crate) fn validate_match_id(match_id: &str) -> Result<(), MatchProtocolError> {
    if match_id.is_empty() || match_id.len() > MAX_MATCH_ID_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "match_id length must be between 1 and 128 bytes",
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
            "idempotency_key length must be between 1 and 128 bytes",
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

/// Validates metadata byte caps and runs `CINV-3` string scanning across all staff dispatch fields,
/// including unvalidated `role_id` and `stage_id` slugs.
pub(crate) fn validate_dispatch_caps_and_scan(
    dispatch: &StaffDispatchRecord,
) -> Result<(), MatchProtocolError> {
    if dispatch.summary_text.len() > MAX_DISPATCH_TEXT_BYTES {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "staff dispatch summary_text exceeds 2048 bytes",
        ));
    }
    if dispatch.provenance.provider_id.len() > MAX_PROVIDER_OR_MODEL_ID_BYTES
        || dispatch.provenance.model_id.len() > MAX_PROVIDER_OR_MODEL_ID_BYTES
    {
        return Err(MatchProtocolError::new(
            MatchProtocolErrorCode::InvalidFormat,
            "staff dispatch provider_id or model_id exceeds 128 bytes",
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
            "staff dispatch fallback_cause exceeds 64 bytes",
        ));
    }
    scan_string_value(dispatch.role_id.as_str())?;
    scan_string_value(dispatch.stage_id.as_str())?;
    scan_string_value(&dispatch.summary_text)?;
    scan_string_value(&dispatch.provenance.provider_id)?;
    scan_string_value(&dispatch.provenance.model_id)?;
    if let Some(fallback_cause) = &dispatch.provenance.fallback_cause {
        scan_string_value(fallback_cause)?;
    }
    Ok(())
}

/// Returns `true` iff `key` contains `"apikey"` or matches the canonical forbidden key set after
/// ASCII-lowercasing and stripping `_` and `-`.
pub(crate) fn is_forbidden_key(key: &str) -> bool {
    let mut normalized = String::with_capacity(key.len());
    for byte in key.bytes() {
        if byte == b'_' || byte == b'-' {
            continue;
        }
        normalized.push(byte.to_ascii_lowercase() as char);
    }
    normalized.contains("apikey") || FORBIDDEN_KEYS.contains(&normalized.as_str())
}

/// Returns `true` if `text` contains a URL-authority `userinfo@` pattern after any run of two or
/// more consecutive slashes (avoiding non-overlapping match skipping on odd slash counts).
fn contains_url_userinfo(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let mut slash_count = 0usize;
        while bytes.get(index) == Some(&b'/') {
            slash_count = slash_count.saturating_add(1);
            index = index.saturating_add(1);
        }
        if slash_count >= 2
            && let Some(after_slashes) = text.get(index..)
        {
            for character in after_slashes.chars() {
                if character == '@' {
                    return true;
                }
                if character == '/' || character.is_whitespace() {
                    break;
                }
            }
        }
        if slash_count == 0 {
            index = index.saturating_add(1);
        }
    }
    false
}

/// Returns `true` if `lowered` contains any boundary-anchored API-key prefix (`sk-`, `aiza`,
/// `ghp_`, `gsk_`, `xai-`, `github_pat_`) preceded by start-of-string or a non-ASCII-alphanumeric
/// character.
fn contains_boundary_key_prefix(lowered: &str) -> bool {
    for prefix in FORBIDDEN_KEY_PREFIXES {
        let mut search_offset = 0usize;
        while let Some(tail) = lowered.get(search_offset..) {
            let Some(relative_index) = tail.find(prefix) else {
                break;
            };
            let match_start = search_offset.saturating_add(relative_index);
            let prior_character = lowered
                .get(..match_start)
                .and_then(|head| head.chars().next_back());
            if prior_character.is_none_or(|character| !character.is_ascii_alphanumeric()) {
                return true;
            }
            search_offset = match_start.saturating_add(prefix.len());
        }
    }
    false
}

/// Scans free text for credentials with the rules that a staff dispatch's text must pass
/// (`CINV-3`), so that a caller which shortens a text can refuse the whole text first.
///
/// # Errors
///
/// Returns [`MatchProtocolErrorCode::CredentialRejected`] when `text` holds a forbidden URL
/// scheme, query secret, auth header, API-key prefix or `userinfo@` form.
pub fn scan_text_for_credentials(text: &str) -> Result<(), MatchProtocolError> {
    scan_string_value(text)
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

/// Owned key string decoded by serde so JSON escapes like `\u005f` are unescaped before scanning.
pub(crate) struct KeyToken(pub(crate) String);

impl<'de> Deserialize<'de> for KeyToken {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(KeyTokenVisitor)
    }
}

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

/// Streaming zero-DOM JSON scanner state inspecting every key (and, when `scan_values` is `true`,
/// running `scan_string_value` over every key and decoded string value) in `O(nesting_depth)`
/// extra space.
struct StreamingJsonScanState {
    /// Set whenever any forbidden key or secret string value is observed.
    credential_rejected: bool,
    /// Enables `scan_string_value` over both object keys and decoded string values.
    scan_values: bool,
}

impl StreamingJsonScanState {
    /// Records whether `key` triggers the forbidden key denylist or (in value mode) string rules.
    fn visit_key(&mut self, key: &str) {
        if is_forbidden_key(key) || (self.scan_values && scan_string_value(key).is_err()) {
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

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
        while sequence.next_element_seed(ValueScanner(self.0))?.is_some() {}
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

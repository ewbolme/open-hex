//! Scenario loader orchestration, manifest version gates, and recursive unique-key parsing.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;

use serde::de::{
    self, DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess,
    VariantAccess, Visitor,
};

use crate::error::{ErrorCode, ScenarioError};
use crate::source::{MANIFEST_JSON, MANIFEST_TOML, PackSource, validate_rel_path};
use crate::types::{
    AssetManifest, EventsSpec, FactionsSpec, LoadedScenario, OobSpec, PackMetadata, RawEconomySpec,
    RawMapSpec, RolesSpec, ScenarioManifest, TechSpec, UnitTypesSpec, WeatherSpec,
};
use crate::validate::{NormalizedPackPaths, RawDomainData};
use crate::{
    CANONICAL_HASH_VERSION, MAX_HEX_COUNT, RULESET_VERSION, SCHEMA_VERSION, hash, validate,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DataFormat {
    Json,
    Toml,
}

/// Target-agnostic `.openhex` / `.zip` byte buffer loader.
pub(crate) fn load_from_zip_bytes(bytes: &[u8]) -> Result<LoadedScenario, ScenarioError> {
    let mut gated_manifest: Option<(String, ScenarioManifest)> = None;
    let mut source =
        PackSource::from_zip_bytes_with_manifest_gate(bytes, |manifest_path, manifest_bytes| {
            let manifest = parse_and_gate_manifest(manifest_path, manifest_bytes)?;
            gated_manifest = Some((manifest_path.to_owned(), manifest));
            Ok(())
        })?;

    let Some((manifest_path, manifest)) = gated_manifest else {
        return Err(ScenarioError::from_code(ErrorCode::MissingManifest));
    };

    // Evict already-parsed manifest buffer immediately (`REV-054`).
    let _ = source.take(&manifest_path);
    load_with_parsed_manifest(source, manifest_path, manifest)
}

/// Native-only unpacked directory loader.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_from_dir(root: &std::path::Path) -> Result<LoadedScenario, ScenarioError> {
    let source = PackSource::from_dir(root)?;
    load_from_pack_source(source)
}

/// Loads, parses, validates, normalizes, and hashes a scenario directly from a [`PackSource`].
///
/// Consumes domain file buffers via [`PackSource::take`] during parsing to bound memory usage.
#[allow(dead_code)]
pub(crate) fn load_from_pack_source(
    mut source: PackSource,
) -> Result<LoadedScenario, ScenarioError> {
    let has_toml = source.contains_file(MANIFEST_TOML);
    let has_json = source.contains_file(MANIFEST_JSON);

    let manifest_path = match (has_toml, has_json) {
        (true, true) => return Err(ScenarioError::from_code(ErrorCode::AmbiguousManifest)),
        (false, false) => return Err(ScenarioError::from_code(ErrorCode::MissingManifest)),
        (true, false) => MANIFEST_TOML,
        (false, true) => MANIFEST_JSON,
    };

    let Some(manifest_bytes) = source.take(manifest_path) else {
        return Err(ScenarioError::from_code(ErrorCode::MissingManifest));
    };

    let manifest = parse_and_gate_manifest(manifest_path, &manifest_bytes)?;
    load_with_parsed_manifest(source, manifest_path.to_owned(), manifest)
}

/// Parses the root manifest and enforces exact `SCHEMA_VERSION`, `RULESET_VERSION`, and
/// `CANONICAL_HASH_VERSION` equality (`REV-090`).
fn parse_and_gate_manifest(
    manifest_path: &str,
    manifest_bytes: &[u8],
) -> Result<ScenarioManifest, ScenarioError> {
    let format = detect_data_format(manifest_path).ok_or_else(|| {
        ScenarioError::new(
            ErrorCode::UnsupportedFormat,
            "manifest must be scenario.toml or scenario.json",
        )
        .with_file(manifest_path)
    })?;

    let manifest: ScenarioManifest = parse_document(manifest_path, format, manifest_bytes)?;

    if manifest.schema_version != SCHEMA_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "scenario schema_version does not match supported version",
        )
        .with_file(manifest_path)
        .with_field_path("schema_version"));
    }
    if manifest.ruleset_version != RULESET_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "scenario ruleset_version does not match supported version",
        )
        .with_file(manifest_path)
        .with_field_path("ruleset_version"));
    }
    if manifest.canonical_hash_version != CANONICAL_HASH_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "scenario canonical_hash_version does not match supported version",
        )
        .with_file(manifest_path)
        .with_field_path("canonical_hash_version"));
    }

    Ok(manifest)
}

fn load_with_parsed_manifest(
    mut source: PackSource,
    manifest_path: String,
    manifest: ScenarioManifest,
) -> Result<LoadedScenario, ScenarioError> {
    let mut seen_module_paths: BTreeSet<String> = BTreeSet::new();
    seen_module_paths.insert(manifest_path.clone());

    let (map_path, map_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.map,
        "files.map",
        &mut seen_module_paths,
    )?;
    let (weather_path, weather_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.weather,
        "files.weather",
        &mut seen_module_paths,
    )?;
    let (factions_path, factions_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.factions,
        "files.factions",
        &mut seen_module_paths,
    )?;
    let (unit_types_path, unit_types_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.unit_types,
        "files.unit_types",
        &mut seen_module_paths,
    )?;
    let (oob_path, oob_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.oob,
        "files.oob",
        &mut seen_module_paths,
    )?;
    let (economy_path, economy_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.economy,
        "files.economy",
        &mut seen_module_paths,
    )?;
    let (tech_path, tech_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.tech,
        "files.tech",
        &mut seen_module_paths,
    )?;
    let (events_path, events_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.events,
        "files.events",
        &mut seen_module_paths,
    )?;
    let (roles_path, roles_fmt) = resolve_module_path(
        &manifest_path,
        &manifest.files.roles,
        "files.roles",
        &mut seen_module_paths,
    )?;
    let assets_resolved = match manifest.files.assets.as_deref() {
        Some(raw_assets) => Some(resolve_module_path(
            &manifest_path,
            raw_assets,
            "files.assets",
            &mut seen_module_paths,
        )?),
        None => None,
    };

    // Parse and immediately evict each domain buffer (`REV-054`).
    let map: RawMapSpec =
        take_and_parse(&mut source, &manifest_path, &map_path, map_fmt, "files.map")?;
    if map.hex_overrides.len() > MAX_HEX_COUNT {
        return Err(ScenarioError::new(
            ErrorCode::SizeLimitExceeded,
            "map hex_overrides count exceeds MAX_HEX_COUNT",
        )
        .with_file(map_path)
        .with_field_path("hex_overrides"));
    }

    let weather: WeatherSpec = take_and_parse(
        &mut source,
        &manifest_path,
        &weather_path,
        weather_fmt,
        "files.weather",
    )?;
    let factions: FactionsSpec = take_and_parse(
        &mut source,
        &manifest_path,
        &factions_path,
        factions_fmt,
        "files.factions",
    )?;
    let unit_types: UnitTypesSpec = take_and_parse(
        &mut source,
        &manifest_path,
        &unit_types_path,
        unit_types_fmt,
        "files.unit_types",
    )?;
    let oob: OobSpec =
        take_and_parse(&mut source, &manifest_path, &oob_path, oob_fmt, "files.oob")?;
    let economy: RawEconomySpec = take_and_parse(
        &mut source,
        &manifest_path,
        &economy_path,
        economy_fmt,
        "files.economy",
    )?;
    let tech: TechSpec = take_and_parse(
        &mut source,
        &manifest_path,
        &tech_path,
        tech_fmt,
        "files.tech",
    )?;
    let events: EventsSpec = take_and_parse(
        &mut source,
        &manifest_path,
        &events_path,
        events_fmt,
        "files.events",
    )?;
    let roles: RolesSpec = take_and_parse(
        &mut source,
        &manifest_path,
        &roles_path,
        roles_fmt,
        "files.roles",
    )?;

    let (assets_path, assets) = match assets_resolved {
        Some((path, fmt)) => {
            let parsed: AssetManifest =
                take_and_parse(&mut source, &manifest_path, &path, fmt, "files.assets")?;
            (Some(path), Some(parsed))
        }
        None => (None, None),
    };

    let metadata = PackMetadata {
        display_name: manifest.display_name.clone(),
        license: manifest.license.clone(),
        attribution: manifest.attribution.clone(),
    };

    let paths = NormalizedPackPaths {
        manifest: manifest_path,
        map: map_path,
        weather: weather_path,
        factions: factions_path,
        unit_types: unit_types_path,
        oob: oob_path,
        economy: economy_path,
        tech: tech_path,
        events: events_path,
        roles: roles_path,
        assets: assets_path,
    };

    let raw = RawDomainData {
        paths,
        manifest,
        map,
        weather,
        factions,
        unit_types,
        oob,
        economy,
        tech,
        events,
        roles,
        assets,
    };

    let (bundle, validated_assets, warnings) = validate::validate_and_normalize(raw, &mut source)?;
    let bundle_hash = hash::compute_bundle_hash(&bundle)?;

    Ok(LoadedScenario {
        bundle,
        bundle_hash,
        metadata,
        assets: validated_assets,
        warnings,
    })
}

/// Validates a `PackFiles` relative path and its `.json`/`.toml` extension without ever echoing
/// rejected input into `ScenarioError.file` (`REV-048`, `REV-071`).
fn resolve_module_path(
    manifest_path: &str,
    raw_path: &str,
    field_slot: &'static str,
    seen_module_paths: &mut BTreeSet<String>,
) -> Result<(String, DataFormat), ScenarioError> {
    let norm_path = validate_rel_path(raw_path).map_err(|_| {
        ScenarioError::from_code(ErrorCode::PathInvalid)
            .with_file(manifest_path)
            .with_field_path(field_slot)
    })?;

    let format = detect_data_format(&norm_path).ok_or_else(|| {
        ScenarioError::new(
            ErrorCode::UnsupportedFormat,
            "scenario data file must have a .json or .toml extension",
        )
        .with_file(manifest_path)
        .with_field_path(field_slot)
    })?;

    if !seen_module_paths.insert(norm_path.clone()) {
        return Err(ScenarioError::new(
            ErrorCode::ValidationFailed,
            "pack files entry duplicates another module path",
        )
        .with_file(manifest_path)
        .with_field_path(field_slot));
    }

    Ok((norm_path, format))
}

fn take_and_parse<T: DeserializeOwned>(
    source: &mut PackSource,
    manifest_path: &str,
    norm_path: &str,
    format: DataFormat,
    field_slot: &'static str,
) -> Result<T, ScenarioError> {
    let Some(bytes) = source.take(norm_path) else {
        return Err(ScenarioError::new(
            ErrorCode::ValidationFailed,
            "referenced scenario module file is missing from pack",
        )
        .with_file(manifest_path)
        .with_field_path(field_slot));
    };
    parse_document(norm_path, format, &bytes)
}

fn detect_data_format(norm_path: &str) -> Option<DataFormat> {
    let file_name = norm_path.rsplit('/').next()?;
    let (stem, ext) = file_name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    if ext.eq_ignore_ascii_case("json") {
        Some(DataFormat::Json)
    } else if ext.eq_ignore_ascii_case("toml") {
        Some(DataFormat::Toml)
    } else {
        None
    }
}

/// Parses a single JSON or TOML document with global recursive unique-key enforcement (`REV-053`)
/// and strictly non-reflecting structured error classification (`REV-020`, `REV-028`, `REV-071`).
fn parse_document<T: DeserializeOwned>(
    file: &str,
    format: DataFormat,
    bytes: &[u8],
) -> Result<T, ScenarioError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        ScenarioError::new(
            ErrorCode::ParseError,
            "scenario data file is not valid UTF-8",
        )
        .with_file(file)
    })?;

    match format {
        DataFormat::Json => parse_json_unique(file, text),
        DataFormat::Toml => parse_toml_strict(file, text),
    }
}

fn parse_json_unique<T: DeserializeOwned>(file: &str, text: &str) -> Result<T, ScenarioError> {
    let state = ParseState::default();
    let mut de = serde_json::Deserializer::from_str(text);
    match T::deserialize(TrackedDeserializer::new(&mut de, &state)) {
        Ok(val) => {
            de.end().map_err(|err| map_json_error(file, &err, &state))?;
            Ok(val)
        }
        Err(tracked_err) => {
            let err = tracked_err.into_inner_recording(&state);
            Err(map_json_error(file, &err, &state))
        }
    }
}

fn parse_toml_strict<T: DeserializeOwned>(file: &str, text: &str) -> Result<T, ScenarioError> {
    let state = ParseState::default();
    let de =
        toml::Deserializer::parse(text).map_err(|err| map_toml_error(file, text, &err, &state))?;
    match T::deserialize(TrackedDeserializer::new(de, &state)) {
        Ok(val) => Ok(val),
        Err(tracked_err) => {
            let err = tracked_err.into_inner_recording(&state);
            Err(map_toml_error(file, text, &err, &state))
        }
    }
}

fn map_json_error(file: &str, err: &serde_json::Error, state: &ParseState) -> ScenarioError {
    let code = match state.kind() {
        Some(ClassifiedError::DuplicateKey) => ErrorCode::DuplicateKey,
        Some(ClassifiedError::UnknownField) => ErrorCode::UnknownField,
        None => ErrorCode::ParseError,
    };
    let line = non_zero_u32(err.line());
    let column = non_zero_u32(err.column());
    ScenarioError::from_code(code)
        .with_file(file)
        .with_location(line, column)
}

fn map_toml_error(
    file: &str,
    input: &str,
    err: &toml::de::Error,
    state: &ParseState,
) -> ScenarioError {
    // Classify strictly into fixed `ErrorCode` variants; NEVER copy a single byte of
    // `err.message()` into `ScenarioError` (`REV-028`, `REV-071`).
    let code = match state.kind() {
        Some(ClassifiedError::DuplicateKey) => ErrorCode::DuplicateKey,
        Some(ClassifiedError::UnknownField) => ErrorCode::UnknownField,
        None => {
            if err.message().starts_with("duplicate key") {
                ErrorCode::DuplicateKey
            } else {
                ErrorCode::ParseError
            }
        }
    };
    let (line, column) = match err.span() {
        Some(span) => byte_offset_to_line_col(input, span.start),
        None => (None, None),
    };
    ScenarioError::from_code(code)
        .with_file(file)
        .with_location(line, column)
}

fn non_zero_u32(value: usize) -> Option<u32> {
    if value == 0 {
        None
    } else {
        u32::try_from(value).ok()
    }
}

/// Converts a 0-based UTF-8 byte offset into 1-based `(line, column)` (`Option<u32>`, `REV-055`).
fn byte_offset_to_line_col(input: &str, byte_offset: usize) -> (Option<u32>, Option<u32>) {
    let mut boundary = byte_offset.min(input.len());
    while boundary > 0 && !input.is_char_boundary(boundary) {
        boundary -= 1;
    }
    let Some(prefix) = input.get(..boundary) else {
        return (None, None);
    };
    let mut line: u32 = 1;
    let mut col: u32 = 1;
    for ch in prefix.chars() {
        if ch == '\n' {
            line = line.saturating_add(1);
            col = 1;
        } else {
            col = col.saturating_add(1);
        }
    }
    (Some(line), Some(col))
}

// ============================================================================
// Global Recursive Unique-Key & Error-Classifying Deserializer (`REV-020`, `REV-053`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClassifiedError {
    DuplicateKey,
    UnknownField,
}

#[derive(Default)]
struct ParseState {
    kind: Cell<Option<ClassifiedError>>,
}

impl ParseState {
    fn record(&self, kind: ClassifiedError) {
        if self.kind.get().is_none() {
            self.kind.set(Some(kind));
        }
    }

    fn kind(&self) -> Option<ClassifiedError> {
        self.kind.get()
    }
}

#[derive(Debug)]
struct TrackedError<E> {
    inner: E,
    kind: Option<ClassifiedError>,
}

impl<E> TrackedError<E> {
    fn from_inner(inner: E) -> Self {
        Self { inner, kind: None }
    }

    fn with_kind(inner: E, kind: ClassifiedError) -> Self {
        Self {
            inner,
            kind: Some(kind),
        }
    }

    fn into_inner_recording(self, state: &ParseState) -> E {
        if let Some(kind) = self.kind {
            state.record(kind);
        }
        self.inner
    }
}

impl<E: fmt::Display> fmt::Display for TrackedError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.fmt(f)
    }
}

impl<E: std::error::Error> std::error::Error for TrackedError<E> {}

impl<E: de::Error> de::Error for TrackedError<E> {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self::from_inner(E::custom(msg))
    }

    fn invalid_type(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Self::from_inner(E::invalid_type(unexp, exp))
    }

    fn invalid_value(unexp: de::Unexpected<'_>, exp: &dyn de::Expected) -> Self {
        Self::from_inner(E::invalid_value(unexp, exp))
    }

    fn invalid_length(len: usize, exp: &dyn de::Expected) -> Self {
        Self::from_inner(E::invalid_length(len, exp))
    }

    fn unknown_variant(variant: &str, expected: &'static [&'static str]) -> Self {
        Self::from_inner(E::unknown_variant(variant, expected))
    }

    fn unknown_field(field: &str, expected: &'static [&'static str]) -> Self {
        Self::with_kind(
            E::unknown_field(field, expected),
            ClassifiedError::UnknownField,
        )
    }

    fn missing_field(field: &'static str) -> Self {
        Self::from_inner(E::missing_field(field))
    }

    fn duplicate_field(field: &'static str) -> Self {
        Self::with_kind(E::duplicate_field(field), ClassifiedError::DuplicateKey)
    }
}

struct TrackedDeserializer<'a, D> {
    inner: D,
    state: &'a ParseState,
}

impl<'a, D> TrackedDeserializer<'a, D> {
    fn new(inner: D, state: &'a ParseState) -> Self {
        Self { inner, state }
    }
}

macro_rules! forward_tracked_deserializer {
    ($($method:ident),* $(,)?) => {
        $(
            fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
                self.inner
                    .$method(TrackedVisitor {
                        inner: visitor,
                        state: self.state,
                    })
                    .map_err(TrackedError::from_inner)
            }
        )*
    };
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for TrackedDeserializer<'_, D> {
    type Error = TrackedError<D::Error>;

    forward_tracked_deserializer!(
        deserialize_any,
        deserialize_bool,
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_i128,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
        deserialize_u128,
        deserialize_f32,
        deserialize_f64,
        deserialize_char,
        deserialize_str,
        deserialize_string,
        deserialize_bytes,
        deserialize_byte_buf,
        deserialize_option,
        deserialize_unit,
        deserialize_seq,
        deserialize_map,
        deserialize_identifier,
    );

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_unit_struct(
                name,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_newtype_struct(
                name,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple(
                len,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple_struct(
                name,
                len,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_struct(
                name,
                fields,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_enum(
                name,
                variants,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        // Route through `deserialize_any` so `serde_json` cannot skip nested maps without
        // passing through `TrackedVisitor::visit_map`.
        self.inner
            .deserialize_any(TrackedVisitor {
                inner: visitor,
                state: self.state,
            })
            .map_err(TrackedError::from_inner)
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

struct TrackedSeed<'a, S> {
    inner: S,
    state: &'a ParseState,
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for TrackedSeed<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.inner
            .deserialize(TrackedDeserializer::new(deserializer, self.state))
            .map_err(|err| err.into_inner_recording(self.state))
    }
}

struct TrackedVisitor<'a, V> {
    inner: V,
    state: &'a ParseState,
}

macro_rules! forward_tracked_visit_prim {
    ($($method:ident($ty:ty)),* $(,)?) => {
        $(
            fn $method<E: de::Error>(self, v: $ty) -> Result<Self::Value, E> {
                self.inner
                    .$method::<TrackedError<E>>(v)
                    .map_err(|err| err.into_inner_recording(self.state))
            }
        )*
    };
}

impl<'de, V: Visitor<'de>> Visitor<'de> for TrackedVisitor<'_, V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.expecting(formatter)
    }

    forward_tracked_visit_prim!(
        visit_bool(bool),
        visit_i8(i8),
        visit_i16(i16),
        visit_i32(i32),
        visit_i64(i64),
        visit_i128(i128),
        visit_u8(u8),
        visit_u16(u16),
        visit_u32(u32),
        visit_u64(u64),
        visit_u128(u128),
        visit_f32(f32),
        visit_f64(f64),
        visit_char(char),
        visit_str(&str),
        visit_borrowed_str(&'de str),
        visit_string(String),
        visit_bytes(&[u8]),
        visit_borrowed_bytes(&'de [u8]),
        visit_byte_buf(Vec<u8>),
    );

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        self.inner
            .visit_none::<TrackedError<E>>()
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.inner
            .visit_some(TrackedDeserializer::new(deserializer, self.state))
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        self.inner
            .visit_unit::<TrackedError<E>>()
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        self.inner
            .visit_newtype_struct(TrackedDeserializer::new(deserializer, self.state))
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        self.inner
            .visit_seq(TrackedSeqAccess {
                inner: seq,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        self.inner
            .visit_map(TrackedMapAccess {
                inner: map,
                state: self.state,
                seen: BTreeSet::new(),
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        self.inner
            .visit_enum(TrackedEnumAccess {
                inner: data,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }
}

struct TrackedSeqAccess<'a, A> {
    inner: A,
    state: &'a ParseState,
}

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for TrackedSeqAccess<'_, A> {
    type Error = TrackedError<A::Error>;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Self::Error> {
        self.inner
            .next_element_seed(TrackedSeed {
                inner: seed,
                state: self.state,
            })
            .map_err(TrackedError::from_inner)
    }

    fn size_hint(&self) -> Option<usize> {
        self.inner.size_hint()
    }
}

struct TrackedMapAccess<'a, A> {
    inner: A,
    state: &'a ParseState,
    seen: BTreeSet<String>,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for TrackedMapAccess<'_, A> {
    type Error = TrackedError<A::Error>;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Self::Error> {
        self.inner
            .next_key_seed(KeySpySeed {
                inner: seed,
                seen: &mut self.seen,
                state: self.state,
            })
            .map_err(TrackedError::from_inner)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .next_value_seed(TrackedSeed {
                inner: seed,
                state: self.state,
            })
            .map_err(TrackedError::from_inner)
    }

    fn next_entry_seed<K: DeserializeSeed<'de>, V: DeserializeSeed<'de>>(
        &mut self,
        kseed: K,
        vseed: V,
    ) -> Result<Option<(K::Value, V::Value)>, Self::Error> {
        match self.next_key_seed(kseed)? {
            Some(key) => {
                let value = self.next_value_seed(vseed)?;
                Ok(Some((key, value)))
            }
            None => Ok(None),
        }
    }

    fn size_hint(&self) -> Option<usize> {
        self.inner.size_hint()
    }
}

struct TrackedEnumAccess<'a, A> {
    inner: A,
    state: &'a ParseState,
}

impl<'a, 'de, A: EnumAccess<'de>> EnumAccess<'de> for TrackedEnumAccess<'a, A> {
    type Error = TrackedError<A::Error>;
    type Variant = TrackedVariantAccess<'a, A::Variant>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Self::Variant), Self::Error> {
        self.inner
            .variant_seed(TrackedSeed {
                inner: seed,
                state: self.state,
            })
            .map(|(val, variant)| {
                (
                    val,
                    TrackedVariantAccess {
                        inner: variant,
                        state: self.state,
                    },
                )
            })
            .map_err(TrackedError::from_inner)
    }
}

struct TrackedVariantAccess<'a, V> {
    inner: V,
    state: &'a ParseState,
}

impl<'de, V: VariantAccess<'de>> VariantAccess<'de> for TrackedVariantAccess<'_, V> {
    type Error = TrackedError<V::Error>;

    fn unit_variant(self) -> Result<(), Self::Error> {
        self.inner.unit_variant().map_err(TrackedError::from_inner)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> Result<T::Value, Self::Error> {
        self.inner
            .newtype_variant_seed(TrackedSeed {
                inner: seed,
                state: self.state,
            })
            .map_err(TrackedError::from_inner)
    }

    fn tuple_variant<Vis: Visitor<'de>>(
        self,
        len: usize,
        visitor: Vis,
    ) -> Result<Vis::Value, Self::Error> {
        self.inner
            .tuple_variant(
                len,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn struct_variant<Vis: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: Vis,
    ) -> Result<Vis::Value, Self::Error> {
        self.inner
            .struct_variant(
                fields,
                TrackedVisitor {
                    inner: visitor,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }
}

// ============================================================================
// Key Spy Wrapper (Intercepts Every Object/Map Key for Duplicate Rejection)
// ============================================================================

struct KeySpySeed<'a, S> {
    inner: S,
    seen: &'a mut BTreeSet<String>,
    state: &'a ParseState,
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for KeySpySeed<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.inner
            .deserialize(KeySpyDeserializer {
                inner: deserializer,
                seen: self.seen,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }
}

struct KeySpyDeserializer<'a, D> {
    inner: D,
    seen: &'a mut BTreeSet<String>,
    state: &'a ParseState,
}

macro_rules! forward_key_spy_deserializer {
    ($($method:ident),* $(,)?) => {
        $(
            fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
                self.inner
                    .$method(KeySpyVisitor {
                        inner: visitor,
                        seen: self.seen,
                        state: self.state,
                    })
                    .map_err(TrackedError::from_inner)
            }
        )*
    };
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for KeySpyDeserializer<'_, D> {
    type Error = TrackedError<D::Error>;

    forward_key_spy_deserializer!(
        deserialize_any,
        deserialize_bool,
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_i128,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
        deserialize_u128,
        deserialize_f32,
        deserialize_f64,
        deserialize_char,
        deserialize_str,
        deserialize_string,
        deserialize_bytes,
        deserialize_byte_buf,
        deserialize_option,
        deserialize_unit,
        deserialize_seq,
        deserialize_map,
        deserialize_identifier,
    );

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_unit_struct(
                name,
                KeySpyVisitor {
                    inner: visitor,
                    seen: self.seen,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_newtype_struct(
                name,
                KeySpyVisitor {
                    inner: visitor,
                    seen: self.seen,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple(
                len,
                KeySpyVisitor {
                    inner: visitor,
                    seen: self.seen,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple_struct(
                name,
                len,
                KeySpyVisitor {
                    inner: visitor,
                    seen: self.seen,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_struct(
                name,
                fields,
                KeySpyVisitor {
                    inner: visitor,
                    seen: self.seen,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_enum(
                name,
                variants,
                KeySpyVisitor {
                    inner: visitor,
                    seen: self.seen,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_any(KeySpyVisitor {
                inner: visitor,
                seen: self.seen,
                state: self.state,
            })
            .map_err(TrackedError::from_inner)
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

struct KeySpyVisitor<'a, V> {
    inner: V,
    seen: &'a mut BTreeSet<String>,
    state: &'a ParseState,
}

impl<V> KeySpyVisitor<'_, V> {
    fn check_key<E: de::Error>(&mut self, key: String) -> Result<(), E> {
        if !self.seen.insert(key) {
            self.state.record(ClassifiedError::DuplicateKey);
            return Err(E::custom("duplicate key"));
        }
        Ok(())
    }
}

impl<'de, V: Visitor<'de>> Visitor<'de> for KeySpyVisitor<'_, V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.expecting(formatter)
    }

    fn visit_str<E: de::Error>(mut self, v: &str) -> Result<Self::Value, E> {
        self.check_key(v.to_owned())?;
        self.inner
            .visit_str::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_borrowed_str<E: de::Error>(mut self, v: &'de str) -> Result<Self::Value, E> {
        self.check_key(v.to_owned())?;
        self.inner
            .visit_borrowed_str::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_string<E: de::Error>(mut self, v: String) -> Result<Self::Value, E> {
        self.check_key(v.clone())?;
        self.inner
            .visit_string::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_u64<E: de::Error>(mut self, v: u64) -> Result<Self::Value, E> {
        self.check_key(v.to_string())?;
        self.inner
            .visit_u64::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_i64<E: de::Error>(mut self, v: i64) -> Result<Self::Value, E> {
        self.check_key(v.to_string())?;
        self.inner
            .visit_i64::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_u128<E: de::Error>(mut self, v: u128) -> Result<Self::Value, E> {
        self.check_key(v.to_string())?;
        self.inner
            .visit_u128::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_i128<E: de::Error>(mut self, v: i128) -> Result<Self::Value, E> {
        self.check_key(v.to_string())?;
        self.inner
            .visit_i128::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
        self.inner
            .visit_bool::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_i8<E: de::Error>(self, v: i8) -> Result<Self::Value, E> {
        self.inner
            .visit_i8::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_i16<E: de::Error>(self, v: i16) -> Result<Self::Value, E> {
        self.inner
            .visit_i16::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_i32<E: de::Error>(self, v: i32) -> Result<Self::Value, E> {
        self.inner
            .visit_i32::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_u8<E: de::Error>(self, v: u8) -> Result<Self::Value, E> {
        self.inner
            .visit_u8::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_u16<E: de::Error>(self, v: u16) -> Result<Self::Value, E> {
        self.inner
            .visit_u16::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_u32<E: de::Error>(self, v: u32) -> Result<Self::Value, E> {
        self.inner
            .visit_u32::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_f32<E: de::Error>(self, v: f32) -> Result<Self::Value, E> {
        self.inner
            .visit_f32::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
        self.inner
            .visit_f64::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_char<E: de::Error>(self, v: char) -> Result<Self::Value, E> {
        self.inner
            .visit_char::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
        self.inner
            .visit_bytes::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_borrowed_bytes<E: de::Error>(self, v: &'de [u8]) -> Result<Self::Value, E> {
        self.inner
            .visit_borrowed_bytes::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> Result<Self::Value, E> {
        self.inner
            .visit_byte_buf::<TrackedError<E>>(v)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        self.inner
            .visit_none::<TrackedError<E>>()
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.inner
            .visit_some(KeySpyDeserializer {
                inner: deserializer,
                seen: self.seen,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        self.inner
            .visit_unit::<TrackedError<E>>()
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        self.inner
            .visit_newtype_struct(KeySpyDeserializer {
                inner: deserializer,
                seen: self.seen,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        self.inner
            .visit_enum(KeySpyEnumAccess {
                inner: data,
                seen: self.seen,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }
}

struct KeySpyEnumAccess<'a, A> {
    inner: A,
    seen: &'a mut BTreeSet<String>,
    state: &'a ParseState,
}

impl<'a, 'de, A: EnumAccess<'de>> EnumAccess<'de> for KeySpyEnumAccess<'a, A> {
    type Error = TrackedError<A::Error>;
    type Variant = TrackedVariantAccess<'a, A::Variant>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Self::Variant), Self::Error> {
        self.inner
            .variant_seed(KeySpySeed {
                inner: seed,
                seen: self.seen,
                state: self.state,
            })
            .map(|(val, variant)| {
                (
                    val,
                    TrackedVariantAccess {
                        inner: variant,
                        state: self.state,
                    },
                )
            })
            .map_err(TrackedError::from_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::{DataFormat, parse_document};
    use crate::error::ErrorCode;
    use crate::types::{
        AssetManifest, EventsSpec, RawMapSpec, RolesSpec, ScenarioManifest, TechSpec, WeatherSpec,
    };

    #[test]
    fn json_rejects_duplicate_keys_at_all_nesting_levels() {
        // 1. Struct duplicate field
        let dup_struct = r#"{
            "width": 2,
            "width": 3,
            "height": 2,
            "default_terrain": "plains",
            "default_weather_zone": "temperate"
        }"#;
        let err = parse_document::<RawMapSpec>("map.json", DataFormat::Json, dup_struct.as_bytes())
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);
        assert_eq!(err.line, Some(3));

        // 2. Doubly-nested BTreeMap (`TechSpec::national_affinities`)
        let dup_nested_tech = r#"{
            "tracks": {},
            "national_affinities": {
                "uk": { "armor": 1000, "armor": 2000 }
            }
        }"#;
        let err =
            parse_document::<TechSpec>("tech.json", DataFormat::Json, dup_nested_tech.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);
        assert!(err.line.is_some());

        // 3. Doubly-nested BTreeMap (`RolesSpec::power_roles`)
        let dup_roles = r#"{
            "staff_cycle": [],
            "power_roles": {
                "uk": {
                    "hc": { "archetype": "high_command", "command_node_id": "uk_hc" },
                    "hc": { "archetype": "high_command", "command_node_id": "uk_hc" }
                }
            }
        }"#;
        let err = parse_document::<RolesSpec>("roles.json", DataFormat::Json, dup_roles.as_bytes())
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        // 4. Internally-tagged enum (`EventEffect::GrantResources::materials`) top-level AND
        //    inside `DecisionOptionDef::effects`
        let dup_top_effect = r#"{
            "events": {
                "ev1": {
                    "one_shot": true,
                    "condition": { "kind": "turn_at_least", "turn": 1 },
                    "effects": [
                        {
                            "kind": "grant_resources",
                            "major_power": "uk",
                            "materials": { "steel": 10, "steel": 20 },
                            "fuel": 0,
                            "manpower": 0
                        }
                    ]
                }
            }
        }"#;
        let err = parse_document::<EventsSpec>(
            "events.json",
            DataFormat::Json,
            dup_top_effect.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        let dup_decision_effect = r#"{
            "events": {
                "ev1": {
                    "one_shot": true,
                    "condition": { "kind": "turn_at_least", "turn": 1 },
                    "decision_prompt": {
                        "target_major_power": "uk",
                        "prompt_key": "p",
                        "default_option_id": "opt_a",
                        "options": {
                            "opt_a": {
                                "label_key": "l",
                                "effects": [
                                    {
                                        "materials": { "steel": 1, "\u0073teel": 2 },
                                        "kind": "grant_resources",
                                        "major_power": "uk",
                                        "fuel": 0,
                                        "manpower": 0
                                    }
                                ]
                            }
                        }
                    },
                    "effects": []
                }
            }
        }"#;
        let err = parse_document::<EventsSpec>(
            "events.json",
            DataFormat::Json,
            dup_decision_effect.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        // 5. AssetManifest duplicate key
        let dup_assets = r#"{
            "asset_manifest_version": { "major": 1, "minor": 0 },
            "atlases": {
                "main": { "path": "a.png", "width": 64, "height": 64 },
                "main": { "path": "b.png", "width": 64, "height": 64 }
            }
        }"#;
        let err =
            parse_document::<AssetManifest>("assets.json", DataFormat::Json, dup_assets.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        // 6. Enum-keyed map (`WeatherZoneDef::transitions` with duplicate `Season`)
        let dup_season = r#"{
            "zones": {
                "temp": {
                    "name": "Temperate",
                    "initial_weather": "clear",
                    "transitions": {
                        "spring": [10000, 0, 0, 0],
                        "spring": [10000, 0, 0, 0]
                    }
                }
            }
        }"#;
        let err =
            parse_document::<WeatherSpec>("weather.json", DataFormat::Json, dup_season.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    #[test]
    fn json_and_toml_unknown_fields_and_non_reflection() {
        let canary = "sk_live_canary999";

        // JSON unknown field (top-level and inside internally-tagged enum)
        let json_unknown = format!(
            r#"{{
                "width": 2,
                "height": 2,
                "default_terrain": "plains",
                "default_weather_zone": "temperate",
                "{canary}": "Bearer {canary}"
            }}"#
        );
        let err =
            parse_document::<RawMapSpec>("map.json", DataFormat::Json, json_unknown.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::UnknownField);
        assert_eq!(err.line, Some(6));
        assert!(!err.to_string().contains(canary));

        let json_tagged_unknown = format!(
            r#"{{
                "events": {{
                    "ev1": {{
                        "one_shot": true,
                        "condition": {{ "kind": "turn_at_least", "turn": 1, "{canary}": true }},
                        "effects": []
                    }}
                }}
            }}"#
        );
        let err = parse_document::<EventsSpec>(
            "events.json",
            DataFormat::Json,
            json_tagged_unknown.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::UnknownField);
        assert!(err.line.is_some());
        assert!(!err.to_string().contains(canary));

        // TOML unknown field
        let toml_unknown = format!(
            "scenario_id = \"demo\"\n\
             display_name = \"Demo\"\n\
             schema_version = \"1.0\"\n\
             ruleset_version = \"1.0\"\n\
             canonical_hash_version = \"1.0\"\n\
             {canary} = \"secret\"\n\
             [calendar]\nstart_year = 1939\nstart_month = 9\nstart_day = 1\ndays_per_round = 7\nmax_rounds = 10\n\
             [files]\nmap = \"map.json\"\nweather = \"w.json\"\nfactions = \"f.json\"\nunit_types = \"u.json\"\noob = \"o.json\"\neconomy = \"e.json\"\ntech = \"t.json\"\nevents = \"ev.json\"\nroles = \"r.json\"\n"
        );
        let err = parse_document::<ScenarioManifest>(
            "scenario.toml",
            DataFormat::Toml,
            toml_unknown.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::UnknownField);
        assert_eq!(err.line, Some(6));
        assert!(!err.to_string().contains(canary));

        // TOML duplicate key (key-value and table redefinition)
        let toml_dup_kv = "width = 2\nwidth = 3\nheight = 2\ndefault_terrain = \"plains\"\ndefault_weather_zone = \"temperate\"\n";
        let err =
            parse_document::<RawMapSpec>("map.toml", DataFormat::Toml, toml_dup_kv.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);
        assert_eq!(err.line, Some(2));

        let toml_dup_table =
            "[zones.a]\nname = \"A\"\ninitial_weather = \"clear\"\n[zones.a]\nname = \"B\"\n";
        let err = parse_document::<WeatherSpec>(
            "weather.toml",
            DataFormat::Toml,
            toml_dup_table.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);
        assert!(err.line.is_some());

        // TOML type mismatch with canary value: must return ParseError without reflection
        let toml_type_err = format!(
            "width = \"{canary}\"\nheight = 2\ndefault_terrain = \"plains\"\ndefault_weather_zone = \"temperate\"\n"
        );
        let err =
            parse_document::<RawMapSpec>("map.toml", DataFormat::Toml, toml_type_err.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_eq!(err.line, Some(1));
        assert!(!err.to_string().contains(canary));

        // Trailing JSON garbage must be rejected
        let trailing = r#"{"tracks": {}, "national_affinities": {}} {"extra": 1}"#;
        let err = parse_document::<TechSpec>("tech.json", DataFormat::Json, trailing.as_bytes())
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::ParseError);

        // TOML duplicate keys inside inline tables and dotted keys
        let toml_inline_dup =
            "tracks = {}\n[national_affinities]\nuk = { armor = 100, armor = 200 }\n";
        let err =
            parse_document::<TechSpec>("tech.toml", DataFormat::Toml, toml_inline_dup.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        let toml_dotted_dup =
            "tracks = {}\nnational_affinities.uk.armor = 100\nnational_affinities.uk.armor = 200\n";
        let err =
            parse_document::<TechSpec>("tech.toml", DataFormat::Toml, toml_dotted_dup.as_bytes())
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        // TOML unknown field inside an internally-tagged enum
        let toml_tagged_unknown = format!(
            "[events.ev1]\n\
             one_shot = true\n\
             [events.ev1.condition]\n\
             kind = \"turn_at_least\"\n\
             turn = 1\n\
             {canary} = true\n"
        );
        let err = parse_document::<EventsSpec>(
            "events.toml",
            DataFormat::Toml,
            toml_tagged_unknown.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::UnknownField);
        assert!(!err.to_string().contains(canary));
    }

    #[test]
    fn manifest_gate_and_pack_files_validation_behavior() {
        use std::collections::BTreeMap;

        use super::load_from_pack_source;
        use crate::source::PackSource;

        // Missing manifest
        let empty = PackSource::from_verified_files(BTreeMap::new());
        assert_eq!(
            load_from_pack_source(empty).unwrap_err().code,
            ErrorCode::MissingManifest
        );

        // Ambiguous manifest (both scenario.toml and scenario.json)
        let mut both = BTreeMap::new();
        both.insert("scenario.toml".to_owned(), b"{}".to_vec());
        both.insert("scenario.json".to_owned(), b"{}".to_vec());
        assert_eq!(
            load_from_pack_source(PackSource::from_verified_files(both))
                .unwrap_err()
                .code,
            ErrorCode::AmbiguousManifest
        );

        // Version mismatch
        let bad_ver = r#"{
            "scenario_id": "demo",
            "display_name": "Demo",
            "schema_version": "2.0",
            "ruleset_version": "1.0",
            "canonical_hash_version": "1.0",
            "calendar": { "start_year": 1939, "start_month": 9, "start_day": 1, "days_per_round": 7, "max_rounds": 10 },
            "files": {
                "map": "map.json", "weather": "w.json", "factions": "f.json",
                "unit_types": "u.json", "oob": "o.json", "economy": "e.json",
                "tech": "t.json", "events": "ev.json", "roles": "r.json"
            }
        }"#;
        let mut files = BTreeMap::new();
        files.insert("scenario.json".to_owned(), bad_ver.as_bytes().to_vec());
        let err = load_from_pack_source(PackSource::from_verified_files(files)).unwrap_err();
        assert_eq!(err.code, ErrorCode::VersionMismatch);
        assert_eq!(err.field_path.as_deref(), Some("schema_version"));

        // Invalid path in PackFiles must NOT reflect canary URL in ScenarioError.file
        let canary = "https://user:sk-canary-url@host/v1";
        let bad_path_manifest = bad_ver
            .replace("\"2.0\"", "\"1.0\"")
            .replace("\"map.json\"", &format!("\"{canary}\""));
        let mut files = BTreeMap::new();
        files.insert(
            "scenario.json".to_owned(),
            bad_path_manifest.as_bytes().to_vec(),
        );
        let err = load_from_pack_source(PackSource::from_verified_files(files)).unwrap_err();
        assert_eq!(err.code, ErrorCode::PathInvalid);
        assert_eq!(err.file.as_deref(), Some("scenario.json"));
        assert_eq!(err.field_path.as_deref(), Some("files.map"));
        assert!(!err.to_string().contains("sk-canary-url"));

        // Unsupported extension (.yaml) in PackFiles
        let yaml_manifest = bad_ver
            .replace("\"2.0\"", "\"1.0\"")
            .replace("\"map.json\"", "\"map.yaml\"");
        let mut files = BTreeMap::new();
        files.insert(
            "scenario.json".to_owned(),
            yaml_manifest.as_bytes().to_vec(),
        );
        let err = load_from_pack_source(PackSource::from_verified_files(files)).unwrap_err();
        assert_eq!(err.code, ErrorCode::UnsupportedFormat);
        assert_eq!(err.field_path.as_deref(), Some("files.map"));
    }
}

//! Scenario loader orchestration, manifest version gates, and recursive unique-key parsing.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;

use serde::de::{
    self, DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess,
    VariantAccess, Visitor,
};

use crate::error::{ErrorCode, ScenarioError};
#[cfg(not(target_arch = "wasm32"))]
use crate::source::{MANIFEST_JSON, MANIFEST_TOML};
use crate::source::{PackSource, validate_rel_path};
use crate::types::{
    AssetManifest, EventsSpec, FactionsSpec, LoadedScenario, OobSpec, PackFiles, PackMetadata,
    RawEconomySpec, RawMapSpec, RolesSpec, ScenarioManifest, TechSpec, UnitTypesSpec, WeatherSpec,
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

/// Validated pack-relative module path paired with its detected `.json`/`.toml` wire format.
struct ResolvedModule {
    path: String,
    format: DataFormat,
}

/// All validated module paths and wire formats declared by a scenario manifest's `files` table.
struct ResolvedPackModules {
    manifest_path: String,
    map: ResolvedModule,
    weather: ResolvedModule,
    factions: ResolvedModule,
    unit_types: ResolvedModule,
    oob: ResolvedModule,
    economy: ResolvedModule,
    tech: ResolvedModule,
    events: ResolvedModule,
    roles: ResolvedModule,
    assets: Option<ResolvedModule>,
}

/// Target-agnostic `.openhex` / `.zip` byte buffer loader.
pub(crate) fn load_from_zip_bytes(archive_bytes: &[u8]) -> Result<LoadedScenario, ScenarioError> {
    let mut gated_manifest: Option<(String, ScenarioManifest)> = None;
    let mut source = PackSource::from_zip_bytes_with_manifest_gate(
        archive_bytes,
        |manifest_path, manifest_bytes| {
            let manifest = parse_and_gate_manifest(manifest_path, manifest_bytes)?;
            gated_manifest = Some((manifest_path.to_owned(), manifest));
            Ok(())
        },
    )?;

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
#[cfg(not(target_arch = "wasm32"))]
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

/// Resolves declared module paths, parses and evicts each domain module, validates and normalizes
/// the full scenario graph, and computes the canonical bundle digest.
fn load_with_parsed_manifest(
    mut source: PackSource,
    manifest_path: String,
    manifest: ScenarioManifest,
) -> Result<LoadedScenario, ScenarioError> {
    let resolved_modules = resolve_pack_modules(manifest_path, &manifest.files)?;
    let metadata = PackMetadata {
        display_name: manifest.display_name.clone(),
        license: manifest.license.clone(),
        attribution: manifest.attribution.clone(),
    };

    let raw_domain_data = parse_pack_modules(&mut source, manifest, resolved_modules)?;
    let (bundle, validated_assets, warnings) =
        validate::validate_and_normalize(raw_domain_data, &mut source)?;
    let bundle_hash = hash::compute_bundle_hash(&bundle)?;

    Ok(LoadedScenario {
        bundle,
        bundle_hash,
        metadata,
        assets: validated_assets,
        warnings,
    })
}

/// Validates every relative module path declared in `pack_files`, verifying `.json`/`.toml`
/// extensions and rejecting duplicate module targets across all slots including the manifest.
fn resolve_pack_modules(
    manifest_path: String,
    pack_files: &PackFiles,
) -> Result<ResolvedPackModules, ScenarioError> {
    let mut seen_module_paths: BTreeSet<String> = BTreeSet::new();
    seen_module_paths.insert(manifest_path.clone());

    let map = resolve_module_path(
        &manifest_path,
        &pack_files.map,
        "files.map",
        &mut seen_module_paths,
    )?;
    let weather = resolve_module_path(
        &manifest_path,
        &pack_files.weather,
        "files.weather",
        &mut seen_module_paths,
    )?;
    let factions = resolve_module_path(
        &manifest_path,
        &pack_files.factions,
        "files.factions",
        &mut seen_module_paths,
    )?;
    let unit_types = resolve_module_path(
        &manifest_path,
        &pack_files.unit_types,
        "files.unit_types",
        &mut seen_module_paths,
    )?;
    let oob = resolve_module_path(
        &manifest_path,
        &pack_files.oob,
        "files.oob",
        &mut seen_module_paths,
    )?;
    let economy = resolve_module_path(
        &manifest_path,
        &pack_files.economy,
        "files.economy",
        &mut seen_module_paths,
    )?;
    let tech = resolve_module_path(
        &manifest_path,
        &pack_files.tech,
        "files.tech",
        &mut seen_module_paths,
    )?;
    let events = resolve_module_path(
        &manifest_path,
        &pack_files.events,
        "files.events",
        &mut seen_module_paths,
    )?;
    let roles = resolve_module_path(
        &manifest_path,
        &pack_files.roles,
        "files.roles",
        &mut seen_module_paths,
    )?;
    let assets = match pack_files.assets.as_deref() {
        Some(raw_assets_path) => Some(resolve_module_path(
            &manifest_path,
            raw_assets_path,
            "files.assets",
            &mut seen_module_paths,
        )?),
        None => None,
    };

    Ok(ResolvedPackModules {
        manifest_path,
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
    })
}

/// Evicts and parses every domain module from `source` in deterministic order (`REV-054`).
fn parse_pack_modules(
    source: &mut PackSource,
    manifest: ScenarioManifest,
    modules: ResolvedPackModules,
) -> Result<RawDomainData, ScenarioError> {
    let manifest_path = modules.manifest_path;

    let map: RawMapSpec = take_and_parse(source, &manifest_path, &modules.map, "files.map")?;
    if map.hex_overrides.len() > MAX_HEX_COUNT {
        return Err(ScenarioError::new(
            ErrorCode::SizeLimitExceeded,
            "map hex_overrides count exceeds MAX_HEX_COUNT",
        )
        .with_file(modules.map.path)
        .with_field_path("hex_overrides"));
    }

    let weather: WeatherSpec =
        take_and_parse(source, &manifest_path, &modules.weather, "files.weather")?;
    let factions: FactionsSpec =
        take_and_parse(source, &manifest_path, &modules.factions, "files.factions")?;
    let unit_types: UnitTypesSpec = take_and_parse(
        source,
        &manifest_path,
        &modules.unit_types,
        "files.unit_types",
    )?;
    let oob: OobSpec = take_and_parse(source, &manifest_path, &modules.oob, "files.oob")?;
    let economy: RawEconomySpec =
        take_and_parse(source, &manifest_path, &modules.economy, "files.economy")?;
    let tech: TechSpec = take_and_parse(source, &manifest_path, &modules.tech, "files.tech")?;
    let events: EventsSpec =
        take_and_parse(source, &manifest_path, &modules.events, "files.events")?;
    let roles: RolesSpec = take_and_parse(source, &manifest_path, &modules.roles, "files.roles")?;

    let (assets_path, assets) = match modules.assets {
        Some(assets_module) => {
            let parsed_assets: AssetManifest =
                take_and_parse(source, &manifest_path, &assets_module, "files.assets")?;
            (Some(assets_module.path), Some(parsed_assets))
        }
        None => (None, None),
    };

    let paths = NormalizedPackPaths {
        manifest: manifest_path,
        map: modules.map.path,
        weather: modules.weather.path,
        factions: modules.factions.path,
        unit_types: modules.unit_types.path,
        oob: modules.oob.path,
        economy: modules.economy.path,
        tech: modules.tech.path,
        events: modules.events.path,
        roles: modules.roles.path,
        assets: assets_path,
    };

    Ok(RawDomainData {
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
    })
}

/// Validates a `PackFiles` relative path and its `.json`/`.toml` extension without ever echoing
/// rejected input into `ScenarioError.file` (`REV-048`, `REV-071`).
fn resolve_module_path(
    manifest_path: &str,
    raw_path: &str,
    field_slot: &'static str,
    seen_module_paths: &mut BTreeSet<String>,
) -> Result<ResolvedModule, ScenarioError> {
    let normalized_path = validate_rel_path(raw_path).map_err(|_| {
        ScenarioError::from_code(ErrorCode::PathInvalid)
            .with_file(manifest_path)
            .with_field_path(field_slot)
    })?;

    let format = detect_data_format(&normalized_path).ok_or_else(|| {
        ScenarioError::new(
            ErrorCode::UnsupportedFormat,
            "scenario data file must have a .json or .toml extension",
        )
        .with_file(manifest_path)
        .with_field_path(field_slot)
    })?;

    if !seen_module_paths.insert(normalized_path.clone()) {
        return Err(ScenarioError::new(
            ErrorCode::ValidationFailed,
            "pack files entry duplicates another module path",
        )
        .with_file(manifest_path)
        .with_field_path(field_slot));
    }

    Ok(ResolvedModule {
        path: normalized_path,
        format,
    })
}

/// Evicts the byte buffer for `module` from `source` and parses it strictly into `T`.
fn take_and_parse<T: DeserializeOwned>(
    source: &mut PackSource,
    manifest_path: &str,
    module: &ResolvedModule,
    field_slot: &'static str,
) -> Result<T, ScenarioError> {
    let Some(module_bytes) = source.take(&module.path) else {
        return Err(ScenarioError::new(
            ErrorCode::ValidationFailed,
            "referenced scenario module file is missing from pack",
        )
        .with_file(manifest_path)
        .with_field_path(field_slot));
    };
    parse_document(&module.path, module.format, &module_bytes)
}

/// Classifies a validated pack-relative filename by its case-insensitive `.json`/`.toml` suffix.
fn detect_data_format(normalized_path: &str) -> Option<DataFormat> {
    let file_name = normalized_path.rsplit('/').next()?;
    let (stem, extension) = file_name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    if extension.eq_ignore_ascii_case("json") {
        Some(DataFormat::Json)
    } else if extension.eq_ignore_ascii_case("toml") {
        Some(DataFormat::Toml)
    } else {
        None
    }
}

/// Parses a single JSON or TOML document with global recursive unique-key enforcement (`REV-053`)
/// and strictly non-reflecting structured error classification (`REV-020`, `REV-028`, `REV-071`).
fn parse_document<T: DeserializeOwned>(
    file_path: &str,
    format: DataFormat,
    document_bytes: &[u8],
) -> Result<T, ScenarioError> {
    let document_text = std::str::from_utf8(document_bytes).map_err(|_| {
        ScenarioError::new(
            ErrorCode::ParseError,
            "scenario data file is not valid UTF-8",
        )
        .with_file(file_path)
    })?;

    match format {
        DataFormat::Json => parse_json_unique(file_path, document_text),
        DataFormat::Toml => parse_toml_strict(file_path, document_text),
    }
}

fn parse_json_unique<T: DeserializeOwned>(
    file_path: &str,
    document_text: &str,
) -> Result<T, ScenarioError> {
    let state = ParseState::default();
    let mut deserializer = serde_json::Deserializer::from_str(document_text);
    match T::deserialize(TrackedDeserializer::new(&mut deserializer, &state)) {
        Ok(parsed_value) => {
            deserializer
                .end()
                .map_err(|json_err| map_json_error(file_path, &json_err, &state))?;
            Ok(parsed_value)
        }
        Err(tracked_err) => {
            let json_err = tracked_err.into_inner_recording(&state);
            Err(map_json_error(file_path, &json_err, &state))
        }
    }
}

fn parse_toml_strict<T: DeserializeOwned>(
    file_path: &str,
    document_text: &str,
) -> Result<T, ScenarioError> {
    let state = ParseState::default();
    let deserializer = toml::Deserializer::parse(document_text)
        .map_err(|toml_err| map_toml_error(file_path, document_text, &toml_err, &state))?;
    match T::deserialize(TrackedDeserializer::new(deserializer, &state)) {
        Ok(parsed_value) => Ok(parsed_value),
        Err(tracked_err) => {
            let toml_err = tracked_err.into_inner_recording(&state);
            Err(map_toml_error(file_path, document_text, &toml_err, &state))
        }
    }
}

fn map_json_error(
    file_path: &str,
    json_err: &serde_json::Error,
    state: &ParseState,
) -> ScenarioError {
    let error_code = match state.kind() {
        Some(ClassifiedError::DuplicateKey) => ErrorCode::DuplicateKey,
        Some(ClassifiedError::UnknownField) => ErrorCode::UnknownField,
        None => ErrorCode::ParseError,
    };
    let line = non_zero_u32(json_err.line());
    let column = non_zero_u32(json_err.column());
    ScenarioError::from_code(error_code)
        .with_file(file_path)
        .with_location(line, column)
}

fn map_toml_error(
    file_path: &str,
    input_text: &str,
    toml_err: &toml::de::Error,
    state: &ParseState,
) -> ScenarioError {
    // Classify strictly into fixed `ErrorCode` variants; NEVER copy a single byte of
    // `toml_err.message()` into `ScenarioError` (`REV-028`, `REV-071`).
    let error_code = match state.kind() {
        Some(ClassifiedError::DuplicateKey) => ErrorCode::DuplicateKey,
        Some(ClassifiedError::UnknownField) => ErrorCode::UnknownField,
        None => {
            if toml_err.message().starts_with("duplicate key") {
                ErrorCode::DuplicateKey
            } else {
                ErrorCode::ParseError
            }
        }
    };
    let (line, column) = match toml_err.span() {
        Some(span) => byte_offset_to_line_col(input_text, span.start),
        None => (None, None),
    };
    ScenarioError::from_code(error_code)
        .with_file(file_path)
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
fn byte_offset_to_line_col(input_text: &str, byte_offset: usize) -> (Option<u32>, Option<u32>) {
    let mut boundary = byte_offset.min(input_text.len());
    while boundary > 0 && !input_text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    let Some(prefix) = input_text.get(..boundary) else {
        return (None, None);
    };
    let mut line: u32 = 1;
    let mut column: u32 = 1;
    for ch in prefix.chars() {
        if ch == '\n' {
            line = line.saturating_add(1);
            column = 1;
        } else {
            column = column.saturating_add(1);
        }
    }
    (Some(line), Some(column))
}

// ============================================================================
// Global Recursive Unique-Key & Error-Classifying Deserializer (`REV-020`, `REV-053`)
// ============================================================================

/// High-level error classification recorded out-of-band so `serde_json` / `toml` error text
/// never needs to be inspected or reflected to classify `DuplicateKey` and `UnknownField`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClassifiedError {
    DuplicateKey,
    UnknownField,
}

/// Shared single-assignment parse-error latch for a single document deserialization pass.
#[derive(Default)]
struct ParseState {
    kind: Cell<Option<ClassifiedError>>,
}

impl ParseState {
    /// Records the first classified error encountered, preserving root cause across unwinding.
    fn record(&self, kind: ClassifiedError) {
        if self.kind.get().is_none() {
            self.kind.set(Some(kind));
        }
    }

    fn kind(&self) -> Option<ClassifiedError> {
        self.kind.get()
    }
}

/// `serde::de::Error` adapter that tags `unknown_field` and `duplicate_field` calls without
/// altering the underlying format deserializer's line/column span.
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
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.fmt(formatter)
    }
}

impl<E: std::error::Error> std::error::Error for TrackedError<E> {}

impl<E: de::Error> de::Error for TrackedError<E> {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self::from_inner(E::custom(message))
    }

    fn invalid_type(unexpected: de::Unexpected<'_>, expected: &dyn de::Expected) -> Self {
        Self::from_inner(E::invalid_type(unexpected, expected))
    }

    fn invalid_value(unexpected: de::Unexpected<'_>, expected: &dyn de::Expected) -> Self {
        Self::from_inner(E::invalid_value(unexpected, expected))
    }

    fn invalid_length(length: usize, expected: &dyn de::Expected) -> Self {
        Self::from_inner(E::invalid_length(length, expected))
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

/// Recursive `Deserializer` wrapper that intercepts every nested map, sequence, enum, and
/// internally-tagged enum buffer to enforce unique keys and classify unknown-field errors.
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
        length: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple(
                length,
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
        length: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple_struct(
                name,
                length,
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
        // Route through `deserialize_any` so `serde_json` cannot fast-skip nested maps without
        // passing through `TrackedVisitor::visit_map` for duplicate-key checking.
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
            fn $method<E: de::Error>(self, value: $ty) -> Result<Self::Value, E> {
                self.inner
                    .$method::<TrackedError<E>>(value)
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
                seen_keys: BTreeSet::new(),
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
    seen_keys: BTreeSet<String>,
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
                seen_keys: &mut self.seen_keys,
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
        key_seed: K,
        value_seed: V,
    ) -> Result<Option<(K::Value, V::Value)>, Self::Error> {
        match self.next_key_seed(key_seed)? {
            Some(key) => {
                let value = self.next_value_seed(value_seed)?;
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
            .map(|(variant_value, variant)| {
                (
                    variant_value,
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
        length: usize,
        visitor: Vis,
    ) -> Result<Vis::Value, Self::Error> {
        self.inner
            .tuple_variant(
                length,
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
    seen_keys: &'a mut BTreeSet<String>,
    state: &'a ParseState,
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for KeySpySeed<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        self.inner
            .deserialize(KeySpyDeserializer {
                inner: deserializer,
                seen_keys: self.seen_keys,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }
}

struct KeySpyDeserializer<'a, D> {
    inner: D,
    seen_keys: &'a mut BTreeSet<String>,
    state: &'a ParseState,
}

macro_rules! forward_key_spy_deserializer {
    ($($method:ident),* $(,)?) => {
        $(
            fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
                self.inner
                    .$method(KeySpyVisitor {
                        inner: visitor,
                        seen_keys: self.seen_keys,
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
                    seen_keys: self.seen_keys,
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
                    seen_keys: self.seen_keys,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        length: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple(
                length,
                KeySpyVisitor {
                    inner: visitor,
                    seen_keys: self.seen_keys,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        length: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_tuple_struct(
                name,
                length,
                KeySpyVisitor {
                    inner: visitor,
                    seen_keys: self.seen_keys,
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
                    seen_keys: self.seen_keys,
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
                    seen_keys: self.seen_keys,
                    state: self.state,
                },
            )
            .map_err(TrackedError::from_inner)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.inner
            .deserialize_any(KeySpyVisitor {
                inner: visitor,
                seen_keys: self.seen_keys,
                state: self.state,
            })
            .map_err(TrackedError::from_inner)
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

/// Intercepts every parsed map/table key (strings, all signed/unsigned integer widths, booleans,
/// and characters) so canonical duplicates such as TOML `"1"`, `"01"`, and `"+1"` in integer-keyed
/// maps are rejected deterministically with `ErrorCode::DuplicateKey`.
struct KeySpyVisitor<'a, V> {
    inner: V,
    seen_keys: &'a mut BTreeSet<String>,
    state: &'a ParseState,
}

impl<V> KeySpyVisitor<'_, V> {
    fn check_key<E: de::Error>(&mut self, canonical_key: String) -> Result<(), E> {
        if !self.seen_keys.insert(canonical_key) {
            self.state.record(ClassifiedError::DuplicateKey);
            return Err(E::custom("duplicate key"));
        }
        Ok(())
    }
}

macro_rules! forward_key_spy_tracked_prim {
    ($($method:ident($ty:ty)),* $(,)?) => {
        $(
            fn $method<E: de::Error>(mut self, value: $ty) -> Result<Self::Value, E> {
                self.check_key(value.to_string())?;
                self.inner
                    .$method::<TrackedError<E>>(value)
                    .map_err(|err| err.into_inner_recording(self.state))
            }
        )*
    };
}

impl<'de, V: Visitor<'de>> Visitor<'de> for KeySpyVisitor<'_, V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.expecting(formatter)
    }

    fn visit_str<E: de::Error>(mut self, value: &str) -> Result<Self::Value, E> {
        self.check_key(value.to_owned())?;
        self.inner
            .visit_str::<TrackedError<E>>(value)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_borrowed_str<E: de::Error>(mut self, value: &'de str) -> Result<Self::Value, E> {
        self.check_key(value.to_owned())?;
        self.inner
            .visit_borrowed_str::<TrackedError<E>>(value)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_string<E: de::Error>(mut self, value: String) -> Result<Self::Value, E> {
        self.check_key(value.clone())?;
        self.inner
            .visit_string::<TrackedError<E>>(value)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    forward_key_spy_tracked_prim!(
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
        visit_char(char),
    );

    fn visit_f32<E: de::Error>(self, value: f32) -> Result<Self::Value, E> {
        self.inner
            .visit_f32::<TrackedError<E>>(value)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        self.inner
            .visit_f64::<TrackedError<E>>(value)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
        self.inner
            .visit_bytes::<TrackedError<E>>(value)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_borrowed_bytes<E: de::Error>(self, value: &'de [u8]) -> Result<Self::Value, E> {
        self.inner
            .visit_borrowed_bytes::<TrackedError<E>>(value)
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_byte_buf<E: de::Error>(self, value: Vec<u8>) -> Result<Self::Value, E> {
        self.inner
            .visit_byte_buf::<TrackedError<E>>(value)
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
                seen_keys: self.seen_keys,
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
                seen_keys: self.seen_keys,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        self.inner
            .visit_enum(KeySpyEnumAccess {
                inner: data,
                seen_keys: self.seen_keys,
                state: self.state,
            })
            .map_err(|err| err.into_inner_recording(self.state))
    }
}

struct KeySpyEnumAccess<'a, A> {
    inner: A,
    seen_keys: &'a mut BTreeSet<String>,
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
                seen_keys: self.seen_keys,
                state: self.state,
            })
            .map(|(variant_value, variant)| {
                (
                    variant_value,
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
    use std::collections::BTreeMap;

    use super::{DataFormat, parse_document};
    use crate::error::ErrorCode;

    #[test]
    fn key_spy_rejects_duplicate_small_int_bool_and_char_keys() {
        // TOML accepts distinct raw string keys `"1"`, `"01"`, `"+1"` at the syntax level, so
        // `KeySpyVisitor::visit_u32` (and sibling integer/bool/char visitors) must catch the
        // canonical numeric collision and report `ErrorCode::DuplicateKey`.
        let toml_leading_zero = "\"1\" = 10\n\"01\" = 20\n";
        let err = parse_document::<BTreeMap<u32, u32>>(
            "ints.toml",
            DataFormat::Toml,
            toml_leading_zero.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        let toml_plus_sign = "\"1\" = 10\n\"+1\" = 30\n";
        let err = parse_document::<BTreeMap<u32, u32>>(
            "ints.toml",
            DataFormat::Toml,
            toml_plus_sign.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        let toml_all_three = "\"1\" = 10\n\"01\" = 20\n\"+1\" = 30\n";
        let err = parse_document::<BTreeMap<u32, u32>>(
            "ints.toml",
            DataFormat::Toml,
            toml_all_three.as_bytes(),
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateKey);

        // Verify all smaller signed and unsigned integer widths are tracked too.
        let toml_i8_dup = "\"7\" = 1\n\"+7\" = 2\n";
        assert_eq!(
            parse_document::<BTreeMap<i8, u32>>(
                "i8.toml",
                DataFormat::Toml,
                toml_i8_dup.as_bytes()
            )
            .unwrap_err()
            .code,
            ErrorCode::DuplicateKey
        );
        assert_eq!(
            parse_document::<BTreeMap<i16, u32>>(
                "i16.toml",
                DataFormat::Toml,
                toml_i8_dup.as_bytes()
            )
            .unwrap_err()
            .code,
            ErrorCode::DuplicateKey
        );
        assert_eq!(
            parse_document::<BTreeMap<i32, u32>>(
                "i32.toml",
                DataFormat::Toml,
                toml_i8_dup.as_bytes()
            )
            .unwrap_err()
            .code,
            ErrorCode::DuplicateKey
        );
        assert_eq!(
            parse_document::<BTreeMap<u8, u32>>(
                "u8.toml",
                DataFormat::Toml,
                toml_i8_dup.as_bytes()
            )
            .unwrap_err()
            .code,
            ErrorCode::DuplicateKey
        );
        assert_eq!(
            parse_document::<BTreeMap<u16, u32>>(
                "u16.toml",
                DataFormat::Toml,
                toml_i8_dup.as_bytes()
            )
            .unwrap_err()
            .code,
            ErrorCode::DuplicateKey
        );

        // Verify JSON duplicate bool and char map keys are rejected cleanly as well.
        let json_bool_dup = r#"{"true": 1, "true": 2}"#;
        assert_eq!(
            parse_document::<BTreeMap<bool, u32>>(
                "bools.json",
                DataFormat::Json,
                json_bool_dup.as_bytes()
            )
            .unwrap_err()
            .code,
            ErrorCode::DuplicateKey
        );
        let json_char_dup = r#"{"a": 1, "\u0061": 2}"#;
        assert_eq!(
            parse_document::<BTreeMap<char, u32>>(
                "chars.json",
                DataFormat::Json,
                json_char_dup.as_bytes()
            )
            .unwrap_err()
            .code,
            ErrorCode::DuplicateKey
        );
    }
}

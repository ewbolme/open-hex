//! Static structural, referential, graph, asset-manifest, PNG `IHDR`, and stray-file validator
//! plus canonical pre-hash normalization (`INV-1`..`INV-4`).

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{AssetOverrideSection, ErrorCode, ScenarioError, ScenarioWarning};
use crate::source::{PackSource, ROOT_METADATA_ALLOWLIST, validate_rel_path};
use crate::types::{
    AssetManifest, AtlasDef, AttachmentId, CANONICAL_STAMP_KEYS, CanonicalHexOverride,
    CommandNodeDef, CommandNodeId, CommandNodeKind, ConditionExpr, ConvoyRouteDef, ConvoyRouteId,
    DecisionSpec, DepositDef, DepositPlacement, EconomySpec, EventEffect, EventsSpec, FactionsSpec,
    FactoryRules, FixedAttachmentPlacement, HexCoord, HexDef, HexDir, HexId, HexOverride,
    MajorPowerId, MapBundle, MaterialMap, MinorNationId, MobilizationUnitDef, NationEconomyInit,
    NationId, OobSpec, PlayableSide, RawEconomySpec, RawMapSpec, RoleArchetype, RolesSpec,
    ScenarioBundle, ScenarioManifest, ScenarioMeta, SeaZoneDef, SeaZoneId, Season, ShipId, SideDef,
    SideId, SpriteRef, StaffStagePhase, StageId, TechSpec, TechTrackId, TerrainType, UnitTypeId,
    UnitTypesSpec, ValidatedAssets, WeatherSpec, WeatherZoneId, odd_q_neighbors,
};
use crate::{
    CANONICAL_HASH_VERSION, MAX_EVENT_CONDITION_DEPTH, MAX_HEX_COUNT, MAX_MAJOR_POWERS,
    MAX_PNG_DIMENSION, MAX_STAFF_STAGES, MAX_TECH_AFFINITY_BPS, MAX_THEATERS_PER_POWER,
    RULESET_VERSION, SCHEMA_VERSION, SUPPORTED_ASSET_MANIFEST_MAJOR, is_valid_scenario_id,
};

/// Maximum basis-point value (100.00%).
const MAX_BPS: u16 = 10_000;
/// Minimum allowed basis-point adjustment delta (-100.00%).
const MIN_DELTA_BPS: i16 = -10_000;
/// Maximum allowed basis-point adjustment delta (+100.00%).
const MAX_DELTA_BPS: i16 = 10_000;
/// Minimum allowed proleptic Gregorian calendar year (`REV-073`).
const MIN_CALENDAR_YEAR: i32 = 1;
/// Maximum allowed proleptic Gregorian calendar year (`REV-073`).
const MAX_CALENDAR_YEAR: i32 = 9_999;
/// Maximum UTF-8 byte length for short display names, keys, flags, and atlas keys (`REV-055`).
const MAX_SHORT_TEXT_BYTES: usize = 256;
/// Maximum UTF-8 byte length for optional `license` and `attribution` metadata (`REV-055`).
const MAX_METADATA_TEXT_BYTES: usize = 1_024;
/// Maximum hex count as `u32` (safe on both 32-bit `wasm32` and 64-bit native).
const MAX_HEX_COUNT_U32: u32 = MAX_HEX_COUNT as u32;

/// Validated pack-relative file paths for all parsed scenario modules (used for error attribution
/// and stray-file allowlisting).
#[derive(Debug, Clone)]
pub(crate) struct NormalizedPackPaths {
    pub manifest: String,
    pub map: String,
    pub weather: String,
    pub factions: String,
    pub unit_types: String,
    pub oob: String,
    pub economy: String,
    pub tech: String,
    pub events: String,
    pub roles: String,
    pub assets: Option<String>,
}

/// Raw parsed scenario modules handed from `loader` to `validate_and_normalize`.
#[derive(Debug, Clone)]
pub(crate) struct RawDomainData {
    pub paths: NormalizedPackPaths,
    pub manifest: ScenarioManifest,
    pub map: RawMapSpec,
    pub weather: WeatherSpec,
    pub factions: FactionsSpec,
    pub unit_types: UnitTypesSpec,
    pub oob: OobSpec,
    pub economy: RawEconomySpec,
    pub tech: TechSpec,
    pub events: EventsSpec,
    pub roles: RolesSpec,
    pub assets: Option<AssetManifest>,
}

/// Unit combat domain resolved from [`UnitTypesSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnitDomain {
    Ground,
    Naval,
    Air,
}

/// Character hygiene policy distinguishing human-readable display strings from machine-matched
/// identifier, key, or flag strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StringPolicy {
    /// Human-readable display prose (allows `U+200C` ZWNJ / `U+200D` ZWJ for non-Latin scripts).
    Display,
    /// Machine-matched key, flag, or atlas identifier (also rejects `U+200C` ZWNJ and `U+200D` ZWJ).
    Key,
}

/// Returns `true` if `value` satisfies the machine-matched key/flag string hygiene policy.
pub(crate) fn is_valid_key_string(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= MAX_SHORT_TEXT_BYTES
        && !value.chars().any(is_disallowed_key_char)
}

/// Validates a [`ScenarioBundle`] read-only against all domain rules and canonical normalization
/// invariants without mutating `bundle`.
pub(crate) fn validate_canonical_bundle(bundle: &ScenarioBundle) -> Result<(), ScenarioError> {
    // 1. Version pins, scenario_id, and Gregorian calendar.
    validate_scenario_meta(&bundle.meta, "scenario")?;

    // 2. Weather zones.
    validate_weather(&bundle.weather, "weather")?;

    // 3. Factions structural validation (strict canonical: zero-bps alignments rejected).
    let neutral_sides = validate_sides(&bundle.factions.sides, "factions")?;
    validate_major_powers(&bundle.factions, "factions")?;
    validate_minor_nations_readonly(&bundle.factions, &neutral_sides, true, "factions")?;

    // 4. Canonical sparse map validation (bounds, sea zones, no-op/default override rejection, edges/ports).
    validate_canonical_map(&bundle.map, &bundle.weather, &bundle.factions, "map")?;

    // 5. Factions map-dependent checks (capital ownership, spawnable_midgame zero owned hexes).
    validate_factions_against_map(&bundle.factions, &bundle.map, "factions", "map")?;

    // 6. Tech tracks, affinities, and initial tiers (strict canonical: zero/empty maps rejected).
    validate_tech_readonly(&bundle.tech, &bundle.factions, true, "tech")?;

    // 7. Unit types (strict canonical: zero material entries rejected).
    validate_unit_types_readonly(&bundle.unit_types, &bundle.tech, true, "unit_types")?;

    // 8. Command trees (strict 3-tier hierarchy + FieldHq uniform basing).
    let command_index = validate_command_trees(&bundle.oob, &bundle.map, &bundle.factions, "oob")?;

    // 9. Factions aligned-minor default_command_node_id bindings.
    validate_factions_command_bindings(&bundle.factions, &bundle.oob.command_nodes, "factions")?;

    // 10. OOB active placements, sorted fixed attachments, and canonical minor mobilization rosters.
    validate_ground_units(
        &bundle.oob,
        &bundle.map,
        &bundle.factions,
        &bundle.unit_types,
        "oob",
    )?;
    let mut seen_ship_ids = validate_port_ships(
        &bundle.oob,
        &bundle.map,
        &bundle.factions,
        &bundle.unit_types,
        "oob",
    )?;
    validate_task_forces(
        &bundle.oob,
        &mut seen_ship_ids,
        &bundle.map,
        &bundle.factions,
        &bundle.unit_types,
        "oob",
    )?;
    validate_air_wings(
        &bundle.oob,
        &bundle.map,
        &bundle.factions,
        &bundle.unit_types,
        "oob",
    )?;
    validate_fixed_attachments_readonly(
        &bundle.oob.fixed_attachments,
        &bundle.map,
        &bundle.factions,
        true,
        "oob",
    )?;
    validate_minor_mobilization_readonly(
        &bundle.oob.minor_mobilization_forces,
        &bundle.map,
        &bundle.factions,
        &bundle.unit_types,
        true,
        "oob",
    )?;

    // 11. Economy stockpiles, factory rules, canonical deposits, and convoy routes.
    validate_initial_stockpiles_readonly(
        &bundle.economy.initial_stockpiles,
        &bundle.factions,
        true,
        "economy",
    )?;
    validate_factory_rules_readonly(&bundle.economy.factory_rules, true, "economy")?;
    validate_canonical_deposits(&bundle.economy.deposit_hexes, &bundle.map, "economy")?;
    validate_convoy_routes_readonly(
        &bundle.economy.convoy_routes,
        &bundle.map,
        &bundle.factions,
        true,
        "economy",
    )?;

    // 12. Declarative events (strict canonical: TransferHexes sorted/unique, GrantResources zero-stripped).
    validate_events_readonly(
        &bundle.events,
        &bundle.map,
        &bundle.factions,
        &bundle.unit_types,
        &bundle.oob.command_nodes,
        true,
        "events",
    )?;

    // 13. LLM staff topology.
    validate_roles(&bundle.roles, &bundle.factions, &command_index, "roles")?;

    Ok(())
}

/// Runs all §2.3/§2.4 static validations, canonical normalizations, PNG `IHDR` verification,
/// and post-asset stray-file checks (`REV-087`), moving verified PNG blobs out of `source`.
pub(crate) fn validate_and_normalize(
    raw: RawDomainData,
    source: &mut PackSource,
) -> Result<
    (
        ScenarioBundle,
        Option<ValidatedAssets>,
        Vec<ScenarioWarning>,
    ),
    ScenarioError,
> {
    let RawDomainData {
        paths,
        manifest,
        map: raw_map,
        weather,
        mut factions,
        mut unit_types,
        mut oob,
        economy: raw_economy,
        mut tech,
        mut events,
        roles,
        assets: raw_assets,
    } = raw;

    // 1. Root manifest versions, scenario_id, string hygiene, and Gregorian calendar.
    validate_manifest(&manifest, &paths.manifest)?;

    // 2. Weather zones (names, all 4 seasons, 10_000 bps sums).
    validate_weather(&weather, &paths.weather)?;

    // 3. Factions structural validation (sides, disjoint slugs, neutral 1:1, alignment normalization).
    validate_and_normalize_factions_structure(&mut factions, &paths.factions)?;

    // 4. Map validation + sparse canonical normalization (depends on weather & factions nations).
    let map = validate_and_normalize_map(raw_map, &weather, &factions, &paths.map)?;

    // 5. Factions map-dependent checks (capital ownership, spawnable_midgame zero owned hexes).
    validate_factions_against_map(&factions, &map, &paths.factions, &paths.map)?;

    // 6. Tech tracks and national affinities (depends on factions major powers).
    validate_and_normalize_tech(&mut tech, &factions, &paths.tech)?;

    // 7. Unit types (field bounds, global UnitTypeId uniqueness, tech track refs, MaterialMap zero-strip).
    validate_and_normalize_unit_types(&mut unit_types, &tech, &paths.unit_types)?;

    // 8. Command trees (strict 3-tier hierarchy + FieldHq uniform basing).
    let command_index = validate_command_trees(&oob, &map, &factions, &paths.oob)?;

    // 9. Factions aligned-minor default_command_node_id bindings (depends on command trees).
    validate_factions_command_bindings(&factions, &oob.command_nodes, &paths.factions)?;

    // 10. Active OOB placements, occupancy/uniqueness, uniform basing, attachments, mobilization forces.
    validate_and_normalize_oob(&mut oob, &map, &factions, &unit_types, &paths.oob)?;

    // 11. Economy stockpiles, factory rules, deposit normalization, and convoy routes.
    let economy = validate_and_normalize_economy(raw_economy, &map, &factions, &paths.economy)?;

    // 12. Declarative events (ConditionExpr AST + top-level and DecisionOptionDef effects).
    validate_and_normalize_events(
        &mut events,
        &map,
        &factions,
        &unit_types,
        &oob.command_nodes,
        &paths.events,
    )?;

    // 13. LLM staff topology (staff_cycle order/uniqueness + power_roles bindings/bijection).
    validate_roles(&roles, &factions, &command_index, &paths.roles)?;

    // 14. Optional AssetManifest, PNG IHDR checks, fail-closed SpriteRef bounds, and non-reflecting warnings.
    let (validated_assets, warnings) = match raw_assets {
        Some(asset_manifest) => {
            let assets_file = paths.assets.as_deref().unwrap_or("assets");
            let (validated, asset_warnings) =
                validate_and_normalize_assets(asset_manifest, &unit_types, source, assets_file)?;
            (Some(validated), asset_warnings)
        }
        None => (None, Vec::new()),
    };

    // 15. Post-asset stray-file rejection (`REV-087`).
    validate_no_stray_files(&paths, validated_assets.as_ref(), source)?;

    let meta = ScenarioMeta {
        scenario_id: manifest.scenario_id,
        schema_version: manifest.schema_version,
        ruleset_version: manifest.ruleset_version,
        canonical_hash_version: manifest.canonical_hash_version,
        calendar: manifest.calendar,
    };

    let bundle = ScenarioBundle {
        meta,
        map,
        weather,
        factions,
        unit_types,
        oob,
        economy,
        tech,
        events,
        roles,
    };

    Ok((bundle, validated_assets, warnings))
}

// ---------------------------------------------------------------------------
// Shared Hygiene, Calendar, and Material Helpers
// ---------------------------------------------------------------------------

/// Builds a non-reflecting [`ErrorCode::ValidationFailed`] error attributed to `file` and `field_path`
/// (`CINV-3`: `message` is always a static string literal).
fn validation_error(
    file: &str,
    field_path: impl Into<String>,
    message: &'static str,
) -> ScenarioError {
    ScenarioError::new(ErrorCode::ValidationFailed, message)
        .with_file(file)
        .with_field_path(field_path)
}

/// Builds a non-reflecting [`ErrorCode::InvalidAsset`] error attributed to `file` and `field_path`.
fn asset_error(file: &str, field_path: impl Into<String>, message: &'static str) -> ScenarioError {
    ScenarioError::new(ErrorCode::InvalidAsset, message)
        .with_file(file)
        .with_field_path(field_path)
}

/// Returns `true` if `character` is disallowed in human-readable display strings (`REV-080`,
/// Trojan Source / Unicode Bidi hardening).
///
/// Rejects:
/// - C0 and C1 control characters (`U+0000..=U+001F`, `U+007F..=U+009F`)
/// - Unicode Bidi direction marks, embeddings, overrides, and isolates (`U+061C`,
///   `U+200E..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`)
/// - Zero-width space (`U+200B`) and byte-order mark / ZWNBSP (`U+FEFF`)
///
/// Permits `U+200C` (ZWNJ) and `U+200D` (ZWJ) so non-Latin scripts remain valid in display text.
const fn is_disallowed_display_char(character: char) -> bool {
    matches!(
        character,
        '\u{0000}'..='\u{001F}'
            | '\u{007F}'..='\u{009F}'
            | '\u{061C}'
            | '\u{200B}'
            | '\u{200E}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Returns `true` if `character` is disallowed in identifier, key, or flag strings (`prompt_key`,
/// `label_key`, `DecisionFlagSet::flag`, `SetDecisionFlag::flag`, and atlas keys).
///
/// Rejects everything in [`is_disallowed_display_char`] plus `U+200C` (ZWNJ) and `U+200D` (ZWJ)
/// so invisible joiners cannot create visually ambiguous machine keys.
const fn is_disallowed_key_char(character: char) -> bool {
    is_disallowed_display_char(character) || matches!(character, '\u{200C}' | '\u{200D}')
}

/// Validates that a scenario string is non-empty (not whitespace-only), within `max_bytes` UTF-8
/// length (`REV-055`), and free of disallowed control, Bidi, and invisible format characters
/// according to `policy` (`REV-080`).
fn validate_clean_string(
    value: &str,
    max_bytes: usize,
    policy: StringPolicy,
    code: ErrorCode,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if value.trim().is_empty() {
        return Err(
            ScenarioError::new(code, "string field must not be empty or whitespace-only")
                .with_file(file)
                .with_field_path(field_path),
        );
    }
    if value.len() > max_bytes {
        return Err(
            ScenarioError::new(code, "string field exceeds maximum UTF-8 byte length")
                .with_file(file)
                .with_field_path(field_path),
        );
    }
    let is_disallowed = match policy {
        StringPolicy::Display => is_disallowed_display_char,
        StringPolicy::Key => is_disallowed_key_char,
    };
    if value.chars().any(is_disallowed) {
        return Err(ScenarioError::new(
            code,
            "string field contains disallowed control, bidi, or invisible format characters",
        )
        .with_file(file)
        .with_field_path(field_path));
    }
    Ok(())
}

/// Returns `true` if `year` is a leap year under the proleptic Gregorian calendar (`REV-073`).
const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0) && (year % 100 != 0 || year % 400 == 0)
}

/// Returns `true` when `(year, month, day)` is a valid proleptic Gregorian date within `1..=9999`
/// (`REV-073`).
const fn is_valid_gregorian_date(year: i32, month: u8, day: u8) -> bool {
    if year < MIN_CALENDAR_YEAR || year > MAX_CALENDAR_YEAR {
        return false;
    }
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    day >= 1 && day <= max_day
}

/// Enforces that `(year, month, day)` is a valid proleptic Gregorian calendar date (`REV-073`).
fn validate_gregorian_date(
    year: i32,
    month: u8,
    day: u8,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if !is_valid_gregorian_date(year, month, day) {
        return Err(validation_error(
            file,
            field_path,
            "date must be a valid proleptic Gregorian date with year in 1..=9999",
        ));
    }
    Ok(())
}

/// Validates all quantities in `material_map` are non-negative, and optionally rejects explicit
/// zero-valued entries when enforcing canonical normalization (`REV-034`).
fn validate_material_map_readonly(
    material_map: &MaterialMap,
    reject_zero: bool,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    for &quantity in material_map.values() {
        if quantity < 0 {
            return Err(validation_error(
                file,
                field_path,
                "material quantities must be non-negative",
            ));
        }
        if reject_zero && quantity == 0 {
            return Err(validation_error(
                file,
                field_path,
                "canonical material map must not contain explicit zero entries",
            ));
        }
    }
    Ok(())
}

/// Rejects negative material quantities and canonically strips zero-valued entries so explicit
/// zeroes hash identically to omitted keys (`REV-034`).
fn validate_and_normalize_material_map(
    material_map: &mut MaterialMap,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    validate_material_map_readonly(material_map, false, file, field_path)?;
    material_map.retain(|_, &mut quantity| quantity > 0);
    Ok(())
}

/// Returns `true` when `nation` exists in either `factions.major_powers` or `factions.minor_nations`.
fn nation_exists(nation: &NationId, factions: &FactionsSpec) -> bool {
    match nation {
        NationId::Major { id } => factions.major_powers.contains_key(id),
        NationId::Minor { id } => factions.minor_nations.contains_key(id),
    }
}

/// Looks up which combat domain (`Ground`, `Naval`, or `Air`) owns `unit_type_id`.
fn unit_type_domain(unit_types: &UnitTypesSpec, unit_type_id: &UnitTypeId) -> Option<UnitDomain> {
    if unit_types.ground.contains_key(unit_type_id) {
        Some(UnitDomain::Ground)
    } else if unit_types.naval.contains_key(unit_type_id) {
        Some(UnitDomain::Naval)
    } else if unit_types.air.contains_key(unit_type_id) {
        Some(UnitDomain::Air)
    } else {
        None
    }
}

/// Resolves the [`PlayableSide`] (`Allies` or `Axis`) of `major_power_id`, if valid and playable.
fn playable_side_of_major_power(
    major_power_id: &MajorPowerId,
    factions: &FactionsSpec,
) -> Option<PlayableSide> {
    let major_power = factions.major_powers.get(major_power_id)?;
    match factions.sides.get(&major_power.side_id)? {
        SideDef::Playable { side } => Some(*side),
        SideDef::Neutral => None,
    }
}

/// Resolves the controlling [`MajorPowerId`] for an active nation (`MajorPower` or pre-aligned
/// `MinorNation`). Rejects unknown nations, unaligned neutral minors, and `spawnable_midgame`
/// minors (`REV-032`, `REV-070`).
fn resolve_active_owner_major_power<'a>(
    nation: &'a NationId,
    factions: &'a FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<&'a MajorPowerId, ScenarioError> {
    match nation {
        NationId::Major { id } => {
            if factions.major_powers.contains_key(id) {
                Ok(id)
            } else {
                Err(validation_error(
                    file,
                    field_path,
                    "referenced major power does not exist",
                ))
            }
        }
        NationId::Minor { id } => {
            let Some(minor) = factions.minor_nations.get(id) else {
                return Err(validation_error(
                    file,
                    field_path,
                    "referenced minor nation does not exist",
                ));
            };
            if minor.spawnable_midgame {
                return Err(validation_error(
                    file,
                    field_path,
                    "spawnable_midgame minor nation cannot own active turn-0 units or bindings",
                ));
            }
            minor.controlling_major_power.as_ref().ok_or_else(|| {
                validation_error(
                    file,
                    field_path,
                    "unaligned neutral minor nation cannot own active turn-0 units or bindings",
                )
            })
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Manifest Validation
// ---------------------------------------------------------------------------

/// Validates exact header version pins, `scenario_id` grammar, and Gregorian calendar fields
/// shared by `validate_manifest` and `validate_canonical_bundle`.
fn validate_header_versions_and_calendar(
    schema_version: &str,
    ruleset_version: &str,
    canonical_hash_version: &str,
    scenario_id: &str,
    calendar: &crate::types::CalendarSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    if schema_version != SCHEMA_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "schema_version does not match supported version",
        )
        .with_file(file)
        .with_field_path("schema_version"));
    }
    if ruleset_version != RULESET_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "ruleset_version does not match supported version",
        )
        .with_file(file)
        .with_field_path("ruleset_version"));
    }
    if canonical_hash_version != CANONICAL_HASH_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "canonical_hash_version does not match supported version",
        )
        .with_file(file)
        .with_field_path("canonical_hash_version"));
    }
    if !is_valid_scenario_id(scenario_id) {
        return Err(validation_error(
            file,
            "scenario_id",
            "scenario_id must match ^[a-z][a-z0-9_-]{1,63}$",
        ));
    }

    validate_gregorian_date(
        calendar.start_year,
        calendar.start_month,
        calendar.start_day,
        file,
        "calendar",
    )?;

    if calendar.days_per_round < 1 {
        return Err(validation_error(
            file,
            "calendar.days_per_round",
            "calendar.days_per_round must be >= 1",
        ));
    }
    if calendar.max_rounds < 1 {
        return Err(validation_error(
            file,
            "calendar.max_rounds",
            "calendar.max_rounds must be >= 1",
        ));
    }

    Ok(())
}

/// Validates gameplay metadata header fields inside a canonical [`ScenarioBundle`].
fn validate_scenario_meta(meta: &ScenarioMeta, file: &str) -> Result<(), ScenarioError> {
    validate_header_versions_and_calendar(
        &meta.schema_version,
        &meta.ruleset_version,
        &meta.canonical_hash_version,
        &meta.scenario_id,
        &meta.calendar,
        file,
    )
}

/// Validates root manifest version pins, `scenario_id` grammar, display/metadata string hygiene,
/// and Gregorian calendar bounds (`REV-055`, `REV-073`, `REV-080`).
fn validate_manifest(manifest: &ScenarioManifest, file: &str) -> Result<(), ScenarioError> {
    validate_header_versions_and_calendar(
        &manifest.schema_version,
        &manifest.ruleset_version,
        &manifest.canonical_hash_version,
        &manifest.scenario_id,
        &manifest.calendar,
        file,
    )?;

    validate_clean_string(
        &manifest.display_name,
        MAX_SHORT_TEXT_BYTES,
        StringPolicy::Display,
        ErrorCode::ValidationFailed,
        file,
        "display_name",
    )?;

    if let Some(ref license) = manifest.license {
        validate_clean_string(
            license,
            MAX_METADATA_TEXT_BYTES,
            StringPolicy::Display,
            ErrorCode::ValidationFailed,
            file,
            "license",
        )?;
    }

    if let Some(ref attribution) = manifest.attribution {
        validate_clean_string(
            attribution,
            MAX_METADATA_TEXT_BYTES,
            StringPolicy::Display,
            ErrorCode::ValidationFailed,
            file,
            "attribution",
        )?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 2. Weather Validation
// ---------------------------------------------------------------------------

/// Validates weather zone display names, presence of all four seasons, and exact `10_000` bps
/// transition probability sums per season.
fn validate_weather(weather: &WeatherSpec, file: &str) -> Result<(), ScenarioError> {
    for (zone_index, zone_def) in weather.zones.values().enumerate() {
        validate_clean_string(
            &zone_def.name,
            MAX_SHORT_TEXT_BYTES,
            StringPolicy::Display,
            ErrorCode::ValidationFailed,
            file,
            &format!("zones[{zone_index}].name"),
        )?;

        for season in Season::ALL {
            let Some(weights) = zone_def.transitions.get(&season) else {
                return Err(validation_error(
                    file,
                    format!("zones[{zone_index}].transitions"),
                    "weather zone must define transitions for all four seasons",
                ));
            };
            let weight_sum: u32 = weights.iter().map(|&weight| u32::from(weight)).sum();
            if weight_sum != u32::from(MAX_BPS) {
                return Err(validation_error(
                    file,
                    format!("zones[{zone_index}].transitions"),
                    "weather season transition weights must sum to exactly 10000 bps",
                ));
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 3. Factions Structural Validation & Alignment Normalization
// ---------------------------------------------------------------------------

/// Validates that morale, mobilization, and capitulation basis-point fields on a major power or
/// minor nation all stay within `0..=10_000`.
fn validate_nation_bps_bounds(
    initial_morale_bps: u16,
    initial_mobilization_bps: u16,
    capitulation_threshold_bps: u16,
    file: &str,
    field_prefix: &str,
) -> Result<(), ScenarioError> {
    if initial_morale_bps > MAX_BPS {
        return Err(validation_error(
            file,
            format!("{field_prefix}.initial_morale_bps"),
            "initial_morale_bps must be <= 10000",
        ));
    }
    if initial_mobilization_bps > MAX_BPS {
        return Err(validation_error(
            file,
            format!("{field_prefix}.initial_mobilization_bps"),
            "initial_mobilization_bps must be <= 10000",
        ));
    }
    if capitulation_threshold_bps > MAX_BPS {
        return Err(validation_error(
            file,
            format!("{field_prefix}.capitulation_threshold_bps"),
            "capitulation_threshold_bps must be <= 10000",
        ));
    }
    Ok(())
}

/// Validates that `sides` declares exactly one `Allies` playable side and one `Axis` playable side,
/// returning the set of declared `Neutral` side IDs for 1:1 minor-nation ownership checking
/// (`REV-049`).
fn validate_sides(
    sides: &BTreeMap<SideId, SideDef>,
    file: &str,
) -> Result<BTreeSet<SideId>, ScenarioError> {
    let mut allies_count: usize = 0;
    let mut axis_count: usize = 0;
    let mut neutral_sides: BTreeSet<SideId> = BTreeSet::new();

    for (side_id, side_def) in sides {
        match side_def {
            SideDef::Playable {
                side: PlayableSide::Allies,
            } => allies_count = allies_count.saturating_add(1),
            SideDef::Playable {
                side: PlayableSide::Axis,
            } => axis_count = axis_count.saturating_add(1),
            SideDef::Neutral => {
                neutral_sides.insert(side_id.clone());
            }
        }
    }

    if allies_count != 1 || axis_count != 1 {
        return Err(validation_error(
            file,
            "sides",
            "factions must declare exactly one Allies playable side and one Axis playable side",
        ));
    }

    Ok(neutral_sides)
}

/// Validates `major_powers` ceiling (`MAX_MAJOR_POWERS`), playable-side membership, non-empty
/// roster on both playable sides, and basis-point bounds (`RSK-041`).
fn validate_major_powers(factions: &FactionsSpec, file: &str) -> Result<(), ScenarioError> {
    if factions.major_powers.len() > MAX_MAJOR_POWERS {
        return Err(validation_error(
            file,
            "major_powers",
            "major_powers exceeds MAX_MAJOR_POWERS",
        ));
    }

    let mut allies_power_count: usize = 0;
    let mut axis_power_count: usize = 0;

    for (power_index, major_power) in factions.major_powers.values().enumerate() {
        let Some(side_def) = factions.sides.get(&major_power.side_id) else {
            return Err(validation_error(
                file,
                format!("major_powers[{power_index}].side_id"),
                "major power references unknown side_id",
            ));
        };
        match side_def {
            SideDef::Playable {
                side: PlayableSide::Allies,
            } => allies_power_count = allies_power_count.saturating_add(1),
            SideDef::Playable {
                side: PlayableSide::Axis,
            } => axis_power_count = axis_power_count.saturating_add(1),
            SideDef::Neutral => {
                return Err(validation_error(
                    file,
                    format!("major_powers[{power_index}].side_id"),
                    "major power must belong to a playable side (Allies or Axis)",
                ));
            }
        }

        validate_nation_bps_bounds(
            major_power.initial_morale_bps,
            major_power.initial_mobilization_bps,
            major_power.capitulation_threshold_bps,
            file,
            &format!("major_powers[{power_index}]"),
        )?;
    }

    if allies_power_count == 0 || axis_power_count == 0 {
        return Err(validation_error(
            file,
            "major_powers",
            "each playable side (Allies and Axis) must have at least one major power",
        ));
    }

    Ok(())
}

/// Validates `minor_nations` read-only across namespace disjointness, three-way lifecycle rules,
/// 1:1 `Neutral` side ownership (`REV-049`), and optional strict canonical zero-alignment rejection.
fn validate_minor_nations_readonly(
    factions: &FactionsSpec,
    neutral_sides: &BTreeSet<SideId>,
    reject_zero_alignment: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    let mut claimed_neutral_sides: BTreeSet<SideId> = BTreeSet::new();

    for (minor_index, (minor_id, minor)) in factions.minor_nations.iter().enumerate() {
        if factions.major_powers.contains_key(minor_id.as_str()) {
            return Err(validation_error(
                file,
                format!("minor_nations[{minor_index}]"),
                "major_powers and minor_nations must occupy globally disjoint slug namespaces",
            ));
        }

        let Some(side_def) = factions.sides.get(&minor.side_id) else {
            return Err(validation_error(
                file,
                format!("minor_nations[{minor_index}].side_id"),
                "minor nation references unknown side_id",
            ));
        };

        validate_nation_bps_bounds(
            minor.initial_morale_bps,
            minor.initial_mobilization_bps,
            minor.capitulation_threshold_bps,
            file,
            &format!("minor_nations[{minor_index}]"),
        )?;

        if let Some(alignment) = minor.initial_alignment
            && alignment.bps > MAX_BPS
        {
            return Err(validation_error(
                file,
                format!("minor_nations[{minor_index}].initial_alignment.bps"),
                "initial_alignment.bps must be <= 10000",
            ));
        }

        if minor.spawnable_midgame {
            if minor.controlling_major_power.is_some() {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].controlling_major_power"),
                    "spawnable_midgame minor nation must have controlling_major_power = None",
                ));
            }
            if !matches!(side_def, SideDef::Neutral) {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].side_id"),
                    "spawnable_midgame minor nation must reference a Neutral side",
                ));
            }
            if !claimed_neutral_sides.insert(minor.side_id.clone()) {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].side_id"),
                    "each Neutral side must be owned 1:1 by a single minor nation",
                ));
            }
            if minor.initial_belligerent {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].initial_belligerent"),
                    "spawnable_midgame minor nation must have initial_belligerent = false",
                ));
            }
            if minor.default_command_node_id.is_some() {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].default_command_node_id"),
                    "spawnable_midgame minor nation must have default_command_node_id = None",
                ));
            }
            if minor.initial_alignment.is_some() {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].initial_alignment"),
                    "spawnable_midgame minor nation must have initial_alignment = None",
                ));
            }
        } else if let Some(ref controlling_power_id) = minor.controlling_major_power {
            let Some(controlling_power) = factions.major_powers.get(controlling_power_id) else {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].controlling_major_power"),
                    "minor nation controlling_major_power does not exist",
                ));
            };
            if minor.side_id != controlling_power.side_id {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].side_id"),
                    "aligned minor nation side_id must match controlling_major_power playable side",
                ));
            }
            if minor.default_command_node_id.is_none() {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].default_command_node_id"),
                    "aligned minor nation must specify default_command_node_id",
                ));
            }
            if minor.initial_alignment.is_some() {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].initial_alignment"),
                    "aligned minor nation must not specify initial_alignment",
                ));
            }
            if minor.initial_belligerent != controlling_power.initial_belligerent {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].initial_belligerent"),
                    "aligned minor nation initial_belligerent must match controlling_major_power",
                ));
            }
        } else {
            // Unaligned neutral non-spawnable minor nation.
            if !matches!(side_def, SideDef::Neutral) {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].side_id"),
                    "unaligned minor nation must reference a Neutral side",
                ));
            }
            if !claimed_neutral_sides.insert(minor.side_id.clone()) {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].side_id"),
                    "each Neutral side must be owned 1:1 by a single minor nation",
                ));
            }
            if minor.initial_belligerent {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].initial_belligerent"),
                    "unaligned minor nation must have initial_belligerent = false",
                ));
            }
            if minor.default_command_node_id.is_some() {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].default_command_node_id"),
                    "unaligned minor nation must have default_command_node_id = None",
                ));
            }
            if reject_zero_alignment
                && minor
                    .initial_alignment
                    .is_some_and(|alignment| alignment.bps == 0)
            {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].initial_alignment"),
                    "canonical minor initial_alignment must not have bps == 0",
                ));
            }
        }
    }

    // Reject any unused Neutral SideId (`REV-049`).
    if claimed_neutral_sides.len() != neutral_sides.len() {
        return Err(validation_error(
            file,
            "sides",
            "every Neutral side must be owned 1:1 by an unaligned or spawnable_midgame minor nation",
        ));
    }

    Ok(())
}

/// Validates `minor_nations` namespace disjointness from `major_powers`, three-way lifecycle rules
/// (`spawnable_midgame`, pre-aligned, and unaligned neutral), 1:1 `Neutral` side ownership
/// (`REV-049`), and canonical zero-alignment stripping (`REV-088`).
fn validate_and_normalize_minor_nations(
    factions: &mut FactionsSpec,
    neutral_sides: &BTreeSet<SideId>,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_minor_nations_readonly(factions, neutral_sides, false, file)?;
    for minor in factions.minor_nations.values_mut() {
        if minor
            .initial_alignment
            .is_some_and(|alignment| alignment.bps == 0)
        {
            minor.initial_alignment = None;
        }
    }
    Ok(())
}

/// Validates the structural invariants of `FactionsSpec` (`sides`, `major_powers`, and
/// `minor_nations`) and normalizes zero-valued `initial_alignment` entries (`REV-049`, `REV-088`).
fn validate_and_normalize_factions_structure(
    factions: &mut FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    let neutral_sides = validate_sides(&factions.sides, file)?;
    validate_major_powers(factions, file)?;
    validate_and_normalize_minor_nations(factions, &neutral_sides, file)
}

// ---------------------------------------------------------------------------
// 4. Map Validation & Sparse Canonical Normalization
// ---------------------------------------------------------------------------

/// Resolved map-level defaults needed while validating and canonically stripping `hex_overrides`.
struct MapDefaults<'a> {
    width: u16,
    height: u16,
    default_terrain: TerrainType,
    default_weather_zone: &'a WeatherZoneId,
    default_sea_zone_id: Option<&'a SeaZoneId>,
    sea_zones: &'a BTreeMap<SeaZoneId, SeaZoneDef>,
}

/// Selector for symmetric per-hex edge features (`river_edges` vs `strait_edges`) verified across
/// adjacent `odd-q` hexes (`REV-073`).
#[derive(Debug, Clone, Copy)]
enum SymmetricEdgeKind {
    River,
    Strait,
}

impl SymmetricEdgeKind {
    /// Returns the edge direction set for this feature on `hex_override`.
    const fn edges_of(self, hex_override: &CanonicalHexOverride) -> &BTreeSet<HexDir> {
        match self {
            Self::River => &hex_override.river_edges,
            Self::Strait => &hex_override.strait_edges,
        }
    }

    /// Returns the non-reflecting `field_path` attributed on edge errors.
    const fn field_path(self) -> &'static str {
        match self {
            Self::River => "hex_overrides.river_edges",
            Self::Strait => "hex_overrides.strait_edges",
        }
    }

    /// Returns the static error message for an edge crossing off the map boundary.
    const fn boundary_error_message(self) -> &'static str {
        match self {
            Self::River => "river edge cannot be placed on map boundary",
            Self::Strait => "strait edge cannot be placed on map boundary",
        }
    }

    /// Returns the static error message for a non-reciprocal edge on an adjacent hex.
    const fn asymmetry_error_message(self) -> &'static str {
        match self {
            Self::River => "river edges must be symmetric across adjacent odd-q hexes",
            Self::Strait => "strait edges must be symmetric across adjacent odd-q hexes",
        }
    }
}

/// Resolves the terrain at `coord` without cloning a full [`HexDef`].
fn terrain_at_fast(map: &MapBundle, coord: HexCoord) -> Option<TerrainType> {
    let hex_id = coord.checked_to_hex_id(map.width, map.height)?;
    Some(
        map.hex_overrides
            .get(&hex_id)
            .and_then(|hex_override| hex_override.terrain)
            .unwrap_or(map.default_terrain),
    )
}

/// Returns `true` if `coord` has at least one in-bounds `odd-q` neighbor with sea terrain.
fn has_sea_neighbor(map: &MapBundle, coord: HexCoord) -> bool {
    odd_q_neighbors(coord, map.width, map.height).any(|(_, neighbor_coord)| {
        terrain_at_fast(map, neighbor_coord).is_some_and(TerrainType::is_sea)
    })
}

/// Converts a row-major [`HexId`] back to its `(x, y)` [`HexCoord`] for a map of `map_width`.
fn hex_id_to_coord(hex_id: HexId, map_width: u16) -> Option<HexCoord> {
    let width = u32::from(map_width);
    if width == 0 {
        return None;
    }
    let x = u16::try_from(hex_id.0 % width).ok()?;
    let y = u16::try_from(hex_id.0 / width).ok()?;
    Some(HexCoord { x, y })
}

/// Validates all `sea_zones` display names and symmetric non-self adjacency, plus consistency of
/// `default_sea_zone_id` with `default_terrain` (`REV-051`).
fn validate_sea_zones_fields(
    default_terrain: TerrainType,
    default_sea_zone_id: Option<&SeaZoneId>,
    sea_zones: &BTreeMap<SeaZoneId, SeaZoneDef>,
    file: &str,
) -> Result<(), ScenarioError> {
    for (sea_zone_index, (sea_zone_id, sea_zone)) in sea_zones.iter().enumerate() {
        validate_clean_string(
            &sea_zone.name,
            MAX_SHORT_TEXT_BYTES,
            StringPolicy::Display,
            ErrorCode::ValidationFailed,
            file,
            &format!("sea_zones[{sea_zone_index}].name"),
        )?;

        for adjacent_sea_zone_id in &sea_zone.adjacent_sea_zones {
            if adjacent_sea_zone_id == sea_zone_id {
                return Err(validation_error(
                    file,
                    format!("sea_zones[{sea_zone_index}].adjacent_sea_zones"),
                    "sea zone cannot be adjacent to itself",
                ));
            }
            let Some(adjacent_sea_zone) = sea_zones.get(adjacent_sea_zone_id) else {
                return Err(validation_error(
                    file,
                    format!("sea_zones[{sea_zone_index}].adjacent_sea_zones"),
                    "sea zone adjacency references unknown sea zone",
                ));
            };
            if !adjacent_sea_zone.adjacent_sea_zones.contains(sea_zone_id) {
                return Err(validation_error(
                    file,
                    format!("sea_zones[{sea_zone_index}].adjacent_sea_zones"),
                    "sea zone adjacency must be symmetric",
                ));
            }
        }
    }

    if default_terrain.is_sea() {
        let Some(default_sea_zone) = default_sea_zone_id else {
            return Err(validation_error(
                file,
                "default_sea_zone_id",
                "default_sea_zone_id is required when default_terrain is Ocean or Coastal",
            ));
        };
        if !sea_zones.contains_key(default_sea_zone) {
            return Err(validation_error(
                file,
                "default_sea_zone_id",
                "default_sea_zone_id references unknown sea zone",
            ));
        }
    } else if default_sea_zone_id.is_some() {
        return Err(validation_error(
            file,
            "default_sea_zone_id",
            "default_sea_zone_id must be omitted when default_terrain is land",
        ));
    }

    Ok(())
}

/// Validates sea zones and default sea zone consistency on a raw authored map.
fn validate_sea_zones(raw_map: &RawMapSpec, file: &str) -> Result<(), ScenarioError> {
    validate_sea_zones_fields(
        raw_map.default_terrain,
        raw_map.default_sea_zone_id.as_ref(),
        &raw_map.sea_zones,
        file,
    )
}

/// Borrowed view of per-hex override fields shared by authored [`HexOverride`] and canonical
/// [`CanonicalHexOverride`] validation.
struct HexOverrideFields<'a> {
    terrain: Option<TerrainType>,
    weather_zone_id: Option<&'a WeatherZoneId>,
    sea_zone_id: Option<&'a SeaZoneId>,
    initial_owner: Option<&'a NationId>,
    city_name: Option<&'a str>,
    victory_points: u16,
    civilian_factories: u16,
    military_factories: u16,
    port_level: u8,
    airfield_level: u8,
    depot_level: u8,
    fort_level: u8,
    rail: bool,
    road: bool,
    river_edges: &'a BTreeSet<HexDir>,
    strait_edges: &'a BTreeSet<HexDir>,
}

/// Validates terrain-specific land vs sea invariants, zone references, city-name hygiene,
/// factory ownership, and river/strait disjointness on a single hex override, returning its
/// resolved [`TerrainType`].
fn validate_hex_override_fields(
    fields: HexOverrideFields<'_>,
    defaults: &MapDefaults<'_>,
    weather: &WeatherSpec,
    factions: &FactionsSpec,
    file: &str,
    override_index: usize,
) -> Result<TerrainType, ScenarioError> {
    if let Some(weather_zone_id) = fields.weather_zone_id
        && !weather.zones.contains_key(weather_zone_id)
    {
        return Err(validation_error(
            file,
            format!("hex_overrides[{override_index}].weather_zone_id"),
            "hex override references unknown weather zone",
        ));
    }

    if let Some(sea_zone_id) = fields.sea_zone_id
        && !defaults.sea_zones.contains_key(sea_zone_id)
    {
        return Err(validation_error(
            file,
            format!("hex_overrides[{override_index}].sea_zone_id"),
            "hex override references unknown sea zone",
        ));
    }

    let resolved_terrain = fields.terrain.unwrap_or(defaults.default_terrain);

    if resolved_terrain.is_sea() {
        let resolved_sea_zone = fields.sea_zone_id.or(defaults.default_sea_zone_id);
        if resolved_sea_zone.is_none() {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].sea_zone_id"),
                "Ocean or Coastal hex requires a valid sea_zone_id",
            ));
        }
        if fields.initial_owner.is_some()
            || fields.city_name.is_some()
            || fields.victory_points > 0
            || fields.civilian_factories > 0
            || fields.military_factories > 0
            || fields.port_level > 0
            || fields.airfield_level > 0
            || fields.depot_level > 0
            || fields.fort_level > 0
            || fields.rail
            || fields.road
            || !fields.river_edges.is_empty()
            || !fields.strait_edges.is_empty()
        {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}]"),
                "sea hex cannot have initial_owner, city, VP, factories, infrastructure, or river/strait edges",
            ));
        }
    } else {
        if fields.sea_zone_id.is_some() {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].sea_zone_id"),
                "land hex cannot specify sea_zone_id",
            ));
        }
        if let Some(owner) = fields.initial_owner
            && !nation_exists(owner, factions)
        {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].initial_owner"),
                "hex initial_owner references unknown nation",
            ));
        }
        if let Some(city_name) = fields.city_name {
            validate_clean_string(
                city_name,
                MAX_SHORT_TEXT_BYTES,
                StringPolicy::Display,
                ErrorCode::ValidationFailed,
                file,
                &format!("hex_overrides[{override_index}].city_name"),
            )?;
        }
        if (fields.civilian_factories > 0 || fields.military_factories > 0)
            && fields.initial_owner.is_none()
        {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}]"),
                "hex with civilian or military factories must have an initial_owner",
            ));
        }
        if fields
            .river_edges
            .iter()
            .any(|direction| fields.strait_edges.contains(direction))
        {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}]"),
                "hex edge cannot be both a river edge and a strait edge",
            ));
        }
    }

    Ok(resolved_terrain)
}

/// Validates a canonical sparse [`MapBundle`] read-only, rejecting out-of-bounds `HexId`s, no-op
/// overrides, redundant default fields, and any domain or symmetry violation (`REV-051`, `REV-073`).
fn validate_canonical_map(
    map: &MapBundle,
    weather: &WeatherSpec,
    factions: &FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    if map.width == 0 {
        return Err(validation_error(file, "width", "map width must be >= 1"));
    }
    if map.height == 0 {
        return Err(validation_error(file, "height", "map height must be >= 1"));
    }
    let hex_count = map.hex_count();
    if hex_count > MAX_HEX_COUNT_U32 {
        return Err(validation_error(
            file,
            "width",
            "map hex count (width * height) exceeds MAX_HEX_COUNT",
        ));
    }
    if !weather.zones.contains_key(&map.default_weather_zone) {
        return Err(validation_error(
            file,
            "default_weather_zone",
            "default_weather_zone references unknown weather zone",
        ));
    }

    validate_sea_zones_fields(
        map.default_terrain,
        map.default_sea_zone_id.as_ref(),
        &map.sea_zones,
        file,
    )?;

    if map.hex_overrides.len() > MAX_HEX_COUNT {
        return Err(validation_error(
            file,
            "hex_overrides",
            "hex_overrides exceeds MAX_HEX_COUNT",
        ));
    }

    let defaults = MapDefaults {
        width: map.width,
        height: map.height,
        default_terrain: map.default_terrain,
        default_weather_zone: &map.default_weather_zone,
        default_sea_zone_id: map.default_sea_zone_id.as_ref(),
        sea_zones: &map.sea_zones,
    };

    for (override_index, (&hex_id, hex_override)) in map.hex_overrides.iter().enumerate() {
        if hex_id.0 >= hex_count {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}]"),
                "hex override HexId is out of bounds",
            ));
        }
        if hex_override.is_noop() {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}]"),
                "canonical hex override must not be a no-op",
            ));
        }
        if hex_override.terrain == Some(map.default_terrain) {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].terrain"),
                "canonical hex override must omit terrain matching default_terrain",
            ));
        }
        if hex_override.weather_zone_id.as_ref() == Some(&map.default_weather_zone) {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].weather_zone_id"),
                "canonical hex override must omit weather_zone_id matching default_weather_zone",
            ));
        }
        let resolved_terrain = validate_hex_override_fields(
            HexOverrideFields {
                terrain: hex_override.terrain,
                weather_zone_id: hex_override.weather_zone_id.as_ref(),
                sea_zone_id: hex_override.sea_zone_id.as_ref(),
                initial_owner: hex_override.initial_owner.as_ref(),
                city_name: hex_override.city_name.as_deref(),
                victory_points: hex_override.victory_points,
                civilian_factories: hex_override.civilian_factories,
                military_factories: hex_override.military_factories,
                port_level: hex_override.port_level,
                airfield_level: hex_override.airfield_level,
                depot_level: hex_override.depot_level,
                fort_level: hex_override.fort_level,
                rail: hex_override.rail,
                road: hex_override.road,
                river_edges: &hex_override.river_edges,
                strait_edges: &hex_override.strait_edges,
            },
            &defaults,
            weather,
            factions,
            file,
            override_index,
        )?;
        if resolved_terrain.is_sea()
            && hex_override.sea_zone_id.is_some()
            && hex_override.sea_zone_id.as_ref() == map.default_sea_zone_id.as_ref()
        {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].sea_zone_id"),
                "canonical hex override must omit sea_zone_id matching default_sea_zone_id",
            ));
        }
    }

    validate_map_edges_and_ports(map, file)
}

/// Validates every authored [`HexOverride`] (bounds, coordinate uniqueness, terrain-specific land
/// vs sea invariants, factory ownership, city-name hygiene, and river/strait mutual exclusion)
/// and performs sparse canonical normalization (`REV-051`, `REV-073`).
fn validate_and_normalize_hex_overrides(
    hex_overrides: Vec<HexOverride>,
    defaults: &MapDefaults<'_>,
    weather: &WeatherSpec,
    factions: &FactionsSpec,
    file: &str,
) -> Result<BTreeMap<HexId, CanonicalHexOverride>, ScenarioError> {
    if hex_overrides.len() > MAX_HEX_COUNT {
        return Err(validation_error(
            file,
            "hex_overrides",
            "hex_overrides exceeds MAX_HEX_COUNT",
        ));
    }

    let mut seen_hex_ids: BTreeSet<HexId> = BTreeSet::new();
    let mut canonical_overrides: BTreeMap<HexId, CanonicalHexOverride> = BTreeMap::new();

    for (override_index, hex_override) in hex_overrides.into_iter().enumerate() {
        let Some(hex_id) = hex_override
            .coord
            .checked_to_hex_id(defaults.width, defaults.height)
        else {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].coord"),
                "hex override coordinate is out of bounds",
            ));
        };

        if !seen_hex_ids.insert(hex_id) {
            return Err(validation_error(
                file,
                format!("hex_overrides[{override_index}].coord"),
                "duplicate hex override coordinate",
            ));
        }

        let resolved_terrain = validate_hex_override_fields(
            HexOverrideFields {
                terrain: hex_override.terrain,
                weather_zone_id: hex_override.weather_zone_id.as_ref(),
                sea_zone_id: hex_override.sea_zone_id.as_ref(),
                initial_owner: hex_override.initial_owner.as_ref(),
                city_name: hex_override.city_name.as_deref(),
                victory_points: hex_override.victory_points,
                civilian_factories: hex_override.civilian_factories,
                military_factories: hex_override.military_factories,
                port_level: hex_override.port_level,
                airfield_level: hex_override.airfield_level,
                depot_level: hex_override.depot_level,
                fort_level: hex_override.fort_level,
                rail: hex_override.rail,
                road: hex_override.road,
                river_edges: &hex_override.river_edges,
                strait_edges: &hex_override.strait_edges,
            },
            defaults,
            weather,
            factions,
            file,
            override_index,
        )?;

        // Sparse canonical normalization (`REV-051`): reset default-matching fields to None,
        // convert to CanonicalHexOverride (no coord), and strip wholly no-op entries.
        let normalized_terrain = hex_override
            .terrain
            .filter(|&terrain| terrain != defaults.default_terrain);
        let normalized_weather_zone = hex_override
            .weather_zone_id
            .filter(|weather_zone_id| weather_zone_id != defaults.default_weather_zone);
        let normalized_sea_zone = if resolved_terrain.is_sea() {
            hex_override
                .sea_zone_id
                .filter(|sea_zone_id| defaults.default_sea_zone_id != Some(sea_zone_id))
        } else {
            None
        };

        let canonical_override = CanonicalHexOverride {
            terrain: normalized_terrain,
            weather_zone_id: normalized_weather_zone,
            sea_zone_id: normalized_sea_zone,
            initial_owner: hex_override.initial_owner,
            city_name: hex_override.city_name,
            victory_points: hex_override.victory_points,
            civilian_factories: hex_override.civilian_factories,
            military_factories: hex_override.military_factories,
            port_level: hex_override.port_level,
            airfield_level: hex_override.airfield_level,
            depot_level: hex_override.depot_level,
            fort_level: hex_override.fort_level,
            rail: hex_override.rail,
            road: hex_override.road,
            river_edges: hex_override.river_edges,
            strait_edges: hex_override.strait_edges,
        };

        if !canonical_override.is_noop() {
            canonical_overrides.insert(hex_id, canonical_override);
        }
    }

    Ok(canonical_overrides)
}

/// Verifies that every river or strait edge on `coord` points to an in-bounds `odd-q` neighbor
/// (never across the map boundary) and that the neighbor reciprocates with the opposite edge
/// (`REV-073`).
fn validate_symmetric_hex_edges(
    map: &MapBundle,
    coord: HexCoord,
    hex_override: &CanonicalHexOverride,
    edge_kind: SymmetricEdgeKind,
    file: &str,
) -> Result<(), ScenarioError> {
    for &direction in edge_kind.edges_of(hex_override) {
        let Some(neighbor_coord) = direction.neighbor(coord, map.width, map.height) else {
            return Err(validation_error(
                file,
                edge_kind.field_path(),
                edge_kind.boundary_error_message(),
            ));
        };
        let is_symmetric = neighbor_coord
            .checked_to_hex_id(map.width, map.height)
            .and_then(|neighbor_hex_id| map.hex_overrides.get(&neighbor_hex_id))
            .is_some_and(|neighbor_override| {
                edge_kind
                    .edges_of(neighbor_override)
                    .contains(&direction.opposite())
            });
        if !is_symmetric {
            return Err(validation_error(
                file,
                edge_kind.field_path(),
                edge_kind.asymmetry_error_message(),
            ));
        }
    }
    Ok(())
}

/// Runs the second pass over canonical hex overrides to verify coastal port adjacency and
/// symmetric `odd-q` reciprocity for both river and strait edges (`REV-073`).
fn validate_map_edges_and_ports(map: &MapBundle, file: &str) -> Result<(), ScenarioError> {
    for (&hex_id, hex_override) in &map.hex_overrides {
        let Some(coord) = hex_id_to_coord(hex_id, map.width) else {
            return Err(validation_error(
                file,
                "hex_overrides",
                "hex override coordinate is out of bounds",
            ));
        };

        if hex_override.port_level > 0 && !has_sea_neighbor(map, coord) {
            return Err(validation_error(
                file,
                "hex_overrides.port_level",
                "port hex must be adjacent to at least one Ocean or Coastal hex",
            ));
        }

        validate_symmetric_hex_edges(map, coord, hex_override, SymmetricEdgeKind::River, file)?;
        validate_symmetric_hex_edges(map, coord, hex_override, SymmetricEdgeKind::Strait, file)?;
    }
    Ok(())
}

/// Validates map dimensions, sea-zone topology, and hex overrides, producing a sparse canonical
/// [`MapBundle`] with default-matching overrides stripped (`REV-051`, `REV-073`).
fn validate_and_normalize_map(
    raw_map: RawMapSpec,
    weather: &WeatherSpec,
    factions: &FactionsSpec,
    file: &str,
) -> Result<MapBundle, ScenarioError> {
    if raw_map.width == 0 {
        return Err(validation_error(file, "width", "map width must be >= 1"));
    }
    if raw_map.height == 0 {
        return Err(validation_error(file, "height", "map height must be >= 1"));
    }

    let hex_count = u32::from(raw_map.width).saturating_mul(u32::from(raw_map.height));
    if hex_count > MAX_HEX_COUNT_U32 {
        return Err(validation_error(
            file,
            "width",
            "map hex count (width * height) exceeds MAX_HEX_COUNT",
        ));
    }

    if !weather.zones.contains_key(&raw_map.default_weather_zone) {
        return Err(validation_error(
            file,
            "default_weather_zone",
            "default_weather_zone references unknown weather zone",
        ));
    }

    validate_sea_zones(&raw_map, file)?;

    let defaults = MapDefaults {
        width: raw_map.width,
        height: raw_map.height,
        default_terrain: raw_map.default_terrain,
        default_weather_zone: &raw_map.default_weather_zone,
        default_sea_zone_id: raw_map.default_sea_zone_id.as_ref(),
        sea_zones: &raw_map.sea_zones,
    };
    let canonical_overrides = validate_and_normalize_hex_overrides(
        raw_map.hex_overrides,
        &defaults,
        weather,
        factions,
        file,
    )?;

    let map = MapBundle {
        width: raw_map.width,
        height: raw_map.height,
        default_terrain: raw_map.default_terrain,
        default_weather_zone: raw_map.default_weather_zone,
        default_sea_zone_id: raw_map.default_sea_zone_id,
        sea_zones: raw_map.sea_zones,
        hex_overrides: canonical_overrides,
    };

    validate_map_edges_and_ports(&map, file)?;

    Ok(map)
}

// ---------------------------------------------------------------------------
// 5. Factions vs Map Validation (`REV-032`)
// ---------------------------------------------------------------------------

/// Verifies that every major power and minor nation capital lies on an in-bounds land hex owned
/// by that nation (except `spawnable_midgame` minors, which must own zero turn-0 hexes) (`REV-032`).
fn validate_factions_against_map(
    factions: &FactionsSpec,
    map: &MapBundle,
    factions_file: &str,
    map_file: &str,
) -> Result<(), ScenarioError> {
    for (power_index, (major_power_id, major_power)) in factions.major_powers.iter().enumerate() {
        let Some(hex) = map.hex_at(major_power.capital_hex) else {
            return Err(validation_error(
                factions_file,
                format!("major_powers[{power_index}].capital_hex"),
                "major power capital_hex is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(validation_error(
                factions_file,
                format!("major_powers[{power_index}].capital_hex"),
                "major power capital_hex must be on land",
            ));
        }
        if hex.initial_owner.as_ref()
            != Some(&NationId::Major {
                id: major_power_id.clone(),
            })
        {
            return Err(validation_error(
                factions_file,
                format!("major_powers[{power_index}].capital_hex"),
                "major power capital_hex must be initially owned by that major power",
            ));
        }
    }

    for (minor_index, (minor_id, minor)) in factions.minor_nations.iter().enumerate() {
        let Some(hex) = map.hex_at(minor.capital_hex) else {
            return Err(validation_error(
                factions_file,
                format!("minor_nations[{minor_index}].capital_hex"),
                "minor nation capital_hex is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(validation_error(
                factions_file,
                format!("minor_nations[{minor_index}].capital_hex"),
                "minor nation capital_hex must be on land",
            ));
        }
        if !minor.spawnable_midgame
            && hex.initial_owner.as_ref()
                != Some(&NationId::Minor {
                    id: minor_id.clone(),
                })
        {
            return Err(validation_error(
                factions_file,
                format!("minor_nations[{minor_index}].capital_hex"),
                "non-spawnable minor nation capital_hex must be initially owned by that minor nation",
            ));
        }
    }

    // `spawnable_midgame == true` minors must own zero starting hexes.
    for hex_override in map.hex_overrides.values() {
        if let Some(NationId::Minor { ref id }) = hex_override.initial_owner
            && factions
                .minor_nations
                .get(id)
                .is_some_and(|minor| minor.spawnable_midgame)
        {
            return Err(validation_error(
                map_file,
                "hex_overrides.initial_owner",
                "spawnable_midgame minor nation cannot own turn-0 hexes",
            ));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 6. Hardware R&D (`TechSpec`) Validation & Normalization
// ---------------------------------------------------------------------------

/// Validates R&D track definitions, affinities, and starting tiers read-only, optionally rejecting
/// explicit zero entries and empty per-power maps when enforcing canonical normalization.
fn validate_tech_readonly(
    tech: &TechSpec,
    factions: &FactionsSpec,
    require_canonical: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    for (track_index, track) in tech.tracks.values().enumerate() {
        if track.max_tier < 1 {
            return Err(validation_error(
                file,
                format!("tracks[{track_index}].max_tier"),
                "tech track max_tier must be >= 1",
            ));
        }
        let expected_len = usize::from(track.max_tier);
        if track.tier_costs_ic.len() != expected_len {
            return Err(validation_error(
                file,
                format!("tracks[{track_index}].tier_costs_ic"),
                "tier_costs_ic length must equal max_tier",
            ));
        }
        for &tier_ic_cost in &track.tier_costs_ic {
            if tier_ic_cost <= 0 {
                return Err(validation_error(
                    file,
                    format!("tracks[{track_index}].tier_costs_ic"),
                    "tech tier IC cost must be > 0",
                ));
            }
        }
        if track.tier_modifiers.len() != expected_len {
            return Err(validation_error(
                file,
                format!("tracks[{track_index}].tier_modifiers"),
                "tier_modifiers length must equal max_tier",
            ));
        }
    }

    for (power_index, (major_power_id, affinities)) in tech.national_affinities.iter().enumerate() {
        if !factions.major_powers.contains_key(major_power_id) {
            return Err(validation_error(
                file,
                format!("national_affinities[{power_index}]"),
                "national_affinities references unknown major power",
            ));
        }
        if require_canonical && affinities.is_empty() {
            return Err(validation_error(
                file,
                format!("national_affinities[{power_index}]"),
                "canonical national_affinities must not contain empty inner maps",
            ));
        }
        for (track_id, &affinity_bps) in affinities {
            if !tech.tracks.contains_key(track_id) {
                return Err(validation_error(
                    file,
                    format!("national_affinities[{power_index}]"),
                    "national_affinities references unknown tech track",
                ));
            }
            if affinity_bps > MAX_TECH_AFFINITY_BPS {
                return Err(validation_error(
                    file,
                    format!("national_affinities[{power_index}]"),
                    "national tech affinity exceeds MAX_TECH_AFFINITY_BPS",
                ));
            }
            if require_canonical && affinity_bps == 0 {
                return Err(validation_error(
                    file,
                    format!("national_affinities[{power_index}]"),
                    "canonical national_affinities must not contain explicit zero entries",
                ));
            }
        }
    }

    for (power_index, (major_power_id, track_tiers)) in tech.initial_tech_tiers.iter().enumerate() {
        if !factions.major_powers.contains_key(major_power_id) {
            return Err(validation_error(
                file,
                format!("initial_tech_tiers[{power_index}]"),
                "initial_tech_tiers references unknown major power",
            ));
        }
        if require_canonical && track_tiers.is_empty() {
            return Err(validation_error(
                file,
                format!("initial_tech_tiers[{power_index}]"),
                "canonical initial_tech_tiers must not contain empty inner maps",
            ));
        }
        for (track_index, (track_id, &tier)) in track_tiers.iter().enumerate() {
            let Some(track) = tech.tracks.get(track_id) else {
                return Err(validation_error(
                    file,
                    format!("initial_tech_tiers[{power_index}][{track_index}]"),
                    "initial_tech_tiers references unknown tech track",
                ));
            };
            if tier > track.max_tier {
                return Err(validation_error(
                    file,
                    format!("initial_tech_tiers[{power_index}][{track_index}]"),
                    "initial tech tier exceeds track max_tier",
                ));
            }
            if require_canonical && tier == 0 {
                return Err(validation_error(
                    file,
                    format!("initial_tech_tiers[{power_index}][{track_index}]"),
                    "canonical initial_tech_tiers must not contain explicit zero entries",
                ));
            }
        }
    }

    Ok(())
}

/// Validates R&D track tier counts, positive IC costs, national affinity bounds, starting tech
/// tiers (`0..=track.max_tier`), and canonically strips zero entries and empty per-power maps
/// (`CINV-1`, `REV-034`).
fn validate_and_normalize_tech(
    tech: &mut TechSpec,
    factions: &FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_tech_readonly(tech, factions, false, file)?;

    for affinities in tech.national_affinities.values_mut() {
        affinities.retain(|_, &mut affinity_bps| affinity_bps > 0);
    }
    tech.national_affinities
        .retain(|_, affinity_map| !affinity_map.is_empty());

    for track_tiers in tech.initial_tech_tiers.values_mut() {
        track_tiers.retain(|_, &mut tier| tier > 0);
    }
    tech.initial_tech_tiers
        .retain(|_, track_tiers| !track_tiers.is_empty());

    Ok(())
}

// ---------------------------------------------------------------------------
// 7. Unit Types Validation & Normalization
// ---------------------------------------------------------------------------

/// Read-only view of the shared economic cost and R&D track fields present on every ground, naval,
/// and air unit type definition.
struct SharedUnitCostsRef<'a> {
    ic_cost: i64,
    manpower_cost: i64,
    material_costs: &'a MaterialMap,
    refit_material_costs: &'a MaterialMap,
    tech_track: Option<&'a TechTrackId>,
}

/// Validates non-negative IC/manpower/material costs and optional `tech_track` reference across all
/// unit domains read-only.
fn validate_shared_unit_costs_readonly(
    costs: SharedUnitCostsRef<'_>,
    tech: &TechSpec,
    reject_zero_materials: bool,
    file: &str,
    field_prefix: &str,
) -> Result<(), ScenarioError> {
    if costs.ic_cost < 0 {
        return Err(validation_error(
            file,
            format!("{field_prefix}.ic_cost"),
            "unit ic_cost must be >= 0",
        ));
    }
    if costs.manpower_cost < 0 {
        return Err(validation_error(
            file,
            format!("{field_prefix}.manpower_cost"),
            "unit manpower_cost must be >= 0",
        ));
    }
    validate_material_map_readonly(
        costs.material_costs,
        reject_zero_materials,
        file,
        &format!("{field_prefix}.material_costs"),
    )?;
    validate_material_map_readonly(
        costs.refit_material_costs,
        reject_zero_materials,
        file,
        &format!("{field_prefix}.refit_material_costs"),
    )?;
    if let Some(tech_track_id) = costs.tech_track
        && !tech.tracks.contains_key(tech_track_id)
    {
        return Err(validation_error(
            file,
            format!("{field_prefix}.tech_track"),
            "unit tech_track references unknown tech track",
        ));
    }
    Ok(())
}

/// Validates unit type stat bounds, global [`UnitTypeId`] uniqueness, tech-track references, and
/// material cost maps read-only.
fn validate_unit_types_readonly(
    unit_types: &UnitTypesSpec,
    tech: &TechSpec,
    reject_zero_materials: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    let mut seen_unit_type_ids: BTreeSet<&UnitTypeId> = BTreeSet::new();

    for (unit_index, (unit_type_id, ground_unit)) in unit_types.ground.iter().enumerate() {
        seen_unit_type_ids.insert(unit_type_id);
        if ground_unit.max_strength == 0 {
            return Err(validation_error(
                file,
                format!("ground[{unit_index}].max_strength"),
                "ground unit max_strength must be > 0",
            ));
        }
        if ground_unit.hardness_bps > MAX_BPS {
            return Err(validation_error(
                file,
                format!("ground[{unit_index}].hardness_bps"),
                "ground unit hardness_bps must be <= 10000",
            ));
        }
        if ground_unit.movement_points == 0 {
            return Err(validation_error(
                file,
                format!("ground[{unit_index}].movement_points"),
                "ground unit movement_points must be > 0",
            ));
        }
        validate_shared_unit_costs_readonly(
            SharedUnitCostsRef {
                ic_cost: ground_unit.ic_cost,
                manpower_cost: ground_unit.manpower_cost,
                material_costs: &ground_unit.material_costs,
                refit_material_costs: &ground_unit.refit_material_costs,
                tech_track: ground_unit.tech_track.as_ref(),
            },
            tech,
            reject_zero_materials,
            file,
            &format!("ground[{unit_index}]"),
        )?;
    }

    for (unit_index, (unit_type_id, naval_ship)) in unit_types.naval.iter().enumerate() {
        if !seen_unit_type_ids.insert(unit_type_id) {
            return Err(validation_error(
                file,
                format!("naval[{unit_index}]"),
                "UnitTypeId must be globally unique across ground, naval, and air domains",
            ));
        }
        if naval_ship.max_hp == 0 {
            return Err(validation_error(
                file,
                format!("naval[{unit_index}].max_hp"),
                "naval ship max_hp must be > 0",
            ));
        }
        if naval_ship.speed_knots == 0 {
            return Err(validation_error(
                file,
                format!("naval[{unit_index}].speed_knots"),
                "naval ship speed_knots must be > 0",
            ));
        }
        if naval_ship.range_hexes == 0 {
            return Err(validation_error(
                file,
                format!("naval[{unit_index}].range_hexes"),
                "naval ship range_hexes must be > 0",
            ));
        }
        validate_shared_unit_costs_readonly(
            SharedUnitCostsRef {
                ic_cost: naval_ship.ic_cost,
                manpower_cost: naval_ship.manpower_cost,
                material_costs: &naval_ship.material_costs,
                refit_material_costs: &naval_ship.refit_material_costs,
                tech_track: naval_ship.tech_track.as_ref(),
            },
            tech,
            reject_zero_materials,
            file,
            &format!("naval[{unit_index}]"),
        )?;
    }

    for (unit_index, (unit_type_id, air_wing)) in unit_types.air.iter().enumerate() {
        if !seen_unit_type_ids.insert(unit_type_id) {
            return Err(validation_error(
                file,
                format!("air[{unit_index}]"),
                "UnitTypeId must be globally unique across ground, naval, and air domains",
            ));
        }
        if air_wing.max_strength == 0 {
            return Err(validation_error(
                file,
                format!("air[{unit_index}].max_strength"),
                "air wing max_strength must be > 0",
            ));
        }
        if air_wing.range_hexes == 0 {
            return Err(validation_error(
                file,
                format!("air[{unit_index}].range_hexes"),
                "air wing range_hexes must be > 0",
            ));
        }
        validate_shared_unit_costs_readonly(
            SharedUnitCostsRef {
                ic_cost: air_wing.ic_cost,
                manpower_cost: air_wing.manpower_cost,
                material_costs: &air_wing.material_costs,
                refit_material_costs: &air_wing.refit_material_costs,
                tech_track: air_wing.tech_track.as_ref(),
            },
            tech,
            reject_zero_materials,
            file,
            &format!("air[{unit_index}]"),
        )?;
    }

    Ok(())
}

/// Validates unit type stat bounds, global [`UnitTypeId`] uniqueness across ground/naval/air
/// domains, tech-track references, and canonical zero-stripping of material cost maps (`REV-034`).
fn validate_and_normalize_unit_types(
    unit_types: &mut UnitTypesSpec,
    tech: &TechSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_unit_types_readonly(unit_types, tech, false, file)?;
    for ground_unit in unit_types.ground.values_mut() {
        ground_unit.material_costs.retain(|_, &mut q| q > 0);
        ground_unit.refit_material_costs.retain(|_, &mut q| q > 0);
    }
    for naval_ship in unit_types.naval.values_mut() {
        naval_ship.material_costs.retain(|_, &mut q| q > 0);
        naval_ship.refit_material_costs.retain(|_, &mut q| q > 0);
    }
    for air_wing in unit_types.air.values_mut() {
        air_wing.material_costs.retain(|_, &mut q| q > 0);
        air_wing.refit_material_costs.retain(|_, &mut q| q > 0);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 8-10. Uniform Land Basing, Command Trees, and OOB Validation
// ---------------------------------------------------------------------------

/// Precomputed per-`MajorPower` command-tree index used by `RolesSpec` validation (`CINV-6`).
struct PowerCommandIndex {
    high_command_by_power: BTreeMap<MajorPowerId, CommandNodeId>,
    theaters_by_power: BTreeMap<MajorPowerId, BTreeSet<CommandNodeId>>,
}

/// Required parent tier in the strict 3-tier command hierarchy
/// (`NationalHighCommand -> TheaterBranchCommand -> FieldHq`, `CINV-6`).
#[derive(Debug, Clone, Copy)]
enum ExpectedParentTier {
    NationalHighCommand,
    TheaterBranchCommand,
}

impl ExpectedParentTier {
    /// Returns `true` when `kind` satisfies this required parent tier.
    const fn matches_kind(self, kind: CommandNodeKind) -> bool {
        match self {
            Self::NationalHighCommand => matches!(kind, CommandNodeKind::NationalHighCommand),
            Self::TheaterBranchCommand => matches!(kind, CommandNodeKind::TheaterBranchCommand),
        }
    }

    /// Returns the static error message when `parent` is omitted.
    const fn missing_parent_message(self) -> &'static str {
        match self {
            Self::NationalHighCommand => {
                "TheaterBranchCommand must specify a NationalHighCommand parent"
            }
            Self::TheaterBranchCommand => "FieldHq must specify a TheaterBranchCommand parent",
        }
    }

    /// Returns the static error message when `parent.kind` is the wrong tier.
    const fn wrong_kind_message(self) -> &'static str {
        match self {
            Self::NationalHighCommand => "TheaterBranchCommand parent must be NationalHighCommand",
            Self::TheaterBranchCommand => {
                "FieldHq parent must be TheaterBranchCommand (FieldHq->FieldHq is forbidden)"
            }
        }
    }
}

/// Land-based active turn-0 OOB placement category for [`validate_active_placement_common`].
#[derive(Debug, Clone, Copy)]
enum ActivePlacementKind {
    GroundUnit,
    PortShip,
    AirWing,
}

impl ActivePlacementKind {
    /// Returns the `OobSpec` table name used in non-reflecting `field_path` reporting.
    const fn collection_name(self) -> &'static str {
        match self {
            Self::GroundUnit => "ground_units",
            Self::PortShip => "port_ships",
            Self::AirWing => "air_wings",
        }
    }

    /// Returns the readiness field name (`strength_bps` or `hp_bps`).
    const fn readiness_field(self) -> &'static str {
        match self {
            Self::GroundUnit | Self::AirWing => "strength_bps",
            Self::PortShip => "hp_bps",
        }
    }

    /// Returns the static error message when readiness is outside `1..=10000`.
    const fn readiness_error(self) -> &'static str {
        match self {
            Self::GroundUnit => "ground unit strength_bps must be in 1..=10000",
            Self::PortShip => "port ship hp_bps must be in 1..=10000",
            Self::AirWing => "air wing strength_bps must be in 1..=10000",
        }
    }

    /// Returns the coordinate field name (`hex`, `port_hex`, or `airfield_hex`).
    const fn hex_field(self) -> &'static str {
        match self {
            Self::GroundUnit => "hex",
            Self::PortShip => "port_hex",
            Self::AirWing => "airfield_hex",
        }
    }
}

/// Borrowed common fields of a land-based active turn-0 OOB placement (`ground_units`,
/// `port_ships`, or `air_wings`).
struct ActiveLandPlacement<'a> {
    kind: ActivePlacementKind,
    entry_index: usize,
    owner_nation: &'a NationId,
    command_node_id: &'a CommandNodeId,
    hex: HexCoord,
    readiness_bps: u16,
    experience_bps: Option<u16>,
}

/// Uniform land-hex and cross-power basing validator (`REV-032`, `REV-070`, `RSK-121`).
///
/// Enforces:
/// - `coord` is in bounds and on land
/// - `hex.initial_owner.is_some()` (and not owned by an unaligned neutral minor)
/// - Intra-power basing (same controlling `MajorPower`) is always allowed, even pre-war
/// - Cross-power basing (distinct controlling `MajorPower`s) requires same playable `Side`
///   and BOTH controlling `MajorPower`s having `initial_belligerent == true`.
fn validate_land_basing(
    coord: HexCoord,
    actor_controlling_power: &MajorPowerId,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<HexDef, ScenarioError> {
    let Some(hex) = map.hex_at(coord) else {
        return Err(validation_error(
            file,
            field_path,
            "hex coordinate is out of bounds",
        ));
    };
    if !hex.terrain.is_land() {
        return Err(validation_error(
            file,
            field_path,
            "placement must be on a land hex",
        ));
    }
    let Some(ref hex_owner) = hex.initial_owner else {
        return Err(validation_error(
            file,
            field_path,
            "placement hex must have an initial_owner",
        ));
    };

    let hex_controlling_power = match hex_owner {
        NationId::Major { id } => id,
        NationId::Minor { id } => {
            let Some(minor) = factions.minor_nations.get(id) else {
                return Err(validation_error(
                    file,
                    field_path,
                    "placement hex owner does not exist",
                ));
            };
            let Some(ref controlling_power) = minor.controlling_major_power else {
                return Err(validation_error(
                    file,
                    field_path,
                    "active forces, Field HQs, and fixed attachments cannot base on an unaligned neutral minor hex",
                ));
            };
            controlling_power
        }
    };

    if actor_controlling_power != hex_controlling_power {
        let Some(actor_power) = factions.major_powers.get(actor_controlling_power) else {
            return Err(validation_error(
                file,
                field_path,
                "controlling major power does not exist",
            ));
        };
        let Some(hex_power) = factions.major_powers.get(hex_controlling_power) else {
            return Err(validation_error(
                file,
                field_path,
                "hex controlling major power does not exist",
            ));
        };
        if actor_power.side_id != hex_power.side_id {
            return Err(validation_error(
                file,
                field_path,
                "cross-power basing requires both controlling powers on the same playable side",
            ));
        }
        if !actor_power.initial_belligerent || !hex_power.initial_belligerent {
            return Err(validation_error(
                file,
                field_path,
                "cross-power basing requires both controlling powers to have initial_belligerent = true",
            ));
        }
    }

    Ok(hex)
}

/// Validates that `command_node_id` exists, belongs to `expected_major_power`, and is an
/// operational node (`TheaterBranchCommand` or `FieldHq`, never `NationalHighCommand`) (`CINV-6`).
fn validate_active_command_node(
    command_node_id: &CommandNodeId,
    expected_major_power: &MajorPowerId,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    let Some(node) = command_nodes.get(command_node_id) else {
        return Err(validation_error(
            file,
            field_path,
            "command_node_id does not exist in oob.command_nodes",
        ));
    };
    if &node.major_power_id != expected_major_power {
        return Err(validation_error(
            file,
            field_path,
            "command_node_id must belong to the owning or controlling major power",
        ));
    }
    if !matches!(
        node.kind,
        CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
    ) {
        return Err(validation_error(
            file,
            field_path,
            "active command_node_id must reference a TheaterBranchCommand or FieldHq, never NationalHighCommand",
        ));
    }
    Ok(())
}

/// Validates that a non-root command node (`TheaterBranchCommand` or `FieldHq`) specifies a
/// non-self, existing, same-power parent of the exact required tier (`CINV-6`).
fn validate_command_parent(
    node_id: &CommandNodeId,
    node: &CommandNodeDef,
    expected_parent: ExpectedParentTier,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
    node_index: usize,
) -> Result<(), ScenarioError> {
    let field_path = format!("command_nodes[{node_index}].parent");
    let Some(ref parent_id) = node.parent else {
        return Err(validation_error(
            file,
            field_path,
            expected_parent.missing_parent_message(),
        ));
    };
    if parent_id == node_id {
        return Err(validation_error(
            file,
            field_path,
            "command node cannot be its own parent",
        ));
    }
    let Some(parent_node) = command_nodes.get(parent_id) else {
        return Err(validation_error(
            file,
            field_path,
            "command node parent does not exist",
        ));
    };
    if parent_node.major_power_id != node.major_power_id {
        return Err(validation_error(
            file,
            field_path,
            "command node parent must belong to the same major power",
        ));
    }
    if !expected_parent.matches_kind(parent_node.kind) {
        return Err(validation_error(
            file,
            field_path,
            expected_parent.wrong_kind_message(),
        ));
    }
    Ok(())
}

/// Validates the strict 3-tier command hierarchy (`NationalHighCommand -> TheaterBranchCommand ->
/// FieldHq`), per-power high-command uniqueness, `MAX_THEATERS_PER_POWER` ceiling, and uniform
/// `FieldHq` land basing (`CINV-6`, `RSK-041`, `REV-032`).
fn validate_command_trees(
    oob: &OobSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
) -> Result<PowerCommandIndex, ScenarioError> {
    let mut high_command_by_power: BTreeMap<MajorPowerId, CommandNodeId> = BTreeMap::new();
    let mut theaters_by_power: BTreeMap<MajorPowerId, BTreeSet<CommandNodeId>> = BTreeMap::new();
    for major_power_id in factions.major_powers.keys() {
        theaters_by_power.insert(major_power_id.clone(), BTreeSet::new());
    }

    for (node_index, (node_id, node)) in oob.command_nodes.iter().enumerate() {
        if !factions.major_powers.contains_key(&node.major_power_id) {
            return Err(validation_error(
                file,
                format!("command_nodes[{node_index}].major_power_id"),
                "command node must be owned by a valid MajorPower",
            ));
        }

        match node.kind {
            CommandNodeKind::NationalHighCommand => {
                if node.parent.is_some() {
                    return Err(validation_error(
                        file,
                        format!("command_nodes[{node_index}].parent"),
                        "NationalHighCommand must have parent = None",
                    ));
                }
                if high_command_by_power
                    .insert(node.major_power_id.clone(), node_id.clone())
                    .is_some()
                {
                    return Err(validation_error(
                        file,
                        format!("command_nodes[{node_index}]"),
                        "each major power must have exactly one NationalHighCommand",
                    ));
                }
            }
            CommandNodeKind::TheaterBranchCommand => {
                validate_command_parent(
                    node_id,
                    node,
                    ExpectedParentTier::NationalHighCommand,
                    &oob.command_nodes,
                    file,
                    node_index,
                )?;
                if let Some(theaters) = theaters_by_power.get_mut(&node.major_power_id) {
                    theaters.insert(node_id.clone());
                }
            }
            CommandNodeKind::FieldHq { hex } => {
                validate_command_parent(
                    node_id,
                    node,
                    ExpectedParentTier::TheaterBranchCommand,
                    &oob.command_nodes,
                    file,
                    node_index,
                )?;
                validate_land_basing(
                    hex,
                    &node.major_power_id,
                    map,
                    factions,
                    file,
                    &format!("command_nodes[{node_index}].kind.hex"),
                )?;
            }
        }
    }

    for major_power_id in factions.major_powers.keys() {
        if !high_command_by_power.contains_key(major_power_id) {
            return Err(validation_error(
                file,
                "command_nodes",
                "each major power must declare exactly one NationalHighCommand",
            ));
        }
        let theater_count = theaters_by_power
            .get(major_power_id)
            .map_or(0, BTreeSet::len);
        if theater_count > MAX_THEATERS_PER_POWER {
            return Err(validation_error(
                file,
                "command_nodes",
                "major power exceeds MAX_THEATERS_PER_POWER TheaterBranchCommand nodes",
            ));
        }
    }

    Ok(PowerCommandIndex {
        high_command_by_power,
        theaters_by_power,
    })
}

/// Verifies that every pre-aligned minor nation's `default_command_node_id` references a valid
/// operational command node owned by its `controlling_major_power` (`CINV-6`).
fn validate_factions_command_bindings(
    factions: &FactionsSpec,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
) -> Result<(), ScenarioError> {
    for (minor_index, minor) in factions.minor_nations.values().enumerate() {
        if let Some(ref controlling_power) = minor.controlling_major_power {
            let Some(ref command_node_id) = minor.default_command_node_id else {
                return Err(validation_error(
                    file,
                    format!("minor_nations[{minor_index}].default_command_node_id"),
                    "aligned minor nation must specify default_command_node_id",
                ));
            };
            validate_active_command_node(
                command_node_id,
                controlling_power,
                command_nodes,
                file,
                &format!("minor_nations[{minor_index}].default_command_node_id"),
            )?;
        }
    }
    Ok(())
}

/// Validates active-owner resolution, operational command-node binding, readiness/experience
/// basis-point bounds, and uniform land/cross-power basing shared across `ground_units`,
/// `port_ships`, and `air_wings` (`REV-032`, `REV-070`), returning the resolved [`HexDef`].
fn validate_active_placement_common(
    placement: ActiveLandPlacement<'_>,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
) -> Result<HexDef, ScenarioError> {
    let collection = placement.kind.collection_name();
    let entry_index = placement.entry_index;

    let controlling_major_power = resolve_active_owner_major_power(
        placement.owner_nation,
        factions,
        file,
        &format!("{collection}[{entry_index}].owner_nation"),
    )?;
    validate_active_command_node(
        placement.command_node_id,
        controlling_major_power,
        command_nodes,
        file,
        &format!("{collection}[{entry_index}].command_node_id"),
    )?;
    if placement.readiness_bps == 0 || placement.readiness_bps > MAX_BPS {
        return Err(validation_error(
            file,
            format!(
                "{collection}[{entry_index}].{}",
                placement.kind.readiness_field()
            ),
            placement.kind.readiness_error(),
        ));
    }
    if let Some(experience_bps) = placement.experience_bps
        && experience_bps > MAX_BPS
    {
        return Err(validation_error(
            file,
            format!("{collection}[{entry_index}].experience_bps"),
            "ground unit experience_bps must be <= 10000",
        ));
    }
    validate_land_basing(
        placement.hex,
        controlling_major_power,
        map,
        factions,
        file,
        &format!("{collection}[{entry_index}].{}", placement.kind.hex_field()),
    )
}

/// Validates turn-0 ground unit placements (ground unit type, common placement invariants, and
/// at most one primary ground unit per hex).
fn validate_ground_units(
    oob: &OobSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    let mut occupied_ground_hexes: BTreeSet<HexCoord> = BTreeSet::new();
    for (unit_index, unit) in oob.ground_units.values().enumerate() {
        if !unit_types.ground.contains_key(&unit.unit_type_id) {
            return Err(validation_error(
                file,
                format!("ground_units[{unit_index}].unit_type_id"),
                "ground unit must reference a ground unit_type_id",
            ));
        }
        validate_active_placement_common(
            ActiveLandPlacement {
                kind: ActivePlacementKind::GroundUnit,
                entry_index: unit_index,
                owner_nation: &unit.owner_nation,
                command_node_id: &unit.command_node_id,
                hex: unit.hex,
                readiness_bps: unit.strength_bps,
                experience_bps: Some(unit.experience_bps),
            },
            &oob.command_nodes,
            map,
            factions,
            file,
        )?;
        if !occupied_ground_hexes.insert(unit.hex) {
            return Err(validation_error(
                file,
                format!("ground_units[{unit_index}].hex"),
                "at most one primary ground unit may occupy a hex",
            ));
        }
    }
    Ok(())
}

/// Validates turn-0 port ships (naval unit type, common placement invariants, and `port_level > 0`),
/// returning the set of claimed [`ShipId`]s for global uniqueness verification across `task_forces`.
fn validate_port_ships(
    oob: &OobSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    file: &str,
) -> Result<BTreeSet<ShipId>, ScenarioError> {
    let mut seen_ship_ids: BTreeSet<ShipId> = BTreeSet::new();
    for (ship_index, (ship_id, ship)) in oob.port_ships.iter().enumerate() {
        seen_ship_ids.insert(ship_id.clone());
        if !unit_types.naval.contains_key(&ship.unit_type_id) {
            return Err(validation_error(
                file,
                format!("port_ships[{ship_index}].unit_type_id"),
                "port ship must reference a naval unit_type_id",
            ));
        }
        let hex = validate_active_placement_common(
            ActiveLandPlacement {
                kind: ActivePlacementKind::PortShip,
                entry_index: ship_index,
                owner_nation: &ship.owner_nation,
                command_node_id: &ship.command_node_id,
                hex: ship.port_hex,
                readiness_bps: ship.hp_bps,
                experience_bps: None,
            },
            &oob.command_nodes,
            map,
            factions,
            file,
        )?;
        if hex.port_level == 0 {
            return Err(validation_error(
                file,
                format!("port_ships[{ship_index}].port_hex"),
                "port ship must be stationed at a land hex with port_level > 0",
            ));
        }
    }
    Ok(seen_ship_ids)
}

/// Validates turn-0 naval task forces (non-empty rosters, sea-hex placement, zero opposing-side
/// overlap on a sea hex (`REV-096`), and global [`ShipId`] uniqueness across `port_ships` and
/// `task_forces`).
fn validate_task_forces(
    oob: &OobSpec,
    seen_ship_ids: &mut BTreeSet<ShipId>,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    let mut sea_hex_sides: BTreeMap<HexCoord, PlayableSide> = BTreeMap::new();
    for (task_force_index, task_force) in oob.task_forces.values().enumerate() {
        if task_force.ships.is_empty() {
            return Err(validation_error(
                file,
                format!("task_forces[{task_force_index}].ships"),
                "task force must contain at least one ship",
            ));
        }
        let controlling_major_power = resolve_active_owner_major_power(
            &task_force.owner_nation,
            factions,
            file,
            &format!("task_forces[{task_force_index}].owner_nation"),
        )?;
        validate_active_command_node(
            &task_force.command_node_id,
            controlling_major_power,
            &oob.command_nodes,
            file,
            &format!("task_forces[{task_force_index}].command_node_id"),
        )?;
        let Some(hex) = map.hex_at(task_force.sea_hex) else {
            return Err(validation_error(
                file,
                format!("task_forces[{task_force_index}].sea_hex"),
                "task force sea_hex is out of bounds",
            ));
        };
        if !hex.terrain.is_sea() {
            return Err(validation_error(
                file,
                format!("task_forces[{task_force_index}].sea_hex"),
                "task force must be placed on an Ocean or Coastal hex",
            ));
        }
        let Some(task_force_side) = playable_side_of_major_power(controlling_major_power, factions)
        else {
            return Err(validation_error(
                file,
                format!("task_forces[{task_force_index}].owner_nation"),
                "task force controlling power must belong to a playable side",
            ));
        };
        if let Some(&existing_side) = sea_hex_sides.get(&task_force.sea_hex) {
            if existing_side != task_force_side {
                return Err(validation_error(
                    file,
                    format!("task_forces[{task_force_index}].sea_hex"),
                    "opposing sides cannot share a sea hex with turn-0 task forces",
                ));
            }
        } else {
            sea_hex_sides.insert(task_force.sea_hex, task_force_side);
        }

        for (ship_index, (ship_id, ship)) in task_force.ships.iter().enumerate() {
            if !seen_ship_ids.insert(ship_id.clone()) {
                return Err(validation_error(
                    file,
                    format!("task_forces[{task_force_index}].ships[{ship_index}]"),
                    "ShipId must be globally unique across port_ships and task_forces",
                ));
            }
            if !unit_types.naval.contains_key(&ship.unit_type_id) {
                return Err(validation_error(
                    file,
                    format!("task_forces[{task_force_index}].ships[{ship_index}].unit_type_id"),
                    "task force ship must reference a naval unit_type_id",
                ));
            }
            if ship.hp_bps == 0 || ship.hp_bps > MAX_BPS {
                return Err(validation_error(
                    file,
                    format!("task_forces[{task_force_index}].ships[{ship_index}].hp_bps"),
                    "task force ship hp_bps must be in 1..=10000",
                ));
            }
        }
    }
    Ok(())
}

/// Validates turn-0 air wings (air unit type, common placement invariants, and
/// `airfield_level > 0`).
fn validate_air_wings(
    oob: &OobSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    for (wing_index, air_wing) in oob.air_wings.values().enumerate() {
        if !unit_types.air.contains_key(&air_wing.unit_type_id) {
            return Err(validation_error(
                file,
                format!("air_wings[{wing_index}].unit_type_id"),
                "air wing must reference an air unit_type_id",
            ));
        }
        let hex = validate_active_placement_common(
            ActiveLandPlacement {
                kind: ActivePlacementKind::AirWing,
                entry_index: wing_index,
                owner_nation: &air_wing.owner_nation,
                command_node_id: &air_wing.command_node_id,
                hex: air_wing.airfield_hex,
                readiness_bps: air_wing.strength_bps,
                experience_bps: None,
            },
            &oob.command_nodes,
            map,
            factions,
            file,
        )?;
        if hex.airfield_level == 0 {
            return Err(validation_error(
                file,
                format!("air_wings[{wing_index}].airfield_hex"),
                "air wing must be stationed at a land hex with airfield_level > 0",
            ));
        }
    }
    Ok(())
}

/// Validates fixed hex attachments read-only, optionally enforcing canonical ascending `id` order.
fn validate_fixed_attachments_readonly(
    fixed_attachments: &[FixedAttachmentPlacement],
    map: &MapBundle,
    factions: &FactionsSpec,
    require_sorted: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    let mut seen_attachment_ids: BTreeSet<&AttachmentId> = BTreeSet::new();
    let mut previous_id: Option<&AttachmentId> = None;
    for (attachment_index, attachment) in fixed_attachments.iter().enumerate() {
        if !seen_attachment_ids.insert(&attachment.id) {
            return Err(validation_error(
                file,
                format!("fixed_attachments[{attachment_index}].id"),
                "duplicate fixed attachment id",
            ));
        }
        if require_sorted
            && let Some(previous) = previous_id
            && previous >= &attachment.id
        {
            return Err(validation_error(
                file,
                format!("fixed_attachments[{attachment_index}].id"),
                "canonical fixed_attachments must be strictly sorted by id",
            ));
        }
        previous_id = Some(&attachment.id);
        if !factions.major_powers.contains_key(&attachment.owner_power) {
            return Err(validation_error(
                file,
                format!("fixed_attachments[{attachment_index}].owner_power"),
                "fixed attachment owner_power does not exist",
            ));
        }
        validate_land_basing(
            attachment.hex,
            &attachment.owner_power,
            map,
            factions,
            file,
            &format!("fixed_attachments[{attachment_index}].hex"),
        )?;
        if attachment.coastal_battery > 0 && !has_sea_neighbor(map, attachment.hex) {
            return Err(validation_error(
                file,
                format!("fixed_attachments[{attachment_index}].coastal_battery"),
                "fixed attachment with coastal_battery > 0 must be adjacent to an Ocean or Coastal hex",
            ));
        }
    }
    Ok(())
}

/// Validates fixed hex attachments (unique [`AttachmentId`], valid `owner_power`, uniform land
/// basing, and coastal adjacency for coastal batteries) and sorts canonically by `id` (`REV-034`).
fn validate_and_sort_fixed_attachments(
    fixed_attachments: &mut [FixedAttachmentPlacement],
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_fixed_attachments_readonly(fixed_attachments, map, factions, false, file)?;
    fixed_attachments.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(())
}

/// Validates mobilization templates for unaligned and `spawnable_midgame` minor nations read-only,
/// optionally rejecting empty rosters and unsorted entries when enforcing canonical normalization.
fn validate_minor_mobilization_readonly(
    minor_mobilization_forces: &BTreeMap<MinorNationId, Vec<MobilizationUnitDef>>,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    require_canonical: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    for (minor_index, (minor_id, units)) in minor_mobilization_forces.iter().enumerate() {
        let Some(minor) = factions.minor_nations.get(minor_id) else {
            return Err(validation_error(
                file,
                format!("minor_mobilization_forces[{minor_index}]"),
                "minor_mobilization_forces references unknown minor nation",
            ));
        };
        if minor.controlling_major_power.is_some() {
            return Err(validation_error(
                file,
                format!("minor_mobilization_forces[{minor_index}]"),
                "pre-aligned minor nation cannot declare minor_mobilization_forces",
            ));
        }
        if require_canonical && units.is_empty() {
            return Err(validation_error(
                file,
                format!("minor_mobilization_forces[{minor_index}]"),
                "canonical minor_mobilization_forces must not contain empty rosters",
            ));
        }

        let mut minor_ground_hexes: BTreeSet<HexCoord> = BTreeSet::new();
        let mut previous_sort_key: Option<((u16, u16), &UnitTypeId)> = None;
        for (unit_index, unit) in units.iter().enumerate() {
            let current_sort_key = (unit.hex.row_major_key(), &unit.unit_type_id);
            if require_canonical
                && let Some(previous_key) = previous_sort_key
                && previous_key > current_sort_key
            {
                return Err(validation_error(
                    file,
                    format!("minor_mobilization_forces[{minor_index}][{unit_index}]"),
                    "canonical minor_mobilization_forces must be sorted by (y, x, unit_type_id)",
                ));
            }
            previous_sort_key = Some(current_sort_key);

            let Some(domain) = unit_type_domain(unit_types, &unit.unit_type_id) else {
                return Err(validation_error(
                    file,
                    format!("minor_mobilization_forces[{minor_index}][{unit_index}].unit_type_id"),
                    "mobilization unit references unknown unit_type_id",
                ));
            };
            let Some(hex) = map.hex_at(unit.hex) else {
                return Err(validation_error(
                    file,
                    format!("minor_mobilization_forces[{minor_index}][{unit_index}].hex"),
                    "mobilization unit hex is out of bounds",
                ));
            };
            if !hex.terrain.is_land() {
                return Err(validation_error(
                    file,
                    format!("minor_mobilization_forces[{minor_index}][{unit_index}].hex"),
                    "mobilization unit must be placed on a land hex",
                ));
            }
            if !minor.spawnable_midgame
                && hex.initial_owner.as_ref()
                    != Some(&NationId::Minor {
                        id: minor_id.clone(),
                    })
            {
                return Err(validation_error(
                    file,
                    format!("minor_mobilization_forces[{minor_index}][{unit_index}].hex"),
                    "non-spawnable minor mobilization unit must be placed on a hex owned by that minor",
                ));
            }
            match domain {
                UnitDomain::Ground => {
                    if !minor_ground_hexes.insert(unit.hex) {
                        return Err(validation_error(
                            file,
                            format!("minor_mobilization_forces[{minor_index}][{unit_index}].hex"),
                            "at most one ground mobilization unit per hex per minor nation",
                        ));
                    }
                }
                UnitDomain::Naval => {
                    if hex.port_level == 0 {
                        return Err(validation_error(
                            file,
                            format!("minor_mobilization_forces[{minor_index}][{unit_index}].hex"),
                            "naval mobilization unit requires a land hex with port_level > 0",
                        ));
                    }
                }
                UnitDomain::Air => {
                    if hex.airfield_level == 0 {
                        return Err(validation_error(
                            file,
                            format!("minor_mobilization_forces[{minor_index}][{unit_index}].hex"),
                            "air mobilization unit requires a land hex with airfield_level > 0",
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}

/// Validates mobilization templates for unaligned and `spawnable_midgame` minor nations (land
/// hexes, ownership for non-spawnable minors, domain facility requirements, and at most one
/// ground unit per hex per minor), sorts canonically by `(y, x, unit_type_id)`, and strips empty
/// vectors (`REV-034`).
fn validate_and_normalize_minor_mobilization(
    minor_mobilization_forces: &mut BTreeMap<MinorNationId, Vec<MobilizationUnitDef>>,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_minor_mobilization_readonly(
        minor_mobilization_forces,
        map,
        factions,
        unit_types,
        false,
        file,
    )?;
    for units in minor_mobilization_forces.values_mut() {
        units.sort_by(|left, right| {
            left.hex
                .row_major_key()
                .cmp(&right.hex.row_major_key())
                .then_with(|| left.unit_type_id.cmp(&right.unit_type_id))
        });
    }
    minor_mobilization_forces.retain(|_, units| !units.is_empty());

    Ok(())
}

/// Validates and canonically normalizes all active placements, fixed attachments, and minor
/// mobilization rosters in `OobSpec` (`REV-032`, `REV-034`, `REV-070`, `REV-096`).
fn validate_and_normalize_oob(
    oob: &mut OobSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_ground_units(oob, map, factions, unit_types, file)?;
    let mut seen_ship_ids = validate_port_ships(oob, map, factions, unit_types, file)?;
    validate_task_forces(oob, &mut seen_ship_ids, map, factions, unit_types, file)?;
    validate_air_wings(oob, map, factions, unit_types, file)?;
    validate_and_sort_fixed_attachments(&mut oob.fixed_attachments, map, factions, file)?;
    validate_and_normalize_minor_mobilization(
        &mut oob.minor_mobilization_forces,
        map,
        factions,
        unit_types,
        file,
    )
}

// ---------------------------------------------------------------------------
// 11. Economy & Convoys Validation & Normalization
// ---------------------------------------------------------------------------

/// Returns `true` when `coord` has at least one in-bounds `odd-q` sea neighbor belonging to
/// `target_sea_zone`.
fn is_adjacent_to_sea_zone(map: &MapBundle, coord: HexCoord, target_sea_zone: &SeaZoneId) -> bool {
    odd_q_neighbors(coord, map.width, map.height).any(|(_, neighbor_coord)| {
        map.hex_at(neighbor_coord).is_some_and(|neighbor_hex| {
            neighbor_hex.terrain.is_sea()
                && neighbor_hex.sea_zone_id.as_ref() == Some(target_sea_zone)
        })
    })
}

/// Validates `initial_stockpiles` keys match `factions.major_powers` 1:1 and checks fuel,
/// manpower, and material quantities read-only.
fn validate_initial_stockpiles_readonly(
    initial_stockpiles: &BTreeMap<MajorPowerId, NationEconomyInit>,
    factions: &FactionsSpec,
    reject_zero_materials: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    if !initial_stockpiles.keys().eq(factions.major_powers.keys()) {
        return Err(validation_error(
            file,
            "initial_stockpiles",
            "initial_stockpiles keys must match factions.major_powers exactly",
        ));
    }

    for (power_index, stockpile) in initial_stockpiles.values().enumerate() {
        if stockpile.fuel < 0 {
            return Err(validation_error(
                file,
                format!("initial_stockpiles[{power_index}].fuel"),
                "initial fuel stockpile must be >= 0",
            ));
        }
        if stockpile.manpower < 0 {
            return Err(validation_error(
                file,
                format!("initial_stockpiles[{power_index}].manpower"),
                "initial manpower stockpile must be >= 0",
            ));
        }
        validate_material_map_readonly(
            &stockpile.materials,
            reject_zero_materials,
            file,
            &format!("initial_stockpiles[{power_index}].materials"),
        )?;
    }
    Ok(())
}

/// Validates that `initial_stockpiles` keys match `factions.major_powers` 1:1, rejects negative
/// fuel/manpower/material values, and zero-strips material maps (`REV-034`).
fn validate_initial_stockpiles(
    initial_stockpiles: &mut BTreeMap<MajorPowerId, NationEconomyInit>,
    factions: &FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_initial_stockpiles_readonly(initial_stockpiles, factions, false, file)?;
    for stockpile in initial_stockpiles.values_mut() {
        stockpile.materials.retain(|_, &mut q| q > 0);
    }
    Ok(())
}

/// Validates scenario-wide factory production, conversion, construction, and repair cost bounds
/// read-only.
fn validate_factory_rules_readonly(
    factory_rules: &FactoryRules,
    reject_zero_materials: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    if factory_rules.ic_per_military_factory <= 0 {
        return Err(validation_error(
            file,
            "factory_rules.ic_per_military_factory",
            "ic_per_military_factory must be > 0",
        ));
    }
    if factory_rules.conversion_ic_cost <= 0 {
        return Err(validation_error(
            file,
            "factory_rules.conversion_ic_cost",
            "conversion_ic_cost must be > 0",
        ));
    }
    if factory_rules.min_mobilization_bps_for_conversion > MAX_BPS {
        return Err(validation_error(
            file,
            "factory_rules.min_mobilization_bps_for_conversion",
            "min_mobilization_bps_for_conversion must be <= 10000",
        ));
    }
    if factory_rules.new_military_factory_ic_cost <= 0 {
        return Err(validation_error(
            file,
            "factory_rules.new_military_factory_ic_cost",
            "new_military_factory_ic_cost must be > 0",
        ));
    }
    if factory_rules.mine_build_ic_cost <= 0 {
        return Err(validation_error(
            file,
            "factory_rules.mine_build_ic_cost",
            "mine_build_ic_cost must be > 0",
        ));
    }
    if factory_rules.infra_repair_ic_cost <= 0 {
        return Err(validation_error(
            file,
            "factory_rules.infra_repair_ic_cost",
            "infra_repair_ic_cost must be > 0",
        ));
    }
    validate_material_map_readonly(
        &factory_rules.input_recipe,
        reject_zero_materials,
        file,
        "factory_rules.input_recipe",
    )
}

/// Validates scenario-wide factory production, conversion, construction, and repair cost bounds
/// and zero-strips `input_recipe` (`REV-034`).
fn validate_factory_rules(
    factory_rules: &mut FactoryRules,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_factory_rules_readonly(factory_rules, false, file)?;
    factory_rules.input_recipe.retain(|_, &mut q| q > 0);
    Ok(())
}

/// Validates canonical [`HexId`]-keyed resource deposits read-only (in-bounds land hexes,
/// non-negative fuel yield, and zero-stripped `yield_per_turn`).
fn validate_canonical_deposits(
    deposit_hexes: &BTreeMap<HexId, DepositDef>,
    map: &MapBundle,
    file: &str,
) -> Result<(), ScenarioError> {
    let hex_count = map.hex_count();
    for (deposit_index, (&hex_id, deposit)) in deposit_hexes.iter().enumerate() {
        if hex_id.0 >= hex_count {
            return Err(validation_error(
                file,
                format!("deposit_hexes[{deposit_index}]"),
                "deposit HexId is out of bounds",
            ));
        }
        let Some(coord) = hex_id_to_coord(hex_id, map.width) else {
            return Err(validation_error(
                file,
                format!("deposit_hexes[{deposit_index}]"),
                "deposit HexId is out of bounds",
            ));
        };
        let Some(hex) = map.hex_at(coord) else {
            return Err(validation_error(
                file,
                format!("deposit_hexes[{deposit_index}]"),
                "deposit coordinate is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(validation_error(
                file,
                format!("deposit_hexes[{deposit_index}]"),
                "resource deposit must be placed on a land hex",
            ));
        }
        if deposit.fuel_yield < 0 {
            return Err(validation_error(
                file,
                format!("deposit_hexes[{deposit_index}].fuel_yield"),
                "deposit fuel_yield must be >= 0",
            ));
        }
        validate_material_map_readonly(
            &deposit.yield_per_turn,
            true,
            file,
            &format!("deposit_hexes[{deposit_index}].yield_per_turn"),
        )?;
    }
    Ok(())
}

/// Validates authored resource deposits (unique in-bounds land coordinates, non-negative yields)
/// and normalizes them into canonical [`HexId`]-keyed `deposit_hexes` (`REV-034`).
fn validate_and_normalize_deposits(
    deposits: Vec<DepositPlacement>,
    map: &MapBundle,
    file: &str,
) -> Result<BTreeMap<HexId, DepositDef>, ScenarioError> {
    let mut deposit_hexes: BTreeMap<HexId, DepositDef> = BTreeMap::new();
    for (deposit_index, mut deposit) in deposits.into_iter().enumerate() {
        let Some(hex_id) = deposit.coord.checked_to_hex_id(map.width, map.height) else {
            return Err(validation_error(
                file,
                format!("deposits[{deposit_index}].coord"),
                "deposit coordinate is out of bounds",
            ));
        };
        if deposit_hexes.contains_key(&hex_id) {
            return Err(validation_error(
                file,
                format!("deposits[{deposit_index}].coord"),
                "duplicate deposit coordinate",
            ));
        }
        let Some(hex) = map.hex_at(deposit.coord) else {
            return Err(validation_error(
                file,
                format!("deposits[{deposit_index}].coord"),
                "deposit coordinate is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(validation_error(
                file,
                format!("deposits[{deposit_index}].coord"),
                "resource deposit must be placed on a land hex",
            ));
        }
        if deposit.fuel_yield < 0 {
            return Err(validation_error(
                file,
                format!("deposits[{deposit_index}].fuel_yield"),
                "deposit fuel_yield must be >= 0",
            ));
        }
        validate_and_normalize_material_map(
            &mut deposit.yield_per_turn,
            file,
            &format!("deposits[{deposit_index}].yield_per_turn"),
        )?;
        deposit_hexes.insert(
            hex_id,
            DepositDef {
                yield_per_turn: deposit.yield_per_turn,
                fuel_yield: deposit.fuel_yield,
                starts_developed: deposit.starts_developed,
            },
        );
    }
    Ok(deposit_hexes)
}

/// Validates sea convoy routes read-only (distinct same-side powers, distinct port endpoints,
/// simple adjacent sea-zone path, endpoint sea-zone adjacency, and payloads) (`REV-070`).
fn validate_convoy_routes_readonly(
    convoy_routes: &BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
    map: &MapBundle,
    factions: &FactionsSpec,
    reject_zero_materials: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    for (route_index, route) in convoy_routes.values().enumerate() {
        let Some(sender_power) = factions.major_powers.get(&route.sender) else {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].sender"),
                "convoy route sender does not exist",
            ));
        };
        let Some(receiver_power) = factions.major_powers.get(&route.receiver) else {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].receiver"),
                "convoy route receiver does not exist",
            ));
        };
        if route.sender == route.receiver {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}]"),
                "convoy sender and receiver must be distinct major powers",
            ));
        }
        if sender_power.side_id != receiver_power.side_id {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}]"),
                "convoy sender and receiver must belong to the same playable side",
            ));
        }
        if route.origin_port == route.dest_port {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}]"),
                "convoy origin_port and dest_port must be distinct hexes",
            ));
        }
        let Some(origin_hex) = map.hex_at(route.origin_port) else {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].origin_port"),
                "convoy origin_port is out of bounds",
            ));
        };
        if !origin_hex.terrain.is_land() || origin_hex.port_level == 0 {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].origin_port"),
                "convoy origin_port must be a land hex with port_level > 0",
            ));
        }
        let Some(dest_hex) = map.hex_at(route.dest_port) else {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].dest_port"),
                "convoy dest_port is out of bounds",
            ));
        };
        if !dest_hex.terrain.is_land() || dest_hex.port_level == 0 {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].dest_port"),
                "convoy dest_port must be a land hex with port_level > 0",
            ));
        }

        let (Some(first_sea_zone), Some(last_sea_zone)) =
            (route.sea_zone_path.first(), route.sea_zone_path.last())
        else {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].sea_zone_path"),
                "convoy sea_zone_path must be non-empty",
            ));
        };

        let mut visited_sea_zones: BTreeSet<&SeaZoneId> = BTreeSet::new();
        let mut previous_sea_zone: Option<&SeaZoneId> = None;
        for sea_zone_id in &route.sea_zone_path {
            if !map.sea_zones.contains_key(sea_zone_id) {
                return Err(validation_error(
                    file,
                    format!("convoy_routes[{route_index}].sea_zone_path"),
                    "convoy sea_zone_path references unknown sea zone",
                ));
            }
            if !visited_sea_zones.insert(sea_zone_id) {
                return Err(validation_error(
                    file,
                    format!("convoy_routes[{route_index}].sea_zone_path"),
                    "convoy sea_zone_path must be a simple path with no repeated sea zones",
                ));
            }
            if let Some(previous_id) = previous_sea_zone {
                let is_adjacent = map
                    .sea_zones
                    .get(previous_id)
                    .is_some_and(|sea_zone| sea_zone.adjacent_sea_zones.contains(sea_zone_id));
                if !is_adjacent {
                    return Err(validation_error(
                        file,
                        format!("convoy_routes[{route_index}].sea_zone_path"),
                        "convoy sea_zone_path must step strictly between adjacent sea zones",
                    ));
                }
            }
            previous_sea_zone = Some(sea_zone_id);
        }

        if !is_adjacent_to_sea_zone(map, route.origin_port, first_sea_zone) {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].origin_port"),
                "convoy origin_port must be adjacent to the first sea zone in sea_zone_path",
            ));
        }
        if !is_adjacent_to_sea_zone(map, route.dest_port, last_sea_zone) {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].dest_port"),
                "convoy dest_port must be adjacent to the last sea zone in sea_zone_path",
            ));
        }

        if route.fuel < 0 {
            return Err(validation_error(
                file,
                format!("convoy_routes[{route_index}].fuel"),
                "convoy fuel amount must be >= 0",
            ));
        }
        validate_material_map_readonly(
            &route.materials,
            reject_zero_materials,
            file,
            &format!("convoy_routes[{route_index}].materials"),
        )?;
    }
    Ok(())
}

/// Validates sea convoy routes and strips zero-valued material entries (`REV-034`, `REV-070`).
fn validate_convoy_routes(
    convoy_routes: &mut BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_convoy_routes_readonly(convoy_routes, map, factions, false, file)?;
    for route in convoy_routes.values_mut() {
        route.materials.retain(|_, &mut q| q > 0);
    }
    Ok(())
}

/// Validates and canonically normalizes economy stockpiles, factory rules, resource deposits, and
/// sea convoy routes (`REV-034`, `REV-070`).
fn validate_and_normalize_economy(
    mut raw_economy: RawEconomySpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
) -> Result<EconomySpec, ScenarioError> {
    validate_initial_stockpiles(&mut raw_economy.initial_stockpiles, factions, file)?;
    validate_factory_rules(&mut raw_economy.factory_rules, file)?;
    let deposit_hexes = validate_and_normalize_deposits(raw_economy.deposits, map, file)?;
    validate_convoy_routes(&mut raw_economy.convoy_routes, map, factions, file)?;

    Ok(EconomySpec {
        initial_stockpiles: raw_economy.initial_stockpiles,
        factory_rules: raw_economy.factory_rules,
        deposit_hexes,
        convoy_routes: raw_economy.convoy_routes,
    })
}

// ---------------------------------------------------------------------------
// 12. Declarative Events Validation & Normalization
// ---------------------------------------------------------------------------

/// Shared immutable scenario context needed while validating event triggers and effects.
struct EventValidationContext<'a> {
    map: &'a MapBundle,
    factions: &'a FactionsSpec,
    unit_types: &'a UnitTypesSpec,
    command_nodes: &'a BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &'a str,
}

/// Recursively validates a declarative event [`ConditionExpr`] AST, enforcing maximum nesting
/// depth (`MAX_EVENT_CONDITION_DEPTH`, leaf depth = 1, `RSK-052`), non-empty combinators, valid
/// Gregorian dates, key-policy decision flags, and valid map/faction references.
fn validate_condition_expr(
    condition: &ConditionExpr,
    depth: u8,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if depth > MAX_EVENT_CONDITION_DEPTH {
        return Err(validation_error(
            file,
            field_path,
            "event ConditionExpr depth exceeds MAX_EVENT_CONDITION_DEPTH",
        ));
    }

    match condition {
        ConditionExpr::All { conditions } | ConditionExpr::Any { conditions } => {
            if conditions.is_empty() {
                return Err(validation_error(
                    file,
                    field_path,
                    "ConditionExpr All/Any must contain at least one child condition",
                ));
            }
            let next_depth = depth.saturating_add(1);
            for child_condition in conditions {
                validate_condition_expr(
                    child_condition,
                    next_depth,
                    map,
                    factions,
                    file,
                    field_path,
                )?;
            }
        }
        ConditionExpr::Not {
            condition: inner_condition,
        } => {
            validate_condition_expr(
                inner_condition,
                depth.saturating_add(1),
                map,
                factions,
                file,
                field_path,
            )?;
        }
        ConditionExpr::TurnAtLeast { turn } => {
            if *turn < 1 {
                return Err(validation_error(
                    file,
                    field_path,
                    "ConditionExpr::TurnAtLeast turn must be >= 1",
                ));
            }
        }
        ConditionExpr::DateAtLeast { year, month, day } => {
            validate_gregorian_date(*year, *month, *day, file, field_path)?;
        }
        ConditionExpr::HexControlledBy { hex, side } => {
            let Some(resolved_hex) = map.hex_at(*hex) else {
                return Err(validation_error(
                    file,
                    field_path,
                    "ConditionExpr::HexControlledBy hex is out of bounds",
                ));
            };
            if !resolved_hex.terrain.is_land() {
                return Err(validation_error(
                    file,
                    field_path,
                    "ConditionExpr::HexControlledBy must reference a land hex",
                ));
            }
            if !factions.sides.contains_key(side) {
                return Err(validation_error(
                    file,
                    field_path,
                    "ConditionExpr::HexControlledBy references unknown side",
                ));
            }
        }
        ConditionExpr::NationBelligerent { nation }
        | ConditionExpr::NationCapitulated { nation } => {
            if !nation_exists(nation, factions) {
                return Err(validation_error(
                    file,
                    field_path,
                    "event condition references unknown nation",
                ));
            }
        }
        ConditionExpr::DecisionFlagSet { flag } => {
            validate_clean_string(
                flag,
                MAX_SHORT_TEXT_BYTES,
                StringPolicy::Key,
                ErrorCode::ValidationFailed,
                file,
                field_path,
            )?;
        }
        ConditionExpr::AlignmentAtLeast {
            minor_nation,
            side: _,
            threshold_bps,
        } => {
            if !factions.minor_nations.contains_key(minor_nation) {
                return Err(validation_error(
                    file,
                    field_path,
                    "ConditionExpr::AlignmentAtLeast references unknown minor nation",
                ));
            }
            if *threshold_bps > MAX_BPS {
                return Err(validation_error(
                    file,
                    field_path,
                    "ConditionExpr::AlignmentAtLeast threshold_bps must be <= 10000",
                ));
            }
        }
    }

    Ok(())
}

/// Validates an [`EventEffect::DeclareWar`] effect: both aggressor and target exist and occupy
/// distinct sides.
fn validate_declare_war_effect(
    aggressor: &MajorPowerId,
    target: &NationId,
    factions: &FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    let Some(aggressor_power) = factions.major_powers.get(aggressor) else {
        return Err(validation_error(
            file,
            field_path,
            "DeclareWar aggressor major power does not exist",
        ));
    };
    let target_side = match target {
        NationId::Major { id } => {
            let Some(target_power) = factions.major_powers.get(id) else {
                return Err(validation_error(
                    file,
                    field_path,
                    "DeclareWar target major power does not exist",
                ));
            };
            &target_power.side_id
        }
        NationId::Minor { id } => {
            let Some(target_minor) = factions.minor_nations.get(id) else {
                return Err(validation_error(
                    file,
                    field_path,
                    "DeclareWar target minor nation does not exist",
                ));
            };
            &target_minor.side_id
        }
    };
    if &aggressor_power.side_id == target_side {
        return Err(validation_error(
            file,
            field_path,
            "DeclareWar cannot target a nation on the same side",
        ));
    }
    Ok(())
}

/// Validates an [`EventEffect::AlignMinor`] effect: controlling power exists and the target minor
/// starts unaligned and non-spawnable (`REV-070`).
fn validate_align_minor_effect(
    minor_nation: &MinorNationId,
    controlling_major_power: &MajorPowerId,
    factions: &FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if !factions.major_powers.contains_key(controlling_major_power) {
        return Err(validation_error(
            file,
            field_path,
            "AlignMinor controlling_major_power does not exist",
        ));
    }
    let Some(minor) = factions.minor_nations.get(minor_nation) else {
        return Err(validation_error(
            file,
            field_path,
            "AlignMinor minor_nation does not exist",
        ));
    };
    if minor.controlling_major_power.is_some() || minor.spawnable_midgame {
        return Err(validation_error(
            file,
            field_path,
            "AlignMinor may only target an unaligned, non-spawnable minor nation",
        ));
    }
    Ok(())
}

/// Validates an [`EventEffect::SpawnMinorNation`] effect: controlling power exists and the target
/// minor is marked `spawnable_midgame = true`.
fn validate_spawn_minor_nation_effect(
    minor_nation: &MinorNationId,
    controlling_major_power: &MajorPowerId,
    factions: &FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if !factions.major_powers.contains_key(controlling_major_power) {
        return Err(validation_error(
            file,
            field_path,
            "SpawnMinorNation controlling_major_power does not exist",
        ));
    }
    let Some(minor) = factions.minor_nations.get(minor_nation) else {
        return Err(validation_error(
            file,
            field_path,
            "SpawnMinorNation minor_nation does not exist",
        ));
    };
    if !minor.spawnable_midgame {
        return Err(validation_error(
            file,
            field_path,
            "SpawnMinorNation requires a minor nation with spawnable_midgame = true",
        ));
    }
    Ok(())
}

/// Validates an [`EventEffect::TransferHexes`] effect read-only, optionally enforcing canonical
/// strictly ascending row-major `(y, x)` order (`REV-034`).
fn validate_transfer_hexes_effect_readonly(
    hexes: &[HexCoord],
    new_owner: &NationId,
    context: &EventValidationContext<'_>,
    require_sorted: bool,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if !nation_exists(new_owner, context.factions) {
        return Err(validation_error(
            context.file,
            field_path,
            "TransferHexes new_owner does not exist",
        ));
    }
    let mut seen_coords: BTreeSet<HexCoord> = BTreeSet::new();
    let mut previous_key: Option<(u16, u16)> = None;
    for &coord in hexes {
        let Some(hex) = context.map.hex_at(coord) else {
            return Err(validation_error(
                context.file,
                field_path,
                "TransferHexes coordinate is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(validation_error(
                context.file,
                field_path,
                "TransferHexes can only target land hexes",
            ));
        }
        if !seen_coords.insert(coord) {
            return Err(validation_error(
                context.file,
                field_path,
                "TransferHexes contains duplicate hex coordinates",
            ));
        }
        let current_key = coord.row_major_key();
        if require_sorted
            && let Some(previous) = previous_key
            && previous >= current_key
        {
            return Err(validation_error(
                context.file,
                field_path,
                "canonical TransferHexes coordinates must be strictly sorted in row-major order",
            ));
        }
        previous_key = Some(current_key);
    }
    Ok(())
}

/// Validates an [`EventEffect::SpawnUnit`] effect (known unit type, domain-compatible land hex
/// facilities (`REV-049`), and active vs unaligned/spawnable `command_node_id` presence rules).
fn validate_spawn_unit_effect(
    unit: &MobilizationUnitDef,
    owner_nation: &NationId,
    command_node_id: Option<&CommandNodeId>,
    context: &EventValidationContext<'_>,
    field_path: &str,
) -> Result<(), ScenarioError> {
    let Some(domain) = unit_type_domain(context.unit_types, &unit.unit_type_id) else {
        return Err(validation_error(
            context.file,
            field_path,
            "SpawnUnit references unknown unit_type_id",
        ));
    };
    let Some(hex) = context.map.hex_at(unit.hex) else {
        return Err(validation_error(
            context.file,
            field_path,
            "SpawnUnit hex coordinate is out of bounds",
        ));
    };
    if !hex.terrain.is_land() {
        return Err(validation_error(
            context.file,
            field_path,
            "SpawnUnit must target a land hex",
        ));
    }
    match domain {
        UnitDomain::Ground => {}
        UnitDomain::Naval => {
            if hex.port_level == 0 {
                return Err(validation_error(
                    context.file,
                    field_path,
                    "naval SpawnUnit requires a land hex with port_level > 0",
                ));
            }
        }
        UnitDomain::Air => {
            if hex.airfield_level == 0 {
                return Err(validation_error(
                    context.file,
                    field_path,
                    "air SpawnUnit requires a land hex with airfield_level > 0",
                ));
            }
        }
    }
    match owner_nation {
        NationId::Major { id } => {
            if !context.factions.major_powers.contains_key(id) {
                return Err(validation_error(
                    context.file,
                    field_path,
                    "SpawnUnit owner_nation major power does not exist",
                ));
            }
            let Some(active_command_node_id) = command_node_id else {
                return Err(validation_error(
                    context.file,
                    field_path,
                    "SpawnUnit for a MajorPower requires command_node_id",
                ));
            };
            validate_active_command_node(
                active_command_node_id,
                id,
                context.command_nodes,
                context.file,
                field_path,
            )?;
        }
        NationId::Minor { id } => {
            let Some(minor) = context.factions.minor_nations.get(id) else {
                return Err(validation_error(
                    context.file,
                    field_path,
                    "SpawnUnit owner_nation minor nation does not exist",
                ));
            };
            if let Some(ref controlling_power) = minor.controlling_major_power {
                let Some(active_command_node_id) = command_node_id else {
                    return Err(validation_error(
                        context.file,
                        field_path,
                        "SpawnUnit for a pre-aligned MinorNation requires command_node_id",
                    ));
                };
                validate_active_command_node(
                    active_command_node_id,
                    controlling_power,
                    context.command_nodes,
                    context.file,
                    field_path,
                )?;
            } else if command_node_id.is_some() {
                return Err(validation_error(
                    context.file,
                    field_path,
                    "SpawnUnit for an unaligned or spawnable_midgame MinorNation must omit command_node_id",
                ));
            }
        }
    }
    Ok(())
}

/// Validates an [`EventEffect::GrantResources`] effect read-only.
fn validate_grant_resources_effect_readonly(
    major_power: &MajorPowerId,
    materials: &MaterialMap,
    fuel: i64,
    manpower: i64,
    context: &EventValidationContext<'_>,
    reject_zero_materials: bool,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if !context.factions.major_powers.contains_key(major_power) {
        return Err(validation_error(
            context.file,
            field_path,
            "GrantResources references unknown major power",
        ));
    }
    if fuel < 0 {
        return Err(validation_error(
            context.file,
            field_path,
            "GrantResources fuel must be >= 0",
        ));
    }
    if manpower < 0 {
        return Err(validation_error(
            context.file,
            field_path,
            "GrantResources manpower must be >= 0",
        ));
    }
    validate_material_map_readonly(materials, reject_zero_materials, context.file, field_path)
}

/// Validates a slice of declarative [`EventEffect`]s read-only, optionally enforcing canonical
/// normalization (`TransferHexes` sorted/unique and `GrantResources` zero-stripped).
fn validate_effects_readonly(
    effects: &[EventEffect],
    context: &EventValidationContext<'_>,
    require_canonical: bool,
    base_field_path: &str,
) -> Result<(), ScenarioError> {
    for (effect_index, effect) in effects.iter().enumerate() {
        let field_path = format!("{base_field_path}[{effect_index}]");
        match effect {
            EventEffect::SetBelligerent {
                nation,
                belligerent,
            } => {
                if !*belligerent {
                    return Err(validation_error(
                        context.file,
                        field_path,
                        "SetBelligerent only allows one-way war entry (belligerent = true)",
                    ));
                }
                let _ = resolve_active_owner_major_power(
                    nation,
                    context.factions,
                    context.file,
                    &field_path,
                )?;
            }
            EventEffect::DeclareWar { aggressor, target } => {
                validate_declare_war_effect(
                    aggressor,
                    target,
                    context.factions,
                    context.file,
                    &field_path,
                )?;
            }
            EventEffect::AlignMinor {
                minor_nation,
                controlling_major_power,
            } => {
                validate_align_minor_effect(
                    minor_nation,
                    controlling_major_power,
                    context.factions,
                    context.file,
                    &field_path,
                )?;
            }
            EventEffect::TransferHexes { hexes, new_owner } => {
                validate_transfer_hexes_effect_readonly(
                    hexes,
                    new_owner,
                    context,
                    require_canonical,
                    &field_path,
                )?;
            }
            EventEffect::SpawnMinorNation {
                minor_nation,
                controlling_major_power,
            } => {
                validate_spawn_minor_nation_effect(
                    minor_nation,
                    controlling_major_power,
                    context.factions,
                    context.file,
                    &field_path,
                )?;
            }
            EventEffect::SpawnUnit {
                unit,
                owner_nation,
                command_node_id,
            } => {
                validate_spawn_unit_effect(
                    unit,
                    owner_nation,
                    command_node_id.as_ref(),
                    context,
                    &field_path,
                )?;
            }
            EventEffect::AdjustMorale { nation, delta_bps }
            | EventEffect::AdjustMobilization { nation, delta_bps } => {
                if !nation_exists(nation, context.factions) {
                    return Err(validation_error(
                        context.file,
                        field_path,
                        "morale/mobilization effect references unknown nation",
                    ));
                }
                if !(MIN_DELTA_BPS..=MAX_DELTA_BPS).contains(delta_bps) {
                    return Err(validation_error(
                        context.file,
                        field_path,
                        "morale/mobilization delta_bps must be within -10000..=10000",
                    ));
                }
            }
            EventEffect::SetDecisionFlag { flag, value: _ } => {
                validate_clean_string(
                    flag,
                    MAX_SHORT_TEXT_BYTES,
                    StringPolicy::Key,
                    ErrorCode::ValidationFailed,
                    context.file,
                    &field_path,
                )?;
            }
            EventEffect::GrantResources {
                major_power,
                materials,
                fuel,
                manpower,
            } => {
                validate_grant_resources_effect_readonly(
                    major_power,
                    materials,
                    *fuel,
                    *manpower,
                    context,
                    require_canonical,
                    &field_path,
                )?;
            }
            EventEffect::TriggerVictory { winner: _ } => {}
        }
    }
    Ok(())
}

/// Canonically normalizes validated [`EventEffect`]s (sorting `TransferHexes` and zero-stripping
/// `GrantResources`).
fn normalize_effects_in_place(effects: &mut [EventEffect]) {
    for effect in effects {
        match effect {
            EventEffect::TransferHexes { hexes, .. } => {
                hexes.sort_by_key(|coord| coord.row_major_key());
            }
            EventEffect::GrantResources { materials, .. } => {
                materials.retain(|_, &mut q| q > 0);
            }
            _ => {}
        }
    }
}

/// Validates an event's optional [`DecisionSpec`] read-only.
fn validate_decision_prompt_readonly(
    decision: &DecisionSpec,
    context: &EventValidationContext<'_>,
    require_canonical: bool,
    event_index: usize,
) -> Result<(), ScenarioError> {
    if !context
        .factions
        .major_powers
        .contains_key(&decision.target_major_power)
    {
        return Err(validation_error(
            context.file,
            format!("events[{event_index}].decision_prompt.target_major_power"),
            "decision prompt target_major_power does not exist",
        ));
    }
    validate_clean_string(
        &decision.prompt_key,
        MAX_SHORT_TEXT_BYTES,
        StringPolicy::Key,
        ErrorCode::ValidationFailed,
        context.file,
        &format!("events[{event_index}].decision_prompt.prompt_key"),
    )?;
    if !decision.options.contains_key(&decision.default_option_id) {
        return Err(validation_error(
            context.file,
            format!("events[{event_index}].decision_prompt.default_option_id"),
            "decision default_option_id must exist in decision options",
        ));
    }
    for (option_index, option) in decision.options.values().enumerate() {
        validate_clean_string(
            &option.label_key,
            MAX_SHORT_TEXT_BYTES,
            StringPolicy::Key,
            ErrorCode::ValidationFailed,
            context.file,
            &format!("events[{event_index}].decision_prompt.options[{option_index}].label_key"),
        )?;
        validate_effects_readonly(
            &option.effects,
            context,
            require_canonical,
            &format!("events[{event_index}].decision_prompt.options[{option_index}].effects"),
        )?;
    }
    Ok(())
}

/// Validates all declarative events, triggers, decision prompts, and effects read-only.
fn validate_events_readonly(
    events: &EventsSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    require_canonical: bool,
    file: &str,
) -> Result<(), ScenarioError> {
    let context = EventValidationContext {
        map,
        factions,
        unit_types,
        command_nodes,
        file,
    };

    for (event_index, event) in events.events.values().enumerate() {
        validate_condition_expr(
            &event.condition,
            1,
            map,
            factions,
            file,
            &format!("events[{event_index}].condition"),
        )?;

        if let Some(ref decision) = event.decision_prompt {
            validate_decision_prompt_readonly(decision, &context, require_canonical, event_index)?;
        }

        validate_effects_readonly(
            &event.effects,
            &context,
            require_canonical,
            &format!("events[{event_index}].effects"),
        )?;
    }

    Ok(())
}

/// Validates and canonically normalizes all declarative events, triggers, decision prompts, and
/// effects in `EventsSpec` (`REV-034`, `REV-049`, `REV-070`, `REV-080`).
fn validate_and_normalize_events(
    events: &mut EventsSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_events_readonly(
        events,
        map,
        factions,
        unit_types,
        command_nodes,
        false,
        file,
    )?;
    for event in events.events.values_mut() {
        if let Some(ref mut decision) = event.decision_prompt {
            for option in decision.options.values_mut() {
                normalize_effects_in_place(&mut option.effects);
            }
        }
        normalize_effects_in_place(&mut event.effects);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 13. LLM Staff Topology (`RolesSpec`) Validation
// ---------------------------------------------------------------------------

/// Validates `RolesSpec::staff_cycle` bounds (`1..=MAX_STAFF_STAGES` checked before uniqueness per
/// `REV-092`), unique `stage_id`s, non-empty role sets, monotonic phase order
/// (`Report <= Strategic <= Operational`), phase-compatible archetypes, and unique
/// `(phase, RoleArchetype)` pairs.
fn validate_staff_cycle(roles: &RolesSpec, file: &str) -> Result<(), ScenarioError> {
    if roles.staff_cycle.is_empty() {
        return Err(validation_error(
            file,
            "staff_cycle",
            "staff_cycle must contain at least one stage",
        ));
    }
    // Check MAX_STAFF_STAGES ceiling prior to (phase, RoleArchetype) uniqueness (`REV-092`).
    if roles.staff_cycle.len() > MAX_STAFF_STAGES {
        return Err(validation_error(
            file,
            "staff_cycle",
            "staff_cycle length exceeds MAX_STAFF_STAGES",
        ));
    }

    let mut seen_stage_ids: BTreeSet<&StageId> = BTreeSet::new();
    let mut seen_phase_roles: BTreeSet<(StaffStagePhase, RoleArchetype)> = BTreeSet::new();
    let mut previous_phase: Option<StaffStagePhase> = None;

    for (stage_index, stage) in roles.staff_cycle.iter().enumerate() {
        if !seen_stage_ids.insert(&stage.stage_id) {
            return Err(validation_error(
                file,
                format!("staff_cycle[{stage_index}].stage_id"),
                "duplicate stage_id in staff_cycle",
            ));
        }
        if stage.roles.is_empty() {
            return Err(validation_error(
                file,
                format!("staff_cycle[{stage_index}].roles"),
                "staff_cycle stage must include at least one role archetype",
            ));
        }
        if let Some(prior_phase) = previous_phase
            && stage.phase < prior_phase
        {
            return Err(validation_error(
                file,
                format!("staff_cycle[{stage_index}].phase"),
                "staff_cycle phases must be monotonically ordered (Report <= Strategic <= Operational)",
            ));
        }
        previous_phase = Some(stage.phase);

        for &archetype in &stage.roles {
            let compatible = match stage.phase {
                StaffStagePhase::Report | StaffStagePhase::Operational => {
                    matches!(archetype, RoleArchetype::TheaterBranchCommander)
                }
                StaffStagePhase::Strategic => matches!(
                    archetype,
                    RoleArchetype::CivilianLeadership
                        | RoleArchetype::IntelligenceOffice
                        | RoleArchetype::HighCommand
                ),
            };
            if !compatible {
                return Err(validation_error(
                    file,
                    format!("staff_cycle[{stage_index}].roles"),
                    "role archetype is not allowed in this staff stage phase",
                ));
            }
            if !seen_phase_roles.insert((stage.phase, archetype)) {
                return Err(validation_error(
                    file,
                    format!("staff_cycle[{stage_index}].roles"),
                    "duplicate (phase, role archetype) pair across staff_cycle",
                ));
            }
        }
    }

    Ok(())
}

/// Validates `RolesSpec::power_roles` 1:1 major-power key parity, single-instance national
/// archetypes bound strictly to `NationalHighCommand`, and 1:1 bijection between
/// `TheaterBranchCommander` roles and each major power's `TheaterBranchCommand` nodes (`CINV-6`).
fn validate_power_roles(
    roles: &RolesSpec,
    factions: &FactionsSpec,
    command_index: &PowerCommandIndex,
    file: &str,
) -> Result<(), ScenarioError> {
    if !roles.power_roles.keys().eq(factions.major_powers.keys()) {
        return Err(validation_error(
            file,
            "power_roles",
            "power_roles keys must match factions.major_powers exactly",
        ));
    }

    for (power_index, (major_power_id, role_map)) in roles.power_roles.iter().enumerate() {
        let Some(high_command_id) = command_index.high_command_by_power.get(major_power_id) else {
            return Err(validation_error(
                file,
                format!("power_roles[{power_index}]"),
                "major power is missing NationalHighCommand",
            ));
        };
        let Some(expected_theaters) = command_index.theaters_by_power.get(major_power_id) else {
            return Err(validation_error(
                file,
                format!("power_roles[{power_index}]"),
                "major power command index entry is missing",
            ));
        };

        let mut seen_national_archetypes: BTreeSet<RoleArchetype> = BTreeSet::new();
        let mut bound_theaters: BTreeSet<&CommandNodeId> = BTreeSet::new();
        let mut theater_role_count: usize = 0;

        for (role_index, binding) in role_map.values().enumerate() {
            match binding.archetype {
                RoleArchetype::CivilianLeadership
                | RoleArchetype::IntelligenceOffice
                | RoleArchetype::HighCommand => {
                    if !seen_national_archetypes.insert(binding.archetype) {
                        return Err(validation_error(
                            file,
                            format!("power_roles[{power_index}][{role_index}].archetype"),
                            "at most one role per national archetype is allowed per major power",
                        ));
                    }
                    if &binding.command_node_id != high_command_id {
                        return Err(validation_error(
                            file,
                            format!("power_roles[{power_index}][{role_index}].command_node_id"),
                            "national role archetype must bind to its major power's NationalHighCommand",
                        ));
                    }
                }
                RoleArchetype::TheaterBranchCommander => {
                    theater_role_count = theater_role_count.saturating_add(1);
                    if theater_role_count > MAX_THEATERS_PER_POWER {
                        return Err(validation_error(
                            file,
                            format!("power_roles[{power_index}]"),
                            "theater role count exceeds MAX_THEATERS_PER_POWER",
                        ));
                    }
                    if !expected_theaters.contains(&binding.command_node_id) {
                        return Err(validation_error(
                            file,
                            format!("power_roles[{power_index}][{role_index}].command_node_id"),
                            "TheaterBranchCommander must bind to a TheaterBranchCommand owned by the same major power",
                        ));
                    }
                    if !bound_theaters.insert(&binding.command_node_id) {
                        return Err(validation_error(
                            file,
                            format!("power_roles[{power_index}][{role_index}].command_node_id"),
                            "multiple TheaterBranchCommander roles cannot bind to the same TheaterBranchCommand",
                        ));
                    }
                }
            }
        }

        if bound_theaters.len() != expected_theaters.len() {
            return Err(validation_error(
                file,
                format!("power_roles[{power_index}]"),
                "TheaterBranchCommander roles must form a 1:1 bijection with the major power's TheaterBranchCommand nodes",
            ));
        }
    }

    Ok(())
}

/// Validates the complete LLM staff topology (`staff_cycle` and `power_roles`) (`CINV-6`, `REV-092`).
fn validate_roles(
    roles: &RolesSpec,
    factions: &FactionsSpec,
    command_index: &PowerCommandIndex,
    file: &str,
) -> Result<(), ScenarioError> {
    validate_staff_cycle(roles, file)?;
    validate_power_roles(roles, factions, command_index, file)
}

// ---------------------------------------------------------------------------
// 14. AssetManifest & Pure-Rust PNG IHDR Validation (`REV-015`, `REV-043`, `REV-071`)
// ---------------------------------------------------------------------------

/// Returns `true` when `normalized_path` ends with a non-empty file stem followed by `.png`
/// (case-insensitive), rejecting bare `.png` and `assets/.png` (`ADVISORY-6`).
fn has_png_extension(normalized_path: &str) -> bool {
    let Some(file_name) = normalized_path.rsplit('/').next() else {
        return false;
    };
    let Some((stem, extension)) = file_name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && extension.eq_ignore_ascii_case("png")
}

/// Performs pure-Rust PNG signature and 13-byte `IHDR` validation (dimensions within `1..=4096`,
/// exact match against `AssetManifest`, and legal bit-depth/color-type/compression/filter/interlace
/// bytes) without invoking an external decoder (`REV-043`, `RSK-052`).
fn validate_png_ihdr(
    bytes: &[u8],
    expected_width: u32,
    expected_height: u32,
    png_file: &str,
) -> Result<(), ScenarioError> {
    const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    let Some(header) = bytes.first_chunk::<33>() else {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas is truncated (fewer than 33 bytes)",
        )
        .with_file(png_file));
    };

    let [
        sig0,
        sig1,
        sig2,
        sig3,
        sig4,
        sig5,
        sig6,
        sig7,
        len0,
        len1,
        len2,
        len3,
        tag0,
        tag1,
        tag2,
        tag3,
        width0,
        width1,
        width2,
        width3,
        height0,
        height1,
        height2,
        height3,
        bit_depth,
        color_type,
        compression,
        filter,
        interlace,
        _,
        _,
        _,
        _,
    ] = *header;

    if [sig0, sig1, sig2, sig3, sig4, sig5, sig6, sig7] != PNG_SIGNATURE {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas has an invalid 8-byte PNG signature",
        )
        .with_file(png_file));
    }

    if u32::from_be_bytes([len0, len1, len2, len3]) != 13 || [tag0, tag1, tag2, tag3] != *b"IHDR" {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas is missing a valid 13-byte IHDR chunk",
        )
        .with_file(png_file));
    }

    let width = u32::from_be_bytes([width0, width1, width2, width3]);
    let height = u32::from_be_bytes([height0, height1, height2, height3]);
    if width == 0 || width > MAX_PNG_DIMENSION || height == 0 || height > MAX_PNG_DIMENSION {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas IHDR dimensions must be within 1..=4096",
        )
        .with_file(png_file));
    }

    if width != expected_width || height != expected_height {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas IHDR dimensions do not match AssetManifest declaration",
        )
        .with_file(png_file));
    }

    if !matches!(bit_depth, 1 | 2 | 4 | 8 | 16)
        || !matches!(color_type, 0 | 2 | 3 | 4 | 6)
        || compression != 0
        || filter != 0
        || !matches!(interlace, 0 | 1)
    {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas IHDR metadata fields are invalid",
        )
        .with_file(png_file));
    }

    Ok(())
}

/// Validates every [`SpriteRef`] in an `AssetManifest` override section fail-closed (key-policy
/// `atlas` reference, existing atlas, positive `w`/`h`, and checked rectangle bounds), retaining
/// known keys and emitting non-reflecting [`ScenarioWarning::UnknownSpriteKey`] warnings for
/// unknown keys (`REV-015`, `REV-071`).
fn validate_override_section<F>(
    overrides: BTreeMap<String, SpriteRef>,
    section: AssetOverrideSection,
    atlases: &BTreeMap<String, AtlasDef>,
    assets_file: &str,
    is_known_key: F,
    warnings: &mut Vec<ScenarioWarning>,
) -> Result<BTreeMap<String, SpriteRef>, ScenarioError>
where
    F: Fn(&str) -> bool,
{
    let section_name = section.as_str();
    let mut retained = BTreeMap::new();

    for (override_index, (sprite_key, sprite)) in overrides.into_iter().enumerate() {
        // Validate every SpriteRef fail-closed even for unknown keys (`REV-015`).
        validate_clean_string(
            &sprite.atlas,
            MAX_SHORT_TEXT_BYTES,
            StringPolicy::Key,
            ErrorCode::InvalidAsset,
            assets_file,
            &format!("{section_name}[{override_index}].atlas"),
        )?;

        let Some(atlas) = atlases.get(&sprite.atlas) else {
            return Err(asset_error(
                assets_file,
                format!("{section_name}[{override_index}].atlas"),
                "sprite override references unknown atlas key",
            ));
        };

        if sprite.w == 0 || sprite.h == 0 {
            return Err(asset_error(
                assets_file,
                format!("{section_name}[{override_index}]"),
                "sprite rectangle dimensions w and h must be > 0",
            ));
        }

        let x_in_bounds = sprite
            .x
            .checked_add(sprite.w)
            .is_some_and(|end_x| end_x <= atlas.width);
        let y_in_bounds = sprite
            .y
            .checked_add(sprite.h)
            .is_some_and(|end_y| end_y <= atlas.height);
        if !x_in_bounds || !y_in_bounds {
            return Err(asset_error(
                assets_file,
                format!("{section_name}[{override_index}]"),
                "sprite rectangle exceeds declared atlas dimensions",
            ));
        }

        if is_known_key(&sprite_key) {
            retained.insert(sprite_key, sprite);
        } else {
            // Non-reflecting warning (`REV-015`, `REV-071`): NEVER echo raw unknown key!
            // Strip unknown keys from ValidatedAssets.manifest.
            let warning_index = u32::try_from(override_index).unwrap_or(u32::MAX);
            warnings.push(ScenarioWarning::UnknownSpriteKey {
                section,
                index: warning_index,
            });
        }
    }

    Ok(retained)
}

/// Validates an optional [`AssetManifest`] (major version `1`, key-policy atlas keys, relative
/// `.png` paths, PNG `IHDR` headers, and fail-closed sprite overrides), moves verified PNG blobs
/// out of `source`, and returns sorted non-reflecting warnings (`REV-015`, `REV-043`, `REV-071`).
fn validate_and_normalize_assets(
    manifest: AssetManifest,
    unit_types: &UnitTypesSpec,
    source: &mut PackSource,
    assets_file: &str,
) -> Result<(ValidatedAssets, Vec<ScenarioWarning>), ScenarioError> {
    if manifest.asset_manifest_version.major != SUPPORTED_ASSET_MANIFEST_MAJOR {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "asset_manifest_version major version must be 1",
        )
        .with_file(assets_file)
        .with_field_path("asset_manifest_version.major"));
    }

    let mut normalized_atlases: BTreeMap<String, AtlasDef> = BTreeMap::new();
    let mut png_blobs: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for (atlas_index, (atlas_key, atlas_def)) in manifest.atlases.into_iter().enumerate() {
        validate_clean_string(
            &atlas_key,
            MAX_SHORT_TEXT_BYTES,
            StringPolicy::Key,
            ErrorCode::InvalidAsset,
            assets_file,
            &format!("atlases[{atlas_index}]"),
        )?;

        let normalized_path = validate_rel_path(&atlas_def.path).map_err(|err| {
            ScenarioError::new(err.code, err.message)
                .with_file(assets_file)
                .with_field_path(format!("atlases[{atlas_index}].path"))
        })?;

        if !has_png_extension(&normalized_path) {
            return Err(asset_error(
                assets_file,
                format!("atlases[{atlas_index}].path"),
                "atlas file path must end with .png",
            ));
        }

        if atlas_def.width == 0
            || atlas_def.width > MAX_PNG_DIMENSION
            || atlas_def.height == 0
            || atlas_def.height > MAX_PNG_DIMENSION
        {
            return Err(asset_error(
                assets_file,
                format!("atlases[{atlas_index}]"),
                "atlas width and height must be within 1..=4096",
            ));
        }

        // Move PNG bytes out of PackSource without cloning; reuse already-moved bytes if
        // multiple atlas entries reference the same verified .png path.
        if let Some(existing_bytes) = png_blobs.get(&normalized_path) {
            validate_png_ihdr(
                existing_bytes,
                atlas_def.width,
                atlas_def.height,
                &normalized_path,
            )?;
        } else {
            let Some(png_bytes) = source.take(&normalized_path) else {
                return Err(asset_error(
                    assets_file,
                    format!("atlases[{atlas_index}].path"),
                    "referenced PNG atlas file does not exist in scenario pack",
                ));
            };
            validate_png_ihdr(
                &png_bytes,
                atlas_def.width,
                atlas_def.height,
                &normalized_path,
            )?;
            png_blobs.insert(normalized_path.clone(), png_bytes);
        }

        normalized_atlases.insert(
            atlas_key,
            AtlasDef {
                path: normalized_path,
                width: atlas_def.width,
                height: atlas_def.height,
            },
        );
    }

    let mut warnings: Vec<ScenarioWarning> = Vec::new();

    let terrain_overrides = validate_override_section(
        manifest.terrain_overrides,
        AssetOverrideSection::TerrainOverrides,
        &normalized_atlases,
        assets_file,
        |sprite_key| {
            TerrainType::ALL
                .iter()
                .any(|terrain| terrain.as_str() == sprite_key)
        },
        &mut warnings,
    )?;

    let unit_overrides = validate_override_section(
        manifest.unit_overrides,
        AssetOverrideSection::UnitOverrides,
        &normalized_atlases,
        assets_file,
        |sprite_key| {
            unit_types.ground.contains_key(sprite_key)
                || unit_types.naval.contains_key(sprite_key)
                || unit_types.air.contains_key(sprite_key)
        },
        &mut warnings,
    )?;

    let stamp_overrides = validate_override_section(
        manifest.stamp_overrides,
        AssetOverrideSection::StampOverrides,
        &normalized_atlases,
        assets_file,
        |sprite_key| CANONICAL_STAMP_KEYS.contains(&sprite_key),
        &mut warnings,
    )?;

    warnings.sort();

    let cleaned_manifest = AssetManifest {
        asset_manifest_version: manifest.asset_manifest_version,
        atlases: normalized_atlases,
        terrain_overrides,
        unit_overrides,
        stamp_overrides,
    };

    Ok((
        ValidatedAssets {
            manifest: cleaned_manifest,
            png_blobs,
        },
        warnings,
    ))
}

// ---------------------------------------------------------------------------
// 15. Post-Asset Stray-File Rejection (`REV-087`)
// ---------------------------------------------------------------------------

/// Rejects any file in `source` that is not a declared scenario module, a referenced PNG atlas,
/// or an entry in [`ROOT_METADATA_ALLOWLIST`] (`REV-087`).
fn validate_no_stray_files(
    paths: &NormalizedPackPaths,
    assets: Option<&ValidatedAssets>,
    source: &PackSource,
) -> Result<(), ScenarioError> {
    let mut allowlisted: BTreeSet<&str> = BTreeSet::new();
    allowlisted.insert(paths.manifest.as_str());
    allowlisted.insert(paths.map.as_str());
    allowlisted.insert(paths.weather.as_str());
    allowlisted.insert(paths.factions.as_str());
    allowlisted.insert(paths.unit_types.as_str());
    allowlisted.insert(paths.oob.as_str());
    allowlisted.insert(paths.economy.as_str());
    allowlisted.insert(paths.tech.as_str());
    allowlisted.insert(paths.events.as_str());
    allowlisted.insert(paths.roles.as_str());
    if let Some(ref assets_path) = paths.assets {
        allowlisted.insert(assets_path.as_str());
    }
    if let Some(validated_assets) = assets {
        for png_path in validated_assets.png_blobs.keys() {
            allowlisted.insert(png_path.as_str());
        }
    }
    for &metadata_file in ROOT_METADATA_ALLOWLIST {
        allowlisted.insert(metadata_file);
    }

    for path in source.all_file_paths() {
        if !allowlisted.contains(path.as_str()) {
            return Err(ScenarioError::from_code(ErrorCode::StrayFile).with_file(path.clone()));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{MAX_SHORT_TEXT_BYTES, StringPolicy, validate_clean_string};
    use crate::error::ErrorCode;

    #[test]
    fn zwj_and_zwnj_permitted_in_display_strings_but_rejected_in_key_strings() {
        // Non-Latin display text containing U+200D (ZWJ) and U+200C (ZWNJ) succeeds under Display.
        assert!(
            validate_clean_string(
                "Scenario \u{092E}\u{0940}\u{200D}\u{0930}",
                MAX_SHORT_TEXT_BYTES,
                StringPolicy::Display,
                ErrorCode::ValidationFailed,
                "scenario.json",
                "display_name",
            )
            .is_ok()
        );
        assert!(
            validate_clean_string(
                "City\u{200C}Name",
                MAX_SHORT_TEXT_BYTES,
                StringPolicy::Display,
                ErrorCode::ValidationFailed,
                "map.json",
                "hex_overrides[0].city_name",
            )
            .is_ok()
        );

        // U+200D (ZWJ) and U+200C (ZWNJ) are rejected under Key policy.
        for joiner in ['\u{200C}', '\u{200D}'] {
            let poisoned_key = format!("key{joiner}name");
            let err = validate_clean_string(
                &poisoned_key,
                MAX_SHORT_TEXT_BYTES,
                StringPolicy::Key,
                ErrorCode::ValidationFailed,
                "events.json",
                "events[0].decision_prompt.prompt_key",
            )
            .unwrap_err();
            assert_eq!(err.code, ErrorCode::ValidationFailed);
            assert_eq!(
                err.field_path.as_deref(),
                Some("events[0].decision_prompt.prompt_key")
            );

            let asset_err = validate_clean_string(
                &poisoned_key,
                MAX_SHORT_TEXT_BYTES,
                StringPolicy::Key,
                ErrorCode::InvalidAsset,
                "assets.json",
                "atlases[0]",
            )
            .unwrap_err();
            assert_eq!(asset_err.code, ErrorCode::InvalidAsset);
            assert_eq!(asset_err.field_path.as_deref(), Some("atlases[0]"));
        }
    }
}

//! Static structural, referential, graph, asset-manifest, PNG `IHDR`, and stray-file validator
//! plus canonical pre-hash normalization (`INV-1`..`INV-4`).

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{AssetOverrideSection, ErrorCode, ScenarioError, ScenarioWarning};
use crate::source::{PackSource, ROOT_METADATA_ALLOWLIST, validate_rel_path};
use crate::types::{
    AssetManifest, AtlasDef, AttachmentId, CANONICAL_STAMP_KEYS, CanonicalHexOverride,
    CommandNodeDef, CommandNodeId, CommandNodeKind, ConditionExpr, DepositDef, EconomySpec,
    EventEffect, EventsSpec, FactionsSpec, HexCoord, HexDef, HexId, MajorPowerId, MapBundle,
    MaterialMap, NationId, OobSpec, PlayableSide, RawEconomySpec, RawMapSpec, RoleArchetype,
    RolesSpec, ScenarioBundle, ScenarioManifest, ScenarioMeta, SeaZoneId, SideDef, SideId,
    SpriteRef, StaffStagePhase, StageId, TechSpec, TerrainType, UnitTypeId, UnitTypesSpec,
    ValidatedAssets, WeatherSpec, odd_q_neighbors,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnitDomain {
    Ground,
    Naval,
    Air,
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
            let (validated, warns) =
                validate_and_normalize_assets(asset_manifest, &unit_types, source, assets_file)?;
            (Some(validated), warns)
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

fn val_err(file: &str, field_path: impl Into<String>, message: &'static str) -> ScenarioError {
    ScenarioError::new(ErrorCode::ValidationFailed, message)
        .with_file(file)
        .with_field_path(field_path)
}

fn asset_err(file: &str, field_path: impl Into<String>, message: &'static str) -> ScenarioError {
    ScenarioError::new(ErrorCode::InvalidAsset, message)
        .with_file(file)
        .with_field_path(field_path)
}

const fn is_disallowed_control_char(c: char) -> bool {
    let code = c as u32;
    code <= 0x1F || (code >= 0x7F && code <= 0x9F)
}

fn validate_clean_string(
    value: &str,
    max_bytes: usize,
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
    if value.chars().any(is_disallowed_control_char) {
        return Err(ScenarioError::new(
            code,
            "string field contains disallowed NUL or control characters",
        )
        .with_file(file)
        .with_field_path(field_path));
    }
    Ok(())
}

const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0) && (year % 100 != 0 || year % 400 == 0)
}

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

fn validate_gregorian_date(
    year: i32,
    month: u8,
    day: u8,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if !is_valid_gregorian_date(year, month, day) {
        return Err(val_err(
            file,
            field_path,
            "date must be a valid proleptic Gregorian date with year in 1..=9999",
        ));
    }
    Ok(())
}

fn validate_and_normalize_material_map(
    map: &mut MaterialMap,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    for &qty in map.values() {
        if qty < 0 {
            return Err(val_err(
                file,
                field_path,
                "material quantities must be non-negative",
            ));
        }
    }
    map.retain(|_, &mut qty| qty > 0);
    Ok(())
}

fn nation_exists(nation: &NationId, factions: &FactionsSpec) -> bool {
    match nation {
        NationId::Major { id } => factions.major_powers.contains_key(id),
        NationId::Minor { id } => factions.minor_nations.contains_key(id),
    }
}

fn unit_type_domain(unit_types: &UnitTypesSpec, id: &UnitTypeId) -> Option<UnitDomain> {
    if unit_types.ground.contains_key(id) {
        Some(UnitDomain::Ground)
    } else if unit_types.naval.contains_key(id) {
        Some(UnitDomain::Naval)
    } else if unit_types.air.contains_key(id) {
        Some(UnitDomain::Air)
    } else {
        None
    }
}

fn playable_side_of_major_power(
    mp_id: &MajorPowerId,
    factions: &FactionsSpec,
) -> Option<PlayableSide> {
    let mp = factions.major_powers.get(mp_id)?;
    match factions.sides.get(&mp.side_id)? {
        SideDef::Playable { side } => Some(*side),
        SideDef::Neutral => None,
    }
}

/// Resolves the controlling `MajorPowerId` for an active nation (`MajorPower` or pre-aligned
/// `MinorNation`). Rejects unknown nations, unaligned neutral minors, and `spawnable_midgame` minors.
fn resolve_active_owner_mp<'a>(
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
                Err(val_err(
                    file,
                    field_path,
                    "referenced major power does not exist",
                ))
            }
        }
        NationId::Minor { id } => {
            let Some(minor) = factions.minor_nations.get(id) else {
                return Err(val_err(
                    file,
                    field_path,
                    "referenced minor nation does not exist",
                ));
            };
            if minor.spawnable_midgame {
                return Err(val_err(
                    file,
                    field_path,
                    "spawnable_midgame minor nation cannot own active turn-0 units or bindings",
                ));
            }
            minor.controlling_major_power.as_ref().ok_or_else(|| {
                val_err(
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

fn validate_manifest(manifest: &ScenarioManifest, file: &str) -> Result<(), ScenarioError> {
    if manifest.schema_version != SCHEMA_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "schema_version does not match supported version",
        )
        .with_file(file)
        .with_field_path("schema_version"));
    }
    if manifest.ruleset_version != RULESET_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "ruleset_version does not match supported version",
        )
        .with_file(file)
        .with_field_path("ruleset_version"));
    }
    if manifest.canonical_hash_version != CANONICAL_HASH_VERSION {
        return Err(ScenarioError::new(
            ErrorCode::VersionMismatch,
            "canonical_hash_version does not match supported version",
        )
        .with_file(file)
        .with_field_path("canonical_hash_version"));
    }
    if !is_valid_scenario_id(&manifest.scenario_id) {
        return Err(val_err(
            file,
            "scenario_id",
            "scenario_id must match ^[a-z][a-z0-9_-]{1,63}$",
        ));
    }

    validate_clean_string(
        &manifest.display_name,
        MAX_SHORT_TEXT_BYTES,
        ErrorCode::ValidationFailed,
        file,
        "display_name",
    )?;

    if let Some(ref license) = manifest.license {
        validate_clean_string(
            license,
            MAX_METADATA_TEXT_BYTES,
            ErrorCode::ValidationFailed,
            file,
            "license",
        )?;
    }

    if let Some(ref attribution) = manifest.attribution {
        validate_clean_string(
            attribution,
            MAX_METADATA_TEXT_BYTES,
            ErrorCode::ValidationFailed,
            file,
            "attribution",
        )?;
    }

    validate_gregorian_date(
        manifest.calendar.start_year,
        manifest.calendar.start_month,
        manifest.calendar.start_day,
        file,
        "calendar",
    )?;

    if manifest.calendar.days_per_round < 1 {
        return Err(val_err(
            file,
            "calendar.days_per_round",
            "calendar.days_per_round must be >= 1",
        ));
    }
    if manifest.calendar.max_rounds < 1 {
        return Err(val_err(
            file,
            "calendar.max_rounds",
            "calendar.max_rounds must be >= 1",
        ));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 2. Weather Validation
// ---------------------------------------------------------------------------

fn validate_weather(weather: &WeatherSpec, file: &str) -> Result<(), ScenarioError> {
    for (idx, zone_def) in weather.zones.values().enumerate() {
        validate_clean_string(
            &zone_def.name,
            MAX_SHORT_TEXT_BYTES,
            ErrorCode::ValidationFailed,
            file,
            &format!("zones[{idx}].name"),
        )?;

        for season in crate::types::Season::ALL {
            let Some(weights) = zone_def.transitions.get(&season) else {
                return Err(val_err(
                    file,
                    format!("zones[{idx}].transitions"),
                    "weather zone must define transitions for all four seasons",
                ));
            };
            let sum: u32 = weights.iter().map(|&w| u32::from(w)).sum();
            if sum != u32::from(MAX_BPS) {
                return Err(val_err(
                    file,
                    format!("zones[{idx}].transitions"),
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

fn validate_and_normalize_factions_structure(
    factions: &mut FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    let mut allies_count: usize = 0;
    let mut axis_count: usize = 0;
    let mut neutral_sides: BTreeSet<SideId> = BTreeSet::new();

    for (side_id, side_def) in &factions.sides {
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
        return Err(val_err(
            file,
            "sides",
            "factions must declare exactly one Allies playable side and one Axis playable side",
        ));
    }

    if factions.major_powers.len() > MAX_MAJOR_POWERS {
        return Err(val_err(
            file,
            "major_powers",
            "major_powers exceeds MAX_MAJOR_POWERS",
        ));
    }

    let mut allies_mp_count: usize = 0;
    let mut axis_mp_count: usize = 0;
    let mut major_slugs: BTreeSet<&str> = BTreeSet::new();

    for (idx, (mp_id, mp)) in factions.major_powers.iter().enumerate() {
        major_slugs.insert(mp_id.as_str());

        let Some(side_def) = factions.sides.get(&mp.side_id) else {
            return Err(val_err(
                file,
                format!("major_powers[{idx}].side_id"),
                "major power references unknown side_id",
            ));
        };
        match side_def {
            SideDef::Playable {
                side: PlayableSide::Allies,
            } => allies_mp_count = allies_mp_count.saturating_add(1),
            SideDef::Playable {
                side: PlayableSide::Axis,
            } => axis_mp_count = axis_mp_count.saturating_add(1),
            SideDef::Neutral => {
                return Err(val_err(
                    file,
                    format!("major_powers[{idx}].side_id"),
                    "major power must belong to a playable side (Allies or Axis)",
                ));
            }
        }

        if mp.initial_morale_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("major_powers[{idx}].initial_morale_bps"),
                "initial_morale_bps must be <= 10000",
            ));
        }
        if mp.initial_mobilization_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("major_powers[{idx}].initial_mobilization_bps"),
                "initial_mobilization_bps must be <= 10000",
            ));
        }
        if mp.capitulation_threshold_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("major_powers[{idx}].capitulation_threshold_bps"),
                "capitulation_threshold_bps must be <= 10000",
            ));
        }
    }

    if allies_mp_count == 0 || axis_mp_count == 0 {
        return Err(val_err(
            file,
            "major_powers",
            "each playable side (Allies and Axis) must have at least one major power",
        ));
    }

    let mut claimed_neutral_sides: BTreeSet<SideId> = BTreeSet::new();

    for (idx, (minor_id, minor)) in factions.minor_nations.iter_mut().enumerate() {
        if major_slugs.contains(minor_id.as_str()) {
            return Err(val_err(
                file,
                format!("minor_nations[{idx}]"),
                "major_powers and minor_nations must occupy globally disjoint slug namespaces",
            ));
        }

        let Some(side_def) = factions.sides.get(&minor.side_id) else {
            return Err(val_err(
                file,
                format!("minor_nations[{idx}].side_id"),
                "minor nation references unknown side_id",
            ));
        };

        if minor.initial_morale_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("minor_nations[{idx}].initial_morale_bps"),
                "initial_morale_bps must be <= 10000",
            ));
        }
        if minor.initial_mobilization_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("minor_nations[{idx}].initial_mobilization_bps"),
                "initial_mobilization_bps must be <= 10000",
            ));
        }
        if minor.capitulation_threshold_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("minor_nations[{idx}].capitulation_threshold_bps"),
                "capitulation_threshold_bps must be <= 10000",
            ));
        }

        if let Some(align) = minor.initial_alignment
            && align.bps > MAX_BPS
        {
            return Err(val_err(
                file,
                format!("minor_nations[{idx}].initial_alignment.bps"),
                "initial_alignment.bps must be <= 10000",
            ));
        }

        if minor.spawnable_midgame {
            if minor.controlling_major_power.is_some() {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].controlling_major_power"),
                    "spawnable_midgame minor nation must have controlling_major_power = None",
                ));
            }
            if !matches!(side_def, SideDef::Neutral) {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].side_id"),
                    "spawnable_midgame minor nation must reference a Neutral side",
                ));
            }
            if !claimed_neutral_sides.insert(minor.side_id.clone()) {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].side_id"),
                    "each Neutral side must be owned 1:1 by a single minor nation",
                ));
            }
            if minor.initial_belligerent {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].initial_belligerent"),
                    "spawnable_midgame minor nation must have initial_belligerent = false",
                ));
            }
            if minor.default_command_node_id.is_some() {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].default_command_node_id"),
                    "spawnable_midgame minor nation must have default_command_node_id = None",
                ));
            }
            if minor.initial_alignment.is_some() {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].initial_alignment"),
                    "spawnable_midgame minor nation must have initial_alignment = None",
                ));
            }
        } else if let Some(ref ctrl_mp_id) = minor.controlling_major_power {
            let Some(ctrl_mp) = factions.major_powers.get(ctrl_mp_id) else {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].controlling_major_power"),
                    "minor nation controlling_major_power does not exist",
                ));
            };
            if minor.side_id != ctrl_mp.side_id {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].side_id"),
                    "aligned minor nation side_id must match controlling_major_power playable side",
                ));
            }
            if minor.default_command_node_id.is_none() {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].default_command_node_id"),
                    "aligned minor nation must specify default_command_node_id",
                ));
            }
            if minor.initial_alignment.is_some() {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].initial_alignment"),
                    "aligned minor nation must not specify initial_alignment",
                ));
            }
            if minor.initial_belligerent != ctrl_mp.initial_belligerent {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].initial_belligerent"),
                    "aligned minor nation initial_belligerent must match controlling_major_power",
                ));
            }
        } else {
            // Unaligned neutral non-spawnable minor nation.
            if !matches!(side_def, SideDef::Neutral) {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].side_id"),
                    "unaligned minor nation must reference a Neutral side",
                ));
            }
            if !claimed_neutral_sides.insert(minor.side_id.clone()) {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].side_id"),
                    "each Neutral side must be owned 1:1 by a single minor nation",
                ));
            }
            if minor.initial_belligerent {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].initial_belligerent"),
                    "unaligned minor nation must have initial_belligerent = false",
                ));
            }
            if minor.default_command_node_id.is_some() {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].default_command_node_id"),
                    "unaligned minor nation must have default_command_node_id = None",
                ));
            }
            // Canonical alignment normalization (`REV-088`): Some(bps == 0) -> None.
            if minor.initial_alignment.is_some_and(|align| align.bps == 0) {
                minor.initial_alignment = None;
            }
        }
    }

    // Reject any unused Neutral SideId (`REV-049`).
    if claimed_neutral_sides.len() != neutral_sides.len() {
        return Err(val_err(
            file,
            "sides",
            "every Neutral side must be owned 1:1 by an unaligned or spawnable_midgame minor nation",
        ));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 4. Map Validation & Sparse Canonical Normalization
// ---------------------------------------------------------------------------

fn terrain_at_fast(map: &MapBundle, coord: HexCoord) -> Option<TerrainType> {
    let hex_id = coord.checked_to_hex_id(map.width, map.height)?;
    Some(
        map.hex_overrides
            .get(&hex_id)
            .and_then(|ov| ov.terrain)
            .unwrap_or(map.default_terrain),
    )
}

fn has_sea_neighbor(map: &MapBundle, coord: HexCoord) -> bool {
    odd_q_neighbors(coord, map.width, map.height)
        .any(|(_, n_coord)| terrain_at_fast(map, n_coord).is_some_and(TerrainType::is_sea))
}

fn hex_id_to_coord(hex_id: HexId, width: u16) -> Option<HexCoord> {
    let w = u32::from(width);
    if w == 0 {
        return None;
    }
    let x = u16::try_from(hex_id.0 % w).ok()?;
    let y = u16::try_from(hex_id.0 / w).ok()?;
    Some(HexCoord { x, y })
}

fn validate_and_normalize_map(
    raw_map: RawMapSpec,
    weather: &WeatherSpec,
    factions: &FactionsSpec,
    file: &str,
) -> Result<MapBundle, ScenarioError> {
    if raw_map.width == 0 {
        return Err(val_err(file, "width", "map width must be >= 1"));
    }
    if raw_map.height == 0 {
        return Err(val_err(file, "height", "map height must be >= 1"));
    }

    let hex_count = u32::from(raw_map.width).saturating_mul(u32::from(raw_map.height));
    if hex_count > MAX_HEX_COUNT_U32 {
        return Err(val_err(
            file,
            "width",
            "map hex count (width * height) exceeds MAX_HEX_COUNT",
        ));
    }

    if !weather.zones.contains_key(&raw_map.default_weather_zone) {
        return Err(val_err(
            file,
            "default_weather_zone",
            "default_weather_zone references unknown weather zone",
        ));
    }

    // Validate sea zones: names, non-self-referential, closed, symmetric.
    for (idx, (sz_id, sz_def)) in raw_map.sea_zones.iter().enumerate() {
        validate_clean_string(
            &sz_def.name,
            MAX_SHORT_TEXT_BYTES,
            ErrorCode::ValidationFailed,
            file,
            &format!("sea_zones[{idx}].name"),
        )?;

        for adj_id in &sz_def.adjacent_sea_zones {
            if adj_id == sz_id {
                return Err(val_err(
                    file,
                    format!("sea_zones[{idx}].adjacent_sea_zones"),
                    "sea zone cannot be adjacent to itself",
                ));
            }
            let Some(adj_def) = raw_map.sea_zones.get(adj_id) else {
                return Err(val_err(
                    file,
                    format!("sea_zones[{idx}].adjacent_sea_zones"),
                    "sea zone adjacency references unknown sea zone",
                ));
            };
            if !adj_def.adjacent_sea_zones.contains(sz_id) {
                return Err(val_err(
                    file,
                    format!("sea_zones[{idx}].adjacent_sea_zones"),
                    "sea zone adjacency must be symmetric",
                ));
            }
        }
    }

    // Validate default_sea_zone_id iff default_terrain is sea.
    if raw_map.default_terrain.is_sea() {
        let Some(ref default_sz) = raw_map.default_sea_zone_id else {
            return Err(val_err(
                file,
                "default_sea_zone_id",
                "default_sea_zone_id is required when default_terrain is Ocean or Coastal",
            ));
        };
        if !raw_map.sea_zones.contains_key(default_sz) {
            return Err(val_err(
                file,
                "default_sea_zone_id",
                "default_sea_zone_id references unknown sea zone",
            ));
        }
    } else if raw_map.default_sea_zone_id.is_some() {
        return Err(val_err(
            file,
            "default_sea_zone_id",
            "default_sea_zone_id must be omitted when default_terrain is land",
        ));
    }

    if raw_map.hex_overrides.len() > MAX_HEX_COUNT {
        return Err(val_err(
            file,
            "hex_overrides",
            "hex_overrides exceeds MAX_HEX_COUNT",
        ));
    }

    let mut seen_hex_ids: BTreeSet<HexId> = BTreeSet::new();
    let mut canonical_overrides: BTreeMap<HexId, CanonicalHexOverride> = BTreeMap::new();

    for (idx, ov) in raw_map.hex_overrides.into_iter().enumerate() {
        let Some(hex_id) = ov.coord.checked_to_hex_id(raw_map.width, raw_map.height) else {
            return Err(val_err(
                file,
                format!("hex_overrides[{idx}].coord"),
                "hex override coordinate is out of bounds",
            ));
        };

        if !seen_hex_ids.insert(hex_id) {
            return Err(val_err(
                file,
                format!("hex_overrides[{idx}].coord"),
                "duplicate hex override coordinate",
            ));
        }

        if let Some(ref wz_id) = ov.weather_zone_id
            && !weather.zones.contains_key(wz_id)
        {
            return Err(val_err(
                file,
                format!("hex_overrides[{idx}].weather_zone_id"),
                "hex override references unknown weather zone",
            ));
        }

        if let Some(ref sz_id) = ov.sea_zone_id
            && !raw_map.sea_zones.contains_key(sz_id)
        {
            return Err(val_err(
                file,
                format!("hex_overrides[{idx}].sea_zone_id"),
                "hex override references unknown sea zone",
            ));
        }

        let resolved_terrain = ov.terrain.unwrap_or(raw_map.default_terrain);

        if resolved_terrain.is_sea() {
            // Sea hex inherits default_sea_zone_id only when resolved terrain is Ocean | Coastal (`REV-051`).
            let resolved_sz = ov
                .sea_zone_id
                .as_ref()
                .or(raw_map.default_sea_zone_id.as_ref());
            if resolved_sz.is_none() {
                return Err(val_err(
                    file,
                    format!("hex_overrides[{idx}].sea_zone_id"),
                    "Ocean or Coastal hex requires a valid sea_zone_id",
                ));
            }
            // Sea hexes forbid ownership, cities, VP, infrastructure, factories, and river/strait edges (`REV-073`).
            if ov.initial_owner.is_some()
                || ov.city_name.is_some()
                || ov.victory_points > 0
                || ov.civilian_factories > 0
                || ov.military_factories > 0
                || ov.port_level > 0
                || ov.airfield_level > 0
                || ov.depot_level > 0
                || ov.fort_level > 0
                || ov.rail
                || ov.road
                || !ov.river_edges.is_empty()
                || !ov.strait_edges.is_empty()
            {
                return Err(val_err(
                    file,
                    format!("hex_overrides[{idx}]"),
                    "sea hex cannot have initial_owner, city, VP, factories, infrastructure, or river/strait edges",
                ));
            }
        } else {
            // Land hex MUST have sea_zone_id == None even on Ocean-default maps (`REV-051`).
            if ov.sea_zone_id.is_some() {
                return Err(val_err(
                    file,
                    format!("hex_overrides[{idx}].sea_zone_id"),
                    "land hex cannot specify sea_zone_id",
                ));
            }
            if let Some(ref owner) = ov.initial_owner
                && !nation_exists(owner, factions)
            {
                return Err(val_err(
                    file,
                    format!("hex_overrides[{idx}].initial_owner"),
                    "hex initial_owner references unknown nation",
                ));
            }
            if let Some(ref city) = ov.city_name {
                validate_clean_string(
                    city,
                    MAX_SHORT_TEXT_BYTES,
                    ErrorCode::ValidationFailed,
                    file,
                    &format!("hex_overrides[{idx}].city_name"),
                )?;
            }
            if (ov.civilian_factories > 0 || ov.military_factories > 0)
                && ov.initial_owner.is_none()
            {
                return Err(val_err(
                    file,
                    format!("hex_overrides[{idx}]"),
                    "hex with civilian or military factories must have an initial_owner",
                ));
            }
            // Forbid simultaneous river + strait on the same (hex, HexDir) (`REV-073`).
            if ov
                .river_edges
                .iter()
                .any(|dir| ov.strait_edges.contains(dir))
            {
                return Err(val_err(
                    file,
                    format!("hex_overrides[{idx}]"),
                    "hex edge cannot be both a river edge and a strait edge",
                ));
            }
        }

        // Sparse canonical normalization (`REV-051`): reset default-matching fields to None,
        // convert to CanonicalHexOverride (no coord), and strip wholly no-op entries.
        let norm_terrain = ov.terrain.filter(|&t| t != raw_map.default_terrain);
        let norm_weather = ov
            .weather_zone_id
            .filter(|w| w != &raw_map.default_weather_zone);
        let norm_sea_zone = if resolved_terrain.is_sea() {
            ov.sea_zone_id
                .filter(|sz| raw_map.default_sea_zone_id.as_ref() != Some(sz))
        } else {
            None
        };

        let canon = CanonicalHexOverride {
            terrain: norm_terrain,
            weather_zone_id: norm_weather,
            sea_zone_id: norm_sea_zone,
            initial_owner: ov.initial_owner,
            city_name: ov.city_name,
            victory_points: ov.victory_points,
            civilian_factories: ov.civilian_factories,
            military_factories: ov.military_factories,
            port_level: ov.port_level,
            airfield_level: ov.airfield_level,
            depot_level: ov.depot_level,
            fort_level: ov.fort_level,
            rail: ov.rail,
            road: ov.road,
            river_edges: ov.river_edges,
            strait_edges: ov.strait_edges,
        };

        if !canon.is_noop() {
            canonical_overrides.insert(hex_id, canon);
        }
    }

    let map = MapBundle {
        width: raw_map.width,
        height: raw_map.height,
        default_terrain: raw_map.default_terrain,
        default_weather_zone: raw_map.default_weather_zone,
        default_sea_zone_id: raw_map.default_sea_zone_id,
        sea_zones: raw_map.sea_zones,
        hex_overrides: canonical_overrides,
    };

    // Second pass over canonical overrides: port coastal adjacency and river/strait symmetry.
    for (&hex_id, ov) in &map.hex_overrides {
        let Some(coord) = hex_id_to_coord(hex_id, map.width) else {
            return Err(val_err(
                file,
                "hex_overrides",
                "hex override coordinate is out of bounds",
            ));
        };

        if ov.port_level > 0 && !has_sea_neighbor(&map, coord) {
            return Err(val_err(
                file,
                "hex_overrides.port_level",
                "port hex must be adjacent to at least one Ocean or Coastal hex",
            ));
        }

        for &dir in &ov.river_edges {
            let Some(n_coord) = dir.neighbor(coord, map.width, map.height) else {
                return Err(val_err(
                    file,
                    "hex_overrides.river_edges",
                    "river edge cannot be placed on map boundary",
                ));
            };
            let is_symmetric = n_coord
                .checked_to_hex_id(map.width, map.height)
                .and_then(|n_id| map.hex_overrides.get(&n_id))
                .is_some_and(|n_ov| n_ov.river_edges.contains(&dir.opposite()));
            if !is_symmetric {
                return Err(val_err(
                    file,
                    "hex_overrides.river_edges",
                    "river edges must be symmetric across adjacent odd-q hexes",
                ));
            }
        }

        for &dir in &ov.strait_edges {
            let Some(n_coord) = dir.neighbor(coord, map.width, map.height) else {
                return Err(val_err(
                    file,
                    "hex_overrides.strait_edges",
                    "strait edge cannot be placed on map boundary",
                ));
            };
            let is_symmetric = n_coord
                .checked_to_hex_id(map.width, map.height)
                .and_then(|n_id| map.hex_overrides.get(&n_id))
                .is_some_and(|n_ov| n_ov.strait_edges.contains(&dir.opposite()));
            if !is_symmetric {
                return Err(val_err(
                    file,
                    "hex_overrides.strait_edges",
                    "strait edges must be symmetric across adjacent odd-q hexes",
                ));
            }
        }
    }

    Ok(map)
}

// ---------------------------------------------------------------------------
// 5. Factions vs Map Validation (`REV-032`)
// ---------------------------------------------------------------------------

fn validate_factions_against_map(
    factions: &FactionsSpec,
    map: &MapBundle,
    factions_file: &str,
    map_file: &str,
) -> Result<(), ScenarioError> {
    for (idx, (mp_id, mp)) in factions.major_powers.iter().enumerate() {
        let Some(hex) = map.hex_at(mp.capital_hex) else {
            return Err(val_err(
                factions_file,
                format!("major_powers[{idx}].capital_hex"),
                "major power capital_hex is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(val_err(
                factions_file,
                format!("major_powers[{idx}].capital_hex"),
                "major power capital_hex must be on land",
            ));
        }
        if hex.initial_owner.as_ref() != Some(&NationId::Major { id: mp_id.clone() }) {
            return Err(val_err(
                factions_file,
                format!("major_powers[{idx}].capital_hex"),
                "major power capital_hex must be initially owned by that major power",
            ));
        }
    }

    for (idx, (minor_id, minor)) in factions.minor_nations.iter().enumerate() {
        let Some(hex) = map.hex_at(minor.capital_hex) else {
            return Err(val_err(
                factions_file,
                format!("minor_nations[{idx}].capital_hex"),
                "minor nation capital_hex is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(val_err(
                factions_file,
                format!("minor_nations[{idx}].capital_hex"),
                "minor nation capital_hex must be on land",
            ));
        }
        if !minor.spawnable_midgame
            && hex.initial_owner.as_ref()
                != Some(&NationId::Minor {
                    id: minor_id.clone(),
                })
        {
            return Err(val_err(
                factions_file,
                format!("minor_nations[{idx}].capital_hex"),
                "non-spawnable minor nation capital_hex must be initially owned by that minor nation",
            ));
        }
    }

    // `spawnable_midgame == true` minors must own zero starting hexes.
    for ov in map.hex_overrides.values() {
        if let Some(NationId::Minor { ref id }) = ov.initial_owner
            && factions
                .minor_nations
                .get(id)
                .is_some_and(|m| m.spawnable_midgame)
        {
            return Err(val_err(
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

fn validate_and_normalize_tech(
    tech: &mut TechSpec,
    factions: &FactionsSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    for (idx, track) in tech.tracks.values().enumerate() {
        if track.max_tier < 1 {
            return Err(val_err(
                file,
                format!("tracks[{idx}].max_tier"),
                "tech track max_tier must be >= 1",
            ));
        }
        let expected_len = usize::from(track.max_tier);
        if track.tier_costs_ic.len() != expected_len {
            return Err(val_err(
                file,
                format!("tracks[{idx}].tier_costs_ic"),
                "tier_costs_ic length must equal max_tier",
            ));
        }
        for &cost in &track.tier_costs_ic {
            if cost <= 0 {
                return Err(val_err(
                    file,
                    format!("tracks[{idx}].tier_costs_ic"),
                    "tech tier IC cost must be > 0",
                ));
            }
        }
        if track.tier_modifiers.len() != expected_len {
            return Err(val_err(
                file,
                format!("tracks[{idx}].tier_modifiers"),
                "tier_modifiers length must equal max_tier",
            ));
        }
    }

    for (idx, (mp_id, affinities)) in tech.national_affinities.iter_mut().enumerate() {
        if !factions.major_powers.contains_key(mp_id) {
            return Err(val_err(
                file,
                format!("national_affinities[{idx}]"),
                "national_affinities references unknown major power",
            ));
        }
        for (track_id, &bps) in affinities.iter() {
            if !tech.tracks.contains_key(track_id) {
                return Err(val_err(
                    file,
                    format!("national_affinities[{idx}]"),
                    "national_affinities references unknown tech track",
                ));
            }
            if bps > MAX_TECH_AFFINITY_BPS {
                return Err(val_err(
                    file,
                    format!("national_affinities[{idx}]"),
                    "national tech affinity exceeds MAX_TECH_AFFINITY_BPS",
                ));
            }
        }
        // Zero-strip explicit 0 affinities (`REV-034`).
        affinities.retain(|_, &mut bps| bps > 0);
    }
    // Strip resulting empty per-power maps (`REV-034`).
    tech.national_affinities.retain(|_, m| !m.is_empty());

    Ok(())
}

// ---------------------------------------------------------------------------
// 7. Unit Types Validation & Normalization
// ---------------------------------------------------------------------------

fn validate_and_normalize_unit_types(
    unit_types: &mut UnitTypesSpec,
    tech: &TechSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    let mut seen_ids: BTreeSet<UnitTypeId> = BTreeSet::new();

    for (idx, (id, def)) in unit_types.ground.iter_mut().enumerate() {
        seen_ids.insert(id.clone());
        if def.max_strength == 0 {
            return Err(val_err(
                file,
                format!("ground[{idx}].max_strength"),
                "ground unit max_strength must be > 0",
            ));
        }
        if def.hardness_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("ground[{idx}].hardness_bps"),
                "ground unit hardness_bps must be <= 10000",
            ));
        }
        if def.movement_points == 0 {
            return Err(val_err(
                file,
                format!("ground[{idx}].movement_points"),
                "ground unit movement_points must be > 0",
            ));
        }
        if def.ic_cost < 0 {
            return Err(val_err(
                file,
                format!("ground[{idx}].ic_cost"),
                "unit ic_cost must be >= 0",
            ));
        }
        if def.manpower_cost < 0 {
            return Err(val_err(
                file,
                format!("ground[{idx}].manpower_cost"),
                "unit manpower_cost must be >= 0",
            ));
        }
        validate_and_normalize_material_map(
            &mut def.material_costs,
            file,
            &format!("ground[{idx}].material_costs"),
        )?;
        validate_and_normalize_material_map(
            &mut def.refit_material_costs,
            file,
            &format!("ground[{idx}].refit_material_costs"),
        )?;
        if let Some(ref tt) = def.tech_track
            && !tech.tracks.contains_key(tt)
        {
            return Err(val_err(
                file,
                format!("ground[{idx}].tech_track"),
                "unit tech_track references unknown tech track",
            ));
        }
    }

    for (idx, (id, def)) in unit_types.naval.iter_mut().enumerate() {
        if !seen_ids.insert(id.clone()) {
            return Err(val_err(
                file,
                format!("naval[{idx}]"),
                "UnitTypeId must be globally unique across ground, naval, and air domains",
            ));
        }
        if def.max_hp == 0 {
            return Err(val_err(
                file,
                format!("naval[{idx}].max_hp"),
                "naval ship max_hp must be > 0",
            ));
        }
        if def.speed_knots == 0 {
            return Err(val_err(
                file,
                format!("naval[{idx}].speed_knots"),
                "naval ship speed_knots must be > 0",
            ));
        }
        if def.range_hexes == 0 {
            return Err(val_err(
                file,
                format!("naval[{idx}].range_hexes"),
                "naval ship range_hexes must be > 0",
            ));
        }
        if def.ic_cost < 0 {
            return Err(val_err(
                file,
                format!("naval[{idx}].ic_cost"),
                "unit ic_cost must be >= 0",
            ));
        }
        if def.manpower_cost < 0 {
            return Err(val_err(
                file,
                format!("naval[{idx}].manpower_cost"),
                "unit manpower_cost must be >= 0",
            ));
        }
        validate_and_normalize_material_map(
            &mut def.material_costs,
            file,
            &format!("naval[{idx}].material_costs"),
        )?;
        validate_and_normalize_material_map(
            &mut def.refit_material_costs,
            file,
            &format!("naval[{idx}].refit_material_costs"),
        )?;
        if let Some(ref tt) = def.tech_track
            && !tech.tracks.contains_key(tt)
        {
            return Err(val_err(
                file,
                format!("naval[{idx}].tech_track"),
                "unit tech_track references unknown tech track",
            ));
        }
    }

    for (idx, (id, def)) in unit_types.air.iter_mut().enumerate() {
        if !seen_ids.insert(id.clone()) {
            return Err(val_err(
                file,
                format!("air[{idx}]"),
                "UnitTypeId must be globally unique across ground, naval, and air domains",
            ));
        }
        if def.max_strength == 0 {
            return Err(val_err(
                file,
                format!("air[{idx}].max_strength"),
                "air wing max_strength must be > 0",
            ));
        }
        if def.range_hexes == 0 {
            return Err(val_err(
                file,
                format!("air[{idx}].range_hexes"),
                "air wing range_hexes must be > 0",
            ));
        }
        if def.ic_cost < 0 {
            return Err(val_err(
                file,
                format!("air[{idx}].ic_cost"),
                "unit ic_cost must be >= 0",
            ));
        }
        if def.manpower_cost < 0 {
            return Err(val_err(
                file,
                format!("air[{idx}].manpower_cost"),
                "unit manpower_cost must be >= 0",
            ));
        }
        validate_and_normalize_material_map(
            &mut def.material_costs,
            file,
            &format!("air[{idx}].material_costs"),
        )?;
        validate_and_normalize_material_map(
            &mut def.refit_material_costs,
            file,
            &format!("air[{idx}].refit_material_costs"),
        )?;
        if let Some(ref tt) = def.tech_track
            && !tech.tracks.contains_key(tt)
        {
            return Err(val_err(
                file,
                format!("air[{idx}].tech_track"),
                "unit tech_track references unknown tech track",
            ));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 8-10. Uniform Land Basing, Command Trees, and OOB Validation
// ---------------------------------------------------------------------------

/// Precomputed per-`MajorPower` command-tree index used by `RolesSpec` validation.
struct PowerCommandIndex {
    nhc_by_power: BTreeMap<MajorPowerId, CommandNodeId>,
    theaters_by_power: BTreeMap<MajorPowerId, BTreeSet<CommandNodeId>>,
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
    actor_ctrl_mp: &MajorPowerId,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<HexDef, ScenarioError> {
    let Some(hex) = map.hex_at(coord) else {
        return Err(val_err(file, field_path, "hex coordinate is out of bounds"));
    };
    if !hex.terrain.is_land() {
        return Err(val_err(file, field_path, "placement must be on a land hex"));
    }
    let Some(ref hex_owner) = hex.initial_owner else {
        return Err(val_err(
            file,
            field_path,
            "placement hex must have an initial_owner",
        ));
    };

    let hex_ctrl_mp = match hex_owner {
        NationId::Major { id } => id,
        NationId::Minor { id } => {
            let Some(minor) = factions.minor_nations.get(id) else {
                return Err(val_err(
                    file,
                    field_path,
                    "placement hex owner does not exist",
                ));
            };
            let Some(ref ctrl_mp) = minor.controlling_major_power else {
                return Err(val_err(
                    file,
                    field_path,
                    "active forces, Field HQs, and fixed attachments cannot base on an unaligned neutral minor hex",
                ));
            };
            ctrl_mp
        }
    };

    if actor_ctrl_mp != hex_ctrl_mp {
        let Some(actor_mp) = factions.major_powers.get(actor_ctrl_mp) else {
            return Err(val_err(
                file,
                field_path,
                "controlling major power does not exist",
            ));
        };
        let Some(hex_mp) = factions.major_powers.get(hex_ctrl_mp) else {
            return Err(val_err(
                file,
                field_path,
                "hex controlling major power does not exist",
            ));
        };
        if actor_mp.side_id != hex_mp.side_id {
            return Err(val_err(
                file,
                field_path,
                "cross-power basing requires both controlling powers on the same playable side",
            ));
        }
        if !actor_mp.initial_belligerent || !hex_mp.initial_belligerent {
            return Err(val_err(
                file,
                field_path,
                "cross-power basing requires both controlling powers to have initial_belligerent = true",
            ));
        }
    }

    Ok(hex)
}

fn validate_active_command_node(
    cmd_id: &CommandNodeId,
    expected_mp: &MajorPowerId,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    let Some(node) = command_nodes.get(cmd_id) else {
        return Err(val_err(
            file,
            field_path,
            "command_node_id does not exist in oob.command_nodes",
        ));
    };
    if &node.major_power_id != expected_mp {
        return Err(val_err(
            file,
            field_path,
            "command_node_id must belong to the owning or controlling major power",
        ));
    }
    if !matches!(
        node.kind,
        CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
    ) {
        return Err(val_err(
            file,
            field_path,
            "active command_node_id must reference a TheaterBranchCommand or FieldHq, never NationalHighCommand",
        ));
    }
    Ok(())
}

fn validate_command_trees(
    oob: &OobSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
) -> Result<PowerCommandIndex, ScenarioError> {
    let mut nhc_by_power: BTreeMap<MajorPowerId, CommandNodeId> = BTreeMap::new();
    let mut theaters_by_power: BTreeMap<MajorPowerId, BTreeSet<CommandNodeId>> = BTreeMap::new();
    for mp_id in factions.major_powers.keys() {
        theaters_by_power.insert(mp_id.clone(), BTreeSet::new());
    }

    for (idx, (node_id, node)) in oob.command_nodes.iter().enumerate() {
        if !factions.major_powers.contains_key(&node.major_power_id) {
            return Err(val_err(
                file,
                format!("command_nodes[{idx}].major_power_id"),
                "command node must be owned by a valid MajorPower",
            ));
        }

        match node.kind {
            CommandNodeKind::NationalHighCommand => {
                if node.parent.is_some() {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "NationalHighCommand must have parent = None",
                    ));
                }
                if nhc_by_power
                    .insert(node.major_power_id.clone(), node_id.clone())
                    .is_some()
                {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}]"),
                        "each major power must have exactly one NationalHighCommand",
                    ));
                }
            }
            CommandNodeKind::TheaterBranchCommand => {
                let Some(ref parent_id) = node.parent else {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "TheaterBranchCommand must specify a NationalHighCommand parent",
                    ));
                };
                if parent_id == node_id {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "command node cannot be its own parent",
                    ));
                }
                let Some(parent) = oob.command_nodes.get(parent_id) else {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "command node parent does not exist",
                    ));
                };
                if parent.major_power_id != node.major_power_id {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "command node parent must belong to the same major power",
                    ));
                }
                if !matches!(parent.kind, CommandNodeKind::NationalHighCommand) {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "TheaterBranchCommand parent must be NationalHighCommand",
                    ));
                }
                if let Some(theaters) = theaters_by_power.get_mut(&node.major_power_id) {
                    theaters.insert(node_id.clone());
                }
            }
            CommandNodeKind::FieldHq { hex } => {
                let Some(ref parent_id) = node.parent else {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "FieldHq must specify a TheaterBranchCommand parent",
                    ));
                };
                if parent_id == node_id {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "command node cannot be its own parent",
                    ));
                }
                let Some(parent) = oob.command_nodes.get(parent_id) else {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "command node parent does not exist",
                    ));
                };
                if parent.major_power_id != node.major_power_id {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "command node parent must belong to the same major power",
                    ));
                }
                if !matches!(parent.kind, CommandNodeKind::TheaterBranchCommand) {
                    return Err(val_err(
                        file,
                        format!("command_nodes[{idx}].parent"),
                        "FieldHq parent must be TheaterBranchCommand (FieldHq->FieldHq is forbidden)",
                    ));
                }
                validate_land_basing(
                    hex,
                    &node.major_power_id,
                    map,
                    factions,
                    file,
                    &format!("command_nodes[{idx}].kind.hex"),
                )?;
            }
        }
    }

    for mp_id in factions.major_powers.keys() {
        if !nhc_by_power.contains_key(mp_id) {
            return Err(val_err(
                file,
                "command_nodes",
                "each major power must declare exactly one NationalHighCommand",
            ));
        }
        let theater_count = theaters_by_power.get(mp_id).map_or(0, BTreeSet::len);
        if theater_count > MAX_THEATERS_PER_POWER {
            return Err(val_err(
                file,
                "command_nodes",
                "major power exceeds MAX_THEATERS_PER_POWER TheaterBranchCommand nodes",
            ));
        }
    }

    Ok(PowerCommandIndex {
        nhc_by_power,
        theaters_by_power,
    })
}

fn validate_factions_command_bindings(
    factions: &FactionsSpec,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
) -> Result<(), ScenarioError> {
    for (idx, minor) in factions.minor_nations.values().enumerate() {
        if let Some(ref ctrl_mp) = minor.controlling_major_power {
            let Some(ref cmd_id) = minor.default_command_node_id else {
                return Err(val_err(
                    file,
                    format!("minor_nations[{idx}].default_command_node_id"),
                    "aligned minor nation must specify default_command_node_id",
                ));
            };
            validate_active_command_node(
                cmd_id,
                ctrl_mp,
                command_nodes,
                file,
                &format!("minor_nations[{idx}].default_command_node_id"),
            )?;
        }
    }
    Ok(())
}

fn validate_and_normalize_oob(
    oob: &mut OobSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    file: &str,
) -> Result<(), ScenarioError> {
    // 1. Ground units.
    let mut occupied_ground_hexes: BTreeSet<HexCoord> = BTreeSet::new();
    for (idx, unit) in oob.ground_units.values().enumerate() {
        if !unit_types.ground.contains_key(&unit.unit_type_id) {
            return Err(val_err(
                file,
                format!("ground_units[{idx}].unit_type_id"),
                "ground unit must reference a ground unit_type_id",
            ));
        }
        let ctrl_mp = resolve_active_owner_mp(
            &unit.owner_nation,
            factions,
            file,
            &format!("ground_units[{idx}].owner_nation"),
        )?;
        validate_active_command_node(
            &unit.command_node_id,
            ctrl_mp,
            &oob.command_nodes,
            file,
            &format!("ground_units[{idx}].command_node_id"),
        )?;
        if unit.strength_bps == 0 || unit.strength_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("ground_units[{idx}].strength_bps"),
                "ground unit strength_bps must be in 1..=10000",
            ));
        }
        if unit.experience_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("ground_units[{idx}].experience_bps"),
                "ground unit experience_bps must be <= 10000",
            ));
        }
        validate_land_basing(
            unit.hex,
            ctrl_mp,
            map,
            factions,
            file,
            &format!("ground_units[{idx}].hex"),
        )?;
        if !occupied_ground_hexes.insert(unit.hex) {
            return Err(val_err(
                file,
                format!("ground_units[{idx}].hex"),
                "at most one primary ground unit may occupy a hex",
            ));
        }
    }

    // 2. Port ships (collecting ShipIds for global uniqueness across port_ships and task_forces).
    let mut seen_ship_ids: BTreeSet<crate::types::ShipId> = BTreeSet::new();
    for (idx, (ship_id, ship)) in oob.port_ships.iter().enumerate() {
        seen_ship_ids.insert(ship_id.clone());
        if !unit_types.naval.contains_key(&ship.unit_type_id) {
            return Err(val_err(
                file,
                format!("port_ships[{idx}].unit_type_id"),
                "port ship must reference a naval unit_type_id",
            ));
        }
        let ctrl_mp = resolve_active_owner_mp(
            &ship.owner_nation,
            factions,
            file,
            &format!("port_ships[{idx}].owner_nation"),
        )?;
        validate_active_command_node(
            &ship.command_node_id,
            ctrl_mp,
            &oob.command_nodes,
            file,
            &format!("port_ships[{idx}].command_node_id"),
        )?;
        if ship.hp_bps == 0 || ship.hp_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("port_ships[{idx}].hp_bps"),
                "port ship hp_bps must be in 1..=10000",
            ));
        }
        let hex = validate_land_basing(
            ship.port_hex,
            ctrl_mp,
            map,
            factions,
            file,
            &format!("port_ships[{idx}].port_hex"),
        )?;
        if hex.port_level == 0 {
            return Err(val_err(
                file,
                format!("port_ships[{idx}].port_hex"),
                "port ship must be stationed at a land hex with port_level > 0",
            ));
        }
    }

    // 3. Task forces (non-empty, sea hex, zero opposing-side overlap, global ShipId uniqueness).
    let mut sea_hex_sides: BTreeMap<HexCoord, PlayableSide> = BTreeMap::new();
    for (idx, tf) in oob.task_forces.values().enumerate() {
        if tf.ships.is_empty() {
            return Err(val_err(
                file,
                format!("task_forces[{idx}].ships"),
                "task force must contain at least one ship",
            ));
        }
        let ctrl_mp = resolve_active_owner_mp(
            &tf.owner_nation,
            factions,
            file,
            &format!("task_forces[{idx}].owner_nation"),
        )?;
        validate_active_command_node(
            &tf.command_node_id,
            ctrl_mp,
            &oob.command_nodes,
            file,
            &format!("task_forces[{idx}].command_node_id"),
        )?;
        let Some(hex) = map.hex_at(tf.sea_hex) else {
            return Err(val_err(
                file,
                format!("task_forces[{idx}].sea_hex"),
                "task force sea_hex is out of bounds",
            ));
        };
        if !hex.terrain.is_sea() {
            return Err(val_err(
                file,
                format!("task_forces[{idx}].sea_hex"),
                "task force must be placed on an Ocean or Coastal hex",
            ));
        }
        let Some(tf_side) = playable_side_of_major_power(ctrl_mp, factions) else {
            return Err(val_err(
                file,
                format!("task_forces[{idx}].owner_nation"),
                "task force controlling power must belong to a playable side",
            ));
        };
        if let Some(&existing_side) = sea_hex_sides.get(&tf.sea_hex) {
            if existing_side != tf_side {
                return Err(val_err(
                    file,
                    format!("task_forces[{idx}].sea_hex"),
                    "opposing sides cannot share a sea hex with turn-0 task forces",
                ));
            }
        } else {
            sea_hex_sides.insert(tf.sea_hex, tf_side);
        }

        for (s_idx, (ship_id, ship)) in tf.ships.iter().enumerate() {
            if !seen_ship_ids.insert(ship_id.clone()) {
                return Err(val_err(
                    file,
                    format!("task_forces[{idx}].ships[{s_idx}]"),
                    "ShipId must be globally unique across port_ships and task_forces",
                ));
            }
            if !unit_types.naval.contains_key(&ship.unit_type_id) {
                return Err(val_err(
                    file,
                    format!("task_forces[{idx}].ships[{s_idx}].unit_type_id"),
                    "task force ship must reference a naval unit_type_id",
                ));
            }
            if ship.hp_bps == 0 || ship.hp_bps > MAX_BPS {
                return Err(val_err(
                    file,
                    format!("task_forces[{idx}].ships[{s_idx}].hp_bps"),
                    "task force ship hp_bps must be in 1..=10000",
                ));
            }
        }
    }

    // 4. Air wings.
    for (idx, wing) in oob.air_wings.values().enumerate() {
        if !unit_types.air.contains_key(&wing.unit_type_id) {
            return Err(val_err(
                file,
                format!("air_wings[{idx}].unit_type_id"),
                "air wing must reference an air unit_type_id",
            ));
        }
        let ctrl_mp = resolve_active_owner_mp(
            &wing.owner_nation,
            factions,
            file,
            &format!("air_wings[{idx}].owner_nation"),
        )?;
        validate_active_command_node(
            &wing.command_node_id,
            ctrl_mp,
            &oob.command_nodes,
            file,
            &format!("air_wings[{idx}].command_node_id"),
        )?;
        if wing.strength_bps == 0 || wing.strength_bps > MAX_BPS {
            return Err(val_err(
                file,
                format!("air_wings[{idx}].strength_bps"),
                "air wing strength_bps must be in 1..=10000",
            ));
        }
        let hex = validate_land_basing(
            wing.airfield_hex,
            ctrl_mp,
            map,
            factions,
            file,
            &format!("air_wings[{idx}].airfield_hex"),
        )?;
        if hex.airfield_level == 0 {
            return Err(val_err(
                file,
                format!("air_wings[{idx}].airfield_hex"),
                "air wing must be stationed at a land hex with airfield_level > 0",
            ));
        }
    }

    // 5. Fixed attachments (unique id, valid owner_power, uniform basing, coastal battery adjacency, sort by id).
    let mut seen_attachment_ids: BTreeSet<AttachmentId> = BTreeSet::new();
    for (idx, att) in oob.fixed_attachments.iter().enumerate() {
        if !seen_attachment_ids.insert(att.id.clone()) {
            return Err(val_err(
                file,
                format!("fixed_attachments[{idx}].id"),
                "duplicate fixed attachment id",
            ));
        }
        if !factions.major_powers.contains_key(&att.owner_power) {
            return Err(val_err(
                file,
                format!("fixed_attachments[{idx}].owner_power"),
                "fixed attachment owner_power does not exist",
            ));
        }
        validate_land_basing(
            att.hex,
            &att.owner_power,
            map,
            factions,
            file,
            &format!("fixed_attachments[{idx}].hex"),
        )?;
        if att.coastal_battery > 0 && !has_sea_neighbor(map, att.hex) {
            return Err(val_err(
                file,
                format!("fixed_attachments[{idx}].coastal_battery"),
                "fixed attachment with coastal_battery > 0 must be adjacent to an Ocean or Coastal hex",
            ));
        }
    }
    oob.fixed_attachments.sort_by(|a, b| a.id.cmp(&b.id));

    // 6. Minor mobilization forces (unaligned or spawnable_midgame minors, domain-matching hexes,
    //    max 1 ground unit per hex per minor, sort by (y, x, unit_type_id), strip empty Vecs).
    for (m_idx, (minor_id, units)) in oob.minor_mobilization_forces.iter_mut().enumerate() {
        let Some(minor) = factions.minor_nations.get(minor_id) else {
            return Err(val_err(
                file,
                format!("minor_mobilization_forces[{m_idx}]"),
                "minor_mobilization_forces references unknown minor nation",
            ));
        };
        if minor.controlling_major_power.is_some() {
            return Err(val_err(
                file,
                format!("minor_mobilization_forces[{m_idx}]"),
                "pre-aligned minor nation cannot declare minor_mobilization_forces",
            ));
        }

        let mut minor_ground_hexes: BTreeSet<HexCoord> = BTreeSet::new();
        for (u_idx, unit) in units.iter().enumerate() {
            let Some(domain) = unit_type_domain(unit_types, &unit.unit_type_id) else {
                return Err(val_err(
                    file,
                    format!("minor_mobilization_forces[{m_idx}][{u_idx}].unit_type_id"),
                    "mobilization unit references unknown unit_type_id",
                ));
            };
            let Some(hex) = map.hex_at(unit.hex) else {
                return Err(val_err(
                    file,
                    format!("minor_mobilization_forces[{m_idx}][{u_idx}].hex"),
                    "mobilization unit hex is out of bounds",
                ));
            };
            if !hex.terrain.is_land() {
                return Err(val_err(
                    file,
                    format!("minor_mobilization_forces[{m_idx}][{u_idx}].hex"),
                    "mobilization unit must be placed on a land hex",
                ));
            }
            if !minor.spawnable_midgame
                && hex.initial_owner.as_ref()
                    != Some(&NationId::Minor {
                        id: minor_id.clone(),
                    })
            {
                return Err(val_err(
                    file,
                    format!("minor_mobilization_forces[{m_idx}][{u_idx}].hex"),
                    "non-spawnable minor mobilization unit must be placed on a hex owned by that minor",
                ));
            }
            match domain {
                UnitDomain::Ground => {
                    if !minor_ground_hexes.insert(unit.hex) {
                        return Err(val_err(
                            file,
                            format!("minor_mobilization_forces[{m_idx}][{u_idx}].hex"),
                            "at most one ground mobilization unit per hex per minor nation",
                        ));
                    }
                }
                UnitDomain::Naval => {
                    if hex.port_level == 0 {
                        return Err(val_err(
                            file,
                            format!("minor_mobilization_forces[{m_idx}][{u_idx}].hex"),
                            "naval mobilization unit requires a land hex with port_level > 0",
                        ));
                    }
                }
                UnitDomain::Air => {
                    if hex.airfield_level == 0 {
                        return Err(val_err(
                            file,
                            format!("minor_mobilization_forces[{m_idx}][{u_idx}].hex"),
                            "air mobilization unit requires a land hex with airfield_level > 0",
                        ));
                    }
                }
            }
        }

        units.sort_by(|a, b| {
            a.hex
                .row_major_key()
                .cmp(&b.hex.row_major_key())
                .then_with(|| a.unit_type_id.cmp(&b.unit_type_id))
        });
    }
    oob.minor_mobilization_forces
        .retain(|_, units| !units.is_empty());

    Ok(())
}

// ---------------------------------------------------------------------------
// 11. Economy & Convoys Validation & Normalization
// ---------------------------------------------------------------------------

fn is_adjacent_to_sea_zone(map: &MapBundle, coord: HexCoord, target_sz: &SeaZoneId) -> bool {
    odd_q_neighbors(coord, map.width, map.height).any(|(_, n_coord)| {
        map.hex_at(n_coord).is_some_and(|n_hex| {
            n_hex.terrain.is_sea() && n_hex.sea_zone_id.as_ref() == Some(target_sz)
        })
    })
}

fn validate_and_normalize_economy(
    mut raw: RawEconomySpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
) -> Result<EconomySpec, ScenarioError> {
    if !raw
        .initial_stockpiles
        .keys()
        .eq(factions.major_powers.keys())
    {
        return Err(val_err(
            file,
            "initial_stockpiles",
            "initial_stockpiles keys must match factions.major_powers exactly",
        ));
    }

    for (idx, init) in raw.initial_stockpiles.values_mut().enumerate() {
        if init.fuel < 0 {
            return Err(val_err(
                file,
                format!("initial_stockpiles[{idx}].fuel"),
                "initial fuel stockpile must be >= 0",
            ));
        }
        if init.manpower < 0 {
            return Err(val_err(
                file,
                format!("initial_stockpiles[{idx}].manpower"),
                "initial manpower stockpile must be >= 0",
            ));
        }
        validate_and_normalize_material_map(
            &mut init.materials,
            file,
            &format!("initial_stockpiles[{idx}].materials"),
        )?;
    }

    if raw.factory_rules.ic_per_military_factory <= 0 {
        return Err(val_err(
            file,
            "factory_rules.ic_per_military_factory",
            "ic_per_military_factory must be > 0",
        ));
    }
    if raw.factory_rules.conversion_ic_cost <= 0 {
        return Err(val_err(
            file,
            "factory_rules.conversion_ic_cost",
            "conversion_ic_cost must be > 0",
        ));
    }
    if raw.factory_rules.min_mobilization_bps_for_conversion > MAX_BPS {
        return Err(val_err(
            file,
            "factory_rules.min_mobilization_bps_for_conversion",
            "min_mobilization_bps_for_conversion must be <= 10000",
        ));
    }
    if raw.factory_rules.new_military_factory_ic_cost <= 0 {
        return Err(val_err(
            file,
            "factory_rules.new_military_factory_ic_cost",
            "new_military_factory_ic_cost must be > 0",
        ));
    }
    if raw.factory_rules.mine_build_ic_cost <= 0 {
        return Err(val_err(
            file,
            "factory_rules.mine_build_ic_cost",
            "mine_build_ic_cost must be > 0",
        ));
    }
    if raw.factory_rules.infra_repair_ic_cost <= 0 {
        return Err(val_err(
            file,
            "factory_rules.infra_repair_ic_cost",
            "infra_repair_ic_cost must be > 0",
        ));
    }
    validate_and_normalize_material_map(
        &mut raw.factory_rules.input_recipe,
        file,
        "factory_rules.input_recipe",
    )?;

    // Deposits -> canonical deposit_hexes: BTreeMap<HexId, DepositDef>.
    let mut deposit_hexes: BTreeMap<HexId, DepositDef> = BTreeMap::new();
    for (idx, mut dep) in raw.deposits.into_iter().enumerate() {
        let Some(hex_id) = dep.coord.checked_to_hex_id(map.width, map.height) else {
            return Err(val_err(
                file,
                format!("deposits[{idx}].coord"),
                "deposit coordinate is out of bounds",
            ));
        };
        if deposit_hexes.contains_key(&hex_id) {
            return Err(val_err(
                file,
                format!("deposits[{idx}].coord"),
                "duplicate deposit coordinate",
            ));
        }
        let Some(hex) = map.hex_at(dep.coord) else {
            return Err(val_err(
                file,
                format!("deposits[{idx}].coord"),
                "deposit coordinate is out of bounds",
            ));
        };
        if !hex.terrain.is_land() {
            return Err(val_err(
                file,
                format!("deposits[{idx}].coord"),
                "resource deposit must be placed on a land hex",
            ));
        }
        if dep.fuel_yield < 0 {
            return Err(val_err(
                file,
                format!("deposits[{idx}].fuel_yield"),
                "deposit fuel_yield must be >= 0",
            ));
        }
        validate_and_normalize_material_map(
            &mut dep.yield_per_turn,
            file,
            &format!("deposits[{idx}].yield_per_turn"),
        )?;
        deposit_hexes.insert(
            hex_id,
            DepositDef {
                yield_per_turn: dep.yield_per_turn,
                fuel_yield: dep.fuel_yield,
                starts_developed: dep.starts_developed,
            },
        );
    }

    // Convoy routes.
    for (idx, route) in raw.convoy_routes.values_mut().enumerate() {
        let Some(sender_mp) = factions.major_powers.get(&route.sender) else {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].sender"),
                "convoy route sender does not exist",
            ));
        };
        let Some(receiver_mp) = factions.major_powers.get(&route.receiver) else {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].receiver"),
                "convoy route receiver does not exist",
            ));
        };
        if route.sender == route.receiver {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}]"),
                "convoy sender and receiver must be distinct major powers",
            ));
        }
        if sender_mp.side_id != receiver_mp.side_id {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}]"),
                "convoy sender and receiver must belong to the same playable side",
            ));
        }
        if route.origin_port == route.dest_port {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}]"),
                "convoy origin_port and dest_port must be distinct hexes",
            ));
        }
        let Some(origin_hex) = map.hex_at(route.origin_port) else {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].origin_port"),
                "convoy origin_port is out of bounds",
            ));
        };
        if !origin_hex.terrain.is_land() || origin_hex.port_level == 0 {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].origin_port"),
                "convoy origin_port must be a land hex with port_level > 0",
            ));
        }
        let Some(dest_hex) = map.hex_at(route.dest_port) else {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].dest_port"),
                "convoy dest_port is out of bounds",
            ));
        };
        if !dest_hex.terrain.is_land() || dest_hex.port_level == 0 {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].dest_port"),
                "convoy dest_port must be a land hex with port_level > 0",
            ));
        }

        let (Some(first_sz), Some(last_sz)) =
            (route.sea_zone_path.first(), route.sea_zone_path.last())
        else {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].sea_zone_path"),
                "convoy sea_zone_path must be non-empty",
            ));
        };

        let mut visited_sz: BTreeSet<&SeaZoneId> = BTreeSet::new();
        let mut prev_sz: Option<&SeaZoneId> = None;
        for sz_id in &route.sea_zone_path {
            if !map.sea_zones.contains_key(sz_id) {
                return Err(val_err(
                    file,
                    format!("convoy_routes[{idx}].sea_zone_path"),
                    "convoy sea_zone_path references unknown sea zone",
                ));
            }
            if !visited_sz.insert(sz_id) {
                return Err(val_err(
                    file,
                    format!("convoy_routes[{idx}].sea_zone_path"),
                    "convoy sea_zone_path must be a simple path with no repeated sea zones",
                ));
            }
            if let Some(prev) = prev_sz {
                let is_adj = map
                    .sea_zones
                    .get(prev)
                    .is_some_and(|def| def.adjacent_sea_zones.contains(sz_id));
                if !is_adj {
                    return Err(val_err(
                        file,
                        format!("convoy_routes[{idx}].sea_zone_path"),
                        "convoy sea_zone_path must step strictly between adjacent sea zones",
                    ));
                }
            }
            prev_sz = Some(sz_id);
        }

        if !is_adjacent_to_sea_zone(map, route.origin_port, first_sz) {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].origin_port"),
                "convoy origin_port must be adjacent to the first sea zone in sea_zone_path",
            ));
        }
        if !is_adjacent_to_sea_zone(map, route.dest_port, last_sz) {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].dest_port"),
                "convoy dest_port must be adjacent to the last sea zone in sea_zone_path",
            ));
        }

        if route.fuel < 0 {
            return Err(val_err(
                file,
                format!("convoy_routes[{idx}].fuel"),
                "convoy fuel amount must be >= 0",
            ));
        }
        validate_and_normalize_material_map(
            &mut route.materials,
            file,
            &format!("convoy_routes[{idx}].materials"),
        )?;
    }

    Ok(EconomySpec {
        initial_stockpiles: raw.initial_stockpiles,
        factory_rules: raw.factory_rules,
        deposit_hexes,
        convoy_routes: raw.convoy_routes,
    })
}

// ---------------------------------------------------------------------------
// 12. Declarative Events Validation & Normalization
// ---------------------------------------------------------------------------

fn validate_condition_expr(
    cond: &ConditionExpr,
    depth: u8,
    map: &MapBundle,
    factions: &FactionsSpec,
    file: &str,
    field_path: &str,
) -> Result<(), ScenarioError> {
    if depth > MAX_EVENT_CONDITION_DEPTH {
        return Err(val_err(
            file,
            field_path,
            "event ConditionExpr depth exceeds MAX_EVENT_CONDITION_DEPTH",
        ));
    }

    match cond {
        ConditionExpr::All { conditions } | ConditionExpr::Any { conditions } => {
            if conditions.is_empty() {
                return Err(val_err(
                    file,
                    field_path,
                    "ConditionExpr All/Any must contain at least one child condition",
                ));
            }
            let next_depth = depth.saturating_add(1);
            for child in conditions {
                validate_condition_expr(child, next_depth, map, factions, file, field_path)?;
            }
        }
        ConditionExpr::Not { condition } => {
            validate_condition_expr(
                condition,
                depth.saturating_add(1),
                map,
                factions,
                file,
                field_path,
            )?;
        }
        ConditionExpr::TurnAtLeast { turn } => {
            if *turn < 1 {
                return Err(val_err(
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
            let Some(resolved) = map.hex_at(*hex) else {
                return Err(val_err(
                    file,
                    field_path,
                    "ConditionExpr::HexControlledBy hex is out of bounds",
                ));
            };
            if !resolved.terrain.is_land() {
                return Err(val_err(
                    file,
                    field_path,
                    "ConditionExpr::HexControlledBy must reference a land hex",
                ));
            }
            if !factions.sides.contains_key(side) {
                return Err(val_err(
                    file,
                    field_path,
                    "ConditionExpr::HexControlledBy references unknown side",
                ));
            }
        }
        ConditionExpr::NationBelligerent { nation }
        | ConditionExpr::NationCapitulated { nation } => {
            if !nation_exists(nation, factions) {
                return Err(val_err(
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
                return Err(val_err(
                    file,
                    field_path,
                    "ConditionExpr::AlignmentAtLeast references unknown minor nation",
                ));
            }
            if *threshold_bps > MAX_BPS {
                return Err(val_err(
                    file,
                    field_path,
                    "ConditionExpr::AlignmentAtLeast threshold_bps must be <= 10000",
                ));
            }
        }
    }

    Ok(())
}

fn validate_and_normalize_effects(
    effects: &mut [EventEffect],
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
    base_field_path: &str,
) -> Result<(), ScenarioError> {
    for (e_idx, effect) in effects.iter_mut().enumerate() {
        let field_path = format!("{base_field_path}[{e_idx}]");
        match effect {
            EventEffect::SetBelligerent {
                nation,
                belligerent,
            } => {
                if !*belligerent {
                    return Err(val_err(
                        file,
                        field_path,
                        "SetBelligerent only allows one-way war entry (belligerent = true)",
                    ));
                }
                let _ = resolve_active_owner_mp(nation, factions, file, &field_path)?;
            }
            EventEffect::DeclareWar { aggressor, target } => {
                let Some(agg_mp) = factions.major_powers.get(aggressor) else {
                    return Err(val_err(
                        file,
                        field_path,
                        "DeclareWar aggressor major power does not exist",
                    ));
                };
                let target_side = match target {
                    NationId::Major { id } => {
                        let Some(mp) = factions.major_powers.get(id) else {
                            return Err(val_err(
                                file,
                                field_path,
                                "DeclareWar target major power does not exist",
                            ));
                        };
                        &mp.side_id
                    }
                    NationId::Minor { id } => {
                        let Some(minor) = factions.minor_nations.get(id) else {
                            return Err(val_err(
                                file,
                                field_path,
                                "DeclareWar target minor nation does not exist",
                            ));
                        };
                        &minor.side_id
                    }
                };
                if &agg_mp.side_id == target_side {
                    return Err(val_err(
                        file,
                        field_path,
                        "DeclareWar cannot target a nation on the same side",
                    ));
                }
            }
            EventEffect::AlignMinor {
                minor_nation,
                controlling_major_power,
            } => {
                if !factions.major_powers.contains_key(controlling_major_power) {
                    return Err(val_err(
                        file,
                        field_path,
                        "AlignMinor controlling_major_power does not exist",
                    ));
                }
                let Some(minor) = factions.minor_nations.get(minor_nation) else {
                    return Err(val_err(
                        file,
                        field_path,
                        "AlignMinor minor_nation does not exist",
                    ));
                };
                if minor.controlling_major_power.is_some() || minor.spawnable_midgame {
                    return Err(val_err(
                        file,
                        field_path,
                        "AlignMinor may only target an unaligned, non-spawnable minor nation",
                    ));
                }
            }
            EventEffect::TransferHexes { hexes, new_owner } => {
                if !nation_exists(new_owner, factions) {
                    return Err(val_err(
                        file,
                        field_path,
                        "TransferHexes new_owner does not exist",
                    ));
                }
                let mut seen: BTreeSet<HexCoord> = BTreeSet::new();
                for &coord in hexes.iter() {
                    let Some(hex) = map.hex_at(coord) else {
                        return Err(val_err(
                            file,
                            field_path,
                            "TransferHexes coordinate is out of bounds",
                        ));
                    };
                    if !hex.terrain.is_land() {
                        return Err(val_err(
                            file,
                            field_path,
                            "TransferHexes can only target land hexes",
                        ));
                    }
                    if !seen.insert(coord) {
                        return Err(val_err(
                            file,
                            field_path,
                            "TransferHexes contains duplicate hex coordinates",
                        ));
                    }
                }
                hexes.sort_by_key(|c| c.row_major_key());
            }
            EventEffect::SpawnMinorNation {
                minor_nation,
                controlling_major_power,
            } => {
                if !factions.major_powers.contains_key(controlling_major_power) {
                    return Err(val_err(
                        file,
                        field_path,
                        "SpawnMinorNation controlling_major_power does not exist",
                    ));
                }
                let Some(minor) = factions.minor_nations.get(minor_nation) else {
                    return Err(val_err(
                        file,
                        field_path,
                        "SpawnMinorNation minor_nation does not exist",
                    ));
                };
                if !minor.spawnable_midgame {
                    return Err(val_err(
                        file,
                        field_path,
                        "SpawnMinorNation requires a minor nation with spawnable_midgame = true",
                    ));
                }
            }
            EventEffect::SpawnUnit {
                unit,
                owner_nation,
                command_node_id,
            } => {
                let Some(domain) = unit_type_domain(unit_types, &unit.unit_type_id) else {
                    return Err(val_err(
                        file,
                        field_path,
                        "SpawnUnit references unknown unit_type_id",
                    ));
                };
                let Some(hex) = map.hex_at(unit.hex) else {
                    return Err(val_err(
                        file,
                        field_path,
                        "SpawnUnit hex coordinate is out of bounds",
                    ));
                };
                if !hex.terrain.is_land() {
                    return Err(val_err(
                        file,
                        field_path,
                        "SpawnUnit must target a land hex",
                    ));
                }
                match domain {
                    UnitDomain::Ground => {}
                    UnitDomain::Naval => {
                        if hex.port_level == 0 {
                            return Err(val_err(
                                file,
                                field_path,
                                "naval SpawnUnit requires a land hex with port_level > 0",
                            ));
                        }
                    }
                    UnitDomain::Air => {
                        if hex.airfield_level == 0 {
                            return Err(val_err(
                                file,
                                field_path,
                                "air SpawnUnit requires a land hex with airfield_level > 0",
                            ));
                        }
                    }
                }
                match owner_nation {
                    NationId::Major { id } => {
                        if !factions.major_powers.contains_key(id) {
                            return Err(val_err(
                                file,
                                field_path,
                                "SpawnUnit owner_nation major power does not exist",
                            ));
                        }
                        let Some(cmd_id) = command_node_id else {
                            return Err(val_err(
                                file,
                                field_path,
                                "SpawnUnit for a MajorPower requires command_node_id",
                            ));
                        };
                        validate_active_command_node(cmd_id, id, command_nodes, file, &field_path)?;
                    }
                    NationId::Minor { id } => {
                        let Some(minor) = factions.minor_nations.get(id) else {
                            return Err(val_err(
                                file,
                                field_path,
                                "SpawnUnit owner_nation minor nation does not exist",
                            ));
                        };
                        if let Some(ref ctrl_mp) = minor.controlling_major_power {
                            let Some(cmd_id) = command_node_id else {
                                return Err(val_err(
                                    file,
                                    field_path,
                                    "SpawnUnit for a pre-aligned MinorNation requires command_node_id",
                                ));
                            };
                            validate_active_command_node(
                                cmd_id,
                                ctrl_mp,
                                command_nodes,
                                file,
                                &field_path,
                            )?;
                        } else if command_node_id.is_some() {
                            return Err(val_err(
                                file,
                                field_path,
                                "SpawnUnit for an unaligned or spawnable_midgame MinorNation must omit command_node_id",
                            ));
                        }
                    }
                }
            }
            EventEffect::AdjustMorale { nation, delta_bps }
            | EventEffect::AdjustMobilization { nation, delta_bps } => {
                if !nation_exists(nation, factions) {
                    return Err(val_err(
                        file,
                        field_path,
                        "morale/mobilization effect references unknown nation",
                    ));
                }
                if !(MIN_DELTA_BPS..=MAX_DELTA_BPS).contains(delta_bps) {
                    return Err(val_err(
                        file,
                        field_path,
                        "morale/mobilization delta_bps must be within -10000..=10000",
                    ));
                }
            }
            EventEffect::SetDecisionFlag { flag, value: _ } => {
                validate_clean_string(
                    flag,
                    MAX_SHORT_TEXT_BYTES,
                    ErrorCode::ValidationFailed,
                    file,
                    &field_path,
                )?;
            }
            EventEffect::GrantResources {
                major_power,
                materials,
                fuel,
                manpower,
            } => {
                if !factions.major_powers.contains_key(major_power) {
                    return Err(val_err(
                        file,
                        field_path,
                        "GrantResources references unknown major power",
                    ));
                }
                if *fuel < 0 {
                    return Err(val_err(
                        file,
                        field_path,
                        "GrantResources fuel must be >= 0",
                    ));
                }
                if *manpower < 0 {
                    return Err(val_err(
                        file,
                        field_path,
                        "GrantResources manpower must be >= 0",
                    ));
                }
                validate_and_normalize_material_map(materials, file, &field_path)?;
            }
            EventEffect::TriggerVictory { winner: _ } => {}
        }
    }
    Ok(())
}

fn validate_and_normalize_events(
    events: &mut EventsSpec,
    map: &MapBundle,
    factions: &FactionsSpec,
    unit_types: &UnitTypesSpec,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeDef>,
    file: &str,
) -> Result<(), ScenarioError> {
    for (idx, ev) in events.events.values_mut().enumerate() {
        validate_condition_expr(
            &ev.condition,
            1,
            map,
            factions,
            file,
            &format!("events[{idx}].condition"),
        )?;

        if let Some(ref mut decision) = ev.decision_prompt {
            if !factions
                .major_powers
                .contains_key(&decision.target_major_power)
            {
                return Err(val_err(
                    file,
                    format!("events[{idx}].decision_prompt.target_major_power"),
                    "decision prompt target_major_power does not exist",
                ));
            }
            validate_clean_string(
                &decision.prompt_key,
                MAX_SHORT_TEXT_BYTES,
                ErrorCode::ValidationFailed,
                file,
                &format!("events[{idx}].decision_prompt.prompt_key"),
            )?;
            if !decision.options.contains_key(&decision.default_option_id) {
                return Err(val_err(
                    file,
                    format!("events[{idx}].decision_prompt.default_option_id"),
                    "decision default_option_id must exist in decision options",
                ));
            }
            for (o_idx, opt) in decision.options.values_mut().enumerate() {
                validate_clean_string(
                    &opt.label_key,
                    MAX_SHORT_TEXT_BYTES,
                    ErrorCode::ValidationFailed,
                    file,
                    &format!("events[{idx}].decision_prompt.options[{o_idx}].label_key"),
                )?;
                validate_and_normalize_effects(
                    &mut opt.effects,
                    map,
                    factions,
                    unit_types,
                    command_nodes,
                    file,
                    &format!("events[{idx}].decision_prompt.options[{o_idx}].effects"),
                )?;
            }
        }

        validate_and_normalize_effects(
            &mut ev.effects,
            map,
            factions,
            unit_types,
            command_nodes,
            file,
            &format!("events[{idx}].effects"),
        )?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 13. LLM Staff Topology (`RolesSpec`) Validation
// ---------------------------------------------------------------------------

fn validate_roles(
    roles: &RolesSpec,
    factions: &FactionsSpec,
    command_index: &PowerCommandIndex,
    file: &str,
) -> Result<(), ScenarioError> {
    if roles.staff_cycle.is_empty() {
        return Err(val_err(
            file,
            "staff_cycle",
            "staff_cycle must contain at least one stage",
        ));
    }
    // Check MAX_STAFF_STAGES ceiling prior to (phase, RoleArchetype) uniqueness (`REV-092`).
    if roles.staff_cycle.len() > MAX_STAFF_STAGES {
        return Err(val_err(
            file,
            "staff_cycle",
            "staff_cycle length exceeds MAX_STAFF_STAGES",
        ));
    }

    let mut seen_stage_ids: BTreeSet<&StageId> = BTreeSet::new();
    let mut seen_phase_roles: BTreeSet<(StaffStagePhase, RoleArchetype)> = BTreeSet::new();
    let mut prev_phase: Option<StaffStagePhase> = None;

    for (idx, stage) in roles.staff_cycle.iter().enumerate() {
        if !seen_stage_ids.insert(&stage.stage_id) {
            return Err(val_err(
                file,
                format!("staff_cycle[{idx}].stage_id"),
                "duplicate stage_id in staff_cycle",
            ));
        }
        if stage.roles.is_empty() {
            return Err(val_err(
                file,
                format!("staff_cycle[{idx}].roles"),
                "staff_cycle stage must include at least one role archetype",
            ));
        }
        if let Some(prev) = prev_phase
            && stage.phase < prev
        {
            return Err(val_err(
                file,
                format!("staff_cycle[{idx}].phase"),
                "staff_cycle phases must be monotonically ordered (Report <= Strategic <= Operational)",
            ));
        }
        prev_phase = Some(stage.phase);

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
                return Err(val_err(
                    file,
                    format!("staff_cycle[{idx}].roles"),
                    "role archetype is not allowed in this staff stage phase",
                ));
            }
            if !seen_phase_roles.insert((stage.phase, archetype)) {
                return Err(val_err(
                    file,
                    format!("staff_cycle[{idx}].roles"),
                    "duplicate (phase, role archetype) pair across staff_cycle",
                ));
            }
        }
    }

    if !roles.power_roles.keys().eq(factions.major_powers.keys()) {
        return Err(val_err(
            file,
            "power_roles",
            "power_roles keys must match factions.major_powers exactly",
        ));
    }

    for (p_idx, (mp_id, role_map)) in roles.power_roles.iter().enumerate() {
        let Some(nhc_id) = command_index.nhc_by_power.get(mp_id) else {
            return Err(val_err(
                file,
                format!("power_roles[{p_idx}]"),
                "major power is missing NationalHighCommand",
            ));
        };
        let Some(expected_theaters) = command_index.theaters_by_power.get(mp_id) else {
            return Err(val_err(
                file,
                format!("power_roles[{p_idx}]"),
                "major power command index entry is missing",
            ));
        };

        let mut seen_national_archetypes: BTreeSet<RoleArchetype> = BTreeSet::new();
        let mut bound_theaters: BTreeSet<&CommandNodeId> = BTreeSet::new();
        let mut theater_role_count: usize = 0;

        for (r_idx, binding) in role_map.values().enumerate() {
            match binding.archetype {
                RoleArchetype::CivilianLeadership
                | RoleArchetype::IntelligenceOffice
                | RoleArchetype::HighCommand => {
                    if !seen_national_archetypes.insert(binding.archetype) {
                        return Err(val_err(
                            file,
                            format!("power_roles[{p_idx}][{r_idx}].archetype"),
                            "at most one role per national archetype is allowed per major power",
                        ));
                    }
                    if &binding.command_node_id != nhc_id {
                        return Err(val_err(
                            file,
                            format!("power_roles[{p_idx}][{r_idx}].command_node_id"),
                            "national role archetype must bind to its major power's NationalHighCommand",
                        ));
                    }
                }
                RoleArchetype::TheaterBranchCommander => {
                    theater_role_count = theater_role_count.saturating_add(1);
                    if theater_role_count > MAX_THEATERS_PER_POWER {
                        return Err(val_err(
                            file,
                            format!("power_roles[{p_idx}]"),
                            "theater role count exceeds MAX_THEATERS_PER_POWER",
                        ));
                    }
                    if !expected_theaters.contains(&binding.command_node_id) {
                        return Err(val_err(
                            file,
                            format!("power_roles[{p_idx}][{r_idx}].command_node_id"),
                            "TheaterBranchCommander must bind to a TheaterBranchCommand owned by the same major power",
                        ));
                    }
                    if !bound_theaters.insert(&binding.command_node_id) {
                        return Err(val_err(
                            file,
                            format!("power_roles[{p_idx}][{r_idx}].command_node_id"),
                            "multiple TheaterBranchCommander roles cannot bind to the same TheaterBranchCommand",
                        ));
                    }
                }
            }
        }

        if bound_theaters.len() != expected_theaters.len() {
            return Err(val_err(
                file,
                format!("power_roles[{p_idx}]"),
                "TheaterBranchCommander roles must form a 1:1 bijection with the major power's TheaterBranchCommand nodes",
            ));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 14. AssetManifest & Pure-Rust PNG IHDR Validation (`REV-015`, `REV-043`, `REV-071`)
// ---------------------------------------------------------------------------

fn has_png_extension(norm_path: &str) -> bool {
    let Some(file_name) = norm_path.rsplit('/').next() else {
        return false;
    };
    let Some((stem, ext)) = file_name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && ext.eq_ignore_ascii_case("png")
}

fn validate_png_ihdr(
    bytes: &[u8],
    expected_width: u32,
    expected_height: u32,
    png_file: &str,
) -> Result<(), ScenarioError> {
    const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    let Some(hdr) = bytes.first_chunk::<33>() else {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas is truncated (fewer than 33 bytes)",
        )
        .with_file(png_file));
    };

    let [
        s0,
        s1,
        s2,
        s3,
        s4,
        s5,
        s6,
        s7,
        len0,
        len1,
        len2,
        len3,
        t0,
        t1,
        t2,
        t3,
        w0,
        w1,
        w2,
        w3,
        h0,
        h1,
        h2,
        h3,
        bit_depth,
        color_type,
        compression,
        filter,
        interlace,
        _,
        _,
        _,
        _,
    ] = *hdr;

    if [s0, s1, s2, s3, s4, s5, s6, s7] != PNG_SIGNATURE {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas has an invalid 8-byte PNG signature",
        )
        .with_file(png_file));
    }

    if u32::from_be_bytes([len0, len1, len2, len3]) != 13 || [t0, t1, t2, t3] != *b"IHDR" {
        return Err(ScenarioError::new(
            ErrorCode::InvalidAsset,
            "PNG atlas is missing a valid 13-byte IHDR chunk",
        )
        .with_file(png_file));
    }

    let width = u32::from_be_bytes([w0, w1, w2, w3]);
    let height = u32::from_be_bytes([h0, h1, h2, h3]);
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

    for (idx, (key, sprite)) in overrides.into_iter().enumerate() {
        // Validate every SpriteRef fail-closed even for unknown keys (`REV-015`).
        validate_clean_string(
            &sprite.atlas,
            MAX_SHORT_TEXT_BYTES,
            ErrorCode::InvalidAsset,
            assets_file,
            &format!("{section_name}[{idx}].atlas"),
        )?;

        let Some(atlas) = atlases.get(&sprite.atlas) else {
            return Err(asset_err(
                assets_file,
                format!("{section_name}[{idx}].atlas"),
                "sprite override references unknown atlas key",
            ));
        };

        if sprite.w == 0 || sprite.h == 0 {
            return Err(asset_err(
                assets_file,
                format!("{section_name}[{idx}]"),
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
            return Err(asset_err(
                assets_file,
                format!("{section_name}[{idx}]"),
                "sprite rectangle exceeds declared atlas dimensions",
            ));
        }

        if is_known_key(&key) {
            retained.insert(key, sprite);
        } else {
            // Non-reflecting warning (`REV-015`, `REV-071`): NEVER echo raw unknown key!
            // Strip unknown keys from ValidatedAssets.manifest.
            let index = u32::try_from(idx).unwrap_or(u32::MAX);
            warnings.push(ScenarioWarning::UnknownSpriteKey { section, index });
        }
    }

    Ok(retained)
}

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

    for (idx, (atlas_key, atlas_def)) in manifest.atlases.into_iter().enumerate() {
        validate_clean_string(
            &atlas_key,
            MAX_SHORT_TEXT_BYTES,
            ErrorCode::InvalidAsset,
            assets_file,
            &format!("atlases[{idx}]"),
        )?;

        let norm_path = validate_rel_path(&atlas_def.path).map_err(|err| {
            ScenarioError::new(err.code, err.message)
                .with_file(assets_file)
                .with_field_path(format!("atlases[{idx}].path"))
        })?;

        if !has_png_extension(&norm_path) {
            return Err(asset_err(
                assets_file,
                format!("atlases[{idx}].path"),
                "atlas file path must end with .png",
            ));
        }

        if atlas_def.width == 0
            || atlas_def.width > MAX_PNG_DIMENSION
            || atlas_def.height == 0
            || atlas_def.height > MAX_PNG_DIMENSION
        {
            return Err(asset_err(
                assets_file,
                format!("atlases[{idx}]"),
                "atlas width and height must be within 1..=4096",
            ));
        }

        // Move PNG bytes out of PackSource without cloning; reuse already-moved bytes if
        // multiple atlas entries reference the same verified .png path.
        if let Some(existing_bytes) = png_blobs.get(&norm_path) {
            validate_png_ihdr(
                existing_bytes,
                atlas_def.width,
                atlas_def.height,
                &norm_path,
            )?;
        } else {
            let Some(bytes) = source.take(&norm_path) else {
                return Err(asset_err(
                    assets_file,
                    format!("atlases[{idx}].path"),
                    "referenced PNG atlas file does not exist in scenario pack",
                ));
            };
            validate_png_ihdr(&bytes, atlas_def.width, atlas_def.height, &norm_path)?;
            png_blobs.insert(norm_path.clone(), bytes);
        }

        normalized_atlases.insert(
            atlas_key,
            AtlasDef {
                path: norm_path,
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
        |key| TerrainType::ALL.iter().any(|t| t.as_str() == key),
        &mut warnings,
    )?;

    let unit_overrides = validate_override_section(
        manifest.unit_overrides,
        AssetOverrideSection::UnitOverrides,
        &normalized_atlases,
        assets_file,
        |key| {
            unit_types.ground.contains_key(key)
                || unit_types.naval.contains_key(key)
                || unit_types.air.contains_key(key)
        },
        &mut warnings,
    )?;

    let stamp_overrides = validate_override_section(
        manifest.stamp_overrides,
        AssetOverrideSection::StampOverrides,
        &normalized_atlases,
        assets_file,
        |key| CANONICAL_STAMP_KEYS.contains(&key),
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
    for &meta_file in ROOT_METADATA_ALLOWLIST {
        allowlisted.insert(meta_file);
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
    use super::*;
    use crate::types::{
        AirWingId, AirWingPlacement, AirWingTypeDef, AssetVersion, CalendarSpec, ConvoyRouteDef,
        ConvoyRouteId, DecisionOptionDef, DecisionOptionId, DecisionSpec, DeclarativeEventDef,
        DepositPlacement, EventId, FactoryRules, FixedAttachmentPlacement, GroundUnitPlacement,
        GroundUnitTypeDef, HexDir, HexOverride, InitialAlignment, MajorPowerDef, MaterialId,
        MinorNationDef, MinorNationId, MobilizationUnitDef, NationEconomyInit, NavalShipClass,
        NavalShipPlacement, NavalShipTypeDef, PackFiles, PortShipPlacement, RoleBindingDef, RoleId,
        SeaZoneDef, Season, ShipId, StaffStageDef, TaskForceId, TaskForcePlacement,
        TechTierModifiers, TechTrackDef, TechTrackId, UnitId, WeatherState, WeatherZoneDef,
        WeatherZoneId,
    };

    fn id<T: TryFrom<&'static str, Error = ScenarioError>>(s: &'static str) -> T {
        T::try_from(s).unwrap()
    }

    fn make_png(
        width: u32,
        height: u32,
        bit_depth: u8,
        color_type: u8,
        compression: u8,
        filter: u8,
        interlace: u8,
    ) -> Vec<u8> {
        let mut out = Vec::with_capacity(33);
        out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        out.extend_from_slice(&13u32.to_be_bytes());
        out.extend_from_slice(b"IHDR");
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.push(bit_depth);
        out.push(color_type);
        out.push(compression);
        out.push(filter);
        out.push(interlace);
        out.extend_from_slice(&[0, 0, 0, 0]);
        out
    }

    fn base_paths() -> NormalizedPackPaths {
        NormalizedPackPaths {
            manifest: "scenario.json".to_owned(),
            map: "map.json".to_owned(),
            weather: "weather.json".to_owned(),
            factions: "factions.json".to_owned(),
            unit_types: "unit_types.json".to_owned(),
            oob: "oob.json".to_owned(),
            economy: "economy.json".to_owned(),
            tech: "tech.json".to_owned(),
            events: "events.json".to_owned(),
            roles: "roles.json".to_owned(),
            assets: None,
        }
    }

    fn base_source(paths: &NormalizedPackPaths) -> PackSource {
        let mut files = BTreeMap::new();
        for p in [
            &paths.manifest,
            &paths.map,
            &paths.weather,
            &paths.factions,
            &paths.unit_types,
            &paths.oob,
            &paths.economy,
            &paths.tech,
            &paths.events,
            &paths.roles,
        ] {
            files.insert(p.clone(), Vec::new());
        }
        if let Some(ref a) = paths.assets {
            files.insert(a.clone(), Vec::new());
        }
        PackSource::from_verified_files(files)
    }

    fn base_raw() -> (RawDomainData, PackSource) {
        let paths = base_paths();
        let source = base_source(&paths);

        let manifest = ScenarioManifest {
            scenario_id: "test-scenario".to_owned(),
            display_name: "Test Scenario".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            license: Some("MIT".to_owned()),
            attribution: Some("Open Hex Team".to_owned()),
            calendar: CalendarSpec {
                start_year: 1940,
                start_month: 2,
                start_day: 29,
                days_per_round: 7,
                max_rounds: 52,
            },
            files: PackFiles {
                map: paths.map.clone(),
                weather: paths.weather.clone(),
                factions: paths.factions.clone(),
                unit_types: paths.unit_types.clone(),
                oob: paths.oob.clone(),
                economy: paths.economy.clone(),
                tech: paths.tech.clone(),
                events: paths.events.clone(),
                roles: paths.roles.clone(),
                assets: None,
            },
        };

        let mut transitions = BTreeMap::new();
        for s in Season::ALL {
            transitions.insert(s, [5_000, 3_000, 1_000, 1_000]);
        }
        let mut weather_zones = BTreeMap::new();
        weather_zones.insert(
            id::<WeatherZoneId>("temperate"),
            WeatherZoneDef {
                name: "Temperate".to_owned(),
                initial_weather: WeatherState::Clear,
                transitions,
            },
        );
        let weather = WeatherSpec {
            zones: weather_zones,
        };

        let mut sides = BTreeMap::new();
        sides.insert(
            id::<SideId>("allies"),
            SideDef::Playable {
                side: PlayableSide::Allies,
            },
        );
        sides.insert(
            id::<SideId>("axis"),
            SideDef::Playable {
                side: PlayableSide::Axis,
            },
        );
        sides.insert(id::<SideId>("neutral_belgium"), SideDef::Neutral);
        sides.insert(id::<SideId>("neutral_vichy"), SideDef::Neutral);

        let mut major_powers = BTreeMap::new();
        major_powers.insert(
            id::<MajorPowerId>("uk"),
            MajorPowerDef {
                side_id: id("allies"),
                initial_belligerent: true,
                initial_morale_bps: 8_000,
                initial_mobilization_bps: 5_000,
                capitulation_threshold_bps: 1_000,
                capital_hex: HexCoord::new(0, 0),
            },
        );
        major_powers.insert(
            id::<MajorPowerId>("usa"),
            MajorPowerDef {
                side_id: id("allies"),
                initial_belligerent: false,
                initial_morale_bps: 8_000,
                initial_mobilization_bps: 2_000,
                capitulation_threshold_bps: 1_000,
                capital_hex: HexCoord::new(0, 1),
            },
        );
        major_powers.insert(
            id::<MajorPowerId>("germany"),
            MajorPowerDef {
                side_id: id("axis"),
                initial_belligerent: true,
                initial_morale_bps: 8_500,
                initial_mobilization_bps: 7_000,
                capitulation_threshold_bps: 1_000,
                capital_hex: HexCoord::new(3, 0),
            },
        );

        let mut minor_nations = BTreeMap::new();
        minor_nations.insert(
            id::<MinorNationId>("canada"),
            MinorNationDef {
                side_id: id("allies"),
                controlling_major_power: Some(id("uk")),
                default_command_node_id: Some(id("uk_west")),
                initial_belligerent: true,
                initial_alignment: None,
                initial_morale_bps: 7_500,
                initial_mobilization_bps: 4_000,
                capitulation_threshold_bps: 1_000,
                capital_hex: HexCoord::new(1, 0),
                spawnable_midgame: false,
            },
        );
        minor_nations.insert(
            id::<MinorNationId>("philippines"),
            MinorNationDef {
                side_id: id("allies"),
                controlling_major_power: Some(id("usa")),
                default_command_node_id: Some(id("usa_pac")),
                initial_belligerent: false,
                initial_alignment: None,
                initial_morale_bps: 7_000,
                initial_mobilization_bps: 2_000,
                capitulation_threshold_bps: 1_000,
                capital_hex: HexCoord::new(1, 1),
                spawnable_midgame: false,
            },
        );
        minor_nations.insert(
            id::<MinorNationId>("belgium"),
            MinorNationDef {
                side_id: id("neutral_belgium"),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: Some(InitialAlignment {
                    side: PlayableSide::Allies,
                    bps: 0,
                }),
                initial_morale_bps: 7_000,
                initial_mobilization_bps: 3_000,
                capitulation_threshold_bps: 1_000,
                capital_hex: HexCoord::new(2, 0),
                spawnable_midgame: false,
            },
        );
        minor_nations.insert(
            id::<MinorNationId>("vichy"),
            MinorNationDef {
                side_id: id("neutral_vichy"),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: None,
                initial_morale_bps: 6_000,
                initial_mobilization_bps: 2_000,
                capitulation_threshold_bps: 1_000,
                capital_hex: HexCoord::new(3, 1),
                spawnable_midgame: true,
            },
        );

        let factions = FactionsSpec {
            sides,
            major_powers,
            minor_nations,
        };

        // 4x3 map: row 2 is Ocean (sea zone "atlantic"), rows 0..1 are Plains.
        let mut sea_zones = BTreeMap::new();
        sea_zones.insert(
            id::<SeaZoneId>("atlantic"),
            SeaZoneDef {
                name: "Atlantic".to_owned(),
                adjacent_sea_zones: BTreeSet::from([id("north_sea")]),
            },
        );
        sea_zones.insert(
            id::<SeaZoneId>("north_sea"),
            SeaZoneDef {
                name: "North Sea".to_owned(),
                adjacent_sea_zones: BTreeSet::from([id("atlantic")]),
            },
        );

        let mk_land = |x: u16, y: u16, owner: Option<NationId>, port: u8, air: u8| HexOverride {
            coord: HexCoord::new(x, y),
            terrain: None,
            weather_zone_id: None,
            sea_zone_id: None,
            initial_owner: owner,
            city_name: None,
            victory_points: 0,
            civilian_factories: 0,
            military_factories: 0,
            port_level: port,
            airfield_level: air,
            depot_level: 0,
            fort_level: 0,
            rail: false,
            road: false,
            river_edges: BTreeSet::new(),
            strait_edges: BTreeSet::new(),
        };
        let mk_sea = |x: u16, y: u16, sz: &'static str| HexOverride {
            coord: HexCoord::new(x, y),
            terrain: Some(TerrainType::Ocean),
            weather_zone_id: None,
            sea_zone_id: Some(id(sz)),
            initial_owner: None,
            city_name: None,
            victory_points: 0,
            civilian_factories: 0,
            military_factories: 0,
            port_level: 0,
            airfield_level: 0,
            depot_level: 0,
            fort_level: 0,
            rail: false,
            road: false,
            river_edges: BTreeSet::new(),
            strait_edges: BTreeSet::new(),
        };

        let map = RawMapSpec {
            width: 4,
            height: 3,
            default_terrain: TerrainType::Plains,
            default_weather_zone: id("temperate"),
            default_sea_zone_id: None,
            sea_zones,
            hex_overrides: vec![
                mk_land(0, 0, Some(NationId::Major { id: id("uk") }), 0, 1),
                mk_land(0, 1, Some(NationId::Major { id: id("usa") }), 1, 0),
                mk_land(1, 0, Some(NationId::Minor { id: id("canada") }), 0, 0),
                mk_land(
                    1,
                    1,
                    Some(NationId::Minor {
                        id: id("philippines"),
                    }),
                    1,
                    0,
                ),
                mk_land(2, 0, Some(NationId::Minor { id: id("belgium") }), 0, 0),
                mk_land(2, 1, Some(NationId::Major { id: id("uk") }), 1, 0),
                mk_land(3, 0, Some(NationId::Major { id: id("germany") }), 0, 1),
                mk_land(3, 1, Some(NationId::Major { id: id("germany") }), 1, 0),
                mk_sea(0, 2, "atlantic"),
                mk_sea(1, 2, "atlantic"),
                mk_sea(2, 2, "north_sea"),
                mk_sea(3, 2, "north_sea"),
            ],
        };

        let mut tracks = BTreeMap::new();
        tracks.insert(
            id::<TechTrackId>("armor"),
            TechTrackDef {
                max_tier: 1,
                tier_costs_ic: vec![100],
                tier_modifiers: vec![TechTierModifiers {
                    attack_bonus_bps: 500,
                    defense_bonus_bps: 500,
                    movement_bonus: 0,
                    range_bonus: 0,
                    sensor_bonus: 0,
                    ic_efficiency_bps: 0,
                }],
            },
        );
        let mut national_affinities = BTreeMap::new();
        national_affinities.insert(id("uk"), BTreeMap::from([(id("armor"), 0u16)]));
        let tech = TechSpec {
            tracks,
            national_affinities,
        };

        let mut ground = BTreeMap::new();
        ground.insert(
            id::<UnitTypeId>("infantry"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 10,
                hard_attack: 5,
                hardness_bps: 1_000,
                defense: 12,
                movement_points: 2,
                sensor_range: 1,
                supply_use: 1,
                fuel_use: 0,
                ic_cost: 10,
                manpower_cost: 100,
                material_costs: BTreeMap::from([(id::<MaterialId>("steel"), 0)]),
                refit_material_costs: BTreeMap::new(),
                tech_track: Some(id("armor")),
            },
        );
        let mut naval = BTreeMap::new();
        naval.insert(
            id::<UnitTypeId>("destroyer"),
            NavalShipTypeDef {
                max_hp: 50,
                surface_attack: 6,
                anti_air: 4,
                asw: 8,
                armor: 2,
                speed_knots: 30,
                range_hexes: 10,
                sensor_range: 2,
                fuel_use: 2,
                ship_class: NavalShipClass::Surface,
                amphibious_capacity: 0,
                ic_cost: 20,
                manpower_cost: 50,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        );
        let mut air = BTreeMap::new();
        air.insert(
            id::<UnitTypeId>("fighter"),
            AirWingTypeDef {
                max_strength: 100,
                air_attack: 12,
                ground_attack: 2,
                naval_attack: 2,
                strategic_bombing: 0,
                defense: 10,
                range_hexes: 6,
                sensor_range: 2,
                fuel_use: 3,
                ic_cost: 15,
                manpower_cost: 20,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        );
        let unit_types = UnitTypesSpec { ground, naval, air };

        let mut command_nodes = BTreeMap::new();
        for (mp, nhc, th) in [
            ("uk", "uk_nhc", "uk_west"),
            ("usa", "usa_nhc", "usa_pac"),
            ("germany", "ger_nhc", "ger_west"),
        ] {
            command_nodes.insert(
                id::<CommandNodeId>(nhc),
                CommandNodeDef {
                    major_power_id: id(mp),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            );
            command_nodes.insert(
                id::<CommandNodeId>(th),
                CommandNodeDef {
                    major_power_id: id(mp),
                    parent: Some(id(nhc)),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            );
        }
        // Pre-war intra-power basing: USA FieldHq on its own pre-aligned minor (philippines) hex (1, 1)!
        command_nodes.insert(
            id::<CommandNodeId>("usa_hq"),
            CommandNodeDef {
                major_power_id: id("usa"),
                parent: Some(id("usa_pac")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(1, 1),
                },
            },
        );

        let oob = OobSpec {
            command_nodes,
            ground_units: BTreeMap::from([(
                id::<UnitId>("uk_1st"),
                GroundUnitPlacement {
                    unit_type_id: id("infantry"),
                    owner_nation: NationId::Major { id: id("uk") },
                    command_node_id: id("uk_west"),
                    hex: HexCoord::new(0, 0),
                    strength_bps: 10_000,
                    experience_bps: 1_000,
                },
            )]),
            port_ships: BTreeMap::from([(
                id::<ShipId>("hms_hood"),
                PortShipPlacement {
                    unit_type_id: id("destroyer"),
                    owner_nation: NationId::Major { id: id("uk") },
                    command_node_id: id("uk_west"),
                    port_hex: HexCoord::new(2, 1),
                    hp_bps: 10_000,
                },
            )]),
            task_forces: BTreeMap::from([(
                id::<TaskForceId>("tf_home"),
                TaskForcePlacement {
                    owner_nation: NationId::Major { id: id("uk") },
                    command_node_id: id("uk_west"),
                    sea_hex: HexCoord::new(0, 2),
                    ships: BTreeMap::from([(
                        id::<ShipId>("hms_ark"),
                        NavalShipPlacement {
                            unit_type_id: id("destroyer"),
                            hp_bps: 10_000,
                        },
                    )]),
                },
            )]),
            air_wings: BTreeMap::from([(
                id::<AirWingId>("raf_1"),
                AirWingPlacement {
                    unit_type_id: id("fighter"),
                    owner_nation: NationId::Major { id: id("uk") },
                    command_node_id: id("uk_west"),
                    airfield_hex: HexCoord::new(0, 0),
                    strength_bps: 10_000,
                },
            )]),
            fixed_attachments: vec![
                FixedAttachmentPlacement {
                    id: id::<AttachmentId>("att_b"),
                    owner_power: id("uk"),
                    hex: HexCoord::new(2, 1),
                    fort_bonus: 1,
                    aa_rating: 2,
                    coastal_battery: 3,
                },
                FixedAttachmentPlacement {
                    id: id::<AttachmentId>("att_a"),
                    owner_power: id("uk"),
                    hex: HexCoord::new(0, 0),
                    fort_bonus: 1,
                    aa_rating: 0,
                    coastal_battery: 0,
                },
            ],
            minor_mobilization_forces: BTreeMap::from([
                (id::<MinorNationId>("belgium"), Vec::new()),
                (
                    id::<MinorNationId>("vichy"),
                    vec![
                        MobilizationUnitDef {
                            unit_type_id: id("infantry"),
                            hex: HexCoord::new(3, 1),
                        },
                        MobilizationUnitDef {
                            unit_type_id: id("destroyer"),
                            hex: HexCoord::new(3, 1),
                        },
                    ],
                ),
            ]),
        };

        let mut initial_stockpiles = BTreeMap::new();
        for mp in ["uk", "usa", "germany"] {
            initial_stockpiles.insert(
                id::<MajorPowerId>(mp),
                NationEconomyInit {
                    materials: BTreeMap::from([(id::<MaterialId>("steel"), 0)]),
                    fuel: 100,
                    manpower: 1_000,
                },
            );
        }
        let economy = RawEconomySpec {
            initial_stockpiles,
            factory_rules: FactoryRules {
                ic_per_military_factory: 5,
                input_recipe: BTreeMap::new(),
                conversion_ic_cost: 10,
                min_mobilization_bps_for_conversion: 5_000,
                new_military_factory_ic_cost: 20,
                mine_build_ic_cost: 15,
                infra_repair_ic_cost: 5,
            },
            deposits: vec![DepositPlacement {
                coord: HexCoord::new(0, 0),
                yield_per_turn: BTreeMap::from([(id::<MaterialId>("steel"), 10)]),
                fuel_yield: 5,
                starts_developed: true,
            }],
            convoy_routes: BTreeMap::from([(
                id::<ConvoyRouteId>("lend_lease"),
                ConvoyRouteDef {
                    sender: id("usa"),
                    receiver: id("uk"),
                    origin_port: HexCoord::new(0, 1),
                    dest_port: HexCoord::new(2, 1),
                    sea_zone_path: vec![id("atlantic"), id("north_sea")],
                    materials: BTreeMap::new(),
                    fuel: 10,
                },
            )]),
        };

        let events = EventsSpec {
            events: BTreeMap::from([(
                id::<EventId>("ev_test"),
                DeclarativeEventDef {
                    one_shot: true,
                    condition: ConditionExpr::DateAtLeast {
                        year: 1940,
                        month: 5,
                        day: 10,
                    },
                    decision_prompt: Some(DecisionSpec {
                        target_major_power: id("uk"),
                        prompt_key: "prompt.test".to_owned(),
                        default_option_id: id::<DecisionOptionId>("opt_a"),
                        options: BTreeMap::from([(
                            id::<DecisionOptionId>("opt_a"),
                            DecisionOptionDef {
                                label_key: "label.a".to_owned(),
                                effects: vec![
                                    EventEffect::TransferHexes {
                                        hexes: vec![HexCoord::new(2, 1), HexCoord::new(0, 0)],
                                        new_owner: NationId::Major { id: id("uk") },
                                    },
                                    EventEffect::GrantResources {
                                        major_power: id("uk"),
                                        materials: BTreeMap::from([(id::<MaterialId>("steel"), 0)]),
                                        fuel: 0,
                                        manpower: 0,
                                    },
                                ],
                            },
                        )]),
                    }),
                    effects: vec![EventEffect::AlignMinor {
                        minor_nation: id("belgium"),
                        controlling_major_power: id("uk"),
                    }],
                },
            )]),
        };

        let roles = RolesSpec {
            staff_cycle: vec![
                StaffStageDef {
                    stage_id: id::<StageId>("report"),
                    phase: StaffStagePhase::Report,
                    roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
                },
                StaffStageDef {
                    stage_id: id::<StageId>("strat"),
                    phase: StaffStagePhase::Strategic,
                    roles: BTreeSet::from([
                        RoleArchetype::CivilianLeadership,
                        RoleArchetype::HighCommand,
                    ]),
                },
                StaffStageDef {
                    stage_id: id::<StageId>("ops"),
                    phase: StaffStagePhase::Operational,
                    roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
                },
            ],
            power_roles: BTreeMap::from([
                (
                    id("uk"),
                    BTreeMap::from([(
                        id::<RoleId>("west_cmd"),
                        RoleBindingDef {
                            archetype: RoleArchetype::TheaterBranchCommander,
                            command_node_id: id("uk_west"),
                        },
                    )]),
                ),
                (
                    id("usa"),
                    BTreeMap::from([(
                        id::<RoleId>("pac_cmd"),
                        RoleBindingDef {
                            archetype: RoleArchetype::TheaterBranchCommander,
                            command_node_id: id("usa_pac"),
                        },
                    )]),
                ),
                (
                    id("germany"),
                    BTreeMap::from([
                        (
                            id::<RoleId>("okw"),
                            RoleBindingDef {
                                archetype: RoleArchetype::HighCommand,
                                command_node_id: id("ger_nhc"),
                            },
                        ),
                        (
                            id::<RoleId>("west_cmd"),
                            RoleBindingDef {
                                archetype: RoleArchetype::TheaterBranchCommander,
                                command_node_id: id("ger_west"),
                            },
                        ),
                    ]),
                ),
            ]),
        };

        (
            RawDomainData {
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
                assets: None,
            },
            source,
        )
    }

    #[test]
    fn base_scenario_validates_and_normalizes_canonically() {
        let (raw, mut source) = base_raw();
        let (bundle, assets, warnings) = validate_and_normalize(raw, &mut source).unwrap();
        assert!(assets.is_none());
        assert!(warnings.is_empty());

        // REV-088: bps == 0 alignment normalized to None.
        assert_eq!(
            bundle
                .factions
                .minor_nations
                .get("belgium")
                .unwrap()
                .initial_alignment,
            None
        );
        // REV-034: zero affinities & empty per-power map stripped.
        assert!(bundle.tech.national_affinities.is_empty());
        // REV-034: zero materials stripped.
        assert!(
            bundle
                .unit_types
                .ground
                .get("infantry")
                .unwrap()
                .material_costs
                .is_empty()
        );
        assert!(
            bundle
                .economy
                .initial_stockpiles
                .get("uk")
                .unwrap()
                .materials
                .is_empty()
        );
        // REV-034: fixed_attachments sorted by id.
        assert_eq!(bundle.oob.fixed_attachments[0].id, id("att_a"));
        assert_eq!(bundle.oob.fixed_attachments[1].id, id("att_b"));
        // REV-034: empty minor_mobilization_forces Vec stripped & remaining sorted by (y, x, unit_type_id).
        assert!(!bundle.oob.minor_mobilization_forces.contains_key("belgium"));
        let vichy_units = bundle.oob.minor_mobilization_forces.get("vichy").unwrap();
        assert_eq!(vichy_units[0].unit_type_id, id("destroyer"));
        assert_eq!(vichy_units[1].unit_type_id, id("infantry"));
        // REV-034: DecisionOptionDef::effects TransferHexes sorted & GrantResources zero-stripped.
        let opt_effects = &bundle
            .events
            .events
            .get("ev_test")
            .unwrap()
            .decision_prompt
            .as_ref()
            .unwrap()
            .options
            .get("opt_a")
            .unwrap()
            .effects;
        match &opt_effects[0] {
            EventEffect::TransferHexes { hexes, .. } => {
                assert_eq!(hexes, &vec![HexCoord::new(0, 0), HexCoord::new(2, 1)]);
            }
            _ => panic!("expected TransferHexes"),
        }
        match &opt_effects[1] {
            EventEffect::GrantResources { materials, .. } => {
                assert!(materials.is_empty());
            }
            _ => panic!("expected GrantResources"),
        }
    }

    #[test]
    fn calendar_and_string_hygiene_reject_invalid_inputs() {
        // 1900 is NOT a Gregorian leap year.
        let (mut raw, mut source) = base_raw();
        raw.manifest.calendar.start_year = 1900;
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // 2000 IS a Gregorian leap year.
        let (mut raw, mut source) = base_raw();
        raw.manifest.calendar.start_year = 2000;
        assert!(validate_and_normalize(raw, &mut source).is_ok());

        // ANSI escape in display_name rejected.
        let (mut raw, mut source) = base_raw();
        raw.manifest.display_name = "Bad\x1b[31mName".to_owned();
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // REV-080: city_name: Some("") rejected.
        let (mut raw, mut source) = base_raw();
        raw.map.hex_overrides[0].city_name = Some(String::new());
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // REV-080: empty SetDecisionFlag rejected.
        let (mut raw, mut source) = base_raw();
        raw.events
            .events
            .get_mut("ev_test")
            .unwrap()
            .effects
            .push(EventEffect::SetDecisionFlag {
                flag: "   ".to_owned(),
                value: true,
            });
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );
    }

    #[test]
    fn map_sparse_normalization_and_rev051_rev073_checks() {
        // Ocean-default map with land override having sea_zone_id: Some(_) rejected (`REV-051`).
        let (mut raw, mut source) = base_raw();
        raw.map.default_terrain = TerrainType::Ocean;
        raw.map.default_sea_zone_id = Some(id("atlantic"));
        for ov in &mut raw.map.hex_overrides {
            if ov.terrain.is_none() {
                ov.terrain = Some(TerrainType::Plains);
            }
        }
        raw.map.hex_overrides[0].sea_zone_id = Some(id("atlantic"));
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // Simultaneous river + strait on same edge rejected (`REV-073`).
        let (mut raw, mut source) = base_raw();
        raw.map.hex_overrides[0].river_edges.insert(HexDir::S);
        raw.map.hex_overrides[0].strait_edges.insert(HexDir::S);
        raw.map.hex_overrides[1].river_edges.insert(HexDir::N);
        raw.map.hex_overrides[1].strait_edges.insert(HexDir::N);
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );
    }

    #[test]
    fn condition_depth_8_passes_and_depth_9_fails() {
        fn nest(n: usize) -> ConditionExpr {
            let mut c = ConditionExpr::TurnAtLeast { turn: 1 };
            for _ in 0..n {
                c = ConditionExpr::Not {
                    condition: Box::new(c),
                };
            }
            c
        }

        // 7 wrappers + leaf = depth 8 -> OK.
        let (mut raw, mut source) = base_raw();
        raw.events.events.get_mut("ev_test").unwrap().condition = nest(7);
        assert!(validate_and_normalize(raw, &mut source).is_ok());

        // 8 wrappers + leaf = depth 9 -> FAIL.
        let (mut raw, mut source) = base_raw();
        raw.events.events.get_mut("ev_test").unwrap().condition = nest(8);
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );
    }

    #[test]
    fn assets_png_ihdr_unknown_key_non_reflection_and_stray_files() {
        let (mut raw, _) = base_raw();
        raw.paths.assets = Some("assets.json".to_owned());
        raw.manifest.files.assets = Some("assets.json".to_owned());

        let mut files = BTreeMap::new();
        for p in [
            "scenario.json",
            "map.json",
            "weather.json",
            "factions.json",
            "unit_types.json",
            "oob.json",
            "economy.json",
            "tech.json",
            "events.json",
            "roles.json",
            "assets.json",
            "README.md",
        ] {
            files.insert(p.to_owned(), Vec::new());
        }
        files.insert(
            "art/sprites.png".to_owned(),
            make_png(64, 64, 8, 6, 0, 0, 0),
        );
        let mut source = PackSource::from_verified_files(files);

        let canary = "sk_live_canary_key_123";
        raw.assets = Some(AssetManifest {
            asset_manifest_version: AssetVersion { major: 1, minor: 0 },
            atlases: BTreeMap::from([(
                "main".to_owned(),
                AtlasDef {
                    path: "art/sprites.png".to_owned(),
                    width: 64,
                    height: 64,
                },
            )]),
            terrain_overrides: BTreeMap::from([
                (
                    "plains".to_owned(),
                    SpriteRef {
                        atlas: "main".to_owned(),
                        x: 0,
                        y: 0,
                        w: 32,
                        h: 32,
                    },
                ),
                (
                    canary.to_owned(),
                    SpriteRef {
                        atlas: "main".to_owned(),
                        x: 32,
                        y: 0,
                        w: 32,
                        h: 32,
                    },
                ),
            ]),
            unit_overrides: BTreeMap::new(),
            stamp_overrides: BTreeMap::from([(
                "field_hq".to_owned(),
                SpriteRef {
                    atlas: "main".to_owned(),
                    x: 0,
                    y: 32,
                    w: 32,
                    h: 32,
                },
            )]),
        });

        let (_, assets, warnings) = validate_and_normalize(raw, &mut source).unwrap();
        let assets = assets.unwrap();
        assert!(assets.png_blobs.contains_key("art/sprites.png"));
        assert!(!assets.manifest.terrain_overrides.contains_key(canary));
        assert!(assets.manifest.terrain_overrides.contains_key("plains"));
        assert!(assets.manifest.stamp_overrides.contains_key("field_hq"));
        assert_eq!(
            warnings,
            vec![ScenarioWarning::UnknownSpriteKey {
                section: AssetOverrideSection::TerrainOverrides,
                index: 1,
            }]
        );
        let warning_json = serde_json::to_string(&warnings).unwrap();
        assert!(!warning_json.contains(canary));

        // Stray file rejected (`REV-087`).
        let (raw2, mut source2) = base_raw();
        let mut files2: BTreeMap<String, Vec<u8>> = source2
            .all_file_paths()
            .iter()
            .map(|p| (p.clone(), Vec::new()))
            .collect();
        files2.insert("unreferenced.txt".to_owned(), Vec::new());
        source2 = PackSource::from_verified_files(files2);
        let err = validate_and_normalize(raw2, &mut source2).unwrap_err();
        assert_eq!(err.code, ErrorCode::StrayFile);
        assert_eq!(err.file.as_deref(), Some("unreferenced.txt"));

        // Asset major != 1 -> VersionMismatch.
        let (mut raw3, mut source3) = base_raw();
        raw3.paths.assets = Some("assets.json".to_owned());
        raw3.assets = Some(AssetManifest {
            asset_manifest_version: AssetVersion { major: 2, minor: 0 },
            atlases: BTreeMap::new(),
            terrain_overrides: BTreeMap::new(),
            unit_overrides: BTreeMap::new(),
            stamp_overrides: BTreeMap::new(),
        });
        assert_eq!(
            validate_and_normalize(raw3, &mut source3).unwrap_err().code,
            ErrorCode::VersionMismatch
        );

        // Fail-closed: unknown override key with out-of-bounds SpriteRef -> InvalidAsset.
        let (mut raw4, _) = base_raw();
        raw4.paths.assets = Some("assets.json".to_owned());
        let mut files4 = base_source(&raw4.paths)
            .all_file_paths()
            .iter()
            .map(|p| (p.clone(), Vec::new()))
            .collect::<BTreeMap<_, _>>();
        files4.insert("a.png".to_owned(), make_png(32, 32, 8, 6, 0, 0, 0));
        let mut source4 = PackSource::from_verified_files(files4);
        raw4.assets = Some(AssetManifest {
            asset_manifest_version: AssetVersion { major: 1, minor: 0 },
            atlases: BTreeMap::from([(
                "main".to_owned(),
                AtlasDef {
                    path: "a.png".to_owned(),
                    width: 32,
                    height: 32,
                },
            )]),
            terrain_overrides: BTreeMap::from([(
                "unknown_key".to_owned(),
                SpriteRef {
                    atlas: "main".to_owned(),
                    x: 16,
                    y: 0,
                    w: 17,
                    h: 16,
                },
            )]),
            unit_overrides: BTreeMap::new(),
            stamp_overrides: BTreeMap::new(),
        });
        assert_eq!(
            validate_and_normalize(raw4, &mut source4).unwrap_err().code,
            ErrorCode::InvalidAsset
        );

        // Truncated < 33-byte PNG and bad IHDR bit depth rejected.
        let (mut raw5, _) = base_raw();
        raw5.paths.assets = Some("assets.json".to_owned());
        let mut files5 = base_source(&raw5.paths)
            .all_file_paths()
            .iter()
            .map(|p| (p.clone(), Vec::new()))
            .collect::<BTreeMap<_, _>>();
        files5.insert("short.png".to_owned(), vec![0x89, b'P', b'N', b'G']);
        let mut source5 = PackSource::from_verified_files(files5);
        raw5.assets = Some(AssetManifest {
            asset_manifest_version: AssetVersion { major: 1, minor: 0 },
            atlases: BTreeMap::from([(
                "main".to_owned(),
                AtlasDef {
                    path: "short.png".to_owned(),
                    width: 32,
                    height: 32,
                },
            )]),
            terrain_overrides: BTreeMap::new(),
            unit_overrides: BTreeMap::new(),
            stamp_overrides: BTreeMap::new(),
        });
        assert_eq!(
            validate_and_normalize(raw5, &mut source5).unwrap_err().code,
            ErrorCode::InvalidAsset
        );

        // Bare ".png" and "assets/.png" empty-stem atlas paths rejected (`ADVISORY-6`).
        assert!(!has_png_extension(".png"));
        assert!(!has_png_extension("assets/.png"));
        assert!(!has_png_extension("assets/.PNG"));
        assert!(!has_png_extension("assets/ui.svg"));
        assert!(has_png_extension("sprites.png"));
        assert!(has_png_extension("assets/my.sprites.PNG"));

        for bad_path in [".png", "assets/.png"] {
            let (mut raw_stem, _) = base_raw();
            raw_stem.paths.assets = Some("assets.json".to_owned());
            let mut files_stem = base_source(&raw_stem.paths)
                .all_file_paths()
                .iter()
                .map(|p| (p.clone(), Vec::new()))
                .collect::<BTreeMap<_, _>>();
            files_stem.insert(bad_path.to_owned(), make_png(32, 32, 8, 6, 0, 0, 0));
            let mut source_stem = PackSource::from_verified_files(files_stem);
            raw_stem.assets = Some(AssetManifest {
                asset_manifest_version: AssetVersion { major: 1, minor: 0 },
                atlases: BTreeMap::from([(
                    "main".to_owned(),
                    AtlasDef {
                        path: bad_path.to_owned(),
                        width: 32,
                        height: 32,
                    },
                )]),
                terrain_overrides: BTreeMap::new(),
                unit_overrides: BTreeMap::new(),
                stamp_overrides: BTreeMap::new(),
            });
            assert_eq!(
                validate_and_normalize(raw_stem, &mut source_stem)
                    .unwrap_err()
                    .code,
                ErrorCode::InvalidAsset
            );
        }
    }

    #[test]
    fn factions_oob_basing_convoys_events_and_roles_edge_cases() {
        // Unused Neutral side rejected (`REV-049`).
        let (mut raw, mut source) = base_raw();
        raw.factions
            .sides
            .insert(id::<SideId>("unused_neutral"), SideDef::Neutral);
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // Aligned minor with initial_alignment rejected (`REV-070`).
        let (mut raw, mut source) = base_raw();
        raw.factions
            .minor_nations
            .get_mut("canada")
            .unwrap()
            .initial_alignment = Some(InitialAlignment {
            side: PlayableSide::Allies,
            bps: 5_000,
        });
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // Cross-power basing rejected when one power is non-belligerent (`REV-032`/`REV-070`).
        let (mut raw, mut source) = base_raw();
        raw.oob.ground_units.get_mut("uk_1st").unwrap().hex = HexCoord::new(0, 1); // USA (belligerent=false)
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // Cross-power basing ALLOWED when both same-side powers are belligerent.
        let (mut raw, mut source) = base_raw();
        raw.factions
            .major_powers
            .get_mut("usa")
            .unwrap()
            .initial_belligerent = true;
        raw.factions
            .minor_nations
            .get_mut("philippines")
            .unwrap()
            .initial_belligerent = true;
        raw.oob.ground_units.get_mut("uk_1st").unwrap().hex = HexCoord::new(0, 1);
        assert!(validate_and_normalize(raw, &mut source).is_ok());

        // Opposing-side TaskForce overlap on same sea hex rejected (`REV-096`).
        let (mut raw, mut source) = base_raw();
        raw.oob.task_forces.insert(
            id::<TaskForceId>("tf_axis"),
            TaskForcePlacement {
                owner_nation: NationId::Major { id: id("germany") },
                command_node_id: id("ger_west"),
                sea_hex: HexCoord::new(0, 2),
                ships: BTreeMap::from([(
                    id::<ShipId>("kms_bismarck"),
                    NavalShipPlacement {
                        unit_type_id: id("destroyer"),
                        hp_bps: 10_000,
                    },
                )]),
            },
        );
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // Convoy origin_port == dest_port rejected (`REV-070`).
        let (mut raw, mut source) = base_raw();
        raw.economy
            .convoy_routes
            .get_mut("lend_lease")
            .unwrap()
            .dest_port = HexCoord::new(0, 1);
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // AlignMinor on spawnable_midgame minor rejected (`REV-070`).
        let (mut raw, mut source) = base_raw();
        raw.events.events.get_mut("ev_test").unwrap().effects = vec![EventEffect::AlignMinor {
            minor_nation: id("vichy"),
            controlling_major_power: id("germany"),
        }];
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // Naval SpawnUnit on non-port land hex rejected (`REV-049`).
        let (mut raw, mut source) = base_raw();
        raw.events.events.get_mut("ev_test").unwrap().effects = vec![EventEffect::SpawnUnit {
            unit: MobilizationUnitDef {
                unit_type_id: id("destroyer"),
                hex: HexCoord::new(0, 0),
            },
            owner_nation: NationId::Major { id: id("uk") },
            command_node_id: Some(id("uk_west")),
        }];
        assert_eq!(
            validate_and_normalize(raw, &mut source).unwrap_err().code,
            ErrorCode::ValidationFailed
        );

        // staff_cycle > MAX_STAFF_STAGES rejected (`REV-092`).
        let (mut raw, mut source) = base_raw();
        raw.roles.staff_cycle = (0..=MAX_STAFF_STAGES)
            .map(|i| StaffStageDef {
                stage_id: StageId::try_from(format!("stage_{i}")).unwrap(),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([RoleArchetype::HighCommand]),
            })
            .collect();
        let err = validate_and_normalize(raw, &mut source).unwrap_err();
        assert_eq!(err.code, ErrorCode::ValidationFailed);
        assert_eq!(err.message, "staff_cycle length exceeds MAX_STAFF_STAGES");
    }
}

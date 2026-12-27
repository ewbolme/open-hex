//! Immutable `Arc`-shared [`StaticScenario`] substrate, compact `16x16` static chunk index,
//! `hex_distance`, pure-integer supercover line traversal, and `FowView`-safe spatial/tech
//! kernels (`CINV-1`, `CINV-2`, `CINV-8`, `RSK-048`, `RSK-051`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use scenario_schema::{
    CanonicalHexOverride, ConvoyRouteDef, ConvoyRouteId, DepositDef, ErrorCode, EventsSpec,
    FactoryRules, HexCoord, HexDir, HexId, MajorPowerDef, MajorPowerId, MapBundle, MinorNationDef,
    MinorNationId, MobilizationUnitDef, NationEconomyInit, NationId, OobSpec, RoleBindingDef,
    RoleId, ScenarioBundle, ScenarioBundleHash, ScenarioMeta, SeaZoneDef, SeaZoneId, SideDef,
    SideId, StaffStageDef, TechSpec, TechTierModifiers, TechTrackId, UnitTypeId, UnitTypesSpec,
    WeatherSpec, WeatherZoneId, odd_q_neighbors,
};

use crate::error::{SimError, SimErrorCode};
use crate::types::{
    ChunkId, EffectiveAirStats, EffectiveGroundStats, EffectiveNavalStats, NationSlot, SeaZoneSlot,
    StaticHex, WeatherZoneSlot, hex_dir_bit,
};
use crate::{BPS_SCALE, CHUNK_SIZE};

/// Read-only borrowed view of a single `16x16` chunk's immutable map metadata (`CINV-8`).
#[derive(Debug, Clone, Copy)]
pub struct StaticChunkRef<'a> {
    /// Weather zones intersecting this chunk.
    pub weather_zones: &'a BTreeSet<WeatherZoneId>,
    /// Sea zones intersecting this chunk.
    pub sea_zones: &'a BTreeSet<SeaZoneId>,
    /// Convoy routes whose ports or sea zones intersect this chunk.
    pub convoy_routes: &'a BTreeSet<ConvoyRouteId>,
}

/// Per-`16x16`-chunk immutable map metadata used by `query_viewport_chunks`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct StaticChunkData {
    pub(crate) weather_zones: BTreeSet<WeatherZoneId>,
    pub(crate) sea_zones: BTreeSet<SeaZoneId>,
    pub(crate) convoy_routes: BTreeSet<ConvoyRouteId>,
}

/// Compact sparse Turn-0 dynamic hex override entry retained inside crate-private setup seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InitialHexDynamicOverride {
    pub(crate) hex_id: HexId,
    pub(crate) owner: Option<NationSlot>,
    pub(crate) civilian_factories: u16,
    pub(crate) military_factories: u16,
}

/// Crate-private compact Turn-0 seeding bundle (zero public accessors to protect `CINV-2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InitialTurnSetup {
    pub(crate) hex_overrides: Vec<InitialHexDynamicOverride>,
    pub(crate) oob: OobSpec,
    pub(crate) initial_power_roles: BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>,
    pub(crate) initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>,
    pub(crate) initial_next_entity_seq: u64,
}

/// Computes the exact hex grid distance between two flat-top `odd-q` hex coordinates (`y = 0` North)
/// using pure `i32` axial/cube arithmetic.
pub fn hex_distance(a: HexCoord, b: HexCoord) -> u32 {
    let q_a = i32::from(a.x);
    let r_a = i32::from(a.y) - (q_a >> 1);
    let s_a = -q_a - r_a;

    let q_b = i32::from(b.x);
    let r_b = i32::from(b.y) - (q_b >> 1);
    let s_b = -q_b - r_b;

    let delta_q = (q_a - q_b).unsigned_abs();
    let delta_r = (r_a - r_b).unsigned_abs();
    let delta_s = (s_a - s_b).unsigned_abs();

    delta_q.max(delta_r).max(delta_s)
}

/// Maps an in-bounds [`HexCoord`] to its row-major `16x16` chunk array index.
pub(crate) fn chunk_index_for_coord(coord: HexCoord, chunk_cols: u16) -> usize {
    let chunk_x = usize::from(coord.x / CHUNK_SIZE);
    let chunk_y = usize::from(coord.y / CHUNK_SIZE);
    chunk_y * usize::from(chunk_cols) + chunk_x
}

/// Computes all `16x16` chunk indices touched by pure-integer `i64` hex-space supercover line
/// traversal from `origin` to `target` (symmetric, zero floating point, single-chunk base case).
pub(crate) fn supercover_chunk_indices(
    origin: HexCoord,
    target: HexCoord,
    chunk_cols: u16,
) -> BTreeSet<usize> {
    let mut visited_chunks = BTreeSet::new();
    let record = |chunks: &mut BTreeSet<usize>, column: i64, row: i64| {
        if let (Ok(column_u16), Ok(row_u16)) = (u16::try_from(column), u16::try_from(row)) {
            chunks.insert(chunk_index_for_coord(
                HexCoord::new(column_u16, row_u16),
                chunk_cols,
            ));
        }
    };

    if origin == target {
        visited_chunks.insert(chunk_index_for_coord(origin, chunk_cols));
        return visited_chunks;
    }

    let x_start = i64::from(origin.x);
    let y_start = i64::from(origin.y);
    let x_end = i64::from(target.x);
    let y_end = i64::from(target.y);

    let delta_x = (x_end - x_start).abs();
    let delta_y = (y_end - y_start).abs();
    let step_x = (x_end - x_start).signum();
    let step_y = (y_end - y_start).signum();

    let mut current_x = x_start;
    let mut current_y = y_start;
    let mut index_x: i64 = 0;
    let mut index_y: i64 = 0;

    record(&mut visited_chunks, current_x, current_y);

    while index_x < delta_x || index_y < delta_y {
        if delta_x == 0 {
            current_y += step_y;
            index_y += 1;
            record(&mut visited_chunks, current_x, current_y);
        } else if delta_y == 0 {
            current_x += step_x;
            index_x += 1;
            record(&mut visited_chunks, current_x, current_y);
        } else {
            let next_vertical = (2 * index_x + 1) * delta_y;
            let next_horizontal = (2 * index_y + 1) * delta_x;
            match next_vertical.cmp(&next_horizontal) {
                std::cmp::Ordering::Less => {
                    current_x += step_x;
                    index_x += 1;
                    record(&mut visited_chunks, current_x, current_y);
                }
                std::cmp::Ordering::Greater => {
                    current_y += step_y;
                    index_y += 1;
                    record(&mut visited_chunks, current_x, current_y);
                }
                std::cmp::Ordering::Equal => {
                    // Exact corner crossing: supercover includes both orthogonal neighbor cells.
                    record(&mut visited_chunks, current_x + step_x, current_y);
                    record(&mut visited_chunks, current_x, current_y + step_y);
                    current_x += step_x;
                    current_y += step_y;
                    index_x += 1;
                    index_y += 1;
                    record(&mut visited_chunks, current_x, current_y);
                }
            }
        }
    }

    visited_chunks
}

/// Zero-initialized `TechTierModifiers` used at tier `0` or when a unit has no tech track.
const fn zero_tech_modifiers() -> TechTierModifiers {
    TechTierModifiers {
        attack_bonus_bps: 0,
        defense_bonus_bps: 0,
        movement_bonus: 0,
        range_bonus: 0,
        sensor_bonus: 0,
        ic_efficiency_bps: 0,
    }
}

/// Applies saturating `i128` basis-point scaling clamped to `0..=u16::MAX` for tech stat kernels.
fn scale_stat_u16(base: u16, bonus_bps: i32) -> u16 {
    let numerator = i128::from(base) * (i128::from(BPS_SCALE) + i128::from(bonus_bps));
    let scaled = numerator / i128::from(BPS_SCALE);
    let clamped = scaled.clamp(0, i128::from(u16::MAX));
    u16::try_from(clamped).unwrap_or(0)
}

/// Applies an additive signed `i8` bonus to a `u8` stat, clamping to `min_value..=u8::MAX`.
fn add_clamped_u8(base: u8, bonus: i8, min_value: u8) -> u8 {
    let summed = i16::from(base) + i16::from(bonus);
    let clamped = summed.clamp(i16::from(min_value), i16::from(u8::MAX));
    u8::try_from(clamped).unwrap_or(min_value)
}

/// Applies an additive signed `i16` bonus to a `u16` stat, clamping to `min_value..=u16::MAX`.
fn add_clamped_u16(base: u16, bonus: i16, min_value: u16) -> u16 {
    let summed = i32::from(base) + i32::from(bonus);
    let clamped = summed.clamp(i32::from(min_value), i32::from(u16::MAX));
    u16::try_from(clamped).unwrap_or(min_value)
}

/// Scans all Turn-0 OOB entity identifiers for `dyn_{u,s,tf,aw}_<u64>` suffixes to compute the
/// initial monotonic `next_entity_seq` strictly above any observed suffix (`design.md` §2.4.1).
fn compute_initial_next_entity_seq(oob: &OobSpec) -> Result<u64, SimError> {
    let mut max_observed: Option<u64> = None;
    let mut record_id = |slug: &str, prefix: &str| {
        if let Some(parsed) = slug
            .strip_prefix(prefix)
            .and_then(|suffix| suffix.parse::<u64>().ok())
        {
            max_observed = Some(max_observed.map_or(parsed, |current| current.max(parsed)));
        }
    };

    for unit_id in oob.ground_units.keys() {
        record_id(unit_id.as_str(), "dyn_u_");
    }
    for ship_id in oob.port_ships.keys() {
        record_id(ship_id.as_str(), "dyn_s_");
    }
    for (task_force_id, task_force) in &oob.task_forces {
        record_id(task_force_id.as_str(), "dyn_tf_");
        for ship_id in task_force.ships.keys() {
            record_id(ship_id.as_str(), "dyn_s_");
        }
    }
    for air_wing_id in oob.air_wings.keys() {
        record_id(air_wing_id.as_str(), "dyn_aw_");
    }

    match max_observed {
        None => Ok(1),
        Some(highest) => highest.checked_add(1).ok_or_else(|| {
            SimError::new(
                SimErrorCode::IntegerOverflow,
                "Turn-0 dynamic entity ID sequence suffix reached u64::MAX",
            )
        }),
    }
}

/// Canonical sorted interning tables and lookup indices built during [`StaticScenario::from_bundle`].
struct InternTables {
    nation_table: Vec<NationId>,
    weather_zone_table: Vec<WeatherZoneId>,
    sea_zone_table: Vec<SeaZoneId>,
    nation_to_slot: BTreeMap<NationId, NationSlot>,
    weather_to_slot: BTreeMap<WeatherZoneId, WeatherZoneSlot>,
    sea_to_slot: BTreeMap<SeaZoneId, SeaZoneSlot>,
}

/// Dense static hex arena, city names, Turn-0 overrides, and per-chunk static metadata.
struct ExpandedHexArena {
    static_hexes: Vec<StaticHex>,
    city_names: BTreeMap<HexId, String>,
    initial_hex_overrides: Vec<InitialHexDynamicOverride>,
    static_chunk_index: Vec<StaticChunkData>,
    sea_zone_chunks: BTreeMap<SeaZoneId, BTreeSet<usize>>,
}

/// Resolved static hex and zone identifiers produced for a single map cell during arena expansion.
struct ExpandedHexCell<'a> {
    static_hex: StaticHex,
    weather_zone_id: &'a WeatherZoneId,
    sea_zone_id: Option<&'a SeaZoneId>,
}

/// Encodes a set of hex edge directions into a compact 6-bit direction bitmask.
fn edge_direction_mask(directions: &BTreeSet<HexDir>) -> u8 {
    let mut direction_mask = 0u8;
    for &direction in directions {
        direction_mask |= hex_dir_bit(direction);
    }
    direction_mask
}

/// Builds sorted nation, weather-zone, and sea-zone intern tables enforcing `u16::MAX` ceilings.
fn build_intern_tables(bundle: &ScenarioBundle) -> Result<InternTables, SimError> {
    let mut nation_table: Vec<NationId> = bundle
        .factions
        .major_powers
        .keys()
        .map(|id| NationId::Major { id: id.clone() })
        .chain(
            bundle
                .factions
                .minor_nations
                .keys()
                .map(|id| NationId::Minor { id: id.clone() }),
        )
        .collect();
    nation_table.sort();
    if nation_table.len() > usize::from(u16::MAX) {
        return Err(SimError::new(
            SimErrorCode::OutOfBounds,
            "nation intern table exceeds u16::MAX ceiling",
        ));
    }

    let weather_zone_table: Vec<WeatherZoneId> = bundle.weather.zones.keys().cloned().collect();
    if weather_zone_table.len() > usize::from(u16::MAX) {
        return Err(SimError::new(
            SimErrorCode::OutOfBounds,
            "weather zone intern table exceeds u16::MAX ceiling",
        ));
    }

    let sea_zone_table: Vec<SeaZoneId> = bundle.map.sea_zones.keys().cloned().collect();
    if sea_zone_table.len() > usize::from(u16::MAX) {
        return Err(SimError::new(
            SimErrorCode::OutOfBounds,
            "sea zone intern table exceeds u16::MAX ceiling",
        ));
    }

    let nation_to_slot = nation_table
        .iter()
        .enumerate()
        .map(|(index, nation)| {
            let slot = u16::try_from(index).unwrap_or(u16::MAX);
            (nation.clone(), NationSlot(slot))
        })
        .collect();
    let weather_to_slot = weather_zone_table
        .iter()
        .enumerate()
        .map(|(index, zone)| {
            let slot = u16::try_from(index).unwrap_or(u16::MAX);
            (zone.clone(), WeatherZoneSlot(slot))
        })
        .collect();
    let sea_to_slot = sea_zone_table
        .iter()
        .enumerate()
        .map(|(index, zone)| {
            let slot = u16::try_from(index).unwrap_or(u16::MAX);
            (zone.clone(), SeaZoneSlot(slot))
        })
        .collect();

    Ok(InternTables {
        nation_table,
        weather_zone_table,
        sea_zone_table,
        nation_to_slot,
        weather_to_slot,
        sea_to_slot,
    })
}

/// Resolves a single overridden map cell into its static hex, city name, and Turn-0 dynamic seed.
fn expand_overridden_hex<'a>(
    hex_id: HexId,
    hex_override: &'a CanonicalHexOverride,
    map: &'a MapBundle,
    tables: &InternTables,
    city_names: &mut BTreeMap<HexId, String>,
    initial_hex_overrides: &mut Vec<InitialHexDynamicOverride>,
) -> Result<ExpandedHexCell<'a>, SimError> {
    let terrain = hex_override.terrain.unwrap_or(map.default_terrain);
    let weather_zone_id = hex_override
        .weather_zone_id
        .as_ref()
        .unwrap_or(&map.default_weather_zone);
    let weather_slot = *tables.weather_to_slot.get(weather_zone_id).ok_or_else(|| {
        SimError::new(
            SimErrorCode::InvalidScenario,
            "hex override weather zone missing from intern table",
        )
    })?;
    let (sea_slot, sea_zone_id) = if terrain.is_sea() {
        let resolved_sea_id = hex_override
            .sea_zone_id
            .as_ref()
            .or(map.default_sea_zone_id.as_ref());
        let slot = match resolved_sea_id {
            Some(zone_id) => Some(*tables.sea_to_slot.get(zone_id).ok_or_else(|| {
                SimError::new(
                    SimErrorCode::InvalidScenario,
                    "hex override sea zone missing from intern table",
                )
            })?),
            None => None,
        };
        (slot, resolved_sea_id)
    } else {
        (None, None)
    };

    if let Some(ref city) = hex_override.city_name {
        city_names.insert(hex_id, city.clone());
    }

    let owner_slot = match &hex_override.initial_owner {
        Some(nation) => Some(*tables.nation_to_slot.get(nation).ok_or_else(|| {
            SimError::new(
                SimErrorCode::InvalidScenario,
                "hex initial_owner missing from intern table",
            )
        })?),
        None => None,
    };
    if owner_slot.is_some()
        || hex_override.civilian_factories > 0
        || hex_override.military_factories > 0
    {
        initial_hex_overrides.push(InitialHexDynamicOverride {
            hex_id,
            owner: owner_slot,
            civilian_factories: hex_override.civilian_factories,
            military_factories: hex_override.military_factories,
        });
    }

    Ok(ExpandedHexCell {
        static_hex: StaticHex {
            terrain,
            weather_zone: weather_slot,
            sea_zone: sea_slot,
            victory_points: hex_override.victory_points,
            port_level: hex_override.port_level,
            airfield_level: hex_override.airfield_level,
            depot_level: hex_override.depot_level,
            base_fort_level: hex_override.fort_level,
            rail: hex_override.rail,
            road: hex_override.road,
            river_mask: edge_direction_mask(&hex_override.river_edges),
            strait_mask: edge_direction_mask(&hex_override.strait_edges),
        },
        weather_zone_id,
        sea_zone_id,
    })
}

/// Expands the sparse map overrides into the dense `StaticHex` arena and `16x16` chunk metadata.
fn expand_dense_hex_arena(
    map: &MapBundle,
    tables: &InternTables,
    chunk_cols: u16,
    chunk_rows: u16,
) -> Result<ExpandedHexArena, SimError> {
    let total_chunks = usize::from(chunk_cols) * usize::from(chunk_rows);
    let total_hexes = usize::from(map.width) * usize::from(map.height);

    let default_weather_slot = *tables
        .weather_to_slot
        .get(&map.default_weather_zone)
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::InvalidScenario,
                "default weather zone missing from intern table",
            )
        })?;
    let default_sea_slot = match &map.default_sea_zone_id {
        Some(zone_id) => Some(*tables.sea_to_slot.get(zone_id).ok_or_else(|| {
            SimError::new(
                SimErrorCode::InvalidScenario,
                "default sea zone missing from intern table",
            )
        })?),
        None => None,
    };

    let mut static_hexes = Vec::with_capacity(total_hexes);
    let mut city_names = BTreeMap::new();
    let mut initial_hex_overrides = Vec::new();
    let mut static_chunk_index = vec![StaticChunkData::default(); total_chunks];
    let mut sea_zone_chunks: BTreeMap<SeaZoneId, BTreeSet<usize>> = BTreeMap::new();

    for row in 0..map.height {
        for column in 0..map.width {
            let coord = HexCoord::new(column, row);
            let hex_id = HexId(u32::from(row) * u32::from(map.width) + u32::from(column));
            let chunk_index = chunk_index_for_coord(coord, chunk_cols);

            let cell = if let Some(hex_override) = map.hex_overrides.get(&hex_id) {
                expand_overridden_hex(
                    hex_id,
                    hex_override,
                    map,
                    tables,
                    &mut city_names,
                    &mut initial_hex_overrides,
                )?
            } else {
                let terrain = map.default_terrain;
                let (sea_slot, sea_zone_id) = if terrain.is_sea() {
                    (default_sea_slot, map.default_sea_zone_id.as_ref())
                } else {
                    (None, None)
                };
                ExpandedHexCell {
                    static_hex: StaticHex {
                        terrain,
                        weather_zone: default_weather_slot,
                        sea_zone: sea_slot,
                        victory_points: 0,
                        port_level: 0,
                        airfield_level: 0,
                        depot_level: 0,
                        base_fort_level: 0,
                        rail: false,
                        road: false,
                        river_mask: 0,
                        strait_mask: 0,
                    },
                    weather_zone_id: &map.default_weather_zone,
                    sea_zone_id,
                }
            };

            static_hexes.push(cell.static_hex);
            if let Some(chunk_data) = static_chunk_index.get_mut(chunk_index) {
                chunk_data
                    .weather_zones
                    .insert(cell.weather_zone_id.clone());
                if let Some(zone_id) = cell.sea_zone_id {
                    chunk_data.sea_zones.insert(zone_id.clone());
                    sea_zone_chunks
                        .entry(zone_id.clone())
                        .or_default()
                        .insert(chunk_index);
                }
            }
        }
    }

    Ok(ExpandedHexArena {
        static_hexes,
        city_names,
        initial_hex_overrides,
        static_chunk_index,
        sea_zone_chunks,
    })
}

/// Indexes each convoy route into every static chunk touching its ports or sea-zone path.
fn index_convoy_route_chunks(
    convoy_routes: &BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
    sea_zone_chunks: &BTreeMap<SeaZoneId, BTreeSet<usize>>,
    chunk_cols: u16,
    static_chunk_index: &mut [StaticChunkData],
) {
    for (route_id, route) in convoy_routes {
        let mut route_chunks = BTreeSet::new();
        route_chunks.insert(chunk_index_for_coord(route.origin_port, chunk_cols));
        route_chunks.insert(chunk_index_for_coord(route.dest_port, chunk_cols));
        for sea_zone_id in &route.sea_zone_path {
            if let Some(zone_chunks) = sea_zone_chunks.get(sea_zone_id) {
                route_chunks.extend(zone_chunks.iter().copied());
            }
        }
        for chunk_index in route_chunks {
            if let Some(chunk_data) = static_chunk_index.get_mut(chunk_index) {
                chunk_data.convoy_routes.insert(route_id.clone());
            }
        }
    }
}

/// Immutable `Arc`-shared static scenario substrate and `FowView`-safe pure math kernels (`CINV-1`,
/// `CINV-2`, `CINV-8`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticScenario {
    bundle_hash: ScenarioBundleHash,
    meta: ScenarioMeta,
    map_width: u16,
    map_height: u16,
    chunk_cols: u16,
    chunk_rows: u16,
    sides: BTreeMap<SideId, SideDef>,
    nation_table: Vec<NationId>,
    weather_zone_table: Vec<WeatherZoneId>,
    sea_zone_table: Vec<SeaZoneId>,
    static_hexes: Vec<StaticHex>,
    city_names: BTreeMap<HexId, String>,
    major_power_defs: BTreeMap<MajorPowerId, MajorPowerDef>,
    minor_nation_defs: BTreeMap<MinorNationId, MinorNationDef>,
    sea_zones: BTreeMap<SeaZoneId, SeaZoneDef>,
    weather: WeatherSpec,
    unit_types: UnitTypesSpec,
    economy_rules: FactoryRules,
    deposit_hexes: BTreeMap<HexId, DepositDef>,
    convoy_routes: BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
    tech: TechSpec,
    events: EventsSpec,
    minor_mobilization_forces: BTreeMap<MinorNationId, Vec<MobilizationUnitDef>>,
    staff_cycle: Vec<StaffStageDef>,
    static_chunk_index: Vec<StaticChunkData>,
    initial_turn_setup: InitialTurnSetup,
}

impl StaticScenario {
    /// Validates a canonically normalized [`ScenarioBundle`] and builds an `Arc<StaticScenario>`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::VersionMismatch`], [`SimErrorCode::InvalidScenario`], or
    /// [`SimErrorCode::IntegerOverflow`] if validation or sequence seeding fails.
    pub fn from_bundle(bundle: ScenarioBundle) -> Result<Arc<StaticScenario>, SimError> {
        scenario_schema::validate_canonical_bundle(&bundle).map_err(|schema_error| {
            match schema_error.code {
                ErrorCode::VersionMismatch => SimError::new(
                    SimErrorCode::VersionMismatch,
                    "scenario bundle version header does not match supported constants",
                ),
                _ => SimError::new(
                    SimErrorCode::InvalidScenario,
                    "scenario bundle failed canonical validation",
                ),
            }
        })?;

        let bundle_hash = scenario_schema::compute_bundle_hash(&bundle).map_err(|_| {
            SimError::new(
                SimErrorCode::InvalidScenario,
                "failed to compute canonical scenario bundle hash",
            )
        })?;

        let initial_next_entity_seq = compute_initial_next_entity_seq(&bundle.oob)?;
        let intern_tables = build_intern_tables(&bundle)?;

        let map_width = bundle.map.width;
        let map_height = bundle.map.height;
        let chunk_cols = map_width.div_ceil(CHUNK_SIZE);
        let chunk_rows = map_height.div_ceil(CHUNK_SIZE);
        let mut arena =
            expand_dense_hex_arena(&bundle.map, &intern_tables, chunk_cols, chunk_rows)?;
        index_convoy_route_chunks(
            &bundle.economy.convoy_routes,
            &arena.sea_zone_chunks,
            chunk_cols,
            &mut arena.static_chunk_index,
        );

        let minor_mobilization_forces = bundle.oob.minor_mobilization_forces.clone();
        let initial_turn_setup = InitialTurnSetup {
            hex_overrides: arena.initial_hex_overrides,
            oob: bundle.oob,
            initial_power_roles: bundle.roles.power_roles,
            initial_stockpiles: bundle.economy.initial_stockpiles,
            initial_next_entity_seq,
        };

        Ok(Arc::new(Self {
            bundle_hash,
            meta: bundle.meta,
            map_width,
            map_height,
            chunk_cols,
            chunk_rows,
            sides: bundle.factions.sides,
            nation_table: intern_tables.nation_table,
            weather_zone_table: intern_tables.weather_zone_table,
            sea_zone_table: intern_tables.sea_zone_table,
            static_hexes: arena.static_hexes,
            city_names: arena.city_names,
            major_power_defs: bundle.factions.major_powers,
            minor_nation_defs: bundle.factions.minor_nations,
            sea_zones: bundle.map.sea_zones,
            weather: bundle.weather,
            unit_types: bundle.unit_types,
            economy_rules: bundle.economy.factory_rules,
            deposit_hexes: bundle.economy.deposit_hexes,
            convoy_routes: bundle.economy.convoy_routes,
            tech: bundle.tech,
            events: bundle.events,
            minor_mobilization_forces,
            staff_cycle: bundle.roles.staff_cycle,
            static_chunk_index: arena.static_chunk_index,
            initial_turn_setup,
        }))
    }

    /// Returns the crate-private Turn-0 seed bundle.
    pub(crate) fn initial_turn_setup(&self) -> &InitialTurnSetup {
        &self.initial_turn_setup
    }

    /// Returns the static chunk data at `chunk_index`, if in bounds.
    pub(crate) fn static_chunk(&self, chunk_index: usize) -> Option<&StaticChunkData> {
        self.static_chunk_index.get(chunk_index)
    }

    /// Looks up the interned [`NationSlot`] for `nation` via binary search on `nation_table`.
    pub(crate) fn nation_slot(&self, nation: &NationId) -> Option<NationSlot> {
        let index = self.nation_table.binary_search(nation).ok()?;
        let slot = u16::try_from(index).ok()?;
        Some(NationSlot(slot))
    }

    /// Returns `true` if in-bounds `hex` has at least one adjacent `odd-q` sea hex.
    pub(crate) fn has_sea_neighbor(&self, hex: HexId) -> Result<bool, SimError> {
        let coord = self.hex_coord(hex)?;
        for (_, neighbor_coord) in odd_q_neighbors(coord, self.map_width, self.map_height) {
            let neighbor_id = self.hex_id(neighbor_coord)?;
            if self.static_hex(neighbor_id)?.terrain.is_sea() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Validates that `tier` is legal for an entity's optional `tech_track`.
    pub(crate) fn validate_refit_tier(
        &self,
        tech_track: Option<&TechTrackId>,
        tier: u8,
    ) -> Result<(), SimError> {
        let _ = self.resolve_unit_modifiers(tech_track, tier)?;
        Ok(())
    }

    /// Resolves cumulative [`TechTierModifiers`] for a unit's optional `tech_track` at `tier`.
    fn resolve_unit_modifiers(
        &self,
        tech_track: Option<&TechTrackId>,
        tier: u8,
    ) -> Result<TechTierModifiers, SimError> {
        match tech_track {
            Some(track) => self.effective_tech_modifiers(track, tier),
            None => {
                if tier == 0 {
                    Ok(zero_tech_modifiers())
                } else {
                    Err(SimError::new(
                        SimErrorCode::OutOfBounds,
                        "unit type without a tech track only permits refit tier 0",
                    ))
                }
            }
        }
    }

    /// Returns the canonical SHA-256 hash of the originating scenario bundle.
    pub fn bundle_hash(&self) -> ScenarioBundleHash {
        self.bundle_hash
    }

    /// Returns the scenario gameplay metadata header.
    pub fn meta(&self) -> &ScenarioMeta {
        &self.meta
    }

    /// Returns the map width in hex columns.
    pub fn map_width(&self) -> u16 {
        self.map_width
    }

    /// Returns the map height in hex rows.
    pub fn map_height(&self) -> u16 {
        self.map_height
    }

    /// Returns the number of `16x16` chunk columns across the map.
    pub fn chunk_cols(&self) -> u16 {
        self.chunk_cols
    }

    /// Returns the number of `16x16` chunk rows across the map.
    pub fn chunk_rows(&self) -> u16 {
        self.chunk_rows
    }

    /// Returns a read-only borrowed view of the immutable metadata bucket for `chunk_id`, or `None`
    /// when `chunk_id` is out of bounds.
    pub fn static_chunk_ref(&self, chunk_id: ChunkId) -> Option<StaticChunkRef<'_>> {
        let chunk_index = usize::try_from(chunk_id.0).ok()?;
        let chunk_data = self.static_chunk_index.get(chunk_index)?;
        Some(StaticChunkRef {
            weather_zones: &chunk_data.weather_zones,
            sea_zones: &chunk_data.sea_zones,
            convoy_routes: &chunk_data.convoy_routes,
        })
    }

    /// Returns the immutable side definitions.
    pub fn sides(&self) -> &BTreeMap<SideId, SideDef> {
        &self.sides
    }

    /// Returns the canonical sorted nation interning table.
    pub fn nation_table(&self) -> &[NationId] {
        &self.nation_table
    }

    /// Returns the canonical sorted weather-zone interning table.
    pub fn weather_zone_table(&self) -> &[WeatherZoneId] {
        &self.weather_zone_table
    }

    /// Returns the canonical sorted sea-zone interning table.
    pub fn sea_zone_table(&self) -> &[SeaZoneId] {
        &self.sea_zone_table
    }

    /// Returns the immutable [`StaticHex`] at `hex`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `hex` is outside the dense hex arena.
    pub fn static_hex(&self, hex: HexId) -> Result<&StaticHex, SimError> {
        let index = usize::try_from(hex.0).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier is out of bounds")
        })?;
        self.static_hexes.get(index).ok_or_else(|| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier is out of bounds")
        })
    }

    /// Returns the full dense row-major slice of [`StaticHex`] entries.
    pub fn static_hexes(&self) -> &[StaticHex] {
        &self.static_hexes
    }

    /// Returns the optional city display name at `hex`.
    pub fn city_name(&self, hex: HexId) -> Option<&str> {
        self.city_names.get(&hex).map(String::as_str)
    }

    /// Returns the sparse map of named city hexes.
    pub fn city_names(&self) -> &BTreeMap<HexId, String> {
        &self.city_names
    }

    /// Returns immutable major power definitions.
    pub fn major_power_defs(&self) -> &BTreeMap<MajorPowerId, MajorPowerDef> {
        &self.major_power_defs
    }

    /// Returns immutable minor nation definitions.
    pub fn minor_nation_defs(&self) -> &BTreeMap<MinorNationId, MinorNationDef> {
        &self.minor_nation_defs
    }

    /// Returns immutable sea zone definitions and adjacency sets.
    pub fn sea_zones(&self) -> &BTreeMap<SeaZoneId, SeaZoneDef> {
        &self.sea_zones
    }

    /// Returns immutable seasonal weather definitions.
    pub fn weather(&self) -> &WeatherSpec {
        &self.weather
    }

    /// Returns immutable ground, naval, and air unit type definitions.
    pub fn unit_types(&self) -> &UnitTypesSpec {
        &self.unit_types
    }

    /// Returns immutable scenario factory rules.
    pub fn economy_rules(&self) -> &FactoryRules {
        &self.economy_rules
    }

    /// Returns immutable resource deposit definitions keyed by [`HexId`].
    pub fn deposit_hexes(&self) -> &BTreeMap<HexId, DepositDef> {
        &self.deposit_hexes
    }

    /// Returns immutable sea convoy route definitions.
    pub fn convoy_routes(&self) -> &BTreeMap<ConvoyRouteId, ConvoyRouteDef> {
        &self.convoy_routes
    }

    /// Returns immutable hardware R&D specifications.
    pub fn tech(&self) -> &TechSpec {
        &self.tech
    }

    /// Returns immutable declarative campaign events specifications.
    pub fn events(&self) -> &EventsSpec {
        &self.events
    }

    /// Returns immutable minor nation mobilization rosters.
    pub fn minor_mobilization_forces(&self) -> &BTreeMap<MinorNationId, Vec<MobilizationUnitDef>> {
        &self.minor_mobilization_forces
    }

    /// Returns the ordered LLM staff-cycle stage definitions.
    pub fn staff_cycle(&self) -> &[StaffStageDef] {
        &self.staff_cycle
    }

    /// Resolves `slot` in [`Self::nation_table`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `slot` exceeds table length.
    pub fn nation_for_slot(&self, slot: NationSlot) -> Result<&NationId, SimError> {
        self.nation_table
            .get(usize::from(slot.0))
            .ok_or_else(|| SimError::new(SimErrorCode::OutOfBounds, "nation slot is out of bounds"))
    }

    /// Resolves `slot` in [`Self::weather_zone_table`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `slot` exceeds table length.
    pub fn weather_zone_for_slot(&self, slot: WeatherZoneSlot) -> Result<&WeatherZoneId, SimError> {
        self.weather_zone_table
            .get(usize::from(slot.0))
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::OutOfBounds,
                    "weather zone slot is out of bounds",
                )
            })
    }

    /// Resolves `slot` in [`Self::sea_zone_table`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `slot` exceeds table length.
    pub fn sea_zone_for_slot(&self, slot: SeaZoneSlot) -> Result<&SeaZoneId, SimError> {
        self.sea_zone_table.get(usize::from(slot.0)).ok_or_else(|| {
            SimError::new(SimErrorCode::OutOfBounds, "sea zone slot is out of bounds")
        })
    }

    /// Converts in-bounds `coord` to row-major [`HexId`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `coord` lies outside map dimensions.
    pub fn hex_id(&self, coord: HexCoord) -> Result<HexId, SimError> {
        coord
            .checked_to_hex_id(self.map_width, self.map_height)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::OutOfBounds,
                    "hex coordinate lies outside map bounds",
                )
            })
    }

    /// Converts in-bounds `hex` to 2D [`HexCoord`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `hex` lies outside map dimensions.
    pub fn hex_coord(&self, hex: HexId) -> Result<HexCoord, SimError> {
        let total = u32::from(self.map_width) * u32::from(self.map_height);
        if hex.0 >= total || self.map_width == 0 {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "hex identifier lies outside map bounds",
            ));
        }
        let width_u32 = u32::from(self.map_width);
        let x = u16::try_from(hex.0 % width_u32).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex x coordinate out of bounds")
        })?;
        let y = u16::try_from(hex.0 / width_u32).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex y coordinate out of bounds")
        })?;
        Ok(HexCoord::new(x, y))
    }

    /// Returns `true` when sea zones `a` and `b` are adjacent in the static sea-zone graph.
    pub fn are_sea_zones_adjacent(&self, a: &SeaZoneId, b: &SeaZoneId) -> bool {
        self.sea_zones
            .get(a)
            .is_some_and(|zone_def| zone_def.adjacent_sea_zones.contains(b))
    }

    /// Returns the sorted set of sea zones adjacent to a coastal port hex (empty when `port_level == 0`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `port_hex` is out of bounds.
    pub fn port_adjacent_sea_zones(
        &self,
        port_hex: HexId,
    ) -> Result<BTreeSet<SeaZoneId>, SimError> {
        let port_static = self.static_hex(port_hex)?;
        if port_static.port_level == 0 {
            return Ok(BTreeSet::new());
        }
        let coord = self.hex_coord(port_hex)?;
        let mut adjacent_zones = BTreeSet::new();
        for (_, neighbor_coord) in odd_q_neighbors(coord, self.map_width, self.map_height) {
            let neighbor_id = self.hex_id(neighbor_coord)?;
            let neighbor_hex = self.static_hex(neighbor_id)?;
            if neighbor_hex.terrain.is_sea()
                && let Some(sea_slot) = neighbor_hex.sea_zone
            {
                adjacent_zones.insert(self.sea_zone_for_slot(sea_slot)?.clone());
            }
        }
        Ok(adjacent_zones)
    }

    /// Returns the ordered sea-zone path of convoy route `route_id`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] if `route_id` does not exist.
    pub fn convoy_route_sea_zones(
        &self,
        route_id: &ConvoyRouteId,
    ) -> Result<&[SeaZoneId], SimError> {
        self.convoy_routes
            .get(route_id)
            .map(|route| route.sea_zone_path.as_slice())
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "convoy route identifier does not exist",
                )
            })
    }

    /// Evaluates whether `target_hex` lies within tier-adjusted operational range of `airfield_hex`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::UnknownEntity`], or
    /// [`SimErrorCode::InvalidStateTransition`] on invalid hexes, tier, or unit type.
    pub fn is_hex_in_airfield_range(
        &self,
        airfield_hex: HexId,
        target_hex: HexId,
        air_wing_type_id: &UnitTypeId,
        tier: u8,
    ) -> Result<bool, SimError> {
        let airfield_static = self.static_hex(airfield_hex)?;
        let airfield_coord = self.hex_coord(airfield_hex)?;
        let target_coord = self.hex_coord(target_hex)?;
        let air_stats = self.effective_air_stats(air_wing_type_id, tier)?;
        if airfield_static.airfield_level == 0 {
            return Ok(false);
        }
        Ok(hex_distance(airfield_coord, target_coord) <= u32::from(air_stats.range_hexes))
    }

    /// Pure `FowView`-safe Zone of Control predicate checking adjacent land hexes via
    /// `is_hostile_ground_at` (projects across rivers, blocked by sea/strait edges).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] when `hex` lies outside map bounds.
    pub fn is_in_enemy_zoc<F>(
        &self,
        hex: HexId,
        mut is_hostile_ground_at: F,
    ) -> Result<bool, SimError>
    where
        F: FnMut(HexId) -> bool,
    {
        let center_hex = self.static_hex(hex)?;
        if center_hex.terrain.is_sea() {
            return Ok(false);
        }
        let coord = self.hex_coord(hex)?;
        for (direction, neighbor_coord) in odd_q_neighbors(coord, self.map_width, self.map_height) {
            if center_hex.has_strait(direction) {
                continue;
            }
            let neighbor_id = self.hex_id(neighbor_coord)?;
            if self.static_hex(neighbor_id)?.terrain.is_sea() {
                continue;
            }
            if is_hostile_ground_at(neighbor_id) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Resolves cumulative [`TechTierModifiers`] for `track` at `tier` (`0` returns zero modifiers).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`].
    pub fn effective_tech_modifiers(
        &self,
        track: &TechTrackId,
        tier: u8,
    ) -> Result<TechTierModifiers, SimError> {
        let track_def = self.tech.tracks.get(track).ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "tech track identifier does not exist",
            )
        })?;
        if tier == 0 {
            return Ok(zero_tech_modifiers());
        }
        if tier > track_def.max_tier {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "requested tech tier exceeds track max_tier",
            ));
        }
        track_def
            .tier_modifiers
            .get(usize::from(tier - 1))
            .copied()
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::OutOfBounds,
                    "requested tech tier exceeds tier_modifiers length",
                )
            })
    }

    /// Resolves tier-adjusted ground unit stats for `unit_type_id` at `tier`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`].
    pub fn effective_ground_stats(
        &self,
        unit_type_id: &UnitTypeId,
        tier: u8,
    ) -> Result<EffectiveGroundStats, SimError> {
        let Some(unit_def) = self.unit_types.ground.get(unit_type_id) else {
            if self.unit_types.naval.contains_key(unit_type_id)
                || self.unit_types.air.contains_key(unit_type_id)
            {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "unit_type_id belongs to a non-ground domain",
                ));
            }
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "ground unit_type_id does not exist",
            ));
        };
        let modifiers = self.resolve_unit_modifiers(unit_def.tech_track.as_ref(), tier)?;
        Ok(EffectiveGroundStats {
            max_strength: unit_def.max_strength,
            soft_attack: scale_stat_u16(unit_def.soft_attack, modifiers.attack_bonus_bps),
            hard_attack: scale_stat_u16(unit_def.hard_attack, modifiers.attack_bonus_bps),
            hardness_bps: unit_def.hardness_bps,
            defense: scale_stat_u16(unit_def.defense, modifiers.defense_bonus_bps),
            movement_points: add_clamped_u8(unit_def.movement_points, modifiers.movement_bonus, 1),
            sensor_range: add_clamped_u8(unit_def.sensor_range, modifiers.sensor_bonus, 0),
            supply_use: unit_def.supply_use,
            fuel_use: unit_def.fuel_use,
        })
    }

    /// Resolves tier-adjusted naval ship stats for `unit_type_id` at `tier`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`].
    pub fn effective_naval_stats(
        &self,
        unit_type_id: &UnitTypeId,
        tier: u8,
    ) -> Result<EffectiveNavalStats, SimError> {
        let Some(ship_def) = self.unit_types.naval.get(unit_type_id) else {
            if self.unit_types.ground.contains_key(unit_type_id)
                || self.unit_types.air.contains_key(unit_type_id)
            {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "unit_type_id belongs to a non-naval domain",
                ));
            }
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "naval unit_type_id does not exist",
            ));
        };
        let modifiers = self.resolve_unit_modifiers(ship_def.tech_track.as_ref(), tier)?;
        Ok(EffectiveNavalStats {
            max_hp: ship_def.max_hp,
            surface_attack: scale_stat_u16(ship_def.surface_attack, modifiers.attack_bonus_bps),
            anti_air: scale_stat_u16(ship_def.anti_air, modifiers.defense_bonus_bps),
            asw: scale_stat_u16(ship_def.asw, modifiers.attack_bonus_bps),
            armor: scale_stat_u16(ship_def.armor, modifiers.defense_bonus_bps),
            speed_knots: add_clamped_u8(ship_def.speed_knots, modifiers.movement_bonus, 1),
            range_hexes: add_clamped_u16(ship_def.range_hexes, modifiers.range_bonus, 1),
            sensor_range: add_clamped_u8(ship_def.sensor_range, modifiers.sensor_bonus, 0),
            fuel_use: ship_def.fuel_use,
            ship_class: ship_def.ship_class,
            amphibious_capacity: ship_def.amphibious_capacity,
        })
    }

    /// Resolves tier-adjusted air wing stats for `unit_type_id` at `tier`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`], [`SimErrorCode::InvalidStateTransition`], or
    /// [`SimErrorCode::OutOfBounds`].
    pub fn effective_air_stats(
        &self,
        unit_type_id: &UnitTypeId,
        tier: u8,
    ) -> Result<EffectiveAirStats, SimError> {
        let Some(air_def) = self.unit_types.air.get(unit_type_id) else {
            if self.unit_types.ground.contains_key(unit_type_id)
                || self.unit_types.naval.contains_key(unit_type_id)
            {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "unit_type_id belongs to a non-air domain",
                ));
            }
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "air unit_type_id does not exist",
            ));
        };
        let modifiers = self.resolve_unit_modifiers(air_def.tech_track.as_ref(), tier)?;
        Ok(EffectiveAirStats {
            max_strength: air_def.max_strength,
            air_attack: scale_stat_u16(air_def.air_attack, modifiers.attack_bonus_bps),
            ground_attack: scale_stat_u16(air_def.ground_attack, modifiers.attack_bonus_bps),
            naval_attack: scale_stat_u16(air_def.naval_attack, modifiers.attack_bonus_bps),
            strategic_bombing: scale_stat_u16(
                air_def.strategic_bombing,
                modifiers.attack_bonus_bps,
            ),
            defense: scale_stat_u16(air_def.defense, modifiers.defense_bonus_bps),
            range_hexes: add_clamped_u16(air_def.range_hexes, modifiers.range_bonus, 1),
            sensor_range: add_clamped_u8(air_def.sensor_range, modifiers.sensor_bonus, 0),
            fuel_use: air_def.fuel_use,
        })
    }

    /// Sums cumulative `ic_efficiency_bps` across all `tier > 0` unlocked tracks with saturating
    /// `i32` arithmetic.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::UnknownEntity`] or [`SimErrorCode::OutOfBounds`] on invalid tracks
    /// or tiers.
    pub fn effective_ic_efficiency_bps(
        &self,
        unlocked_tiers: &BTreeMap<TechTrackId, u8>,
    ) -> Result<i32, SimError> {
        let mut total_efficiency_bps: i32 = 0;
        for (track_id, &tier) in unlocked_tiers {
            let modifiers = self.effective_tech_modifiers(track_id, tier)?;
            if tier > 0 {
                total_efficiency_bps =
                    total_efficiency_bps.saturating_add(modifiers.ic_efficiency_bps);
            }
        }
        Ok(total_efficiency_bps)
    }
}

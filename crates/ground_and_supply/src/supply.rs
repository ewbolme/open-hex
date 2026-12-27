//! Full-map two-pass non-chaining multi-source Dijkstra supply propagation (`G-2`, `INV-1`,
//! `INV-3`, `INV-5`, `RSK-017`, `RSK-044`, `RSK-098`, `RSK-121`).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use sim_core::{
    CommandNodeKind, DiplomaticStatusView, HexCoord, HexDir, HexDynamicState, HexId, MajorPowerId,
    MinorNationId, NationId, SideId, StaticHex, StaticScenario, TerrainType, WeatherState,
    WeatherZoneId, WorldState, hex_distance, odd_q_neighbors,
};

use crate::diplomacy::playable_side_for_side_id;
use crate::error::{GroundError, GroundErrorCode, map_sim_error};
use crate::{
    FIELD_HQ_SUPPLY_BONUS, FIELD_HQ_SUPPLY_RANGE_HEXES, MAX_AIR_INTERDICTION, MAX_INFRA_DAMAGE,
    MAX_SUPPLY_CAP,
};

/// Disjoint diplomatic partition governing supply transit and sharing boundaries (`RSK-121`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SupplyGroup {
    /// Active belligerent nations on a playable faction side share supply freely.
    BelligerentSide(SideId),
    /// Non-belligerent major power and its aligned non-capitulated minors form a private partition.
    PreWarPower(MajorPowerId),
    /// Spawned non-capitulated unaligned minor nation forms an isolated partition.
    UnalignedMinor(MinorNationId),
}

/// Compact interned index into a [`SupplyContext`]'s disjoint group partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SupplyGroupId(u16);

/// Precomputed read-only supply graph context shared across Pass 1 and Pass 2 Dijkstra.
struct SupplyContext<'a> {
    world: &'a WorldState,
    scenario: &'a StaticScenario,
    zone_weather_by_slot: Vec<WeatherState>,
    group_lookup: BTreeMap<SupplyGroup, SupplyGroupId>,
    hex_groups: Vec<Option<SupplyGroupId>>,
    hex_zoc_blocked: Vec<bool>,
}

/// Classifies `nation` into its disjoint [`SupplyGroup`], returning `None` for unspawned or
/// capitulated nations.
fn supply_group_for_nation(world: &WorldState, nation: &NationId) -> Option<SupplyGroup> {
    let scenario = world.static_scenario();
    match nation {
        NationId::Major { id } => {
            let power_state = world.diplomacy_weather().major_powers.get(id)?;
            if power_state.capitulated {
                return None;
            }
            if power_state.belligerent
                && playable_side_for_side_id(scenario, &power_state.side_id).is_some()
            {
                Some(SupplyGroup::BelligerentSide(power_state.side_id.clone()))
            } else {
                Some(SupplyGroup::PreWarPower(id.clone()))
            }
        }
        NationId::Minor { id } => {
            let minor_state = world.diplomacy_weather().minor_nations.get(id)?;
            if !minor_state.spawned || minor_state.capitulated {
                return None;
            }
            if minor_state.belligerent
                && playable_side_for_side_id(scenario, &minor_state.side_id).is_some()
            {
                Some(SupplyGroup::BelligerentSide(minor_state.side_id.clone()))
            } else if let Some(controller_id) = &minor_state.controlling_major_power {
                Some(SupplyGroup::PreWarPower(controller_id.clone()))
            } else {
                Some(SupplyGroup::UnalignedMinor(id.clone()))
            }
        }
    }
}

/// Resolves dense per-slot [`WeatherState`] values against `weather_zones`, failing closed if any
/// declared weather zone is missing.
fn resolve_weather_by_slot(
    scenario: &StaticScenario,
    weather_zones: &BTreeMap<WeatherZoneId, WeatherState>,
) -> Result<Vec<WeatherState>, GroundError> {
    let mut resolved = Vec::with_capacity(scenario.weather_zone_table().len());
    for zone_id in scenario.weather_zone_table() {
        let weather_state = weather_zones.get(zone_id).copied().ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "weather zone state is missing during supply computation",
            )
        })?;
        resolved.push(weather_state);
    }
    Ok(resolved)
}

/// Returns `true` iff a land-deployed ground unit at `neighbor_hex` belongs to a spawned,
/// non-capitulated belligerent nation on a `SideId` distinct from `own_side`.
fn has_hostile_ground_unit_for_side(
    world: &WorldState,
    neighbor_hex: HexId,
    own_side: &SideId,
) -> bool {
    let Some(occupant_id) = world.ground_unit_at(neighbor_hex) else {
        return false;
    };
    let Some(occupant) = world.entities().ground_units.get(occupant_id) else {
        return false;
    };
    world
        .nation_diplomatic_status(&occupant.owner_nation)
        .is_some_and(|status| {
            status.spawned
                && !status.capitulated
                && status.belligerent
                && &status.side_id != own_side
        })
}

/// Returns `true` iff `hex` is occupied by a land-deployed ground unit belonging to `expected_group`.
fn is_occupied_by_supply_group(
    world: &WorldState,
    hex: HexId,
    group_lookup: &BTreeMap<SupplyGroup, SupplyGroupId>,
    expected_group: SupplyGroupId,
) -> bool {
    let Some(occupant_id) = world.ground_unit_at(hex) else {
        return false;
    };
    let Some(occupant) = world.entities().ground_units.get(occupant_id) else {
        return false;
    };
    supply_group_for_nation(world, &occupant.owner_nation)
        .and_then(|group| group_lookup.get(&group).copied())
        == Some(expected_group)
}

/// Interned supply-group partition tables built across all scenario nations.
struct NationSupplyGroups {
    /// Lookup from logical supply group to compact group index.
    group_lookup: BTreeMap<SupplyGroup, SupplyGroupId>,
    /// Belligerent side for each group index, or `None` for non-belligerent groups.
    group_belligerent_side: Vec<Option<SideId>>,
    /// Supply group assigned to each scenario `NationSlot`.
    nation_groups: Vec<Option<SupplyGroupId>>,
}

/// Interns every declared nation into compact [`SupplyGroupId`] slots and tracks belligerent sides.
fn build_nation_supply_groups(world: &WorldState) -> Result<NationSupplyGroups, GroundError> {
    let nation_table = world.static_scenario().nation_table();
    let mut group_lookup: BTreeMap<SupplyGroup, SupplyGroupId> = BTreeMap::new();
    let mut group_belligerent_side: Vec<Option<SideId>> = Vec::new();
    let mut nation_groups: Vec<Option<SupplyGroupId>> = Vec::with_capacity(nation_table.len());

    for nation in nation_table {
        let group_id = match supply_group_for_nation(world, nation) {
            Some(group) => {
                if let Some(&existing_id) = group_lookup.get(&group) {
                    Some(existing_id)
                } else {
                    let assigned_index =
                        u16::try_from(group_belligerent_side.len()).map_err(|_| {
                            GroundError::new(
                                GroundErrorCode::IntegerOverflow,
                                "supply group table exceeded u16 ceiling",
                            )
                        })?;
                    let belligerent_side = match &group {
                        SupplyGroup::BelligerentSide(side_id) => Some(side_id.clone()),
                        SupplyGroup::PreWarPower(_) | SupplyGroup::UnalignedMinor(_) => None,
                    };
                    let assigned_id = SupplyGroupId(assigned_index);
                    group_lookup.insert(group, assigned_id);
                    group_belligerent_side.push(belligerent_side);
                    Some(assigned_id)
                }
            }
            None => None,
        };
        nation_groups.push(group_id);
    }

    Ok(NationSupplyGroups {
        group_lookup,
        group_belligerent_side,
        nation_groups,
    })
}

/// Builds the read-only [`SupplyContext`] over `world` and `weather_zones`.
fn build_supply_context<'a>(
    world: &'a WorldState,
    weather_zones: &BTreeMap<WeatherZoneId, WeatherState>,
) -> Result<SupplyContext<'a>, GroundError> {
    let scenario = world.static_scenario();
    let zone_weather_by_slot = resolve_weather_by_slot(scenario, weather_zones)?;
    let NationSupplyGroups {
        group_lookup,
        group_belligerent_side,
        nation_groups,
    } = build_nation_supply_groups(world)?;

    let total_hexes = world.hexes().len();
    let mut hex_groups = vec![None; total_hexes];
    let mut hex_zoc_blocked = vec![false; total_hexes];

    for (hex_index, dynamic_hex) in world.hexes().iter().enumerate() {
        let hex_id = HexId(u32::try_from(hex_index).map_err(|_| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "hex arena length exceeded u32 ceiling",
            )
        })?);
        if !scenario
            .static_hex(hex_id)
            .map_err(map_sim_error)?
            .terrain
            .is_land()
        {
            continue;
        }
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let group_id = nation_groups
            .get(usize::from(owner_slot.0))
            .copied()
            .flatten();
        if let Some(group_slot) = hex_groups.get_mut(hex_index) {
            *group_slot = group_id;
        }

        if let Some(assigned_group) = group_id
            && let Some(Some(own_side)) = group_belligerent_side.get(usize::from(assigned_group.0))
        {
            let in_hostile_zoc = scenario
                .is_in_enemy_zoc(hex_id, |neighbor_hex| {
                    has_hostile_ground_unit_for_side(world, neighbor_hex, own_side)
                })
                .map_err(map_sim_error)?;
            if in_hostile_zoc
                && !is_occupied_by_supply_group(world, hex_id, &group_lookup, assigned_group)
                && let Some(blocked_slot) = hex_zoc_blocked.get_mut(hex_index)
            {
                *blocked_slot = true;
            }
        }
    }

    Ok(SupplyContext {
        world,
        scenario,
        zone_weather_by_slot,
        group_lookup,
        hex_groups,
        hex_zoc_blocked,
    })
}

/// Returns `true` iff `hex` is the active capital of its owning nation.
fn is_own_active_capital(world: &WorldState, owner_nation: &NationId, hex: HexId) -> bool {
    match owner_nation {
        NationId::Major { id } => world
            .diplomacy_weather()
            .major_powers
            .get(id)
            .is_some_and(|power| !power.capitulated && power.capital_hex == hex),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .is_some_and(|minor| minor.spawned && !minor.capitulated && minor.capital_hex == hex),
    }
}

/// Computes the Pass 1 effective primary source capacity for an active-group land hex `hex`.
fn primary_source_capacity(
    world: &WorldState,
    scenario: &StaticScenario,
    hex: HexId,
    static_hex: &StaticHex,
    dynamic_hex: &HexDynamicState,
) -> Result<u16, GroundError> {
    let Some(owner_slot) = dynamic_hex.owner else {
        return Ok(0);
    };
    let owner_nation = scenario
        .nation_for_slot(owner_slot)
        .map_err(map_sim_error)?;
    let mut base_capacity: u16 = 0;

    if is_own_active_capital(world, owner_nation, hex) {
        base_capacity = MAX_SUPPLY_CAP;
    }
    if scenario.city_name(hex).is_some() || static_hex.victory_points > 0 {
        base_capacity = base_capacity.max(80);
    }
    if static_hex.port_level > 0 {
        let port_capacity = 40_u16
            .saturating_add(15_u16.saturating_mul(u16::from(static_hex.port_level)))
            .min(MAX_SUPPLY_CAP);
        base_capacity = base_capacity.max(port_capacity);
    }
    if static_hex.depot_level > 0 {
        let depot_capacity = 50_u16
            .saturating_add(15_u16.saturating_mul(u16::from(static_hex.depot_level)))
            .min(MAX_SUPPLY_CAP);
        base_capacity = base_capacity.max(depot_capacity);
    }

    if base_capacity == 0 {
        return Ok(0);
    }

    let effective_infra_damage = dynamic_hex.infra_damage.min(MAX_INFRA_DAMAGE);
    let effective_air_interdiction = dynamic_hex.air_interdiction.min(MAX_AIR_INTERDICTION);
    Ok(base_capacity
        .saturating_sub(effective_infra_damage / 2)
        .saturating_sub(effective_air_interdiction / 3))
}

/// Returns the off-road supply terrain penalty for destination land `terrain`.
const fn terrain_supply_penalty(terrain: TerrainType) -> u32 {
    match terrain {
        TerrainType::Plains | TerrainType::Urban => 0,
        TerrainType::Forest | TerrainType::Hills | TerrainType::Tundra | TerrainType::Desert => 5,
        TerrainType::Marsh | TerrainType::Mountain => 10,
        TerrainType::Coastal | TerrainType::Ocean => 10,
    }
}

/// Returns the destination weather surcharge for a supply propagation step.
const fn weather_supply_penalty(weather: WeatherState) -> u32 {
    match weather {
        WeatherState::Clear => 0,
        WeatherState::RoughSeasStorm => 2,
        WeatherState::MudRain => 6,
        WeatherState::SnowBlizzard => 8,
    }
}

/// Computes the deterministic `supply_edge_cost` (`u32`, always `>= 1`) from `from_static` into
/// `to_static` / `to_dynamic` across `direction`.
fn supply_edge_cost(
    from_static: &StaticHex,
    to_static: &StaticHex,
    to_dynamic: &HexDynamicState,
    direction: HexDir,
    zone_weather_by_slot: &[WeatherState],
) -> Result<u32, GroundError> {
    let both_rail = from_static.rail && to_static.rail;
    let both_improved =
        (from_static.rail || from_static.road) && (to_static.rail || to_static.road);

    let transport_cost = if both_rail {
        3
    } else if both_improved {
        8
    } else {
        15 + terrain_supply_penalty(to_static.terrain)
    };

    let crossing_cost = if from_static.has_river(direction) || from_static.has_strait(direction) {
        if both_improved { 2 } else { 5 }
    } else {
        0
    };

    let destination_weather = zone_weather_by_slot
        .get(usize::from(to_static.weather_zone.0))
        .copied()
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::SimCoreError,
                "destination weather zone slot out of bounds",
            )
        })?;
    let weather_cost = weather_supply_penalty(destination_weather);

    let effective_infra_damage = to_dynamic.infra_damage.min(MAX_INFRA_DAMAGE);
    let effective_air_interdiction = to_dynamic.air_interdiction.min(MAX_AIR_INTERDICTION);
    let damage_cost =
        u32::from(effective_infra_damage / 10) + u32::from(effective_air_interdiction / 10);

    Ok(transport_cost + crossing_cost + weather_cost + damage_cost)
}

/// Validates that a neighbor step from `from_static` to `neighbor_coordinate` stays within
/// `required_group`, avoids hostile-ZOC cutoffs, and targets land, returning
/// `Some((neighbor_hex, neighbor_index, edge_cost))` when traversable.
fn traversable_neighbor_edge_cost(
    context: &SupplyContext<'_>,
    from_static: &StaticHex,
    direction: HexDir,
    neighbor_coordinate: HexCoord,
    required_group: SupplyGroupId,
) -> Result<Option<(HexId, usize, u32)>, GroundError> {
    let neighbor_hex = context
        .scenario
        .hex_id(neighbor_coordinate)
        .map_err(map_sim_error)?;
    let neighbor_index = usize::try_from(neighbor_hex.0).map_err(|_| {
        GroundError::new(
            GroundErrorCode::IntegerOverflow,
            "neighbor hex identifier exceeded usize bounds",
        )
    })?;
    if context.hex_groups.get(neighbor_index).copied().flatten() != Some(required_group) {
        return Ok(None);
    }
    if context
        .hex_zoc_blocked
        .get(neighbor_index)
        .copied()
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let neighbor_static = context
        .scenario
        .static_hex(neighbor_hex)
        .map_err(map_sim_error)?;
    if !neighbor_static.terrain.is_land() {
        return Ok(None);
    }
    let neighbor_dynamic = context
        .world
        .hex_dynamic(neighbor_hex)
        .map_err(map_sim_error)?;
    let edge_cost = supply_edge_cost(
        from_static,
        neighbor_static,
        neighbor_dynamic,
        direction,
        &context.zone_weather_by_slot,
    )?;
    Ok(Some((neighbor_hex, neighbor_index, edge_cost)))
}

/// Seeds Pass 1 primary supply sources into `best_cost`, `best_previous`, and `heap`.
fn seed_primary_supply_sources(
    context: &SupplyContext<'_>,
    best_cost: &mut [u32],
    best_previous: &mut [u32],
    heap: &mut BinaryHeap<Reverse<(u32, u32, u32)>>,
) -> Result<(), GroundError> {
    for (hex_index, dynamic_hex) in context.world.hexes().iter().enumerate() {
        if context
            .hex_groups
            .get(hex_index)
            .copied()
            .flatten()
            .is_none()
        {
            continue;
        }
        let hex_id_u32 = u32::try_from(hex_index).map_err(|_| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "hex index exceeded u32 ceiling",
            )
        })?;
        let hex_id = HexId(hex_id_u32);
        let static_hex = context.scenario.static_hex(hex_id).map_err(map_sim_error)?;
        let source_capacity = primary_source_capacity(
            context.world,
            context.scenario,
            hex_id,
            static_hex,
            dynamic_hex,
        )?;
        if source_capacity > 0 {
            let initial_cost = u32::from(MAX_SUPPLY_CAP.saturating_sub(source_capacity));
            if let (Some(cost_slot), Some(previous_slot)) = (
                best_cost.get_mut(hex_index),
                best_previous.get_mut(hex_index),
            ) {
                *cost_slot = initial_cost;
                *previous_slot = hex_id_u32;
            }
            heap.push(Reverse((initial_cost, hex_id_u32, hex_id_u32)));
        }
    }
    Ok(())
}

/// Executes Pass 1 multi-source Dijkstra from all active primary supply sources with canonical
/// `(cost, prev_node_id, node_id)` tie-breaking.
fn run_pass_one_primary_supply(context: &SupplyContext<'_>) -> Result<Vec<u16>, GroundError> {
    let total_hexes = context.world.hexes().len();
    let max_cost = u32::from(MAX_SUPPLY_CAP);
    let mut best_cost = vec![u32::MAX; total_hexes];
    let mut best_previous = vec![u32::MAX; total_hexes];
    let mut heap: BinaryHeap<Reverse<(u32, u32, u32)>> = BinaryHeap::new();
    seed_primary_supply_sources(context, &mut best_cost, &mut best_previous, &mut heap)?;

    let map_width = context.scenario.map_width();
    let map_height = context.scenario.map_height();

    while let Some(Reverse((cost, previous_node_id, node_id))) = heap.pop() {
        let current_index = usize::try_from(node_id).map_err(|_| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "hex identifier exceeded usize bounds",
            )
        })?;
        let recorded_cost = best_cost.get(current_index).copied().unwrap_or(u32::MAX);
        let recorded_previous = best_previous
            .get(current_index)
            .copied()
            .unwrap_or(u32::MAX);
        if (cost, previous_node_id) != (recorded_cost, recorded_previous) {
            continue;
        }
        if context
            .hex_zoc_blocked
            .get(current_index)
            .copied()
            .unwrap_or(false)
        {
            continue;
        }
        let Some(current_group) = context.hex_groups.get(current_index).copied().flatten() else {
            continue;
        };

        let current_hex = HexId(node_id);
        let current_static = context
            .scenario
            .static_hex(current_hex)
            .map_err(map_sim_error)?;
        let current_coordinate = context
            .scenario
            .hex_coord(current_hex)
            .map_err(map_sim_error)?;

        for (direction, neighbor_coordinate) in
            odd_q_neighbors(current_coordinate, map_width, map_height)
        {
            let Some((neighbor_hex, neighbor_index, edge_cost)) = traversable_neighbor_edge_cost(
                context,
                current_static,
                direction,
                neighbor_coordinate,
                current_group,
            )?
            else {
                continue;
            };
            let new_cost = cost.saturating_add(edge_cost);
            if new_cost > max_cost {
                continue;
            }
            let neighbor_best_cost = best_cost.get(neighbor_index).copied().unwrap_or(u32::MAX);
            let neighbor_best_previous = best_previous
                .get(neighbor_index)
                .copied()
                .unwrap_or(u32::MAX);
            if (new_cost, node_id) < (neighbor_best_cost, neighbor_best_previous) {
                if let (Some(cost_slot), Some(previous_slot)) = (
                    best_cost.get_mut(neighbor_index),
                    best_previous.get_mut(neighbor_index),
                ) {
                    *cost_slot = new_cost;
                    *previous_slot = node_id;
                }
                heap.push(Reverse((new_cost, node_id, neighbor_hex.0)));
            }
        }
    }

    let mut pass1_supply = vec![0_u16; total_hexes];
    for (hex_index, &cost) in best_cost.iter().enumerate() {
        if cost <= max_cost
            && let Some(supply_slot) = pass1_supply.get_mut(hex_index)
        {
            *supply_slot =
                MAX_SUPPLY_CAP.saturating_sub(u16::try_from(cost).unwrap_or(MAX_SUPPLY_CAP));
        }
    }
    Ok(pass1_supply)
}

/// Runs a bounded radius-5 non-chaining local Dijkstra from a single active `FieldHq` using
/// `<= 91`-entry local map storage and merges improved supply into `final_supply`.
fn project_single_field_hq_supply(
    context: &SupplyContext<'_>,
    hq_coordinate: HexCoord,
    hq_hex: HexId,
    hq_group: SupplyGroupId,
    hq_capacity: u16,
    final_supply: &mut [u16],
) -> Result<(), GroundError> {
    let max_cost = u32::from(MAX_SUPPLY_CAP);
    let max_range = u32::from(FIELD_HQ_SUPPLY_RANGE_HEXES);
    let map_width = context.scenario.map_width();
    let map_height = context.scenario.map_height();

    let initial_cost = u32::from(MAX_SUPPLY_CAP.saturating_sub(hq_capacity));
    let mut local_best: BTreeMap<HexId, (u32, u32)> = BTreeMap::new();
    let mut local_heap: BinaryHeap<Reverse<(u32, u32, u32)>> = BinaryHeap::new();
    local_best.insert(hq_hex, (initial_cost, hq_hex.0));
    local_heap.push(Reverse((initial_cost, hq_hex.0, hq_hex.0)));

    while let Some(Reverse((cost, previous_node_id, node_id))) = local_heap.pop() {
        let current_hex = HexId(node_id);
        if local_best.get(&current_hex).copied() != Some((cost, previous_node_id)) {
            continue;
        }
        let current_index = usize::try_from(node_id).map_err(|_| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "hex identifier exceeded usize bounds",
            )
        })?;
        let projected_supply =
            MAX_SUPPLY_CAP.saturating_sub(u16::try_from(cost).unwrap_or(MAX_SUPPLY_CAP));
        if let Some(supply_slot) = final_supply.get_mut(current_index) {
            *supply_slot = (*supply_slot).max(projected_supply);
        }

        if context
            .hex_zoc_blocked
            .get(current_index)
            .copied()
            .unwrap_or(false)
        {
            continue;
        }

        let current_static = context
            .scenario
            .static_hex(current_hex)
            .map_err(map_sim_error)?;
        let current_coordinate = context
            .scenario
            .hex_coord(current_hex)
            .map_err(map_sim_error)?;

        for (direction, neighbor_coordinate) in
            odd_q_neighbors(current_coordinate, map_width, map_height)
        {
            if hex_distance(hq_coordinate, neighbor_coordinate) > max_range {
                continue;
            }
            let Some((neighbor_hex, _, edge_cost)) = traversable_neighbor_edge_cost(
                context,
                current_static,
                direction,
                neighbor_coordinate,
                hq_group,
            )?
            else {
                continue;
            };
            let new_cost = cost.saturating_add(edge_cost);
            if new_cost > max_cost {
                continue;
            }
            let should_relax = match local_best.get(&neighbor_hex).copied() {
                None => true,
                Some(existing_best) => (new_cost, node_id) < existing_best,
            };
            if should_relax {
                local_best.insert(neighbor_hex, (new_cost, node_id));
                local_heap.push(Reverse((new_cost, node_id, neighbor_hex.0)));
            }
        }
    }

    Ok(())
}

/// Executes Pass 2 non-chaining Field HQ re-projection reading strictly immutable Pass 1 supply.
fn run_pass_two_field_hq_supply(
    context: &SupplyContext<'_>,
    pass1_supply: &[u16],
) -> Result<Vec<u16>, GroundError> {
    let mut final_supply = pass1_supply.to_vec();

    for command_node in context.world.entities().command_nodes.values() {
        let CommandNodeKind::FieldHq { hex: hq_coordinate } = command_node.kind else {
            continue;
        };
        let Some(power_state) = context
            .world
            .diplomacy_weather()
            .major_powers
            .get(&command_node.major_power_id)
        else {
            continue;
        };
        if power_state.capitulated {
            continue;
        }
        let power_nation = NationId::Major {
            id: command_node.major_power_id.clone(),
        };
        let Some(power_group_id) = supply_group_for_nation(context.world, &power_nation)
            .and_then(|group| context.group_lookup.get(&group).copied())
        else {
            continue;
        };
        let hq_hex = context
            .scenario
            .hex_id(hq_coordinate)
            .map_err(map_sim_error)?;
        let hq_index = usize::try_from(hq_hex.0).map_err(|_| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "FieldHq hex identifier exceeded usize bounds",
            )
        })?;
        if context.hex_groups.get(hq_index).copied().flatten() != Some(power_group_id) {
            continue;
        }
        let hq_pass1 = pass1_supply.get(hq_index).copied().unwrap_or(0);
        if hq_pass1 == 0 {
            continue;
        }
        let hq_capacity = hq_pass1
            .saturating_add(FIELD_HQ_SUPPLY_BONUS)
            .min(MAX_SUPPLY_CAP);
        project_single_field_hq_supply(
            context,
            hq_coordinate,
            hq_hex,
            power_group_id,
            hq_capacity,
            &mut final_supply,
        )?;
    }

    Ok(final_supply)
}

/// Phase 1 read-only full-map two-pass supply calculation evaluated against `weather_zones`.
pub(crate) fn compute_supply_with_weather(
    world: &WorldState,
    weather_zones: &BTreeMap<WeatherZoneId, WeatherState>,
) -> Result<Vec<u16>, GroundError> {
    let context = build_supply_context(world, weather_zones)?;
    let pass1_supply = run_pass_one_primary_supply(&context)?;
    run_pass_two_field_hq_supply(&context, &pass1_supply)
}

/// Phase 2 infallible commit writing computed `final_supply` levels to all land hexes in `world`.
pub(crate) fn commit_land_supply_levels(
    world: &mut WorldState,
    final_supply: &[u16],
) -> Result<(), GroundError> {
    let scenario = world.static_scenario().clone();
    for (hex_index, &supply_level) in final_supply.iter().enumerate() {
        let hex_id = HexId(u32::try_from(hex_index).map_err(|_| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "hex index exceeded u32 ceiling",
            )
        })?);
        if scenario
            .static_hex(hex_id)
            .map_err(map_sim_error)?
            .terrain
            .is_land()
        {
            world
                .set_hex_supply_level(hex_id, supply_level)
                .map_err(map_sim_error)?;
        }
    }
    Ok(())
}

/// Executes full-map two-pass non-chaining multi-source Dijkstra supply propagation at
/// [`crate::PHASE_SUPPLY_RECOMPUTE`], updating `hex.supply_level` for every land hex.
///
/// # Errors
///
/// Returns [`GroundError`] with zero `WorldState` mutation if scenario queries, weather lookups,
/// or commits fail.
pub fn recompute_supply(world: &mut WorldState) -> Result<(), GroundError> {
    let final_supply =
        compute_supply_with_weather(world, &world.diplomacy_weather().weather_zones)?;
    commit_land_supply_levels(world, &final_supply)
}

//! Canonical allowlisted SHA-256 per-chunk and non-chunk header digests for [`crate::FowTracker`],
//! streaming strictly dynamic fields over `sim_core::DynamicChunkRef` and `StaticChunkRef` with
//! zero `BTreeSet` clones or unspotted-entity leakage (`CINV-1`, `CINV-2`, `RSK-100`).

use sha2::{Digest, Sha256};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState, CHUNK_SIZE, ChunkId,
    CombatSupportInput, CommandNodeKind, CommandNodeState, CommandableEntityRef,
    ConvoyMissionAssignment, FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexCoord,
    HexId, InitialAlignment, NationId, PlayableSide, PortShipState, PowerEconomyState,
    ProductionQueueItem, SideId, TaskForceState, WeatherState, WorldState,
};

use crate::projection::project_command_link;
use crate::visibility::{
    HexVisibility, SideVisibility, is_nation_active_on_side, is_non_friendly_active_nation,
    is_non_friendly_active_power, is_power_active_on_side, is_power_on_side, playable_side_for_id,
};

/// Domain separator for per-chunk faction visibility/state digests.
const FACTION_CHUNK_DOMAIN: &[u8] = b"open-hex:fow-chunk:v1\0";
/// Domain separator for non-chunk faction header/economy/diplomacy digests.
const FACTION_HEADER_DOMAIN: &[u8] = b"open-hex:fow-header:v1\0";
/// Domain separator for per-chunk observer digests.
const OBSERVER_CHUNK_DOMAIN: &[u8] = b"open-hex:observer-chunk:v1\0";
/// Domain separator for non-chunk observer header digests.
const OBSERVER_HEADER_DOMAIN: &[u8] = b"open-hex:observer-header:v1\0";

/// Feeds a length-framed UTF-8 string into `hasher` using architecture-independent `u64` framing.
fn hash_str(hasher: &mut Sha256, value: &str) {
    let byte_len = u64::try_from(value.len()).unwrap_or(u64::MAX);
    hasher.update(byte_len.to_be_bytes());
    hasher.update(value.as_bytes());
}

/// Feeds a boolean byte into `hasher`.
fn hash_bool(hasher: &mut Sha256, value: bool) {
    hasher.update([u8::from(value)]);
}

/// Feeds a 2D [`HexCoord`] into `hasher`.
fn hash_coord(hasher: &mut Sha256, coord: HexCoord) {
    hasher.update(coord.x.to_be_bytes());
    hasher.update(coord.y.to_be_bytes());
}

/// Feeds a [`PlayableSide`] tag byte into `hasher`.
fn hash_playable_side(hasher: &mut Sha256, side: PlayableSide) {
    let tag = match side {
        PlayableSide::Allies => 0_u8,
        PlayableSide::Axis => 1_u8,
    };
    hasher.update([tag]);
}

/// Feeds a [`WeatherState`] tag byte into `hasher`.
fn hash_weather_state(hasher: &mut Sha256, state: WeatherState) {
    let tag = match state {
        WeatherState::Clear => 0_u8,
        WeatherState::MudRain => 1_u8,
        WeatherState::SnowBlizzard => 2_u8,
        WeatherState::RoughSeasStorm => 3_u8,
    };
    hasher.update([tag]);
}

/// Feeds a [`HexVisibility`] tag byte into `hasher`.
fn hash_hex_visibility(hasher: &mut Sha256, visibility: HexVisibility) {
    let tag = match visibility {
        HexVisibility::Unseen => 0_u8,
        HexVisibility::Transient => 1_u8,
        HexVisibility::Persistent => 2_u8,
    };
    hasher.update([tag]);
}

/// Feeds a [`NationId`] into `hasher`.
fn hash_nation_id(hasher: &mut Sha256, nation: &NationId) {
    match nation {
        NationId::Major { id } => {
            hasher.update([0_u8]);
            hash_str(hasher, id.as_str());
        }
        NationId::Minor { id } => {
            hasher.update([1_u8]);
            hash_str(hasher, id.as_str());
        }
    }
}

/// Feeds an optional [`InitialAlignment`] into `hasher`.
fn hash_alignment(hasher: &mut Sha256, alignment: Option<InitialAlignment>) {
    match alignment {
        None => hasher.update([0_u8]),
        Some(value) => {
            hasher.update([1_u8]);
            hash_playable_side(hasher, value.side);
            hasher.update(value.bps.to_be_bytes());
        }
    }
}

/// Feeds a [`CommandableEntityRef`] into `hasher`.
fn hash_commandable_ref(hasher: &mut Sha256, entity_ref: &CommandableEntityRef) {
    match entity_ref {
        CommandableEntityRef::GroundUnit { id } => {
            hasher.update([0_u8]);
            hash_str(hasher, id.as_str());
        }
        CommandableEntityRef::PortShip { id } => {
            hasher.update([1_u8]);
            hash_str(hasher, id.as_str());
        }
        CommandableEntityRef::TaskForce { id } => {
            hasher.update([2_u8]);
            hash_str(hasher, id.as_str());
        }
        CommandableEntityRef::AirWing { id } => {
            hasher.update([3_u8]);
            hash_str(hasher, id.as_str());
        }
    }
}

/// Feeds a [`CommandNodeState`] into `hasher`.
fn hash_command_node_state(hasher: &mut Sha256, node_id: &str, node: &CommandNodeState) {
    hash_str(hasher, node_id);
    hash_str(hasher, node.major_power_id.as_str());
    match &node.parent {
        None => hasher.update([0_u8]),
        Some(parent) => {
            hasher.update([1_u8]);
            hash_str(hasher, parent.as_str());
        }
    }
    match node.kind {
        CommandNodeKind::NationalHighCommand => hasher.update([0_u8]),
        CommandNodeKind::TheaterBranchCommand => hasher.update([1_u8]),
        CommandNodeKind::FieldHq { hex } => {
            hasher.update([2_u8]);
            hash_coord(hasher, hex);
        }
    }
}

/// Feeds a [`ConvoyMissionAssignment`] into `hasher`.
fn hash_convoy_mission(hasher: &mut Sha256, mission: Option<&ConvoyMissionAssignment>) {
    match mission {
        None => hasher.update([0_u8]),
        Some(assignment) => {
            hasher.update([1_u8]);
            hash_str(hasher, assignment.route_id.as_str());
            let kind_tag = match assignment.mission {
                ActiveConvoyMissionKind::Raid => 0_u8,
                ActiveConvoyMissionKind::Escort => 1_u8,
            };
            hasher.update([kind_tag]);
        }
    }
}

/// Feeds an [`ActiveAirDirectiveKind`] tag byte into `hasher`.
fn hash_air_directive_kind(hasher: &mut Sha256, kind: ActiveAirDirectiveKind) {
    let tag = match kind {
        ActiveAirDirectiveKind::AirSuperiority => 0_u8,
        ActiveAirDirectiveKind::CloseAirSupport => 1_u8,
        ActiveAirDirectiveKind::Interdiction => 2_u8,
        ActiveAirDirectiveKind::StrategicBombing => 3_u8,
        ActiveAirDirectiveKind::ReconNavalPatrol => 4_u8,
    };
    hasher.update([tag]);
}

/// Feeds detailed ground unit fields into `hasher`.
fn hash_detailed_ground_unit(hasher: &mut Sha256, unit_id: &str, unit: &GroundUnitState) {
    hash_str(hasher, unit_id);
    hash_str(hasher, unit.unit_type_id.as_str());
    hash_nation_id(hasher, &unit.owner_nation);
    hash_str(hasher, unit.command_node_id.as_str());
    match &unit.location {
        GroundUnitLocation::LandHex { hex } => {
            hasher.update([0_u8]);
            hasher.update(hex.0.to_be_bytes());
        }
        GroundUnitLocation::Embarked { task_force_id } => {
            hasher.update([1_u8]);
            hash_str(hasher, task_force_id.as_str());
        }
    }
    hasher.update(unit.strength_bps.to_be_bytes());
    hasher.update(unit.veterancy.get().to_be_bytes());
    hasher.update([
        unit.entrenchment,
        unit.movement_points_remaining,
        unit.refit_tier,
    ]);
    hash_bool(hasher, unit.has_acted);
}

/// Feeds strictly allowlisted spotted ground unit fields into `hasher`.
fn hash_spotted_ground_unit(
    hasher: &mut Sha256,
    unit_id: &str,
    unit: &GroundUnitState,
    hex: HexId,
) {
    hash_str(hasher, unit_id);
    hash_str(hasher, unit.unit_type_id.as_str());
    hash_nation_id(hasher, &unit.owner_nation);
    hasher.update(hex.0.to_be_bytes());
    hasher.update(unit.strength_bps.to_be_bytes());
    hasher.update([unit.entrenchment]);
}

/// Feeds detailed port ship fields into `hasher`.
fn hash_detailed_port_ship(hasher: &mut Sha256, ship_id: &str, ship: &PortShipState) {
    hash_str(hasher, ship_id);
    hash_str(hasher, ship.unit_type_id.as_str());
    hash_nation_id(hasher, &ship.owner_nation);
    hash_str(hasher, ship.command_node_id.as_str());
    hasher.update(ship.port_hex.0.to_be_bytes());
    hasher.update(ship.hp_bps.to_be_bytes());
    hasher.update(ship.veterancy.get().to_be_bytes());
    hasher.update([ship.refit_tier]);
}

/// Feeds strictly allowlisted spotted port ship fields into `hasher`.
fn hash_spotted_port_ship(hasher: &mut Sha256, ship_id: &str, ship: &PortShipState) {
    hash_str(hasher, ship_id);
    hash_str(hasher, ship.unit_type_id.as_str());
    hash_nation_id(hasher, &ship.owner_nation);
    hasher.update(ship.port_hex.0.to_be_bytes());
    hasher.update(ship.hp_bps.to_be_bytes());
}

/// Feeds detailed task force fields into `hasher`.
fn hash_detailed_task_force(hasher: &mut Sha256, task_force_id: &str, task_force: &TaskForceState) {
    hash_str(hasher, task_force_id);
    hash_nation_id(hasher, &task_force.owner_nation);
    hash_str(hasher, task_force.command_node_id.as_str());
    hasher.update(task_force.sea_hex.0.to_be_bytes());
    let ship_count = u64::try_from(task_force.ships.len()).unwrap_or(u64::MAX);
    hasher.update(ship_count.to_be_bytes());
    for (ship_id, ship) in &task_force.ships {
        hash_str(hasher, ship_id.as_str());
        hash_str(hasher, ship.unit_type_id.as_str());
        hash_nation_id(hasher, &ship.owner_nation);
        hasher.update(ship.hp_bps.to_be_bytes());
        hasher.update(ship.veterancy.get().to_be_bytes());
        hasher.update([ship.refit_tier]);
    }
    let embarked_count = u64::try_from(task_force.embarked_ground_units.len()).unwrap_or(u64::MAX);
    hasher.update(embarked_count.to_be_bytes());
    for embarked_id in &task_force.embarked_ground_units {
        hash_str(hasher, embarked_id.as_str());
    }
    hash_convoy_mission(hasher, task_force.convoy_mission.as_ref());
    hasher.update([task_force.movement_points_remaining]);
    hash_bool(hasher, task_force.has_acted);
}

/// Feeds strictly allowlisted spotted task force fields into `hasher` (excludes cargo & mission).
fn hash_spotted_task_force(hasher: &mut Sha256, task_force_id: &str, task_force: &TaskForceState) {
    hash_str(hasher, task_force_id);
    hash_nation_id(hasher, &task_force.owner_nation);
    hasher.update(task_force.sea_hex.0.to_be_bytes());
    let ship_count = u64::try_from(task_force.ships.len()).unwrap_or(u64::MAX);
    hasher.update(ship_count.to_be_bytes());
    for (ship_id, ship) in &task_force.ships {
        hash_str(hasher, ship_id.as_str());
        hash_str(hasher, ship.unit_type_id.as_str());
        hash_nation_id(hasher, &ship.owner_nation);
        hasher.update(ship.hp_bps.to_be_bytes());
    }
}

/// Feeds detailed air wing fields into `hasher`.
fn hash_detailed_air_wing(hasher: &mut Sha256, wing_id: &str, air_wing: &AirWingState) {
    hash_str(hasher, wing_id);
    hash_str(hasher, air_wing.unit_type_id.as_str());
    hash_nation_id(hasher, &air_wing.owner_nation);
    hash_str(hasher, air_wing.command_node_id.as_str());
    hasher.update(air_wing.airfield_hex.0.to_be_bytes());
    hasher.update(air_wing.strength_bps.to_be_bytes());
    hasher.update(air_wing.veterancy.get().to_be_bytes());
    hasher.update([air_wing.refit_tier]);
    match &air_wing.directive {
        None => hasher.update([0_u8]),
        Some(active) => {
            hasher.update([1_u8]);
            hash_air_directive_kind(hasher, active.directive);
            hasher.update(active.target_hex.0.to_be_bytes());
            hasher.update([active.radius_hexes]);
        }
    }
    hash_bool(hasher, air_wing.has_acted);
}

/// Feeds strictly allowlisted spotted air wing fields into `hasher`.
fn hash_spotted_air_wing(hasher: &mut Sha256, wing_id: &str, air_wing: &AirWingState) {
    hash_str(hasher, wing_id);
    hash_str(hasher, air_wing.unit_type_id.as_str());
    hash_nation_id(hasher, &air_wing.owner_nation);
    hasher.update(air_wing.airfield_hex.0.to_be_bytes());
    hasher.update(air_wing.strength_bps.to_be_bytes());
}

/// Feeds fixed attachment fields into `hasher`.
fn hash_fixed_attachment(hasher: &mut Sha256, attachment: &FixedAttachmentState) {
    hash_str(hasher, attachment.id.as_str());
    hash_str(hasher, attachment.owner_power.as_str());
    hasher.update(attachment.hex.0.to_be_bytes());
    hasher.update([attachment.fort_bonus]);
    hasher.update(attachment.aa_rating.to_be_bytes());
    hasher.update(attachment.coastal_battery.to_be_bytes());
}

/// Feeds a [`CombatSupportInput`] into `hasher`.
fn hash_combat_support(hasher: &mut Sha256, support: &CombatSupportInput) {
    hasher.update(support.target_hex.0.to_be_bytes());
    hash_playable_side(hasher, support.attacker_side);
    hasher.update(support.cas_attack_bonus_bps.to_be_bytes());
    hasher.update(support.cas_defense_penalty_bps.to_be_bytes());
    hasher.update(support.shore_bombardment_attack_bonus_bps.to_be_bytes());
    hasher.update(support.shore_bombardment_defense_penalty_bps.to_be_bytes());
    let air_count = u64::try_from(support.supporting_air_wings.len()).unwrap_or(u64::MAX);
    hasher.update(air_count.to_be_bytes());
    for air_wing_id in &support.supporting_air_wings {
        hash_str(hasher, air_wing_id.as_str());
    }
    let tf_count = u64::try_from(support.supporting_task_forces.len()).unwrap_or(u64::MAX);
    hasher.update(tf_count.to_be_bytes());
    for task_force_id in &support.supporting_task_forces {
        hash_str(hasher, task_force_id.as_str());
    }
}

/// Feeds a [`PowerEconomyState`] into `hasher`.
fn hash_power_economy(hasher: &mut Sha256, state: &PowerEconomyState) {
    let material_count = u64::try_from(state.materials.len()).unwrap_or(u64::MAX);
    hasher.update(material_count.to_be_bytes());
    for (material_id, &amount) in &state.materials {
        hash_str(hasher, material_id.as_str());
        hasher.update(amount.to_be_bytes());
    }
    hasher.update(state.fuel.to_be_bytes());
    hasher.update(state.manpower.to_be_bytes());
    hasher.update(state.available_ic.to_be_bytes());
    hasher.update(state.last_ic_headroom_bps.to_be_bytes());
}

/// Feeds a [`ProductionQueueItem`] into `hasher`.
fn hash_production_item(hasher: &mut Sha256, item: &ProductionQueueItem) {
    hash_str(hasher, item.unit_type_id.as_str());
    hasher.update(item.target_hex.0.to_be_bytes());
    hash_str(hasher, item.command_node_id.as_str());
    hash_nation_id(hasher, &item.owner_nation);
    hasher.update(item.remaining_ic.to_be_bytes());
    hasher.update(item.total_ic.to_be_bytes());
}

/// Computes the canonical per-chunk dynamic SHA-256 digest for either faction mode
/// (`Some(visibility)`) or observer mode (`None`).
fn compute_chunk_digest(
    world: &WorldState,
    chunk_id: ChunkId,
    chunk_x: u16,
    chunk_y: u16,
    visibility: Option<&SideVisibility>,
) -> [u8; 32] {
    let scenario = world.static_scenario();
    let entities = world.entities();
    let viewing_side = visibility.map(SideVisibility::side_id);

    let mut hasher = Sha256::new();
    if viewing_side.is_some() {
        hasher.update(FACTION_CHUNK_DOMAIN);
    } else {
        hasher.update(OBSERVER_CHUNK_DOMAIN);
    }
    hasher.update(chunk_id.0.to_be_bytes());

    // 1. Dynamic hex states strictly inside this 16x16 chunk.
    let x_start = chunk_x.saturating_mul(CHUNK_SIZE);
    let x_end = x_start.saturating_add(CHUNK_SIZE).min(scenario.map_width());
    let y_start = chunk_y.saturating_mul(CHUNK_SIZE);
    let y_end = y_start
        .saturating_add(CHUNK_SIZE)
        .min(scenario.map_height());
    for row in y_start..y_end {
        for column in x_start..x_end {
            let coord = HexCoord::new(column, row);
            let Some(hex_id) = coord.checked_to_hex_id(scenario.map_width(), scenario.map_height())
            else {
                continue;
            };
            let Ok(dynamic_hex) = world.hex_dynamic(hex_id) else {
                continue;
            };
            hasher.update(hex_id.0.to_be_bytes());
            let hex_visibility =
                visibility.map_or(HexVisibility::Persistent, |vis| vis.visibility_of(hex_id));
            hash_hex_visibility(&mut hasher, hex_visibility);

            let owner_nation = dynamic_hex
                .owner
                .and_then(|slot| scenario.nation_for_slot(slot).ok());
            match owner_nation {
                None => hasher.update([0_u8]),
                Some(nation) => {
                    hasher.update([1_u8]);
                    hash_nation_id(&mut hasher, nation);
                }
            }

            let is_observer = viewing_side.is_none();
            let is_own_active = viewing_side.is_some_and(|side| {
                owner_nation.is_some_and(|nation| is_nation_active_on_side(world, nation, side))
            });
            let show_supply = is_observer || is_own_active;
            let show_visible = is_observer || is_own_active || hex_visibility.is_visible();

            if show_supply {
                hasher.update([1_u8]);
                hasher.update(dynamic_hex.supply_level.to_be_bytes());
            } else {
                hasher.update([0_u8]);
            }

            if show_visible {
                hasher.update([1_u8]);
                hasher.update(dynamic_hex.infra_damage.to_be_bytes());
                hasher.update(dynamic_hex.air_interdiction.to_be_bytes());
                hasher.update([dynamic_hex.fort_level]);
                hasher.update(dynamic_hex.civilian_factories.to_be_bytes());
                hasher.update(dynamic_hex.military_factories.to_be_bytes());
                hash_bool(&mut hasher, dynamic_hex.mine_developed);
            } else {
                hasher.update([0_u8]);
            }
        }
    }

    // 2. Intersecting weather states and allowlisted convoy route interdiction.
    if let Some(static_chunk) = scenario.static_chunk_ref(chunk_id) {
        hasher.update(b"W");
        for zone_id in static_chunk.weather_zones {
            if let Some(&weather_state) = world.diplomacy_weather().weather_zones.get(zone_id) {
                hash_str(&mut hasher, zone_id.as_str());
                hash_weather_state(&mut hasher, weather_state);
            }
        }
        hasher.update(b"C");
        for route_id in static_chunk.convoy_routes {
            if let Some(route_def) = scenario.convoy_routes().get(route_id) {
                let include = viewing_side
                    .is_none_or(|side| is_power_on_side(world, &route_def.sender, side));
                if include {
                    let interdiction = world
                        .economy()
                        .convoy_interdiction_bps
                        .get(route_id)
                        .copied()
                        .unwrap_or(0);
                    hash_str(&mut hasher, route_id.as_str());
                    hasher.update(interdiction.to_be_bytes());
                }
            }
        }
    }

    // 3. Dynamic entities & command links streamed directly from `DynamicChunkRef`.
    if let Some(dynamic_chunk) = world.dynamic_chunk(chunk_id) {
        hasher.update(b"G");
        for unit_id in dynamic_chunk.ground_units {
            let Some(unit) = entities.ground_units.get(unit_id) else {
                continue;
            };
            let GroundUnitLocation::LandHex { hex } = unit.location else {
                continue;
            };
            match (viewing_side, visibility) {
                (None, _) => {
                    hasher.update([1_u8]);
                    hash_detailed_ground_unit(&mut hasher, unit_id.as_str(), unit);
                }
                (Some(side), Some(vis)) => {
                    if is_nation_active_on_side(world, &unit.owner_nation, side) {
                        hasher.update([1_u8]);
                        hash_detailed_ground_unit(&mut hasher, unit_id.as_str(), unit);
                    } else if is_non_friendly_active_nation(world, &unit.owner_nation, side)
                        && vis.is_visible(hex)
                    {
                        hasher.update([2_u8]);
                        hash_spotted_ground_unit(&mut hasher, unit_id.as_str(), unit, hex);
                    }
                }
                _ => {}
            }
        }

        hasher.update(b"P");
        for ship_id in dynamic_chunk.port_ships {
            let Some(ship) = entities.port_ships.get(ship_id) else {
                continue;
            };
            match (viewing_side, visibility) {
                (None, _) => {
                    hasher.update([1_u8]);
                    hash_detailed_port_ship(&mut hasher, ship_id.as_str(), ship);
                }
                (Some(side), Some(vis)) => {
                    if is_nation_active_on_side(world, &ship.owner_nation, side) {
                        hasher.update([1_u8]);
                        hash_detailed_port_ship(&mut hasher, ship_id.as_str(), ship);
                    } else if is_non_friendly_active_nation(world, &ship.owner_nation, side)
                        && vis.is_visible(ship.port_hex)
                    {
                        hasher.update([2_u8]);
                        hash_spotted_port_ship(&mut hasher, ship_id.as_str(), ship);
                    }
                }
                _ => {}
            }
        }

        hasher.update(b"T");
        for task_force_id in dynamic_chunk.task_forces {
            let Some(task_force) = entities.task_forces.get(task_force_id) else {
                continue;
            };
            match (viewing_side, visibility) {
                (None, _) => {
                    hasher.update([1_u8]);
                    hash_detailed_task_force(&mut hasher, task_force_id.as_str(), task_force);
                }
                (Some(side), Some(vis)) => {
                    if is_nation_active_on_side(world, &task_force.owner_nation, side) {
                        hasher.update([1_u8]);
                        hash_detailed_task_force(&mut hasher, task_force_id.as_str(), task_force);
                    } else if is_non_friendly_active_nation(world, &task_force.owner_nation, side)
                        && vis.is_visible(task_force.sea_hex)
                    {
                        hasher.update([2_u8]);
                        hash_spotted_task_force(&mut hasher, task_force_id.as_str(), task_force);
                    }
                }
                _ => {}
            }
        }

        hasher.update(b"A");
        for air_wing_id in dynamic_chunk.air_wings {
            let Some(air_wing) = entities.air_wings.get(air_wing_id) else {
                continue;
            };
            match (viewing_side, visibility) {
                (None, _) => {
                    hasher.update([1_u8]);
                    hash_detailed_air_wing(&mut hasher, air_wing_id.as_str(), air_wing);
                }
                (Some(side), Some(vis)) => {
                    if is_nation_active_on_side(world, &air_wing.owner_nation, side) {
                        hasher.update([1_u8]);
                        hash_detailed_air_wing(&mut hasher, air_wing_id.as_str(), air_wing);
                    } else if is_non_friendly_active_nation(world, &air_wing.owner_nation, side)
                        && vis.is_visible(air_wing.airfield_hex)
                    {
                        hasher.update([2_u8]);
                        hash_spotted_air_wing(&mut hasher, air_wing_id.as_str(), air_wing);
                    }
                }
                _ => {}
            }
        }

        hasher.update(b"H");
        for node_id in dynamic_chunk.field_hqs {
            let Some(node) = entities.command_nodes.get(node_id) else {
                continue;
            };
            let CommandNodeKind::FieldHq { hex } = node.kind else {
                continue;
            };
            match (viewing_side, visibility) {
                (None, _) => {
                    hasher.update([1_u8]);
                    hash_command_node_state(&mut hasher, node_id.as_str(), node);
                }
                (Some(side), Some(vis)) => {
                    if is_power_active_on_side(world, &node.major_power_id, side) {
                        hasher.update([1_u8]);
                        hash_command_node_state(&mut hasher, node_id.as_str(), node);
                    } else if is_non_friendly_active_power(world, &node.major_power_id, side)
                        && let Ok(hex_id) = scenario.hex_id(hex)
                        && vis.is_visible(hex_id)
                    {
                        hasher.update([2_u8]);
                        hash_str(&mut hasher, node_id.as_str());
                        hash_str(&mut hasher, node.major_power_id.as_str());
                        hash_coord(&mut hasher, hex);
                    }
                }
                _ => {}
            }
        }

        hasher.update(b"F");
        for attachment_id in dynamic_chunk.fixed_attachments {
            let Some(attachment) = entities.fixed_attachments.get(attachment_id) else {
                continue;
            };
            match (viewing_side, visibility) {
                (None, _) => {
                    hasher.update([1_u8]);
                    hash_fixed_attachment(&mut hasher, attachment);
                }
                (Some(side), Some(vis)) => {
                    if is_power_active_on_side(world, &attachment.owner_power, side) {
                        hasher.update([1_u8]);
                        hash_fixed_attachment(&mut hasher, attachment);
                    } else if is_non_friendly_active_power(world, &attachment.owner_power, side)
                        && vis.is_visible(attachment.hex)
                    {
                        hasher.update([2_u8]);
                        hash_fixed_attachment(&mut hasher, attachment);
                    }
                }
                _ => {}
            }
        }

        hasher.update(b"L");
        for link in dynamic_chunk.command_links {
            if let Ok(Some(projected)) = project_command_link(world, link, viewing_side) {
                hash_str(&mut hasher, projected.hq_id.as_str());
                hash_coord(&mut hasher, projected.hq_hex);
                hash_commandable_ref(&mut hasher, &projected.subordinate);
                hash_coord(&mut hasher, projected.subordinate_hex);
            }
        }
    }

    hasher.finalize().into()
}

/// Computes all per-chunk dynamic SHA-256 digests in row-major order for faction (`Some`) or
/// observer (`None`) mode.
pub(crate) fn compute_all_chunk_digests(
    world: &WorldState,
    visibility: Option<&SideVisibility>,
) -> Vec<[u8; 32]> {
    let scenario = world.static_scenario();
    let chunk_cols = scenario.chunk_cols();
    let chunk_rows = scenario.chunk_rows();
    let total_chunks = usize::from(chunk_cols) * usize::from(chunk_rows);
    let mut digests = Vec::with_capacity(total_chunks);

    for chunk_y in 0..chunk_rows {
        for chunk_x in 0..chunk_cols {
            let chunk_id = ChunkId(u32::from(chunk_y) * u32::from(chunk_cols) + u32::from(chunk_x));
            digests.push(compute_chunk_digest(
                world, chunk_id, chunk_x, chunk_y, visibility,
            ));
        }
    }

    digests
}

/// Computes the canonical non-chunk header/economy/diplomacy/embarked SHA-256 digest for faction
/// (`Some(side)`) or unmasked observer (`None`) mode.
pub(crate) fn compute_header_digest(world: &WorldState, viewing_side: Option<&SideId>) -> [u8; 32] {
    let scenario = world.static_scenario();
    let turn_meta = world.turn_meta();
    let diplomacy = world.diplomacy_weather();
    let economy = world.economy();
    let entities = world.entities();

    let mut hasher = Sha256::new();
    if viewing_side.is_some() {
        hasher.update(FACTION_HEADER_DOMAIN);
    } else {
        hasher.update(OBSERVER_HEADER_DOMAIN);
    }

    // 1. Public turn header (excluding action_seq, next_entity_seq, match_seed).
    hasher.update(turn_meta.turn.to_be_bytes());
    hash_playable_side(&mut hasher, turn_meta.active_side);
    hash_str(&mut hasher, turn_meta.active_power.as_str());
    match turn_meta.victor {
        None => hasher.update([0_u8]),
        Some(victor) => {
            hasher.update([1_u8]);
            hash_playable_side(&mut hasher, victor);
        }
    }

    // 2. Public weather zones.
    hasher.update(b"W");
    for (zone_id, &state) in &diplomacy.weather_zones {
        hash_str(&mut hasher, zone_id.as_str());
        hash_weather_state(&mut hasher, state);
    }

    // 3. Diplomacy (public + own-side private fields).
    hasher.update(b"D");
    for (power_id, power) in &diplomacy.major_powers {
        hash_str(&mut hasher, power_id.as_str());
        hash_str(&mut hasher, power.side_id.as_str());
        hash_bool(&mut hasher, power.belligerent);
        hash_bool(&mut hasher, power.capitulated);
        hasher.update(power.capital_hex.0.to_be_bytes());
        let include_private = viewing_side.is_none_or(|side| &power.side_id == side);
        if include_private {
            hasher.update([1_u8]);
            hasher.update(power.morale_bps.to_be_bytes());
            hasher.update(power.mobilization_bps.to_be_bytes());
        } else {
            hasher.update([0_u8]);
        }
    }
    for (minor_id, minor) in &diplomacy.minor_nations {
        hash_str(&mut hasher, minor_id.as_str());
        hash_str(&mut hasher, minor.side_id.as_str());
        match &minor.controlling_major_power {
            None => hasher.update([0_u8]),
            Some(controller) => {
                hasher.update([1_u8]);
                hash_str(&mut hasher, controller.as_str());
            }
        }
        hash_bool(&mut hasher, minor.belligerent);
        hash_bool(&mut hasher, minor.capitulated);
        hash_bool(&mut hasher, minor.spawned);
        hash_alignment(&mut hasher, minor.alignment);
        hasher.update(minor.capital_hex.0.to_be_bytes());
        let include_private = viewing_side.is_none_or(|side| &minor.side_id == side);
        if include_private {
            hasher.update([1_u8]);
            match &minor.default_command_node_id {
                None => hasher.update([0_u8]),
                Some(node_id) => {
                    hasher.update([1_u8]);
                    hash_str(&mut hasher, node_id.as_str());
                }
            }
            hasher.update(minor.morale_bps.to_be_bytes());
            hasher.update(minor.mobilization_bps.to_be_bytes());
        } else {
            hasher.update([0_u8]);
        }
    }
    hasher.update(b"P");
    for (event_id, power_id) in &diplomacy.pending_decisions {
        if viewing_side.is_none_or(|side| is_power_on_side(world, power_id, side)) {
            hash_str(&mut hasher, event_id.as_str());
            hash_str(&mut hasher, power_id.as_str());
        }
    }

    // Observer-only event/decision-flag tracking.
    if viewing_side.is_none() {
        hasher.update(b"O");
        for event_id in &diplomacy.fired_one_shot_events {
            hash_str(&mut hasher, event_id.as_str());
        }
        for (flag, &value) in &diplomacy.decision_flags {
            hash_str(&mut hasher, flag);
            hash_bool(&mut hasher, value);
        }
    }

    // 4. Economy (own side or all sides in observer mode).
    hasher.update(b"E");
    let include_power = |power_id: &sim_core::MajorPowerId| {
        viewing_side.is_none_or(|side| is_power_on_side(world, power_id, side))
    };
    for (power_id, stockpile) in &economy.stockpiles {
        if include_power(power_id) {
            hash_str(&mut hasher, power_id.as_str());
            hash_power_economy(&mut hasher, stockpile);
        }
    }
    hasher.update(b"U");
    for (power_id, tracks) in &economy.unlocked_tech_tier {
        if include_power(power_id) {
            hash_str(&mut hasher, power_id.as_str());
            for (track_id, &tier) in tracks {
                hash_str(&mut hasher, track_id.as_str());
                hasher.update([tier]);
            }
        }
    }
    hasher.update(b"R");
    for (power_id, tracks) in &economy.tech_progress_ic {
        if include_power(power_id) {
            hash_str(&mut hasher, power_id.as_str());
            for (track_id, &progress) in tracks {
                hash_str(&mut hasher, track_id.as_str());
                hasher.update(progress.to_be_bytes());
            }
        }
    }
    hasher.update(b"Q");
    for (power_id, queue) in &economy.production_queue {
        if include_power(power_id) {
            hash_str(&mut hasher, power_id.as_str());
            let queue_len = u64::try_from(queue.len()).unwrap_or(u64::MAX);
            hasher.update(queue_len.to_be_bytes());
            for item in queue {
                hash_production_item(&mut hasher, item);
            }
        }
    }
    hasher.update(b"I");
    for (route_id, &interdiction_bps) in &economy.convoy_interdiction_bps {
        let include_route = viewing_side.is_none_or(|side| {
            scenario
                .convoy_routes()
                .get(route_id)
                .is_some_and(|route| is_power_on_side(world, &route.sender, side))
        });
        if include_route {
            hash_str(&mut hasher, route_id.as_str());
            hasher.update(interdiction_bps.to_be_bytes());
        }
    }

    // 5. Combat support (own attacker_side in faction mode, always in observer mode).
    hasher.update(b"S");
    if let Some(support) = turn_meta.combat_support.as_ref() {
        let include_support = viewing_side
            .is_none_or(|side| playable_side_for_id(world, side) == Some(support.attacker_side));
        if include_support {
            hasher.update([1_u8]);
            hash_combat_support(&mut hasher, support);
        } else {
            hasher.update([0_u8]);
        }
    } else {
        hasher.update([0_u8]);
    }

    // 6. Non-hex command nodes (or all command nodes in observer mode).
    hasher.update(b"N");
    for (node_id, node) in &entities.command_nodes {
        match viewing_side {
            None => hash_command_node_state(&mut hasher, node_id.as_str(), node),
            Some(side) => {
                if !matches!(node.kind, CommandNodeKind::FieldHq { .. })
                    && is_power_active_on_side(world, &node.major_power_id, side)
                {
                    hash_command_node_state(&mut hasher, node_id.as_str(), node);
                }
            }
        }
    }

    // 7. Embarked ground units (own active in faction mode, all embarked in observer mode).
    hasher.update(b"M");
    for (unit_id, unit) in &entities.ground_units {
        if !matches!(unit.location, GroundUnitLocation::Embarked { .. }) {
            continue;
        }
        let include = viewing_side
            .is_none_or(|side| is_nation_active_on_side(world, &unit.owner_nation, side));
        if include {
            hash_detailed_ground_unit(&mut hasher, unit_id.as_str(), unit);
        }
    }

    hasher.finalize().into()
}

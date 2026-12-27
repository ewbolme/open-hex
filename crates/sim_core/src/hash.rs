//! Canonical binary SHA-256 framing primitives and authoritative [`WorldStateHash`] computation
//! (`design.md` §2.4.2–§2.4.3, `CINV-1`, `RSK-074`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingId, AttachmentId, CommandNodeId, CommandNodeKind, HexCoord, HexId, MajorPowerId,
    NationId, PlayableSide, RoleArchetype, RoleBindingDef, RoleId, ShipId, TaskForceId, UnitId,
    WeatherState,
};
use sha2::{Digest, Sha256};

use crate::math::WorldStateHash;
use crate::state::WorldState;
use crate::types::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState, CommandNodeState,
    FixedAttachmentState, GroundUnitLocation, GroundUnitState, PortShipState, TaskForceState,
};

/// Domain separator for canonical `WorldStateHash` computation (`design.md` §2.4.2).
const WORLD_STATE_HASH_DOMAIN: &[u8] = b"open-hex:world-state:v1\0";

/// Writes a panic-free `u32` big-endian length prefix into `hasher`.
pub(crate) fn write_len(hasher: &mut Sha256, count: usize) {
    let length = u32::try_from(count).unwrap_or(u32::MAX);
    hasher.update(length.to_be_bytes());
}

/// Writes a big-endian `u32` byte-length prefix followed by raw UTF-8 bytes into `hasher`.
pub(crate) fn write_str(hasher: &mut Sha256, text: &str) {
    write_len(hasher, text.len());
    hasher.update(text.as_bytes());
}

/// Writes a `bool` as `0u8` (`false`) or `1u8` (`true`).
fn write_bool(hasher: &mut Sha256, value: bool) {
    hasher.update([u8::from(value)]);
}

/// Writes an `Option<T>` as `0u8` (`None`) or `1u8 || T` (`Some`).
fn write_option<T>(hasher: &mut Sha256, option: Option<&T>, encode: impl FnOnce(&mut Sha256, &T)) {
    match option {
        None => hasher.update([0u8]),
        Some(inner) => {
            hasher.update([1u8]);
            encode(hasher, inner);
        }
    }
}

/// Writes a [`HexId`] as big-endian `u32`.
pub(crate) fn write_hex_id(hasher: &mut Sha256, hex: HexId) {
    hasher.update(hex.0.to_be_bytes());
}

/// Writes a [`HexCoord`] as big-endian `(x: u16, y: u16)`.
fn write_hex_coord(hasher: &mut Sha256, coord: HexCoord) {
    hasher.update(coord.x.to_be_bytes());
    hasher.update(coord.y.to_be_bytes());
}

/// Writes a [`PlayableSide`] pinned `u8` discriminant (`Allies=0`, `Axis=1`).
fn write_playable_side(hasher: &mut Sha256, side: PlayableSide) {
    let tag = match side {
        PlayableSide::Allies => 0u8,
        PlayableSide::Axis => 1u8,
    };
    hasher.update([tag]);
}

/// Writes a [`NationId`] pinned `u8` discriminant (`Major=0`, `Minor=1`) and length-prefixed slug.
fn write_nation_id(hasher: &mut Sha256, nation: &NationId) {
    match nation {
        NationId::Major { id } => {
            hasher.update([0u8]);
            write_str(hasher, id.as_str());
        }
        NationId::Minor { id } => {
            hasher.update([1u8]);
            write_str(hasher, id.as_str());
        }
    }
}

/// Writes a [`CommandNodeKind`] pinned `u8` discriminant and optional `FieldHq` coordinate.
fn write_command_node_kind(hasher: &mut Sha256, kind: CommandNodeKind) {
    match kind {
        CommandNodeKind::NationalHighCommand => hasher.update([0u8]),
        CommandNodeKind::TheaterBranchCommand => hasher.update([1u8]),
        CommandNodeKind::FieldHq { hex } => {
            hasher.update([2u8]);
            write_hex_coord(hasher, hex);
        }
    }
}

/// Writes a [`RoleArchetype`] pinned `u8` discriminant.
fn write_role_archetype(hasher: &mut Sha256, archetype: RoleArchetype) {
    let tag = match archetype {
        RoleArchetype::CivilianLeadership => 0u8,
        RoleArchetype::IntelligenceOffice => 1u8,
        RoleArchetype::HighCommand => 2u8,
        RoleArchetype::TheaterBranchCommander => 3u8,
    };
    hasher.update([tag]);
}

/// Writes a [`GroundUnitLocation`] pinned `u8` discriminant and payload.
fn write_ground_location(hasher: &mut Sha256, location: &GroundUnitLocation) {
    match location {
        GroundUnitLocation::LandHex { hex } => {
            hasher.update([0u8]);
            write_hex_id(hasher, *hex);
        }
        GroundUnitLocation::Embarked { task_force_id } => {
            hasher.update([1u8]);
            write_str(hasher, task_force_id.as_str());
        }
    }
}

/// Writes an [`ActiveConvoyMissionKind`] pinned `u8` discriminant.
fn write_convoy_mission_kind(hasher: &mut Sha256, mission: ActiveConvoyMissionKind) {
    let tag = match mission {
        ActiveConvoyMissionKind::Raid => 0u8,
        ActiveConvoyMissionKind::Escort => 1u8,
    };
    hasher.update([tag]);
}

/// Writes an [`ActiveAirDirectiveKind`] pinned `u8` discriminant.
fn write_air_directive_kind(hasher: &mut Sha256, directive: ActiveAirDirectiveKind) {
    let tag = match directive {
        ActiveAirDirectiveKind::AirSuperiority => 0u8,
        ActiveAirDirectiveKind::CloseAirSupport => 1u8,
        ActiveAirDirectiveKind::Interdiction => 2u8,
        ActiveAirDirectiveKind::StrategicBombing => 3u8,
        ActiveAirDirectiveKind::ReconNavalPatrol => 4u8,
    };
    hasher.update([tag]);
}

/// Writes a [`WeatherState`] pinned `u8` discriminant.
fn write_weather_state(hasher: &mut Sha256, weather: WeatherState) {
    let tag = match weather {
        WeatherState::Clear => 0u8,
        WeatherState::MudRain => 1u8,
        WeatherState::SnowBlizzard => 2u8,
        WeatherState::RoughSeasStorm => 3u8,
    };
    hasher.update([tag]);
}

/// Writes a `BTreeSet<T>` using `u32_be(len)` followed by each encoded element.
fn write_set<T>(hasher: &mut Sha256, set: &BTreeSet<T>, encode: impl Fn(&mut Sha256, &T)) {
    write_len(hasher, set.len());
    for item in set {
        encode(hasher, item);
    }
}

/// Writes a `BTreeMap<K, V>` using `u32_be(len)` followed by each encoded `(key, value)` pair.
fn write_map<K, V>(
    hasher: &mut Sha256,
    map: &BTreeMap<K, V>,
    encode_key: impl Fn(&mut Sha256, &K),
    encode_value: impl Fn(&mut Sha256, &V),
) {
    write_len(hasher, map.len());
    for (key, value) in map {
        encode_key(hasher, key);
        encode_value(hasher, value);
    }
}

/// Streams `TurnMetaState` fields into `hasher` in declaration order.
fn hash_turn_meta(hasher: &mut Sha256, state: &WorldState) {
    let turn_meta = state.turn_meta();
    hasher.update(turn_meta.match_seed.to_be_bytes());
    hasher.update(turn_meta.turn.to_be_bytes());
    write_playable_side(hasher, turn_meta.active_side);
    write_str(hasher, turn_meta.active_power.as_str());
    hasher.update(turn_meta.action_seq.to_be_bytes());
    hasher.update(turn_meta.next_entity_seq.to_be_bytes());
    write_option(hasher, turn_meta.victor.as_ref(), |hash, &side| {
        write_playable_side(hash, side);
    });
    write_option(
        hasher,
        turn_meta.combat_support.as_ref(),
        |hash, support| {
            write_hex_id(hash, support.target_hex);
            write_playable_side(hash, support.attacker_side);
            hash.update(support.cas_attack_bonus_bps.to_be_bytes());
            hash.update(support.cas_defense_penalty_bps.to_be_bytes());
            hash.update(support.shore_bombardment_attack_bonus_bps.to_be_bytes());
            hash.update(support.shore_bombardment_defense_penalty_bps.to_be_bytes());
            write_set(hash, &support.supporting_air_wings, |inner, wing_id| {
                write_str(inner, wing_id.as_str());
            });
            write_set(
                hash,
                &support.supporting_task_forces,
                |inner, task_force| write_str(inner, task_force.as_str()),
            );
        },
    );
}

/// Streams dense `HexDynamicState` arena resolving `Option<NationSlot>` to canonical `Option<NationId>`.
fn hash_hexes(hasher: &mut Sha256, state: &WorldState) {
    let hexes = state.hexes();
    write_len(hasher, hexes.len());
    for hex_state in hexes {
        let resolved_owner = hex_state
            .owner
            .and_then(|slot| state.nation_for_slot(slot).ok());
        write_option(hasher, resolved_owner, |hash, nation| {
            write_nation_id(hash, nation);
        });
        hasher.update(hex_state.supply_level.to_be_bytes());
        hasher.update(hex_state.infra_damage.to_be_bytes());
        hasher.update(hex_state.air_interdiction.to_be_bytes());
        hasher.update(hex_state.fort_level.to_be_bytes());
        hasher.update(hex_state.civilian_factories.to_be_bytes());
        hasher.update(hex_state.military_factories.to_be_bytes());
        write_bool(hasher, hex_state.mine_developed);
    }
}

/// Streams `EntityState::command_nodes` into `hasher`.
fn hash_command_nodes(
    hasher: &mut Sha256,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
) {
    write_map(
        hasher,
        command_nodes,
        |hash, node_id| write_str(hash, node_id.as_str()),
        |hash, node| {
            write_str(hash, node.major_power_id.as_str());
            write_option(hash, node.parent.as_ref(), |inner, parent_id| {
                write_str(inner, parent_id.as_str());
            });
            write_command_node_kind(hash, node.kind);
        },
    );
}

/// Streams `EntityState::power_roles` into `hasher`.
fn hash_power_roles(
    hasher: &mut Sha256,
    power_roles: &BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>,
) {
    write_map(
        hasher,
        power_roles,
        |hash, power_id| write_str(hash, power_id.as_str()),
        |hash, roles| {
            write_map(
                hash,
                roles,
                |inner, role_id| write_str(inner, role_id.as_str()),
                |inner, binding| {
                    write_role_archetype(inner, binding.archetype);
                    write_str(inner, binding.command_node_id.as_str());
                },
            );
        },
    );
}

/// Streams `EntityState::ground_units` into `hasher`.
fn hash_ground_units(hasher: &mut Sha256, ground_units: &BTreeMap<UnitId, GroundUnitState>) {
    write_map(
        hasher,
        ground_units,
        |hash, unit_id| write_str(hash, unit_id.as_str()),
        |hash, unit| {
            write_str(hash, unit.unit_type_id.as_str());
            write_nation_id(hash, &unit.owner_nation);
            write_str(hash, unit.command_node_id.as_str());
            write_ground_location(hash, &unit.location);
            hash.update(unit.strength_bps.to_be_bytes());
            hash.update(unit.veterancy.get().to_be_bytes());
            hash.update(unit.entrenchment.to_be_bytes());
            hash.update(unit.movement_points_remaining.to_be_bytes());
            write_bool(hash, unit.has_acted);
            hash.update(unit.refit_tier.to_be_bytes());
        },
    );
}

/// Streams `EntityState::port_ships` into `hasher`.
fn hash_port_ships(hasher: &mut Sha256, port_ships: &BTreeMap<ShipId, PortShipState>) {
    write_map(
        hasher,
        port_ships,
        |hash, ship_id| write_str(hash, ship_id.as_str()),
        |hash, ship| {
            write_str(hash, ship.unit_type_id.as_str());
            write_nation_id(hash, &ship.owner_nation);
            write_str(hash, ship.command_node_id.as_str());
            write_hex_id(hash, ship.port_hex);
            hash.update(ship.hp_bps.to_be_bytes());
            hash.update(ship.veterancy.get().to_be_bytes());
            hash.update(ship.refit_tier.to_be_bytes());
        },
    );
}

/// Streams `EntityState::task_forces` into `hasher`.
fn hash_task_forces(hasher: &mut Sha256, task_forces: &BTreeMap<TaskForceId, TaskForceState>) {
    write_map(
        hasher,
        task_forces,
        |hash, task_force_id| write_str(hash, task_force_id.as_str()),
        |hash, task_force| {
            write_nation_id(hash, &task_force.owner_nation);
            write_str(hash, task_force.command_node_id.as_str());
            write_hex_id(hash, task_force.sea_hex);
            write_map(
                hash,
                &task_force.ships,
                |inner, ship_id| write_str(inner, ship_id.as_str()),
                |inner, record| {
                    write_str(inner, record.unit_type_id.as_str());
                    write_nation_id(inner, &record.owner_nation);
                    inner.update(record.hp_bps.to_be_bytes());
                    inner.update(record.veterancy.get().to_be_bytes());
                    inner.update(record.refit_tier.to_be_bytes());
                },
            );
            write_set(hash, &task_force.embarked_ground_units, |inner, unit_id| {
                write_str(inner, unit_id.as_str());
            });
            write_option(
                hash,
                task_force.convoy_mission.as_ref(),
                |inner, mission| {
                    write_str(inner, mission.route_id.as_str());
                    write_convoy_mission_kind(inner, mission.mission);
                },
            );
            hash.update(task_force.movement_points_remaining.to_be_bytes());
            write_bool(hash, task_force.has_acted);
        },
    );
}

/// Streams `EntityState::air_wings` into `hasher`.
fn hash_air_wings(hasher: &mut Sha256, air_wings: &BTreeMap<AirWingId, AirWingState>) {
    write_map(
        hasher,
        air_wings,
        |hash, wing_id| write_str(hash, wing_id.as_str()),
        |hash, air_wing| {
            write_str(hash, air_wing.unit_type_id.as_str());
            write_nation_id(hash, &air_wing.owner_nation);
            write_str(hash, air_wing.command_node_id.as_str());
            write_hex_id(hash, air_wing.airfield_hex);
            hash.update(air_wing.strength_bps.to_be_bytes());
            hash.update(air_wing.veterancy.get().to_be_bytes());
            hash.update(air_wing.refit_tier.to_be_bytes());
            write_option(hash, air_wing.directive.as_ref(), |inner, directive| {
                write_air_directive_kind(inner, directive.directive);
                write_hex_id(inner, directive.target_hex);
                inner.update(directive.radius_hexes.to_be_bytes());
            });
            write_bool(hash, air_wing.has_acted);
        },
    );
}

/// Streams `EntityState::fixed_attachments` into `hasher`.
fn hash_fixed_attachments(
    hasher: &mut Sha256,
    fixed_attachments: &BTreeMap<AttachmentId, FixedAttachmentState>,
) {
    write_map(
        hasher,
        fixed_attachments,
        |hash, attachment_id| write_str(hash, attachment_id.as_str()),
        |hash, attachment| {
            write_str(hash, attachment.id.as_str());
            write_str(hash, attachment.owner_power.as_str());
            write_hex_id(hash, attachment.hex);
            hash.update(attachment.fort_bonus.to_be_bytes());
            hash.update(attachment.aa_rating.to_be_bytes());
            hash.update(attachment.coastal_battery.to_be_bytes());
        },
    );
}

/// Streams canonical `EntityState` maps (including `power_roles`, excluding derived caches).
fn hash_entities(hasher: &mut Sha256, state: &WorldState) {
    let entities = state.entities();
    hash_command_nodes(hasher, &entities.command_nodes);
    hash_power_roles(hasher, &entities.power_roles);
    hash_ground_units(hasher, &entities.ground_units);
    hash_port_ships(hasher, &entities.port_ships);
    hash_task_forces(hasher, &entities.task_forces);
    hash_air_wings(hasher, &entities.air_wings);
    hash_fixed_attachments(hasher, &entities.fixed_attachments);
}

/// Streams canonical `EconomyState` maps into `hasher`.
fn hash_economy(hasher: &mut Sha256, state: &WorldState) {
    let economy = state.economy();
    write_map(
        hasher,
        &economy.stockpiles,
        |hash, power_id| write_str(hash, power_id.as_str()),
        |hash, power_economy| {
            write_map(
                hash,
                &power_economy.materials,
                |inner, material_id| write_str(inner, material_id.as_str()),
                |inner, &amount| inner.update(amount.to_be_bytes()),
            );
            hash.update(power_economy.fuel.to_be_bytes());
            hash.update(power_economy.manpower.to_be_bytes());
            hash.update(power_economy.available_ic.to_be_bytes());
            hash.update(power_economy.last_ic_headroom_bps.to_be_bytes());
        },
    );
    write_map(
        hasher,
        &economy.unlocked_tech_tier,
        |hash, power_id| write_str(hash, power_id.as_str()),
        |hash, tracks| {
            write_map(
                hash,
                tracks,
                |inner, track_id| write_str(inner, track_id.as_str()),
                |inner, &tier| inner.update(tier.to_be_bytes()),
            );
        },
    );
    write_map(
        hasher,
        &economy.tech_progress_ic,
        |hash, power_id| write_str(hash, power_id.as_str()),
        |hash, tracks| {
            write_map(
                hash,
                tracks,
                |inner, track_id| write_str(inner, track_id.as_str()),
                |inner, &progress| inner.update(progress.to_be_bytes()),
            );
        },
    );
    write_map(
        hasher,
        &economy.production_queue,
        |hash, power_id| write_str(hash, power_id.as_str()),
        |hash, items| {
            write_len(hash, items.len());
            for item in items {
                write_str(hash, item.unit_type_id.as_str());
                write_hex_id(hash, item.target_hex);
                write_str(hash, item.command_node_id.as_str());
                write_nation_id(hash, &item.owner_nation);
                hash.update(item.remaining_ic.to_be_bytes());
                hash.update(item.total_ic.to_be_bytes());
            }
        },
    );
    write_map(
        hasher,
        &economy.convoy_interdiction_bps,
        |hash, route_id| write_str(hash, route_id.as_str()),
        |hash, &interdiction_bps| hash.update(interdiction_bps.to_be_bytes()),
    );
}

/// Streams canonical `DiplomacyWeatherState` maps into `hasher`.
fn hash_diplomacy_weather(hasher: &mut Sha256, state: &WorldState) {
    let diplomacy = state.diplomacy_weather();
    write_map(
        hasher,
        &diplomacy.major_powers,
        |hash, power_id| write_str(hash, power_id.as_str()),
        |hash, power| {
            write_str(hash, power.side_id.as_str());
            write_bool(hash, power.belligerent);
            write_bool(hash, power.capitulated);
            hash.update(power.morale_bps.to_be_bytes());
            hash.update(power.mobilization_bps.to_be_bytes());
            write_hex_id(hash, power.capital_hex);
        },
    );
    write_map(
        hasher,
        &diplomacy.minor_nations,
        |hash, minor_id| write_str(hash, minor_id.as_str()),
        |hash, minor| {
            write_str(hash, minor.side_id.as_str());
            write_option(
                hash,
                minor.controlling_major_power.as_ref(),
                |inner, controller| write_str(inner, controller.as_str()),
            );
            write_option(
                hash,
                minor.default_command_node_id.as_ref(),
                |inner, node_id| write_str(inner, node_id.as_str()),
            );
            write_bool(hash, minor.belligerent);
            write_bool(hash, minor.capitulated);
            write_bool(hash, minor.spawned);
            write_option(hash, minor.alignment.as_ref(), |inner, alignment| {
                write_playable_side(inner, alignment.side);
                inner.update(alignment.bps.to_be_bytes());
            });
            hash.update(minor.morale_bps.to_be_bytes());
            hash.update(minor.mobilization_bps.to_be_bytes());
            write_hex_id(hash, minor.capital_hex);
        },
    );
    write_map(
        hasher,
        &diplomacy.weather_zones,
        |hash, zone_id| write_str(hash, zone_id.as_str()),
        |hash, &weather| write_weather_state(hash, weather),
    );
    write_map(
        hasher,
        &diplomacy.decision_flags,
        |hash, flag_name| write_str(hash, flag_name),
        |hash, &flag_value| write_bool(hash, flag_value),
    );
    write_set(hasher, &diplomacy.fired_one_shot_events, |hash, event| {
        write_str(hash, event.as_str());
    });
    write_map(
        hasher,
        &diplomacy.pending_decisions,
        |hash, event_id| write_str(hash, event_id.as_str()),
        |hash, power_id| write_str(hash, power_id.as_str()),
    );
}

/// Computes the canonical binary SHA-256 [`WorldStateHash`] over authoritative state fields
/// (`open-hex:world-state:v1`, excluding `Arc` addresses and derived spatial/role caches).
pub fn compute_world_state_hash(state: &WorldState) -> WorldStateHash {
    let mut hasher = Sha256::new();
    hasher.update(WORLD_STATE_HASH_DOMAIN);

    // 1. StaticScenario::bundle_hash (raw 32 bytes)
    hasher.update(state.static_scenario().bundle_hash().0);
    // 2. turn_meta
    hash_turn_meta(&mut hasher, state);
    // 3. dense hexes
    hash_hexes(&mut hasher, state);
    // 4. entities
    hash_entities(&mut hasher, state);
    // 5. economy
    hash_economy(&mut hasher, state);
    // 6. diplomacy_weather
    hash_diplomacy_weather(&mut hasher, state);
    // 7. transient_reveals
    write_map(
        &mut hasher,
        state.transient_reveals(),
        |hash, side_id| write_str(hash, side_id.as_str()),
        |hash, hex_set| {
            write_set(hash, hex_set, |inner, &hex| write_hex_id(inner, hex));
        },
    );

    let digest: [u8; 32] = hasher.finalize().into();
    WorldStateHash(digest)
}

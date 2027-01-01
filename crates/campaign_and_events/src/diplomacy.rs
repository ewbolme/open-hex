//! Shared diplomatic lifecycle transitions, active-nation queries, playable-side resolution,
//! war-entry propagation, opposing-controller selection, and runtime minor alignment/spawning
//! (`G-3`, `INV-2`, `REV-028`).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    CommandNodeId, CommandNodeKind, DiplomaticStatusView, DomainEvent, HexCoord, MAX_JS_SAFE_INT,
    MAX_THEATERS_PER_POWER, MajorPowerId, MinorNationId, NationDiplomaticStatus, NationId,
    PlayableSide, SideDef, SideId, StaticScenario, WorldState, hex_distance,
};

use crate::error::{CampaignError, CampaignErrorCode, map_sim_error};
use crate::spawning::spawn_mobilization_roster;

/// Returns the opposing [`PlayableSide`] (`Allies <-> Axis`).
pub(crate) const fn opposing_side(side: PlayableSide) -> PlayableSide {
    match side {
        PlayableSide::Allies => PlayableSide::Axis,
        PlayableSide::Axis => PlayableSide::Allies,
    }
}

/// Resolves `side_id` to its [`PlayableSide`], or `None` for neutral sides.
pub(crate) fn resolve_playable_side(
    scenario: &StaticScenario,
    side_id: &SideId,
) -> Option<PlayableSide> {
    match scenario.sides().get(side_id) {
        Some(SideDef::Playable { side }) => Some(*side),
        _ => None,
    }
}

/// Looks up runtime diplomatic status for `nation`, returning `PreconditionFailed` if absent.
pub(crate) fn nation_status_or_error(
    world: &WorldState,
    nation: &NationId,
) -> Result<NationDiplomaticStatus, CampaignError> {
    world
        .diplomacy_weather()
        .nation_diplomatic_status(nation)
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "nation does not exist in runtime diplomacy state",
            )
        })
}

/// Returns `true` iff `major_power` exists in diplomacy state and has not capitulated.
pub(crate) fn is_major_power_active(world: &WorldState, major_power: &MajorPowerId) -> bool {
    world
        .diplomacy_weather()
        .major_powers
        .get(major_power)
        .is_some_and(|power| !power.capitulated)
}

/// Returns `true` iff `nation` is spawned and non-capitulated.
pub(crate) fn is_nation_active(world: &WorldState, nation: &NationId) -> bool {
    match nation {
        NationId::Major { id } => is_major_power_active(world, id),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .is_some_and(|minor| minor.spawned && !minor.capitulated),
    }
}

/// Returns `true` iff `nation` is spawned, non-capitulated, and (if an aligned minor) its
/// controlling major power is also non-capitulated.
pub(crate) fn is_nation_controller_active(
    world: &WorldState,
    status: &NationDiplomaticStatus,
) -> bool {
    if !status.spawned || status.capitulated {
        return false;
    }
    match &status.controlling_major_power {
        Some(controller_id) => is_major_power_active(world, controller_id),
        None => true,
    }
}

/// Resolves the active non-capitulated controlling [`MajorPowerId`] for a spawned nation, or
/// `None` if the nation is unspawned, unaligned, capitulated, or its controller has capitulated.
pub(crate) fn resolve_active_controller(
    world: &WorldState,
    nation: &NationId,
) -> Option<MajorPowerId> {
    match nation {
        NationId::Major { id } => is_major_power_active(world, id).then(|| id.clone()),
        NationId::Minor { id } => {
            let minor = world.diplomacy_weather().minor_nations.get(id)?;
            if !minor.spawned || minor.capitulated {
                return None;
            }
            let controller_id = minor.controlling_major_power.as_ref()?;
            is_major_power_active(world, controller_id).then(|| controller_id.clone())
        }
    }
}

/// Sums victory points across land hexes currently owned by each active major power or its
/// active aligned minors in a single `O(H)` pass, clamped to `0..=MAX_JS_SAFE_INT`.
pub(crate) fn compute_major_power_controlled_vps(
    world: &WorldState,
) -> Result<BTreeMap<MajorPowerId, i64>, CampaignError> {
    let scenario = world.static_scenario();
    let static_hexes = scenario.static_hexes();
    let mut totals: BTreeMap<MajorPowerId, i128> = BTreeMap::new();

    for (index, dynamic_hex) in world.hexes().iter().enumerate() {
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let Some(static_hex) = static_hexes.get(index) else {
            continue;
        };
        if !static_hex.terrain.is_land() || static_hex.victory_points == 0 {
            continue;
        }
        let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
        let Some(controller) = resolve_active_controller(world, owner_nation) else {
            continue;
        };
        let entry = totals.entry(controller).or_insert(0);
        *entry = entry.saturating_add(i128::from(static_hex.victory_points));
    }

    let safe_limit = i128::from(MAX_JS_SAFE_INT);
    Ok(totals
        .into_iter()
        .map(|(power_id, total_vp)| {
            let clamped = i64::try_from(total_vp.clamp(0, safe_limit)).unwrap_or(MAX_JS_SAFE_INT);
            (power_id, clamped)
        })
        .collect())
}

/// Selects the opposing major power that assumes control of an attacked unaligned neutral minor,
/// ranking active opposing powers by belligerent first, highest controlled victory points, nearest
/// capital to `target_capital_coord`, and lowest [`MajorPowerId`].
pub(crate) fn select_opposing_controller(
    world: &WorldState,
    aggressor_side: PlayableSide,
    target_capital_coord: HexCoord,
) -> Result<Option<MajorPowerId>, CampaignError> {
    let target_side = opposing_side(aggressor_side);
    let scenario = world.static_scenario();
    let power_vps = compute_major_power_controlled_vps(world)?;
    let chosen = world
        .diplomacy_weather()
        .major_powers
        .iter()
        .filter(|(_, power_state)| {
            !power_state.capitulated
                && resolve_playable_side(scenario, &power_state.side_id) == Some(target_side)
        })
        .min_by_key(|(power_id, power_state)| {
            let controlled_vp = power_vps.get(*power_id).copied().unwrap_or(0);
            let capital_distance = scenario
                .major_power_defs()
                .get(*power_id)
                .map_or(u32::MAX, |definition| {
                    hex_distance(definition.capital_hex, target_capital_coord)
                });
            (
                u8::from(!power_state.belligerent),
                Reverse(controlled_vp),
                capital_distance,
                *power_id,
            )
        })
        .map(|(power_id, _)| power_id.clone());
    Ok(chosen)
}

/// Selects the best surviving major power on `minor_side_id` matching `minor_belligerent` to assume
/// control of a surviving aligned minor when its controller capitulates, ranking by highest
/// controlled victory points, nearest capital to `minor_capital_coord`, and lowest [`MajorPowerId`].
pub(crate) fn select_surviving_allied_controller(
    world: &WorldState,
    minor_side_id: &SideId,
    minor_belligerent: bool,
    minor_capital_coord: HexCoord,
    surviving_majors: &BTreeSet<MajorPowerId>,
    power_vps: &BTreeMap<MajorPowerId, i64>,
) -> Option<MajorPowerId> {
    let scenario = world.static_scenario();
    let diplomacy = world.diplomacy_weather();
    surviving_majors
        .iter()
        .filter_map(|major_id| {
            let power_state = diplomacy.major_powers.get(major_id)?;
            (&power_state.side_id == minor_side_id && power_state.belligerent == minor_belligerent)
                .then_some(major_id)
        })
        .min_by_key(|major_id| {
            let controlled_vp = power_vps.get(*major_id).copied().unwrap_or(0);
            let capital_distance = scenario
                .major_power_defs()
                .get(*major_id)
                .map_or(u32::MAX, |definition| {
                    hex_distance(definition.capital_hex, minor_capital_coord)
                });
            (Reverse(controlled_vp), capital_distance, *major_id)
        })
        .cloned()
}

/// Selects `target_command_node` for `sim_core::align_or_spawn_minor_nation`, returning `None`
/// below `MAX_THEATERS_PER_POWER` or `Some(lowest_theater_node_id)` at the cap.
pub(crate) fn select_minor_target_command_node(
    world: &WorldState,
    controlling_major_power: &MajorPowerId,
) -> Result<Option<CommandNodeId>, CampaignError> {
    let mut theater_count: usize = 0;
    let mut lowest_theater_node: Option<CommandNodeId> = None;

    for (node_id, node_state) in &world.entities().command_nodes {
        if &node_state.major_power_id == controlling_major_power
            && matches!(node_state.kind, CommandNodeKind::TheaterBranchCommand)
        {
            theater_count = theater_count.saturating_add(1);
            if lowest_theater_node.is_none() {
                lowest_theater_node = Some(node_id.clone());
            }
        }
    }

    if theater_count < MAX_THEATERS_PER_POWER {
        Ok(None)
    } else {
        let fallback_node = lowest_theater_node.ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "controlling major power has no active TheaterBranchCommand",
            )
        })?;
        Ok(Some(fallback_node))
    }
}

/// Flips a non-belligerent major power to `belligerent = true` and records `DomainEvent::WarEntered`
/// for the major power followed by all newly flipped active aligned minors in ascending ID order.
pub(crate) fn flip_major_belligerent_with_events(
    world: &mut WorldState,
    major_power_id: &MajorPowerId,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let (was_belligerent, side_id) = {
        let power = world
            .diplomacy_weather()
            .major_powers
            .get(major_power_id)
            .ok_or_else(|| {
                CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "major power does not exist in runtime diplomacy state",
                )
            })?;
        (power.belligerent, power.side_id.clone())
    };
    if was_belligerent {
        return Ok(());
    }

    let newly_flipped_minors: Vec<MinorNationId> = world
        .diplomacy_weather()
        .minor_nations
        .iter()
        .filter(|(_, minor)| {
            minor.spawned
                && !minor.capitulated
                && !minor.belligerent
                && minor.controlling_major_power.as_ref() == Some(major_power_id)
        })
        .map(|(minor_id, _)| minor_id.clone())
        .collect();

    let major_nation = NationId::Major {
        id: major_power_id.clone(),
    };
    world
        .set_nation_belligerent_true(&major_nation)
        .map_err(map_sim_error)?;

    events.push(DomainEvent::WarEntered {
        nation: major_nation,
        side_id: side_id.clone(),
    });
    for minor_id in newly_flipped_minors {
        events.push(DomainEvent::WarEntered {
            nation: NationId::Minor { id: minor_id },
            side_id: side_id.clone(),
        });
    }
    Ok(())
}

/// Escalates an active aligned minor to `belligerent = true`, flipping its active controller
/// (and sibling minors) first when the controller is non-belligerent, or no-oping if the
/// controller has capitulated.
pub(crate) fn escalate_minor_belligerency_with_events(
    world: &mut WorldState,
    minor_id: &MinorNationId,
    controller_id: &MajorPowerId,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let Some(controller_belligerent) = world
        .diplomacy_weather()
        .major_powers
        .get(controller_id)
        .filter(|controller| !controller.capitulated)
        .map(|controller| controller.belligerent)
    else {
        return Ok(());
    };
    if !controller_belligerent {
        flip_major_belligerent_with_events(world, controller_id, events)
    } else {
        flip_minor_belligerent_with_events(world, minor_id, events)
    }
}

/// Flips a single already-aligned active minor nation to `belligerent = true` when its controller
/// is already belligerent and records its `DomainEvent::WarEntered`.
fn flip_minor_belligerent_with_events(
    world: &mut WorldState,
    minor_id: &MinorNationId,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let (was_belligerent, side_id) = {
        let minor = world
            .diplomacy_weather()
            .minor_nations
            .get(minor_id)
            .ok_or_else(|| {
                CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "minor nation does not exist in runtime diplomacy state",
                )
            })?;
        (minor.belligerent, minor.side_id.clone())
    };
    if was_belligerent {
        return Ok(());
    }

    let minor_nation = NationId::Minor {
        id: minor_id.clone(),
    };
    world
        .set_nation_belligerent_true(&minor_nation)
        .map_err(map_sim_error)?;
    events.push(DomainEvent::WarEntered {
        nation: minor_nation,
        side_id,
    });
    Ok(())
}

/// Aligns or spawns `minor_id` under `controlling_major_power`, emitting `MinorAligned` or
/// `MinorSpawned` plus `WarEntered` when `controlling_major_power` is belligerent.
pub(crate) fn align_or_spawn_minor_with_events(
    world: &mut WorldState,
    minor_id: &MinorNationId,
    controlling_major_power: &MajorPowerId,
    is_spawnable_midgame: bool,
    mobilize_immediately: bool,
    events: &mut Vec<DomainEvent>,
) -> Result<CommandNodeId, CampaignError> {
    let target_command_node = select_minor_target_command_node(world, controlling_major_power)?;
    let (controller_belligerent, controller_side_id) = {
        let controller = world
            .diplomacy_weather()
            .major_powers
            .get(controlling_major_power)
            .ok_or_else(|| {
                CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "controlling major power does not exist",
                )
            })?;
        (controller.belligerent, controller.side_id.clone())
    };

    let bound_node_id = world
        .align_or_spawn_minor_nation(minor_id, controlling_major_power, target_command_node)
        .map_err(map_sim_error)?;

    if is_spawnable_midgame {
        events.push(DomainEvent::MinorSpawned {
            minor_nation_id: minor_id.clone(),
            controlling_major_power: controlling_major_power.clone(),
            command_node_id: bound_node_id.clone(),
        });
    } else {
        events.push(DomainEvent::MinorAligned {
            minor_nation_id: minor_id.clone(),
            controlling_major_power: controlling_major_power.clone(),
            command_node_id: bound_node_id.clone(),
        });
    }

    if controller_belligerent {
        events.push(DomainEvent::WarEntered {
            nation: NationId::Minor {
                id: minor_id.clone(),
            },
            side_id: controller_side_id,
        });
    }

    if mobilize_immediately {
        spawn_mobilization_roster(world, minor_id, controlling_major_power, &bound_node_id)?;
    }
    Ok(bound_node_id)
}

/// Executes the shared war-declaration transition for `aggressor` against pre-validated `target`,
/// emitting `WarEntered` and neutral `MinorAligned` events in exact canonical §2.3.2 order.
pub(crate) fn execute_declare_war_transition(
    world: &mut WorldState,
    aggressor: &MajorPowerId,
    target: &NationId,
    chosen_neutral_controller: Option<&MajorPowerId>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    flip_major_belligerent_with_events(world, aggressor, events)?;

    let target_status = nation_status_or_error(world, target)?;
    let target_is_playable =
        resolve_playable_side(world.static_scenario(), &target_status.side_id).is_some();

    if target_is_playable {
        if !target_status.belligerent {
            match target {
                NationId::Major { id } => {
                    flip_major_belligerent_with_events(world, id, events)?;
                }
                NationId::Minor { id } => {
                    if let Some(controller_id) = target_status.controlling_major_power {
                        escalate_minor_belligerency_with_events(world, id, &controller_id, events)?;
                    }
                }
            }
        }
        return Ok(());
    }

    let NationId::Minor { id: neutral_minor } = target else {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "neutral war target must be an unaligned minor nation",
        ));
    };
    let opposing_controller = chosen_neutral_controller.ok_or_else(|| {
        CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "no surviving opposing major power exists to align neutral target",
        )
    })?;
    flip_major_belligerent_with_events(world, opposing_controller, events)?;
    align_or_spawn_minor_with_events(
        world,
        neutral_minor,
        opposing_controller,
        false,
        true,
        events,
    )?;
    Ok(())
}

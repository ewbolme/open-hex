//! Declarative campaign event evaluation, pending-decision timeout resolution, and ordered
//! execution across all 11 [`EventEffect`] variants (`G-4`, `INV-4`, `INV-5`, `REV-027`).

use sim_core::{
    BPS_SCALE, CommandNodeId, DomainEvent, EventEffect, EventId, MAX_JS_SAFE_INT, MajorPowerId,
    MaterialMap, MinorNationId, NationId, PlayableSide, WorldState,
};

use crate::calendar::campaign_date_for_turn;
use crate::conditions::{evaluate_condition, validate_condition_tree};
use crate::diplomacy::{
    align_or_spawn_minor_with_events, escalate_minor_belligerency_with_events,
    execute_declare_war_transition, flip_major_belligerent_with_events, is_major_power_active,
    is_nation_controller_active, nation_status_or_error, resolve_active_controller,
    resolve_playable_side, select_opposing_controller,
};
use crate::effect_validation::validate_static_effects;
use crate::error::{CampaignError, CampaignErrorCode, map_sim_error};
use crate::headroom::{
    checked_add_u128, count_effect_slice_max_spawns, ensure_next_entity_seq_headroom,
};
use crate::hex_transfer::execute_transfer_hexes_effect;
use crate::spawning::{
    resolve_spawn_command_node, spawn_mobilization_roster, spawn_mobilized_or_event_unit,
};
use crate::types::CampaignEventsReport;

/// Deferred minor mobilization entry flushed in FIFO order at the end of `apply_event_effects`.
struct QueuedMobilization {
    /// Spawned minor nation whose dormant roster awaits placement.
    minor_id: MinorNationId,
    /// Controlling major power for tech-tier and friendly-access checks.
    controller: MajorPowerId,
    /// Operational command node assigned when the minor spawned.
    command_node_id: CommandNodeId,
}

/// Evaluates all eligible declarative campaign events in ascending `EventId` order, applying
/// effects and registering non-capitulated decision prompts (`PHASE_CAMPAIGN_EVENTS`).
///
/// # Cadence & After This Call
///
/// Events with `one_shot == false` fire on every invocation while their condition holds, so
/// callers (`turn_engine`) must invoke this at a single deterministic cadence strictly *before*
/// the target power's `Stage2Strategic` decision phase (before
/// [`resolve_expired_pending_decisions`] runs). When `events` contains `DomainEvent::HexCaptured`,
/// reconcile each captured port/airfield in the same closure using the hex's live post-pass owner
/// and recompute supply. Check `world.turn_meta().victor` before chaining subsequent phases
/// (since `EventEffect::TriggerVictory` causes later mutators to return `MatchEnded`).
///
/// # Errors
///
/// Returns [`CampaignError`] with zero `WorldState` mutation if the match has ended or any
/// candidate event fails Phase-1 calendar, condition, static-effect, or cumulative
/// `next_entity_seq` headroom pre-validation.
pub fn evaluate_campaign_events(
    world: &mut WorldState,
) -> Result<CampaignEventsReport, CampaignError> {
    if world.turn_meta().victor.is_some() {
        return Err(CampaignError::new(
            CampaignErrorCode::MatchEnded,
            "campaign events cannot be evaluated after a victor is declared",
        ));
    }

    let candidate_ids = prevalidate_campaign_event_pass(world)?;
    let mut triggered_events = Vec::new();
    let mut registered_decisions = Vec::new();
    let mut events = Vec::new();

    for event_id in candidate_ids {
        if world.turn_meta().victor.is_some() {
            break;
        }
        let event_def = world
            .static_scenario()
            .events()
            .events
            .get(&event_id)
            .cloned()
            .ok_or_else(|| {
                CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "candidate campaign event missing from scenario",
                )
            })?;
        if !evaluate_condition(world, &event_def.condition)? {
            continue;
        }

        triggered_events.push(event_id.clone());
        if event_def.one_shot {
            world
                .mark_one_shot_event_fired(&event_id)
                .map_err(map_sim_error)?;
        }

        apply_event_effects(world, &event_def.effects, &mut events)?;

        if world.turn_meta().victor.is_none()
            && let Some(prompt) = &event_def.decision_prompt
            && is_major_power_active(world, &prompt.target_major_power)
        {
            world
                .set_pending_decision(event_id.clone(), prompt.target_major_power.clone())
                .map_err(map_sim_error)?;
            registered_decisions.push(event_id);
        }
    }

    Ok(CampaignEventsReport {
        triggered_events,
        registered_decisions,
        resolved_decisions: Vec::new(),
        events,
    })
}

/// Resolves all pending decisions targeting `power` in ascending `EventId` order via each prompt's
/// `default_option_id` (`PHASE_PENDING_DECISION_TIMEOUT`).
///
/// Returns [`CampaignEventsReport`] with `triggered_events` and `registered_decisions` always
/// empty, `resolved_decisions` listing resolved prompts in ascending `EventId` order, and
/// `events` containing all ground-truth `DomainEvent`s emitted by their default options.
///
/// # Cadence & After This Call
///
/// Resolves every pending decision owned by `power` without an age check, so callers must invoke
/// this strictly *after* `power`'s `Stage2Strategic` phase. Reconcile any emitted
/// `DomainEvent::HexCaptured` facilities in the same closure (reading live post-pass hex owners),
/// recompute supply, and check `world.turn_meta().victor` before chaining subsequent phases.
///
/// # Errors
///
/// Returns [`CampaignError`] with zero `WorldState` mutation if the match has ended, `power` is
/// unknown or capitulated, or any default-option effect fails Phase-1 static or cumulative
/// `next_entity_seq` headroom pre-validation.
pub fn resolve_expired_pending_decisions(
    world: &mut WorldState,
    power: &MajorPowerId,
) -> Result<CampaignEventsReport, CampaignError> {
    if world.turn_meta().victor.is_some() {
        return Err(CampaignError::new(
            CampaignErrorCode::MatchEnded,
            "pending decisions cannot be resolved after a victor is declared",
        ));
    }

    let power_state = world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "target major power does not exist",
            )
        })?;
    if power_state.capitulated {
        return Err(CampaignError::new(
            CampaignErrorCode::InactivePower,
            "capitulated major power cannot resolve pending decisions",
        ));
    }

    let expiring_decisions = prevalidate_expired_decisions(world, power)?;
    let mut resolved_decisions = Vec::new();
    let mut events = Vec::new();

    for (event_id, default_effects) in expiring_decisions {
        if world.turn_meta().victor.is_some() {
            break;
        }
        world
            .clear_pending_decision(&event_id)
            .map_err(map_sim_error)?;
        resolved_decisions.push(event_id);
        apply_event_effects(world, &default_effects, &mut events)?;
    }

    Ok(CampaignEventsReport {
        triggered_events: Vec::new(),
        registered_decisions: Vec::new(),
        resolved_decisions,
        events,
    })
}

/// Runs Phase-1 calendar, condition, static-effect, and pass-wide cumulative headroom checks
/// across all candidate events before mutating `WorldState`.
fn prevalidate_campaign_event_pass(world: &WorldState) -> Result<Vec<EventId>, CampaignError> {
    let scenario = world.static_scenario();
    campaign_date_for_turn(&scenario.meta().calendar, world.turn_meta().turn)?;

    let diplomacy = world.diplomacy_weather();
    let mut candidate_ids = Vec::new();
    let mut cumulative_max_spawns: u128 = 0;

    for (event_id, event_def) in &scenario.events().events {
        if diplomacy.fired_one_shot_events.contains(event_id)
            || diplomacy.pending_decisions.contains_key(event_id)
        {
            continue;
        }
        validate_condition_tree(world, &event_def.condition, 1)?;
        validate_static_effects(scenario, &event_def.effects)?;
        let event_spawns = count_effect_slice_max_spawns(scenario, &event_def.effects)?;
        cumulative_max_spawns = checked_add_u128(cumulative_max_spawns, event_spawns)?;
        candidate_ids.push(event_id.clone());
    }

    ensure_next_entity_seq_headroom(world, cumulative_max_spawns)?;
    Ok(candidate_ids)
}

/// Runs Phase-1 static-effect and pass-wide cumulative headroom checks across all expiring
/// pending decisions targeting `power` (omitting calendar validation per §2.3.3).
fn prevalidate_expired_decisions(
    world: &WorldState,
    power: &MajorPowerId,
) -> Result<Vec<(EventId, Vec<EventEffect>)>, CampaignError> {
    let scenario = world.static_scenario();
    let mut expiring = Vec::new();
    let mut cumulative_max_spawns: u128 = 0;

    for (event_id, owner_power) in &world.diplomacy_weather().pending_decisions {
        if owner_power != power {
            continue;
        }
        let event_def = scenario.events().events.get(event_id).ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "pending decision references unknown campaign event",
            )
        })?;
        let prompt = event_def.decision_prompt.as_ref().ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "pending decision event is missing decision_prompt",
            )
        })?;
        let default_option = prompt
            .options
            .get(&prompt.default_option_id)
            .ok_or_else(|| {
                CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "pending decision default_option_id is missing from prompt options",
                )
            })?;
        validate_static_effects(scenario, &default_option.effects)?;
        let option_spawns = count_effect_slice_max_spawns(scenario, &default_option.effects)?;
        cumulative_max_spawns = checked_add_u128(cumulative_max_spawns, option_spawns)?;
        expiring.push((event_id.clone(), default_option.effects.clone()));
    }

    ensure_next_entity_seq_headroom(world, cumulative_max_spawns)?;
    Ok(expiring)
}

/// Executes a pre-validated slice of [`EventEffect`]s in authored order, halting immediately
/// when `victor` is set and flushing queued `SpawnMinorNation` mobilizations in FIFO order.
pub(crate) fn apply_event_effects(
    world: &mut WorldState,
    effects: &[EventEffect],
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let mut queued_mobilizations: Vec<QueuedMobilization> = Vec::new();

    for effect in effects {
        if world.turn_meta().victor.is_some() {
            break;
        }
        apply_single_event_effect(world, effect, &mut queued_mobilizations, events)?;
    }

    if world.turn_meta().victor.is_none() {
        for mobilization in queued_mobilizations {
            spawn_mobilization_roster(
                world,
                &mobilization.minor_id,
                &mobilization.controller,
                &mobilization.command_node_id,
            )?;
        }
    }
    Ok(())
}

/// Executes one pre-validated [`EventEffect`] variant against `world`.
fn apply_single_event_effect(
    world: &mut WorldState,
    effect: &EventEffect,
    queued_mobilizations: &mut Vec<QueuedMobilization>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    match effect {
        EventEffect::SetBelligerent { nation, .. } => {
            apply_set_belligerent_effect(world, nation, events)
        }
        EventEffect::DeclareWar { aggressor, target } => {
            apply_declare_war_effect(world, aggressor, target, events)
        }
        EventEffect::AlignMinor {
            minor_nation,
            controlling_major_power,
        } => apply_align_minor_effect(world, minor_nation, controlling_major_power, events),
        EventEffect::SpawnMinorNation {
            minor_nation,
            controlling_major_power,
        } => apply_spawn_minor_effect(
            world,
            minor_nation,
            controlling_major_power,
            queued_mobilizations,
            events,
        ),
        EventEffect::TransferHexes { hexes, new_owner } => {
            execute_transfer_hexes_effect(world, hexes, new_owner, events)
        }
        EventEffect::SpawnUnit {
            unit,
            owner_nation,
            command_node_id,
        } => apply_spawn_unit_effect(world, unit, owner_nation, command_node_id.as_ref()),
        EventEffect::AdjustMorale { nation, delta_bps } => {
            apply_adjust_gauge_effect(world, nation, *delta_bps, true)
        }
        EventEffect::AdjustMobilization { nation, delta_bps } => {
            apply_adjust_gauge_effect(world, nation, *delta_bps, false)
        }
        EventEffect::SetDecisionFlag { flag, value } => {
            world.set_decision_flag(flag, *value).map_err(map_sim_error)
        }
        EventEffect::GrantResources {
            major_power,
            materials,
            fuel,
            manpower,
        } => apply_grant_resources_effect(world, major_power, materials, *fuel, *manpower),
        EventEffect::TriggerVictory { winner } => {
            apply_trigger_victory_effect(world, *winner, events)
        }
    }
}

/// Applies `EventEffect::SetBelligerent` with all five runtime graceful no-op checks.
fn apply_set_belligerent_effect(
    world: &mut WorldState,
    nation: &NationId,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let status = nation_status_or_error(world, nation)?;
    if !status.spawned || status.capitulated || status.belligerent {
        return Ok(());
    }
    match nation {
        NationId::Major { id } => flip_major_belligerent_with_events(world, id, events),
        NationId::Minor { id } => {
            let Some(controller_id) = status.controlling_major_power else {
                return Ok(());
            };
            escalate_minor_belligerency_with_events(world, id, &controller_id, events)
        }
    }
}

/// Applies `EventEffect::DeclareWar`, gracefully no-oping on inactive, same-side, or already-at-war pairs.
fn apply_declare_war_effect(
    world: &mut WorldState,
    aggressor: &MajorPowerId,
    target: &NationId,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let aggressor_status = nation_status_or_error(
        world,
        &NationId::Major {
            id: aggressor.clone(),
        },
    )?;
    if aggressor_status.capitulated {
        return Ok(());
    }
    let target_status = nation_status_or_error(world, target)?;
    if !is_nation_controller_active(world, &target_status)
        || target_status.side_id == aggressor_status.side_id
    {
        return Ok(());
    }

    let scenario = world.static_scenario();
    let target_is_playable = resolve_playable_side(scenario, &target_status.side_id).is_some();
    if target_is_playable {
        if aggressor_status.belligerent && target_status.belligerent {
            return Ok(());
        }
        return execute_declare_war_transition(world, aggressor, target, None, events);
    }

    let Some(aggressor_side) = resolve_playable_side(scenario, &aggressor_status.side_id) else {
        return Ok(());
    };
    let NationId::Minor { id: neutral_minor } = target else {
        return Ok(());
    };
    let Some(target_capital_coord) = scenario
        .minor_nation_defs()
        .get(neutral_minor)
        .map(|definition| definition.capital_hex)
    else {
        return Ok(());
    };
    let Some(opposing_controller) =
        select_opposing_controller(world, aggressor_side, target_capital_coord)?
    else {
        return Ok(());
    };
    execute_declare_war_transition(world, aggressor, target, Some(&opposing_controller), events)
}

/// Applies `EventEffect::AlignMinor`, gracefully no-oping on ineligible minors or capitulated controllers.
fn apply_align_minor_effect(
    world: &mut WorldState,
    minor_nation: &MinorNationId,
    controlling_major_power: &MajorPowerId,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let is_spawnable = world
        .static_scenario()
        .minor_nation_defs()
        .get(minor_nation)
        .is_some_and(|minor_def| minor_def.spawnable_midgame);
    let minor_eligible = world
        .diplomacy_weather()
        .minor_nations
        .get(minor_nation)
        .is_some_and(|minor| {
            minor.spawned && !minor.capitulated && minor.controlling_major_power.is_none()
        });
    if is_spawnable || !minor_eligible || !is_major_power_active(world, controlling_major_power) {
        return Ok(());
    }
    align_or_spawn_minor_with_events(
        world,
        minor_nation,
        controlling_major_power,
        false,
        true,
        events,
    )?;
    Ok(())
}

/// Applies `EventEffect::SpawnMinorNation`, binding immediately and queuing FIFO end-of-slice mobilization.
fn apply_spawn_minor_effect(
    world: &mut WorldState,
    minor_nation: &MinorNationId,
    controlling_major_power: &MajorPowerId,
    queued_mobilizations: &mut Vec<QueuedMobilization>,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    let is_spawnable = world
        .static_scenario()
        .minor_nation_defs()
        .get(minor_nation)
        .is_some_and(|minor_def| minor_def.spawnable_midgame);
    let minor_eligible = world
        .diplomacy_weather()
        .minor_nations
        .get(minor_nation)
        .is_some_and(|minor| !minor.spawned && !minor.capitulated);
    if !is_spawnable || !minor_eligible || !is_major_power_active(world, controlling_major_power) {
        return Ok(());
    }

    let bound_node_id = align_or_spawn_minor_with_events(
        world,
        minor_nation,
        controlling_major_power,
        true,
        false,
        events,
    )?;
    queued_mobilizations.push(QueuedMobilization {
        minor_id: minor_nation.clone(),
        controller: controlling_major_power.clone(),
        command_node_id: bound_node_id,
    });
    Ok(())
}

/// Applies `EventEffect::SpawnUnit`, resolving command-node fallback at execution time.
fn apply_spawn_unit_effect(
    world: &mut WorldState,
    unit: &sim_core::MobilizationUnitDef,
    owner_nation: &NationId,
    requested_node: Option<&CommandNodeId>,
) -> Result<(), CampaignError> {
    let Some(controller) = resolve_active_controller(world, owner_nation) else {
        return Ok(());
    };
    let owner_default = match owner_nation {
        NationId::Major { .. } => None,
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .and_then(|minor| minor.default_command_node_id.clone()),
    };
    let Some(resolved_node) = resolve_spawn_command_node(
        &world.entities().command_nodes,
        &controller,
        requested_node,
        owner_default.as_ref(),
    ) else {
        return Ok(());
    };
    spawn_mobilized_or_event_unit(world, unit, owner_nation, &controller, &resolved_node)
}

/// Applies clamped `AdjustMorale` (`is_morale == true`) or `AdjustMobilization` (`false`).
fn apply_adjust_gauge_effect(
    world: &mut WorldState,
    nation: &NationId,
    delta_bps: i16,
    is_morale: bool,
) -> Result<(), CampaignError> {
    let current_bps = match nation {
        NationId::Major { id } => {
            let Some(power) = world
                .diplomacy_weather()
                .major_powers
                .get(id)
                .filter(|power| !power.capitulated)
            else {
                return Ok(());
            };
            if is_morale {
                power.morale_bps
            } else {
                power.mobilization_bps
            }
        }
        NationId::Minor { id } => {
            let Some(minor) = world
                .diplomacy_weather()
                .minor_nations
                .get(id)
                .filter(|minor| minor.spawned && !minor.capitulated)
            else {
                return Ok(());
            };
            if is_morale {
                minor.morale_bps
            } else {
                minor.mobilization_bps
            }
        }
    };

    let updated_i32 =
        (i32::from(current_bps) + i32::from(delta_bps)).clamp(0, i32::from(BPS_SCALE));
    let updated_bps = u16::try_from(updated_i32).unwrap_or(0);
    if is_morale {
        world
            .set_nation_morale_bps(nation, updated_bps)
            .map_err(map_sim_error)
    } else {
        world
            .set_nation_mobilization_bps(nation, updated_bps)
            .map_err(map_sim_error)
    }
}

/// Applies `EventEffect::GrantResources`, saturating within `0..=MAX_JS_SAFE_INT` and stripping
/// zero-quantity material entries while preserving `available_ic` and `last_ic_headroom_bps`.
fn apply_grant_resources_effect(
    world: &mut WorldState,
    major_power: &MajorPowerId,
    materials: &MaterialMap,
    fuel: i64,
    manpower: i64,
) -> Result<(), CampaignError> {
    if !is_major_power_active(world, major_power) {
        return Ok(());
    }
    let mut updated_economy = world
        .economy()
        .stockpiles
        .get(major_power)
        .cloned()
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "major power economy record does not exist",
            )
        })?;

    for (material_id, &grant_amount) in materials {
        let existing = updated_economy
            .materials
            .get(material_id)
            .copied()
            .unwrap_or(0);
        let updated = saturating_add_safe_int(existing, grant_amount);
        if updated == 0 {
            updated_economy.materials.remove(material_id);
        } else {
            updated_economy
                .materials
                .insert(material_id.clone(), updated);
        }
    }
    updated_economy.fuel = saturating_add_safe_int(updated_economy.fuel, fuel);
    updated_economy.manpower = saturating_add_safe_int(updated_economy.manpower, manpower);

    world
        .set_power_economy(major_power, updated_economy)
        .map_err(map_sim_error)
}

/// Applies `EventEffect::TriggerVictory` once when `victor` is still `None`.
fn apply_trigger_victory_effect(
    world: &mut WorldState,
    winner: PlayableSide,
    events: &mut Vec<DomainEvent>,
) -> Result<(), CampaignError> {
    if world.turn_meta().victor.is_none() {
        world.set_victor(winner).map_err(map_sim_error)?;
        events.push(DomainEvent::VictoryTriggered { winner });
    }
    Ok(())
}

/// Adds two non-negative `i64` amounts clamped to `0..=MAX_JS_SAFE_INT` via `i128` arithmetic.
fn saturating_add_safe_int(current: i64, delta: i64) -> i64 {
    let clamped = (i128::from(current) + i128::from(delta)).clamp(0, i128::from(MAX_JS_SAFE_INT));
    i64::try_from(clamped).unwrap_or(MAX_JS_SAFE_INT)
}

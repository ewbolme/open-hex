//! Atomic two-phase campaign action execution (`DeclareWar`, `InfluenceMinor`, `RespondDecision`)
//! with zero `action_seq` mutation and zero `WorldState` mutation on error (`G-2`, `G-3`, `INV-3`).

use sim_core::{
    CampaignAction, DecisionOptionId, EventEffect, EventId, InitialAlignment, MajorPowerId,
    MinorNationId, NationId, PlayableSide, PowerEconomyState, SafeI64, WorldState,
};

use crate::diplomacy::{
    align_or_spawn_minor_with_events, execute_declare_war_transition, is_nation_controller_active,
    nation_status_or_error, resolve_playable_side, select_minor_target_command_node,
    select_opposing_controller,
};
use crate::effect_validation::{validate_minor_mobilization_roster, validate_static_effects};
use crate::error::{
    CampaignError, CampaignErrorCode, UNAVAILABLE_PENDING_DECISION_MESSAGE, map_sim_error,
};
use crate::events::apply_event_effects;
use crate::headroom::{
    count_effect_slice_max_spawns, count_minor_mobilization_spawns, ensure_next_entity_seq_headroom,
};
use crate::types::CampaignActionOutcome;
use crate::{INFLUENCE_BPS_PER_IC, MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS};

/// Signed alignment span (`-10_000..=+10_000`) used to clamp `InfluenceMinor` shifts.
const MAX_ALIGNMENT_SPAN_BPS: i128 = 20_000;

/// Atomically pre-validates and executes `action` for `world.turn_meta().active_power` without
/// advancing `turn_meta.action_seq`.
///
/// Returns [`CampaignActionOutcome`] with `ic_spent == 0` for `DeclareWar` and `RespondDecision`,
/// exact deducted `ic_spent` for `InfluenceMinor`, and ground-truth `DomainEvent`s in canonical
/// execution order.
///
/// # After This Call
///
/// When `RespondDecision` emits `DomainEvent::HexCaptured` (via `EventEffect::TransferHexes`),
/// reconcile captured ports/airfields inside the same `FowSession::execute_action` closure
/// (reading each hex's live post-pass owner if multiple effects touched the same hex) and trigger
/// a supply recomputation—`FowSession::mutate_world` is unavailable during `Stage2Strategic`.
///
/// # Errors
///
/// Returns [`CampaignError`] with zero `WorldState` mutation if the match has ended, the active
/// power has capitulated, any domain precondition or static effect check fails, `next_entity_seq`
/// headroom overflows, or an underlying `sim_core` mutator fails.
pub fn execute_campaign_action(
    world: &mut WorldState,
    action: &CampaignAction,
) -> Result<CampaignActionOutcome, CampaignError> {
    if world.turn_meta().victor.is_some() {
        return Err(CampaignError::new(
            CampaignErrorCode::MatchEnded,
            "campaign actions are forbidden after a victor is declared",
        ));
    }

    let active_power = world.turn_meta().active_power.clone();
    let active_power_state = world
        .diplomacy_weather()
        .major_powers
        .get(&active_power)
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "active major power does not exist in diplomacy state",
            )
        })?;
    if active_power_state.capitulated {
        return Err(CampaignError::new(
            CampaignErrorCode::InactivePower,
            "capitulated active major power cannot execute campaign actions",
        ));
    }

    match action {
        CampaignAction::DeclareWar { target } => {
            execute_declare_war_action(world, &active_power, target)
        }
        CampaignAction::InfluenceMinor {
            minor_nation_id,
            ic_spend,
        } => execute_influence_minor_action(world, &active_power, minor_nation_id, *ic_spend),
        CampaignAction::RespondDecision {
            event_id,
            option_id,
        } => execute_respond_decision_action(world, &active_power, event_id, option_id),
    }
}

/// Phase-1 validates and executes `CampaignAction::DeclareWar`.
fn execute_declare_war_action(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    target: &NationId,
) -> Result<CampaignActionOutcome, CampaignError> {
    let active_status = nation_status_or_error(
        world,
        &NationId::Major {
            id: active_power.clone(),
        },
    )?;
    let target_status = nation_status_or_error(world, target)?;

    if target_status.side_id == active_status.side_id {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "cannot declare war on a same-side nation",
        ));
    }
    if !is_nation_controller_active(world, &target_status) {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "war target or its controlling major power is inactive",
        ));
    }

    let scenario = world.static_scenario();
    let target_is_playable = resolve_playable_side(scenario, &target_status.side_id).is_some();
    let mut chosen_neutral_controller: Option<MajorPowerId> = None;

    if target_is_playable {
        if active_status.belligerent && target_status.belligerent {
            return Err(CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "active power and target are already mutually at war",
            ));
        }
    } else {
        let active_playable_side = resolve_playable_side(scenario, &active_status.side_id)
            .ok_or_else(|| {
                CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "active power side is not a playable side",
                )
            })?;
        let target_capital_coord = match target {
            NationId::Minor { id } => scenario
                .minor_nation_defs()
                .get(id)
                .map(|definition| definition.capital_hex)
                .ok_or_else(|| {
                    CampaignError::new(
                        CampaignErrorCode::PreconditionFailed,
                        "neutral war target minor definition missing",
                    )
                })?,
            NationId::Major { .. } => {
                return Err(CampaignError::new(
                    CampaignErrorCode::PreconditionFailed,
                    "neutral war target must be an unaligned minor nation",
                ));
            }
        };
        let opposing_controller =
            select_opposing_controller(world, active_playable_side, target_capital_coord)?
                .ok_or_else(|| {
                    CampaignError::new(
                        CampaignErrorCode::PreconditionFailed,
                        "no surviving opposing major power exists for neutral war target",
                    )
                })?;
        select_minor_target_command_node(world, &opposing_controller)?;
        if let NationId::Minor { id } = target {
            validate_minor_mobilization_roster(scenario, id)?;
            let max_spawns = count_minor_mobilization_spawns(scenario, id)?;
            ensure_next_entity_seq_headroom(world, max_spawns)?;
        }
        chosen_neutral_controller = Some(opposing_controller);
    }

    let mut events = Vec::new();
    execute_declare_war_transition(
        world,
        active_power,
        target,
        chosen_neutral_controller.as_ref(),
        &mut events,
    )?;

    Ok(CampaignActionOutcome {
        ic_spent: 0,
        events,
    })
}

/// Validated Phase-1 plan for `CampaignAction::InfluenceMinor` computed before any mutation.
struct InfluenceMinorPlan {
    /// Positive IC amount deducted from `active_power`'s stockpile.
    spend_amount: i64,
    /// Updated stockpile with `spend_amount` subtracted from `available_ic`.
    updated_economy: PowerEconomyState,
    /// Whether the shift reaches `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS` and aligns immediately.
    reaches_join_threshold: bool,
    /// Normalized alignment value written when `reaches_join_threshold` is `false`.
    updated_alignment: Option<InitialAlignment>,
}

/// Validates that `minor_nation_id` is a spawned, non-spawnable, unaligned, active minor and
/// returns its current diplomatic alignment.
fn validate_influence_minor_target(
    world: &WorldState,
    minor_nation_id: &MinorNationId,
) -> Result<Option<InitialAlignment>, CampaignError> {
    let minor_def = world
        .static_scenario()
        .minor_nation_defs()
        .get(minor_nation_id)
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "target minor nation does not exist",
            )
        })?;
    let minor_state = world
        .diplomacy_weather()
        .minor_nations
        .get(minor_nation_id)
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "target minor nation does not exist in diplomacy state",
            )
        })?;
    if !minor_state.spawned
        || minor_state.capitulated
        || minor_def.spawnable_midgame
        || minor_state.controlling_major_power.is_some()
    {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "InfluenceMinor requires a spawned, non-spawnable, unaligned, active minor nation",
        ));
    }
    Ok(minor_state.alignment)
}

/// Phase-1 validates `CampaignAction::InfluenceMinor` preconditions, alignment shift, mobilization
/// roster, and `next_entity_seq` headroom before mutating `WorldState`.
fn prepare_influence_minor_plan(
    world: &WorldState,
    active_power: &MajorPowerId,
    minor_nation_id: &MinorNationId,
    ic_spend: SafeI64,
) -> Result<InfluenceMinorPlan, CampaignError> {
    let scenario = world.static_scenario();
    let current_alignment = validate_influence_minor_target(world, minor_nation_id)?;

    let spend_amount = ic_spend.get();
    if spend_amount < 1 {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "InfluenceMinor requires positive ic_spend >= 1",
        ));
    }

    let mut updated_economy = world
        .economy()
        .stockpiles
        .get(active_power)
        .cloned()
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "active major power economy record does not exist",
            )
        })?;
    if updated_economy.available_ic < spend_amount {
        return Err(CampaignError::new(
            CampaignErrorCode::PreconditionFailed,
            "active power has insufficient available IC for InfluenceMinor",
        ));
    }

    let active_side_id = world
        .diplomacy_weather()
        .major_powers
        .get(active_power)
        .map(|power| power.side_id.clone())
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "active major power missing from diplomacy state",
            )
        })?;
    let active_playable_side =
        resolve_playable_side(scenario, &active_side_id).ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "active power side is not a playable side",
            )
        })?;

    let (reaches_join_threshold, updated_alignment) = compute_updated_alignment(
        current_alignment.as_ref(),
        active_playable_side,
        spend_amount,
    );

    if reaches_join_threshold {
        select_minor_target_command_node(world, active_power)?;
        validate_minor_mobilization_roster(scenario, minor_nation_id)?;
        let max_spawns = count_minor_mobilization_spawns(scenario, minor_nation_id)?;
        ensure_next_entity_seq_headroom(world, max_spawns)?;
    }

    updated_economy.available_ic -= spend_amount;
    Ok(InfluenceMinorPlan {
        spend_amount,
        updated_economy,
        reaches_join_threshold,
        updated_alignment,
    })
}

/// Phase-1 validates and executes `CampaignAction::InfluenceMinor`, committing diplomacy and
/// mobilization mutations before deducting `available_ic` so errors never leak partial spend.
fn execute_influence_minor_action(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    minor_nation_id: &MinorNationId,
    ic_spend: SafeI64,
) -> Result<CampaignActionOutcome, CampaignError> {
    let plan = prepare_influence_minor_plan(world, active_power, minor_nation_id, ic_spend)?;

    let mut events = Vec::new();
    if plan.reaches_join_threshold {
        align_or_spawn_minor_with_events(
            world,
            minor_nation_id,
            active_power,
            false,
            true,
            &mut events,
        )?;
    } else {
        world
            .set_minor_alignment(minor_nation_id, plan.updated_alignment)
            .map_err(map_sim_error)?;
    }

    world
        .set_power_economy(active_power, plan.updated_economy)
        .map_err(map_sim_error)?;

    Ok(CampaignActionOutcome {
        ic_spent: plan.spend_amount,
        events,
    })
}

/// Computes signed alignment shift on `-10_000..=+10_000`, returning `(joined, normalized_alignment)`.
fn compute_updated_alignment(
    current: Option<&InitialAlignment>,
    active_side: PlayableSide,
    spend_amount: i64,
) -> (bool, Option<InitialAlignment>) {
    let current_signed: i128 = match current {
        Some(alignment) => match alignment.side {
            PlayableSide::Allies => i128::from(alignment.bps),
            PlayableSide::Axis => -i128::from(alignment.bps),
        },
        None => 0,
    };
    let direction: i128 = match active_side {
        PlayableSide::Allies => 1,
        PlayableSide::Axis => -1,
    };
    let raw_shift = i128::from(spend_amount).saturating_mul(i128::from(INFLUENCE_BPS_PER_IC));
    let bounded_shift = raw_shift.min(MAX_ALIGNMENT_SPAN_BPS);
    let threshold = i128::from(MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS);
    let updated_signed = (current_signed + direction * bounded_shift).clamp(-threshold, threshold);

    let reaches_join_threshold = updated_signed == direction * threshold;
    let updated_alignment = if updated_signed == 0 {
        None
    } else {
        let side = if updated_signed > 0 {
            PlayableSide::Allies
        } else {
            PlayableSide::Axis
        };
        let bps = u16::try_from(updated_signed.unsigned_abs())
            .unwrap_or(MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS);
        Some(InitialAlignment { side, bps })
    };
    (reaches_join_threshold, updated_alignment)
}

/// Phase-1 validates and executes `CampaignAction::RespondDecision` using a uniform `CINV-2`-safe
/// error template whenever the decision is not pending for `active_power`.
fn execute_respond_decision_action(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    event_id: &EventId,
    option_id: &DecisionOptionId,
) -> Result<CampaignActionOutcome, CampaignError> {
    let effects: Vec<EventEffect> = {
        let scenario = world.static_scenario();
        let event_def = scenario.events().events.get(event_id).ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "campaign decision event does not exist",
            )
        })?;
        let prompt = event_def.decision_prompt.as_ref().ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "campaign event has no decision prompt",
            )
        })?;
        let option_def = prompt.options.get(option_id).ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                "decision option does not exist for campaign event",
            )
        })?;
        if world.diplomacy_weather().pending_decisions.get(event_id) != Some(active_power) {
            return Err(CampaignError::new(
                CampaignErrorCode::PreconditionFailed,
                UNAVAILABLE_PENDING_DECISION_MESSAGE,
            ));
        }
        validate_static_effects(scenario, &option_def.effects)?;
        let max_spawns = count_effect_slice_max_spawns(scenario, &option_def.effects)?;
        ensure_next_entity_seq_headroom(world, max_spawns)?;
        option_def.effects.clone()
    };

    world
        .clear_pending_decision(event_id)
        .map_err(map_sim_error)?;

    let mut events = Vec::new();
    apply_event_effects(world, &effects, &mut events)?;

    Ok(CampaignActionOutcome {
        ic_spent: 0,
        events,
    })
}

//! Authoritative Turn-1 initialization, Phase A turn completion, and Phase B round-start
//! orchestration routines (`G-2`, `INV-7`, `design.md` §2.3.1 & §2.3.3).

use campaign_and_events::{
    annotate_campaign_events, evaluate_campaign_events, evaluate_capitulations, evaluate_victory,
    resolve_expired_pending_decisions,
};
use economy_and_production::{
    advance_power_production_queue, resolve_convoy_routes, start_power_economy_turn,
};
use fog_of_war::{AnnotatedDomainEvent, FowError, RawCombatReport};
use ground_and_supply::{
    GroundErrorCode, TurnCursor, compute_next_turn_cursor, initialize_land_state,
    run_land_turn_transition,
};
use naval_and_air_ops::{
    expire_air_interdiction, expire_power_missions, resolve_convoy_operations,
};
use sim_core::{DomainEvent, MajorPowerId, PlayableSide, SideDef, WorldState};

use crate::error::{TurnEngineError, TurnEngineErrorCode, map_sim_to_fow_error, sim_fow_error};
use crate::reconciliation::{prioritize_headline_events, reconcile_campaign_pass};

/// Returns `true` iff `world_epoch` has headroom for both Phase A and Phase B rollover closures
/// (`world_epoch.checked_add(2).is_some()`).
pub(crate) const fn has_epoch_headroom(world_epoch: u64) -> bool {
    world_epoch.checked_add(2).is_some()
}

/// Returns `true` iff `power_id` is currently flagged as capitulated in world diplomacy state.
fn is_power_capitulated(world: &WorldState, power_id: &MajorPowerId) -> bool {
    world
        .diplomacy_weather()
        .major_powers
        .get(power_id)
        .is_some_and(|power_state| power_state.capitulated)
}

/// Validates fresh Turn-1 preconditions for `TurnEngine::new` (`MatchEnded` ahead of
/// `PreconditionFailed`).
pub(crate) fn validate_turn_one_world(world: &WorldState) -> Result<(), TurnEngineError> {
    if world.turn_meta().victor.is_some() {
        return Err(TurnEngineError {
            code: TurnEngineErrorCode::MatchEnded,
            message: "cannot initialize TurnEngine after a campaign victor is declared",
        });
    }

    let turn_meta = world.turn_meta();
    let max_rounds = world.static_scenario().meta().calendar.max_rounds;
    if turn_meta.turn != 1
        || turn_meta.action_seq != 0
        || turn_meta.active_side != PlayableSide::Allies
        || max_rounds < 1
    {
        return Err(TurnEngineError {
            code: TurnEngineErrorCode::PreconditionFailed,
            message: "TurnEngine::new requires turn 1, action_seq 0, Allies active, and max_rounds >= 1",
        });
    }

    let sides = world.static_scenario().sides();
    let first_allies_power = world
        .diplomacy_weather()
        .major_powers
        .iter()
        .find(|(_, power_state)| {
            !power_state.capitulated
                && matches!(
                    sides.get(&power_state.side_id),
                    Some(SideDef::Playable {
                        side: PlayableSide::Allies
                    })
                )
        })
        .map(|(power_id, _)| power_id);

    if first_allies_power != Some(&turn_meta.active_power) {
        return Err(TurnEngineError {
            code: TurnEngineErrorCode::PreconditionFailed,
            message: "TurnEngine::new requires the lexicographically smallest active Allies power",
        });
    }

    Ok(())
}

/// Evaluates capitulations, reconciles resulting events, and checks non-end-of-round victory.
fn evaluate_capitulations_and_victory(
    world: &mut WorldState,
    events: &mut Vec<AnnotatedDomainEvent>,
) -> Result<(), FowError> {
    let units_before_capitulation = world.entities().ground_units.len();
    let capitulation_report = evaluate_capitulations(world).map_err(FowError::from)?;
    events.extend(reconcile_campaign_pass(
        world,
        &capitulation_report.events,
        units_before_capitulation,
    )?);
    let victory_outcome = evaluate_victory(world, false).map_err(FowError::from)?;
    events.extend(annotate_campaign_events(&victory_outcome.events));
    Ok(())
}

/// Runs side-half interdiction expiry (when entering a new side half or round), land turn
/// transition, and entering-power mission expiry for `next_cursor`.
fn advance_to_turn_cursor(
    world: &mut WorldState,
    previous_turn: u32,
    previous_side: PlayableSide,
    next_cursor: &TurnCursor,
) -> Result<(), FowError> {
    if next_cursor.active_side != previous_side || next_cursor.turn > previous_turn {
        expire_air_interdiction(world, next_cursor.active_side).map_err(FowError::from)?;
    }
    run_land_turn_transition(world, next_cursor).map_err(FowError::from)?;
    expire_power_missions(world, &next_cursor.active_power).map_err(FowError::from)?;
    Ok(())
}

/// Shared round-start campaign event, reconciliation, capitulation, and victory helper reused by
/// Turn-1 initialization (§2.3.1 Step 2) and Phase B rollover (§2.3.3 Step 8).
fn run_round_start_campaign_events(
    world: &mut WorldState,
) -> Result<Vec<AnnotatedDomainEvent>, FowError> {
    let ground_units_before = world.entities().ground_units.len();
    let event_report = evaluate_campaign_events(world).map_err(FowError::from)?;
    let mut events = reconcile_campaign_pass(world, &event_report.events, ground_units_before)?;

    if world.turn_meta().victor.is_none() {
        evaluate_capitulations_and_victory(world, &mut events)?;
    }

    Ok(events)
}

/// Advances past any capitulated active major powers (bounded by `major_powers.len()`) using
/// [`advance_to_turn_cursor`], returning `true` iff at least one power was skipped.
fn skip_capitulated_powers(
    world: &mut WorldState,
    cursor_turn: &mut u32,
    cursor_side: &mut PlayableSide,
    overflow_message: &'static str,
) -> Result<bool, FowError> {
    let mut skipped_any_power = false;
    let max_skip_iterations = world.diplomacy_weather().major_powers.len();
    for _ in 0..=max_skip_iterations {
        if world.turn_meta().victor.is_some() {
            break;
        }
        let current_power = world.turn_meta().active_power.clone();
        if !is_power_capitulated(world, &current_power) {
            break;
        }
        let next_cursor = compute_next_turn_cursor(world).map_err(FowError::from)?;
        advance_to_turn_cursor(world, *cursor_turn, *cursor_side, &next_cursor)?;
        *cursor_turn = next_cursor.turn;
        *cursor_side = next_cursor.active_side;
        skipped_any_power = true;
    }

    let entering_power = world.turn_meta().active_power.clone();
    if world.turn_meta().victor.is_none() && is_power_capitulated(world, &entering_power) {
        return Err(sim_fow_error(overflow_message));
    }

    Ok(skipped_any_power)
}

/// Executes Turn-1 initialization Steps 1–4 inside `FowSession::mutate_world` (`design.md` §2.3.1).
pub(crate) fn run_turn_one_init(
    world: &mut WorldState,
) -> Result<((), Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    initialize_land_state(world).map_err(FowError::from)?;
    let mut events = run_round_start_campaign_events(world)?;

    if world.turn_meta().victor.is_none() {
        let mut cursor_turn = world.turn_meta().turn;
        let mut cursor_side = world.turn_meta().active_side;
        let _ = skip_capitulated_powers(
            world,
            &mut cursor_turn,
            &mut cursor_side,
            "capitulated-power skip exceeded major power count on turn one",
        )?;
        let opening_power = world.turn_meta().active_power.clone();
        let _ = start_power_economy_turn(world, &opening_power).map_err(FowError::from)?;
    }

    prioritize_headline_events(&mut events);
    Ok(((), events, Vec::new()))
}

/// Runs Phase A end-of-round convoy operations, convoy routes, and `max_rounds` victory check.
fn run_end_of_round_convoys_and_victory(
    world: &mut WorldState,
    events: &mut Vec<AnnotatedDomainEvent>,
    combat_reports: &mut Vec<RawCombatReport>,
) -> Result<(), FowError> {
    let naval_convoy_outcome = resolve_convoy_operations(world).map_err(FowError::from)?;
    events.extend(naval_convoy_outcome.events);
    combat_reports.extend(naval_convoy_outcome.combat_reports);
    let _ = resolve_convoy_routes(world).map_err(FowError::from)?;
    let victory_outcome = evaluate_victory(world, true).map_err(FowError::from)?;
    events.extend(annotate_campaign_events(&victory_outcome.events));
    Ok(())
}

/// Prioritizes headline events ahead of bulk captures and returns Phase A closure outputs.
fn finish_phase_a(
    mut events: Vec<AnnotatedDomainEvent>,
    combat_reports: Vec<RawCombatReport>,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    prioritize_headline_events(&mut events);
    Ok((events, combat_reports))
}

/// Resolves the next turn cursor during Phase A Step 4, running convoys and tiebreak victory on
/// round rollover and returning `Ok(None)` when victory short-circuits turn advance.
fn resolve_step_4_next_cursor(
    world: &mut WorldState,
    completed_turn: u32,
    events: &mut Vec<AnnotatedDomainEvent>,
    combat_reports: &mut Vec<RawCombatReport>,
) -> Result<Option<TurnCursor>, FowError> {
    match compute_next_turn_cursor(world) {
        Ok(cursor) if cursor.turn == completed_turn => Ok(Some(cursor)),
        Ok(cursor) => {
            run_end_of_round_convoys_and_victory(world, events, combat_reports)?;
            if world.turn_meta().victor.is_some() {
                Ok(None)
            } else {
                Ok(Some(cursor))
            }
        }
        Err(ground_error) if ground_error.code == GroundErrorCode::MaxRoundsReached => {
            run_end_of_round_convoys_and_victory(world, events, combat_reports)?;
            if world.turn_meta().victor.is_some() {
                Ok(None)
            } else {
                // Do not forward MaxRoundsReached via From<GroundError> (which maps to MatchEnded).
                Err(sim_fow_error(
                    "max rounds reached without declaring a campaign victor",
                ))
            }
        }
        Err(ground_error) => Err(FowError::from(ground_error)),
    }
}

/// Executes Phase A of `end_turn` inside `FowSession::complete_turn` (`design.md` §2.3.3).
pub(crate) fn run_end_turn_phase_a(
    world: &mut WorldState,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    let completed_turn = world.turn_meta().turn;
    let completed_side = world.turn_meta().active_side;
    let completed_power = world.turn_meta().active_power.clone();
    let mut events = Vec::new();
    let mut combat_reports = Vec::new();

    if world.turn_meta().victor.is_none() && !is_power_capitulated(world, &completed_power) {
        let units_before = world.entities().ground_units.len();
        let decision_report =
            resolve_expired_pending_decisions(world, &completed_power).map_err(FowError::from)?;
        events.extend(reconcile_campaign_pass(
            world,
            &decision_report.events,
            units_before,
        )?);
        if world.turn_meta().victor.is_some() {
            return finish_phase_a(events, combat_reports);
        }
    }

    if world.turn_meta().victor.is_none() && !is_power_capitulated(world, &completed_power) {
        let _ = advance_power_production_queue(world, &completed_power).map_err(FowError::from)?;
    }

    if world.turn_meta().victor.is_none() {
        evaluate_capitulations_and_victory(world, &mut events)?;
        if world.turn_meta().victor.is_some() {
            return finish_phase_a(events, combat_reports);
        }
    }

    let Some(next_cursor) =
        resolve_step_4_next_cursor(world, completed_turn, &mut events, &mut combat_reports)?
    else {
        return finish_phase_a(events, combat_reports);
    };

    advance_to_turn_cursor(world, completed_turn, completed_side, &next_cursor)?;
    if next_cursor.turn == completed_turn {
        let _ =
            start_power_economy_turn(world, &next_cursor.active_power).map_err(FowError::from)?;
    }

    finish_phase_a(events, combat_reports)
}

/// Executes Phase B (Round `T+1` start Steps 8–11) inside `FowSession::mutate_world`
/// (`design.md` §2.3.3).
pub(crate) fn run_end_turn_phase_b(
    world: &mut WorldState,
) -> Result<((), Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    let mut cursor_turn = world.turn_meta().turn;
    let mut cursor_side = world.turn_meta().active_side;
    let mut events = run_round_start_campaign_events(world)?;

    if world.turn_meta().victor.is_some() {
        prioritize_headline_events(&mut events);
        return Ok(((), events, Vec::new()));
    }

    let step_9_ran_for_active = skip_capitulated_powers(
        world,
        &mut cursor_turn,
        &mut cursor_side,
        "capitulated-power skip exceeded major power count during round rollover",
    )?;
    let entering_power = world.turn_meta().active_power.clone();
    let received_transferred_minor = events.iter().any(|annotated| {
        matches!(
            &annotated.event,
            DomainEvent::MinorAligned {
                controlling_major_power,
                ..
            } if controlling_major_power == &entering_power
        )
    });
    if !step_9_ran_for_active && world.turn_meta().victor.is_none() && received_transferred_minor {
        world
            .refresh_power_turn_readiness(&entering_power)
            .map_err(map_sim_to_fow_error)?;
        expire_power_missions(world, &entering_power).map_err(FowError::from)?;
    }

    if world.turn_meta().victor.is_none() {
        let _ = start_power_economy_turn(world, &entering_power).map_err(FowError::from)?;
    }

    prioritize_headline_events(&mut events);
    Ok(((), events, Vec::new()))
}

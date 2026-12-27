//! Shared land turn initialization, sequential active major power cursor progression, and
//! two-phase land turn transition lifecycle reused verbatim by `GroundSliceEngine` and Cut 11
//! `turn_engine` (`G-1`, `G-6`, `INV-3`, `INV-6`).

use sim_core::{MajorPowerId, PlayableSide, SideDef, WorldState};

use crate::calendar::precompute_round_weather;
use crate::diplomacy::playable_side_for_power;
use crate::error::{GroundError, GroundErrorCode, map_sim_error};
use crate::supply::{commit_land_supply_levels, compute_supply_with_weather, recompute_supply};
use crate::types::TurnCursor;

/// Maps [`PlayableSide`] to its canonical within-round execution rank (`Allies` before `Axis`).
const fn playable_side_rank(side: PlayableSide) -> u8 {
    match side {
        PlayableSide::Allies => 0,
        PlayableSide::Axis => 1,
    }
}

/// Initializes Turn-1 land supply without rolling Turn-1 authored weather.
///
/// # Errors
///
/// Returns [`GroundError`] if initial supply recomputation fails.
pub fn initialize_land_state(world: &mut WorldState) -> Result<(), GroundError> {
    recompute_supply(world)
}

/// Computes the next sequential `(turn, active_side, active_power)` cursor across non-capitulated
/// playable major powers (ascending Allies, then ascending Axis, then round rollover).
///
/// # Errors
///
/// Returns [`GroundErrorCode::InvalidTurn`] if the current turn is zero,
/// [`GroundErrorCode::NoActivePowers`] when zero active playable major powers remain,
/// [`GroundErrorCode::MaxRoundsReached`] when round rollover exceeds `CalendarSpec::max_rounds`,
/// or [`GroundErrorCode::IntegerOverflow`] if `turn + 1` overflows `u32::MAX`.
pub fn compute_next_turn_cursor(world: &WorldState) -> Result<TurnCursor, GroundError> {
    let scenario = world.static_scenario();
    let current_turn = world.turn_meta().turn;
    if current_turn == 0 {
        return Err(GroundError::new(
            GroundErrorCode::InvalidTurn,
            "current world turn must be at least 1",
        ));
    }

    let mut allies_powers: Vec<MajorPowerId> = Vec::new();
    let mut axis_powers: Vec<MajorPowerId> = Vec::new();
    for (power_id, power_state) in &world.diplomacy_weather().major_powers {
        if power_state.capitulated {
            continue;
        }
        match scenario.sides().get(&power_state.side_id) {
            Some(SideDef::Playable {
                side: PlayableSide::Allies,
            }) => allies_powers.push(power_id.clone()),
            Some(SideDef::Playable {
                side: PlayableSide::Axis,
            }) => axis_powers.push(power_id.clone()),
            _ => {}
        }
    }

    let ordered_powers: Vec<(PlayableSide, MajorPowerId)> = allies_powers
        .into_iter()
        .map(|power_id| (PlayableSide::Allies, power_id))
        .chain(
            axis_powers
                .into_iter()
                .map(|power_id| (PlayableSide::Axis, power_id)),
        )
        .collect();

    let Some((first_side, first_power)) = ordered_powers.first() else {
        return Err(GroundError::new(
            GroundErrorCode::NoActivePowers,
            "no active playable major powers remain",
        ));
    };

    let current_rank = playable_side_rank(world.turn_meta().active_side);
    let current_power = &world.turn_meta().active_power;

    for (candidate_side, candidate_power) in &ordered_powers {
        if (playable_side_rank(*candidate_side), candidate_power) > (current_rank, current_power) {
            return Ok(TurnCursor {
                turn: current_turn,
                active_side: *candidate_side,
                active_power: candidate_power.clone(),
            });
        }
    }

    // Round rollover: check calendar max_rounds BEFORE checked_add(1) so max_rounds == u32::MAX
    // yields MaxRoundsReached rather than IntegerOverflow.
    if current_turn >= scenario.meta().calendar.max_rounds {
        return Err(GroundError::new(
            GroundErrorCode::MaxRoundsReached,
            "campaign round rollover exceeds calendar max_rounds",
        ));
    }
    let next_turn = current_turn.checked_add(1).ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::IntegerOverflow,
            "campaign turn counter overflowed u32::MAX",
        )
    })?;

    Ok(TurnCursor {
        turn: next_turn,
        active_side: *first_side,
        active_power: first_power.clone(),
    })
}

/// Validates Phase 1 fast-fail cursor and active-power preconditions for
/// [`run_land_turn_transition`].
fn validate_turn_transition_cursor(
    world: &WorldState,
    next: &TurnCursor,
) -> Result<bool, GroundError> {
    if world.turn_meta().victor.is_some() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "cannot transition turn after a campaign victor is declared",
        ));
    }
    if next.turn == 0 {
        return Err(GroundError::new(
            GroundErrorCode::InvalidTurn,
            "target turn must be at least 1",
        ));
    }
    let calendar = &world.static_scenario().meta().calendar;
    if next.turn > calendar.max_rounds {
        return Err(GroundError::new(
            GroundErrorCode::MaxRoundsReached,
            "target turn exceeds calendar max_rounds",
        ));
    }

    let current_turn = world.turn_meta().turn;
    if next.turn != current_turn {
        let expected_next_turn = current_turn.checked_add(1).ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "current turn counter overflowed u32::MAX",
            )
        })?;
        if next.turn != expected_next_turn {
            return Err(GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "target turn must equal current turn or current turn + 1",
            ));
        }
    }

    let power_state = world
        .diplomacy_weather()
        .major_powers
        .get(&next.active_power)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "target active major power does not exist",
            )
        })?;
    if power_state.capitulated {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "capitulated major power cannot become active",
        ));
    }
    if playable_side_for_power(world, &next.active_power) != Some(next.active_side) {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "target active major power does not belong to target active side",
        ));
    }

    Ok(next.turn > current_turn)
}

/// Validates and executes a two-phase land turn transition to `next`, refreshing readiness,
/// rolling round-start weather on round rollover (`next.turn > current.turn`), and recomputing
/// full-map supply.
///
/// # Errors
///
/// Returns [`GroundError`] with zero `WorldState` mutation on invalid turn cursor, post-victory
/// state, bad weather tables, or underlying `sim_core` failures.
pub fn run_land_turn_transition(
    world: &mut WorldState,
    next: &TurnCursor,
) -> Result<(), GroundError> {
    // Phase 1: fast-fail preconditions, then pre-draw weather and precompute supply read-only.
    let is_round_rollover = validate_turn_transition_cursor(world, next)?;
    let rolled_weather = if is_round_rollover {
        Some(precompute_round_weather(world, next.turn)?)
    } else {
        None
    };
    let target_weather = rolled_weather
        .as_ref()
        .unwrap_or(&world.diplomacy_weather().weather_zones);
    let final_supply = compute_supply_with_weather(world, target_weather)?;

    // Phase 2: forward-only commits.
    world
        .advance_turn(next.turn, next.active_side, next.active_power.clone())
        .map_err(map_sim_error)?;
    world
        .refresh_power_turn_readiness(&next.active_power)
        .map_err(map_sim_error)?;
    if let Some(updated_weather) = rolled_weather {
        for (zone_id, weather_state) in updated_weather {
            world
                .set_weather_zone_state(&zone_id, weather_state)
                .map_err(map_sim_error)?;
        }
    }
    commit_land_supply_levels(world, &final_supply)
}

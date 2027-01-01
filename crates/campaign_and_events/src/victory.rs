//! Deterministic permanent campaign victory evaluation across total opposing major-power
//! capitulation and end-of-round `max_rounds` victory-point tiebreak (`G-6`, `INV-6`).

use sim_core::{DiplomaticStatusView, DomainEvent, MAX_JS_SAFE_INT, PlayableSide, WorldState};

use crate::diplomacy::resolve_playable_side;
use crate::error::{CampaignError, map_sim_error};
use crate::types::VictoryOutcome;

/// Evaluates permanent campaign victory by total opposing major-power capitulation or end-of-round
/// `max_rounds` victory-point tiebreak (`PHASE_VICTORY_CHECK`).
///
/// The `max_rounds` victory-point check only triggers when `is_end_of_round` is `true` and
/// `world.turn_meta().turn >= calendar.max_rounds`. Exact victory-point ties and double-extinction
/// (zero surviving majors on both sides) both award victory to `PlayableSide::Allies`.
///
/// Returns [`VictoryOutcome`] containing `winner`, active `allies_vp` and `axis_vp` totals, and a
/// single `DomainEvent::VictoryTriggered` in `events` iff this call transitioned `victor` from
/// `None` to `Some`. Idempotent once `world.turn_meta().victor` is already declared, returning
/// current active VP totals and an empty `events` vector without mutating `WorldState`.
///
/// # Caller Ordering
///
/// Run facility reconciliation (`HexCaptured`) and production pruning (`NationCapitulated`)
/// before calling `evaluate_victory`, call `evaluate_victory(world, true)` while
/// `world.turn_meta().turn` is still the round just completed (before `WorldState::advance_turn`),
/// check `world.turn_meta().victor` between chained phases inside a closure, and skip
/// `advance_turn` once a victor is set. For read-only scoreboard queries without mutating
/// `WorldState`, call [`victory_points`].
///
/// # Errors
///
/// Returns [`crate::CampaignErrorCode::SimCoreError`] if an underlying `sim_core` query or mutator fails.
pub fn evaluate_victory(
    world: &mut WorldState,
    is_end_of_round: bool,
) -> Result<VictoryOutcome, CampaignError> {
    let (allies_vp, axis_vp) = victory_points(world)?;

    if let Some(existing_victor) = world.turn_meta().victor {
        return Ok(VictoryOutcome {
            winner: Some(existing_victor),
            allies_vp,
            axis_vp,
            events: Vec::new(),
        });
    }

    let (active_allies, active_axis) = count_active_major_powers(world);
    // Both double-extinction and Axis-only extinction award victory to `PlayableSide::Allies`
    // under the canonical deterministic tiebreak rule.
    let mut winner = if active_axis == 0 {
        Some(PlayableSide::Allies)
    } else if active_allies == 0 {
        Some(PlayableSide::Axis)
    } else {
        None
    };

    if winner.is_none()
        && is_end_of_round
        && world.turn_meta().turn >= world.static_scenario().meta().calendar.max_rounds
    {
        winner = Some(if axis_vp > allies_vp {
            PlayableSide::Axis
        } else {
            PlayableSide::Allies
        });
    }

    let mut events = Vec::new();
    if let Some(resolved_winner) = winner {
        world.set_victor(resolved_winner).map_err(map_sim_error)?;
        events.push(DomainEvent::VictoryTriggered {
            winner: resolved_winner,
        });
    }

    Ok(VictoryOutcome {
        winner,
        allies_vp,
        axis_vp,
        events,
    })
}

/// Computes read-only `(allies_vp, axis_vp)` victory-point totals controlled by active spawned
/// Allies and Axis nations, clamped to `0..=MAX_JS_SAFE_INT` via checked `i128` arithmetic.
///
/// Safe to invoke mid-campaign or after a victor is declared without mutating `WorldState` or
/// declaring a winner.
///
/// # Errors
///
/// Returns [`crate::CampaignErrorCode::SimCoreError`] if an underlying `sim_core` owner-slot
/// lookup fails.
pub fn victory_points(world: &WorldState) -> Result<(i64, i64), CampaignError> {
    let scenario = world.static_scenario();
    let static_hexes = scenario.static_hexes();
    let diplomacy = world.diplomacy_weather();
    let mut allies_total: i128 = 0;
    let mut axis_total: i128 = 0;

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
        let Some(status) = diplomacy.nation_diplomatic_status(owner_nation) else {
            continue;
        };
        if !status.spawned || status.capitulated {
            continue;
        }
        match resolve_playable_side(scenario, &status.side_id) {
            Some(PlayableSide::Allies) => {
                allies_total = allies_total.saturating_add(i128::from(static_hex.victory_points));
            }
            Some(PlayableSide::Axis) => {
                axis_total = axis_total.saturating_add(i128::from(static_hex.victory_points));
            }
            None => {}
        }
    }

    let safe_limit = i128::from(MAX_JS_SAFE_INT);
    let allies_vp = i64::try_from(allies_total.clamp(0, safe_limit)).unwrap_or(MAX_JS_SAFE_INT);
    let axis_vp = i64::try_from(axis_total.clamp(0, safe_limit)).unwrap_or(MAX_JS_SAFE_INT);
    Ok((allies_vp, axis_vp))
}

/// Counts non-capitulated major powers on `PlayableSide::Allies` and `PlayableSide::Axis`.
fn count_active_major_powers(world: &WorldState) -> (usize, usize) {
    let scenario = world.static_scenario();
    let mut active_allies: usize = 0;
    let mut active_axis: usize = 0;

    for major_state in world.diplomacy_weather().major_powers.values() {
        if major_state.capitulated {
            continue;
        }
        match resolve_playable_side(scenario, &major_state.side_id) {
            Some(PlayableSide::Allies) => active_allies = active_allies.saturating_add(1),
            Some(PlayableSide::Axis) => active_axis = active_axis.saturating_add(1),
            None => {}
        }
    }
    (active_allies, active_axis)
}

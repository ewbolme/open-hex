//! Monotonic Hardware Tech R&D evaluation and atomic start-of-power-turn economy orchestration
//! (`start_power_economy_turn`, `G-2`, `G-4`, `INV-1`, `INV-5`).

use sim_core::{
    BPS_SCALE, EntityRngKey, MajorPowerId, SimDomainId, SimRngKey, TechTrackId, WorldState,
};

use crate::diplomacy::{ensure_active_major_power, ensure_match_active};
use crate::error::{EconomyError, EconomyErrorCode, map_sim_error};
use crate::extraction::stage_industrial_tick;
use crate::queue_sanitization::{count_capitulated_queue_items, sanitize_power_production_queue};
use crate::quotes::clamp_i128_to_safe_i64;
use crate::types::{PowerEconomyTickReport, TechBreakthrough};
use crate::{BASE_PASSIVE_TECH_PROGRESS_BPS, PHASE_RESEARCH_TICK, TECH_VARIANCE_MAX_BPS};

/// Planned per-track research update committed atomically after all pre-checks pass.
struct PlannedTechTrackUpdate {
    track_id: TechTrackId,
    unlocked_new_tier: Option<u8>,
    next_progress_ic: i64,
}

/// Evaluation outcome for one eligible tech track holding positive cumulative investment.
struct TrackTickOutcome {
    update: PlannedTechTrackUpdate,
    breakthrough: Option<TechBreakthrough>,
}

/// Precomputed per-power research track updates and breakthrough telemetry ready for commit.
struct PlannedResearchTick {
    updates: Vec<PlannedTechTrackUpdate>,
    breakthroughs: Vec<TechBreakthrough>,
}

/// Adds passive affinity research progress to `existing_progress`, clamping to safe-JS bounds.
fn compute_updated_track_progress(
    existing_progress: i64,
    next_tier_cost: i64,
    affinity_bps: u16,
) -> Result<i64, EconomyError> {
    let bps_squared = i128::from(BPS_SCALE) * i128::from(BPS_SCALE);
    let passive_ic = if affinity_bps == 0 {
        0_i128
    } else {
        let passive_numerator = i128::from(next_tier_cost)
            .checked_mul(i128::from(BASE_PASSIVE_TECH_PROGRESS_BPS))
            .and_then(|product| product.checked_mul(i128::from(affinity_bps)))
            .ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "passive tech research increment overflowed i128",
                )
            })?;
        (passive_numerator / bps_squared).max(1)
    };

    let updated_progress_sum = i128::from(existing_progress)
        .checked_add(passive_ic)
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "tech progress accumulation overflowed i128",
            )
        })?;
    Ok(clamp_i128_to_safe_i64(updated_progress_sum))
}

/// Draws one unbiased symmetric threshold variance in `-TECH_VARIANCE_MAX_BPS..=+TECH_VARIANCE_MAX_BPS`
/// using the deterministic per-(power, track) `SimRngKey`.
fn draw_tech_variance_bps(
    world: &WorldState,
    power: &MajorPowerId,
    track_id: &TechTrackId,
    variance_span: u64,
) -> Result<i64, EconomyError> {
    let turn_meta = world.turn_meta();
    let rng_key = SimRngKey {
        match_seed: turn_meta.match_seed,
        turn: turn_meta.turn,
        phase_id: PHASE_RESEARCH_TICK,
        domain_id: SimDomainId::Economy,
        entity_key: EntityRngKey::TechResearch {
            major_power: power.clone(),
            tech_track: track_id.clone(),
        },
        action_seq: turn_meta.action_seq,
    };
    let mut draw_index: u32 = 0;
    let raw_sample = rng_key
        .draw_bounded_u64(variance_span, &mut draw_index)
        .map_err(map_sim_error)?;
    let centered_sample = i64::try_from(raw_sample).map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "tech variance PRNG sample exceeded i64 bounds",
        )
    })?;
    Ok(centered_sample - i64::from(TECH_VARIANCE_MAX_BPS))
}

/// Evaluates a keyed-PRNG breakthrough threshold roll against `updated_progress` and plans
/// monotonic tier advancement with non-negative carry-over progress.
fn roll_track_breakthrough(
    track_id: &TechTrackId,
    current_tier: u8,
    max_tier: u8,
    next_tier_cost: i64,
    updated_progress: i64,
    variance_bps: i64,
) -> Result<TrackTickOutcome, EconomyError> {
    let threshold_numerator = i128::from(next_tier_cost)
        .checked_mul(i128::from(BPS_SCALE) + i128::from(variance_bps))
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "tech breakthrough threshold numerator overflowed i128",
            )
        })?;
    let effective_threshold = (threshold_numerator / i128::from(BPS_SCALE)).max(1);

    if i128::from(updated_progress) >= effective_threshold {
        let new_tier = current_tier + 1;
        let remaining_progress_ic = if new_tier < max_tier {
            clamp_i128_to_safe_i64(
                (i128::from(updated_progress) - i128::from(next_tier_cost)).max(0),
            )
        } else {
            0
        };
        Ok(TrackTickOutcome {
            update: PlannedTechTrackUpdate {
                track_id: track_id.clone(),
                unlocked_new_tier: Some(new_tier),
                next_progress_ic: remaining_progress_ic,
            },
            breakthrough: Some(TechBreakthrough {
                track_id: track_id.clone(),
                previous_tier: current_tier,
                new_tier,
                remaining_progress_ic,
            }),
        })
    } else {
        Ok(TrackTickOutcome {
            update: PlannedTechTrackUpdate {
                track_id: track_id.clone(),
                unlocked_new_tier: None,
                next_progress_ic: updated_progress,
            },
            breakthrough: None,
        })
    }
}

/// Evaluates passive progress and keyed-PRNG breakthrough variance for one track, skipping maxed
/// tracks and tracks holding zero cumulative investment without consuming PRNG draws.
fn evaluate_tech_track_tick(
    world: &WorldState,
    power: &MajorPowerId,
    track_id: &TechTrackId,
    track_definition: &sim_core::TechTrackDef,
    affinity_bps: u16,
    existing_progress: i64,
    variance_span: u64,
) -> Result<Option<TrackTickOutcome>, EconomyError> {
    let current_tier = world
        .unlocked_tech_tier(power, track_id)
        .map_err(map_sim_error)?;
    if current_tier >= track_definition.max_tier {
        return Ok(None);
    }

    let next_tier_cost = *track_definition
        .tier_costs_ic
        .get(usize::from(current_tier))
        .ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "tech track missing tier_costs_ic entry for next tier",
            )
        })?;
    if next_tier_cost <= 0 {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "tech track next tier cost must be positive",
        ));
    }

    let updated_progress =
        compute_updated_track_progress(existing_progress, next_tier_cost, affinity_bps)?;
    // Zero-investment invariant: updated_progress == 0 implies zero affinity and zero carried
    // investment, so draw zero PRNG values and leave the track untouched.
    if updated_progress == 0 {
        return Ok(None);
    }

    let variance_bps = draw_tech_variance_bps(world, power, track_id, variance_span)?;
    let outcome = roll_track_breakthrough(
        track_id,
        current_tier,
        track_definition.max_tier,
        next_tier_cost,
        updated_progress,
        variance_bps,
    )?;
    Ok(Some(outcome))
}

/// Evaluates all Hardware Tech R&D tracks for `power` in ascending `TechTrackId` order without
/// mutating `world`.
fn plan_research_tick(
    world: &WorldState,
    power: &MajorPowerId,
) -> Result<PlannedResearchTick, EconomyError> {
    let tech_spec = world.static_scenario().tech();
    let power_affinities = tech_spec.national_affinities.get(power);
    let power_progress = world.economy().tech_progress_ic.get(power);
    let variance_span = u64::try_from(2 * i64::from(TECH_VARIANCE_MAX_BPS) + 1).map_err(|_| {
        EconomyError::new(
            EconomyErrorCode::IntegerOverflow,
            "tech variance span cannot be negative",
        )
    })?;

    let mut updates = Vec::new();
    let mut breakthroughs = Vec::new();

    for (track_id, track_definition) in &tech_spec.tracks {
        let affinity_bps = power_affinities
            .and_then(|tracks| tracks.get(track_id).copied())
            .unwrap_or(0);
        let existing_progress = power_progress
            .and_then(|tracks| tracks.get(track_id).copied())
            .unwrap_or(0);

        if let Some(outcome) = evaluate_tech_track_tick(
            world,
            power,
            track_id,
            track_definition,
            affinity_bps,
            existing_progress,
            variance_span,
        )? {
            updates.push(outcome.update);
            if let Some(breakthrough) = outcome.breakthrough {
                breakthroughs.push(breakthrough);
            }
        }
    }

    Ok(PlannedResearchTick {
        updates,
        breakthroughs,
    })
}

/// Runs start-of-power-turn deposit extraction, VP × mobilization manpower replenishment, pure
/// national-aggregate Military Factory scaling, capitulated-order pruning, and Hardware Tech R&D.
///
/// Factory scaling evaluates strictly against turn-start pre-breakthrough `unlocked_tech_tier`
/// (`PHASE_POWER_ECONOMY_START (210) < PHASE_RESEARCH_TICK (230)`), while newly unlocked tiers
/// apply immediately to same-turn actions and subsequent turns' factory scaling. When zero
/// capitulated orders exist in `power`'s queue, `set_production_queue` is skipped.
///
/// # Errors
///
/// Returns [`EconomyErrorCode::MatchEnded`] when a victor is declared,
/// [`EconomyErrorCode::InactivePower`] when `power` has capitulated,
/// [`EconomyErrorCode::PreconditionFailed`] when `power` is unknown or surviving queued items
/// have zero operational command nodes during pruning, [`EconomyErrorCode::IntegerOverflow`], or
/// [`EconomyErrorCode::SimCoreError`] with strictly zero `WorldState` mutation.
pub fn start_power_economy_turn(
    world: &mut WorldState,
    power: &MajorPowerId,
) -> Result<PowerEconomyTickReport, EconomyError> {
    ensure_match_active(world)?;
    let _ = ensure_active_major_power(world, power)?;

    let industrial_tick = stage_industrial_tick(world, power)?;
    let capitulated_order_count = count_capitulated_queue_items(world, power);
    let planned_queue = if capitulated_order_count > 0 {
        Some(sanitize_power_production_queue(world, power)?)
    } else {
        None
    };
    let planned_research = plan_research_tick(world, power)?;

    // Commit phase: write sanitized production queue strictly first when pruning occurred.
    let pruned_capitulated_count = if let Some(sanitized_queue) = planned_queue {
        let removed_count = sanitized_queue.pruned_capitulated_count;
        world
            .set_production_queue(power, sanitized_queue.items)
            .map_err(map_sim_error)?;
        removed_count
    } else {
        0
    };

    world
        .set_power_economy(power, industrial_tick.staged_stockpile)
        .map_err(map_sim_error)?;

    for tech_update in planned_research.updates {
        if let Some(new_tier) = tech_update.unlocked_new_tier {
            world
                .advance_unlocked_tech_tier(power, &tech_update.track_id, new_tier)
                .map_err(map_sim_error)?;
        }
        world
            .set_tech_progress_ic(power, &tech_update.track_id, tech_update.next_progress_ic)
            .map_err(map_sim_error)?;
    }

    Ok(PowerEconomyTickReport {
        power_id: power.clone(),
        extracted_materials: industrial_tick.extracted_materials,
        extracted_fuel: industrial_tick.extracted_fuel,
        manpower_gained: industrial_tick.manpower_gained,
        nominal_ic: industrial_tick.nominal_ic,
        produced_ic: industrial_tick.produced_ic,
        consumed_materials: industrial_tick.consumed_materials,
        ic_headroom_bps: industrial_tick.ic_headroom_bps,
        breakthroughs: planned_research.breakthroughs,
        pruned_capitulated_count,
    })
}

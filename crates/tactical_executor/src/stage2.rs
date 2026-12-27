//! Pure own-side Stage 2a delta projection enforcing strict Fog-of-War isolation
//! (`design.md` §2.3.4 #1, `CINV-2`, `RSK-072`, `RSK-125`).

use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::{FowView, Stage2ValidationView};
use sim_core::{EventId, MajorPowerId, MaterialId, NationId, SafeI64, TechTrackId};

use crate::dto::Stage2aDeltaSummary;
use crate::error::{TacticalError, TacticalErrorCode};

/// Computes `after_value - before_value` using checked `i64` arithmetic and `SafeI64` range bounds.
fn checked_safe_delta(
    before_value: SafeI64,
    after_value: SafeI64,
) -> Result<SafeI64, TacticalError> {
    let raw_delta = after_value
        .get()
        .checked_sub(before_value.get())
        .ok_or_else(|| {
            TacticalError::new(
                TacticalErrorCode::IntegerOverflow,
                "Stage 2a economic delta overflowed i64 bounds",
            )
        })?;
    SafeI64::new(raw_delta).map_err(|_| {
        TacticalError::new(
            TacticalErrorCode::IntegerOverflow,
            "Stage 2a economic delta exceeded JSON-safe 53-bit integer bounds",
        )
    })
}

/// Computes non-zero material stockpile deltas across the union `before ∪ after`.
fn compute_material_deltas(
    before_materials: &BTreeMap<MaterialId, SafeI64>,
    after_materials: &BTreeMap<MaterialId, SafeI64>,
) -> Result<BTreeMap<MaterialId, SafeI64>, TacticalError> {
    let zero_safe = SafeI64::new(0).map_err(|_| {
        TacticalError::new(
            TacticalErrorCode::IntegerOverflow,
            "failed to construct zero SafeI64",
        )
    })?;
    let all_material_ids: BTreeSet<&MaterialId> = before_materials
        .keys()
        .chain(after_materials.keys())
        .collect();
    let mut deltas = BTreeMap::new();
    for material_id in all_material_ids {
        let before_amount = before_materials
            .get(material_id)
            .copied()
            .unwrap_or(zero_safe);
        let after_amount = after_materials
            .get(material_id)
            .copied()
            .unwrap_or(zero_safe);
        let delta = checked_safe_delta(before_amount, after_amount)?;
        if delta.get() != 0 {
            deltas.insert(material_id.clone(), delta);
        }
    }
    Ok(deltas)
}

/// Collects tech tracks whose unlocked tier strictly increased for `active_power`, mapped to `after_tier`.
fn compute_unlocked_tech_tier_changes(
    before: &FowView,
    after: &FowView,
    active_power: &MajorPowerId,
) -> BTreeMap<TechTrackId, u8> {
    let before_tracks = before.economy.unlocked_tech_tier.get(active_power);
    let mut tier_changes = BTreeMap::new();
    if let Some(after_tracks) = after.economy.unlocked_tech_tier.get(active_power) {
        for (track_id, &after_tier) in after_tracks {
            let before_tier = before_tracks
                .and_then(|tracks| tracks.get(track_id).copied())
                .unwrap_or(0);
            if after_tier > before_tier {
                tier_changes.insert(track_id.clone(), after_tier);
            }
        }
    }
    tier_changes
}

/// Collects nations transitioning publicly from `belligerent == false` to `true`, sorted ascending.
fn collect_belligerent_transitions(before: &FowView, after: &FowView) -> Vec<NationId> {
    let mut newly_belligerent = BTreeSet::new();
    for (power_id, after_power) in &after.diplomacy.major_powers {
        let transitioned = after_power.belligerent
            && before
                .diplomacy
                .major_powers
                .get(power_id)
                .is_some_and(|before_power| !before_power.belligerent);
        if transitioned {
            newly_belligerent.insert(NationId::Major {
                id: power_id.clone(),
            });
        }
    }
    for (minor_id, after_minor) in &after.diplomacy.minor_nations {
        let transitioned = after_minor.belligerent
            && before
                .diplomacy
                .minor_nations
                .get(minor_id)
                .is_some_and(|before_minor| !before_minor.belligerent);
        if transitioned {
            newly_belligerent.insert(NationId::Minor {
                id: minor_id.clone(),
            });
        }
    }
    newly_belligerent.into_iter().collect()
}

/// Collects pending decisions owned by `active_power` present in `before` and absent in `after`.
fn collect_resolved_pending_decisions(
    before: &FowView,
    after: &FowView,
    active_power: &MajorPowerId,
) -> Vec<EventId> {
    before
        .diplomacy
        .pending_decisions
        .iter()
        .filter(|(event_id, owner)| {
            *owner == active_power && !after.diplomacy.pending_decisions.contains_key(*event_id)
        })
        .map(|(event_id, _)| event_id.clone())
        .collect()
}

/// Derives strictly own-side economic, research, production, belligerency, and decision deltas
/// across `(before, after)` without inspecting map visibility or enemy private fields (`CINV-2`).
///
/// # Errors
///
/// Returns [`TacticalErrorCode::InvalidScope`] on cross-view side/turn/power/stockpile mismatches,
/// or [`TacticalErrorCode::IntegerOverflow`] if safe integer or queue count conversions overflow.
pub fn compute_stage2a_delta_summary(
    before: &FowView,
    after: &Stage2ValidationView,
    active_power: &MajorPowerId,
    committed_action_count: u32,
) -> Result<Stage2aDeltaSummary, TacticalError> {
    let after_view = after.as_fow_view();
    if before.viewing_side != after_view.viewing_side
        || before.turn != after_view.turn
        || &before.active_power != active_power
        || &after_view.active_power != active_power
    {
        return Err(TacticalError::new(
            TacticalErrorCode::InvalidScope,
            "Stage 2a delta views do not match viewing side, turn, or active power",
        ));
    }

    let economy_before = before
        .economy
        .stockpiles
        .get(active_power)
        .ok_or_else(|| {
            TacticalError::new(
                TacticalErrorCode::InvalidScope,
                "active major power stockpile is absent from pre-Stage-2 view",
            )
        })?
        .clone();
    let economy_after = after_view
        .economy
        .stockpiles
        .get(active_power)
        .ok_or_else(|| {
            TacticalError::new(
                TacticalErrorCode::InvalidScope,
                "active major power stockpile is absent from Stage-2 validation view",
            )
        })?
        .clone();

    let fuel_delta = checked_safe_delta(economy_before.fuel, economy_after.fuel)?;
    let manpower_delta = checked_safe_delta(economy_before.manpower, economy_after.manpower)?;
    let available_ic_delta =
        checked_safe_delta(economy_before.available_ic, economy_after.available_ic)?;
    let material_deltas =
        compute_material_deltas(&economy_before.materials, &economy_after.materials)?;
    let unlocked_tech_tier_changes =
        compute_unlocked_tech_tier_changes(before, after_view, active_power);

    let before_queue_len = before
        .economy
        .production_queue
        .get(active_power)
        .map_or(0, Vec::len);
    let after_queue_len = after_view
        .economy
        .production_queue
        .get(active_power)
        .map_or(0, Vec::len);
    let newly_queued_production_count =
        u32::try_from(after_queue_len.saturating_sub(before_queue_len)).map_err(|_| {
            TacticalError::new(
                TacticalErrorCode::IntegerOverflow,
                "newly queued production item count exceeded u32 range",
            )
        })?;

    let belligerent_changed_to_true = collect_belligerent_transitions(before, after_view);
    let resolved_pending_decisions =
        collect_resolved_pending_decisions(before, after_view, active_power);

    Ok(Stage2aDeltaSummary {
        major_power_id: active_power.clone(),
        turn: before.turn,
        committed_action_count,
        economy_before,
        economy_after,
        fuel_delta,
        manpower_delta,
        available_ic_delta,
        material_deltas,
        unlocked_tech_tier_changes,
        newly_queued_production_count,
        belligerent_changed_to_true,
        resolved_pending_decisions,
    })
}

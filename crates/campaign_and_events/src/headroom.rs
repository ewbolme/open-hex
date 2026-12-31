//! Conservative `O(1)` `next_entity_seq` headroom accounting guarding pre-commit entity
//! allocations against `u64::MAX` overflow (`G-2`, `G-4`, `INV-3`, `REV-026`).

use sim_core::{EventEffect, MinorNationId, NationId, StaticScenario, WorldState};

use crate::error::{CampaignError, CampaignErrorCode};

/// Counts conservative maximum entity spawns for one minor nation's dormant mobilization roster.
pub(crate) fn count_minor_mobilization_spawns(
    scenario: &StaticScenario,
    minor_id: &MinorNationId,
) -> Result<u128, CampaignError> {
    let roster_len = scenario
        .minor_mobilization_forces()
        .get(minor_id)
        .map_or(0, Vec::len);
    widen_usize_to_u128(roster_len)
}

/// Sums conservative maximum entity spawns across all spawning effects in `effects`.
pub(crate) fn count_effect_slice_max_spawns(
    scenario: &StaticScenario,
    effects: &[EventEffect],
) -> Result<u128, CampaignError> {
    let mut total_spawns: u128 = 0;
    for effect in effects {
        let effect_spawns = match effect {
            EventEffect::DeclareWar { target, .. } => match target {
                NationId::Minor { id } => count_minor_mobilization_spawns(scenario, id)?,
                NationId::Major { .. } => 0,
            },
            EventEffect::AlignMinor { minor_nation, .. }
            | EventEffect::SpawnMinorNation { minor_nation, .. } => {
                count_minor_mobilization_spawns(scenario, minor_nation)?
            }
            EventEffect::SpawnUnit { .. } => 1,
            EventEffect::SetBelligerent { .. }
            | EventEffect::TransferHexes { .. }
            | EventEffect::AdjustMorale { .. }
            | EventEffect::AdjustMobilization { .. }
            | EventEffect::SetDecisionFlag { .. }
            | EventEffect::GrantResources { .. }
            | EventEffect::TriggerVictory { .. } => 0,
        };
        total_spawns = checked_add_u128(total_spawns, effect_spawns)?;
    }
    Ok(total_spawns)
}

/// Enforces the pre-commit conservative `O(1)` `next_entity_seq` headroom check whenever
/// `max_new_spawns > 0`, returning [`CampaignErrorCode::IntegerOverflow`] pre-mutation if violated.
pub(crate) fn ensure_next_entity_seq_headroom(
    world: &WorldState,
    max_new_spawns: u128,
) -> Result<(), CampaignError> {
    if max_new_spawns == 0 {
        return Ok(());
    }
    let existing_entities = count_live_entities(world)?;
    let next_sequence = u128::from(world.turn_meta().next_entity_seq);
    let projected_head = checked_add_u128(next_sequence, existing_entities)?;
    let projected_total = checked_add_u128(projected_head, max_new_spawns)?;
    if projected_total >= u128::from(u64::MAX) {
        return Err(CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "next_entity_seq lacks sufficient headroom for entity allocation",
        ));
    }
    Ok(())
}

/// Adds two `u128` counts with overflow mapped to [`CampaignErrorCode::IntegerOverflow`].
pub(crate) fn checked_add_u128(left: u128, right: u128) -> Result<u128, CampaignError> {
    left.checked_add(right).ok_or_else(|| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "u128 headroom addition overflowed",
        )
    })
}

/// Counts all currently live entities across `world.entities()` using checked `u128` widening.
fn count_live_entities(world: &WorldState) -> Result<u128, CampaignError> {
    let entities = world.entities();
    let mut total = widen_usize_to_u128(entities.ground_units.len())?;
    total = checked_add_u128(total, widen_usize_to_u128(entities.port_ships.len())?)?;
    for task_force in entities.task_forces.values() {
        total = checked_add_u128(total, widen_usize_to_u128(task_force.ships.len())?)?;
    }
    total = checked_add_u128(total, widen_usize_to_u128(entities.air_wings.len())?)?;
    Ok(total)
}

/// Widens a `usize` count into `u128`, mapping conversion failure to `IntegerOverflow`.
fn widen_usize_to_u128(count: usize) -> Result<u128, CampaignError> {
    u128::try_from(count).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "entity count exceeded u128 bounds",
        )
    })
}

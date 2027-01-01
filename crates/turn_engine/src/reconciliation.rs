//! Cross-domain event reconciliation, deliberate `AttackHex` pre-checks and combat-support
//! fencing, and intra-closure headline-event prioritization (`G-3`, `INV-2`, `INV-4`, `INV-6`).

use std::collections::BTreeSet;

use campaign_and_events::annotate_campaign_events;
use economy_and_production::prune_capitulated_production_orders;
use fog_of_war::{AnnotatedDomainEvent, FowError, RawCombatReport};
use ground_and_supply::{execute_ground_action, recompute_supply};
use naval_and_air_ops::{
    NavalAirErrorCode, clear_ground_attack_support, expire_power_missions,
    reconcile_captured_facility, resolve_ground_attack_support,
};
use sim_core::{DomainEvent, GroundAction, HexCoord, HexId, NationId, UnitId, WorldState};

use crate::error::{map_sim_to_fow_error, sim_fow_error};

/// Stably partitions non-`HexCaptured` headline events ahead of bulk `HexCaptured` entries
/// while preserving exact relative order within each partition (`design.md` §2.3.5).
pub(crate) fn prioritize_headline_events(events: &mut Vec<AnnotatedDomainEvent>) {
    let mut headline_events = Vec::with_capacity(events.len());
    let mut capture_events = Vec::new();
    for annotated in events.drain(..) {
        if matches!(annotated.event, DomainEvent::HexCaptured { .. }) {
            capture_events.push(annotated);
        } else {
            headline_events.push(annotated);
        }
    }
    headline_events.extend(capture_events);
    *events = headline_events;
}

/// Returns `true` iff `event` requires a post-pass supply recomputation outside turn transitions.
const fn event_requires_supply_refresh(event: &DomainEvent) -> bool {
    matches!(
        event,
        DomainEvent::HexCaptured { .. }
            | DomainEvent::WarEntered { .. }
            | DomainEvent::MinorAligned { .. }
            | DomainEvent::MinorSpawned { .. }
            | DomainEvent::NationCapitulated { .. }
    )
}

/// Reconciles distinct captured port/airfield `HexId`s from `events` in ascending `HexId` order
/// against live post-step ownership, skipping hexes whose live owner is `None` (`design.md`
/// §2.3.4 Item 1).
pub(crate) fn reconcile_captured_facilities(
    world: &mut WorldState,
    events: &[DomainEvent],
) -> Result<Vec<AnnotatedDomainEvent>, FowError> {
    let mut facility_hex_ids = BTreeSet::new();
    for event in events {
        let DomainEvent::HexCaptured { hex, .. } = event else {
            continue;
        };
        let hex_id = world.hex_id(*hex).map_err(map_sim_to_fow_error)?;
        let static_hex = world
            .static_scenario()
            .static_hex(hex_id)
            .map_err(map_sim_to_fow_error)?;
        if static_hex.port_level > 0 || static_hex.airfield_level > 0 {
            facility_hex_ids.insert(hex_id);
        }
    }

    let mut reconciled_events = Vec::new();
    for hex_id in facility_hex_ids {
        let owner_slot = world
            .hex_dynamic(hex_id)
            .map_err(map_sim_to_fow_error)?
            .owner;
        let Some(live_owner_slot) = owner_slot else {
            continue;
        };
        let live_owner = world
            .nation_for_slot(live_owner_slot)
            .map_err(map_sim_to_fow_error)?
            .clone();
        let outcome =
            reconcile_captured_facility(world, hex_id, &live_owner).map_err(FowError::from)?;
        reconciled_events.extend(outcome.events);
    }

    Ok(reconciled_events)
}

/// Extracts raw `DomainEvent`s from `events`, reconciles any captured port/airfield facilities
/// against live ownership, and appends emitted `FacilityReconciled` events to `events`.
pub(crate) fn reconcile_annotated_facilities(
    world: &mut WorldState,
    events: &mut Vec<AnnotatedDomainEvent>,
) -> Result<(), FowError> {
    let raw_events: Vec<DomainEvent> = events
        .iter()
        .map(|annotated| annotated.event.clone())
        .collect();
    events.extend(reconcile_captured_facilities(world, &raw_events)?);
    Ok(())
}

/// Annotates `raw_events` from a campaign pass, reconciles captured facilities, performs
/// capitulation queue pruning and defensive mission expiry, and refreshes supply when triggered
/// (`design.md` §2.3.4).
pub(crate) fn reconcile_campaign_pass(
    world: &mut WorldState,
    raw_events: &[DomainEvent],
    ground_units_before: usize,
) -> Result<Vec<AnnotatedDomainEvent>, FowError> {
    let mut annotated_events = annotate_campaign_events(raw_events);
    annotated_events.extend(reconcile_captured_facilities(world, raw_events)?);

    for event in raw_events {
        let DomainEvent::NationCapitulated { nation, .. } = event else {
            continue;
        };
        if world.turn_meta().victor.is_none() {
            let _ = prune_capitulated_production_orders(world, nation).map_err(FowError::from)?;
        }
        if let NationId::Major { id } = nation {
            expire_power_missions(world, id).map_err(FowError::from)?;
        }
    }

    let spawned_ground_unit = world.entities().ground_units.len() > ground_units_before;
    let triggered_by_event = raw_events.iter().any(event_requires_supply_refresh);
    if world.turn_meta().victor.is_none() && (triggered_by_event || spawned_ground_unit) {
        recompute_supply(world).map_err(FowError::from)?;
    }

    Ok(annotated_events)
}

/// Checks live unit existence, positive strength, and effective ground stats for `unit_id`.
fn validate_live_ground_combatant(
    world: &WorldState,
    unit_id: &UnitId,
    missing_message: &'static str,
    stats_message: &'static str,
) -> Result<(), FowError> {
    let unit = world
        .entities()
        .ground_units
        .get(unit_id)
        .ok_or_else(|| sim_fow_error(missing_message))?;
    if unit.strength_bps == 0 {
        return Err(sim_fow_error(missing_message));
    }
    let _ = world
        .static_scenario()
        .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)
        .map_err(|_| sim_fow_error(stats_message))?;
    Ok(())
}

/// Runs the four read-only deliberate `AttackHex` pre-checks (`hex_id`, live attacker/defender
/// `strength_bps > 0`, `effective_ground_stats`, and target `weather_zones`) prior to invoking
/// combat support (`design.md` §2.3.2).
pub(crate) fn precheck_attack_hex_inputs(
    world: &WorldState,
    attacker_id: &UnitId,
    target_hex: HexCoord,
) -> Result<HexId, FowError> {
    let target_hex_id = world
        .hex_id(target_hex)
        .map_err(|_| sim_fow_error("attack target hex is outside map bounds"))?;

    validate_live_ground_combatant(
        world,
        attacker_id,
        "attacking ground unit is missing or destroyed",
        "attacking ground unit stats are unavailable",
    )?;

    let defender_id = world
        .ground_unit_at(target_hex_id)
        .ok_or_else(|| sim_fow_error("attack target hex has no defending ground unit"))?;
    validate_live_ground_combatant(
        world,
        defender_id,
        "defending ground unit is missing or destroyed",
        "defending ground unit stats are unavailable",
    )?;

    let target_static = world
        .static_scenario()
        .static_hex(target_hex_id)
        .map_err(|_| sim_fow_error("attack target static hex metadata is missing"))?;
    let weather_zone_id = world
        .static_scenario()
        .weather_zone_for_slot(target_static.weather_zone)
        .map_err(|_| sim_fow_error("attack target weather zone slot is invalid"))?;
    if !world
        .diplomacy_weather()
        .weather_zones
        .contains_key(weather_zone_id)
    {
        return Err(sim_fow_error(
            "attack target weather zone is missing from world state",
        ));
    }

    Ok(target_hex_id)
}

/// Executes deliberate `AttackHex` with strict Option 1 write-fence classification, returning
/// `(error, should_poison)` on failure and unconditionally clearing `combat_support`.
pub(crate) fn execute_attack_hex_fenced(
    world: &mut WorldState,
    attacker_id: &UnitId,
    target_hex: HexCoord,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), (FowError, bool)> {
    let target_hex_id = precheck_attack_hex_inputs(world, attacker_id, target_hex)
        .map_err(|error| (error, false))?;

    let support_outcome = match resolve_ground_attack_support(world, target_hex_id) {
        Ok(outcome) => outcome,
        Err(naval_error) => {
            clear_ground_attack_support(world);
            let should_poison = naval_error.code != NavalAirErrorCode::PreconditionFailed;
            return Err((FowError::from(naval_error), should_poison));
        }
    };

    let attack_action = GroundAction::AttackHex {
        attacker_id: attacker_id.clone(),
        target_hex,
    };
    let ground_result = execute_ground_action(world, &attack_action);
    clear_ground_attack_support(world);

    let ground_outcome =
        ground_result.map_err(|ground_error| (FowError::from(ground_error), true))?;

    let mut events = support_outcome.events;
    events.extend(ground_outcome.events);
    let mut combat_reports = support_outcome.combat_reports;
    combat_reports.extend(ground_outcome.combat_reports);
    Ok((events, combat_reports))
}

/// Executes deliberate `AttackHex` combat-support setup, ground combat, and unconditional
/// `clear_ground_attack_support` teardown (`design.md` §2.3.2).
#[cfg(test)]
pub(crate) fn execute_attack_hex_step(
    world: &mut WorldState,
    attacker_id: &UnitId,
    target_hex: HexCoord,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    execute_attack_hex_fenced(world, attacker_id, target_hex).map_err(|(error, _)| error)
}

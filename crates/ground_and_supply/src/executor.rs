//! Two-phase pre-validate-then-commit live execution for all five `GroundAction` variants
//! (`MoveUnit`, `AttackHex`, `EntrenchUnit`, `MoveFieldHq`, `ReassignCommand`) with Fog-of-War
//! contact resolution and `PowerEconomyState` frame preservation (`G-4`, `INV-2`, `INV-3`,
//! `INV-4`).

use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::{
    AnnotatedDomainEvent, CombatDomain, EventAttribution, SideVisibility, apply_recon_sweep,
    derive_side_visibility,
};
use sim_core::{
    CommandNodeId, CommandNodeKind, CommandableEntityRef, DomainEvent, GroundAction,
    GroundUnitLocation, HexCoord, HexDynamicState, HexId, MajorPowerId, NationId,
    PowerEconomyState, SideId, UnitId, WorldState, hex_distance,
};

use crate::capture::{apply_capture_subpass_a, reconcile_overrun_field_hqs};
use crate::combat::{
    commit_ground_combat, draw_combat_rolls, prepare_ground_combat,
    resolve_ground_combat_with_rolls,
};
use crate::diplomacy::{
    adjacent_hostile_zoc_hexes, is_hex_owned_by_active_side, is_nation_active,
    resolve_active_controller, resolve_active_power_and_side, side_id_for_nation,
};
use crate::error::{GroundError, GroundErrorCode, map_fow_error, map_sim_error};
use crate::movement::{attack_fuel_cost, move_fuel_cost, step_movement_cost_world};
use crate::types::{GroundActionOutcome, GroundCombatRequest};
use crate::{
    FIELD_HQ_MOVE_RANGE_HEXES, MAX_ENTRENCHMENT, PHASE_GROUND_COMBAT, PHASE_SURPRISE_AMBUSH,
    SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS, SURPRISE_AMBUSH_DEFENDER_BONUS_BPS,
};

/// Verified Phase 1 acting land unit owned and controlled by the active major power.
struct VerifiedLandActor {
    owner_nation: NationId,
    start_hex: HexId,
    start_coordinate: HexCoord,
    strength_bps: u16,
    movement_points_remaining: u8,
    entrenchment: u8,
    max_movement_points: u8,
    fuel_use: u16,
}

/// Phase 1 step-simulation outcome for `MoveUnit` carried into the unified 5-step Phase 2 commit.
enum MoveUnitDisposition {
    /// Path completed normally without early contact or exhaustion.
    Normal,
    /// Movement stopped early without emitting a contact event (spotted terminal ZOC or MP exhaustion).
    Halted { final_has_acted: bool },
    /// Movement halted due to unseen or intermediate hostile Zone of Control.
    ZocContact {
        halted_coordinate: HexCoord,
        contact_hexes: Vec<HexId>,
    },
    /// Movement collided with an unseen hostile ground unit.
    SurpriseEncounter {
        spotted_enemy_hex: HexId,
        spotted_enemy_coordinate: HexCoord,
        spotted_enemy_unit_id: UnitId,
        defender_side_id: SideId,
        pre_drawn_rolls: Option<(u16, u16)>,
    },
    /// Movement collided defensively with an unseen non-friendly, non-hostile ground unit.
    NonHostileHalt { occupant_hex: HexId },
}

/// Mutable step-simulation cursor updated across `MoveUnit` Phase 1 path stepping.
struct MoveStepTracker {
    previous_hex: HexId,
    last_unoccupied_hex: HexId,
    remaining_mp: u8,
    mp_spent_total: u8,
    mp_spent_at_halting_hex: u8,
    capturable_steps: Vec<HexId>,
    halting_hex: HexId,
    final_remaining_mp: u8,
    disposition: MoveUnitDisposition,
}

/// Complete Phase 1 read-only plan for committing `GroundAction::MoveUnit` in Phase 2.
struct MoveUnitPlan {
    active_power: MajorPowerId,
    active_side_id: SideId,
    unit_id: UnitId,
    owner_nation: NationId,
    start_hex: HexId,
    halting_hex: HexId,
    final_remaining_mp: u8,
    final_has_acted: bool,
    fuel_to_deduct: i64,
    capturable_steps: Vec<HexId>,
    recon_hexes: Vec<HexId>,
    disposition: MoveUnitDisposition,
}

/// Validates global execution guards (`victor.is_none()`, `action_seq < u64::MAX`, active power)
/// and returns `(active_power, active_side_id)`.
fn validate_execution_header(world: &WorldState) -> Result<(MajorPowerId, SideId), GroundError> {
    if world.turn_meta().victor.is_some() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "cannot execute ground action after campaign victory",
        ));
    }
    if world.turn_meta().action_seq.checked_add(1).is_none() {
        return Err(GroundError::new(
            GroundErrorCode::IntegerOverflow,
            "action_seq reached u64::MAX ceiling",
        ));
    }
    resolve_active_power_and_side(world)
}

/// Validates a land-deployed ground unit controlled by `active_power` with `!has_acted`.
fn verify_land_actor(
    world: &WorldState,
    active_power: &MajorPowerId,
    unit_id: &UnitId,
) -> Result<VerifiedLandActor, GroundError> {
    let unit = world.entities().ground_units.get(unit_id).ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "ground unit does not exist",
        )
    })?;
    let controller = resolve_active_controller(world, &unit.owner_nation)?;
    if &controller != active_power {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "ground unit is not controlled by active major power",
        ));
    }
    if unit.has_acted {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "ground unit has already acted this turn",
        ));
    }
    let GroundUnitLocation::LandHex { hex: start_hex } = unit.location else {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "embarked ground unit cannot execute land ground actions",
        ));
    };
    let start_coordinate = world.hex_coord(start_hex).map_err(map_sim_error)?;
    let stats = world
        .static_scenario()
        .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)
        .map_err(map_sim_error)?;

    Ok(VerifiedLandActor {
        owner_nation: unit.owner_nation.clone(),
        start_hex,
        start_coordinate,
        strength_bps: unit.strength_bps,
        movement_points_remaining: unit.movement_points_remaining,
        entrenchment: unit.entrenchment,
        max_movement_points: stats.movement_points,
        fuel_use: stats.fuel_use,
    })
}

/// Returns a reference to `power`'s economy stockpile, failing closed when absent.
fn power_economy_stockpile<'a>(
    world: &'a WorldState,
    power: &MajorPowerId,
) -> Result<&'a PowerEconomyState, GroundError> {
    world.economy().stockpiles.get(power).ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "active power economy stockpile is missing",
        )
    })
}

/// Returns the current fuel stockpile of `power`, failing closed if its economy entry is missing.
fn power_fuel_stockpile(world: &WorldState, power: &MajorPowerId) -> Result<i64, GroundError> {
    Ok(power_economy_stockpile(world, power)?.fuel)
}

/// Deducts `fuel_cost` strictly from `power`'s fuel stockpile while preserving `materials`,
/// `manpower`, `available_ic`, and `last_ic_headroom_bps` verbatim.
fn deduct_power_fuel(
    world: &mut WorldState,
    power: &MajorPowerId,
    fuel_cost: i64,
) -> Result<(), GroundError> {
    if fuel_cost == 0 {
        return Ok(());
    }
    let current_fuel = power_fuel_stockpile(world, power)?;
    let updated_fuel = current_fuel.checked_sub(fuel_cost).ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::IntegerOverflow,
            "fuel deduction underflowed i64",
        )
    })?;
    if updated_fuel < 0 {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "insufficient fuel stockpile for deduction",
        ));
    }
    let mut updated_stockpile = power_economy_stockpile(world, power)?.clone();
    updated_stockpile.fuel = updated_fuel;
    world
        .set_power_economy(power, updated_stockpile)
        .map_err(map_sim_error)
}

/// Lazily derives and caches `active_side_id`'s [`SideVisibility`] mask only when required.
fn ensure_side_visibility<'a>(
    world: &WorldState,
    active_side_id: &SideId,
    cached_visibility: &'a mut Option<SideVisibility>,
) -> Result<&'a SideVisibility, GroundError> {
    if cached_visibility.is_none() {
        *cached_visibility =
            Some(derive_side_visibility(world, active_side_id).map_err(map_fow_error)?);
    }
    cached_visibility.as_ref().ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "side visibility cache could not be populated",
        )
    })
}

/// Validates diplomatic territory access and active same-side occupancy on one `MoveUnit` step.
fn validate_move_step_territory_and_occupancy(
    world: &WorldState,
    active_power: &MajorPowerId,
    active_side_id: &SideId,
    step_hex: HexId,
    dynamic_hex: &HexDynamicState,
    is_terminal: bool,
) -> Result<(), GroundError> {
    if let Some(owner_slot) = dynamic_hex.owner {
        let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
        let friendly_access = world
            .can_share_friendly_access(active_power, owner_nation)
            .map_err(map_sim_error)?;
        let hostile_access = world
            .can_attack_or_raid(active_power, owner_nation)
            .map_err(map_sim_error)?;
        if !friendly_access && !hostile_access {
            return Err(GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "movement path enters territory without friendly or belligerent access",
            ));
        }
    }

    // Reject active same-side non-belligerent occupancy and terminal friendly-access occupancy.
    if let Some(occupant_id) = world.ground_unit_at(step_hex)
        && let Some(occupant) = world.entities().ground_units.get(occupant_id)
        && is_nation_active(world, &occupant.owner_nation)
        && side_id_for_nation(world, &occupant.owner_nation) == Some(active_side_id)
    {
        let shares_friendly = world
            .can_share_friendly_access(active_power, &occupant.owner_nation)
            .map_err(map_sim_error)?;
        if !shares_friendly || is_terminal {
            return Err(GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "movement path violates same-side occupancy constraints",
            ));
        }
    }
    Ok(())
}

/// Resolves the `ValidationView`-visible air interdiction value for `step_hex`, lazily deriving
/// `SideVisibility` only when a non-owned step has interdiction `>= 50`.
fn visible_step_air_interdiction(
    world: &WorldState,
    active_side_id: &SideId,
    step_hex: HexId,
    dynamic_hex: &HexDynamicState,
    cached_visibility: &mut Option<SideVisibility>,
) -> Result<u16, GroundError> {
    if dynamic_hex.air_interdiction < 50 {
        return Ok(0);
    }
    if is_hex_owned_by_active_side(world, step_hex, active_side_id) {
        return Ok(dynamic_hex.air_interdiction);
    }
    let side_visibility = ensure_side_visibility(world, active_side_id, cached_visibility)?;
    if side_visibility.is_visible(step_hex) {
        Ok(dynamic_hex.air_interdiction)
    } else {
        Ok(0)
    }
}

/// Validates Phase 1 non-hidden structural, diplomatic, and visible MP/fuel preconditions for
/// `MoveUnit`, returning the validated step `HexId`s.
fn validate_move_unit_path(
    world: &WorldState,
    active_power: &MajorPowerId,
    active_side_id: &SideId,
    actor: &VerifiedLandActor,
    path: &[HexCoord],
    cached_visibility: &mut Option<SideVisibility>,
) -> Result<Vec<HexId>, GroundError> {
    if path.is_empty() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "movement path must not be empty",
        ));
    }

    let mut visited = BTreeSet::from([actor.start_hex]);
    let mut step_hexes = Vec::with_capacity(path.len());
    let mut previous_hex = actor.start_hex;
    let mut total_visible_mp: u16 = 0;

    for (step_index, &step_coordinate) in path.iter().enumerate() {
        let is_terminal = step_index + 1 == path.len();
        let step_hex = world.hex_id(step_coordinate).map_err(|_| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "movement path step lies outside map bounds",
            )
        })?;
        if !visited.insert(step_hex) {
            return Err(GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "movement path must be simple and not revisit the origin",
            ));
        }

        let dynamic_hex = world.hex_dynamic(step_hex).map_err(map_sim_error)?;
        validate_move_step_territory_and_occupancy(
            world,
            active_power,
            active_side_id,
            step_hex,
            dynamic_hex,
            is_terminal,
        )?;
        let visible_interdiction = visible_step_air_interdiction(
            world,
            active_side_id,
            step_hex,
            dynamic_hex,
            cached_visibility,
        )?;
        let visible_step_cost =
            step_movement_cost_world(world, previous_hex, step_hex, Some(visible_interdiction))?;
        total_visible_mp = total_visible_mp.saturating_add(u16::from(visible_step_cost));

        step_hexes.push(step_hex);
        previous_hex = step_hex;
    }

    if total_visible_mp > u16::from(actor.movement_points_remaining) {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "cumulative visible movement cost exceeds remaining movement points",
        ));
    }

    let total_visible_mp_u8 = u8::try_from(total_visible_mp).unwrap_or(u8::MAX);
    let required_visible_fuel = move_fuel_cost(
        actor.fuel_use,
        total_visible_mp_u8,
        actor.max_movement_points,
    );
    if power_fuel_stockpile(world, active_power)? < required_visible_fuel {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "insufficient fuel stockpile for visible movement cost",
        ));
    }

    Ok(step_hexes)
}

/// Pre-validates and constructs the `SurpriseEncounter` disposition for a hostile occupant,
/// pre-drawing `PHASE_SURPRISE_AMBUSH` rolls in Phase 1 when `hex_distance == 1`.
#[allow(clippy::too_many_arguments)]
fn plan_hostile_surprise_encounter(
    world: &WorldState,
    unit_id: &UnitId,
    actor_strength_bps: u16,
    halting_hex: HexId,
    step_hex: HexId,
    step_coordinate: HexCoord,
    occupant_id: &UnitId,
    occupant: &sim_core::GroundUnitState,
) -> Result<MoveUnitDisposition, GroundError> {
    let halting_coordinate = world.hex_coord(halting_hex).map_err(map_sim_error)?;
    let defender_side_id = side_id_for_nation(world, &occupant.owner_nation)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::SimCoreError,
                "spotted enemy unit side is missing",
            )
        })?
        .clone();
    let pre_drawn_rolls = if hex_distance(halting_coordinate, step_coordinate) == 1 {
        // Pre-validate ambush combatant preconditions in Phase 1 so Phase 2 Step 5 cannot fail.
        let _ = resolve_active_controller(world, &occupant.owner_nation)?;
        if actor_strength_bps == 0 || occupant.strength_bps == 0 {
            return Err(GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "ambush combatants must have positive combat strength",
            ));
        }
        let _ = world
            .static_scenario()
            .effective_ground_stats(&occupant.unit_type_id, occupant.refit_tier)
            .map_err(map_sim_error)?;
        Some(draw_combat_rolls(
            world,
            PHASE_SURPRISE_AMBUSH,
            unit_id,
            occupant_id,
        )?)
    } else {
        None
    };

    Ok(MoveUnitDisposition::SurpriseEncounter {
        spotted_enemy_hex: step_hex,
        spotted_enemy_coordinate: step_coordinate,
        spotted_enemy_unit_id: occupant_id.clone(),
        defender_side_id,
        pre_drawn_rolls,
    })
}

/// Evaluates friendly-access intermediate transit across `step_hex`, returning `true` when MP
/// exhaustion or hostile ZOC halts movement at `tracker.last_unoccupied_hex`.
fn evaluate_friendly_transit_step(
    world: &WorldState,
    active_power: &MajorPowerId,
    step_hex: HexId,
    tracker: &mut MoveStepTracker,
) -> Result<bool, GroundError> {
    let live_cost = step_movement_cost_world(world, tracker.previous_hex, step_hex, None)?;
    if live_cost >= tracker.remaining_mp {
        tracker.halting_hex = tracker.last_unoccupied_hex;
        tracker.final_remaining_mp = 0;
        tracker.disposition = MoveUnitDisposition::Halted {
            final_has_acted: false,
        };
        return Ok(true);
    }
    tracker.remaining_mp = tracker.remaining_mp.saturating_sub(live_cost);
    tracker.mp_spent_total = tracker.mp_spent_total.saturating_add(live_cost);

    let contact_hexes = adjacent_hostile_zoc_hexes(world, step_hex, active_power)?;
    if !contact_hexes.is_empty() {
        tracker.halting_hex = tracker.last_unoccupied_hex;
        tracker.final_remaining_mp = 0;
        let halted_coordinate = world
            .hex_coord(tracker.halting_hex)
            .map_err(map_sim_error)?;
        tracker.disposition = MoveUnitDisposition::ZocContact {
            halted_coordinate,
            contact_hexes,
        };
        return Ok(true);
    }
    tracker.previous_hex = step_hex;
    Ok(false)
}

/// Evaluates an occupied step during `MoveUnit` Phase 1 simulation, returning `true` when movement
/// halts and the path loop should terminate.
#[allow(clippy::too_many_arguments)]
fn evaluate_occupied_move_step(
    world: &WorldState,
    active_power: &MajorPowerId,
    unit_id: &UnitId,
    actor_strength_bps: u16,
    step_hex: HexId,
    step_coordinate: HexCoord,
    occupant_id: &UnitId,
    tracker: &mut MoveStepTracker,
) -> Result<bool, GroundError> {
    let occupant = world
        .entities()
        .ground_units
        .get(occupant_id)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::SimCoreError,
                "indexed occupying ground unit is missing from entity table",
            )
        })?;

    if world
        .can_attack_or_raid(active_power, &occupant.owner_nation)
        .map_err(map_sim_error)?
        && resolve_active_controller(world, &occupant.owner_nation).is_ok()
    {
        tracker.halting_hex = tracker.last_unoccupied_hex;
        tracker.final_remaining_mp = 0;
        tracker.disposition = plan_hostile_surprise_encounter(
            world,
            unit_id,
            actor_strength_bps,
            tracker.halting_hex,
            step_hex,
            step_coordinate,
            occupant_id,
            occupant,
        )?;
        return Ok(true);
    }

    if world
        .can_share_friendly_access(active_power, &occupant.owner_nation)
        .map_err(map_sim_error)?
    {
        return evaluate_friendly_transit_step(world, active_power, step_hex, tracker);
    }

    tracker.halting_hex = tracker.last_unoccupied_hex;
    tracker.final_remaining_mp = 0;
    tracker.disposition = MoveUnitDisposition::NonHostileHalt {
        occupant_hex: step_hex,
    };
    Ok(true)
}

/// Evaluates an unoccupied step entry during `MoveUnit` Phase 1 simulation, returning `true` when
/// movement halts due to hostile ZOC or zero remaining movement points.
#[allow(clippy::too_many_arguments)]
fn evaluate_unoccupied_move_step(
    world: &WorldState,
    active_power: &MajorPowerId,
    active_side_id: &SideId,
    step_hex: HexId,
    step_coordinate: HexCoord,
    is_terminal: bool,
    cached_visibility: &mut Option<SideVisibility>,
    tracker: &mut MoveStepTracker,
) -> Result<bool, GroundError> {
    let live_cost = step_movement_cost_world(world, tracker.previous_hex, step_hex, None)?;
    let paid_mp = live_cost.min(tracker.remaining_mp);
    tracker.remaining_mp = tracker.remaining_mp.saturating_sub(paid_mp);
    tracker.mp_spent_total = tracker.mp_spent_total.saturating_add(paid_mp);
    tracker.mp_spent_at_halting_hex = tracker.mp_spent_total;
    tracker.last_unoccupied_hex = step_hex;
    tracker.capturable_steps.push(step_hex);
    tracker.previous_hex = step_hex;

    let contact_hexes = adjacent_hostile_zoc_hexes(world, step_hex, active_power)?;
    if !contact_hexes.is_empty() {
        tracker.halting_hex = step_hex;
        tracker.final_remaining_mp = 0;
        let unseen_or_intermediate = if !is_terminal {
            true
        } else {
            let side_visibility = ensure_side_visibility(world, active_side_id, cached_visibility)?;
            contact_hexes
                .iter()
                .any(|&contact_hex| !side_visibility.is_visible(contact_hex))
        };
        if unseen_or_intermediate {
            tracker.disposition = MoveUnitDisposition::ZocContact {
                halted_coordinate: step_coordinate,
                contact_hexes,
            };
        } else {
            tracker.disposition = MoveUnitDisposition::Halted {
                final_has_acted: false,
            };
        }
        return Ok(true);
    }

    if tracker.remaining_mp == 0 {
        tracker.halting_hex = tracker.last_unoccupied_hex;
        tracker.final_remaining_mp = 0;
        tracker.disposition = MoveUnitDisposition::Halted {
            final_has_acted: false,
        };
        return Ok(true);
    }

    Ok(false)
}

/// Simulates validated `MoveUnit` steps read-only and returns the final [`MoveStepTracker`].
fn simulate_move_unit_steps(
    world: &WorldState,
    active_power: &MajorPowerId,
    active_side_id: &SideId,
    unit_id: &UnitId,
    actor: &VerifiedLandActor,
    step_hexes: &[HexId],
    cached_visibility: &mut Option<SideVisibility>,
) -> Result<MoveStepTracker, GroundError> {
    let mut tracker = MoveStepTracker {
        previous_hex: actor.start_hex,
        last_unoccupied_hex: actor.start_hex,
        remaining_mp: actor.movement_points_remaining,
        mp_spent_total: 0,
        mp_spent_at_halting_hex: 0,
        capturable_steps: Vec::new(),
        halting_hex: actor.start_hex,
        final_remaining_mp: actor.movement_points_remaining,
        disposition: MoveUnitDisposition::Normal,
    };

    for (step_index, &step_hex) in step_hexes.iter().enumerate() {
        let is_terminal = step_index + 1 == step_hexes.len();
        let step_coordinate = world.hex_coord(step_hex).map_err(map_sim_error)?;
        let should_stop = if let Some(occupant_id) = world.ground_unit_at(step_hex) {
            evaluate_occupied_move_step(
                world,
                active_power,
                unit_id,
                actor.strength_bps,
                step_hex,
                step_coordinate,
                occupant_id,
                &mut tracker,
            )?
        } else {
            evaluate_unoccupied_move_step(
                world,
                active_power,
                active_side_id,
                step_hex,
                step_coordinate,
                is_terminal,
                cached_visibility,
                &mut tracker,
            )?
        };
        if should_stop {
            break;
        }
    }

    if matches!(tracker.disposition, MoveUnitDisposition::Normal) {
        tracker.halting_hex = tracker.last_unoccupied_hex;
        tracker.final_remaining_mp = tracker.remaining_mp;
    }

    Ok(tracker)
}

/// Maps a simulated [`MoveUnitDisposition`] into `(final_has_acted, recon_hexes)` for Phase 2.
fn disposition_readiness_and_recon(disposition: &MoveUnitDisposition) -> (bool, Vec<HexId>) {
    match disposition {
        MoveUnitDisposition::Normal => (false, Vec::new()),
        MoveUnitDisposition::Halted { final_has_acted } => (*final_has_acted, Vec::new()),
        MoveUnitDisposition::ZocContact { contact_hexes, .. } => (true, contact_hexes.clone()),
        MoveUnitDisposition::SurpriseEncounter {
            spotted_enemy_hex, ..
        } => (true, vec![*spotted_enemy_hex]),
        MoveUnitDisposition::NonHostileHalt { occupant_hex } => (true, vec![*occupant_hex]),
    }
}

/// Phase 1 read-only simulation of `GroundAction::MoveUnit`, including lazy `SideVisibility`
/// derivation and Phase 1 `PHASE_SURPRISE_AMBUSH` PRNG pre-draws (`§2.3.4 #4`).
fn plan_move_unit(
    world: &WorldState,
    active_power: MajorPowerId,
    active_side_id: SideId,
    unit_id: &UnitId,
    path: &[HexCoord],
) -> Result<MoveUnitPlan, GroundError> {
    let actor = verify_land_actor(world, &active_power, unit_id)?;
    let mut cached_visibility: Option<SideVisibility> = None;
    let step_hexes = validate_move_unit_path(
        world,
        &active_power,
        &active_side_id,
        &actor,
        path,
        &mut cached_visibility,
    )?;
    let tracker = simulate_move_unit_steps(
        world,
        &active_power,
        &active_side_id,
        unit_id,
        &actor,
        &step_hexes,
        &mut cached_visibility,
    )?;

    let (final_has_acted, recon_hexes) = disposition_readiness_and_recon(&tracker.disposition);
    let current_fuel = power_fuel_stockpile(world, &active_power)?;
    let raw_fuel_cost = move_fuel_cost(
        actor.fuel_use,
        tracker.mp_spent_at_halting_hex,
        actor.max_movement_points,
    );

    Ok(MoveUnitPlan {
        active_power,
        active_side_id,
        unit_id: unit_id.clone(),
        owner_nation: actor.owner_nation,
        start_hex: actor.start_hex,
        halting_hex: tracker.halting_hex,
        final_remaining_mp: tracker.final_remaining_mp,
        final_has_acted,
        fuel_to_deduct: raw_fuel_cost.min(current_fuel),
        capturable_steps: tracker.capturable_steps,
        recon_hexes,
        disposition: tracker.disposition,
    })
}

/// Phase 2 Step 5 helper emitting `ZocContact` or `SurpriseEncounter` and resolving distance-1
/// ambush combat after Steps 1–4 have committed.
fn emit_move_contact_and_ambush(
    world: &mut WorldState,
    active_side_id: SideId,
    unit_id: UnitId,
    halting_hex: HexId,
    disposition: MoveUnitDisposition,
    outcome: &mut GroundActionOutcome,
) -> Result<(), GroundError> {
    match disposition {
        MoveUnitDisposition::Normal
        | MoveUnitDisposition::Halted { .. }
        | MoveUnitDisposition::NonHostileHalt { .. } => Ok(()),
        MoveUnitDisposition::ZocContact {
            halted_coordinate,
            contact_hexes,
        } => {
            let mut contact_coordinates = Vec::with_capacity(contact_hexes.len());
            for contact_hex in contact_hexes {
                contact_coordinates.push(world.hex_coord(contact_hex).map_err(map_sim_error)?);
            }
            outcome.events.push(AnnotatedDomainEvent {
                event: DomainEvent::ZocContact {
                    moving_unit_id: unit_id,
                    halted_hex: halted_coordinate,
                    contact_hexes: contact_coordinates,
                },
                attribution: EventAttribution {
                    former_facility_owner_side: None,
                    moving_entity_side: Some(active_side_id),
                    contacted_entity_side: None,
                },
            });
            Ok(())
        }
        MoveUnitDisposition::SurpriseEncounter {
            spotted_enemy_hex,
            spotted_enemy_coordinate,
            spotted_enemy_unit_id,
            defender_side_id,
            pre_drawn_rolls,
        } => {
            let halting_coordinate = world.hex_coord(halting_hex).map_err(map_sim_error)?;
            outcome.events.push(AnnotatedDomainEvent {
                event: DomainEvent::SurpriseEncounter {
                    moving_unit_id: unit_id.clone(),
                    halting_hex: halting_coordinate,
                    spotted_enemy_hex: spotted_enemy_coordinate,
                    spotted_enemy_unit_id: spotted_enemy_unit_id.clone(),
                },
                attribution: EventAttribution {
                    former_facility_owner_side: None,
                    moving_entity_side: Some(active_side_id),
                    contacted_entity_side: Some(defender_side_id),
                },
            });

            if let Some(ambush_rolls) = pre_drawn_rolls {
                let ambush_request = GroundCombatRequest {
                    domain: CombatDomain::SurpriseAmbush,
                    phase_id: PHASE_SURPRISE_AMBUSH,
                    attacker_id: unit_id,
                    attacker_hex: halting_hex,
                    defender_id: spotted_enemy_unit_id,
                    target_hex: spotted_enemy_hex,
                    allow_combat_support: false,
                    allow_retreat: false,
                    allow_advance_and_capture: false,
                    extra_attacker_bps: SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS,
                    extra_defender_bps: SURPRISE_AMBUSH_DEFENDER_BONUS_BPS,
                };
                let combat_outcome =
                    resolve_ground_combat_with_rolls(world, &ambush_request, ambush_rolls)?;
                outcome.events.extend(combat_outcome.events);
                outcome.combat_reports.extend(combat_outcome.combat_reports);
            }
            Ok(())
        }
    }
}

/// Phase 2 unified 5-step commit for `GroundAction::MoveUnit` (`§2.3.4 #4`).
fn commit_move_unit(
    world: &mut WorldState,
    plan: MoveUnitPlan,
) -> Result<GroundActionOutcome, GroundError> {
    let mut outcome = GroundActionOutcome::default();

    // Step 1: Commit unit position and readiness.
    if plan.halting_hex != plan.start_hex {
        world
            .move_ground_unit(
                &plan.unit_id,
                plan.halting_hex,
                plan.final_remaining_mp,
                plan.final_has_acted,
            )
            .map_err(map_sim_error)?;
        world
            .entrench_ground_unit(&plan.unit_id, 0, plan.final_has_acted)
            .map_err(map_sim_error)?;
    } else {
        world
            .set_ground_unit_mp_and_acted(
                &plan.unit_id,
                plan.final_remaining_mp,
                plan.final_has_acted,
            )
            .map_err(map_sim_error)?;
    }

    // Step 2: Reconcile entered unoccupied non-friendly steps via atomic Sub-pass A -> Sub-pass B.
    if plan.halting_hex != plan.start_hex && !plan.capturable_steps.is_empty() {
        let mut overrun_field_hqs = BTreeMap::new();
        for step_hex in plan.capturable_steps {
            let subpass_a = apply_capture_subpass_a(
                world,
                step_hex,
                &plan.owner_nation,
                &plan.active_power,
                &mut overrun_field_hqs,
            )?;
            outcome.events.extend(subpass_a.events);
        }
        reconcile_overrun_field_hqs(world, &overrun_field_hqs)?;
    }

    // Step 3: Deduct clamped fuel preserving non-fuel economy frame.
    deduct_power_fuel(world, &plan.active_power, plan.fuel_to_deduct)?;

    // Step 4: Apply transient recon sweep when contact occurred.
    if !plan.recon_hexes.is_empty() {
        let _ = apply_recon_sweep(world, &plan.active_side_id, &plan.recon_hexes)
            .map_err(map_fow_error)?;
    }

    // Step 5: Emit contact events and resolve distance-1 SurpriseEncounter ambush combat.
    emit_move_contact_and_ambush(
        world,
        plan.active_side_id,
        plan.unit_id,
        plan.halting_hex,
        plan.disposition,
        &mut outcome,
    )?;

    Ok(outcome)
}

/// Executes `GroundAction::AttackHex` with Phase 1 pre-draws and unconditional fuel deduction.
fn execute_attack_hex(
    world: &mut WorldState,
    active_power: MajorPowerId,
    attacker_id: &UnitId,
    target_coordinate: HexCoord,
) -> Result<GroundActionOutcome, GroundError> {
    let actor = verify_land_actor(world, &active_power, attacker_id)?;
    let target_hex = world.hex_id(target_coordinate).map_err(|_| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "attack target hex lies outside map bounds",
        )
    })?;
    if !world
        .static_scenario()
        .static_hex(target_hex)
        .map_err(map_sim_error)?
        .terrain
        .is_land()
    {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "attack target must be a land hex",
        ));
    }
    if hex_distance(actor.start_coordinate, target_coordinate) != 1 {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "attack target must be adjacent to the attacker",
        ));
    }
    let defender_id = world
        .ground_unit_at(target_hex)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "attack target hex does not contain a defending ground unit",
            )
        })?
        .clone();

    let fuel_cost = attack_fuel_cost(actor.fuel_use);
    if power_fuel_stockpile(world, &active_power)? < fuel_cost {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "insufficient fuel stockpile for mechanized ground attack",
        ));
    }

    let request = GroundCombatRequest {
        domain: CombatDomain::Ground,
        phase_id: PHASE_GROUND_COMBAT,
        attacker_id: attacker_id.clone(),
        attacker_hex: actor.start_hex,
        defender_id,
        target_hex,
        allow_combat_support: true,
        allow_retreat: true,
        allow_advance_and_capture: true,
        extra_attacker_bps: 0,
        extra_defender_bps: 0,
    };
    let prepared = prepare_ground_combat(world, &request, None)?;

    let outcome = commit_ground_combat(world, prepared)?;
    deduct_power_fuel(world, &active_power, fuel_cost)?;
    Ok(outcome)
}

/// Executes `GroundAction::EntrenchUnit`, incrementing entrenchment and zeroing MP without fuel
/// deduction.
fn execute_entrench_unit(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    unit_id: &UnitId,
) -> Result<GroundActionOutcome, GroundError> {
    let actor = verify_land_actor(world, active_power, unit_id)?;
    if actor.entrenchment >= MAX_ENTRENCHMENT {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "ground unit has already reached maximum entrenchment",
        ));
    }
    if actor.movement_points_remaining == 0 {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "entrenching requires positive remaining movement points",
        ));
    }

    world
        .entrench_ground_unit(unit_id, actor.entrenchment.saturating_add(1), true)
        .map_err(map_sim_error)?;
    world
        .set_ground_unit_mp_and_acted(unit_id, 0, true)
        .map_err(map_sim_error)?;
    Ok(GroundActionOutcome::default())
}

/// Validates `command_node_id` is an active `FieldHq` owned by `active_power` and returns its
/// current hex coordinate.
fn verify_active_field_hq_origin(
    world: &WorldState,
    active_power: &MajorPowerId,
    command_node_id: &CommandNodeId,
) -> Result<HexCoord, GroundError> {
    let command_node = world
        .entities()
        .command_nodes
        .get(command_node_id)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "Field HQ command node does not exist",
            )
        })?;
    if &command_node.major_power_id != active_power {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "Field HQ command node is not owned by active major power",
        ));
    }
    let CommandNodeKind::FieldHq {
        hex: current_coordinate,
    } = command_node.kind
    else {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "MoveFieldHq targets only FieldHq command nodes",
        ));
    };
    Ok(current_coordinate)
}

/// Validates `MoveFieldHq` destination geometry, relocation range, and friendly territory access.
fn verify_field_hq_target_hex(
    world: &WorldState,
    active_power: &MajorPowerId,
    current_coordinate: HexCoord,
    target_coordinate: HexCoord,
) -> Result<HexId, GroundError> {
    let target_hex = world.hex_id(target_coordinate).map_err(|_| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "Field HQ target hex lies outside map bounds",
        )
    })?;
    if !world
        .static_scenario()
        .static_hex(target_hex)
        .map_err(map_sim_error)?
        .terrain
        .is_land()
    {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "Field HQ target must be a land hex",
        ));
    }
    if target_coordinate == current_coordinate {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "Field HQ target hex must differ from current hex",
        ));
    }
    if hex_distance(current_coordinate, target_coordinate) > u32::from(FIELD_HQ_MOVE_RANGE_HEXES) {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "Field HQ target exceeds maximum relocation range",
        ));
    }
    let owner_slot = world
        .hex_dynamic(target_hex)
        .map_err(map_sim_error)?
        .owner
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "Field HQ destination must be an owned land hex",
            )
        })?;
    let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
    if !world
        .can_share_friendly_access(active_power, owner_nation)
        .map_err(map_sim_error)?
    {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "Field HQ destination lacks friendly diplomatic access",
        ));
    }
    Ok(target_hex)
}

/// Rejects active same-side non-belligerent occupants on `target_hex` and returns `true` iff an
/// unseen non-friendly occupant requires a defensive no-move halt.
fn classify_field_hq_target_occupant(
    world: &WorldState,
    active_power: &MajorPowerId,
    active_side_id: &SideId,
    target_hex: HexId,
) -> Result<bool, GroundError> {
    let Some(occupant_id) = world.ground_unit_at(target_hex) else {
        return Ok(false);
    };
    let occupant = world
        .entities()
        .ground_units
        .get(occupant_id)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::SimCoreError,
                "indexed occupying ground unit is missing from entity table",
            )
        })?;
    let shares_friendly = world
        .can_share_friendly_access(active_power, &occupant.owner_nation)
        .map_err(map_sim_error)?;
    if shares_friendly {
        return Ok(false);
    }
    if is_nation_active(world, &occupant.owner_nation)
        && side_id_for_nation(world, &occupant.owner_nation) == Some(active_side_id)
    {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "Field HQ destination is occupied by an active same-side non-belligerent unit",
        ));
    }
    Ok(true)
}

/// Validates Phase 1 preconditions for `GroundAction::MoveFieldHq`, returning `(target_hex,
/// blocked_by_non_friendly_occupant)` without checking hidden enemy ZOC.
fn validate_move_field_hq_target(
    world: &WorldState,
    active_power: &MajorPowerId,
    active_side_id: &SideId,
    command_node_id: &CommandNodeId,
    target_coordinate: HexCoord,
) -> Result<(HexId, bool), GroundError> {
    let current_coordinate = verify_active_field_hq_origin(world, active_power, command_node_id)?;
    let target_hex =
        verify_field_hq_target_hex(world, active_power, current_coordinate, target_coordinate)?;
    let blocked_by_non_friendly_occupant =
        classify_field_hq_target_occupant(world, active_power, active_side_id, target_hex)?;
    Ok((target_hex, blocked_by_non_friendly_occupant))
}

/// Executes `GroundAction::MoveFieldHq` without recomputing mid-turn supply or checking hidden
/// enemy ZOC, halting defensively with a recon sweep if an unseen non-friendly occupant is present.
fn execute_move_field_hq(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    active_side_id: &SideId,
    command_node_id: &CommandNodeId,
    target_coordinate: HexCoord,
) -> Result<GroundActionOutcome, GroundError> {
    let (target_hex, blocked_by_non_friendly_occupant) = validate_move_field_hq_target(
        world,
        active_power,
        active_side_id,
        command_node_id,
        target_coordinate,
    )?;

    if blocked_by_non_friendly_occupant {
        let _ = apply_recon_sweep(world, active_side_id, &[target_hex]).map_err(map_fow_error)?;
    } else {
        world
            .move_field_hq(command_node_id, target_hex)
            .map_err(map_sim_error)?;
    }

    Ok(GroundActionOutcome::default())
}

/// Executes `GroundAction::ReassignCommand` with zero MP, fuel, entrenchment, or `has_acted`
/// mutation.
fn execute_reassign_command(
    world: &mut WorldState,
    active_power: &MajorPowerId,
    target: &CommandableEntityRef,
    new_command_node_id: &CommandNodeId,
) -> Result<GroundActionOutcome, GroundError> {
    let target_owner = match target {
        CommandableEntityRef::GroundUnit { id } => world
            .entities()
            .ground_units
            .get(id)
            .map(|unit| &unit.owner_nation),
        CommandableEntityRef::PortShip { id } => world
            .entities()
            .port_ships
            .get(id)
            .map(|ship| &ship.owner_nation),
        CommandableEntityRef::TaskForce { id } => world
            .entities()
            .task_forces
            .get(id)
            .map(|task_force| &task_force.owner_nation),
        CommandableEntityRef::AirWing { id } => world
            .entities()
            .air_wings
            .get(id)
            .map(|air_wing| &air_wing.owner_nation),
    }
    .ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "reassignment target entity does not exist",
        )
    })?;

    let controller = resolve_active_controller(world, target_owner)?;
    if &controller != active_power {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "reassignment target entity is not controlled by active major power",
        ));
    }

    let destination_node = world
        .entities()
        .command_nodes
        .get(new_command_node_id)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "destination command node does not exist",
            )
        })?;
    if &destination_node.major_power_id != active_power
        || !matches!(
            destination_node.kind,
            CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
        )
    {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "destination command node must be an operational node owned by active major power",
        ));
    }

    world
        .reassign_command(target.clone(), new_command_node_id.clone())
        .map_err(map_sim_error)?;
    Ok(GroundActionOutcome::default())
}

/// Executes any [`GroundAction`] with strict two-phase pre-validate-then-commit atomicity, reading
/// pre-increment `world.turn_meta().action_seq` for action-scoped PRNG streams.
///
/// # Errors
///
/// Returns [`GroundErrorCode::PreconditionFailed`], [`GroundErrorCode::IntegerOverflow`],
/// [`GroundErrorCode::SimCoreError`], or [`GroundErrorCode::Fow`] with zero `WorldState` mutation
/// on invalid preconditions.
pub fn execute_ground_action(
    world: &mut WorldState,
    action: &GroundAction,
) -> Result<GroundActionOutcome, GroundError> {
    let (active_power, active_side_id) = validate_execution_header(world)?;

    match action {
        GroundAction::MoveUnit { unit_id, path } => {
            let plan = plan_move_unit(world, active_power, active_side_id, unit_id, path)?;
            commit_move_unit(world, plan)
        }
        GroundAction::AttackHex {
            attacker_id,
            target_hex,
        } => execute_attack_hex(world, active_power, attacker_id, *target_hex),
        GroundAction::EntrenchUnit { unit_id } => {
            execute_entrench_unit(world, &active_power, unit_id)
        }
        GroundAction::MoveFieldHq {
            command_node_id,
            target_hex,
        } => execute_move_field_hq(
            world,
            &active_power,
            &active_side_id,
            command_node_id,
            *target_hex,
        ),
        GroundAction::ReassignCommand {
            target,
            new_command_node_id,
        } => execute_reassign_command(world, &active_power, target, new_command_node_id),
    }
}

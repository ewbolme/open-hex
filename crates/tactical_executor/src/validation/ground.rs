//! Ground operational plan sanitization, O(1) nested-vector caps, per-unit stripping,
//! `(priority DESC, objective_index ASC)` deduplication, and domain-atomic fallback detection
//! (`design.md` §2.3.1 #3).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::{FowView, GroundUnitLocationView};
use sim_core::{CommandNodeId, CommandNodeKind, HexCoord, MajorPowerId, StaticScenario, UnitId};

use crate::dto::{
    DegradedObjectiveNote, DegradedObjectiveReason, GroundObjective, OperationalPlan,
    TacticalDomain,
};
use crate::{MAX_ASSIGNED_UNITS_PER_OBJECTIVE, MAX_WAYPOINTS_PER_OBJECTIVE};

use super::{
    ObjectiveOrigin, SubPlanHeader, SubmittedSubPlanHeader, is_nation_controlled_by_power,
    validate_subplan_header,
};

/// Result of sanitizing one [`OperationalPlan`] against live FoW and subtree ownership.
pub(super) struct SanitizedOperationalPlan {
    /// Sanitized plan when domain-atomic fallback was not triggered.
    pub(super) plan: Option<OperationalPlan>,
    /// Original objective origins aligned 1:1 with `plan.objectives`.
    pub(super) origins: Vec<ObjectiveOrigin>,
    /// Degraded notes emitted while sanitizing this plan.
    pub(super) notes: Vec<DegradedObjectiveNote>,
    /// `true` iff this plan failed header checks or degraded completely, triggering fallback.
    pub(super) needs_fallback: bool,
}

/// Spatially validated unit-compatible objective awaiting `(priority DESC, index ASC)` unit stripping.
struct PendingUnitObjective {
    /// Original 0-based index in the submitted plan.
    objective_index: u32,
    /// Objective priority weight.
    priority: u8,
    /// `true` iff the submitted `assigned_units` vector was non-empty.
    originally_non_empty: bool,
    /// Cloned objective ready for per-unit stripping.
    objective: GroundObjective,
}

/// Spatially validated `RelocateFieldHq` objective awaiting ascending-index deduplication.
struct PendingHqObjective {
    /// Original 0-based index in the submitted plan.
    objective_index: u32,
    /// Target `FieldHq` command node identifier.
    command_node_id: CommandNodeId,
    /// Desired land hex coordinate.
    target_hex: HexCoord,
}

/// Constructs a ground-domain [`DegradedObjectiveNote`] for `objective_index`.
fn ground_note(
    objective_index: Option<u32>,
    reason: DegradedObjectiveReason,
    from_prior_plan: bool,
) -> DegradedObjectiveNote {
    DegradedObjectiveNote {
        domain: TacticalDomain::Ground,
        objective_index,
        reason,
        from_prior_plan,
    }
}

/// Validates that `coord` lies within `scenario` map bounds and is a land hex.
fn validate_land_hex(
    scenario: &StaticScenario,
    coord: HexCoord,
) -> Result<(), DegradedObjectiveReason> {
    let hex_id = scenario
        .hex_id(coord)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    let static_hex = scenario
        .static_hex(hex_id)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    if !static_hex.terrain.is_land() {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    Ok(())
}

/// Validates an `AdvanceAxis` waypoint list: checks bounds on all waypoints before terrain.
fn validate_waypoints(
    scenario: &StaticScenario,
    waypoints: &[HexCoord],
) -> Result<(), DegradedObjectiveReason> {
    for &waypoint in waypoints {
        scenario
            .hex_id(waypoint)
            .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    }
    for &waypoint in waypoints {
        validate_land_hex(scenario, waypoint)?;
    }
    Ok(())
}

/// Validates ownership, node kind, subtree membership, and land target for `RelocateFieldHq`.
fn validate_field_hq_objective(
    view: &FowView,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    command_node_id: &CommandNodeId,
    target_hex: HexCoord,
) -> Result<(), DegradedObjectiveReason> {
    let node = view
        .friendly_command_nodes
        .get(command_node_id)
        .ok_or(DegradedObjectiveReason::EntityNotFound)?;
    if &node.major_power_id != active_power {
        return Err(DegradedObjectiveReason::ForeignOwner);
    }
    if !matches!(node.kind, CommandNodeKind::FieldHq { .. }) {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    if !subtree_nodes.contains(command_node_id) {
        return Err(DegradedObjectiveReason::OutOfSubtree);
    }
    validate_land_hex(scenario, target_hex)
}

/// Validates one assigned ground `unit_id` for land subtree ownership and deduplication.
fn validate_assigned_ground_unit(
    view: &FowView,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    claimed_units: &mut BTreeSet<UnitId>,
    unit_id: &UnitId,
) -> Result<(), DegradedObjectiveReason> {
    let unit = view
        .friendly_ground_units
        .get(unit_id)
        .ok_or(DegradedObjectiveReason::EntityNotFound)?;
    if !is_nation_controlled_by_power(view, &unit.owner_nation, active_power) {
        return Err(DegradedObjectiveReason::ForeignOwner);
    }
    if !subtree_nodes.contains(&unit.command_node_id) {
        return Err(DegradedObjectiveReason::OutOfSubtree);
    }
    if !matches!(unit.location, GroundUnitLocationView::LandHex { .. }) {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    if !claimed_units.insert(unit_id.clone()) {
        return Err(DegradedObjectiveReason::DuplicateAssignment);
    }
    Ok(())
}

/// Returns mutable access to a unit-compatible [`GroundObjective`]'s `assigned_units` vector.
fn assigned_units_mut(objective: &mut GroundObjective) -> Option<&mut Vec<UnitId>> {
    match objective {
        GroundObjective::CaptureHex { assigned_units, .. }
        | GroundObjective::HoldHex { assigned_units, .. }
        | GroundObjective::AdvanceAxis { assigned_units, .. } => Some(assigned_units),
        GroundObjective::RelocateFieldHq { .. } => None,
    }
}

/// Performs Pass 1 whole-objective O(1) cap, ownership, and spatial checks before deduplication.
fn collect_spatially_valid_ground_objectives(
    view: &FowView,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    objectives: &[GroundObjective],
    from_prior_plan: bool,
    notes_by_index: &mut BTreeMap<u32, Vec<DegradedObjectiveNote>>,
) -> (Vec<PendingUnitObjective>, Vec<PendingHqObjective>) {
    let mut unit_objectives = Vec::new();
    let mut hq_objectives = Vec::new();

    for (raw_index, objective) in objectives.iter().enumerate() {
        let objective_index = u32::try_from(raw_index).unwrap_or(u32::MAX);
        match objective {
            GroundObjective::CaptureHex {
                target_hex,
                priority,
                assigned_units,
            }
            | GroundObjective::HoldHex {
                target_hex,
                priority,
                assigned_units,
                ..
            } => {
                if assigned_units.len() > MAX_ASSIGNED_UNITS_PER_OBJECTIVE {
                    notes_by_index
                        .entry(objective_index)
                        .or_default()
                        .push(ground_note(
                            Some(objective_index),
                            DegradedObjectiveReason::ValidationRejected,
                            from_prior_plan,
                        ));
                    continue;
                }
                if let Err(reason) = validate_land_hex(scenario, *target_hex) {
                    notes_by_index
                        .entry(objective_index)
                        .or_default()
                        .push(ground_note(Some(objective_index), reason, from_prior_plan));
                    continue;
                }
                unit_objectives.push(PendingUnitObjective {
                    objective_index,
                    priority: *priority,
                    originally_non_empty: !assigned_units.is_empty(),
                    objective: objective.clone(),
                });
            }
            GroundObjective::AdvanceAxis {
                waypoints,
                priority,
                assigned_units,
            } => {
                if waypoints.is_empty()
                    || waypoints.len() > MAX_WAYPOINTS_PER_OBJECTIVE
                    || assigned_units.len() > MAX_ASSIGNED_UNITS_PER_OBJECTIVE
                {
                    notes_by_index
                        .entry(objective_index)
                        .or_default()
                        .push(ground_note(
                            Some(objective_index),
                            DegradedObjectiveReason::ValidationRejected,
                            from_prior_plan,
                        ));
                    continue;
                }
                if let Err(reason) = validate_waypoints(scenario, waypoints) {
                    notes_by_index
                        .entry(objective_index)
                        .or_default()
                        .push(ground_note(Some(objective_index), reason, from_prior_plan));
                    continue;
                }
                unit_objectives.push(PendingUnitObjective {
                    objective_index,
                    priority: *priority,
                    originally_non_empty: !assigned_units.is_empty(),
                    objective: objective.clone(),
                });
            }
            GroundObjective::RelocateFieldHq {
                command_node_id,
                target_hex,
            } => {
                if let Err(reason) = validate_field_hq_objective(
                    view,
                    scenario,
                    active_power,
                    subtree_nodes,
                    command_node_id,
                    *target_hex,
                ) {
                    notes_by_index
                        .entry(objective_index)
                        .or_default()
                        .push(ground_note(Some(objective_index), reason, from_prior_plan));
                    continue;
                }
                hq_objectives.push(PendingHqObjective {
                    objective_index,
                    command_node_id: command_node_id.clone(),
                    target_hex: *target_hex,
                });
            }
        }
    }

    (unit_objectives, hq_objectives)
}

/// Performs Pass 2 post-spatial deduplication and per-ID stripping in canonical priority/index order.
fn strip_and_deduplicate_ground_objectives(
    view: &FowView,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    mut unit_objectives: Vec<PendingUnitObjective>,
    hq_objectives: Vec<PendingHqObjective>,
    from_prior_plan: bool,
    notes_by_index: &mut BTreeMap<u32, Vec<DegradedObjectiveNote>>,
) -> BTreeMap<u32, GroundObjective> {
    unit_objectives.sort_by_key(|entry| (Reverse(entry.priority), entry.objective_index));

    let mut claimed_units = BTreeSet::new();
    let mut surviving_by_index = BTreeMap::new();

    for mut pending in unit_objectives {
        if let Some(assigned_units) = assigned_units_mut(&mut pending.objective) {
            let mut valid_units = Vec::with_capacity(assigned_units.len());
            for unit_id in assigned_units.iter() {
                match validate_assigned_ground_unit(
                    view,
                    active_power,
                    subtree_nodes,
                    &mut claimed_units,
                    unit_id,
                ) {
                    Ok(()) => valid_units.push(unit_id.clone()),
                    Err(reason) => {
                        notes_by_index
                            .entry(pending.objective_index)
                            .or_default()
                            .push(ground_note(
                                Some(pending.objective_index),
                                reason,
                                from_prior_plan,
                            ));
                    }
                }
            }
            *assigned_units = valid_units;
            if pending.originally_non_empty && assigned_units.is_empty() {
                continue;
            }
        }
        surviving_by_index.insert(pending.objective_index, pending.objective);
    }

    let mut claimed_hqs = BTreeSet::new();
    for pending_hq in hq_objectives {
        if !claimed_hqs.insert(pending_hq.command_node_id.clone()) {
            notes_by_index
                .entry(pending_hq.objective_index)
                .or_default()
                .push(ground_note(
                    Some(pending_hq.objective_index),
                    DegradedObjectiveReason::DuplicateAssignment,
                    from_prior_plan,
                ));
            continue;
        }
        surviving_by_index.insert(
            pending_hq.objective_index,
            GroundObjective::RelocateFieldHq {
                command_node_id: pending_hq.command_node_id,
                target_hex: pending_hq.target_hex,
            },
        );
    }

    surviving_by_index
}

/// Sanitizes an [`OperationalPlan`] and determines whether domain-atomic fallback must trigger.
pub(super) fn sanitize_operational_plan(
    view: &FowView,
    scenario: &StaticScenario,
    expected_header: &SubPlanHeader<'_>,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    plan: &OperationalPlan,
    from_prior_plan: bool,
) -> SanitizedOperationalPlan {
    if !validate_subplan_header(
        expected_header,
        &SubmittedSubPlanHeader {
            major_power_id: &plan.major_power_id,
            theater_command_id: &plan.theater_command_id,
            role_id: &plan.role_id,
            turn: plan.turn,
            item_count: plan.objectives.len(),
            notes: plan.notes.as_deref(),
            from_prior_plan,
        },
    ) {
        return SanitizedOperationalPlan {
            plan: None,
            origins: Vec::new(),
            notes: vec![ground_note(
                None,
                DegradedObjectiveReason::PlanOwnershipRejected,
                from_prior_plan,
            )],
            needs_fallback: true,
        };
    }

    let mut notes_by_index = BTreeMap::new();
    let (unit_objectives, hq_objectives) = collect_spatially_valid_ground_objectives(
        view,
        scenario,
        expected_header.major_power_id,
        subtree_nodes,
        &plan.objectives,
        from_prior_plan,
        &mut notes_by_index,
    );
    let surviving_by_index = strip_and_deduplicate_ground_objectives(
        view,
        expected_header.major_power_id,
        subtree_nodes,
        unit_objectives,
        hq_objectives,
        from_prior_plan,
        &mut notes_by_index,
    );

    let notes: Vec<DegradedObjectiveNote> = notes_by_index.into_values().flatten().collect();
    let requested_any = !plan.objectives.is_empty();
    let requested_unit_compatible = plan
        .objectives
        .iter()
        .any(|objective| !matches!(objective, GroundObjective::RelocateFieldHq { .. }));
    let surviving_unit_compatible = surviving_by_index
        .values()
        .any(|objective| !matches!(objective, GroundObjective::RelocateFieldHq { .. }));

    let triggers_fallback = (requested_unit_compatible && !surviving_unit_compatible)
        || (requested_any && surviving_by_index.is_empty())
        || (from_prior_plan && surviving_by_index.is_empty());

    if triggers_fallback {
        return SanitizedOperationalPlan {
            plan: None,
            origins: Vec::new(),
            notes,
            needs_fallback: true,
        };
    }

    let mut surviving_objectives = Vec::with_capacity(surviving_by_index.len());
    let mut origins = Vec::with_capacity(surviving_by_index.len());
    for (objective_index, objective) in surviving_by_index {
        surviving_objectives.push(objective);
        origins.push(ObjectiveOrigin {
            domain: TacticalDomain::Ground,
            objective_index,
            from_prior_plan,
        });
    }

    SanitizedOperationalPlan {
        plan: Some(OperationalPlan {
            major_power_id: plan.major_power_id.clone(),
            theater_command_id: plan.theater_command_id.clone(),
            role_id: plan.role_id.clone(),
            turn: plan.turn,
            posture: plan.posture,
            objectives: surviving_objectives,
            notes: plan.notes.clone(),
        }),
        origins,
        notes,
        needs_fallback: false,
    }
}

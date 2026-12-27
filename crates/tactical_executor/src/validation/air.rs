//! Air directive plan sanitization, friendly airfield rebase validation, tier-adjusted
//! `is_hex_in_airfield_range` checks, and post-spatial deduplication (`design.md` §2.3.1 #3).

use std::collections::BTreeSet;

use fog_of_war::FowView;
use sim_core::{AirDirectiveKind, CommandNodeId, MajorPowerId, StaticScenario};

use crate::dto::{
    AirDirectivePlan, AirWingObjective, DegradedObjectiveNote, DegradedObjectiveReason,
    TacticalDomain,
};

use super::{
    ObjectiveOrigin, SubPlanHeader, SubmittedSubPlanHeader, has_friendly_access_hex,
    is_nation_controlled_by_power, validate_subplan_header,
};

/// Result of sanitizing one [`AirDirectivePlan`] against live FoW and subtree ownership.
pub(super) struct SanitizedAirPlan {
    /// Sanitized plan when fallback was not triggered.
    pub(super) plan: Option<AirDirectivePlan>,
    /// Original directive origins aligned 1:1 with `plan.directives`.
    pub(super) origins: Vec<ObjectiveOrigin>,
    /// Degraded notes emitted while sanitizing this plan.
    pub(super) notes: Vec<DegradedObjectiveNote>,
    /// `true` iff this plan failed header checks or degraded completely, triggering fallback.
    pub(super) needs_fallback: bool,
}

/// Constructs an air-domain [`DegradedObjectiveNote`] for `objective_index`.
fn air_note(
    objective_index: Option<u32>,
    reason: DegradedObjectiveReason,
    from_prior_plan: bool,
) -> DegradedObjectiveNote {
    DegradedObjectiveNote {
        domain: TacticalDomain::Air,
        objective_index,
        reason,
        from_prior_plan,
    }
}

/// Validates ownership, rebase destination, and airfield range for one [`AirWingObjective`].
fn validate_air_wing_objective(
    view: &FowView,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    directive: &AirWingObjective,
) -> Result<(), DegradedObjectiveReason> {
    let wing = view
        .friendly_air_wings
        .get(&directive.air_wing_id)
        .ok_or(DegradedObjectiveReason::EntityNotFound)?;
    if !is_nation_controlled_by_power(view, &wing.owner_nation, active_power) {
        return Err(DegradedObjectiveReason::ForeignOwner);
    }
    if !subtree_nodes.contains(&wing.command_node_id) {
        return Err(DegradedObjectiveReason::OutOfSubtree);
    }

    let target_hex_id = scenario
        .hex_id(directive.target_hex)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;

    let effective_airfield = if let Some(rebase_coord) = directive.rebase_to_airfield {
        let rebase_hex_id = scenario
            .hex_id(rebase_coord)
            .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
        let rebase_static = scenario
            .static_hex(rebase_hex_id)
            .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
        if !rebase_static.terrain.is_land()
            || rebase_static.airfield_level == 0
            || !has_friendly_access_hex(view, active_power, rebase_hex_id)
        {
            return Err(DegradedObjectiveReason::InvalidSpatialTarget);
        }
        rebase_hex_id
    } else {
        scenario
            .hex_id(wing.airfield_hex)
            .map_err(|_| DegradedObjectiveReason::OutOfBounds)?
    };

    if directive.directive != AirDirectiveKind::StandDown {
        let in_range = scenario
            .is_hex_in_airfield_range(
                effective_airfield,
                target_hex_id,
                &wing.unit_type_id,
                wing.refit_tier,
            )
            .unwrap_or(false);
        if !in_range {
            return Err(DegradedObjectiveReason::InvalidSpatialTarget);
        }
    }

    Ok(())
}

/// Sanitizes an [`AirDirectivePlan`] and determines whether domain-isolated fallback must trigger.
pub(super) fn sanitize_air_plan(
    view: &FowView,
    scenario: &StaticScenario,
    expected_header: &SubPlanHeader<'_>,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    plan: &AirDirectivePlan,
    from_prior_plan: bool,
) -> SanitizedAirPlan {
    if !validate_subplan_header(
        expected_header,
        &SubmittedSubPlanHeader {
            major_power_id: &plan.major_power_id,
            theater_command_id: &plan.theater_command_id,
            role_id: &plan.role_id,
            turn: plan.turn,
            item_count: plan.directives.len(),
            notes: plan.notes.as_deref(),
            from_prior_plan,
        },
    ) {
        return SanitizedAirPlan {
            plan: None,
            origins: Vec::new(),
            notes: vec![air_note(
                None,
                DegradedObjectiveReason::PlanOwnershipRejected,
                from_prior_plan,
            )],
            needs_fallback: true,
        };
    }

    let mut claimed_wings = BTreeSet::new();
    let mut surviving_directives = Vec::new();
    let mut origins = Vec::new();
    let mut notes = Vec::new();

    for (raw_index, directive) in plan.directives.iter().enumerate() {
        let objective_index = u32::try_from(raw_index).unwrap_or(u32::MAX);
        if let Err(reason) = validate_air_wing_objective(
            view,
            scenario,
            expected_header.major_power_id,
            subtree_nodes,
            directive,
        ) {
            notes.push(air_note(Some(objective_index), reason, from_prior_plan));
            continue;
        }
        if !claimed_wings.insert(directive.air_wing_id.clone()) {
            notes.push(air_note(
                Some(objective_index),
                DegradedObjectiveReason::DuplicateAssignment,
                from_prior_plan,
            ));
            continue;
        }
        surviving_directives.push(directive.clone());
        origins.push(ObjectiveOrigin {
            domain: TacticalDomain::Air,
            objective_index,
            from_prior_plan,
        });
    }

    let requested_any = !plan.directives.is_empty();
    let triggers_fallback = (requested_any && surviving_directives.is_empty())
        || (from_prior_plan && surviving_directives.is_empty());

    if triggers_fallback {
        return SanitizedAirPlan {
            plan: None,
            origins: Vec::new(),
            notes,
            needs_fallback: true,
        };
    }

    SanitizedAirPlan {
        plan: Some(AirDirectivePlan {
            major_power_id: plan.major_power_id.clone(),
            theater_command_id: plan.theater_command_id.clone(),
            role_id: plan.role_id.clone(),
            turn: plan.turn,
            directives: surviving_directives,
            notes: plan.notes.clone(),
        }),
        origins,
        notes,
        needs_fallback: false,
    }
}

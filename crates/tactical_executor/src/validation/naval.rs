//! Naval mission plan sanitization, spatial predicate validation across all eight `NavalObjective`
//! variants, O(1) `ship_ids` caps, per-ship stripping, and post-spatial entity deduplication
//! (`design.md` §2.3.1 #3).

use std::collections::BTreeSet;

use fog_of_war::{DetailedGroundUnitView, DetailedTaskForceView, FowView, GroundUnitLocationView};
use sim_core::{
    CommandNodeId, ConvoyMissionKind, HexCoord, MajorPowerId, NationId, ShipId, StaticScenario,
    TaskForceId, UnitId, hex_distance,
};

use crate::MAX_SHIPS_PER_FLEET;
use crate::dto::{
    DegradedObjectiveNote, DegradedObjectiveReason, NavalMissionPlan, NavalObjective,
    TacticalDomain,
};

use super::{
    ObjectiveOrigin, SubPlanHeader, SubmittedSubPlanHeader, has_friendly_access_hex,
    is_coastal_land_hex, is_nation_controlled_by_power, validate_subplan_header,
};

/// Shared read-only scope context for naval objective validation helpers.
struct NavalValidationScope<'a> {
    /// Active Fog-of-War view.
    view: &'a FowView,
    /// Immutable compiled scenario metadata.
    scenario: &'a StaticScenario,
    /// Authorized active major power identifier.
    active_power: &'a MajorPowerId,
    /// Authorized theater command subtree.
    subtree_nodes: &'a BTreeSet<CommandNodeId>,
}

/// Objective payload fields unpacked from [`NavalObjective::AssembleFleet`].
struct AssembleFleetParameters<'a> {
    /// Original 0-based mission index in the submitted plan.
    objective_index: u32,
    /// `true` iff sanitizing a fallback `prior_plan`.
    from_prior_plan: bool,
    /// Friendly port hex coordinate where docked ships reside.
    port_hex: HexCoord,
    /// Requested docked ship identifiers.
    ship_ids: &'a [ShipId],
    /// Adjacent sea hex coordinate where the assembled task force deploys.
    sea_hex: HexCoord,
    /// Controlling nation owning the assembled task force.
    owner_nation: &'a NationId,
}

/// Result of sanitizing one [`NavalMissionPlan`] against live FoW and subtree ownership.
pub(super) struct SanitizedNavalPlan {
    /// Sanitized plan when fallback was not triggered.
    pub(super) plan: Option<NavalMissionPlan>,
    /// Original mission origins aligned 1:1 with `plan.missions`.
    pub(super) origins: Vec<ObjectiveOrigin>,
    /// Degraded notes emitted while sanitizing this plan.
    pub(super) notes: Vec<DegradedObjectiveNote>,
    /// `true` iff this plan failed header checks or degraded completely, triggering fallback.
    pub(super) needs_fallback: bool,
}

/// Entity deduplication state maintained strictly after whole-objective spatial validation passes.
#[derive(Default)]
struct NavalDeduplicationClaims {
    /// Claimed subtree task force identifiers.
    task_forces: BTreeSet<TaskForceId>,
    /// Claimed ground unit identifiers across `EmbarkUnit`, `DisembarkUnit`, and `AmphibiousLanding`.
    naval_units: BTreeSet<UnitId>,
    /// Claimed docked port ship identifiers across `AssembleFleet`.
    port_ships: BTreeSet<ShipId>,
}

impl NavalDeduplicationClaims {
    /// Claims `task_force_id` exclusively, returning `DuplicateAssignment` if already claimed.
    fn claim_task_force(
        &mut self,
        task_force_id: &TaskForceId,
    ) -> Result<(), DegradedObjectiveReason> {
        if !self.task_forces.insert(task_force_id.clone()) {
            return Err(DegradedObjectiveReason::DuplicateAssignment);
        }
        Ok(())
    }

    /// Atomically checks and claims both `task_force_id` and `unit_id` without partial claims.
    fn claim_task_force_and_unit(
        &mut self,
        task_force_id: &TaskForceId,
        unit_id: &UnitId,
    ) -> Result<(), DegradedObjectiveReason> {
        if self.task_forces.contains(task_force_id) || self.naval_units.contains(unit_id) {
            return Err(DegradedObjectiveReason::DuplicateAssignment);
        }
        self.task_forces.insert(task_force_id.clone());
        self.naval_units.insert(unit_id.clone());
        Ok(())
    }
}

/// Constructs a naval-domain [`DegradedObjectiveNote`] for `objective_index`.
fn naval_note(
    objective_index: Option<u32>,
    reason: DegradedObjectiveReason,
    from_prior_plan: bool,
) -> DegradedObjectiveNote {
    DegradedObjectiveNote {
        domain: TacticalDomain::Naval,
        objective_index,
        reason,
        from_prior_plan,
    }
}

/// Verifies `task_force_id` exists in `view`, is controlled by `active_power`, and belongs to `subtree_nodes`.
fn require_subtree_task_force<'a>(
    view: &'a FowView,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    task_force_id: &TaskForceId,
) -> Result<&'a DetailedTaskForceView, DegradedObjectiveReason> {
    let task_force = view
        .friendly_task_forces
        .get(task_force_id)
        .ok_or(DegradedObjectiveReason::EntityNotFound)?;
    if !is_nation_controlled_by_power(view, &task_force.owner_nation, active_power) {
        return Err(DegradedObjectiveReason::ForeignOwner);
    }
    if !subtree_nodes.contains(&task_force.command_node_id) {
        return Err(DegradedObjectiveReason::OutOfSubtree);
    }
    Ok(task_force)
}

/// Verifies `unit_id` exists in `view`, is controlled by `active_power`, and belongs to `subtree_nodes`.
fn require_subtree_ground_unit<'a>(
    view: &'a FowView,
    active_power: &MajorPowerId,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    unit_id: &UnitId,
) -> Result<&'a DetailedGroundUnitView, DegradedObjectiveReason> {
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
    Ok(unit)
}

/// Validates that `coord` lies in bounds and is a sea hex.
fn validate_sea_hex(
    scenario: &StaticScenario,
    coord: HexCoord,
) -> Result<(), DegradedObjectiveReason> {
    let hex_id = scenario
        .hex_id(coord)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    let static_hex = scenario
        .static_hex(hex_id)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    if !static_hex.terrain.is_sea() {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    Ok(())
}

/// Validates that `port_hex` is an in-bounds friendly-access land port hex (`port_level > 0`).
fn validate_friendly_port_hex(
    view: &FowView,
    scenario: &StaticScenario,
    active_power: &MajorPowerId,
    port_hex: HexCoord,
) -> Result<sim_core::HexId, DegradedObjectiveReason> {
    let port_hex_id = scenario
        .hex_id(port_hex)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    let port_static = scenario
        .static_hex(port_hex_id)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    if !port_static.terrain.is_land()
        || port_static.port_level == 0
        || !has_friendly_access_hex(view, active_power, port_hex_id)
    {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    Ok(port_hex_id)
}

/// Validates shared `Embarked` + exact carrier task-force preconditions for `DisembarkUnit` and
/// `AmphibiousLanding`, plus coastal (and optionally friendly-access) target hex rules.
fn validate_embarked_landing_objective(
    scope: &NavalValidationScope<'_>,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
    target_hex: HexCoord,
    require_friendly_access: bool,
) -> Result<(), DegradedObjectiveReason> {
    let _ = require_subtree_task_force(
        scope.view,
        scope.active_power,
        scope.subtree_nodes,
        task_force_id,
    )?;
    let unit =
        require_subtree_ground_unit(scope.view, scope.active_power, scope.subtree_nodes, unit_id)?;
    let target_hex_id = scope
        .scenario
        .hex_id(target_hex)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    let is_embarked_on_carrier = matches!(
        &unit.location,
        GroundUnitLocationView::Embarked {
            task_force_id: carrier_id
        } if carrier_id == task_force_id
    );
    if !is_embarked_on_carrier || !is_coastal_land_hex(scope.scenario, target_hex_id) {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    if require_friendly_access
        && !has_friendly_access_hex(scope.view, scope.active_power, target_hex_id)
    {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    Ok(())
}

/// Validates whole-objective `ship_ids` cap, bounds, owner control, port access, and adjacent sea zone
/// for `AssembleFleet`.
fn validate_assemble_fleet_spatial_and_owner(
    scope: &NavalValidationScope<'_>,
    fleet_parameters: &AssembleFleetParameters<'_>,
) -> Result<(), DegradedObjectiveReason> {
    if fleet_parameters.ship_ids.is_empty() || fleet_parameters.ship_ids.len() > MAX_SHIPS_PER_FLEET
    {
        return Err(DegradedObjectiveReason::ValidationRejected);
    }

    let port_hex_id = scope
        .scenario
        .hex_id(fleet_parameters.port_hex)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    let sea_hex_id = scope
        .scenario
        .hex_id(fleet_parameters.sea_hex)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    if !is_nation_controlled_by_power(
        scope.view,
        fleet_parameters.owner_nation,
        scope.active_power,
    ) {
        return Err(DegradedObjectiveReason::ForeignOwner);
    }

    let port_valid = validate_friendly_port_hex(
        scope.view,
        scope.scenario,
        scope.active_power,
        fleet_parameters.port_hex,
    )
    .is_ok();
    let sea_adjacent_valid = scope
        .scenario
        .static_hex(sea_hex_id)
        .is_ok_and(|sea_static| {
            sea_static.terrain.is_sea()
                && hex_distance(fleet_parameters.port_hex, fleet_parameters.sea_hex) == 1
                && sea_static
                    .sea_zone
                    .and_then(|slot| scope.scenario.sea_zone_for_slot(slot).ok())
                    .is_some_and(|sea_zone_id| {
                        scope
                            .scenario
                            .port_adjacent_sea_zones(port_hex_id)
                            .is_ok_and(|adjacent_zones| adjacent_zones.contains(sea_zone_id))
                    })
        });
    if !port_valid || !sea_adjacent_valid {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    Ok(())
}

/// Validates and claims one docked port ship for `AssembleFleet` at `port_hex`.
fn validate_assemble_fleet_ship(
    scope: &NavalValidationScope<'_>,
    claims: &mut NavalDeduplicationClaims,
    port_hex: HexCoord,
    ship_id: &ShipId,
) -> Result<(), DegradedObjectiveReason> {
    let port_ship = scope
        .view
        .friendly_port_ships
        .get(ship_id)
        .ok_or(DegradedObjectiveReason::EntityNotFound)?;
    if !is_nation_controlled_by_power(scope.view, &port_ship.owner_nation, scope.active_power) {
        return Err(DegradedObjectiveReason::ForeignOwner);
    }
    if !scope.subtree_nodes.contains(&port_ship.command_node_id) {
        return Err(DegradedObjectiveReason::OutOfSubtree);
    }
    if port_ship.port_hex != port_hex {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    if !claims.port_ships.insert(ship_id.clone()) {
        return Err(DegradedObjectiveReason::DuplicateAssignment);
    }
    Ok(())
}

/// Filters `fleet_parameters.ship_ids`, recording one degraded note per stripped ship entry.
fn strip_assemble_fleet_ships(
    scope: &NavalValidationScope<'_>,
    claims: &mut NavalDeduplicationClaims,
    fleet_parameters: &AssembleFleetParameters<'_>,
    notes: &mut Vec<DegradedObjectiveNote>,
) -> Vec<ShipId> {
    let mut surviving_ships = Vec::with_capacity(fleet_parameters.ship_ids.len());
    for ship_id in fleet_parameters.ship_ids {
        match validate_assemble_fleet_ship(scope, claims, fleet_parameters.port_hex, ship_id) {
            Ok(()) => surviving_ships.push(ship_id.clone()),
            Err(reason) => notes.push(naval_note(
                Some(fleet_parameters.objective_index),
                reason,
                fleet_parameters.from_prior_plan,
            )),
        }
    }
    surviving_ships
}

/// Validates whole-objective spatial checks and performs per-ship stripping for `AssembleFleet`.
fn sanitize_assemble_fleet(
    scope: &NavalValidationScope<'_>,
    claims: &mut NavalDeduplicationClaims,
    fleet_parameters: &AssembleFleetParameters<'_>,
    notes: &mut Vec<DegradedObjectiveNote>,
) -> Option<NavalObjective> {
    if let Err(reason) = validate_assemble_fleet_spatial_and_owner(scope, fleet_parameters) {
        notes.push(naval_note(
            Some(fleet_parameters.objective_index),
            reason,
            fleet_parameters.from_prior_plan,
        ));
        return None;
    }

    let surviving_ships = strip_assemble_fleet_ships(scope, claims, fleet_parameters, notes);
    if surviving_ships.is_empty() {
        return None;
    }

    Some(NavalObjective::AssembleFleet {
        port_hex: fleet_parameters.port_hex,
        ship_ids: surviving_ships,
        sea_hex: fleet_parameters.sea_hex,
        owner_nation: fleet_parameters.owner_nation.clone(),
    })
}

/// Validates task-force subtree ownership, convoy route existence, and sea-zone proximity for `ConvoyMission`.
fn validate_convoy_mission_objective(
    scope: &NavalValidationScope<'_>,
    task_force_id: &TaskForceId,
    route_id: &sim_core::ConvoyRouteId,
    convoy_kind: ConvoyMissionKind,
) -> Result<(), DegradedObjectiveReason> {
    let task_force = require_subtree_task_force(
        scope.view,
        scope.active_power,
        scope.subtree_nodes,
        task_force_id,
    )?;
    let route_zones = scope
        .scenario
        .convoy_route_sea_zones(route_id)
        .map_err(|_| DegradedObjectiveReason::EntityNotFound)?;
    if matches!(
        convoy_kind,
        ConvoyMissionKind::Raid | ConvoyMissionKind::Escort
    ) {
        let task_force_hex_id = scope
            .scenario
            .hex_id(task_force.sea_hex)
            .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
        let task_force_zone = scope
            .scenario
            .static_hex(task_force_hex_id)
            .ok()
            .and_then(|static_hex| static_hex.sea_zone)
            .and_then(|slot| scope.scenario.sea_zone_for_slot(slot).ok())
            .ok_or(DegradedObjectiveReason::InvalidSpatialTarget)?;
        let in_or_adjacent_to_route = route_zones.iter().any(|route_zone| {
            route_zone == task_force_zone
                || scope
                    .scenario
                    .are_sea_zones_adjacent(task_force_zone, route_zone)
        });
        if !in_or_adjacent_to_route {
            return Err(DegradedObjectiveReason::InvalidSpatialTarget);
        }
    }
    Ok(())
}

/// Validates task-force ownership and coastal land placement of `unit_id` for `EmbarkUnit`.
fn validate_embark_unit_objective(
    scope: &NavalValidationScope<'_>,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
) -> Result<(), DegradedObjectiveReason> {
    let _ = require_subtree_task_force(
        scope.view,
        scope.active_power,
        scope.subtree_nodes,
        task_force_id,
    )?;
    let unit =
        require_subtree_ground_unit(scope.view, scope.active_power, scope.subtree_nodes, unit_id)?;
    let GroundUnitLocationView::LandHex { coord } = unit.location else {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    };
    let unit_hex_id = scope
        .scenario
        .hex_id(coord)
        .map_err(|_| DegradedObjectiveReason::OutOfBounds)?;
    if !is_coastal_land_hex(scope.scenario, unit_hex_id) {
        return Err(DegradedObjectiveReason::InvalidSpatialTarget);
    }
    Ok(())
}

/// Validates task-force subtree ownership and sea-hex target for `PatrolOrMove` and `NavalStrike`.
fn validate_sea_target_task_force_mission(
    scope: &NavalValidationScope<'_>,
    task_force_id: &TaskForceId,
    target_hex: HexCoord,
) -> Result<(), DegradedObjectiveReason> {
    let _ = require_subtree_task_force(
        scope.view,
        scope.active_power,
        scope.subtree_nodes,
        task_force_id,
    )?;
    validate_sea_hex(scope.scenario, target_hex)
}

/// Validates task-force subtree ownership and friendly-access port target for `ReturnToPort`.
fn validate_return_to_port_objective(
    scope: &NavalValidationScope<'_>,
    task_force_id: &TaskForceId,
    port_hex: HexCoord,
) -> Result<(), DegradedObjectiveReason> {
    let _ = require_subtree_task_force(
        scope.view,
        scope.active_power,
        scope.subtree_nodes,
        task_force_id,
    )?;
    let _ = validate_friendly_port_hex(scope.view, scope.scenario, scope.active_power, port_hex)?;
    Ok(())
}

/// Validates and deduplicates one non-`AssembleFleet` [`NavalObjective`].
fn sanitize_task_force_mission(
    scope: &NavalValidationScope<'_>,
    claims: &mut NavalDeduplicationClaims,
    mission: &NavalObjective,
) -> Result<NavalObjective, DegradedObjectiveReason> {
    match mission {
        NavalObjective::PatrolOrMove {
            task_force_id,
            target_hex,
        }
        | NavalObjective::NavalStrike {
            task_force_id,
            target_hex,
        } => {
            validate_sea_target_task_force_mission(scope, task_force_id, *target_hex)?;
            claims.claim_task_force(task_force_id)?;
        }
        NavalObjective::ConvoyMission {
            task_force_id,
            route_id,
            mission: convoy_kind,
        } => {
            validate_convoy_mission_objective(scope, task_force_id, route_id, *convoy_kind)?;
            claims.claim_task_force(task_force_id)?;
        }
        NavalObjective::EmbarkUnit {
            task_force_id,
            unit_id,
        } => {
            validate_embark_unit_objective(scope, task_force_id, unit_id)?;
            claims.claim_task_force_and_unit(task_force_id, unit_id)?;
        }
        NavalObjective::DisembarkUnit {
            task_force_id,
            unit_id,
            target_hex,
        } => {
            validate_embarked_landing_objective(scope, task_force_id, unit_id, *target_hex, true)?;
            claims.claim_task_force_and_unit(task_force_id, unit_id)?;
        }
        NavalObjective::AmphibiousLanding {
            task_force_id,
            unit_id,
            target_hex,
        } => {
            validate_embarked_landing_objective(scope, task_force_id, unit_id, *target_hex, false)?;
            claims.claim_task_force_and_unit(task_force_id, unit_id)?;
        }
        NavalObjective::ReturnToPort {
            task_force_id,
            port_hex,
        } => {
            validate_return_to_port_objective(scope, task_force_id, *port_hex)?;
            claims.claim_task_force(task_force_id)?;
        }
        NavalObjective::AssembleFleet { .. } => {
            return Err(DegradedObjectiveReason::ValidationRejected);
        }
    }
    Ok(mission.clone())
}

/// Sanitizes a single naval mission entry and records any degraded notes emitted for it.
fn sanitize_single_naval_mission(
    scope: &NavalValidationScope<'_>,
    claims: &mut NavalDeduplicationClaims,
    mission: &NavalObjective,
    objective_index: u32,
    from_prior_plan: bool,
    notes: &mut Vec<DegradedObjectiveNote>,
) -> Option<(NavalObjective, ObjectiveOrigin)> {
    let sanitized = if let NavalObjective::AssembleFleet {
        port_hex,
        ship_ids,
        sea_hex,
        owner_nation,
    } = mission
    {
        let fleet_parameters = AssembleFleetParameters {
            objective_index,
            from_prior_plan,
            port_hex: *port_hex,
            ship_ids,
            sea_hex: *sea_hex,
            owner_nation,
        };
        sanitize_assemble_fleet(scope, claims, &fleet_parameters, notes)?
    } else {
        match sanitize_task_force_mission(scope, claims, mission) {
            Ok(valid_mission) => valid_mission,
            Err(reason) => {
                notes.push(naval_note(Some(objective_index), reason, from_prior_plan));
                return None;
            }
        }
    };
    Some((
        sanitized,
        ObjectiveOrigin {
            domain: TacticalDomain::Naval,
            objective_index,
            from_prior_plan,
        },
    ))
}

/// Sanitizes a [`NavalMissionPlan`] and determines whether domain-isolated fallback must trigger.
pub(super) fn sanitize_naval_plan(
    view: &FowView,
    scenario: &StaticScenario,
    expected_header: &SubPlanHeader<'_>,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    plan: &NavalMissionPlan,
    from_prior_plan: bool,
) -> SanitizedNavalPlan {
    if !validate_subplan_header(
        expected_header,
        &SubmittedSubPlanHeader {
            major_power_id: &plan.major_power_id,
            theater_command_id: &plan.theater_command_id,
            role_id: &plan.role_id,
            turn: plan.turn,
            item_count: plan.missions.len(),
            notes: plan.notes.as_deref(),
            from_prior_plan,
        },
    ) {
        return SanitizedNavalPlan {
            plan: None,
            origins: Vec::new(),
            notes: vec![naval_note(
                None,
                DegradedObjectiveReason::PlanOwnershipRejected,
                from_prior_plan,
            )],
            needs_fallback: true,
        };
    }

    let scope = NavalValidationScope {
        view,
        scenario,
        active_power: expected_header.major_power_id,
        subtree_nodes,
    };
    let mut claims = NavalDeduplicationClaims::default();
    let mut surviving_missions = Vec::new();
    let mut origins = Vec::new();
    let mut notes = Vec::new();

    for (raw_index, mission) in plan.missions.iter().enumerate() {
        let objective_index = u32::try_from(raw_index).unwrap_or(u32::MAX);
        if let Some((sanitized, origin)) = sanitize_single_naval_mission(
            &scope,
            &mut claims,
            mission,
            objective_index,
            from_prior_plan,
            &mut notes,
        ) {
            surviving_missions.push(sanitized);
            origins.push(origin);
        }
    }

    let requested_any = !plan.missions.is_empty();
    let triggers_fallback = (requested_any && surviving_missions.is_empty())
        || (from_prior_plan && surviving_missions.is_empty());

    if triggers_fallback {
        return SanitizedNavalPlan {
            plan: None,
            origins: Vec::new(),
            notes,
            needs_fallback: true,
        };
    }

    SanitizedNavalPlan {
        plan: Some(NavalMissionPlan {
            major_power_id: plan.major_power_id.clone(),
            theater_command_id: plan.theater_command_id.clone(),
            role_id: plan.role_id.clone(),
            turn: plan.turn,
            missions: surviving_missions,
            notes: plan.notes.clone(),
        }),
        origins,
        notes,
        needs_fallback: false,
    }
}

//! Feature-gated (`testkit`) [`ReferenceEngine`] and shared capability-gated
//! [`run_simulation_engine_conformance_suite`] for downstream engine verification (`RSK-070`,
//! `RSK-088`).

use std::collections::BTreeSet;
use std::sync::Arc;

use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirDirectiveKind,
    AirWingId, AirWingState, BPS_SCALE, CampaignAction, CommandNodeId, CommandNodeKind,
    CommandableEntityRef, ConvoyMissionAssignment, ConvoyMissionKind, ConvoyRouteId,
    DiplomaticStatusView, DomainEvent, EconomyAction, GroundAction, GroundUnitLocation,
    GroundUnitState, HexCoord, HexId, HexRect, MajorPowerId, NationId, NavalAirAction,
    PlayableSide, PortShipState, ProductionQueueItem, RoleTopology, SafeI64, ShipId, SideId,
    StaticHex, StaticScenario, TaskForceId, TurnAction, UnitId, UnitTypeId, WorldState,
    WorldStateHash, can_share_friendly_access, hex_distance,
};

use crate::dto::{
    CombatReportLog, FowView, GroundUnitLocationView, ObserverView, RenderSlice,
    Stage2ValidationView, TheaterFowSlice, TurnEventLog,
};
use crate::error::{
    ApplyActionError, FowError, FowErrorCode, ValidationError, ValidationErrorCode,
};
use crate::session::{
    AnnotatedDomainEvent, ApplyActionResult, EndTurnResult, EventAttribution, FowSession,
    SimulationEngine,
};
use crate::validation::{
    CompositeActionValidator, DomainActionValidator, TurnExecutionStage, ValidationView,
};
use crate::visibility::playable_side_for_id;

/// Optional domain capabilities advertised by a [`SimulationEngine`] under conformance testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineCapabilities {
    /// Whether the engine mounts an economy-domain validator and executor.
    pub supports_economy: bool,
    /// Whether the engine mounts a campaign-domain validator and executor.
    pub supports_campaign: bool,
    /// Whether the engine mounts a naval/air-domain validator and executor.
    pub supports_naval_air: bool,
}

/// Deterministic scenario, capability flags, and sample actions driving
/// [`run_simulation_engine_conformance_suite`].
#[derive(Debug, Clone)]
pub struct ConformanceFixture {
    /// Starting authoritative world state cloned into each conformance sub-check.
    pub initial_world: WorldState,
    /// Domain capabilities supported by the engine under test.
    pub capabilities: EngineCapabilities,
    /// Universal Stage 2 `GroundAction::ReassignCommand` action verified across all engines.
    pub stage2_reassign_action: TurnAction,
    /// Stage 2 economy action required when `capabilities.supports_economy == true`.
    pub stage2_economy_action: Option<TurnAction>,
    /// Stage 2 campaign action required when `capabilities.supports_campaign == true`.
    pub stage2_campaign_action: Option<TurnAction>,
    /// Live Stage 3 ground movement action verified across all engines.
    pub live_move_action: TurnAction,
    /// Live Stage 3 naval/air action required when `capabilities.supports_naval_air == true`.
    pub live_naval_air_action: Option<TurnAction>,
    /// Viewport rectangle exercised during `render_slice` conformance checks.
    pub viewport: HexRect,
}

/// Maps a `sim_core::SimError` into a non-reflecting [`FowError`].
fn map_sim_core_error(error: sim_core::SimError) -> FowError {
    let code = match error.code {
        sim_core::SimErrorCode::OutOfBounds => FowErrorCode::OutOfBounds,
        sim_core::SimErrorCode::IntegerOverflow => FowErrorCode::IntegerOverflow,
        _ => FowErrorCode::SimCoreError,
    };
    FowError::new(code, "underlying sim_core mutation failed")
}

/// Returns `true` iff `owner_nation` is active (spawned, non-capitulated) and controlled by
/// `view.active_power()`.
fn is_controlled_by_active_power(view: &ValidationView<'_>, owner_nation: &NationId) -> bool {
    match owner_nation {
        NationId::Major { id } => id == view.active_power(),
        NationId::Minor { .. } => {
            view.nation_diplomatic_status(owner_nation)
                .is_some_and(|status| {
                    status.spawned
                        && !status.capitulated
                        && status.controlling_major_power.as_ref() == Some(view.active_power())
                })
        }
    }
}

/// Resolves an in-bounds coordinate to `(HexId, &StaticHex)`, mapping bounds errors to
/// [`ValidationErrorCode::OutOfBounds`].
fn resolve_static_hex<'a>(
    scenario: &'a StaticScenario,
    coord: HexCoord,
    out_of_bounds_message: &'static str,
) -> Result<(HexId, &'a StaticHex), ValidationError> {
    let hex_id = scenario.hex_id(coord).map_err(|_| {
        ValidationError::new(ValidationErrorCode::OutOfBounds, out_of_bounds_message)
    })?;
    let static_hex = scenario.static_hex(hex_id).map_err(|_| {
        ValidationError::new(ValidationErrorCode::OutOfBounds, out_of_bounds_message)
    })?;
    Ok((hex_id, static_hex))
}

/// Validates a non-empty adjacent movement `path` within `movement_points_remaining`, delegating
/// terrain and occupancy checks to `validate_step` for each resolved step.
fn validate_movement_path(
    scenario: &StaticScenario,
    start_coord: HexCoord,
    movement_points_remaining: u8,
    path: &[HexCoord],
    mut validate_step: impl FnMut(HexId, &StaticHex) -> Result<(), ValidationError>,
) -> Result<(), ValidationError> {
    if path.is_empty() {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "movement path must not be empty",
        ));
    }
    if path.len() > usize::from(movement_points_remaining) {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientMovementPoints,
            "movement path exceeds remaining movement points",
        ));
    }
    let mut cursor_coord = start_coord;
    for &step_coord in path {
        let (step_hex_id, step_static) =
            resolve_static_hex(scenario, step_coord, "movement path step is out of bounds")?;
        if hex_distance(cursor_coord, step_coord) != 1 {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "movement path steps must be adjacent",
            ));
        }
        validate_step(step_hex_id, step_static)?;
        cursor_coord = step_coord;
    }
    Ok(())
}

/// Required land facility kind checked by [`validate_friendly_facility_access`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FacilityRequirement {
    Port,
    Airfield,
}

/// Validates that `destination_coord` is an owned land hex with the required facility and friendly
/// diplomatic access for `view.active_power()`.
fn validate_friendly_facility_access(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    destination_coord: HexCoord,
    requirement: FacilityRequirement,
) -> Result<(), ValidationError> {
    let (destination_hex_id, destination_static) = resolve_static_hex(
        scenario,
        destination_coord,
        "destination facility hex is out of bounds",
    )?;
    let has_required_facility = match requirement {
        FacilityRequirement::Port => {
            destination_static.terrain.is_land() && destination_static.port_level > 0
        }
        FacilityRequirement::Airfield => {
            destination_static.terrain.is_land() && destination_static.airfield_level > 0
        }
    };
    if !has_required_facility {
        let message = match requirement {
            FacilityRequirement::Port => "destination hex must be a land port hex",
            FacilityRequirement::Airfield => "destination hex must be a land airfield hex",
        };
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTerrain,
            message,
        ));
    }
    let destination_owner = view.hex_owner(destination_hex_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "destination facility hex must be owned",
        )
    })?;
    let has_access =
        can_share_friendly_access(view, view.active_power(), destination_owner).unwrap_or(false);
    if !has_access {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "active power lacks friendly access to destination facility",
        ));
    }
    Ok(())
}

/// Validates that `node_id` is an operational (`TheaterBranchCommand` or `FieldHq`) node owned by
/// `view.active_power()`.
fn validate_active_operational_node(
    view: &ValidationView<'_>,
    node_id: &CommandNodeId,
) -> Result<(), ValidationError> {
    let node = view.friendly_command_node(node_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidCommandNode,
            "target command node does not exist or is not friendly",
        )
    })?;
    let operational = matches!(
        node.kind,
        CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
    );
    if &node.major_power_id != view.active_power() || !operational {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidCommandNode,
            "target command node must be an operational node owned by active power",
        ));
    }
    Ok(())
}

/// Computes `current_progress + spend` when the sum stays within `0..=MAX_JS_SAFE_INT`.
fn checked_next_tech_progress(current_progress: i64, spend: i64) -> Option<i64> {
    current_progress
        .checked_add(spend)
        .filter(|&total| total >= 0)
        .and_then(|total| SafeI64::new(total).ok())
        .map(SafeI64::get)
}

/// Minimal reference ground-domain validator for [`ReferenceEngine`].
struct ReferenceGroundValidator;

impl ReferenceGroundValidator {
    /// Validates minimal adjacent 1-MP-per-hex ground movement (`MoveUnit`).
    fn validate_move_unit(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        unit_id: &UnitId,
        path: &[HexCoord],
    ) -> Result<(), ValidationError> {
        let unit = view.friendly_ground_unit(unit_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "ground unit does not exist or is not friendly",
            )
        })?;
        if !is_controlled_by_active_power(view, &unit.owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "ground unit is not controlled by active power",
            ));
        }
        if unit.has_acted {
            return Err(ValidationError::new(
                ValidationErrorCode::AlreadyActed,
                "ground unit has already acted this turn",
            ));
        }
        let start_coord = match unit.location {
            GroundUnitLocationView::LandHex { coord } => coord,
            GroundUnitLocationView::Embarked { .. } => {
                return Err(ValidationError::new(
                    ValidationErrorCode::RuleViolation,
                    "embarked ground unit cannot perform land movement",
                ));
            }
        };
        validate_movement_path(
            scenario,
            start_coord,
            unit.movement_points_remaining,
            path,
            |step_hex_id, step_static| {
                if !step_static.terrain.is_land() {
                    return Err(ValidationError::new(
                        ValidationErrorCode::InvalidTerrain,
                        "ground unit cannot enter non-land terrain",
                    ));
                }
                if view.friendly_ground_unit_at(step_hex_id).is_some()
                    || view.spotted_ground_unit_at(step_hex_id).is_some()
                {
                    return Err(ValidationError::new(
                        ValidationErrorCode::TargetOccupied,
                        "ground movement destination hex is occupied",
                    ));
                }
                Ok(())
            },
        )
    }

    /// Validates `MoveFieldHq` ownership and owned-land destination rules.
    fn validate_move_field_hq(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        command_node_id: &CommandNodeId,
        target_hex: HexCoord,
    ) -> Result<(), ValidationError> {
        let node = view.friendly_command_node(command_node_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "FieldHq command node does not exist or is not friendly",
            )
        })?;
        if !matches!(node.kind, CommandNodeKind::FieldHq { .. }) {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidCommandNode,
                "command node is not a FieldHq",
            ));
        }
        if &node.major_power_id != view.active_power() {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "FieldHq is not owned by active power",
            ));
        }
        let (target_hex_id, static_hex) =
            resolve_static_hex(scenario, target_hex, "FieldHq target hex is out of bounds")?;
        if !static_hex.terrain.is_land() {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTerrain,
                "FieldHq must move onto a land hex",
            ));
        }
        if view.hex_owner(target_hex_id).is_none() {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "FieldHq destination hex must be owned",
            ));
        }
        Ok(())
    }

    /// Validates `ReassignCommand` target ownership and destination command node rules.
    fn validate_reassign(
        view: &ValidationView<'_>,
        target: &CommandableEntityRef,
        new_command_node_id: &CommandNodeId,
    ) -> Result<(), ValidationError> {
        let owner_nation = match target {
            CommandableEntityRef::GroundUnit { id } => {
                view.friendly_ground_unit(id).map(|unit| unit.owner_nation)
            }
            CommandableEntityRef::PortShip { id } => {
                view.friendly_port_ship(id).map(|ship| ship.owner_nation)
            }
            CommandableEntityRef::TaskForce { id } => view
                .friendly_task_force(id)
                .map(|task_force| task_force.owner_nation),
            CommandableEntityRef::AirWing { id } => view
                .friendly_air_wing(id)
                .map(|air_wing| air_wing.owner_nation),
        }
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "target entity does not exist or is not friendly",
            )
        })?;
        if !is_controlled_by_active_power(view, &owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "target entity is not controlled by active power",
            ));
        }
        validate_active_operational_node(view, new_command_node_id)
    }
}

impl DomainActionValidator for ReferenceGroundValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let TurnAction::Ground {
            action: ground_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "ground validator handles only ground actions",
            ));
        };
        match ground_action {
            GroundAction::MoveUnit { unit_id, path } => {
                Self::validate_move_unit(view, scenario, unit_id, path)
            }
            GroundAction::MoveFieldHq {
                command_node_id,
                target_hex,
            } => Self::validate_move_field_hq(view, scenario, command_node_id, *target_hex),
            GroundAction::ReassignCommand {
                target,
                new_command_node_id,
            } => Self::validate_reassign(view, target, new_command_node_id),
            _ => Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "ground action is not supported by ReferenceEngine",
            )),
        }
    }
}

/// Minimal reference economy-domain validator for [`ReferenceEngine`].
struct ReferenceEconomyValidator;

impl DomainActionValidator for ReferenceEconomyValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let TurnAction::Economy {
            action: economy_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "economy validator handles only economy actions",
            ));
        };
        match economy_action {
            EconomyAction::InvestResearch {
                tech_track_id,
                ic_spend,
            } => {
                if !scenario.tech().tracks.contains_key(tech_track_id) {
                    return Err(ValidationError::new(
                        ValidationErrorCode::InvalidTarget,
                        "tech track does not exist in scenario",
                    ));
                }
                if ic_spend.get() <= 0 {
                    return Err(ValidationError::new(
                        ValidationErrorCode::InvalidTarget,
                        "research ic_spend must be positive",
                    ));
                }
                let available_ic = view.available_ic(view.active_power()).unwrap_or(0);
                if ic_spend.get() > available_ic {
                    return Err(ValidationError::new(
                        ValidationErrorCode::InsufficientResources,
                        "active power lacks sufficient available_ic for research",
                    ));
                }
                let current_progress = view
                    .tech_progress_ic(view.active_power(), tech_track_id)
                    .unwrap_or(0);
                if checked_next_tech_progress(current_progress, ic_spend.get()).is_none() {
                    return Err(ValidationError::new(
                        ValidationErrorCode::RuleViolation,
                        "tech progress exceeds JSON-safe 53-bit integer bounds",
                    ));
                }
                Ok(())
            }
            EconomyAction::QueueProduction {
                unit_type_id,
                target_hex,
                command_node_id,
                owner_nation,
            } => {
                if !is_controlled_by_active_power(view, owner_nation) {
                    return Err(ValidationError::new(
                        ValidationErrorCode::NotOwnedByActivePower,
                        "production owner_nation is not controlled by active power",
                    ));
                }
                validate_active_operational_node(view, command_node_id)?;
                let (_, static_hex) = resolve_static_hex(
                    scenario,
                    *target_hex,
                    "production target_hex is out of bounds",
                )?;
                let unit_types = scenario.unit_types();
                if unit_types.ground.contains_key(unit_type_id) {
                    if !static_hex.terrain.is_land() {
                        return Err(ValidationError::new(
                            ValidationErrorCode::InvalidTerrain,
                            "ground production requires a land hex",
                        ));
                    }
                } else if unit_types.naval.contains_key(unit_type_id) {
                    if !static_hex.terrain.is_land() || static_hex.port_level == 0 {
                        return Err(ValidationError::new(
                            ValidationErrorCode::InvalidTerrain,
                            "naval production requires a land port hex",
                        ));
                    }
                } else if unit_types.air.contains_key(unit_type_id) {
                    if !static_hex.terrain.is_land() || static_hex.airfield_level == 0 {
                        return Err(ValidationError::new(
                            ValidationErrorCode::InvalidTerrain,
                            "air production requires a land airfield hex",
                        ));
                    }
                } else {
                    return Err(ValidationError::new(
                        ValidationErrorCode::InvalidTarget,
                        "unit_type_id does not exist in scenario",
                    ));
                }
                Ok(())
            }
            _ => Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "economy action is not supported by ReferenceEngine",
            )),
        }
    }
}

/// Minimal reference campaign-domain validator for [`ReferenceEngine`].
struct ReferenceCampaignValidator;

impl DomainActionValidator for ReferenceCampaignValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let TurnAction::Campaign {
            action: campaign_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "campaign validator handles only campaign actions",
            ));
        };
        match campaign_action {
            CampaignAction::DeclareWar { target } => {
                let target_status = view.nation_diplomatic_status(target).ok_or_else(|| {
                    ValidationError::new(
                        ValidationErrorCode::UnknownVisibleEntity,
                        "war declaration target nation does not exist",
                    )
                })?;
                if &target_status.side_id == view.viewing_side() {
                    return Err(ValidationError::new(
                        ValidationErrorCode::RuleViolation,
                        "cannot declare war on a same-side nation",
                    ));
                }
                if !target_status.spawned || target_status.capitulated {
                    return Err(ValidationError::new(
                        ValidationErrorCode::RuleViolation,
                        "cannot declare war on an unspawned or capitulated nation",
                    ));
                }
                if matches!(target, NationId::Minor { .. }) && !target_status.belligerent {
                    let Some(controller) = target_status.controlling_major_power else {
                        return Err(ValidationError::new(
                            ValidationErrorCode::RuleViolation,
                            "cannot declare war on an unaligned minor nation",
                        ));
                    };
                    let controller_belligerent = view
                        .major_power_view(&controller)
                        .is_some_and(|power| power.belligerent && !power.capitulated);
                    if !controller_belligerent {
                        return Err(ValidationError::new(
                            ValidationErrorCode::BelligerentRequired,
                            "minor nation controlling major power must be active and belligerent",
                        ));
                    }
                }
                Ok(())
            }
            _ => Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "campaign action is not supported by ReferenceEngine",
            )),
        }
    }
}

/// Minimal reference naval/air-domain validator for [`ReferenceEngine`].
struct ReferenceNavalAirValidator;

impl ReferenceNavalAirValidator {
    /// Validates `AssembleTaskForce` port/sea adjacency, ship custody, and command node rules.
    fn validate_assemble(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        port_hex: HexCoord,
        ship_ids: &[ShipId],
        sea_hex: HexCoord,
        command_node_id: &CommandNodeId,
        owner_nation: &NationId,
    ) -> Result<(), ValidationError> {
        if ship_ids.is_empty() {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "task force assembly requires at least one ship",
            ));
        }
        if !is_controlled_by_active_power(view, owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "task force owner_nation is not controlled by active power",
            ));
        }
        validate_active_operational_node(view, command_node_id)?;
        let (_, port_static) =
            resolve_static_hex(scenario, port_hex, "assembly port_hex is out of bounds")?;
        let (_, sea_static) =
            resolve_static_hex(scenario, sea_hex, "assembly sea_hex is out of bounds")?;
        if hex_distance(port_hex, sea_hex) != 1 {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "assembly sea_hex must be adjacent to port_hex",
            ));
        }
        if !port_static.terrain.is_land()
            || port_static.port_level == 0
            || !sea_static.terrain.is_sea()
        {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTerrain,
                "task force assembly requires a land port hex adjacent to a sea hex",
            ));
        }
        let mut seen = BTreeSet::new();
        for ship_id in ship_ids {
            if !seen.insert(ship_id) {
                return Err(ValidationError::new(
                    ValidationErrorCode::RuleViolation,
                    "duplicate ship_id in task force assembly",
                ));
            }
            let ship = view.friendly_port_ship(ship_id).ok_or_else(|| {
                ValidationError::new(
                    ValidationErrorCode::UnknownVisibleEntity,
                    "port ship does not exist or is not friendly",
                )
            })?;
            if !is_controlled_by_active_power(view, &ship.owner_nation) {
                return Err(ValidationError::new(
                    ValidationErrorCode::NotOwnedByActivePower,
                    "port ship is not controlled by active power",
                ));
            }
            if ship.port_hex != port_hex {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTarget,
                    "port ship is not stationed at specified port_hex",
                ));
            }
        }
        Ok(())
    }

    /// Validates `DisbandTaskForce` cargo, adjacency, port terrain, and diplomatic access.
    fn validate_disband(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        task_force_id: &TaskForceId,
        port_hex: HexCoord,
    ) -> Result<(), ValidationError> {
        let task_force = view.friendly_task_force(task_force_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "task force does not exist or is not friendly",
            )
        })?;
        if !is_controlled_by_active_power(view, &task_force.owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "task force is not controlled by active power",
            ));
        }
        if !task_force.embarked_ground_units.is_empty() {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "cannot disband task force with embarked ground units",
            ));
        }
        let _ = scenario.hex_id(port_hex).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "disband port_hex is out of bounds",
            )
        })?;
        if hex_distance(task_force.sea_hex, port_hex) != 1 {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "disband port_hex must be adjacent to task force",
            ));
        }
        validate_friendly_facility_access(view, scenario, port_hex, FacilityRequirement::Port)
    }

    /// Validates `MoveTaskForce` ownership, readiness, sea terrain, adjacency, and MP.
    fn validate_move_task_force(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        task_force_id: &TaskForceId,
        path: &[HexCoord],
    ) -> Result<(), ValidationError> {
        let task_force = view.friendly_task_force(task_force_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "task force does not exist or is not friendly",
            )
        })?;
        if !is_controlled_by_active_power(view, &task_force.owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "task force is not controlled by active power",
            ));
        }
        if task_force.has_acted {
            return Err(ValidationError::new(
                ValidationErrorCode::AlreadyActed,
                "task force has already acted this turn",
            ));
        }
        validate_movement_path(
            scenario,
            task_force.sea_hex,
            task_force.movement_points_remaining,
            path,
            |_, step_static| {
                if !step_static.terrain.is_sea() {
                    return Err(ValidationError::new(
                        ValidationErrorCode::InvalidTerrain,
                        "task force cannot enter non-sea terrain",
                    ));
                }
                Ok(())
            },
        )
    }

    /// Validates `SetConvoyMission` ownership, route existence, and sea-zone coverage.
    fn validate_convoy_mission(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        task_force_id: &TaskForceId,
        route_id: &ConvoyRouteId,
        mission: ConvoyMissionKind,
    ) -> Result<(), ValidationError> {
        let task_force = view.friendly_task_force(task_force_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "task force does not exist or is not friendly",
            )
        })?;
        if !is_controlled_by_active_power(view, &task_force.owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "task force is not controlled by active power",
            ));
        }
        let route_sea_zones = scenario.convoy_route_sea_zones(route_id).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "convoy route does not exist in scenario",
            )
        })?;
        if mission != ConvoyMissionKind::Clear {
            let (_, static_hex) = resolve_static_hex(
                scenario,
                task_force.sea_hex,
                "task force sea hex is out of bounds",
            )?;
            let sea_zone_id = static_hex
                .sea_zone
                .and_then(|slot| scenario.sea_zone_for_slot(slot).ok())
                .ok_or_else(|| {
                    ValidationError::new(
                        ValidationErrorCode::InvalidTerrain,
                        "task force hex has no sea zone assignment",
                    )
                })?;
            if !route_sea_zones.contains(sea_zone_id) {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTarget,
                    "task force sea zone is not along specified convoy route",
                ));
            }
        }
        Ok(())
    }

    /// Validates `RebaseAirWing` ownership, readiness, destination airfield, and friendly access.
    fn validate_rebase_air(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        air_wing_id: &AirWingId,
        target_airfield_hex: HexCoord,
    ) -> Result<(), ValidationError> {
        let air_wing = view.friendly_air_wing(air_wing_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "air wing does not exist or is not friendly",
            )
        })?;
        if !is_controlled_by_active_power(view, &air_wing.owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "air wing is not controlled by active power",
            ));
        }
        if air_wing.has_acted {
            return Err(ValidationError::new(
                ValidationErrorCode::AlreadyActed,
                "air wing has already acted this turn",
            ));
        }
        validate_friendly_facility_access(
            view,
            scenario,
            target_airfield_hex,
            FacilityRequirement::Airfield,
        )
    }

    /// Validates `SetAirDirective` ownership, readiness, target bounds, and airfield range.
    fn validate_air_directive(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        air_wing_id: &AirWingId,
        directive: AirDirectiveKind,
        target_hex: HexCoord,
    ) -> Result<(), ValidationError> {
        let air_wing = view.friendly_air_wing(air_wing_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::UnknownVisibleEntity,
                "air wing does not exist or is not friendly",
            )
        })?;
        if !is_controlled_by_active_power(view, &air_wing.owner_nation) {
            return Err(ValidationError::new(
                ValidationErrorCode::NotOwnedByActivePower,
                "air wing is not controlled by active power",
            ));
        }
        if air_wing.has_acted {
            return Err(ValidationError::new(
                ValidationErrorCode::AlreadyActed,
                "air wing has already acted this turn",
            ));
        }
        let target_hex_id = scenario.hex_id(target_hex).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "air directive target hex is out of bounds",
            )
        })?;
        if directive != AirDirectiveKind::StandDown {
            let airfield_hex_id = scenario.hex_id(air_wing.airfield_hex).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "air wing airfield hex is out of bounds",
                )
            })?;
            let in_range = scenario
                .is_hex_in_airfield_range(
                    airfield_hex_id,
                    target_hex_id,
                    &air_wing.unit_type_id,
                    air_wing.refit_tier,
                )
                .map_err(|_| {
                    ValidationError::new(
                        ValidationErrorCode::InvalidTarget,
                        "failed to evaluate airfield operational range",
                    )
                })?;
            if !in_range {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTarget,
                    "air directive target hex exceeds air wing operational range",
                ));
            }
        }
        Ok(())
    }
}

impl DomainActionValidator for ReferenceNavalAirValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let TurnAction::NavalAir {
            action: naval_air_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "naval/air validator handles only naval/air actions",
            ));
        };
        match naval_air_action {
            NavalAirAction::AssembleTaskForce {
                port_hex,
                ship_ids,
                sea_hex,
                command_node_id,
                owner_nation,
            } => Self::validate_assemble(
                view,
                scenario,
                *port_hex,
                ship_ids,
                *sea_hex,
                command_node_id,
                owner_nation,
            ),
            NavalAirAction::DisbandTaskForce {
                task_force_id,
                port_hex,
            } => Self::validate_disband(view, scenario, task_force_id, *port_hex),
            NavalAirAction::MoveTaskForce {
                task_force_id,
                path,
            } => Self::validate_move_task_force(view, scenario, task_force_id, path),
            NavalAirAction::SetConvoyMission {
                task_force_id,
                route_id,
                mission,
            } => Self::validate_convoy_mission(view, scenario, task_force_id, route_id, *mission),
            NavalAirAction::RebaseAirWing {
                air_wing_id,
                target_airfield_hex,
            } => Self::validate_rebase_air(view, scenario, air_wing_id, *target_airfield_hex),
            NavalAirAction::SetAirDirective {
                air_wing_id,
                directive,
                target_hex,
                ..
            } => Self::validate_air_directive(view, scenario, air_wing_id, *directive, *target_hex),
            _ => Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "naval/air action is not supported by ReferenceEngine",
            )),
        }
    }
}

/// Constructs the default 4-domain [`CompositeActionValidator`] used by [`ReferenceEngine::new`].
fn default_reference_validator() -> CompositeActionValidator {
    CompositeActionValidator::new()
        .with_ground(ReferenceGroundValidator)
        .with_economy(ReferenceEconomyValidator)
        .with_campaign(ReferenceCampaignValidator)
        .with_naval_air(ReferenceNavalAirValidator)
}

/// Resolves the unit IC cost for `QueueProduction` across ground, naval, and air unit types.
fn resolve_unit_ic_cost(
    scenario: &StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Result<i64, FowError> {
    let unit_types = scenario.unit_types();
    if let Some(unit_definition) = unit_types.ground.get(unit_type_id) {
        return Ok(unit_definition.ic_cost);
    }
    if let Some(unit_definition) = unit_types.naval.get(unit_type_id) {
        return Ok(unit_definition.ic_cost);
    }
    if let Some(unit_definition) = unit_types.air.get(unit_type_id) {
        return Ok(unit_definition.ic_cost);
    }
    Err(FowError::new(
        FowErrorCode::SimCoreError,
        "unknown unit type identifier for production queue",
    ))
}

/// Constructs a public `WarEntered` [`AnnotatedDomainEvent`] with empty pre-mutation attribution.
fn war_entered_event(nation: NationId, side_id: SideId) -> AnnotatedDomainEvent {
    AnnotatedDomainEvent {
        event: DomainEvent::WarEntered { nation, side_id },
        attribution: EventAttribution {
            former_facility_owner_side: None,
            moving_entity_side: None,
            contacted_entity_side: None,
        },
    }
}

/// Validates read-only whether `nation` may transition to `belligerent = true`, returning
/// `Ok(Some(side_id))` when a transition is required or `Ok(None)` when already belligerent.
fn precheck_belligerency_transition(
    world: &WorldState,
    nation: &NationId,
) -> Result<Option<SideId>, FowError> {
    let diplomacy = world.diplomacy_weather();
    match nation {
        NationId::Major { id } => {
            let power = diplomacy.major_powers.get(id).ok_or_else(|| {
                FowError::new(FowErrorCode::SimCoreError, "major power does not exist")
            })?;
            if power.belligerent {
                return Ok(None);
            }
            if power.capitulated {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "capitulated major power cannot become belligerent",
                ));
            }
            Ok(Some(power.side_id.clone()))
        }
        NationId::Minor { id } => {
            let minor = diplomacy.minor_nations.get(id).ok_or_else(|| {
                FowError::new(FowErrorCode::SimCoreError, "minor nation does not exist")
            })?;
            if minor.belligerent {
                return Ok(None);
            }
            if !minor.spawned || minor.capitulated {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "unspawned or capitulated minor nation cannot become belligerent",
                ));
            }
            let controller_id = minor.controlling_major_power.as_ref().ok_or_else(|| {
                FowError::new(
                    FowErrorCode::SimCoreError,
                    "unaligned minor nation cannot enter war directly",
                )
            })?;
            let controller = diplomacy.major_powers.get(controller_id).ok_or_else(|| {
                FowError::new(
                    FowErrorCode::SimCoreError,
                    "controlling major power does not exist",
                )
            })?;
            if !controller.belligerent || controller.capitulated {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "minor nation controlling major power must be active and belligerent",
                ));
            }
            Ok(Some(minor.side_id.clone()))
        }
    }
}

/// Converts a wire [`AirDirectiveKind`] into an optional [`ActiveAirDirective`].
fn to_active_air_directive(
    directive: AirDirectiveKind,
    target_hex: HexId,
    radius_hexes: u8,
) -> Option<ActiveAirDirective> {
    let active_kind = match directive {
        AirDirectiveKind::AirSuperiority => ActiveAirDirectiveKind::AirSuperiority,
        AirDirectiveKind::CloseAirSupport => ActiveAirDirectiveKind::CloseAirSupport,
        AirDirectiveKind::Interdiction => ActiveAirDirectiveKind::Interdiction,
        AirDirectiveKind::StrategicBombing => ActiveAirDirectiveKind::StrategicBombing,
        AirDirectiveKind::ReconNavalPatrol => ActiveAirDirectiveKind::ReconNavalPatrol,
        AirDirectiveKind::StandDown => return None,
    };
    Some(ActiveAirDirective {
        directive: active_kind,
        target_hex,
        radius_hexes,
    })
}

/// Executes a validated reference ground action against `world`.
fn execute_ground_action(
    world: &mut WorldState,
    ground_action: &GroundAction,
) -> Result<(), FowError> {
    match ground_action {
        GroundAction::MoveUnit { unit_id, path } => {
            let final_coord = *path
                .last()
                .ok_or_else(|| FowError::new(FowErrorCode::SimCoreError, "empty movement path"))?;
            let destination_hex = world.hex_id(final_coord).map_err(map_sim_core_error)?;
            let current_movement_points = world
                .entities()
                .ground_units
                .get(unit_id)
                .map(|unit| unit.movement_points_remaining)
                .ok_or_else(|| FowError::new(FowErrorCode::SimCoreError, "ground unit missing"))?;
            let step_cost = u8::try_from(path.len()).unwrap_or(u8::MAX);
            let remaining_movement_points = current_movement_points.saturating_sub(step_cost);
            world
                .move_ground_unit(unit_id, destination_hex, remaining_movement_points, true)
                .map_err(map_sim_core_error)
        }
        GroundAction::MoveFieldHq {
            command_node_id,
            target_hex,
        } => {
            let target_hex_id = world.hex_id(*target_hex).map_err(map_sim_core_error)?;
            world
                .move_field_hq(command_node_id, target_hex_id)
                .map_err(map_sim_core_error)
        }
        GroundAction::ReassignCommand {
            target,
            new_command_node_id,
        } => world
            .reassign_command(target.clone(), new_command_node_id.clone())
            .map_err(map_sim_core_error),
        _ => Err(FowError::new(
            FowErrorCode::SimCoreError,
            "unsupported ground action in ReferenceEngine",
        )),
    }
}

/// Executes a validated reference economy action against `world`.
fn execute_economy_action(
    world: &mut WorldState,
    economy_action: &EconomyAction,
) -> Result<(), FowError> {
    match economy_action {
        EconomyAction::InvestResearch {
            tech_track_id,
            ic_spend,
        } => {
            let active_power = world.active_power().clone();
            let spend = ic_spend.get();
            if spend <= 0 {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "research ic_spend must be positive",
                ));
            }
            if !world
                .static_scenario()
                .tech()
                .tracks
                .contains_key(tech_track_id)
            {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "tech track does not exist in scenario",
                ));
            }
            let mut economy = world
                .economy()
                .stockpiles
                .get(&active_power)
                .cloned()
                .ok_or_else(|| {
                    FowError::new(FowErrorCode::UnknownPower, "active power stockpile missing")
                })?;
            economy.available_ic = economy.available_ic.checked_sub(spend).ok_or_else(|| {
                FowError::new(FowErrorCode::IntegerOverflow, "available_ic underflow")
            })?;
            let current_progress = world
                .economy()
                .tech_progress_ic
                .get(&active_power)
                .and_then(|tracks| tracks.get(tech_track_id).copied())
                .unwrap_or(0);
            let next_progress =
                checked_next_tech_progress(current_progress, spend).ok_or_else(|| {
                    FowError::new(FowErrorCode::IntegerOverflow, "tech_progress_ic overflow")
                })?;
            world
                .set_power_economy(&active_power, economy)
                .map_err(map_sim_core_error)?;
            world
                .set_tech_progress_ic(&active_power, tech_track_id, next_progress)
                .map_err(map_sim_core_error)
        }
        EconomyAction::QueueProduction {
            unit_type_id,
            target_hex,
            command_node_id,
            owner_nation,
        } => {
            let active_power = world.active_power().clone();
            let target_hex_id = world.hex_id(*target_hex).map_err(map_sim_core_error)?;
            let ic_cost = resolve_unit_ic_cost(world.static_scenario(), unit_type_id)?;
            let mut queue = world
                .economy()
                .production_queue
                .get(&active_power)
                .cloned()
                .unwrap_or_default();
            queue.push(ProductionQueueItem {
                unit_type_id: unit_type_id.clone(),
                target_hex: target_hex_id,
                command_node_id: command_node_id.clone(),
                owner_nation: owner_nation.clone(),
                remaining_ic: ic_cost,
                total_ic: ic_cost,
            });
            world
                .set_production_queue(&active_power, queue)
                .map_err(map_sim_core_error)
        }
        _ => Err(FowError::new(
            FowErrorCode::SimCoreError,
            "unsupported economy action in ReferenceEngine",
        )),
    }
}

/// Executes a validated reference campaign action atomically against `world`.
fn execute_campaign_action(
    world: &mut WorldState,
    campaign_action: &CampaignAction,
) -> Result<Vec<AnnotatedDomainEvent>, FowError> {
    let CampaignAction::DeclareWar { target } = campaign_action else {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "unsupported campaign action in ReferenceEngine",
        ));
    };

    let actor_nation = NationId::Major {
        id: world.active_power().clone(),
    };
    let actor_transition_side = precheck_belligerency_transition(world, &actor_nation)?;
    let target_transition_side = precheck_belligerency_transition(world, target)?;

    let mut events = Vec::new();
    if let Some(side_id) = actor_transition_side {
        world
            .set_nation_belligerent_true(&actor_nation)
            .map_err(map_sim_core_error)?;
        events.push(war_entered_event(actor_nation.clone(), side_id));
    }
    if let Some(side_id) = target_transition_side
        && target != &actor_nation
    {
        world
            .set_nation_belligerent_true(target)
            .map_err(map_sim_core_error)?;
        events.push(war_entered_event(target.clone(), side_id));
    }
    Ok(events)
}

/// Converts a wire [`ConvoyMissionKind`] into an optional [`ConvoyMissionAssignment`].
fn to_convoy_mission_assignment(
    route_id: &ConvoyRouteId,
    mission: ConvoyMissionKind,
) -> Option<ConvoyMissionAssignment> {
    let active_mission = match mission {
        ConvoyMissionKind::Raid => ActiveConvoyMissionKind::Raid,
        ConvoyMissionKind::Escort => ActiveConvoyMissionKind::Escort,
        ConvoyMissionKind::Clear => return None,
    };
    Some(ConvoyMissionAssignment {
        route_id: route_id.clone(),
        mission: active_mission,
    })
}

/// Moves `task_force_id` along a validated sea `path`, decrementing its remaining movement points.
fn move_task_force_along_path(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    path: &[HexCoord],
) -> Result<(), FowError> {
    let final_coord = *path
        .last()
        .ok_or_else(|| FowError::new(FowErrorCode::SimCoreError, "empty task force path"))?;
    let destination_hex = world.hex_id(final_coord).map_err(map_sim_core_error)?;
    let current_movement_points = world
        .entities()
        .task_forces
        .get(task_force_id)
        .map(|task_force| task_force.movement_points_remaining)
        .ok_or_else(|| FowError::new(FowErrorCode::SimCoreError, "task force missing"))?;
    let step_cost = u8::try_from(path.len()).unwrap_or(u8::MAX);
    let remaining_movement_points = current_movement_points.saturating_sub(step_cost);
    world
        .move_task_force(
            task_force_id,
            destination_hex,
            remaining_movement_points,
            true,
        )
        .map_err(map_sim_core_error)
}

/// Executes a validated reference naval/air action against `world`.
fn execute_naval_air_action(
    world: &mut WorldState,
    naval_air_action: &NavalAirAction,
) -> Result<(), FowError> {
    match naval_air_action {
        NavalAirAction::AssembleTaskForce {
            ship_ids,
            sea_hex,
            command_node_id,
            owner_nation,
            ..
        } => {
            let sea_hex_id = world.hex_id(*sea_hex).map_err(map_sim_core_error)?;
            let task_force_id = world.allocate_task_force_id().map_err(map_sim_core_error)?;
            world
                .assemble_task_force(
                    task_force_id,
                    owner_nation.clone(),
                    command_node_id.clone(),
                    sea_hex_id,
                    ship_ids,
                )
                .map_err(map_sim_core_error)
        }
        NavalAirAction::DisbandTaskForce {
            task_force_id,
            port_hex,
        } => {
            let port_hex_id = world.hex_id(*port_hex).map_err(map_sim_core_error)?;
            world
                .disband_task_force(task_force_id, port_hex_id)
                .map_err(map_sim_core_error)
        }
        NavalAirAction::MoveTaskForce {
            task_force_id,
            path,
        } => move_task_force_along_path(world, task_force_id, path),
        NavalAirAction::SetConvoyMission {
            task_force_id,
            route_id,
            mission,
        } => {
            let assignment = to_convoy_mission_assignment(route_id, *mission);
            world
                .set_task_force_convoy_mission(task_force_id, assignment)
                .map_err(map_sim_core_error)
        }
        NavalAirAction::RebaseAirWing {
            air_wing_id,
            target_airfield_hex,
        } => {
            let destination_hex = world
                .hex_id(*target_airfield_hex)
                .map_err(map_sim_core_error)?;
            world
                .rebase_air_wing(air_wing_id, destination_hex, true)
                .map_err(map_sim_core_error)
        }
        NavalAirAction::SetAirDirective {
            air_wing_id,
            directive,
            target_hex,
            radius_hexes,
        } => {
            let target_hex_id = world.hex_id(*target_hex).map_err(map_sim_core_error)?;
            let active_directive =
                to_active_air_directive(*directive, target_hex_id, *radius_hexes);
            world
                .set_air_wing_directive(air_wing_id, active_directive, true)
                .map_err(map_sim_core_error)
        }
        _ => Err(FowError::new(
            FowErrorCode::SimCoreError,
            "unsupported naval/air action in ReferenceEngine",
        )),
    }
}

/// Executes a validated reference [`TurnAction`] against `world`.
fn execute_reference_action(
    world: &mut WorldState,
    action: &TurnAction,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<crate::dto::RawCombatReport>), FowError> {
    let events = match action {
        TurnAction::Ground {
            action: ground_action,
        } => {
            execute_ground_action(world, ground_action)?;
            Vec::new()
        }
        TurnAction::Economy {
            action: economy_action,
        } => {
            execute_economy_action(world, economy_action)?;
            Vec::new()
        }
        TurnAction::Campaign {
            action: campaign_action,
        } => execute_campaign_action(world, campaign_action)?,
        TurnAction::NavalAir {
            action: naval_air_action,
        } => {
            execute_naval_air_action(world, naval_air_action)?;
            Vec::new()
        }
    };
    Ok((events, Vec::new()))
}

/// Computes canonical next `(next_turn, next_active_side, next_active_power)` across all
/// non-capitulated playable powers (`Allies` ascending, then `Axis` ascending, then `turn + 1`).
fn compute_next_turn_cursor(
    world: &WorldState,
) -> Result<(u32, PlayableSide, MajorPowerId), FowError> {
    let mut allies_powers = Vec::new();
    let mut axis_powers = Vec::new();
    for (power_id, state) in &world.diplomacy_weather().major_powers {
        if state.capitulated {
            continue;
        }
        match playable_side_for_id(world, &state.side_id) {
            Some(PlayableSide::Allies) => allies_powers.push(power_id.clone()),
            Some(PlayableSide::Axis) => axis_powers.push(power_id.clone()),
            None => {}
        }
    }
    if allies_powers.is_empty() && axis_powers.is_empty() {
        return Err(FowError::new(
            FowErrorCode::MatchEnded,
            "zero non-capitulated playable major powers remain",
        ));
    }

    let current_turn = world.turn_meta().turn;
    let current_side = world.turn_meta().active_side;
    let current_power = &world.turn_meta().active_power;

    let current_side_powers = match current_side {
        PlayableSide::Allies => &allies_powers,
        PlayableSide::Axis => &axis_powers,
    };
    if let Some(next_power) = current_side_powers
        .iter()
        .find(|candidate| *candidate > current_power)
    {
        return Ok((current_turn, current_side, next_power.clone()));
    }

    if current_side == PlayableSide::Allies
        && let Some(first_axis) = axis_powers.first()
    {
        return Ok((current_turn, PlayableSide::Axis, first_axis.clone()));
    }

    let next_turn = current_turn.checked_add(1).ok_or_else(|| {
        FowError::new(
            FowErrorCode::IntegerOverflow,
            "campaign turn counter reached u32::MAX",
        )
    })?;
    if let Some(first_allies) = allies_powers.first() {
        return Ok((next_turn, PlayableSide::Allies, first_allies.clone()));
    }
    if let Some(first_axis) = axis_powers.first() {
        return Ok((next_turn, PlayableSide::Axis, first_axis.clone()));
    }
    Err(FowError::new(
        FowErrorCode::MatchEnded,
        "zero non-capitulated playable major powers remain",
    ))
}

/// Pre-validates that `owner_nation` has an active controlling major power owning an operational
/// `command_node_id` (`TheaterBranchCommand` or `FieldHq`) before allocating any dynamic entity ID.
fn precheck_active_entity_command_node(
    world: &WorldState,
    owner_nation: &NationId,
    command_node_id: &CommandNodeId,
) -> Result<(), FowError> {
    let status = world
        .nation_diplomatic_status(owner_nation)
        .ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "entity owner nation does not exist",
            )
        })?;
    if !status.spawned {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "unspawned minor nation cannot own active entities",
        ));
    }
    let controller = world
        .controlling_major_power(owner_nation)
        .map_err(map_sim_core_error)?
        .ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "unaligned minor nation cannot own active entities",
            )
        })?;
    let command_node = world
        .entities()
        .command_nodes
        .get(command_node_id)
        .ok_or_else(|| {
            FowError::new(
                FowErrorCode::SimCoreError,
                "referenced command node does not exist",
            )
        })?;
    if command_node.major_power_id != controller
        || matches!(command_node.kind, CommandNodeKind::NationalHighCommand)
    {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "command node must be an operational node owned by the controlling major power",
        ));
    }
    Ok(())
}

/// Pre-validates all `sim_core::WorldState::spawn_ground_unit` preconditions read-only before
/// consuming `next_entity_seq`.
fn precheck_ground_unit_spawn(world: &WorldState, unit: &GroundUnitState) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let _ = scenario
        .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)
        .map_err(map_sim_core_error)?;
    precheck_active_entity_command_node(world, &unit.owner_nation, &unit.command_node_id)?;
    if unit.strength_bps == 0 || unit.strength_bps > BPS_SCALE {
        return Err(FowError::new(
            FowErrorCode::OutOfBounds,
            "active ground unit strength_bps must be in 1..=BPS_SCALE",
        ));
    }
    let GroundUnitLocation::LandHex { hex: target_hex } = unit.location else {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "spawn_ground_unit requires GroundUnitLocation::LandHex",
        ));
    };
    let target_static = scenario
        .static_hex(target_hex)
        .map_err(map_sim_core_error)?;
    if !target_static.terrain.is_land() {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "ground unit must spawn on a land hex",
        ));
    }
    if world.ground_unit_at(target_hex).is_some() {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "destination land hex is already occupied",
        ));
    }
    Ok(())
}

/// Pre-validates all `sim_core::WorldState::add_port_ship` preconditions read-only before
/// consuming `next_entity_seq`.
fn precheck_port_ship_addition(world: &WorldState, ship: &PortShipState) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let _ = scenario
        .effective_naval_stats(&ship.unit_type_id, ship.refit_tier)
        .map_err(map_sim_core_error)?;
    precheck_active_entity_command_node(world, &ship.owner_nation, &ship.command_node_id)?;
    let port_static = scenario
        .static_hex(ship.port_hex)
        .map_err(map_sim_core_error)?;
    if !port_static.terrain.is_land() || port_static.port_level == 0 {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "port ship requires a land hex with port_level > 0",
        ));
    }
    if ship.hp_bps == 0 || ship.hp_bps > BPS_SCALE {
        return Err(FowError::new(
            FowErrorCode::OutOfBounds,
            "active port ship hp_bps must be in 1..=BPS_SCALE",
        ));
    }
    Ok(())
}

/// Pre-validates all `sim_core::WorldState::add_air_wing` preconditions read-only before consuming
/// `next_entity_seq`.
fn precheck_air_wing_addition(world: &WorldState, air_wing: &AirWingState) -> Result<(), FowError> {
    let scenario = world.static_scenario();
    let _ = scenario
        .effective_air_stats(&air_wing.unit_type_id, air_wing.refit_tier)
        .map_err(map_sim_core_error)?;
    precheck_active_entity_command_node(world, &air_wing.owner_nation, &air_wing.command_node_id)?;
    let airfield_static = scenario
        .static_hex(air_wing.airfield_hex)
        .map_err(map_sim_core_error)?;
    if !airfield_static.terrain.is_land() || airfield_static.airfield_level == 0 {
        return Err(FowError::new(
            FowErrorCode::SimCoreError,
            "air wing requires a land hex with airfield_level > 0",
        ));
    }
    if air_wing.strength_bps == 0 || air_wing.strength_bps > BPS_SCALE {
        return Err(FowError::new(
            FowErrorCode::OutOfBounds,
            "active air wing strength_bps must be in 1..=BPS_SCALE",
        ));
    }
    if let Some(directive) = &air_wing.directive {
        let _ = scenario
            .static_hex(directive.target_hex)
            .map_err(map_sim_core_error)?;
    }
    Ok(())
}

/// Feature-gated reference [`SimulationEngine`] wrapping [`FowSession`] and
/// [`CompositeActionValidator`] for minimal deterministic testing (`RSK-070`, `RSK-088`).
pub struct ReferenceEngine {
    session: FowSession,
    validator: CompositeActionValidator,
}

impl ReferenceEngine {
    /// Creates a [`ReferenceEngine`] owning `world` with all reference domain validators mounted.
    pub fn new(world: WorldState) -> Self {
        Self::with_validator(world, default_reference_validator())
    }

    /// Creates a [`ReferenceEngine`] owning `world` with a custom [`CompositeActionValidator`].
    pub fn with_validator(world: WorldState, validator: CompositeActionValidator) -> Self {
        Self {
            session: FowSession::new(world),
            validator,
        }
    }

    /// Borrows the underlying [`FowSession`].
    pub fn session(&self) -> &FowSession {
        &self.session
    }

    /// Borrows the underlying authoritative [`WorldState`].
    pub fn world(&self) -> &WorldState {
        self.session.world()
    }

    /// Allocates a dynamic [`UnitId`] and spawns a land ground unit through `FowSession::mutate_world`.
    ///
    /// # Errors
    ///
    /// Returns [`FowError`] on stage/match guard violations or `sim_core` spawn failures without
    /// consuming `next_entity_seq` on failed placement checks.
    pub fn spawn_ground_unit(&mut self, unit: GroundUnitState) -> Result<UnitId, FowError> {
        self.session.mutate_world(|world| {
            precheck_ground_unit_spawn(world, &unit)?;
            let unit_id = world.allocate_unit_id().map_err(map_sim_core_error)?;
            world
                .spawn_ground_unit(unit_id.clone(), unit)
                .map_err(map_sim_core_error)?;
            Ok((unit_id, Vec::new(), Vec::new()))
        })
    }

    /// Destroys a ground unit by `unit_id` through `FowSession::mutate_world`.
    ///
    /// # Errors
    ///
    /// Returns [`FowError`] on stage/match guard violations or unknown unit.
    pub fn remove_ground_unit(&mut self, unit_id: &UnitId) -> Result<(), FowError> {
        self.session.mutate_world(|world| {
            world
                .destroy_ground_unit(unit_id)
                .map_err(map_sim_core_error)?;
            Ok(((), Vec::new(), Vec::new()))
        })
    }

    /// Allocates a dynamic [`ShipId`] and adds a port ship through `FowSession::mutate_world`.
    ///
    /// # Errors
    ///
    /// Returns [`FowError`] on stage/match guard violations or `sim_core` port-ship failures without
    /// consuming `next_entity_seq` on failed placement checks.
    pub fn add_port_ship(&mut self, ship: PortShipState) -> Result<ShipId, FowError> {
        self.session.mutate_world(|world| {
            precheck_port_ship_addition(world, &ship)?;
            let ship_id = world.allocate_ship_id().map_err(map_sim_core_error)?;
            world
                .add_port_ship(ship_id.clone(), ship)
                .map_err(map_sim_core_error)?;
            Ok((ship_id, Vec::new(), Vec::new()))
        })
    }

    /// Allocates a dynamic [`AirWingId`] and adds an air wing through `FowSession::mutate_world`.
    ///
    /// # Errors
    ///
    /// Returns [`FowError`] on stage/match guard violations or `sim_core` air-wing failures without
    /// consuming `next_entity_seq` on failed placement checks.
    pub fn add_air_wing(&mut self, air_wing: AirWingState) -> Result<AirWingId, FowError> {
        self.session.mutate_world(|world| {
            precheck_air_wing_addition(world, &air_wing)?;
            let air_wing_id = world.allocate_air_wing_id().map_err(map_sim_core_error)?;
            world
                .add_air_wing(air_wing_id.clone(), air_wing)
                .map_err(map_sim_core_error)?;
            Ok((air_wing_id, Vec::new(), Vec::new()))
        })
    }

    /// Delegates atomic transient recon reveals to `FowSession::apply_recon_sweep`.
    ///
    /// # Errors
    ///
    /// Returns [`FowError`] on stage violations, overflow, or invalid side/hexes.
    pub fn apply_recon_sweep(&mut self, side: &SideId, hexes: &[HexId]) -> Result<u32, FowError> {
        self.session.apply_recon_sweep(side, hexes)
    }

    /// Delegates map-clamped radius transient recon reveals to `FowSession::apply_recon_sweep_radius`.
    ///
    /// # Errors
    ///
    /// Returns [`FowError`] on stage violations, overflow, or invalid side/center.
    pub fn apply_recon_sweep_radius(
        &mut self,
        side: &SideId,
        center: HexId,
        radius: u8,
    ) -> Result<u32, FowError> {
        self.session.apply_recon_sweep_radius(side, center, radius)
    }

    /// Declares a permanent one-way campaign `victor` through `FowSession::mutate_world`.
    ///
    /// # Errors
    ///
    /// Returns [`FowError`] on stage violations or when a victor was already declared.
    pub fn declare_victor(&mut self, victor: PlayableSide) -> Result<(), FowError> {
        self.session.mutate_world(|world| {
            world.set_victor(victor).map_err(map_sim_core_error)?;
            let victory_event = AnnotatedDomainEvent {
                event: DomainEvent::VictoryTriggered { winner: victor },
                attribution: EventAttribution {
                    former_facility_owner_side: None,
                    moving_entity_side: None,
                    contacted_entity_side: None,
                },
            };
            Ok(((), vec![victory_event], Vec::new()))
        })
    }
}

impl SimulationEngine for ReferenceEngine {
    fn static_scenario(&self) -> &Arc<StaticScenario> {
        self.session.static_scenario()
    }

    fn role_topology(&self) -> &RoleTopology {
        self.session.role_topology()
    }

    fn turn(&self) -> u32 {
        self.session.turn()
    }

    fn active_side(&self) -> PlayableSide {
        self.session.active_side()
    }

    fn active_side_id(&self) -> &SideId {
        self.session.active_side_id()
    }

    fn active_power(&self) -> &MajorPowerId {
        self.session.active_power()
    }

    fn victor(&self) -> Option<PlayableSide> {
        self.session.victor()
    }

    fn stage(&self) -> TurnExecutionStage {
        self.session.stage()
    }

    fn state_hash(&self) -> WorldStateHash {
        self.session.state_hash()
    }

    fn active_fow_view(&self) -> Result<&FowView, FowError> {
        self.session.active_fow_view()
    }

    fn fow_view(&self, side: &SideId) -> Result<FowView, FowError> {
        self.session.fow_view(side)
    }

    fn theater_fow_slice(
        &self,
        side: &SideId,
        major_power_id: &MajorPowerId,
        theater_node_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> Result<TheaterFowSlice, FowError> {
        self.session
            .theater_fow_slice(side, major_power_id, theater_node_id, ao_margin_hexes)
    }

    fn render_slice(&self, side: &SideId, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.session.render_slice(side, viewport)
    }

    fn stage2_validation_view(&self) -> Result<&Stage2ValidationView, FowError> {
        self.session.stage2_validation_view()
    }

    fn observer_view(&self) -> Result<ObserverView, FowError> {
        self.session.observer_view()
    }

    fn observer_render_slice(&self, viewport: HexRect) -> Result<RenderSlice, FowError> {
        self.session.observer_render_slice(viewport)
    }

    fn turn_event_log(&self, side: &SideId) -> Result<TurnEventLog, FowError> {
        self.session.turn_event_log(side)
    }

    fn combat_reports(&self, side: &SideId) -> Result<CombatReportLog, FowError> {
        self.session.combat_reports(side)
    }

    fn begin_stage2(&mut self) -> Result<(), FowError> {
        self.session.begin_stage2()
    }

    fn finish_stage2(&mut self) -> Result<FowView, FowError> {
        self.session.finish_stage2()
    }

    fn validate_action(&self, action: &TurnAction) -> Result<(), ValidationError> {
        self.session.validate_action(&self.validator, action)
    }

    fn apply_action(&mut self, action: &TurnAction) -> Result<ApplyActionResult, ApplyActionError> {
        self.session
            .execute_action(&self.validator, action, |world| {
                execute_reference_action(world, action)
            })
    }

    fn end_turn(&mut self) -> Result<EndTurnResult, FowError> {
        self.session.complete_turn(|world| {
            let (next_turn, next_side, next_power) = compute_next_turn_cursor(world)?;
            world
                .advance_turn(next_turn, next_side, next_power.clone())
                .map_err(map_sim_core_error)?;
            world
                .refresh_power_turn_readiness(&next_power)
                .map_err(map_sim_core_error)?;
            Ok((Vec::new(), Vec::new()))
        })
    }
}

/// Verifies that every enabled capability flag in `fixture` carries its required sample action.
fn verify_fixture_completeness(fixture: &ConformanceFixture) -> Result<(), String> {
    if fixture.capabilities.supports_economy && fixture.stage2_economy_action.is_none() {
        return Err("supports_economy is true but stage2_economy_action is None".to_owned());
    }
    if fixture.capabilities.supports_campaign && fixture.stage2_campaign_action.is_none() {
        return Err("supports_campaign is true but stage2_campaign_action is None".to_owned());
    }
    if fixture.capabilities.supports_naval_air && fixture.live_naval_air_action.is_none() {
        return Err("supports_naval_air is true but live_naval_air_action is None".to_owned());
    }
    Ok(())
}

/// Frozen Stage 2 turn-start view baselines compared across strategic actions.
struct Stage2FrozenBaseline {
    active_side_id: SideId,
    viewport: HexRect,
    frozen_active: FowView,
    frozen_fow: FowView,
    frozen_slice_json: String,
}

/// Synthesizes a deterministic economy-domain probe action for disabled-domain verification.
fn synthesize_economy_probe() -> TurnAction {
    TurnAction::Economy {
        action: EconomyAction::DevelopMine {
            hex: HexCoord::new(0, 0),
        },
    }
}

/// Synthesizes a deterministic campaign-domain probe action for disabled-domain verification.
fn synthesize_campaign_probe(active_power: &MajorPowerId) -> TurnAction {
    TurnAction::Campaign {
        action: CampaignAction::DeclareWar {
            target: NationId::Major {
                id: active_power.clone(),
            },
        },
    }
}

/// Synthesizes a deterministic naval/air-domain probe action for disabled-domain and Stage 2 checks.
fn synthesize_naval_air_probe() -> Result<TurnAction, String> {
    let probe_task_force_id = TaskForceId::new("conformance_probe_tf")
        .map_err(|error| format!("failed to synthesize naval/air probe TaskForceId: {error}"))?;
    Ok(TurnAction::NavalAir {
        action: NavalAirAction::MoveTaskForce {
            task_force_id: probe_task_force_id,
            path: vec![HexCoord::new(0, 0)],
        },
    })
}

/// Asserts that `active_fow_view`, `fow_view`, and `render_slice` remain byte-identical to their
/// frozen Stage 2 turn-start snapshots.
fn assert_stage2_frozen_views<E: SimulationEngine>(
    engine: &E,
    baseline: &Stage2FrozenBaseline,
    step_label: &str,
) -> Result<(), String> {
    let current_active = engine
        .active_fow_view()
        .map_err(|error| format!("{step_label}: active_fow_view failed: {error}"))?;
    if current_active != &baseline.frozen_active {
        return Err(format!(
            "{step_label}: active_fow_view mutated during Stage 2 freeze"
        ));
    }
    let current_fow = engine
        .fow_view(&baseline.active_side_id)
        .map_err(|error| format!("{step_label}: fow_view failed: {error}"))?;
    if current_fow != baseline.frozen_fow {
        return Err(format!(
            "{step_label}: fow_view mutated during Stage 2 freeze"
        ));
    }
    let current_slice = engine
        .render_slice(&baseline.active_side_id, baseline.viewport)
        .map_err(|error| format!("{step_label}: render_slice failed: {error}"))?;
    let current_slice_json = serde_json::to_string(&current_slice)
        .map_err(|error| format!("{step_label}: failed to serialize render_slice: {error}"))?;
    if current_slice_json != baseline.frozen_slice_json {
        return Err(format!(
            "{step_label}: render_slice mutated during Stage 2 freeze"
        ));
    }
    Ok(())
}

/// Asserts that `validate_action` and `apply_action` both reject `action` with `expected_code`.
fn assert_action_rejected<E: SimulationEngine>(
    engine: &mut E,
    action: &TurnAction,
    expected_code: ValidationErrorCode,
    label: &str,
) -> Result<(), String> {
    match engine.validate_action(action) {
        Err(error) if error.code() == expected_code => {}
        Err(error) => {
            return Err(format!(
                "{label}: validate_action returned {:?}, expected {:?}",
                error.code(),
                expected_code
            ));
        }
        Ok(()) => {
            return Err(format!(
                "{label}: validate_action unexpectedly accepted action"
            ));
        }
    }
    match engine.apply_action(action) {
        Err(ApplyActionError::Validation(error)) if error.code() == expected_code => Ok(()),
        Err(other) => Err(format!(
            "{label}: apply_action returned {other:?}, expected Validation({expected_code:?})"
        )),
        Ok(_) => Err(format!(
            "{label}: apply_action unexpectedly accepted action"
        )),
    }
}

/// Applies one Stage 2 action, asserting `visibility_expanded == false` and frozen Stage 2 views.
fn apply_stage2_action_and_verify_freeze<E: SimulationEngine>(
    engine: &mut E,
    action: &TurnAction,
    baseline: &Stage2FrozenBaseline,
    step_label: &str,
) -> Result<(), String> {
    let action_result = engine
        .apply_action(action)
        .map_err(|error| format!("{step_label}: apply_action failed: {error}"))?;
    if action_result.visibility_expanded {
        return Err(format!(
            "{step_label}: Stage 2 action must return visibility_expanded == false"
        ));
    }
    assert_stage2_frozen_views(engine, baseline, step_label)
}

/// Verifies `TurnStart` initial stage, pre-victory observer gating, Stage 2 view gating, and
/// zero-mutation read-only `validate_action`.
fn verify_turn_start_phase<E: SimulationEngine>(
    engine: &E,
    fixture: &ConformanceFixture,
) -> Result<(), String> {
    if engine.stage() != TurnExecutionStage::TurnStart {
        return Err("engine must start in TurnExecutionStage::TurnStart".to_owned());
    }
    if engine.victor().is_none() {
        match engine.observer_view() {
            Err(error) if error.code == FowErrorCode::ObserverNotAllowed => {}
            other => {
                return Err(format!(
                    "observer_view must fail with ObserverNotAllowed before victory, got {other:?}"
                ));
            }
        }
        match engine.observer_render_slice(fixture.viewport) {
            Err(error) if error.code == FowErrorCode::ObserverNotAllowed => {}
            other => {
                return Err(format!(
                    "observer_render_slice must fail with ObserverNotAllowed before victory, got {other:?}"
                ));
            }
        }
        match engine.stage2_validation_view() {
            Err(error) if error.code == FowErrorCode::StageViolation => {}
            other => {
                return Err(format!(
                    "stage2_validation_view must fail with StageViolation in TurnStart, got {other:?}"
                ));
            }
        }
    }

    let initial_hash = engine.state_hash();
    engine
        .validate_action(&fixture.live_move_action)
        .map_err(|error| format!("TurnStart validate_action(live_move_action) failed: {error}"))?;
    if engine.state_hash() != initial_hash || engine.stage() != TurnExecutionStage::TurnStart {
        return Err("validate_action mutated world state or turn stage".to_owned());
    }
    Ok(())
}

/// Captures frozen Stage 2 baseline views immediately after entering `Stage2Strategic`.
fn capture_stage2_baseline<E: SimulationEngine>(
    engine: &E,
    viewport: HexRect,
) -> Result<Stage2FrozenBaseline, String> {
    let active_side_id = engine.active_side_id().clone();
    let frozen_active = engine
        .active_fow_view()
        .map_err(|error| format!("Stage 2 active_fow_view failed: {error}"))?
        .clone();
    let frozen_fow = engine
        .fow_view(&active_side_id)
        .map_err(|error| format!("Stage 2 fow_view failed: {error}"))?;
    if frozen_active != frozen_fow {
        return Err("Stage 2 active_fow_view and fow_view(active_side) diverged".to_owned());
    }
    let frozen_slice = engine
        .render_slice(&active_side_id, viewport)
        .map_err(|error| format!("Stage 2 render_slice failed: {error}"))?;
    let frozen_slice_json = serde_json::to_string(&frozen_slice)
        .map_err(|error| format!("failed to serialize frozen Stage 2 render_slice: {error}"))?;
    Ok(Stage2FrozenBaseline {
        active_side_id,
        viewport,
        frozen_active,
        frozen_fow,
        frozen_slice_json,
    })
}

/// Verifies one capability-gated Stage 2 domain, executing its fixture action when supported or
/// asserting `DomainNotSupported` using the fixture action or a synthesized probe when disabled.
fn verify_stage2_domain_capability<E: SimulationEngine>(
    engine: &mut E,
    supported: bool,
    fixture_action: Option<&TurnAction>,
    synthesize_probe: impl FnOnce() -> TurnAction,
    baseline: &Stage2FrozenBaseline,
    domain_label: &str,
) -> Result<(), String> {
    if supported {
        if let Some(action) = fixture_action {
            apply_stage2_action_and_verify_freeze(
                engine,
                action,
                baseline,
                &format!("after Stage 2 {domain_label}"),
            )?;
        }
    } else {
        let probe_action = fixture_action.cloned().unwrap_or_else(synthesize_probe);
        assert_action_rejected(
            engine,
            &probe_action,
            ValidationErrorCode::DomainNotSupported,
            &format!("disabled {domain_label} domain"),
        )?;
    }
    Ok(())
}

/// Verifies `Stage2Strategic` map freezing, live-action `WrongTurnPhase` gating, `end_turn` gating,
/// and capability-gated economy/campaign execution or `DomainNotSupported` enforcement.
fn verify_stage2_freeze_phase<E: SimulationEngine>(
    engine: &mut E,
    fixture: &ConformanceFixture,
) -> Result<(), String> {
    engine
        .begin_stage2()
        .map_err(|error| format!("begin_stage2 failed: {error}"))?;
    if engine.stage() != TurnExecutionStage::Stage2Strategic {
        return Err("begin_stage2 must transition stage to Stage2Strategic".to_owned());
    }
    let _ = engine
        .stage2_validation_view()
        .map_err(|error| format!("stage2_validation_view failed during Stage 2: {error}"))?;
    let baseline = capture_stage2_baseline(engine, fixture.viewport)?;

    assert_action_rejected(
        engine,
        &fixture.live_move_action,
        ValidationErrorCode::WrongTurnPhase,
        "Stage 2 live_move_action",
    )?;
    let naval_air_probe = match &fixture.live_naval_air_action {
        Some(action) => action.clone(),
        None => synthesize_naval_air_probe()?,
    };
    assert_action_rejected(
        engine,
        &naval_air_probe,
        ValidationErrorCode::WrongTurnPhase,
        "Stage 2 live_naval_air_action",
    )?;
    match engine.end_turn() {
        Err(error) if error.code == FowErrorCode::StageViolation => {}
        other => {
            return Err(format!(
                "end_turn must fail with StageViolation during Stage 2, got {other:?}"
            ));
        }
    }

    apply_stage2_action_and_verify_freeze(
        engine,
        &fixture.stage2_reassign_action,
        &baseline,
        "after Stage 2 reassign",
    )?;
    verify_stage2_domain_capability(
        engine,
        fixture.capabilities.supports_economy,
        fixture.stage2_economy_action.as_ref(),
        synthesize_economy_probe,
        &baseline,
        "economy",
    )?;
    let active_power = engine.active_power().clone();
    verify_stage2_domain_capability(
        engine,
        fixture.capabilities.supports_campaign,
        fixture.stage2_campaign_action.as_ref(),
        || synthesize_campaign_probe(&active_power),
        &baseline,
        "campaign",
    )
}

/// Verifies `finish_stage2`, live ground and capability-gated naval/air execution, and `end_turn`
/// cursor and stage reset.
fn verify_live_execution_and_end_turn<E: SimulationEngine>(
    engine: &mut E,
    fixture: &ConformanceFixture,
) -> Result<(), String> {
    let post_stage2_view = engine
        .finish_stage2()
        .map_err(|error| format!("finish_stage2 failed: {error}"))?;
    if engine.stage() != TurnExecutionStage::LiveExecution {
        return Err("finish_stage2 must transition stage to LiveExecution".to_owned());
    }
    let active_after_stage2 = engine
        .active_fow_view()
        .map_err(|error| format!("post-Stage-2 active_fow_view failed: {error}"))?;
    if active_after_stage2 != &post_stage2_view {
        return Err("post-Stage-2 active_fow_view diverged from finish_stage2 result".to_owned());
    }
    match engine.begin_stage2() {
        Err(error) if error.code == FowErrorCode::StageViolation => {}
        other => {
            return Err(format!(
                "begin_stage2 must fail with StageViolation in LiveExecution, got {other:?}"
            ));
        }
    }

    let _ = engine
        .apply_action(&fixture.live_move_action)
        .map_err(|error| format!("LiveExecution live_move_action failed: {error}"))?;
    if fixture.capabilities.supports_naval_air {
        if let Some(naval_air_action) = &fixture.live_naval_air_action {
            let _ = engine
                .apply_action(naval_air_action)
                .map_err(|error| format!("LiveExecution live_naval_air_action failed: {error}"))?;
        }
    } else {
        let naval_air_probe = match &fixture.live_naval_air_action {
            Some(action) => action.clone(),
            None => synthesize_naval_air_probe()?,
        };
        assert_action_rejected(
            engine,
            &naval_air_probe,
            ValidationErrorCode::DomainNotSupported,
            "disabled naval/air domain",
        )?;
    }

    let end_turn_result = engine
        .end_turn()
        .map_err(|error| format!("end_turn failed: {error}"))?;
    if engine.stage() != TurnExecutionStage::TurnStart {
        return Err("end_turn must reset stage to TurnExecutionStage::TurnStart".to_owned());
    }
    if end_turn_result.next_turn != engine.turn()
        || end_turn_result.next_active_power != *engine.active_power()
    {
        return Err("end_turn result cursor diverged from post-end_turn engine cursor".to_owned());
    }
    Ok(())
}

/// Verifies direct `TurnStart -> LiveExecution` bypass without entering Stage 2.
fn verify_direct_live_bypass<E: SimulationEngine>(
    direct_engine: &mut E,
    fixture: &ConformanceFixture,
) -> Result<(), String> {
    if direct_engine.stage() != TurnExecutionStage::TurnStart {
        return Err("direct engine must start in TurnStart".to_owned());
    }
    let _ = direct_engine
        .apply_action(&fixture.live_move_action)
        .map_err(|error| format!("direct TurnStart live_move_action failed: {error}"))?;
    if direct_engine.stage() != TurnExecutionStage::LiveExecution {
        return Err("direct TurnStart action must transition to LiveExecution".to_owned());
    }
    match direct_engine.begin_stage2() {
        Err(error) if error.code == FowErrorCode::StageViolation => {}
        other => {
            return Err(format!(
                "begin_stage2 after direct live action must fail with StageViolation, got {other:?}"
            ));
        }
    }
    let _ = direct_engine
        .end_turn()
        .map_err(|error| format!("direct engine end_turn failed: {error}"))?;
    if direct_engine.stage() != TurnExecutionStage::TurnStart {
        return Err("direct engine end_turn must reset stage to TurnStart".to_owned());
    }
    Ok(())
}

/// Runs the shared capability-gated [`SimulationEngine`] conformance suite against an engine
/// constructed via `build_engine` over `fixture`.
///
/// # Errors
///
/// Returns `Err(String)` describing the first missing fixture action or conformance violation.
pub fn run_simulation_engine_conformance_suite<E, F>(
    build_engine: F,
    fixture: &ConformanceFixture,
) -> Result<(), String>
where
    E: SimulationEngine,
    F: Fn(&ConformanceFixture) -> E,
{
    verify_fixture_completeness(fixture)?;

    let mut engine = build_engine(fixture);
    verify_turn_start_phase(&engine, fixture)?;
    verify_stage2_freeze_phase(&mut engine, fixture)?;
    verify_live_execution_and_end_turn(&mut engine, fixture)?;

    let mut direct_engine = build_engine(fixture);
    verify_direct_live_bypass(&mut direct_engine, fixture)
}

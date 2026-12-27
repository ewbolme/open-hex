//! Feature-gated (`testkit`) [`ReferenceEngine`] and shared capability-gated
//! [`run_simulation_engine_conformance_suite`] for downstream engine verification (`RSK-070`,
//! `RSK-088`).

use std::collections::BTreeSet;
use std::sync::Arc;

use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirDirectiveKind,
    AirWingId, AirWingState, CampaignAction, CommandNodeId, CommandNodeKind, CommandableEntityRef,
    ConvoyMissionAssignment, ConvoyMissionKind, DiplomaticStatusView, DomainEvent, EconomyAction,
    GroundAction, GroundUnitState, HexCoord, HexId, HexRect, MajorPowerId, NationId,
    NavalAirAction, PlayableSide, PortShipState, ProductionQueueItem, RoleTopology, ShipId, SideId,
    StaticScenario, TurnAction, UnitId, WorldState, WorldStateHash, can_share_friendly_access,
    hex_distance,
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

/// Returns `true` iff `owner_nation` is controlled by `view.active_power()`.
fn is_controlled_by_active_power(view: &ValidationView<'_>, owner_nation: &NationId) -> bool {
    match owner_nation {
        NationId::Major { id } => id == view.active_power(),
        NationId::Minor { .. } => view
            .nation_diplomatic_status(owner_nation)
            .and_then(|status| status.controlling_major_power)
            .is_some_and(|controller| &controller == view.active_power()),
    }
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
        let mut cursor_coord = match unit.location {
            GroundUnitLocationView::LandHex { coord } => coord,
            GroundUnitLocationView::Embarked { .. } => {
                return Err(ValidationError::new(
                    ValidationErrorCode::RuleViolation,
                    "embarked ground unit cannot perform land movement",
                ));
            }
        };
        if path.is_empty() {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "ground movement path must not be empty",
            ));
        }
        if path.len() > usize::from(unit.movement_points_remaining) {
            return Err(ValidationError::new(
                ValidationErrorCode::InsufficientMovementPoints,
                "ground movement path exceeds remaining movement points",
            ));
        }
        for &step_coord in path {
            let step_hex = scenario.hex_id(step_coord).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "ground movement path step is out of bounds",
                )
            })?;
            if hex_distance(cursor_coord, step_coord) != 1 {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTarget,
                    "ground movement path steps must be adjacent",
                ));
            }
            let static_hex = scenario.static_hex(step_hex).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "ground movement path step is out of bounds",
                )
            })?;
            if !static_hex.terrain.is_land() {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTerrain,
                    "ground unit cannot enter non-land terrain",
                ));
            }
            if view.friendly_ground_unit_at(step_hex).is_some()
                || view.spotted_ground_unit_at(step_hex).is_some()
            {
                return Err(ValidationError::new(
                    ValidationErrorCode::TargetOccupied,
                    "ground movement destination hex is occupied",
                ));
            }
            cursor_coord = step_coord;
        }
        Ok(())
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
        let target_hex_id = scenario.hex_id(target_hex).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "FieldHq target hex is out of bounds",
            )
        })?;
        let static_hex = scenario.static_hex(target_hex_id).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "FieldHq target hex is out of bounds",
            )
        })?;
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
                let target_hex_id = scenario.hex_id(*target_hex).map_err(|_| {
                    ValidationError::new(
                        ValidationErrorCode::OutOfBounds,
                        "production target_hex is out of bounds",
                    )
                })?;
                let static_hex = scenario.static_hex(target_hex_id).map_err(|_| {
                    ValidationError::new(
                        ValidationErrorCode::OutOfBounds,
                        "production target_hex is out of bounds",
                    )
                })?;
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
        let port_hex_id = scenario.hex_id(port_hex).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "assembly port_hex is out of bounds",
            )
        })?;
        let sea_hex_id = scenario.hex_id(sea_hex).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "assembly sea_hex is out of bounds",
            )
        })?;
        if hex_distance(port_hex, sea_hex) != 1 {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "assembly sea_hex must be adjacent to port_hex",
            ));
        }
        let port_static = scenario.static_hex(port_hex_id).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "assembly port_hex is out of bounds",
            )
        })?;
        let sea_static = scenario.static_hex(sea_hex_id).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "assembly sea_hex is out of bounds",
            )
        })?;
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
        task_force_id: &sim_core::TaskForceId,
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
        let port_hex_id = scenario.hex_id(port_hex).map_err(|_| {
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
        let port_static = scenario.static_hex(port_hex_id).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "disband port_hex is out of bounds",
            )
        })?;
        if !port_static.terrain.is_land() || port_static.port_level == 0 {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTerrain,
                "disband destination must be a land port hex",
            ));
        }
        let port_owner = view.hex_owner(port_hex_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "disband port hex must be owned",
            )
        })?;
        let has_access =
            can_share_friendly_access(view, view.active_power(), port_owner).unwrap_or(false);
        if !has_access {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "active power lacks friendly access to disband port",
            ));
        }
        Ok(())
    }

    /// Validates `MoveTaskForce` ownership, readiness, sea terrain, adjacency, and MP.
    fn validate_move_task_force(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        task_force_id: &sim_core::TaskForceId,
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
        if path.is_empty() {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "task force movement path must not be empty",
            ));
        }
        if path.len() > usize::from(task_force.movement_points_remaining) {
            return Err(ValidationError::new(
                ValidationErrorCode::InsufficientMovementPoints,
                "task force movement path exceeds remaining movement points",
            ));
        }
        let mut cursor = task_force.sea_hex;
        for &step_coord in path {
            let step_hex = scenario.hex_id(step_coord).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "task force path step is out of bounds",
                )
            })?;
            if hex_distance(cursor, step_coord) != 1 {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTarget,
                    "task force movement steps must be adjacent",
                ));
            }
            let static_hex = scenario.static_hex(step_hex).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "task force path step is out of bounds",
                )
            })?;
            if !static_hex.terrain.is_sea() {
                return Err(ValidationError::new(
                    ValidationErrorCode::InvalidTerrain,
                    "task force cannot enter non-sea terrain",
                ));
            }
            cursor = step_coord;
        }
        Ok(())
    }

    /// Validates `SetConvoyMission` ownership, route existence, and sea-zone coverage.
    fn validate_convoy_mission(
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        task_force_id: &sim_core::TaskForceId,
        route_id: &sim_core::ConvoyRouteId,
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
            let sea_hex_id = scenario.hex_id(task_force.sea_hex).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "task force sea hex is out of bounds",
                )
            })?;
            let static_hex = scenario.static_hex(sea_hex_id).map_err(|_| {
                ValidationError::new(
                    ValidationErrorCode::OutOfBounds,
                    "task force sea hex is out of bounds",
                )
            })?;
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
        let dest_hex_id = scenario.hex_id(target_airfield_hex).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "target airfield hex is out of bounds",
            )
        })?;
        let dest_static = scenario.static_hex(dest_hex_id).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "target airfield hex is out of bounds",
            )
        })?;
        if !dest_static.terrain.is_land() || dest_static.airfield_level == 0 {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTerrain,
                "rebase destination must be a land airfield hex",
            ));
        }
        let dest_owner = view.hex_owner(dest_hex_id).ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "rebase destination airfield must be owned",
            )
        })?;
        let has_access =
            can_share_friendly_access(view, view.active_power(), dest_owner).unwrap_or(false);
        if !has_access {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "active power lacks friendly access to destination airfield",
            ));
        }
        Ok(())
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
    unit_type_id: &sim_core::UnitTypeId,
) -> Result<i64, FowError> {
    let unit_types = scenario.unit_types();
    if let Some(unit_def) = unit_types.ground.get(unit_type_id) {
        return Ok(unit_def.ic_cost);
    }
    if let Some(unit_def) = unit_types.naval.get(unit_type_id) {
        return Ok(unit_def.ic_cost);
    }
    if let Some(unit_def) = unit_types.air.get(unit_type_id) {
        return Ok(unit_def.ic_cost);
    }
    Err(FowError::new(
        FowErrorCode::SimCoreError,
        "unknown unit type identifier for production queue",
    ))
}

/// Executes a validated reference [`TurnAction`] against `world`.
fn execute_reference_action(
    world: &mut WorldState,
    action: &TurnAction,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<crate::dto::RawCombatReport>), FowError> {
    let mut events = Vec::new();
    match action {
        TurnAction::Ground {
            action: ground_action,
        } => match ground_action {
            GroundAction::MoveUnit { unit_id, path } => {
                let final_coord = *path.last().ok_or_else(|| {
                    FowError::new(FowErrorCode::SimCoreError, "empty movement path")
                })?;
                let dest_hex = world.hex_id(final_coord).map_err(map_sim_core_error)?;
                let current_mp = world
                    .entities()
                    .ground_units
                    .get(unit_id)
                    .map(|unit| unit.movement_points_remaining)
                    .ok_or_else(|| {
                        FowError::new(FowErrorCode::SimCoreError, "ground unit missing")
                    })?;
                let cost = u8::try_from(path.len()).unwrap_or(u8::MAX);
                let remaining_mp = current_mp.saturating_sub(cost);
                world
                    .move_ground_unit(unit_id, dest_hex, remaining_mp, true)
                    .map_err(map_sim_core_error)?;
            }
            GroundAction::MoveFieldHq {
                command_node_id,
                target_hex,
            } => {
                let target_hex_id = world.hex_id(*target_hex).map_err(map_sim_core_error)?;
                world
                    .move_field_hq(command_node_id, target_hex_id)
                    .map_err(map_sim_core_error)?;
            }
            GroundAction::ReassignCommand {
                target,
                new_command_node_id,
            } => {
                world
                    .reassign_command(target.clone(), new_command_node_id.clone())
                    .map_err(map_sim_core_error)?;
            }
            _ => {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "unsupported ground action in ReferenceEngine",
                ));
            }
        },
        TurnAction::Economy {
            action: economy_action,
        } => match economy_action {
            EconomyAction::InvestResearch {
                tech_track_id,
                ic_spend,
            } => {
                let active_power = world.active_power().clone();
                let mut economy = world
                    .economy()
                    .stockpiles
                    .get(&active_power)
                    .cloned()
                    .ok_or_else(|| {
                        FowError::new(FowErrorCode::UnknownPower, "active power stockpile missing")
                    })?;
                let spend = ic_spend.get();
                economy.available_ic =
                    economy.available_ic.checked_sub(spend).ok_or_else(|| {
                        FowError::new(FowErrorCode::IntegerOverflow, "available_ic underflow")
                    })?;
                let current_progress = world
                    .economy()
                    .tech_progress_ic
                    .get(&active_power)
                    .and_then(|tracks| tracks.get(tech_track_id).copied())
                    .unwrap_or(0);
                let next_progress = current_progress.checked_add(spend).ok_or_else(|| {
                    FowError::new(FowErrorCode::IntegerOverflow, "tech_progress_ic overflow")
                })?;
                world
                    .set_power_economy(&active_power, economy)
                    .map_err(map_sim_core_error)?;
                world
                    .set_tech_progress_ic(&active_power, tech_track_id, next_progress)
                    .map_err(map_sim_core_error)?;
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
                    .map_err(map_sim_core_error)?;
            }
            _ => {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "unsupported economy action in ReferenceEngine",
                ));
            }
        },
        TurnAction::Campaign {
            action: campaign_action,
        } => match campaign_action {
            CampaignAction::DeclareWar { target } => {
                let active_power = world.active_power().clone();
                let actor_nation = NationId::Major {
                    id: active_power.clone(),
                };
                if let Some(actor_status) = world.nation_diplomatic_status(&actor_nation)
                    && !actor_status.belligerent
                {
                    world
                        .set_nation_belligerent_true(&actor_nation)
                        .map_err(map_sim_core_error)?;
                    events.push(AnnotatedDomainEvent {
                        event: DomainEvent::WarEntered {
                            nation: actor_nation,
                            side_id: actor_status.side_id,
                        },
                        attribution: EventAttribution {
                            former_facility_owner_side: None,
                            moving_entity_side: None,
                            contacted_entity_side: None,
                        },
                    });
                }
                if let Some(target_status) = world.nation_diplomatic_status(target)
                    && !target_status.belligerent
                {
                    world
                        .set_nation_belligerent_true(target)
                        .map_err(map_sim_core_error)?;
                    events.push(AnnotatedDomainEvent {
                        event: DomainEvent::WarEntered {
                            nation: target.clone(),
                            side_id: target_status.side_id,
                        },
                        attribution: EventAttribution {
                            former_facility_owner_side: None,
                            moving_entity_side: None,
                            contacted_entity_side: None,
                        },
                    });
                }
            }
            _ => {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "unsupported campaign action in ReferenceEngine",
                ));
            }
        },
        TurnAction::NavalAir {
            action: naval_air_action,
        } => match naval_air_action {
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
                    .map_err(map_sim_core_error)?;
            }
            NavalAirAction::DisbandTaskForce {
                task_force_id,
                port_hex,
            } => {
                let port_hex_id = world.hex_id(*port_hex).map_err(map_sim_core_error)?;
                world
                    .disband_task_force(task_force_id, port_hex_id)
                    .map_err(map_sim_core_error)?;
            }
            NavalAirAction::MoveTaskForce {
                task_force_id,
                path,
            } => {
                let final_coord = *path.last().ok_or_else(|| {
                    FowError::new(FowErrorCode::SimCoreError, "empty task force path")
                })?;
                let dest_hex = world.hex_id(final_coord).map_err(map_sim_core_error)?;
                let current_mp = world
                    .entities()
                    .task_forces
                    .get(task_force_id)
                    .map(|task_force| task_force.movement_points_remaining)
                    .ok_or_else(|| {
                        FowError::new(FowErrorCode::SimCoreError, "task force missing")
                    })?;
                let cost = u8::try_from(path.len()).unwrap_or(u8::MAX);
                let remaining_mp = current_mp.saturating_sub(cost);
                world
                    .move_task_force(task_force_id, dest_hex, remaining_mp, true)
                    .map_err(map_sim_core_error)?;
            }
            NavalAirAction::SetConvoyMission {
                task_force_id,
                route_id,
                mission,
            } => {
                let assignment = match mission {
                    ConvoyMissionKind::Raid => Some(ConvoyMissionAssignment {
                        route_id: route_id.clone(),
                        mission: ActiveConvoyMissionKind::Raid,
                    }),
                    ConvoyMissionKind::Escort => Some(ConvoyMissionAssignment {
                        route_id: route_id.clone(),
                        mission: ActiveConvoyMissionKind::Escort,
                    }),
                    ConvoyMissionKind::Clear => None,
                };
                world
                    .set_task_force_convoy_mission(task_force_id, assignment)
                    .map_err(map_sim_core_error)?;
            }
            NavalAirAction::RebaseAirWing {
                air_wing_id,
                target_airfield_hex,
            } => {
                let dest_hex = world
                    .hex_id(*target_airfield_hex)
                    .map_err(map_sim_core_error)?;
                world
                    .rebase_air_wing(air_wing_id, dest_hex, true)
                    .map_err(map_sim_core_error)?;
            }
            NavalAirAction::SetAirDirective {
                air_wing_id,
                directive,
                target_hex,
                radius_hexes,
            } => {
                let target_hex_id = world.hex_id(*target_hex).map_err(map_sim_core_error)?;
                let active_directive = match directive {
                    AirDirectiveKind::AirSuperiority => Some(ActiveAirDirective {
                        directive: ActiveAirDirectiveKind::AirSuperiority,
                        target_hex: target_hex_id,
                        radius_hexes: *radius_hexes,
                    }),
                    AirDirectiveKind::CloseAirSupport => Some(ActiveAirDirective {
                        directive: ActiveAirDirectiveKind::CloseAirSupport,
                        target_hex: target_hex_id,
                        radius_hexes: *radius_hexes,
                    }),
                    AirDirectiveKind::Interdiction => Some(ActiveAirDirective {
                        directive: ActiveAirDirectiveKind::Interdiction,
                        target_hex: target_hex_id,
                        radius_hexes: *radius_hexes,
                    }),
                    AirDirectiveKind::StrategicBombing => Some(ActiveAirDirective {
                        directive: ActiveAirDirectiveKind::StrategicBombing,
                        target_hex: target_hex_id,
                        radius_hexes: *radius_hexes,
                    }),
                    AirDirectiveKind::ReconNavalPatrol => Some(ActiveAirDirective {
                        directive: ActiveAirDirectiveKind::ReconNavalPatrol,
                        target_hex: target_hex_id,
                        radius_hexes: *radius_hexes,
                    }),
                    AirDirectiveKind::StandDown => None,
                };
                world
                    .set_air_wing_directive(air_wing_id, active_directive, true)
                    .map_err(map_sim_core_error)?;
            }
            _ => {
                return Err(FowError::new(
                    FowErrorCode::SimCoreError,
                    "unsupported naval/air action in ReferenceEngine",
                ));
            }
        },
    }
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
    /// Returns [`FowError`] on stage/match guard violations or `sim_core` spawn failures.
    pub fn spawn_ground_unit(&mut self, unit: GroundUnitState) -> Result<UnitId, FowError> {
        self.session.mutate_world(|world| {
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
    /// Returns [`FowError`] on stage/match guard violations or `sim_core` port-ship failures.
    pub fn add_port_ship(&mut self, ship: PortShipState) -> Result<ShipId, FowError> {
        self.session.mutate_world(|world| {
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
    /// Returns [`FowError`] on stage/match guard violations or `sim_core` air-wing failures.
    pub fn add_air_wing(&mut self, air_wing: AirWingState) -> Result<AirWingId, FowError> {
        self.session.mutate_world(|world| {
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

/// Asserts that `active_fow_view`, `fow_view`, and `render_slice` remain byte-identical to their
/// frozen Stage 2 turn-start snapshots.
fn assert_stage2_frozen_views<E: SimulationEngine>(
    engine: &E,
    active_side_id: &SideId,
    viewport: HexRect,
    frozen_active: &FowView,
    frozen_fow: &FowView,
    frozen_slice_json: &str,
    step_label: &str,
) -> Result<(), String> {
    let current_active = engine
        .active_fow_view()
        .map_err(|error| format!("{step_label}: active_fow_view failed: {error}"))?;
    if current_active != frozen_active {
        return Err(format!(
            "{step_label}: active_fow_view mutated during Stage 2 freeze"
        ));
    }
    let current_fow = engine
        .fow_view(active_side_id)
        .map_err(|error| format!("{step_label}: fow_view failed: {error}"))?;
    if &current_fow != frozen_fow {
        return Err(format!(
            "{step_label}: fow_view mutated during Stage 2 freeze"
        ));
    }
    let current_slice = engine
        .render_slice(active_side_id, viewport)
        .map_err(|error| format!("{step_label}: render_slice failed: {error}"))?;
    let current_slice_json = serde_json::to_string(&current_slice)
        .map_err(|error| format!("{step_label}: failed to serialize render_slice: {error}"))?;
    if current_slice_json != frozen_slice_json {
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

    // Sub-check A: Full TurnStart -> Stage2Strategic -> LiveExecution -> end_turn lifecycle.
    let mut engine = build_engine(fixture);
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

    // Zero-mutation read-only validate_action check in TurnStart.
    let initial_hash = engine.state_hash();
    engine
        .validate_action(&fixture.live_move_action)
        .map_err(|error| format!("TurnStart validate_action(live_move_action) failed: {error}"))?;
    if engine.state_hash() != initial_hash || engine.stage() != TurnExecutionStage::TurnStart {
        return Err("validate_action mutated world state or turn stage".to_owned());
    }

    // Enter Stage 2 and capture frozen baselines.
    engine
        .begin_stage2()
        .map_err(|error| format!("begin_stage2 failed: {error}"))?;
    if engine.stage() != TurnExecutionStage::Stage2Strategic {
        return Err("begin_stage2 must transition stage to Stage2Strategic".to_owned());
    }
    let _ = engine
        .stage2_validation_view()
        .map_err(|error| format!("stage2_validation_view failed during Stage 2: {error}"))?;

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
        .render_slice(&active_side_id, fixture.viewport)
        .map_err(|error| format!("Stage 2 render_slice failed: {error}"))?;
    let frozen_slice_json = serde_json::to_string(&frozen_slice)
        .map_err(|error| format!("failed to serialize frozen Stage 2 render_slice: {error}"))?;

    // Reject live actions with WrongTurnPhase during Stage 2.
    assert_action_rejected(
        &mut engine,
        &fixture.live_move_action,
        ValidationErrorCode::WrongTurnPhase,
        "Stage 2 live_move_action",
    )?;
    if let Some(naval_air_action) = &fixture.live_naval_air_action {
        assert_action_rejected(
            &mut engine,
            naval_air_action,
            ValidationErrorCode::WrongTurnPhase,
            "Stage 2 live_naval_air_action",
        )?;
    }

    // Reject end_turn during Stage 2.
    match engine.end_turn() {
        Err(error) if error.code == FowErrorCode::StageViolation => {}
        other => {
            return Err(format!(
                "end_turn must fail with StageViolation during Stage 2, got {other:?}"
            ));
        }
    }

    // Execute universal Stage 2 ReassignCommand and verify Stage 2 freeze.
    let reassign_result = engine
        .apply_action(&fixture.stage2_reassign_action)
        .map_err(|error| format!("Stage 2 reassign action failed: {error}"))?;
    if reassign_result.visibility_expanded {
        return Err("Stage 2 reassign action must return visibility_expanded == false".to_owned());
    }
    assert_stage2_frozen_views(
        &engine,
        &active_side_id,
        fixture.viewport,
        &frozen_active,
        &frozen_fow,
        &frozen_slice_json,
        "after Stage 2 reassign",
    )?;

    // Capability-gated Economy check in Stage 2.
    if fixture.capabilities.supports_economy {
        if let Some(economy_action) = &fixture.stage2_economy_action {
            let economy_result = engine
                .apply_action(economy_action)
                .map_err(|error| format!("Stage 2 economy action failed: {error}"))?;
            if economy_result.visibility_expanded {
                return Err(
                    "Stage 2 economy action must return visibility_expanded == false".to_owned(),
                );
            }
            assert_stage2_frozen_views(
                &engine,
                &active_side_id,
                fixture.viewport,
                &frozen_active,
                &frozen_fow,
                &frozen_slice_json,
                "after Stage 2 economy",
            )?;
        }
    } else if let Some(economy_action) = &fixture.stage2_economy_action {
        assert_action_rejected(
            &mut engine,
            economy_action,
            ValidationErrorCode::DomainNotSupported,
            "disabled economy domain",
        )?;
    }

    // Capability-gated Campaign check in Stage 2.
    if fixture.capabilities.supports_campaign {
        if let Some(campaign_action) = &fixture.stage2_campaign_action {
            let campaign_result = engine
                .apply_action(campaign_action)
                .map_err(|error| format!("Stage 2 campaign action failed: {error}"))?;
            if campaign_result.visibility_expanded {
                return Err(
                    "Stage 2 campaign action must return visibility_expanded == false".to_owned(),
                );
            }
            assert_stage2_frozen_views(
                &engine,
                &active_side_id,
                fixture.viewport,
                &frozen_active,
                &frozen_fow,
                &frozen_slice_json,
                "after Stage 2 campaign",
            )?;
        }
    } else if let Some(campaign_action) = &fixture.stage2_campaign_action {
        assert_action_rejected(
            &mut engine,
            campaign_action,
            ValidationErrorCode::DomainNotSupported,
            "disabled campaign domain",
        )?;
    }

    // Finish Stage 2 -> LiveExecution.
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

    // Execute live Stage 3 ground action and capability-gated naval/air action.
    let _ = engine
        .apply_action(&fixture.live_move_action)
        .map_err(|error| format!("LiveExecution live_move_action failed: {error}"))?;
    if fixture.capabilities.supports_naval_air {
        if let Some(naval_air_action) = &fixture.live_naval_air_action {
            let _ = engine
                .apply_action(naval_air_action)
                .map_err(|error| format!("LiveExecution live_naval_air_action failed: {error}"))?;
        }
    } else if let Some(naval_air_action) = &fixture.live_naval_air_action {
        assert_action_rejected(
            &mut engine,
            naval_air_action,
            ValidationErrorCode::DomainNotSupported,
            "disabled naval/air domain",
        )?;
    }

    // Complete turn and assert reset to TurnStart.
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

    // Sub-check B: Direct TurnStart -> LiveExecution bypass without entering Stage 2.
    let mut direct_engine = build_engine(fixture);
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

//! Strictly read-only Fog-of-War-safe [`GroundActionValidator`] implementing
//! [`fog_of_war::DomainActionValidator`] over [`ValidationView`] and [`StaticScenario`] (`G-3`,
//! `INV-2`, `RSK-121`).

use std::collections::BTreeSet;

use fog_of_war::{
    DetailedGroundUnitView, DomainActionValidator, GroundUnitLocationView, ValidationError,
    ValidationErrorCode, ValidationView,
};
use sim_core::{
    CommandNodeId, CommandNodeKind, CommandableEntityRef, DiplomaticStatusView,
    EffectiveGroundStats, GroundAction, HexCoord, HexId, NationId, StaticScenario, TurnAction,
    UnitId, can_attack_or_raid, can_share_friendly_access, hex_distance,
};

use crate::movement::{attack_fuel_cost, move_fuel_cost, step_movement_cost_visible};
use crate::{FIELD_HQ_MOVE_RANGE_HEXES, MAX_ENTRENCHMENT};

/// Read-only Fog-of-War-safe ground action validator operating strictly over [`ValidationView`]
/// and [`StaticScenario`].
#[derive(Debug, Clone, Copy, Default)]
pub struct GroundActionValidator;

impl DomainActionValidator for GroundActionValidator {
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
                "GroundActionValidator supports only TurnAction::Ground actions",
            ));
        };

        match ground_action {
            GroundAction::MoveUnit { unit_id, path } => {
                validate_move_unit(view, scenario, unit_id, path)
            }
            GroundAction::AttackHex {
                attacker_id,
                target_hex,
            } => validate_attack_hex(view, scenario, attacker_id, *target_hex),
            GroundAction::EntrenchUnit { unit_id } => {
                validate_entrench_unit(view, scenario, unit_id)
            }
            GroundAction::MoveFieldHq {
                command_node_id,
                target_hex,
            } => validate_move_field_hq(view, scenario, command_node_id, *target_hex),
            GroundAction::ReassignCommand {
                target,
                new_command_node_id,
            } => validate_reassign_command(view, target, new_command_node_id),
        }
    }
}

/// Verified land-deployed acting ground unit bundled with its coordinate, hex ID, and stats.
struct ValidatedActorUnit {
    unit: DetailedGroundUnitView,
    start_coordinate: HexCoord,
    start_hex: HexId,
    stats: EffectiveGroundStats,
}

/// Verifies `owner_nation` is active and controlled by `view.active_power()`.
fn require_controlled_by_active_power(
    view: &ValidationView<'_>,
    owner_nation: &NationId,
) -> Result<(), ValidationError> {
    let status = view.nation_diplomatic_status(owner_nation).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "entity owning nation is absent from diplomatic view",
        )
    })?;
    if status.controlling_major_power.as_ref() != Some(view.active_power()) {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "entity is not controlled by the active major power",
        ));
    }
    if !status.spawned || status.capitulated {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "entity owning nation is inactive or has capitulated",
        ));
    }
    Ok(())
}

/// Returns `true` iff `nation` is spawned, non-capitulated, and has an active, non-capitulated
/// controlling major power in `view`.
fn has_active_controller(view: &ValidationView<'_>, nation: &NationId) -> bool {
    let Some(status) = view.nation_diplomatic_status(nation) else {
        return false;
    };
    if !status.spawned || status.capitulated {
        return false;
    }
    let Some(controller_id) = status.controlling_major_power else {
        return false;
    };
    view.major_power_view(&controller_id)
        .is_some_and(|controller| !controller.capitulated)
}

/// Validates common actor preconditions for `MoveUnit`, `AttackHex`, and `EntrenchUnit`.
fn validate_actor_land_unit(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    unit_id: &UnitId,
) -> Result<ValidatedActorUnit, ValidationError> {
    let unit = view.friendly_ground_unit(unit_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "ground unit does not exist in active side view",
        )
    })?;
    require_controlled_by_active_power(view, &unit.owner_nation)?;
    if unit.has_acted {
        return Err(ValidationError::new(
            ValidationErrorCode::AlreadyActed,
            "ground unit has already acted this turn",
        ));
    }
    let start_coordinate = match unit.location {
        GroundUnitLocationView::LandHex { coord } => coord,
        GroundUnitLocationView::Embarked { .. } => {
            return Err(ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "embarked ground unit cannot execute land ground actions",
            ));
        }
    };
    let start_hex = scenario.hex_id(start_coordinate).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "ground unit location lies outside map bounds",
        )
    })?;
    let stats = scenario
        .effective_ground_stats(&unit.unit_type_id, unit.refit_tier)
        .map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "ground unit type or refit tier is invalid",
            )
        })?;
    Ok(ValidatedActorUnit {
        unit,
        start_coordinate,
        start_hex,
        stats,
    })
}

/// Validates diplomatic territory access for one `MoveUnit` step hex.
fn validate_move_step_territory(
    view: &ValidationView<'_>,
    step_hex: HexId,
) -> Result<(), ValidationError> {
    let Some(owner_nation) = view.hex_owner(step_hex) else {
        return Ok(());
    };
    let active_power = view.active_power();
    let has_friendly_access =
        can_share_friendly_access(view, active_power, owner_nation).unwrap_or(false);
    let can_enter_hostile = can_attack_or_raid(view, active_power, owner_nation).unwrap_or(false);
    if has_friendly_access || can_enter_hostile {
        return Ok(());
    }

    let owner_is_inactive = view
        .nation_diplomatic_status(owner_nation)
        .is_none_or(|status| !status.spawned || status.capitulated);
    if owner_is_inactive {
        Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "cannot move into territory owned by an inactive or capitulated nation",
        ))
    } else {
        Err(ValidationError::new(
            ValidationErrorCode::BelligerentRequired,
            "moving into non-belligerent or neutral territory requires belligerent war status",
        ))
    }
}

/// Validates visible occupancy rules for `MoveUnit` or `MoveFieldHq` on `target_hex`.
fn validate_step_occupancy(
    view: &ValidationView<'_>,
    target_hex: HexId,
    allow_friendly_access_occupant: bool,
) -> Result<(), ValidationError> {
    let active_power = view.active_power();
    if let Some(friendly_occupant) = view.friendly_ground_unit_at(target_hex) {
        let shares_friendly_access =
            can_share_friendly_access(view, active_power, &friendly_occupant.owner_nation)
                .unwrap_or(false);
        if !shares_friendly_access {
            return Err(ValidationError::new(
                ValidationErrorCode::BelligerentRequired,
                "cannot share or transit a hex occupied by a non-belligerent same-side unit",
            ));
        }
        if !allow_friendly_access_occupant {
            return Err(ValidationError::new(
                ValidationErrorCode::TargetOccupied,
                "destination hex is already occupied by a friendly ground unit",
            ));
        }
    }
    if view.spotted_ground_unit_at(target_hex).is_some() {
        return Err(ValidationError::new(
            ValidationErrorCode::TargetOccupied,
            "target hex is occupied by a spotted non-friendly ground unit",
        ));
    }
    Ok(())
}

/// Validates `GroundAction::MoveUnit` strictly over `ValidationView` without leaking hidden state.
fn validate_move_unit(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    unit_id: &UnitId,
    path: &[HexCoord],
) -> Result<(), ValidationError> {
    let actor = validate_actor_land_unit(view, scenario, unit_id)?;
    if path.is_empty() {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "movement path must not be empty",
        ));
    }

    let mut visited_hexes = BTreeSet::from([actor.start_hex]);
    let mut previous_hex = actor.start_hex;
    let mut total_visible_mp: u16 = 0;

    for (step_index, &step_coordinate) in path.iter().enumerate() {
        let is_terminal = step_index + 1 == path.len();
        let step_hex = scenario.hex_id(step_coordinate).map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "movement path step lies outside map bounds",
            )
        })?;
        if !visited_hexes.insert(step_hex) {
            return Err(ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "movement path must not revisit the origin or repeat hexes",
            ));
        }

        let step_cost = step_movement_cost_visible(view, scenario, previous_hex, step_hex)?;
        total_visible_mp = total_visible_mp.saturating_add(u16::from(step_cost));

        validate_move_step_territory(view, step_hex)?;
        validate_step_occupancy(view, step_hex, !is_terminal)?;

        if !is_terminal {
            let in_spotted_zoc = view
                .is_hex_in_spotted_enemy_zoc(scenario, step_hex, view.active_power())
                .map_err(|_| {
                    ValidationError::new(
                        ValidationErrorCode::RuleViolation,
                        "failed to evaluate spotted enemy ZOC along movement path",
                    )
                })?;
            if in_spotted_zoc {
                return Err(ValidationError::new(
                    ValidationErrorCode::InsufficientMovementPoints,
                    "entering spotted enemy Zone of Control ends movement",
                ));
            }
        }

        previous_hex = step_hex;
    }

    if total_visible_mp > u16::from(actor.unit.movement_points_remaining) {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientMovementPoints,
            "cumulative visible movement cost exceeds remaining movement points",
        ));
    }

    let total_visible_mp_u8 = u8::try_from(total_visible_mp).unwrap_or(u8::MAX);
    let required_fuel = move_fuel_cost(
        actor.stats.fuel_use,
        total_visible_mp_u8,
        actor.stats.movement_points,
    );
    let available_fuel = view.fuel(view.active_power()).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "active power fuel stockpile is unavailable",
        )
    })?;
    if available_fuel < required_fuel {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient fuel stockpile for mechanized ground movement",
        ));
    }

    Ok(())
}

/// Validates `GroundAction::AttackHex` strictly over `ValidationView`.
fn validate_attack_hex(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    attacker_id: &UnitId,
    target_coordinate: HexCoord,
) -> Result<(), ValidationError> {
    let actor = validate_actor_land_unit(view, scenario, attacker_id)?;
    let target_hex = scenario.hex_id(target_coordinate).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "attack target hex lies outside map bounds",
        )
    })?;
    let target_static = scenario.static_hex(target_hex).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "attack target hex lies outside map bounds",
        )
    })?;
    if !target_static.terrain.is_land() {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTerrain,
            "ground attack target must be a land hex",
        ));
    }
    if hex_distance(actor.start_coordinate, target_coordinate) != 1 {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "ground attack target must be adjacent to the attacker",
        ));
    }

    let spotted_defender = view.spotted_ground_unit_at(target_hex).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "attack target hex does not contain a spotted non-friendly land unit",
        )
    })?;
    let can_attack = can_attack_or_raid(view, view.active_power(), &spotted_defender.owner_nation)
        .unwrap_or(false);
    if !can_attack {
        return Err(ValidationError::new(
            ValidationErrorCode::BelligerentRequired,
            "attacking this target requires pair-wise belligerent war status",
        ));
    }
    if !has_active_controller(view, &spotted_defender.owner_nation) {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "attack target lacks an active non-capitulated controlling major power",
        ));
    }

    let required_fuel = attack_fuel_cost(actor.stats.fuel_use);
    let available_fuel = view.fuel(view.active_power()).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "active power fuel stockpile is unavailable",
        )
    })?;
    if available_fuel < required_fuel {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientResources,
            "insufficient fuel stockpile for mechanized ground attack",
        ));
    }

    Ok(())
}

/// Validates `GroundAction::EntrenchUnit` strictly over `ValidationView`.
fn validate_entrench_unit(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    unit_id: &UnitId,
) -> Result<(), ValidationError> {
    let actor = validate_actor_land_unit(view, scenario, unit_id)?;
    if actor.unit.entrenchment >= MAX_ENTRENCHMENT {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "ground unit has already reached maximum entrenchment",
        ));
    }
    if actor.unit.movement_points_remaining == 0 {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientMovementPoints,
            "entrenching requires positive remaining movement points",
        ));
    }
    Ok(())
}

/// Validates `GroundAction::MoveFieldHq` territory ownership rules.
fn validate_field_hq_target_territory(
    view: &ValidationView<'_>,
    target_hex: HexId,
) -> Result<(), ValidationError> {
    let owner_nation = view.hex_owner(target_hex).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "Field HQ destination hex must be owned",
        )
    })?;
    let active_power = view.active_power();
    if can_share_friendly_access(view, active_power, owner_nation).unwrap_or(false) {
        return Ok(());
    }

    let owner_is_inactive = view
        .nation_diplomatic_status(owner_nation)
        .is_none_or(|status| !status.spawned || status.capitulated);
    let owner_is_hostile = can_attack_or_raid(view, active_power, owner_nation).unwrap_or(false);
    if owner_is_inactive || owner_is_hostile {
        Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "Field HQ cannot relocate onto capitulated, unspawned, or hostile territory",
        ))
    } else {
        Err(ValidationError::new(
            ValidationErrorCode::BelligerentRequired,
            "Field HQ destination requires friendly diplomatic access",
        ))
    }
}

/// Validates `GroundAction::MoveFieldHq` strictly over `ValidationView`.
fn validate_move_field_hq(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    command_node_id: &CommandNodeId,
    target_coordinate: HexCoord,
) -> Result<(), ValidationError> {
    let command_node = view.friendly_command_node(command_node_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "command node does not exist in active side view",
        )
    })?;
    if &command_node.major_power_id != view.active_power() {
        return Err(ValidationError::new(
            ValidationErrorCode::NotOwnedByActivePower,
            "command node is not owned by the active major power",
        ));
    }
    let CommandNodeKind::FieldHq {
        hex: current_coordinate,
    } = command_node.kind
    else {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidCommandNode,
            "MoveFieldHq targets only FieldHq command nodes",
        ));
    };

    let target_hex = scenario.hex_id(target_coordinate).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "Field HQ target hex lies outside map bounds",
        )
    })?;
    let target_static = scenario.static_hex(target_hex).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "Field HQ target hex lies outside map bounds",
        )
    })?;
    if !target_static.terrain.is_land() {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTerrain,
            "Field HQ target must be a land hex",
        ));
    }
    if target_coordinate == current_coordinate {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "Field HQ destination must differ from its current hex",
        ));
    }
    if hex_distance(current_coordinate, target_coordinate) > u32::from(FIELD_HQ_MOVE_RANGE_HEXES) {
        return Err(ValidationError::new(
            ValidationErrorCode::InsufficientMovementPoints,
            "Field HQ target exceeds maximum relocation range",
        ));
    }

    validate_field_hq_target_territory(view, target_hex)?;
    validate_step_occupancy(view, target_hex, true)?;

    let in_spotted_zoc = view
        .is_hex_in_spotted_enemy_zoc(scenario, target_hex, view.active_power())
        .map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "failed to evaluate spotted enemy ZOC at Field HQ target",
            )
        })?;
    if in_spotted_zoc {
        return Err(ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "Field HQ cannot relocate into spotted enemy Zone of Control",
        ));
    }

    Ok(())
}

/// Validates `GroundAction::ReassignCommand` strictly over `ValidationView`.
fn validate_reassign_command(
    view: &ValidationView<'_>,
    target: &CommandableEntityRef,
    new_command_node_id: &CommandNodeId,
) -> Result<(), ValidationError> {
    let target_owner = match target {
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
            "reassignment target entity does not exist in active side view",
        )
    })?;

    require_controlled_by_active_power(view, &target_owner)?;

    let destination_node = view
        .friendly_command_node(new_command_node_id)
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::InvalidCommandNode,
                "destination command node does not exist in active side view",
            )
        })?;
    if &destination_node.major_power_id != view.active_power() {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidCommandNode,
            "destination command node is not owned by the active major power",
        ));
    }
    if !matches!(
        destination_node.kind,
        CommandNodeKind::TheaterBranchCommand | CommandNodeKind::FieldHq { .. }
    ) {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidCommandNode,
            "destination command node must be a TheaterBranchCommand or FieldHq",
        ));
    }

    Ok(())
}

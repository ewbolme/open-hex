//! Turn-1 `WorldState` seeding (`from_static_scenario`), fail-closed `WorldDynamicState`
//! checkpoint validation (`from_checkpoint`), `RoleTopology` derivation, and `verify_cinv6`
//! structural auditing (`CINV-1`, `CINV-2`, `CINV-6`, `RSK-040`, `RSK-041`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use scenario_schema::{
    AirWingId, AttachmentId, CommandNodeId, CommandNodeKind, HexCoord, HexId, MajorPowerDef,
    MajorPowerId, MinorNationDef, NationId, PlayableSide, RoleArchetype, RoleBindingDef, RoleId,
    ShipId, SideDef, SideId, TaskForceId, TechTrackId, UnitId, UnitTypeId,
};

use crate::diplomacy::{
    DiplomacyWeatherState, MajorPowerState, MinorNationState, can_share_friendly_access,
};
use crate::dto::{CommandNodeSummary, PowerRoleTopology, RoleCommandNodeKind, RoleTopology};
use crate::error::{SimError, SimErrorCode};
use crate::math::VeterancyXp;
use crate::spatial::DynamicSpatialIndex;
use crate::state::WorldState;
use crate::static_scenario::StaticScenario;
use crate::types::{
    AirWingState, CombatSupportInput, CommandNodeState, EconomyState, EntityState,
    FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexDynamicState, PortShipState,
    PowerEconomyState, ProductionQueueItem, ShipRecord, TaskForceState, TurnMetaState,
    WorldDynamicState,
};
use crate::{BPS_SCALE, MAX_THEATERS_PER_POWER};

/// Resolves the [`PlayableSide`] (`Allies` or `Axis`) of `side_id`, if it is a playable side.
pub(crate) fn playable_side_for_id(
    static_scenario: &StaticScenario,
    side_id: &SideId,
) -> Option<PlayableSide> {
    match static_scenario.sides().get(side_id)? {
        SideDef::Playable { side } => Some(*side),
        SideDef::Neutral => None,
    }
}

/// Resolves the controlling [`MajorPowerId`] for `nation` from `diplomacy`, returning
/// `Err(UnknownEntity)` when `nation` does not exist.
pub(crate) fn resolve_controlling_major_power(
    diplomacy: &DiplomacyWeatherState,
    nation: &NationId,
) -> Result<Option<MajorPowerId>, SimError> {
    match nation {
        NationId::Major { id } => {
            if diplomacy.major_powers.contains_key(id) {
                Ok(Some(id.clone()))
            } else {
                Err(SimError::new(
                    SimErrorCode::UnknownEntity,
                    "referenced major power does not exist",
                ))
            }
        }
        NationId::Minor { id } => {
            let minor = diplomacy.minor_nations.get(id).ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "referenced minor nation does not exist",
                )
            })?;
            Ok(minor.controlling_major_power.clone())
        }
    }
}

/// Resolves the controlling [`MajorPowerId`] for an active entity's `owner_nation`, rejecting
/// unknown, unspawned, or unaligned minor nations.
pub(crate) fn resolve_active_entity_controller(
    diplomacy: &DiplomacyWeatherState,
    owner_nation: &NationId,
) -> Result<MajorPowerId, SimError> {
    match owner_nation {
        NationId::Major { id } => {
            if diplomacy.major_powers.contains_key(id) {
                Ok(id.clone())
            } else {
                Err(SimError::new(
                    SimErrorCode::UnknownEntity,
                    "owner major power does not exist",
                ))
            }
        }
        NationId::Minor { id } => {
            let minor = diplomacy.minor_nations.get(id).ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "owner minor nation does not exist",
                )
            })?;
            if !minor.spawned {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "unspawned minor nation cannot own active entities",
                ));
            }
            minor.controlling_major_power.clone().ok_or_else(|| {
                SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "unaligned minor nation cannot own active entities",
                )
            })
        }
    }
}

/// Validates that `command_node_id` exists, belongs to `expected_power`, and is an operational
/// node (`TheaterBranchCommand` or `FieldHq`, never `NationalHighCommand`).
pub(crate) fn validate_operational_command_node(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    command_node_id: &CommandNodeId,
    expected_power: &MajorPowerId,
) -> Result<(), SimError> {
    let command_node = command_nodes.get(command_node_id).ok_or_else(|| {
        SimError::new(
            SimErrorCode::UnknownEntity,
            "referenced command node does not exist",
        )
    })?;
    if &command_node.major_power_id != expected_power {
        return Err(SimError::new(
            SimErrorCode::CommandTreeViolation,
            "command node does not belong to the controlling major power",
        ));
    }
    if matches!(command_node.kind, CommandNodeKind::NationalHighCommand) {
        return Err(SimError::new(
            SimErrorCode::CommandTreeViolation,
            "active entities and queues cannot attach directly to NationalHighCommand",
        ));
    }
    Ok(())
}

/// Validates that `side_id` is either a declared playable side or an active (spawned, unaligned)
/// neutral minor's side.
pub(crate) fn validate_active_reveal_side(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    side_id: &SideId,
) -> Result<(), SimError> {
    let side_definition = static_scenario.sides().get(side_id).ok_or_else(|| {
        SimError::new(
            SimErrorCode::UnknownEntity,
            "side identifier does not exist",
        )
    })?;
    match side_definition {
        SideDef::Playable { .. } => Ok(()),
        SideDef::Neutral => {
            let active_owner_exists = diplomacy.minor_nations.values().any(|minor| {
                minor.spawned
                    && minor.controlling_major_power.is_none()
                    && &minor.side_id == side_id
            });
            if active_owner_exists {
                Ok(())
            } else {
                Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "neutral side is unspawned or has been vacated by minor alignment",
                ))
            }
        }
    }
}

/// Verifies that a combat-support entity owned by `owner_nation` belongs to `attacker_side`.
fn validate_combat_support_owner_side(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    owner_nation: &NationId,
    attacker_side: PlayableSide,
) -> Result<(), SimError> {
    let controller = resolve_active_entity_controller(diplomacy, owner_nation)?;
    let controller_power = diplomacy.major_powers.get(&controller).ok_or_else(|| {
        SimError::new(
            SimErrorCode::UnknownEntity,
            "supporting entity controller does not exist",
        )
    })?;
    if playable_side_for_id(static_scenario, &controller_power.side_id) != Some(attacker_side) {
        return Err(SimError::new(
            SimErrorCode::ImmutableSideViolation,
            "supporting entity does not belong to attacker_side",
        ));
    }
    Ok(())
}

/// Validates `CombatSupportInput` target land hex and supporting entity existence/side ownership.
pub(crate) fn validate_combat_support(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
    support: &CombatSupportInput,
) -> Result<(), SimError> {
    let target_hex = static_scenario.static_hex(support.target_hex)?;
    if !target_hex.terrain.is_land() {
        return Err(SimError::new(
            SimErrorCode::InvalidTerrain,
            "combat support target_hex must be a land hex",
        ));
    }

    for air_wing_id in &support.supporting_air_wings {
        let air_wing = entities.air_wings.get(air_wing_id).ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "supporting air wing does not exist",
            )
        })?;
        validate_combat_support_owner_side(
            static_scenario,
            diplomacy,
            &air_wing.owner_nation,
            support.attacker_side,
        )?;
    }

    for task_force_id in &support.supporting_task_forces {
        let task_force = entities.task_forces.get(task_force_id).ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "supporting task force does not exist",
            )
        })?;
        validate_combat_support_owner_side(
            static_scenario,
            diplomacy,
            &task_force.owner_nation,
            support.attacker_side,
        )?;
    }

    Ok(())
}

/// Validates a single [`ProductionQueueItem`] under enclosing `power_id`.
///
/// When `reject_capitulated_owner` is `true` (used by `set_production_queue`), rejects items whose
/// `owner_nation` has capitulated while permitting empty queues on capitulated powers (`RSK-133`).
pub(crate) fn validate_production_queue_item(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    power_id: &MajorPowerId,
    item: &ProductionQueueItem,
    reject_capitulated_owner: bool,
) -> Result<(), SimError> {
    let controller = resolve_active_entity_controller(diplomacy, &item.owner_nation)?;
    if &controller != power_id {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "production queue item owner_nation is not controlled by enclosing major power",
        ));
    }
    if reject_capitulated_owner {
        let owner_capitulated = match &item.owner_nation {
            NationId::Major { id } => diplomacy
                .major_powers
                .get(id)
                .is_some_and(|power| power.capitulated),
            NationId::Minor { id } => diplomacy
                .minor_nations
                .get(id)
                .is_some_and(|minor| minor.capitulated),
        };
        if owner_capitulated {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot queue production for a capitulated nation",
            ));
        }
    }

    validate_operational_command_node(command_nodes, &item.command_node_id, power_id)?;

    let target_static = static_scenario.static_hex(item.target_hex)?;
    if !target_static.terrain.is_land() {
        return Err(SimError::new(
            SimErrorCode::InvalidTerrain,
            "production queue target_hex must be a land hex",
        ));
    }
    if static_scenario
        .unit_types()
        .ground
        .contains_key(&item.unit_type_id)
    {
        // Any land hex is valid for ground production.
    } else if static_scenario
        .unit_types()
        .naval
        .contains_key(&item.unit_type_id)
    {
        if target_static.port_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "naval production item requires a port hex",
            ));
        }
    } else if static_scenario
        .unit_types()
        .air
        .contains_key(&item.unit_type_id)
    {
        if target_static.airfield_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "air production item requires an airfield hex",
            ));
        }
    } else {
        return Err(SimError::new(
            SimErrorCode::UnknownEntity,
            "production queue item references unknown unit_type_id",
        ));
    }

    if item.remaining_ic < 0 || item.total_ic < 0 || item.remaining_ic > item.total_ic {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "production queue item IC bounds require 0 <= remaining_ic <= total_ic",
        ));
    }
    Ok(())
}

/// Returns `true` if `unit_owner` and `task_force_owner` satisfy amphibious embark compatibility
/// (same controlling major power, or symmetric cross-power friendly access with both controlling
/// major powers active, non-capitulated, and belligerent).
pub(crate) fn is_embark_diplomatically_compatible(
    diplomacy: &DiplomacyWeatherState,
    unit_owner: &NationId,
    task_force_owner: &NationId,
) -> Result<bool, SimError> {
    let unit_controller = resolve_active_entity_controller(diplomacy, unit_owner)?;
    let task_force_controller = resolve_active_entity_controller(diplomacy, task_force_owner)?;
    if unit_controller == task_force_controller {
        return Ok(true);
    }

    let unit_controller_state = diplomacy
        .major_powers
        .get(&unit_controller)
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "unit controlling major power does not exist",
            )
        })?;
    let task_force_controller_state = diplomacy
        .major_powers
        .get(&task_force_controller)
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "task force controlling major power does not exist",
            )
        })?;
    if unit_controller_state.capitulated
        || !unit_controller_state.belligerent
        || task_force_controller_state.capitulated
        || !task_force_controller_state.belligerent
    {
        return Ok(false);
    }

    Ok(
        can_share_friendly_access(diplomacy, &unit_controller, task_force_owner)?
            && can_share_friendly_access(diplomacy, &task_force_controller, unit_owner)?,
    )
}

/// Validated strategic command hierarchy index extracted from `EntityState::command_nodes`.
struct CommandTreeIndex {
    high_command_by_power: BTreeMap<MajorPowerId, CommandNodeId>,
    theaters_by_power: BTreeMap<MajorPowerId, BTreeSet<CommandNodeId>>,
}

/// Validates that a non-root command node references a distinct same-power parent matching `is_valid_parent`.
fn validate_command_node_parent(
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    node_id: &CommandNodeId,
    command_node: &CommandNodeState,
    is_valid_parent: impl FnOnce(CommandNodeKind) -> bool,
) -> Result<(), SimError> {
    let parent_id = command_node.parent.as_ref().ok_or_else(|| {
        SimError::new(
            SimErrorCode::CommandTreeViolation,
            "non-root command node must reference a parent node",
        )
    })?;
    if parent_id == node_id {
        return Err(SimError::new(
            SimErrorCode::CommandTreeViolation,
            "command node cannot be its own parent",
        ));
    }
    let parent_node = command_nodes.get(parent_id).ok_or_else(|| {
        SimError::new(
            SimErrorCode::CommandTreeViolation,
            "command node parent does not exist",
        )
    })?;
    if parent_node.major_power_id != command_node.major_power_id
        || !is_valid_parent(parent_node.kind)
    {
        return Err(SimError::new(
            SimErrorCode::CommandTreeViolation,
            "command node parent violates same-power 3-tier hierarchy",
        ));
    }
    Ok(())
}

/// Validates that a `FieldHq` coordinate lies on an owned land hex within `hexes`.
fn validate_field_hq_hex(
    static_scenario: &StaticScenario,
    hexes: &[HexDynamicState],
    coord: HexCoord,
) -> Result<(), SimError> {
    let hex_id = static_scenario.hex_id(coord)?;
    let static_hex = static_scenario.static_hex(hex_id)?;
    if !static_hex.terrain.is_land() {
        return Err(SimError::new(
            SimErrorCode::InvalidTerrain,
            "FieldHq must be positioned on a land hex",
        ));
    }
    let hex_index = usize::try_from(hex_id.0)
        .map_err(|_| SimError::new(SimErrorCode::OutOfBounds, "FieldHq hex out of bounds"))?;
    let dynamic_hex = hexes
        .get(hex_index)
        .ok_or_else(|| SimError::new(SimErrorCode::OutOfBounds, "FieldHq hex out of bounds"))?;
    if dynamic_hex.owner.is_none() {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "FieldHq must be positioned on an owned land hex",
        ));
    }
    Ok(())
}

/// Validates all command nodes against the 3-tier command tree and indexes high commands and theaters.
fn validate_command_nodes(
    static_scenario: &StaticScenario,
    hexes: &[HexDynamicState],
    command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
) -> Result<CommandTreeIndex, SimError> {
    let mut high_command_by_power: BTreeMap<MajorPowerId, CommandNodeId> = BTreeMap::new();
    let mut theaters_by_power: BTreeMap<MajorPowerId, BTreeSet<CommandNodeId>> = BTreeMap::new();
    for power_id in static_scenario.major_power_defs().keys() {
        theaters_by_power.insert(power_id.clone(), BTreeSet::new());
    }

    for (node_id, command_node) in command_nodes {
        if !static_scenario
            .major_power_defs()
            .contains_key(&command_node.major_power_id)
        {
            return Err(SimError::new(
                SimErrorCode::CommandTreeViolation,
                "command node belongs to unknown major power",
            ));
        }

        match command_node.kind {
            CommandNodeKind::NationalHighCommand => {
                if command_node.parent.is_some() {
                    return Err(SimError::new(
                        SimErrorCode::CommandTreeViolation,
                        "NationalHighCommand must have parent = None",
                    ));
                }
                if high_command_by_power
                    .insert(command_node.major_power_id.clone(), node_id.clone())
                    .is_some()
                {
                    return Err(SimError::new(
                        SimErrorCode::CommandTreeViolation,
                        "major power has duplicate NationalHighCommand nodes",
                    ));
                }
            }
            CommandNodeKind::TheaterBranchCommand => {
                validate_command_node_parent(command_nodes, node_id, command_node, |kind| {
                    matches!(kind, CommandNodeKind::NationalHighCommand)
                })?;
                if let Some(theaters) = theaters_by_power.get_mut(&command_node.major_power_id) {
                    theaters.insert(node_id.clone());
                }
            }
            CommandNodeKind::FieldHq { hex } => {
                validate_command_node_parent(command_nodes, node_id, command_node, |kind| {
                    matches!(kind, CommandNodeKind::TheaterBranchCommand)
                })?;
                validate_field_hq_hex(static_scenario, hexes, hex)?;
            }
        }
    }

    Ok(CommandTreeIndex {
        high_command_by_power,
        theaters_by_power,
    })
}

/// Validates role bijection for one major power and constructs its coordinate-free [`PowerRoleTopology`].
fn build_power_role_topology(
    power_definition: &MajorPowerDef,
    high_command_id: &CommandNodeId,
    theaters: &BTreeSet<CommandNodeId>,
    role_map: &BTreeMap<RoleId, RoleBindingDef>,
) -> Result<PowerRoleTopology, SimError> {
    if theaters.len() > MAX_THEATERS_PER_POWER {
        return Err(SimError::new(
            SimErrorCode::TheaterLimitExceeded,
            "major power exceeds MAX_THEATERS_PER_POWER theaters",
        ));
    }

    let mut seen_national = BTreeSet::new();
    let mut bound_theaters = BTreeSet::new();
    for binding in role_map.values() {
        match binding.archetype {
            RoleArchetype::CivilianLeadership
            | RoleArchetype::IntelligenceOffice
            | RoleArchetype::HighCommand => {
                if !seen_national.insert(binding.archetype) {
                    return Err(SimError::new(
                        SimErrorCode::RoleTopologyViolation,
                        "duplicate national role archetype for major power",
                    ));
                }
                if &binding.command_node_id != high_command_id {
                    return Err(SimError::new(
                        SimErrorCode::RoleTopologyViolation,
                        "national role archetype must bind to NationalHighCommand",
                    ));
                }
            }
            RoleArchetype::TheaterBranchCommander => {
                if !theaters.contains(&binding.command_node_id) {
                    return Err(SimError::new(
                        SimErrorCode::RoleTopologyViolation,
                        "TheaterBranchCommander must bind to a same-power TheaterBranchCommand",
                    ));
                }
                if !bound_theaters.insert(binding.command_node_id.clone()) {
                    return Err(SimError::new(
                        SimErrorCode::RoleTopologyViolation,
                        "multiple TheaterBranchCommander roles bound to same theater",
                    ));
                }
            }
        }
    }
    if bound_theaters.len() != theaters.len() {
        return Err(SimError::new(
            SimErrorCode::RoleTopologyViolation,
            "TheaterBranchCommander roles must form 1:1 bijection with theaters",
        ));
    }

    // Build strictly coordinate-free strategic command_tree (zero FieldHq nodes or IDs).
    let mut command_tree = BTreeMap::new();
    command_tree.insert(
        high_command_id.clone(),
        CommandNodeSummary {
            kind: RoleCommandNodeKind::NationalHighCommand,
            parent: None,
            children: theaters.clone(),
        },
    );
    for theater_id in theaters {
        command_tree.insert(
            theater_id.clone(),
            CommandNodeSummary {
                kind: RoleCommandNodeKind::TheaterBranchCommand,
                parent: Some(high_command_id.clone()),
                children: BTreeSet::new(),
            },
        );
    }

    Ok(PowerRoleTopology {
        side_id: power_definition.side_id.clone(),
        national_high_command: high_command_id.clone(),
        command_tree,
        roles: role_map.clone(),
    })
}

/// Validates command trees and `power_roles` bijection and deterministically derives the
/// coordinate-free [`RoleTopology`] cache (`children` closed strictly over strategic keys).
pub(crate) fn build_role_topology(
    static_scenario: &StaticScenario,
    hexes: &[HexDynamicState],
    entities: &EntityState,
) -> Result<RoleTopology, SimError> {
    let command_index = validate_command_nodes(static_scenario, hexes, &entities.command_nodes)?;

    if !entities
        .power_roles
        .keys()
        .eq(static_scenario.major_power_defs().keys())
    {
        return Err(SimError::new(
            SimErrorCode::RoleTopologyViolation,
            "power_roles keys must match declared major_powers 1:1",
        ));
    }

    let mut major_power_topologies = BTreeMap::new();
    for (power_id, power_definition) in static_scenario.major_power_defs() {
        let high_command_id = command_index
            .high_command_by_power
            .get(power_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::CommandTreeViolation,
                    "major power is missing NationalHighCommand",
                )
            })?;
        let theaters = command_index
            .theaters_by_power
            .get(power_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::CommandTreeViolation,
                    "major power theater set missing",
                )
            })?;
        let role_map = entities.power_roles.get(power_id).ok_or_else(|| {
            SimError::new(
                SimErrorCode::RoleTopologyViolation,
                "major power missing from power_roles",
            )
        })?;
        let power_topology =
            build_power_role_topology(power_definition, high_command_id, theaters, role_map)?;
        major_power_topologies.insert(power_id.clone(), power_topology);
    }

    Ok(RoleTopology {
        staff_cycle: static_scenario.staff_cycle().to_vec(),
        major_powers: major_power_topologies,
    })
}

/// Validates `diplomacy.major_powers` key parity, immutable fields, war monotonicity, and bps bounds.
fn validate_major_powers_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
) -> Result<(), SimError> {
    if !diplomacy
        .major_powers
        .keys()
        .eq(static_scenario.major_power_defs().keys())
    {
        return Err(SimError::new(
            SimErrorCode::InvalidScenario,
            "major_powers keys must match StaticScenario 1:1",
        ));
    }
    for (power_id, major_power_state) in &diplomacy.major_powers {
        let power_definition = static_scenario
            .major_power_defs()
            .get(power_id)
            .ok_or_else(|| SimError::new(SimErrorCode::UnknownEntity, "unknown major power key"))?;
        if major_power_state.side_id != power_definition.side_id {
            return Err(SimError::new(
                SimErrorCode::ImmutableSideViolation,
                "major power side_id is immutable and must match StaticScenario",
            ));
        }
        let expected_capital = static_scenario.hex_id(power_definition.capital_hex)?;
        if major_power_state.capital_hex != expected_capital {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "major power capital_hex is immutable",
            ));
        }
        if power_definition.initial_belligerent && !major_power_state.belligerent {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "initial_belligerent major power cannot revert to non-belligerent",
            ));
        }
        if major_power_state.morale_bps > BPS_SCALE
            || major_power_state.mobilization_bps > BPS_SCALE
        {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "major power morale or mobilization exceeds BPS_SCALE",
            ));
        }
    }
    Ok(())
}

/// Validates the three-way unspawned / aligned / unaligned lifecycle state of one minor nation.
fn validate_minor_lifecycle_invariants(
    minor_definition: &MinorNationDef,
    minor_state: &MinorNationState,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
) -> Result<(), SimError> {
    if !minor_state.spawned {
        if !minor_definition.spawnable_midgame
            || minor_state.controlling_major_power.is_some()
            || minor_state.default_command_node_id.is_some()
            || minor_state.belligerent
            || minor_state.capitulated
            || minor_state.alignment.is_some()
            || minor_state.side_id != minor_definition.side_id
        {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "unspawned minor nation violates CINV-2 neutral invariants",
            ));
        }
        return Ok(());
    }

    if let Some(ref controller_id) = minor_state.controlling_major_power {
        let controller = diplomacy.major_powers.get(controller_id).ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "minor nation controlling_major_power does not exist",
            )
        })?;
        if minor_state.side_id != controller.side_id {
            return Err(SimError::new(
                SimErrorCode::ImmutableSideViolation,
                "aligned minor nation side_id must match controlling major power",
            ));
        }
        if minor_state.alignment.is_some() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "aligned minor nation must have alignment = None",
            ));
        }
        let default_node = minor_state
            .default_command_node_id
            .as_ref()
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::CommandTreeViolation,
                    "aligned minor nation must specify default_command_node_id",
                )
            })?;
        validate_operational_command_node(&entities.command_nodes, default_node, controller_id)?;
        if !minor_state.capitulated {
            if minor_state.belligerent != controller.belligerent {
                return Err(SimError::new(
                    SimErrorCode::BelligerentRequired,
                    "active aligned minor belligerency must match controlling major power",
                ));
            }
        } else if minor_state.belligerent && !controller.belligerent {
            return Err(SimError::new(
                SimErrorCode::BelligerentRequired,
                "capitulated aligned minor cannot be belligerent while controller is not",
            ));
        }
    } else if minor_definition.spawnable_midgame
        || minor_state.side_id != minor_definition.side_id
        || minor_state.belligerent
        || minor_state.default_command_node_id.is_some()
    {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "unaligned minor nation violates CINV-2 neutral invariants",
        ));
    }

    Ok(())
}

/// Validates `diplomacy.minor_nations` key parity, immutable attributes, alignment bounds, and lifecycle rules.
fn validate_minor_nations_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
) -> Result<(), SimError> {
    if !diplomacy
        .minor_nations
        .keys()
        .eq(static_scenario.minor_nation_defs().keys())
    {
        return Err(SimError::new(
            SimErrorCode::InvalidScenario,
            "minor_nations keys must match StaticScenario 1:1",
        ));
    }
    for (minor_id, minor_state) in &diplomacy.minor_nations {
        let minor_definition = static_scenario
            .minor_nation_defs()
            .get(minor_id)
            .ok_or_else(|| {
                SimError::new(SimErrorCode::UnknownEntity, "unknown minor nation key")
            })?;
        let expected_capital = static_scenario.hex_id(minor_definition.capital_hex)?;
        if minor_state.capital_hex != expected_capital {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "minor nation capital_hex is immutable",
            ));
        }
        if minor_state.morale_bps > BPS_SCALE || minor_state.mobilization_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "minor nation morale or mobilization exceeds BPS_SCALE",
            ));
        }
        if minor_definition.initial_belligerent && !minor_state.belligerent {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "initial_belligerent minor nation cannot revert to non-belligerent",
            ));
        }
        if minor_definition.controlling_major_power.is_some()
            && (minor_state.controlling_major_power != minor_definition.controlling_major_power
                || minor_state.side_id != minor_definition.side_id)
        {
            return Err(SimError::new(
                SimErrorCode::ImmutableSideViolation,
                "pre-aligned minor nation controller and side_id are immutable",
            ));
        }
        if let Some(alignment) = minor_state.alignment
            && (alignment.bps == 0 || alignment.bps > BPS_SCALE)
        {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "minor nation alignment bps must be in 1..=BPS_SCALE",
            ));
        }
        validate_minor_lifecycle_invariants(minor_definition, minor_state, diplomacy, entities)?;
    }
    Ok(())
}

/// Validates `weather_zones`, canonical `decision_flags`, `fired_one_shot_events`, and `pending_decisions`.
fn validate_weather_and_event_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
) -> Result<(), SimError> {
    if !diplomacy
        .weather_zones
        .keys()
        .eq(static_scenario.weather().zones.keys())
    {
        return Err(SimError::new(
            SimErrorCode::InvalidScenario,
            "weather_zones keys must match StaticScenario 1:1",
        ));
    }
    for (flag, &flag_value) in &diplomacy.decision_flags {
        if !scenario_schema::is_valid_key_string(flag) {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "decision flag key violates string hygiene policy",
            ));
        }
        if !flag_value {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "canonical decision_flags must strip false entries",
            ));
        }
    }
    for event_id in &diplomacy.fired_one_shot_events {
        let event_definition = static_scenario
            .events()
            .events
            .get(event_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "fired_one_shot_events references unknown event",
                )
            })?;
        if !event_definition.one_shot {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "fired_one_shot_events references a recurring event",
            ));
        }
    }
    for (event_id, power_id) in &diplomacy.pending_decisions {
        let event_definition = static_scenario
            .events()
            .events
            .get(event_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "pending_decisions references unknown event",
                )
            })?;
        if !diplomacy.major_powers.contains_key(power_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "pending_decisions references unknown major power",
            ));
        }
        let target_matches = event_definition
            .decision_prompt
            .as_ref()
            .is_some_and(|prompt| &prompt.target_major_power == power_id);
        if !target_matches {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "pending decision target major power mismatches event declaration",
            ));
        }
    }
    Ok(())
}

/// Validates diplomacy, weather, decision flags, and event tracking invariants.
fn validate_diplomacy_weather_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
) -> Result<(), SimError> {
    validate_major_powers_invariants(static_scenario, diplomacy)?;
    validate_minor_nations_invariants(static_scenario, diplomacy, entities)?;
    validate_weather_and_event_invariants(static_scenario, diplomacy)
}

/// Validates dense `hexes` dynamic arena invariants against `StaticScenario` and `diplomacy`.
fn validate_hexes_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    hexes: &[HexDynamicState],
) -> Result<(), SimError> {
    if hexes.len() != static_scenario.static_hexes().len() {
        return Err(SimError::new(
            SimErrorCode::OutOfBounds,
            "hexes vector length does not match map dimensions",
        ));
    }

    for (hex_index, (dynamic_hex, static_hex)) in hexes
        .iter()
        .zip(static_scenario.static_hexes().iter())
        .enumerate()
    {
        let hex_id = HexId(
            u32::try_from(hex_index)
                .map_err(|_| SimError::new(SimErrorCode::OutOfBounds, "hex index exceeds u32"))?,
        );
        if static_hex.terrain.is_sea() {
            if dynamic_hex.owner.is_some()
                || dynamic_hex.supply_level != 0
                || dynamic_hex.infra_damage != 0
                || dynamic_hex.air_interdiction != 0
                || dynamic_hex.fort_level != 0
                || dynamic_hex.civilian_factories != 0
                || dynamic_hex.military_factories != 0
                || dynamic_hex.mine_developed
            {
                return Err(SimError::new(
                    SimErrorCode::InvalidTerrain,
                    "sea hex cannot carry owner, factories, forts, mines, or land fields",
                ));
            }
        } else {
            if let Some(slot) = dynamic_hex.owner {
                let owner_nation = static_scenario.nation_for_slot(slot)?;
                if let NationId::Minor { id } = owner_nation {
                    let minor = diplomacy.minor_nations.get(id).ok_or_else(|| {
                        SimError::new(
                            SimErrorCode::UnknownEntity,
                            "hex owner minor does not exist",
                        )
                    })?;
                    if !minor.spawned {
                        return Err(SimError::new(
                            SimErrorCode::InvalidStateTransition,
                            "unspawned minor nation cannot own hexes",
                        ));
                    }
                }
            } else if dynamic_hex.civilian_factories > 0 || dynamic_hex.military_factories > 0 {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "unowned land hex cannot hold factories",
                ));
            }
            if dynamic_hex.mine_developed && !static_scenario.deposit_hexes().contains_key(&hex_id)
            {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "mine_developed is true on a non-deposit hex",
                ));
            }
        }
    }

    Ok(())
}

/// Validates ground unit types, command attachment, strength, refit tier, occupancy, and embarkation.
fn validate_ground_units_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
) -> Result<(), SimError> {
    let mut occupied_land_hexes: BTreeSet<HexId> = BTreeSet::new();
    for (unit_id, unit) in &entities.ground_units {
        let unit_definition = static_scenario
            .unit_types()
            .ground
            .get(&unit.unit_type_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "ground unit references unknown or non-ground unit_type_id",
                )
            })?;
        let controller = resolve_active_entity_controller(diplomacy, &unit.owner_nation)?;
        validate_operational_command_node(
            &entities.command_nodes,
            &unit.command_node_id,
            &controller,
        )?;
        if unit.strength_bps == 0 || unit.strength_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active ground unit strength_bps must be in 1..=BPS_SCALE",
            ));
        }
        static_scenario
            .validate_refit_tier(unit_definition.tech_track.as_ref(), unit.refit_tier)?;

        match &unit.location {
            GroundUnitLocation::LandHex { hex } => {
                if !static_scenario.static_hex(*hex)?.terrain.is_land() {
                    return Err(SimError::new(
                        SimErrorCode::InvalidTerrain,
                        "ground unit LandHex must be a land hex",
                    ));
                }
                if !occupied_land_hexes.insert(*hex) {
                    return Err(SimError::new(
                        SimErrorCode::HexOccupied,
                        "multiple primary ground units occupy the same land hex",
                    ));
                }
            }
            GroundUnitLocation::Embarked { task_force_id } => {
                let task_force = entities.task_forces.get(task_force_id).ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::UnknownEntity,
                        "embarked ground unit references unknown task force",
                    )
                })?;
                if !task_force.embarked_ground_units.contains(unit_id) {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "embarked ground unit missing from carrying task force embarked set",
                    ));
                }
                if !is_embark_diplomatically_compatible(
                    diplomacy,
                    &unit.owner_nation,
                    &task_force.owner_nation,
                )? {
                    return Err(SimError::new(
                        SimErrorCode::BelligerentRequired,
                        "embarked ground unit lacks friendly access with carrying task force",
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Validates all port ships and returns the set of observed [`ShipId`]s for global conservation checks.
fn validate_port_ships_invariants<'a>(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &'a EntityState,
) -> Result<BTreeSet<&'a ShipId>, SimError> {
    let mut seen_ships: BTreeSet<&'a ShipId> = BTreeSet::new();
    for (ship_id, ship) in &entities.port_ships {
        seen_ships.insert(ship_id);
        let ship_definition = static_scenario
            .unit_types()
            .naval
            .get(&ship.unit_type_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "port ship references unknown or non-naval unit_type_id",
                )
            })?;
        let controller = resolve_active_entity_controller(diplomacy, &ship.owner_nation)?;
        validate_operational_command_node(
            &entities.command_nodes,
            &ship.command_node_id,
            &controller,
        )?;
        let port_static = static_scenario.static_hex(ship.port_hex)?;
        if !port_static.terrain.is_land() || port_static.port_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "port ship must be stationed at a land port hex",
            ));
        }
        if ship.hp_bps == 0 || ship.hp_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active port ship hp_bps must be in 1..=BPS_SCALE",
            ));
        }
        static_scenario
            .validate_refit_tier(ship_definition.tech_track.as_ref(), ship.refit_tier)?;
    }
    Ok(seen_ships)
}

/// Validates ships inside a single task force and returns the task force's total amphibious capacity.
fn validate_task_force_ships<'a>(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    task_force_controller: &MajorPowerId,
    ships: &'a BTreeMap<ShipId, ShipRecord>,
    seen_ships: &mut BTreeSet<&'a ShipId>,
) -> Result<u32, SimError> {
    if ships.is_empty() {
        return Err(SimError::new(
            SimErrorCode::ShipConservationViolation,
            "task force must contain at least one ship",
        ));
    }

    let mut total_amphibious_capacity: u32 = 0;
    for (ship_id, ship_record) in ships {
        if !seen_ships.insert(ship_id) {
            return Err(SimError::new(
                SimErrorCode::ShipConservationViolation,
                "ShipId duplicated across port_ships and task_forces",
            ));
        }
        let ship_definition = static_scenario
            .unit_types()
            .naval
            .get(&ship_record.unit_type_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "task force ship references unknown or non-naval unit_type_id",
                )
            })?;
        let ship_controller =
            resolve_active_entity_controller(diplomacy, &ship_record.owner_nation)?;
        if &ship_controller != task_force_controller {
            return Err(SimError::new(
                SimErrorCode::ShipConservationViolation,
                "task force ship owner must share controlling major power with task force",
            ));
        }
        if ship_record.hp_bps == 0 || ship_record.hp_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active task force ship hp_bps must be in 1..=BPS_SCALE",
            ));
        }
        static_scenario
            .validate_refit_tier(ship_definition.tech_track.as_ref(), ship_record.refit_tier)?;
        total_amphibious_capacity = total_amphibious_capacity
            .saturating_add(u32::from(ship_definition.amphibious_capacity));
    }

    Ok(total_amphibious_capacity)
}

/// Validates task forces, global ship conservation, embarked-unit bijection, lift capacity, and convoy routes.
fn validate_task_forces_invariants<'a>(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &'a EntityState,
    seen_ships: &mut BTreeSet<&'a ShipId>,
) -> Result<(), SimError> {
    for (task_force_id, task_force) in &entities.task_forces {
        let task_force_controller =
            resolve_active_entity_controller(diplomacy, &task_force.owner_nation)?;
        validate_operational_command_node(
            &entities.command_nodes,
            &task_force.command_node_id,
            &task_force_controller,
        )?;
        if !static_scenario
            .static_hex(task_force.sea_hex)?
            .terrain
            .is_sea()
        {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "task force sea_hex must be a sea hex",
            ));
        }

        let total_amphibious_capacity = validate_task_force_ships(
            static_scenario,
            diplomacy,
            &task_force_controller,
            &task_force.ships,
            seen_ships,
        )?;

        for unit_id in &task_force.embarked_ground_units {
            let unit = entities.ground_units.get(unit_id).ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "task force embarked_ground_units references unknown ground unit",
                )
            })?;
            let expected_location = GroundUnitLocation::Embarked {
                task_force_id: task_force_id.clone(),
            };
            if unit.location != expected_location {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "task force embarked unit location does not reference this task force",
                ));
            }
        }

        let embarked_count =
            u32::try_from(task_force.embarked_ground_units.len()).map_err(|_| {
                SimError::new(
                    SimErrorCode::IntegerOverflow,
                    "embarked ground unit count exceeds u32",
                )
            })?;
        if embarked_count > total_amphibious_capacity {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "embarked ground unit count exceeds task force amphibious capacity",
            ));
        }

        if let Some(ref mission) = task_force.convoy_mission
            && !static_scenario
                .convoy_routes()
                .contains_key(&mission.route_id)
        {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "task force convoy mission references unknown convoy route",
            ));
        }
    }
    Ok(())
}

/// Validates air wings, airfield facilities, strength bounds, refit tiers, and directive targets.
fn validate_air_wings_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
) -> Result<(), SimError> {
    for air_wing in entities.air_wings.values() {
        let air_wing_definition = static_scenario
            .unit_types()
            .air
            .get(&air_wing.unit_type_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "air wing references unknown or non-air unit_type_id",
                )
            })?;
        let controller = resolve_active_entity_controller(diplomacy, &air_wing.owner_nation)?;
        validate_operational_command_node(
            &entities.command_nodes,
            &air_wing.command_node_id,
            &controller,
        )?;
        let airfield_static = static_scenario.static_hex(air_wing.airfield_hex)?;
        if !airfield_static.terrain.is_land() || airfield_static.airfield_level == 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "air wing must be stationed at a land airfield hex",
            ));
        }
        if air_wing.strength_bps == 0 || air_wing.strength_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "active air wing strength_bps must be in 1..=BPS_SCALE",
            ));
        }
        static_scenario
            .validate_refit_tier(air_wing_definition.tech_track.as_ref(), air_wing.refit_tier)?;
        if let Some(ref directive) = air_wing.directive {
            let _ = static_scenario.static_hex(directive.target_hex)?;
        }
    }
    Ok(())
}

/// Validates fixed attachment map keys, owner powers, owned land placement, and coastal batteries.
fn validate_fixed_attachments_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    hexes: &[HexDynamicState],
    entities: &EntityState,
) -> Result<(), SimError> {
    for (attachment_key, attachment) in &entities.fixed_attachments {
        if attachment_key != &attachment.id {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "fixed attachment map key does not match attachment.id",
            ));
        }
        if !diplomacy.major_powers.contains_key(&attachment.owner_power) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "fixed attachment owner_power does not exist",
            ));
        }
        let static_hex = static_scenario.static_hex(attachment.hex)?;
        if !static_hex.terrain.is_land() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "fixed attachment must be placed on a land hex",
            ));
        }
        let hex_index = usize::try_from(attachment.hex.0).map_err(|_| {
            SimError::new(
                SimErrorCode::OutOfBounds,
                "fixed attachment hex out of bounds",
            )
        })?;
        let dynamic_hex = hexes.get(hex_index).ok_or_else(|| {
            SimError::new(
                SimErrorCode::OutOfBounds,
                "fixed attachment hex out of bounds",
            )
        })?;
        if dynamic_hex.owner.is_none() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "fixed attachment must be placed on an owned land hex",
            ));
        }
        if attachment.coastal_battery > 0 && !static_scenario.has_sea_neighbor(attachment.hex)? {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "coastal battery attachment requires an adjacent sea hex",
            ));
        }
    }
    Ok(())
}

/// Validates all entity custody, occupancy, global ship conservation, embarked transport bijection,
/// amphibious capacity, air wing, and fixed attachment invariants (`CINV-6`).
fn validate_entities_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    hexes: &[HexDynamicState],
    entities: &EntityState,
) -> Result<(), SimError> {
    validate_ground_units_invariants(static_scenario, diplomacy, entities)?;
    let mut seen_ships = validate_port_ships_invariants(static_scenario, diplomacy, entities)?;
    validate_task_forces_invariants(static_scenario, diplomacy, entities, &mut seen_ships)?;
    validate_air_wings_invariants(static_scenario, diplomacy, entities)?;
    validate_fixed_attachments_invariants(static_scenario, diplomacy, hexes, entities)
}

/// Validates `economy.stockpiles` key parity, non-negative quantities, headroom bps, and positive materials.
fn validate_stockpiles_invariants(
    static_scenario: &StaticScenario,
    economy: &EconomyState,
) -> Result<(), SimError> {
    if !economy
        .stockpiles
        .keys()
        .eq(static_scenario.major_power_defs().keys())
    {
        return Err(SimError::new(
            SimErrorCode::InvalidScenario,
            "economy stockpiles keys must match declared major_powers 1:1",
        ));
    }
    for stockpile in economy.stockpiles.values() {
        if stockpile.fuel < 0 || stockpile.manpower < 0 || stockpile.available_ic < 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "power economy fuel, manpower, and available_ic must be non-negative",
            ));
        }
        if stockpile.last_ic_headroom_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "last_ic_headroom_bps exceeds BPS_SCALE",
            ));
        }
        if stockpile.materials.values().any(|&quantity| quantity <= 0) {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "canonical stockpile materials must be strictly positive",
            ));
        }
    }
    Ok(())
}

/// Validates `economy.unlocked_tech_tier` canonical normalization, bounds, and non-regression against
/// scenario `initial_tech_tiers`.
fn validate_unlocked_tech_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    economy: &EconomyState,
) -> Result<(), SimError> {
    for (power_id, tracks) in &economy.unlocked_tech_tier {
        if !diplomacy.major_powers.contains_key(power_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "unlocked_tech_tier references unknown major power",
            ));
        }
        if tracks.is_empty() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "canonical unlocked_tech_tier must strip empty inner maps",
            ));
        }
        for (track_id, &tier) in tracks {
            let track_definition =
                static_scenario.tech().tracks.get(track_id).ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::UnknownEntity,
                        "unlocked_tech_tier references unknown tech track",
                    )
                })?;
            if tier == 0 {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "canonical unlocked_tech_tier must strip zero entries",
                ));
            }
            if tier > track_definition.max_tier {
                return Err(SimError::new(
                    SimErrorCode::OutOfBounds,
                    "unlocked_tech_tier exceeds track max_tier",
                ));
            }
        }
    }

    for (power_id, initial_tracks) in &static_scenario.tech().initial_tech_tiers {
        for (track_id, &initial_tier) in initial_tracks {
            let unlocked_tier = economy
                .unlocked_tech_tier
                .get(power_id)
                .and_then(|tracks| tracks.get(track_id).copied())
                .unwrap_or(0);
            if unlocked_tier < initial_tier {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "unlocked_tech_tier regressed below scenario initial_tech_tiers",
                ));
            }
        }
    }

    Ok(())
}

/// Validates `economy.tech_progress_ic` keys and canonical strictly positive entries.
fn validate_tech_progress_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    economy: &EconomyState,
) -> Result<(), SimError> {
    for (power_id, tracks) in &economy.tech_progress_ic {
        if !diplomacy.major_powers.contains_key(power_id) {
            return Err(SimError::new(
                SimErrorCode::UnknownEntity,
                "tech_progress_ic references unknown major power",
            ));
        }
        if tracks.is_empty() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "canonical tech_progress_ic must strip empty inner maps",
            ));
        }
        for (track_id, &progress) in tracks {
            if !static_scenario.tech().tracks.contains_key(track_id) {
                return Err(SimError::new(
                    SimErrorCode::UnknownEntity,
                    "tech_progress_ic references unknown tech track",
                ));
            }
            if progress <= 0 {
                return Err(SimError::new(
                    SimErrorCode::InvalidStateTransition,
                    "canonical tech_progress_ic must strip non-positive entries",
                ));
            }
        }
    }
    Ok(())
}

/// Validates `economy.production_queue` items and `economy.convoy_interdiction_bps` bounds.
fn validate_production_and_convoy_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
    economy: &EconomyState,
) -> Result<(), SimError> {
    if !economy
        .production_queue
        .keys()
        .eq(static_scenario.major_power_defs().keys())
    {
        return Err(SimError::new(
            SimErrorCode::InvalidScenario,
            "production_queue keys must match declared major_powers 1:1",
        ));
    }
    for (power_id, queue) in &economy.production_queue {
        for item in queue {
            validate_production_queue_item(
                static_scenario,
                diplomacy,
                &entities.command_nodes,
                power_id,
                item,
                false,
            )?;
        }
    }

    if !economy
        .convoy_interdiction_bps
        .keys()
        .eq(static_scenario.convoy_routes().keys())
    {
        return Err(SimError::new(
            SimErrorCode::InvalidScenario,
            "convoy_interdiction_bps keys must match declared convoy_routes 1:1",
        ));
    }
    for &interdiction_bps in economy.convoy_interdiction_bps.values() {
        if interdiction_bps > BPS_SCALE {
            return Err(SimError::new(
                SimErrorCode::OutOfBounds,
                "convoy_interdiction_bps exceeds BPS_SCALE",
            ));
        }
    }
    Ok(())
}

/// Validates economy stockpiles, monotonic tech tiers, research progress, production queues, and
/// convoy interdiction invariants.
fn validate_economy_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
    economy: &EconomyState,
) -> Result<(), SimError> {
    validate_stockpiles_invariants(static_scenario, economy)?;
    validate_unlocked_tech_invariants(static_scenario, diplomacy, economy)?;
    validate_tech_progress_invariants(static_scenario, diplomacy, economy)?;
    validate_production_and_convoy_invariants(static_scenario, diplomacy, entities, economy)
}

/// Validates transient reveal map canonical normalization, active sides, and hex bounds.
fn validate_transient_reveals_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    transient_reveals: &BTreeMap<SideId, BTreeSet<HexId>>,
) -> Result<(), SimError> {
    for (side_id, hex_set) in transient_reveals {
        if hex_set.is_empty() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "canonical transient_reveals must strip empty sets",
            ));
        }
        validate_active_reveal_side(static_scenario, diplomacy, side_id)?;
        for &hex in hex_set {
            let _ = static_scenario.static_hex(hex)?;
        }
    }
    Ok(())
}

/// Validates `TurnMetaState` turn bounds, active power/side concordance, and optional `combat_support`.
fn validate_turn_meta_invariants(
    static_scenario: &StaticScenario,
    diplomacy: &DiplomacyWeatherState,
    entities: &EntityState,
    turn_meta: &TurnMetaState,
) -> Result<(), SimError> {
    if turn_meta.turn < 1 {
        return Err(SimError::new(
            SimErrorCode::InvalidStateTransition,
            "turn counter must be >= 1",
        ));
    }
    let active_power = diplomacy
        .major_powers
        .get(&turn_meta.active_power)
        .ok_or_else(|| SimError::new(SimErrorCode::UnknownEntity, "active_power does not exist"))?;
    if playable_side_for_id(static_scenario, &active_power.side_id) != Some(turn_meta.active_side) {
        return Err(SimError::new(
            SimErrorCode::ImmutableSideViolation,
            "active_power does not belong to active_side",
        ));
    }
    if let Some(ref support) = turn_meta.combat_support {
        validate_combat_support(static_scenario, diplomacy, entities, support)?;
    }
    Ok(())
}

/// Runs all shared structural, referential, diplomatic, economic, and entity invariants across a
/// candidate state and returns its freshly derived [`RoleTopology`].
pub(crate) fn validate_all_world_invariants(
    static_scenario: &StaticScenario,
    turn_meta: &TurnMetaState,
    hexes: &[HexDynamicState],
    entities: &EntityState,
    economy: &EconomyState,
    diplomacy_weather: &DiplomacyWeatherState,
    transient_reveals: &BTreeMap<SideId, BTreeSet<HexId>>,
) -> Result<RoleTopology, SimError> {
    validate_hexes_invariants(static_scenario, diplomacy_weather, hexes)?;
    let role_topology = build_role_topology(static_scenario, hexes, entities)?;
    validate_diplomacy_weather_invariants(static_scenario, diplomacy_weather, entities)?;
    validate_entities_invariants(static_scenario, diplomacy_weather, hexes, entities)?;
    validate_economy_invariants(static_scenario, diplomacy_weather, entities, economy)?;
    validate_transient_reveals_invariants(static_scenario, diplomacy_weather, transient_reveals)?;
    validate_turn_meta_invariants(static_scenario, diplomacy_weather, entities, turn_meta)?;
    Ok(role_topology)
}

/// Looks up the initial unlocked tier for `power_id` and optional `tech_track` (`0` when absent).
fn initial_refit_tier(
    unlocked_tiers: &BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>,
    power_id: &MajorPowerId,
    tech_track: Option<&TechTrackId>,
) -> u8 {
    tech_track
        .and_then(|track| unlocked_tiers.get(power_id)?.get(track).copied())
        .unwrap_or(0)
}

/// Seeds the dense dynamic hex arena from static `base_fort_level`, deposits, and sparse Turn-0 overrides.
fn initialize_hexes(static_scenario: &StaticScenario) -> Result<Vec<HexDynamicState>, SimError> {
    let initial_setup = static_scenario.initial_turn_setup();
    let mut hexes: Vec<HexDynamicState> = Vec::with_capacity(static_scenario.static_hexes().len());
    for (hex_index, static_hex) in static_scenario.static_hexes().iter().enumerate() {
        let hex_id = HexId(
            u32::try_from(hex_index)
                .map_err(|_| SimError::new(SimErrorCode::OutOfBounds, "hex index exceeds u32"))?,
        );
        let mine_developed = static_scenario
            .deposit_hexes()
            .get(&hex_id)
            .is_some_and(|deposit| deposit.starts_developed);
        hexes.push(HexDynamicState {
            owner: None,
            supply_level: 0,
            infra_damage: 0,
            air_interdiction: 0,
            fort_level: static_hex.base_fort_level,
            civilian_factories: 0,
            military_factories: 0,
            mine_developed,
        });
    }

    for hex_override in &initial_setup.hex_overrides {
        let hex_index = usize::try_from(hex_override.hex_id.0).map_err(|_| {
            SimError::new(
                SimErrorCode::OutOfBounds,
                "initial hex override out of bounds",
            )
        })?;
        let dynamic_hex = hexes.get_mut(hex_index).ok_or_else(|| {
            SimError::new(
                SimErrorCode::OutOfBounds,
                "initial hex override out of bounds",
            )
        })?;
        dynamic_hex.owner = hex_override.owner;
        dynamic_hex.civilian_factories = hex_override.civilian_factories;
        dynamic_hex.military_factories = hex_override.military_factories;
    }

    Ok(hexes)
}

/// Seeds Turn-1 major powers, minor nations, seasonal weather zones, and empty event registries.
fn initialize_diplomacy_weather(
    static_scenario: &StaticScenario,
) -> Result<DiplomacyWeatherState, SimError> {
    let mut major_powers = BTreeMap::new();
    for (power_id, power_definition) in static_scenario.major_power_defs() {
        major_powers.insert(
            power_id.clone(),
            MajorPowerState {
                side_id: power_definition.side_id.clone(),
                belligerent: power_definition.initial_belligerent,
                capitulated: false,
                morale_bps: power_definition.initial_morale_bps,
                mobilization_bps: power_definition.initial_mobilization_bps,
                capital_hex: static_scenario.hex_id(power_definition.capital_hex)?,
            },
        );
    }

    let mut minor_nations = BTreeMap::new();
    for (minor_id, minor_definition) in static_scenario.minor_nation_defs() {
        minor_nations.insert(
            minor_id.clone(),
            MinorNationState {
                side_id: minor_definition.side_id.clone(),
                controlling_major_power: minor_definition.controlling_major_power.clone(),
                default_command_node_id: minor_definition.default_command_node_id.clone(),
                belligerent: minor_definition.initial_belligerent,
                capitulated: false,
                spawned: !minor_definition.spawnable_midgame,
                alignment: minor_definition.initial_alignment,
                morale_bps: minor_definition.initial_morale_bps,
                mobilization_bps: minor_definition.initial_mobilization_bps,
                capital_hex: static_scenario.hex_id(minor_definition.capital_hex)?,
            },
        );
    }

    let weather_zones = static_scenario
        .weather()
        .zones
        .iter()
        .map(|(zone_id, zone_definition)| (zone_id.clone(), zone_definition.initial_weather))
        .collect();

    Ok(DiplomacyWeatherState {
        major_powers,
        minor_nations,
        weather_zones,
        decision_flags: BTreeMap::new(),
        fired_one_shot_events: BTreeSet::new(),
        pending_decisions: BTreeMap::new(),
    })
}

/// Seeds Turn-1 economy stockpiles, initial unlocked tech tiers, empty queues, and zero interdiction.
fn initialize_economy(static_scenario: &StaticScenario) -> EconomyState {
    let initial_setup = static_scenario.initial_turn_setup();
    let stockpiles = initial_setup
        .initial_stockpiles
        .iter()
        .map(|(power_id, economy_initial)| {
            (
                power_id.clone(),
                PowerEconomyState {
                    materials: economy_initial.materials.clone(),
                    fuel: economy_initial.fuel,
                    manpower: economy_initial.manpower,
                    available_ic: 0,
                    last_ic_headroom_bps: 0,
                },
            )
        })
        .collect();
    let unlocked_tech_tier = static_scenario.tech().initial_tech_tiers.clone();
    let production_queue = static_scenario
        .major_power_defs()
        .keys()
        .map(|power_id| (power_id.clone(), Vec::new()))
        .collect();
    let convoy_interdiction_bps = static_scenario
        .convoy_routes()
        .keys()
        .map(|route_id| (route_id.clone(), 0u16))
        .collect();
    EconomyState {
        stockpiles,
        unlocked_tech_tier,
        tech_progress_ic: BTreeMap::new(),
        production_queue,
        convoy_interdiction_bps,
    }
}

/// Seeds Turn-1 ground units from Turn-0 OOB placements and initial tech tiers.
fn initialize_ground_units(
    static_scenario: &StaticScenario,
    diplomacy_weather: &DiplomacyWeatherState,
    economy: &EconomyState,
) -> Result<BTreeMap<UnitId, GroundUnitState>, SimError> {
    let mut ground_units = BTreeMap::new();
    for (unit_id, placement) in &static_scenario.initial_turn_setup().oob.ground_units {
        let controller =
            resolve_active_entity_controller(diplomacy_weather, &placement.owner_nation)?;
        let unit_definition = static_scenario
            .unit_types()
            .ground
            .get(&placement.unit_type_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::InvalidScenario,
                    "Turn-0 ground unit references unknown unit type",
                )
            })?;
        let refit_tier = initial_refit_tier(
            &economy.unlocked_tech_tier,
            &controller,
            unit_definition.tech_track.as_ref(),
        );
        let effective_stats =
            static_scenario.effective_ground_stats(&placement.unit_type_id, refit_tier)?;
        ground_units.insert(
            unit_id.clone(),
            GroundUnitState {
                unit_type_id: placement.unit_type_id.clone(),
                owner_nation: placement.owner_nation.clone(),
                command_node_id: placement.command_node_id.clone(),
                location: GroundUnitLocation::LandHex {
                    hex: static_scenario.hex_id(placement.hex)?,
                },
                strength_bps: placement.strength_bps,
                veterancy: VeterancyXp::new(u32::from(placement.experience_bps))?,
                entrenchment: 0,
                movement_points_remaining: effective_stats.movement_points,
                has_acted: false,
                refit_tier,
            },
        );
    }
    Ok(ground_units)
}

/// Seeds Turn-1 port ships from Turn-0 OOB placements and initial tech tiers.
fn initialize_port_ships(
    static_scenario: &StaticScenario,
    diplomacy_weather: &DiplomacyWeatherState,
    economy: &EconomyState,
) -> Result<BTreeMap<ShipId, PortShipState>, SimError> {
    let mut port_ships = BTreeMap::new();
    for (ship_id, placement) in &static_scenario.initial_turn_setup().oob.port_ships {
        let controller =
            resolve_active_entity_controller(diplomacy_weather, &placement.owner_nation)?;
        let ship_definition = static_scenario
            .unit_types()
            .naval
            .get(&placement.unit_type_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::InvalidScenario,
                    "Turn-0 port ship references unknown naval unit type",
                )
            })?;
        let refit_tier = initial_refit_tier(
            &economy.unlocked_tech_tier,
            &controller,
            ship_definition.tech_track.as_ref(),
        );
        port_ships.insert(
            ship_id.clone(),
            PortShipState {
                unit_type_id: placement.unit_type_id.clone(),
                owner_nation: placement.owner_nation.clone(),
                command_node_id: placement.command_node_id.clone(),
                port_hex: static_scenario.hex_id(placement.port_hex)?,
                hp_bps: placement.hp_bps,
                veterancy: VeterancyXp::ZERO,
                refit_tier,
            },
        );
    }
    Ok(port_ships)
}

/// Seeds Turn-1 naval task forces and their member ship records from Turn-0 OOB placements.
fn initialize_task_forces(
    static_scenario: &StaticScenario,
    diplomacy_weather: &DiplomacyWeatherState,
    economy: &EconomyState,
) -> Result<BTreeMap<TaskForceId, TaskForceState>, SimError> {
    let mut task_forces = BTreeMap::new();
    for (task_force_id, placement) in &static_scenario.initial_turn_setup().oob.task_forces {
        let controller =
            resolve_active_entity_controller(diplomacy_weather, &placement.owner_nation)?;
        let mut ships = BTreeMap::new();
        let mut minimum_speed: u8 = u8::MAX;
        for (ship_id, ship_placement) in &placement.ships {
            let ship_definition = static_scenario
                .unit_types()
                .naval
                .get(&ship_placement.unit_type_id)
                .ok_or_else(|| {
                    SimError::new(
                        SimErrorCode::InvalidScenario,
                        "Turn-0 task force ship references unknown naval unit type",
                    )
                })?;
            let refit_tier = initial_refit_tier(
                &economy.unlocked_tech_tier,
                &controller,
                ship_definition.tech_track.as_ref(),
            );
            let effective_stats =
                static_scenario.effective_naval_stats(&ship_placement.unit_type_id, refit_tier)?;
            minimum_speed = minimum_speed.min(effective_stats.speed_knots);
            ships.insert(
                ship_id.clone(),
                ShipRecord {
                    unit_type_id: ship_placement.unit_type_id.clone(),
                    owner_nation: placement.owner_nation.clone(),
                    hp_bps: ship_placement.hp_bps,
                    veterancy: VeterancyXp::ZERO,
                    refit_tier,
                },
            );
        }
        task_forces.insert(
            task_force_id.clone(),
            TaskForceState {
                owner_nation: placement.owner_nation.clone(),
                command_node_id: placement.command_node_id.clone(),
                sea_hex: static_scenario.hex_id(placement.sea_hex)?,
                ships,
                embarked_ground_units: BTreeSet::new(),
                convoy_mission: None,
                movement_points_remaining: minimum_speed,
                has_acted: false,
            },
        );
    }
    Ok(task_forces)
}

/// Seeds Turn-1 air wings from Turn-0 OOB placements and initial tech tiers.
fn initialize_air_wings(
    static_scenario: &StaticScenario,
    diplomacy_weather: &DiplomacyWeatherState,
    economy: &EconomyState,
) -> Result<BTreeMap<AirWingId, AirWingState>, SimError> {
    let mut air_wings = BTreeMap::new();
    for (air_wing_id, placement) in &static_scenario.initial_turn_setup().oob.air_wings {
        let controller =
            resolve_active_entity_controller(diplomacy_weather, &placement.owner_nation)?;
        let air_wing_definition = static_scenario
            .unit_types()
            .air
            .get(&placement.unit_type_id)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::InvalidScenario,
                    "Turn-0 air wing references unknown air unit type",
                )
            })?;
        let refit_tier = initial_refit_tier(
            &economy.unlocked_tech_tier,
            &controller,
            air_wing_definition.tech_track.as_ref(),
        );
        air_wings.insert(
            air_wing_id.clone(),
            AirWingState {
                unit_type_id: placement.unit_type_id.clone(),
                owner_nation: placement.owner_nation.clone(),
                command_node_id: placement.command_node_id.clone(),
                airfield_hex: static_scenario.hex_id(placement.airfield_hex)?,
                strength_bps: placement.strength_bps,
                veterancy: VeterancyXp::ZERO,
                refit_tier,
                directive: None,
                has_acted: false,
            },
        );
    }
    Ok(air_wings)
}

/// Seeds Turn-1 fixed hex attachments from Turn-0 OOB placements.
fn initialize_fixed_attachments(
    static_scenario: &StaticScenario,
) -> Result<BTreeMap<AttachmentId, FixedAttachmentState>, SimError> {
    let mut fixed_attachments = BTreeMap::new();
    for attachment in &static_scenario.initial_turn_setup().oob.fixed_attachments {
        fixed_attachments.insert(
            attachment.id.clone(),
            FixedAttachmentState {
                id: attachment.id.clone(),
                owner_power: attachment.owner_power.clone(),
                hex: static_scenario.hex_id(attachment.hex)?,
                fort_bonus: attachment.fort_bonus,
                aa_rating: attachment.aa_rating,
                coastal_battery: attachment.coastal_battery,
            },
        );
    }
    Ok(fixed_attachments)
}

/// Seeds all Turn-1 command nodes, persisted role bindings, units, ships, task forces, air wings,
/// and fixed attachments from Turn-0 OOB data.
fn initialize_entities(
    static_scenario: &StaticScenario,
    diplomacy_weather: &DiplomacyWeatherState,
    economy: &EconomyState,
) -> Result<EntityState, SimError> {
    let initial_setup = static_scenario.initial_turn_setup();
    let command_nodes: BTreeMap<CommandNodeId, CommandNodeState> = initial_setup
        .oob
        .command_nodes
        .iter()
        .map(|(node_id, node_definition)| {
            (
                node_id.clone(),
                CommandNodeState {
                    major_power_id: node_definition.major_power_id.clone(),
                    parent: node_definition.parent.clone(),
                    kind: node_definition.kind,
                },
            )
        })
        .collect();

    let ground_units = initialize_ground_units(static_scenario, diplomacy_weather, economy)?;
    let port_ships = initialize_port_ships(static_scenario, diplomacy_weather, economy)?;
    let task_forces = initialize_task_forces(static_scenario, diplomacy_weather, economy)?;
    let air_wings = initialize_air_wings(static_scenario, diplomacy_weather, economy)?;
    let fixed_attachments = initialize_fixed_attachments(static_scenario)?;

    Ok(EntityState {
        command_nodes,
        power_roles: initial_setup.initial_power_roles.clone(),
        ground_units,
        port_ships,
        task_forces,
        air_wings,
        fixed_attachments,
    })
}

/// Initializes a Turn-1 [`WorldState`] from a pre-validated [`StaticScenario`] and `match_seed`.
pub(crate) fn initialize_world_from_static_scenario(
    static_scenario: Arc<StaticScenario>,
    match_seed: u64,
) -> Result<WorldState, SimError> {
    // Active power = lexicographically smallest MajorPowerId on PlayableSide::Allies.
    let active_power = static_scenario
        .major_power_defs()
        .iter()
        .find_map(|(power_id, power_definition)| {
            (playable_side_for_id(&static_scenario, &power_definition.side_id)
                == Some(PlayableSide::Allies))
            .then(|| power_id.clone())
        })
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::InvalidScenario,
                "scenario must define at least one Allies major power",
            )
        })?;

    let turn_meta = TurnMetaState {
        match_seed,
        turn: 1,
        active_side: PlayableSide::Allies,
        active_power,
        action_seq: 0,
        next_entity_seq: static_scenario.initial_turn_setup().initial_next_entity_seq,
        victor: None,
        combat_support: None,
    };

    let hexes = initialize_hexes(&static_scenario)?;
    let diplomacy_weather = initialize_diplomacy_weather(&static_scenario)?;
    let economy = initialize_economy(&static_scenario);
    let entities = initialize_entities(&static_scenario, &diplomacy_weather, &economy)?;

    let transient_reveals = BTreeMap::new();
    let role_topology = validate_all_world_invariants(
        &static_scenario,
        &turn_meta,
        &hexes,
        &entities,
        &economy,
        &diplomacy_weather,
        &transient_reveals,
    )?;
    let spatial_index = DynamicSpatialIndex::rebuild(&static_scenario, &entities)?;

    Ok(WorldState::from_validated_parts(
        static_scenario,
        turn_meta,
        hexes,
        entities,
        role_topology,
        spatial_index,
        economy,
        diplomacy_weather,
        transient_reveals,
    ))
}

/// Validates a [`WorldDynamicState`] checkpoint completely and reconstructs derived caches.
pub(crate) fn restore_world_from_checkpoint(
    static_scenario: Arc<StaticScenario>,
    dynamic_state: WorldDynamicState,
) -> Result<WorldState, SimError> {
    if dynamic_state.bundle_hash != static_scenario.bundle_hash() {
        return Err(SimError::new(
            SimErrorCode::DigestMismatch,
            "checkpoint bundle_hash does not match StaticScenario",
        ));
    }
    if dynamic_state.nation_table != static_scenario.nation_table() {
        return Err(SimError::new(
            SimErrorCode::InvalidScenario,
            "checkpoint nation_table does not match StaticScenario",
        ));
    }

    let role_topology = validate_all_world_invariants(
        &static_scenario,
        &dynamic_state.turn_meta,
        &dynamic_state.hexes,
        &dynamic_state.entities,
        &dynamic_state.economy,
        &dynamic_state.diplomacy_weather,
        &dynamic_state.transient_reveals,
    )?;
    let spatial_index = DynamicSpatialIndex::rebuild(&static_scenario, &dynamic_state.entities)?;

    let restored = WorldState::from_validated_parts(
        static_scenario,
        dynamic_state.turn_meta,
        dynamic_state.hexes,
        dynamic_state.entities,
        role_topology,
        spatial_index,
        dynamic_state.economy,
        dynamic_state.diplomacy_weather,
        dynamic_state.transient_reveals,
    );
    restored.verify_cinv6()?;
    Ok(restored)
}

/// Validates unit type domain membership for `unit_type_id` in ground, naval, or air catalogs.
pub(crate) fn ground_unit_tech_track<'a>(
    static_scenario: &'a StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Result<Option<&'a TechTrackId>, SimError> {
    static_scenario
        .unit_types()
        .ground
        .get(unit_type_id)
        .map(|unit_definition| unit_definition.tech_track.as_ref())
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "ground unit_type_id does not exist",
            )
        })
}

/// Resolves the optional tech track of a naval ship template.
pub(crate) fn naval_unit_tech_track<'a>(
    static_scenario: &'a StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Result<Option<&'a TechTrackId>, SimError> {
    static_scenario
        .unit_types()
        .naval
        .get(unit_type_id)
        .map(|ship_definition| ship_definition.tech_track.as_ref())
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "naval unit_type_id does not exist",
            )
        })
}

/// Resolves the optional tech track of an air wing template.
pub(crate) fn air_unit_tech_track<'a>(
    static_scenario: &'a StaticScenario,
    unit_type_id: &UnitTypeId,
) -> Result<Option<&'a TechTrackId>, SimError> {
    static_scenario
        .unit_types()
        .air
        .get(unit_type_id)
        .map(|air_wing_definition| air_wing_definition.tech_track.as_ref())
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "air unit_type_id does not exist",
            )
        })
}

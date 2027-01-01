//! Execution of Task Force assembly, disbanding, movement and attack (design sections 2.4 and
//! 2.5).

use std::collections::BTreeSet;

use fog_of_war::{AnnotatedDomainEvent, EventAttribution};
use sim_core::{
    CommandNodeId, DomainEvent, HexCoord, HexId, NationId, ShipId, SideId, TaskForceId, WorldState,
    hex_distance,
};

use crate::PHASE_NAVAL_COMBAT;
use crate::error::{NavalAirError, map_sim_error};
use crate::exchange::DrawContext;
use crate::fleet::Squadron;
use crate::fuel::{fuel_of, spend_fuel, task_force_attack_fuel, task_force_move_fuel};
use crate::sea::{contacts_at, reveal};
use crate::sea_battle::{PlannedSeaBattle, SeaBattleSetting, commit_sea_battle, plan_sea_battle};
use crate::sides::{active_side_id, opposing_side_id};
use crate::types::NavalAirOutcome;

/// The two playable sides as a player action sees them.
struct ActionSides {
    /// Side whose power acts.
    own: SideId,
    /// The other playable side, which defends and receives the reveals.
    opposing: SideId,
}

impl ActionSides {
    /// Reads both sides from the world.
    fn of(world: &WorldState) -> Result<Self, NavalAirError> {
        Ok(Self {
            own: active_side_id(world)?,
            opposing: opposing_side_id(world)?,
        })
    }

    /// Returns the setting of an engagement fought by a player action at `report_hex`.
    fn battle_setting(
        &self,
        world: &WorldState,
        all_ships_fire: bool,
        report_hex: HexId,
    ) -> SeaBattleSetting<'_> {
        SeaBattleSetting {
            context: DrawContext::of_action(world),
            phase_id: PHASE_NAVAL_COMBAT,
            all_ships_fire,
            report_hex,
            attacker_side: &self.own,
            defender_side: &self.opposing,
        }
    }
}

/// Returns the effective stats of the ships of a squadron.
fn stats_of(squadron: &Squadron) -> Vec<sim_core::EffectiveNavalStats> {
    squadron.ships.iter().map(|ship| ship.stats).collect()
}

/// Commits a planned engagement and returns it as the outcome of the action.
fn fight(
    world: &mut WorldState,
    battle: PlannedSeaBattle,
) -> Result<NavalAirOutcome, NavalAirError> {
    let report = commit_sea_battle(world, battle)?;
    Ok(NavalAirOutcome {
        events: Vec::new(),
        combat_reports: vec![report],
    })
}

/// Fields of a validated `AssembleTaskForce` action.
pub(crate) struct AssemblyOrder<'action> {
    /// Ships that form the Task Force.
    pub ship_ids: &'action [ShipId],
    /// Sea hex the Task Force forms in.
    pub sea_hex: HexCoord,
    /// Command node the Task Force reports to.
    pub command_node_id: &'action CommandNodeId,
    /// Nation that owns the Task Force.
    pub owner_nation: &'action NationId,
}

/// Plans the meeting engagement of a new Task Force with the hostile Task Forces that wait in
/// its sea hex, if there are any.
fn plan_blockade_battle(
    world: &WorldState,
    sides: &ActionSides,
    order: &AssemblyOrder<'_>,
    sea_hex: HexId,
) -> Result<Option<PlannedSeaBattle>, NavalAirError> {
    let blockaders = contacts_at(world, world.active_power(), sea_hex).hostile;
    if blockaders.is_empty() {
        return Ok(None);
    }
    let ship_ids: BTreeSet<ShipId> = order.ship_ids.iter().cloned().collect();
    let newcomer = Squadron::of_docked_ships(world, order.owner_nation, sea_hex, &ship_ids)?;
    let setting = sides.battle_setting(world, true, sea_hex);
    plan_sea_battle(world, &setting, vec![newcomer], &blockaders).map(Some)
}

/// Forms a Task Force, and fights a meeting engagement at distance `0` when hostile Task Forces
/// hold the sea hex.
///
/// # Errors
///
/// Returns `SimCoreError` when a mutator rejects a validated assembly.
pub(crate) fn assemble_task_force(
    world: &mut WorldState,
    order: &AssemblyOrder<'_>,
) -> Result<NavalAirOutcome, NavalAirError> {
    let sea_hex = world.hex_id(order.sea_hex).map_err(map_sim_error)?;
    let power = world.active_power().clone();
    let sides = ActionSides::of(world)?;
    let planned_battle = plan_blockade_battle(world, &sides, order, sea_hex)?;
    let fuel_before = fuel_of(world, &power)?.max(0);

    let task_force_id = world.allocate_task_force_id().map_err(map_sim_error)?;
    world
        .assemble_task_force(
            task_force_id.clone(),
            order.owner_nation.clone(),
            order.command_node_id.clone(),
            sea_hex,
            order.ship_ids,
        )
        .map_err(map_sim_error)?;
    world
        .set_task_force_mp_and_acted(&task_force_id, 0, true)
        .map_err(map_sim_error)?;
    let Some(mut battle) = planned_battle else {
        return Ok(NavalAirOutcome::default());
    };
    let mut attack_fuel = 0;
    for newcomer in &mut battle.attackers {
        newcomer.task_force_id = Some(task_force_id.clone());
        attack_fuel += task_force_attack_fuel(&stats_of(newcomer));
    }
    let affordable_fuel = attack_fuel.min(fuel_before);
    spend_fuel(world, &power, affordable_fuel)?;
    reveal(world, &sides.own, &[sea_hex])?;
    reveal(world, &sides.opposing, &[sea_hex])?;
    fight(world, battle)
}

/// Docks a Task Force in an adjacent friendly port.
///
/// # Errors
///
/// Returns `SimCoreError` when the mutator rejects a validated disbanding.
pub(crate) fn disband_task_force(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    port_hex: HexCoord,
) -> Result<NavalAirOutcome, NavalAirError> {
    let port = world.hex_id(port_hex).map_err(map_sim_error)?;
    world
        .disband_task_force(task_force_id, port)
        .map_err(map_sim_error)?;
    Ok(NavalAirOutcome::default())
}

/// How far a Task Force got along its path.
struct Voyage {
    /// Last hex entered, or the start hex.
    position: HexId,
    /// Steps sailed.
    steps: u8,
    /// Contact hex and its hostile Task Forces, when the voyage was halted.
    contact: Option<(HexId, Vec<TaskForceId>)>,
}

/// Walks the path and halts before the first hex that holds a hostile Task Force.
fn walk_path(world: &WorldState, start: HexId, path: &[HexCoord]) -> Result<Voyage, NavalAirError> {
    let power = world.active_power();
    let mut voyage = Voyage {
        position: start,
        steps: 0,
        contact: None,
    };
    for step in path {
        let next_hex = world.hex_id(*step).map_err(map_sim_error)?;
        let hostile = contacts_at(world, power, next_hex).hostile;
        if !hostile.is_empty() {
            voyage.contact = Some((next_hex, hostile));
            break;
        }
        voyage.position = next_hex;
        voyage.steps = voyage.steps.saturating_add(1);
    }
    Ok(voyage)
}

/// Sails a Task Force along its path, and fights a meeting engagement at distance `1` when a
/// hostile Task Force bars the way. A Task Force that survives the engagement beside a neutral
/// fleet it sailed up to also reports that contact.
///
/// # Errors
///
/// Returns `PreconditionFailed` when the Task Force is missing, and `SimCoreError` when a
/// mutator rejects a validated move.
pub(crate) fn move_task_force(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    path: &[HexCoord],
) -> Result<NavalAirOutcome, NavalAirError> {
    let mut squadron = Squadron::of_task_force(world, task_force_id)?;
    let voyage = walk_path(world, squadron.sea_hex, path)?;
    let stats = stats_of(&squadron);
    let move_fuel = task_force_move_fuel(&stats, voyage.steps);
    let power = world.active_power().clone();
    let Some((contact_hex, hostile)) = voyage.contact else {
        return finish_voyage(world, task_force_id, &voyage, move_fuel);
    };

    squadron.sea_hex = voyage.position;
    let sides = ActionSides::of(world)?;
    let setting = sides.battle_setting(world, true, contact_hex);
    let battle = plan_sea_battle(world, &setting, vec![squadron], &hostile)?;
    let fuel_left_after_move = fuel_of(world, &power)?.saturating_sub(move_fuel).max(0);
    let attack_fuel = task_force_attack_fuel(&stats).min(fuel_left_after_move);
    let halts_beside_neutral =
        voyage.steps > 0 && contacts_at(world, &power, voyage.position).has_neutral;

    spend_fuel(world, &power, move_fuel.saturating_add(attack_fuel))?;
    world
        .move_task_force(task_force_id, voyage.position, 0, true)
        .map_err(map_sim_error)?;
    reveal(world, &sides.own, &[contact_hex])?;
    reveal(world, &sides.opposing, &[voyage.position])?;
    let mut outcome = fight(world, battle)?;
    let is_afloat = world.entities().task_forces.contains_key(task_force_id);
    if halts_beside_neutral && is_afloat {
        let contact = meet_neutral_fleet(world, task_force_id, voyage.position, &sides.own)?;
        outcome.events.push(contact);
    }
    Ok(outcome)
}

/// Ends a move beside a neutral Task Force in `halted_hex`: the moving side sees the hex, and the
/// returned event reports the contact.
fn meet_neutral_fleet(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    halted_hex: HexId,
    own_side: &SideId,
) -> Result<AnnotatedDomainEvent, NavalAirError> {
    let halted_coordinate = world.hex_coord(halted_hex).map_err(map_sim_error)?;
    reveal(world, own_side, &[halted_hex])?;
    Ok(AnnotatedDomainEvent {
        event: DomainEvent::NonCombatSeaContact {
            task_force_id: task_force_id.clone(),
            halted_hex: halted_coordinate,
            neutral_hex: halted_coordinate,
        },
        attribution: EventAttribution {
            former_facility_owner_side: None,
            moving_entity_side: Some(own_side.clone()),
            contacted_entity_side: None,
        },
    })
}

/// Ends a voyage that met no hostile Task Force.
fn finish_voyage(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    voyage: &Voyage,
    move_fuel: i64,
) -> Result<NavalAirOutcome, NavalAirError> {
    let power = world.active_power().clone();
    let task_force = world
        .entities()
        .task_forces
        .get(task_force_id)
        .ok_or(NavalAirError::precondition("the task force does not exist"))?;
    let movement_points_left = task_force
        .movement_points_remaining
        .saturating_sub(voyage.steps);
    let has_acted = task_force.has_acted;
    let meets_neutral = contacts_at(world, &power, voyage.position).has_neutral;
    let own_side = active_side_id(world)?;

    spend_fuel(world, &power, move_fuel)?;
    world
        .move_task_force(
            task_force_id,
            voyage.position,
            movement_points_left,
            has_acted,
        )
        .map_err(map_sim_error)?;
    if !meets_neutral {
        return Ok(NavalAirOutcome::default());
    }
    let contact = meet_neutral_fleet(world, task_force_id, voyage.position, &own_side)?;
    Ok(NavalAirOutcome {
        events: vec![contact],
        combat_reports: Vec::new(),
    })
}

/// Attacks the hostile Task Forces in the target hex, or searches it when there are none. A search
/// and a long-range strike show the target hex to the attacking side; an attack at close range
/// shows the attacker's hex to the defending side.
///
/// # Errors
///
/// Returns `PreconditionFailed` when the Task Force is missing or the power cannot pay, and
/// `SimCoreError` when a mutator rejects a validated attack.
pub(crate) fn naval_attack(
    world: &mut WorldState,
    task_force_id: &TaskForceId,
    target_hex: HexCoord,
) -> Result<NavalAirOutcome, NavalAirError> {
    let target = world.hex_id(target_hex).map_err(map_sim_error)?;
    let power = world.active_power().clone();
    let squadron = Squadron::of_task_force(world, task_force_id)?;
    let attacker_hex = squadron.sea_hex;
    let attacker_coordinate = world.hex_coord(attacker_hex).map_err(map_sim_error)?;
    let is_close_range = hex_distance(attacker_coordinate, target_hex) <= 1;
    let attack_fuel = task_force_attack_fuel(&stats_of(&squadron));
    let hostile = contacts_at(world, &power, target).hostile;
    let sides = ActionSides::of(world)?;
    let planned_battle = if hostile.is_empty() {
        None
    } else {
        let setting = sides.battle_setting(world, is_close_range, target);
        Some(plan_sea_battle(world, &setting, vec![squadron], &hostile)?)
    };

    spend_fuel(world, &power, attack_fuel)?;
    world
        .set_task_force_mp_and_acted(task_force_id, 0, true)
        .map_err(map_sim_error)?;
    let Some(battle) = planned_battle else {
        reveal(world, &sides.own, &[target])?;
        return Ok(NavalAirOutcome::default());
    };
    if is_close_range {
        reveal(world, &sides.opposing, &[attacker_hex])?;
    } else {
        reveal(world, &sides.own, &[target])?;
    }
    fight(world, battle)
}

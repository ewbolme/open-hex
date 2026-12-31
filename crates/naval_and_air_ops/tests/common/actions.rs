//! Short constructors for the ten `NavalAirAction` variants.

use sim_core::{AirDirectiveKind, ConvoyMissionKind, HexCoord, NavalAirAction};

use super::scenario::{nation, slug};

/// Assembles UK ships from `port_hex` into `sea_hex` under the UK theater.
pub fn assemble(port_hex: HexCoord, ships: &[&str], sea_hex: HexCoord) -> NavalAirAction {
    NavalAirAction::AssembleTaskForce {
        port_hex,
        ship_ids: ships.iter().map(|ship| slug(ship)).collect(),
        sea_hex,
        command_node_id: slug("uk_theater"),
        owner_nation: nation("uk"),
    }
}

/// Docks a Task Force at `port_hex`.
pub fn disband(task_force: &str, port_hex: HexCoord) -> NavalAirAction {
    NavalAirAction::DisbandTaskForce {
        task_force_id: slug(task_force),
        port_hex,
    }
}

/// Sails a Task Force along `path`.
pub fn sail(task_force: &str, path: &[HexCoord]) -> NavalAirAction {
    NavalAirAction::MoveTaskForce {
        task_force_id: slug(task_force),
        path: path.to_vec(),
    }
}

/// Attacks the hostile fleet in `target_hex`.
pub fn naval_attack(task_force: &str, target_hex: HexCoord) -> NavalAirAction {
    NavalAirAction::NavalAttack {
        attacker_task_force_id: slug(task_force),
        target_hex,
    }
}

/// Loads a ground unit onto a Task Force.
pub fn embark(unit: &str, task_force: &str) -> NavalAirAction {
    NavalAirAction::EmbarkGroundUnit {
        unit_id: slug(unit),
        task_force_id: slug(task_force),
    }
}

/// Lands an embarked unit on a friendly coast.
pub fn disembark(unit: &str, task_force: &str, target_hex: HexCoord) -> NavalAirAction {
    NavalAirAction::DisembarkGroundUnit {
        task_force_id: slug(task_force),
        unit_id: slug(unit),
        target_hex,
    }
}

/// Lands an embarked unit on a hostile or unowned coast.
pub fn assault(unit: &str, task_force: &str, target_hex: HexCoord) -> NavalAirAction {
    NavalAirAction::AmphibiousAssault {
        task_force_id: slug(task_force),
        unit_id: slug(unit),
        target_hex,
    }
}

/// Sets or clears a Task Force's convoy mission.
pub fn convoy_mission(task_force: &str, route: &str, mission: ConvoyMissionKind) -> NavalAirAction {
    NavalAirAction::SetConvoyMission {
        task_force_id: slug(task_force),
        route_id: slug(route),
        mission,
    }
}

/// Moves an air wing to another airfield.
pub fn rebase(wing: &str, target_airfield_hex: HexCoord) -> NavalAirAction {
    NavalAirAction::RebaseAirWing {
        air_wing_id: slug(wing),
        target_airfield_hex,
    }
}

/// Gives an air wing a mission around `target_hex`.
pub fn air_mission(
    wing: &str,
    directive: AirDirectiveKind,
    target_hex: HexCoord,
    radius_hexes: u8,
) -> NavalAirAction {
    NavalAirAction::SetAirDirective {
        air_wing_id: slug(wing),
        directive,
        target_hex,
        radius_hexes,
    }
}

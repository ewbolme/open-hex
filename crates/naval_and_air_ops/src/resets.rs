//! Turn-start clean-up: expired missions and expired air interdiction (design section 2.2.2).

use sim_core::{HexId, MajorPowerId, NationId, PlayableSide, WorldState};

use crate::diplomacy::{controlling_power, is_active_nation, side_id_of, side_of_nation};
use crate::error::{NavalAirError, map_sim_error};
use crate::facts_world::hex_owner;

/// Returns `true` when `owner` is `power` or a minor nation it controls, capitulated or not.
fn belongs_to(world: &WorldState, owner: &NationId, power: &MajorPowerId) -> bool {
    controlling_power(world, owner).as_ref() == Some(power)
}

/// Clears every air directive and convoy mission of `power` and of the minor nations it
/// controls, and leaves readiness unchanged.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when `power` is not a major power of the
/// scenario, and `SimCoreError` when a mutator rejects a write.
pub(crate) fn expire_missions(
    world: &mut WorldState,
    power: &MajorPowerId,
) -> Result<(), NavalAirError> {
    if !world.diplomacy_weather().major_powers.contains_key(power) {
        return Err(NavalAirError::precondition(
            "the major power does not exist",
        ));
    }
    let entities = world.entities();
    let wings_on_mission: Vec<_> = entities
        .air_wings
        .iter()
        .filter(|(_, wing)| {
            wing.directive.is_some() && belongs_to(world, &wing.owner_nation, power)
        })
        .map(|(air_wing_id, wing)| (air_wing_id.clone(), wing.has_acted))
        .collect();
    let task_forces_on_mission: Vec<_> = entities
        .task_forces
        .iter()
        .filter(|(_, task_force)| {
            task_force.convoy_mission.is_some()
                && belongs_to(world, &task_force.owner_nation, power)
        })
        .map(|(task_force_id, _)| task_force_id.clone())
        .collect();
    for (air_wing_id, has_acted) in wings_on_mission {
        world
            .set_air_wing_directive(&air_wing_id, None, has_acted)
            .map_err(map_sim_error)?;
    }
    for task_force_id in task_forces_on_mission {
        world
            .set_task_force_convoy_mission(&task_force_id, None)
            .map_err(map_sim_error)?;
    }
    Ok(())
}

/// Sets `air_interdiction` to zero on every land hex that no active nation of `starting_side`
/// owns: the interdiction that side inflicted during its last half.
///
/// # Errors
///
/// Returns `SimCoreError` when a mutator rejects a write.
pub(crate) fn expire_interdiction(
    world: &mut WorldState,
    starting_side: PlayableSide,
) -> Result<(), NavalAirError> {
    let own_side = side_id_of(world.static_scenario(), starting_side);
    let mut expired_hexes = Vec::new();
    for (index, hex_state) in world.hexes().iter().enumerate() {
        if hex_state.air_interdiction == 0 {
            continue;
        }
        let hex = u32::try_from(index)
            .map(HexId)
            .map_err(|_| NavalAirError::overflow("a hex index left its integer range"))?;
        let is_own_land = hex_owner(world, hex).is_some_and(|owner| {
            is_active_nation(world, &owner) && side_of_nation(world, &owner) == own_side
        });
        if !is_own_land {
            expired_hexes.push(hex);
        }
    }
    for hex in expired_hexes {
        world
            .set_hex_air_interdiction(hex, 0)
            .map_err(map_sim_error)?;
    }
    Ok(())
}

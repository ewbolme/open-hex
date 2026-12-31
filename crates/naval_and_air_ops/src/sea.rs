//! What a power meets in a sea hex, and what it lets a side see.

use fog_of_war::apply_recon_sweep;
use sim_core::{HexId, MajorPowerId, SideId, TaskForceId, WorldState};

use crate::diplomacy::{Stance, stance};
use crate::error::{NavalAirError, map_fow_error};

/// The Task Forces in one sea hex that are not friendly to a power.
#[derive(Debug, Clone, Default)]
pub(crate) struct SeaContacts {
    /// Hostile Task Forces in identifier order.
    pub hostile: Vec<TaskForceId>,
    /// Whether a Task Force that is neither hostile nor friendly is present.
    pub has_neutral: bool,
}

/// Sorts the Task Forces in `hex` by their stance toward `power`.
pub(crate) fn contacts_at(world: &WorldState, power: &MajorPowerId, hex: HexId) -> SeaContacts {
    let mut contacts = SeaContacts::default();
    for (task_force_id, task_force) in &world.entities().task_forces {
        if task_force.sea_hex != hex {
            continue;
        }
        match stance(world, power, &task_force.owner_nation) {
            Stance::Hostile => contacts.hostile.push(task_force_id.clone()),
            Stance::Neutral => contacts.has_neutral = true,
            Stance::Friendly => {}
        }
    }
    contacts
}

/// Lets `side_id` see `hexes` until its transient reveals are next cleared.
///
/// # Errors
///
/// Returns the `fog_of_war` error when the side cannot view the map.
pub(crate) fn reveal(
    world: &mut WorldState,
    side_id: &SideId,
    hexes: &[HexId],
) -> Result<(), NavalAirError> {
    apply_recon_sweep(world, side_id, hexes)
        .map(|_| ())
        .map_err(map_fow_error)
}

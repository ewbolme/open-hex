//! Rule 2: reinforcement and repair of weak forces.

use crate::error::StandardAiError;
use crate::tuning::{MAX_UPKEEP_CANDIDATES, UPKEEP_STRENGTH_THRESHOLD_PERCENT};

use super::cost::Cost;
use super::maintenance::MaintainableForce;
use super::spending::Spending;

/// Chooses the forces below the strength threshold to restore, weakest first and ties by identifier,
/// and pays for them. A force that is too costly is passed over for the next one.
pub(super) fn choose_forces<'list, 'a>(
    forces: &'list [MaintainableForce<'a>],
    spending: &mut Spending,
) -> Result<Vec<&'list MaintainableForce<'a>>, StandardAiError> {
    let mut weak_forces: Vec<&MaintainableForce<'a>> = forces
        .iter()
        .filter(|force| u32::from(force.strength_bps) < UPKEEP_STRENGTH_THRESHOLD_PERCENT * 100)
        .collect();
    weak_forces.sort_by_key(|force| (force.strength_bps, force.name()));

    let mut chosen_forces = Vec::new();
    for force in weak_forces {
        if chosen_forces.len() == MAX_UPKEEP_CANDIDATES {
            break;
        }
        if spending.try_pay(&Cost::of_restoring(&force.unit_type, force.strength_bps)?) {
            chosen_forces.push(force);
        }
    }
    Ok(chosen_forces)
}

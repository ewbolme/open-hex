//! The staff role that commands a theatre, or a stand-in for a theatre without commander.

use std::collections::BTreeMap;

use sim_core::{CommandNodeId, MajorPowerId, RoleArchetype, RoleBindingDef, RoleId, RoleTopology};

use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;

/// Letters of a command node that a numbered stand-in keeps, so that it stays a valid identifier.
const KEPT_NODE_LETTERS: usize = 40;

/// Returns the role bound as commander of `theater` or, when there is none, an identifier derived
/// from the command node that is no role of `power`.
pub(crate) fn commander_role(
    role_topology: &RoleTopology,
    power: &MajorPowerId,
    theater: &CommandNodeId,
) -> Result<RoleId, StandardAiError> {
    let no_roles = BTreeMap::new();
    let power_topology = role_topology.major_powers.get(power);
    let roles = power_topology.map_or(&no_roles, |topology| &topology.roles);
    let bound_role = roles.iter().find(|(_, binding)| {
        binding.archetype == RoleArchetype::TheaterBranchCommander
            && binding.command_node_id == *theater
    });
    match bound_role {
        Some((role_id, _)) => Ok(role_id.clone()),
        None => derived_role(roles, theater).ok_or_else(|| {
            failure(
                StandardAiErrorCode::EngineFault,
                format!("no role identifier can be derived for the theatre {theater}"),
            )
        }),
    }
}

/// Derives a role identifier from `theater` that is not among `roles`: the text of the command node
/// itself or, when a role already has that name, the first free numbered variant.
fn derived_role(
    roles: &BTreeMap<RoleId, RoleBindingDef>,
    theater: &CommandNodeId,
) -> Option<RoleId> {
    let node_start: String = theater.as_str().chars().take(KEPT_NODE_LETTERS).collect();
    let numbered_variants =
        (0..=roles.len()).map(|number| format!("unbound_{number}_{node_start}"));
    std::iter::once(theater.as_str().to_owned())
        .chain(numbered_variants)
        .filter_map(|name| RoleId::new(name).ok())
        .find(|role_id| !roles.contains_key(role_id))
}

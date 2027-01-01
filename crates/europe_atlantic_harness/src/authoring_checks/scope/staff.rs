//! The staff cycle and the staff roles of each major power.

use scenario_schema::{
    CommandNodeId, CommandNodeKind, RoleArchetype, ScenarioBundle, StaffStagePhase,
};

use super::super::Fault;
use super::roster::MAJOR_POWERS;

/// Phases of the staff cycle as the pack writes them.
const STAFF_PHASES: [(StaffStagePhase, &str); 3] = [
    (StaffStagePhase::Report, "report"),
    (StaffStagePhase::Strategic, "strategic"),
    (StaffStagePhase::Operational, "operational"),
];

/// National staff roles as the pack writes them.
const NATIONAL_ROLES: [(RoleArchetype, &str); 3] = [
    (RoleArchetype::CivilianLeadership, "civilian_leadership"),
    (RoleArchetype::IntelligenceOffice, "intelligence_office"),
    (RoleArchetype::HighCommand, "high_command"),
];

/// Finds phases without a stage and powers without a complete staff.
pub(super) fn find_faults(bundle: &ScenarioBundle) -> Vec<Fault> {
    let mut faults = find_missing_phases(bundle);
    for power in &MAJOR_POWERS {
        faults.extend(find_missing_roles(bundle, power.identifier));
        faults.extend(find_commander_mismatch(bundle, power.identifier));
    }
    faults
}

/// Finds the phases that have no stage in the staff cycle.
fn find_missing_phases(bundle: &ScenarioBundle) -> Vec<Fault> {
    let has_stage = |phase| {
        let mut stages = bundle.roles.staff_cycle.iter();
        stages.any(|stage| stage.phase == phase)
    };
    STAFF_PHASES
        .iter()
        .filter(|(phase, _)| !has_stage(*phase))
        .map(|(_, name)| {
            Fault::new(
                *name,
                "the staff cycle has no stage of this phase; add one to data/roles.toml",
            )
        })
        .collect()
}

/// Lists the command nodes that a power's roles of one archetype are bound to, sorted.
fn nodes_of_role<'pack>(
    bundle: &'pack ScenarioBundle,
    power: &str,
    archetype: RoleArchetype,
) -> Vec<&'pack CommandNodeId> {
    let roles = bundle.roles.power_roles.get(power).into_iter().flatten();
    let mut nodes: Vec<&CommandNodeId> = roles
        .filter(|(_, role)| role.archetype == archetype)
        .map(|(_, role)| &role.command_node_id)
        .collect();
    nodes.sort();
    nodes
}

/// Finds the national roles that a power does not fill.
fn find_missing_roles(bundle: &ScenarioBundle, power: &str) -> Vec<Fault> {
    NATIONAL_ROLES
        .iter()
        .filter(|(archetype, _)| nodes_of_role(bundle, power, *archetype).is_empty())
        .map(|(_, name)| {
            Fault::new(
                format!("{power}: {name}"),
                "the power does not fill this staff role; add it to data/roles.toml",
            )
        })
        .collect()
}

/// Reports a power whose theatre commanders do not match its theatres one to one.
fn find_commander_mismatch(bundle: &ScenarioBundle, power: &str) -> Option<Fault> {
    let commanded_theatres = nodes_of_role(bundle, power, RoleArchetype::TheaterBranchCommander);
    let theatres = bundle.oob.command_nodes.iter().filter(|(_, node)| {
        node.major_power_id.as_str() == power && node.kind == CommandNodeKind::TheaterBranchCommand
    });
    let has_one_commander_each = theatres.map(|(theatre, _)| theatre).eq(commanded_theatres);
    (!has_one_commander_each).then(|| {
        Fault::new(
            format!("{power}: theater_branch_commander"),
            "the power needs exactly one theatre commander for each of its theatres; \
             correct data/roles.toml",
        )
    })
}

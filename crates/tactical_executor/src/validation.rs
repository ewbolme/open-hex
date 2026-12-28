//! Rust-side `RoleTopology` and `FowView` command-subtree ownership validation and domain-isolated
//! `FallbackPolicy` (`design.md` §2.3.1, `CINV-4`, `CINV-6`).

mod air;
mod ground;
mod naval;

use std::collections::BTreeSet;

use fog_of_war::FowView;
use sim_core::{
    CommandNodeId, CommandNodeKind, CommandNodeState, DiplomaticStatusView, HexId, MajorPowerId,
    NationId, PowerRoleTopology, RoleArchetype, RoleId, RoleTopology, StaticScenario,
    can_share_friendly_access, odd_q_neighbors,
};

use crate::dto::{
    AirDirectivePlan, DegradedObjectiveNote, FallbackPolicyMode, NavalMissionPlan, OperationalPlan,
    TacticalDomain, TacticalExecuteRequest, TheaterPlanBundle,
};
use crate::error::{TacticalError, TacticalErrorCode};
use crate::{MAX_PLAN_NOTES_BYTES, MAX_PLAN_OBJECTIVES};

use self::air::sanitize_air_plan;
use self::ground::sanitize_operational_plan;
use self::naval::sanitize_naval_plan;

/// Sanitized theater plan bundle and fallback diagnostics produced by [`validate_theater_plan_bundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedTheaterPlan {
    /// Sanitized ground operational plan, or `None` when intentionally absent or fallen back to Hold.
    pub operational: Option<OperationalPlan>,
    /// Sanitized air directive plan, or `None` when intentionally absent or fallen back to no-op.
    pub air: Option<AirDirectivePlan>,
    /// Sanitized naval mission plan, or `None` when intentionally absent or fallen back to no-op.
    pub naval: Option<NavalMissionPlan>,
    /// `true` iff ground fallback resolved to stationary `Hold` entrenchment.
    pub ground_hold_fallback: bool,
    /// `true` iff any domain activated `FallbackPolicy`.
    pub fallback_used: bool,
    /// Diagnostics recording every degraded objective or rejected sub-plan.
    pub degraded_objectives: Vec<DegradedObjectiveNote>,
}

/// Original submitted-plan provenance retained internally per surviving objective so Phases A–D
/// emit exact original `objective_index` and `from_prior_plan` metadata (`design.md` §2.3.3 #2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ObjectiveOrigin {
    /// Tactical domain owning the objective.
    pub(crate) domain: TacticalDomain,
    /// Original 0-based index in the submitted (or prior) sub-plan.
    pub(crate) objective_index: u32,
    /// `true` when this surviving objective originated from `prior_plan`.
    pub(crate) from_prior_plan: bool,
}

/// Internal validated plan bundle pairing [`ValidatedTheaterPlan`] with subtree nodes and
/// surviving-objective origin tracking for `DeterministicTacticalExecutor`.
#[derive(Debug, Clone)]
pub(crate) struct ValidatedTheaterPlanInternal {
    /// Public validated plan DTO.
    pub(crate) public_plan: ValidatedTheaterPlan,
    /// Authorized `theater_command_id` plus its qualifying active `FieldHq` children.
    pub(crate) subtree_nodes: BTreeSet<CommandNodeId>,
    /// Original indices aligned 1:1 with `public_plan.operational.objectives`.
    pub(crate) ground_origins: Vec<ObjectiveOrigin>,
    /// Original indices aligned 1:1 with `public_plan.air.directives`.
    pub(crate) air_origins: Vec<ObjectiveOrigin>,
    /// Original indices aligned 1:1 with `public_plan.naval.missions`.
    pub(crate) naval_origins: Vec<ObjectiveOrigin>,
}

/// Expected sub-plan ownership header derived from the validated root request and view.
pub(super) struct SubPlanHeader<'a> {
    /// Authorized active major power identifier.
    pub(super) major_power_id: &'a MajorPowerId,
    /// Authorized `TheaterBranchCommand` identifier.
    pub(super) theater_command_id: &'a CommandNodeId,
    /// Authorized staff role identifier.
    pub(super) role_id: &'a RoleId,
    /// Current 1-based campaign turn number in `FowView`.
    pub(super) current_turn: u32,
}

/// Returns `true` iff `nation` is spawned, non-capitulated, and controlled by `active_power`.
pub(crate) fn is_nation_controlled_by_power(
    view: &FowView,
    nation: &NationId,
    active_power: &MajorPowerId,
) -> bool {
    view.nation_diplomatic_status(nation).is_some_and(|status| {
        status.spawned
            && !status.capitulated
            && status.controlling_major_power.as_ref() == Some(active_power)
    })
}

/// Returns `true` iff `hex_id` is owned by a nation granting friendly diplomatic access to `active_power`.
pub(crate) fn has_friendly_access_hex(
    view: &FowView,
    active_power: &MajorPowerId,
    hex_id: HexId,
) -> bool {
    view.hex_owner(hex_id).is_some_and(|owner_nation| {
        can_share_friendly_access(view, active_power, owner_nation).unwrap_or(false)
    })
}

/// Returns `true` iff `hex_id` is an in-bounds land hex adjacent to at least one sea hex (including ports).
pub(crate) fn is_coastal_land_hex(scenario: &StaticScenario, hex_id: HexId) -> bool {
    let Ok(static_hex) = scenario.static_hex(hex_id) else {
        return false;
    };
    if !static_hex.terrain.is_land() {
        return false;
    }
    let Ok(coord) = scenario.hex_coord(hex_id) else {
        return false;
    };
    odd_q_neighbors(coord, scenario.map_width(), scenario.map_height()).any(
        |(_, neighbor_coord)| {
            scenario
                .hex_id(neighbor_coord)
                .ok()
                .and_then(|neighbor_id| scenario.static_hex(neighbor_id).ok())
                .is_some_and(|neighbor_hex| neighbor_hex.terrain.is_sea())
        },
    )
}

/// Submitted sub-plan metadata checked against [`SubPlanHeader`].
pub(super) struct SubmittedSubPlanHeader<'a> {
    /// Submitted major power identifier.
    pub(super) major_power_id: &'a MajorPowerId,
    /// Submitted theater command identifier.
    pub(super) theater_command_id: &'a CommandNodeId,
    /// Submitted role identifier.
    pub(super) role_id: &'a RoleId,
    /// Submitted 1-based campaign turn.
    pub(super) turn: u32,
    /// Number of submitted objectives, directives, or missions.
    pub(super) item_count: usize,
    /// Optional notes payload checked against [`MAX_PLAN_NOTES_BYTES`].
    pub(super) notes: Option<&'a str>,
    /// `true` iff validating a fallback `prior_plan` sub-plan.
    pub(super) from_prior_plan: bool,
}

/// Checks sub-plan header ownership, turn bounds, item count cap, and UTF-8 byte notes ceiling.
pub(super) fn validate_subplan_header(
    expected: &SubPlanHeader<'_>,
    submitted: &SubmittedSubPlanHeader<'_>,
) -> bool {
    let turn_valid = if submitted.from_prior_plan {
        submitted.turn >= 1 && submitted.turn <= expected.current_turn
    } else {
        submitted.turn == expected.current_turn
    };
    submitted.major_power_id == expected.major_power_id
        && submitted.theater_command_id == expected.theater_command_id
        && submitted.role_id == expected.role_id
        && turn_valid
        && submitted.item_count <= MAX_PLAN_OBJECTIVES
        && submitted
            .notes
            .is_none_or(|text| text.len() <= MAX_PLAN_NOTES_BYTES)
}

/// Constructs an [`TacticalErrorCode::InvalidScope`] error with a static diagnostic message.
fn invalid_scope(message: &'static str) -> TacticalError {
    TacticalError::new(TacticalErrorCode::InvalidScope, message)
}

/// Enforces `REV-092` `TheaterBranchCommander` role bijection and per-power sparse `RoleId` scoping.
fn validate_theater_role_binding(
    power_topology: &PowerRoleTopology,
    request: &TacticalExecuteRequest,
) -> Result<(), TacticalError> {
    let bound_roles: Vec<&RoleId> = power_topology
        .roles
        .iter()
        .filter(|(_, binding)| {
            binding.archetype == RoleArchetype::TheaterBranchCommander
                && binding.command_node_id == request.theater_command_id
        })
        .map(|(role_id, _)| role_id)
        .collect();
    match bound_roles.as_slice() {
        [bound_role] if *bound_role == &request.role_id => Ok(()),
        [_] => Err(invalid_scope(
            "request role_id does not match TheaterBranchCommander RoleTopology binding",
        )),
        [] if !power_topology.roles.contains_key(&request.role_id) => Ok(()),
        [] => Err(invalid_scope(
            "sparse theater role_id collides with another role bound for this major power",
        )),
        _ => Err(invalid_scope(
            "ambiguous multiple TheaterBranchCommander bindings for theater command node",
        )),
    }
}

/// Validates campaign status, active power, viewing side, theater command node, and role authority.
fn validate_root_authority<'a>(
    view: &'a FowView,
    role_topology: &RoleTopology,
    request: &TacticalExecuteRequest,
) -> Result<&'a CommandNodeState, TacticalError> {
    if view.victor.is_some() {
        return Err(TacticalError::new(
            TacticalErrorCode::MatchEnded,
            "cannot validate or execute theater plans after campaign victory",
        ));
    }
    if request.major_power_id != view.active_power {
        return Err(invalid_scope(
            "request major_power_id does not match active power",
        ));
    }

    let power_view = view
        .diplomacy
        .major_powers
        .get(&request.major_power_id)
        .ok_or_else(|| invalid_scope("request major_power_id is absent from diplomatic view"))?;
    let active_nation = NationId::Major {
        id: request.major_power_id.clone(),
    };
    let active_status_ok = view
        .nation_diplomatic_status(&active_nation)
        .is_some_and(|status| status.spawned && !status.capitulated);
    if power_view.capitulated || !active_status_ok || power_view.side_id != view.viewing_side {
        return Err(invalid_scope(
            "request major power is inactive, capitulated, or mismatches viewing side",
        ));
    }

    let power_topology = role_topology
        .major_powers
        .get(&request.major_power_id)
        .ok_or_else(|| invalid_scope("request major_power_id is absent from RoleTopology"))?;
    if power_topology.side_id != view.viewing_side {
        return Err(invalid_scope(
            "RoleTopology major power side_id mismatches viewing side",
        ));
    }

    let theater_node = view
        .friendly_command_nodes
        .get(&request.theater_command_id)
        .ok_or_else(|| {
            invalid_scope("request theater_command_id does not exist in friendly command nodes")
        })?;
    if theater_node.major_power_id != request.major_power_id
        || !matches!(theater_node.kind, CommandNodeKind::TheaterBranchCommand)
    {
        return Err(invalid_scope(
            "request theater_command_id must be a same-power TheaterBranchCommand",
        ));
    }

    validate_theater_role_binding(power_topology, request)?;
    Ok(theater_node)
}

/// Verifies `theater_command_id`'s ancestor chain is acyclic and stays within `active_power`.
fn validate_theater_ancestors(
    view: &FowView,
    theater_command_id: &CommandNodeId,
    theater_node: &CommandNodeState,
    active_power: &MajorPowerId,
) -> Result<(), TacticalError> {
    let mut visited = BTreeSet::from([theater_command_id.clone()]);
    let mut ancestor_cursor = theater_node.parent.as_ref();
    while let Some(parent_id) = ancestor_cursor {
        if !visited.insert(parent_id.clone()) {
            return Err(invalid_scope(
                "cycle detected in theater command node ancestor chain",
            ));
        }
        let parent_node = view.friendly_command_nodes.get(parent_id).ok_or_else(|| {
            invalid_scope("theater command node references missing parent command node")
        })?;
        if &parent_node.major_power_id != active_power {
            return Err(invalid_scope(
                "theater command node ancestor chain crosses major power boundary",
            ));
        }
        ancestor_cursor = parent_node.parent.as_ref();
    }
    Ok(())
}

/// Discovers qualifying same-power `FieldHq` descendants whose ancestor chains reach `theater_command_id`.
fn collect_subtree_field_hqs(
    view: &FowView,
    theater_command_id: &CommandNodeId,
    active_power: &MajorPowerId,
) -> Result<BTreeSet<CommandNodeId>, TacticalError> {
    let mut subtree_nodes = BTreeSet::from([theater_command_id.clone()]);
    for (node_id, node) in &view.friendly_command_nodes {
        if &node.major_power_id != active_power
            || !matches!(node.kind, CommandNodeKind::FieldHq { .. })
        {
            continue;
        }
        let mut visited = BTreeSet::from([node_id.clone()]);
        let mut cursor = node.parent.as_ref();
        let mut reaches_theater = false;
        while let Some(parent_id) = cursor {
            if !visited.insert(parent_id.clone()) {
                return Err(invalid_scope(
                    "cycle detected in active major power FieldHq ancestor chain",
                ));
            }
            let parent_node = view.friendly_command_nodes.get(parent_id).ok_or_else(|| {
                invalid_scope("active major power FieldHq references missing parent command node")
            })?;
            if &parent_node.major_power_id != active_power {
                return Err(invalid_scope(
                    "active major power FieldHq ancestor chain crosses major power boundary",
                ));
            }
            if parent_id == theater_command_id {
                reaches_theater = true;
                break;
            }
            cursor = parent_node.parent.as_ref();
        }
        if reaches_theater {
            subtree_nodes.insert(node_id.clone());
        }
    }
    Ok(subtree_nodes)
}

/// Validates root scope (`victor`, `active_power`, `viewing_side`, `RoleTopology` binding) and
/// derives the cycle-guarded active-power command subtree (`design.md` §2.3.1 #1–#2).
fn validate_root_scope_and_subtree(
    view: &FowView,
    role_topology: &RoleTopology,
    request: &TacticalExecuteRequest,
) -> Result<BTreeSet<CommandNodeId>, TacticalError> {
    let theater_node = validate_root_authority(view, role_topology, request)?;
    validate_theater_ancestors(
        view,
        &request.theater_command_id,
        theater_node,
        &request.major_power_id,
    )?;
    collect_subtree_field_hqs(view, &request.theater_command_id, &request.major_power_id)
}

/// Normalized sanitization outcome shared across operational, air, and naval fallback resolution.
struct DomainSanitizationOutcome<Plan> {
    /// Sanitized domain sub-plan when fallback was not triggered.
    plan: Option<Plan>,
    /// Original objective origins aligned 1:1 with surviving entries in `plan`.
    origins: Vec<ObjectiveOrigin>,
    /// Degraded notes emitted while sanitizing this sub-plan.
    notes: Vec<DegradedObjectiveNote>,
    /// `true` iff this sub-plan failed header checks or degraded completely.
    needs_fallback: bool,
}

/// Resolved domain plan, objective origins, and fallback flags produced by [`resolve_domain_with_fallback`].
struct ResolvedDomainPlan<Plan> {
    /// Surviving current or prior domain sub-plan, or `None` when absent or fallen back.
    plan: Option<Plan>,
    /// Original objective origins aligned 1:1 with surviving entries in `plan`.
    origins: Vec<ObjectiveOrigin>,
    /// `true` iff fallback activated and no prior sub-plan survived (Hold / no-op).
    fell_back_to_default: bool,
    /// `true` iff domain fallback activated via either `RepeatPriorPlan` or default Hold / no-op.
    fallback_used: bool,
}

/// Resolves one domain's current sub-plan and optional `RepeatPriorPlan` fallback identically
/// across operational, air, and naval plans.
fn resolve_domain_with_fallback<Plan, SelectPlan, SanitizePlan>(
    request: &TacticalExecuteRequest,
    select_plan: SelectPlan,
    mut sanitize_plan: SanitizePlan,
    degraded_objectives: &mut Vec<DegradedObjectiveNote>,
) -> ResolvedDomainPlan<Plan>
where
    SelectPlan: Fn(&TheaterPlanBundle) -> Option<&Plan>,
    SanitizePlan: FnMut(&Plan, bool) -> DomainSanitizationOutcome<Plan>,
{
    let current_needs_fallback = match &request.plan {
        None => true,
        Some(bundle) => match select_plan(bundle) {
            None => {
                return ResolvedDomainPlan {
                    plan: None,
                    origins: Vec::new(),
                    fell_back_to_default: false,
                    fallback_used: false,
                };
            }
            Some(current_plan) => {
                let sanitized = sanitize_plan(current_plan, false);
                degraded_objectives.extend(sanitized.notes);
                if !sanitized.needs_fallback {
                    return ResolvedDomainPlan {
                        plan: sanitized.plan,
                        origins: sanitized.origins,
                        fell_back_to_default: false,
                        fallback_used: false,
                    };
                }
                true
            }
        },
    };

    if current_needs_fallback
        && request.fallback_mode == FallbackPolicyMode::RepeatPriorPlan
        && let Some(prior_bundle) = &request.prior_plan
        && let Some(prior_plan) = select_plan(prior_bundle)
    {
        let sanitized_prior = sanitize_plan(prior_plan, true);
        degraded_objectives.extend(sanitized_prior.notes);
        if !sanitized_prior.needs_fallback {
            return ResolvedDomainPlan {
                plan: sanitized_prior.plan,
                origins: sanitized_prior.origins,
                fell_back_to_default: false,
                fallback_used: true,
            };
        }
    }

    ResolvedDomainPlan {
        plan: None,
        origins: Vec::new(),
        fell_back_to_default: true,
        fallback_used: true,
    }
}

/// Evaluates operational-domain sanitization and fallback resolution.
fn resolve_operational_domain(
    view: &FowView,
    scenario: &StaticScenario,
    header: &SubPlanHeader<'_>,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    request: &TacticalExecuteRequest,
    degraded_objectives: &mut Vec<DegradedObjectiveNote>,
) -> (Option<OperationalPlan>, Vec<ObjectiveOrigin>, bool, bool) {
    let resolved = resolve_domain_with_fallback(
        request,
        |bundle| bundle.operational.as_ref(),
        |plan, from_prior_plan| {
            let sanitized = sanitize_operational_plan(
                view,
                scenario,
                header,
                subtree_nodes,
                plan,
                from_prior_plan,
            );
            DomainSanitizationOutcome {
                plan: sanitized.plan,
                origins: sanitized.origins,
                notes: sanitized.notes,
                needs_fallback: sanitized.needs_fallback,
            }
        },
        degraded_objectives,
    );
    (
        resolved.plan,
        resolved.origins,
        resolved.fell_back_to_default,
        resolved.fallback_used,
    )
}

/// Evaluates air-domain sanitization and fallback resolution.
fn resolve_air_domain(
    view: &FowView,
    scenario: &StaticScenario,
    header: &SubPlanHeader<'_>,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    request: &TacticalExecuteRequest,
    degraded_objectives: &mut Vec<DegradedObjectiveNote>,
) -> (Option<AirDirectivePlan>, Vec<ObjectiveOrigin>, bool) {
    let resolved = resolve_domain_with_fallback(
        request,
        |bundle| bundle.air.as_ref(),
        |plan, from_prior_plan| {
            let sanitized =
                sanitize_air_plan(view, scenario, header, subtree_nodes, plan, from_prior_plan);
            DomainSanitizationOutcome {
                plan: sanitized.plan,
                origins: sanitized.origins,
                notes: sanitized.notes,
                needs_fallback: sanitized.needs_fallback,
            }
        },
        degraded_objectives,
    );
    (resolved.plan, resolved.origins, resolved.fallback_used)
}

/// Evaluates naval-domain sanitization and fallback resolution.
fn resolve_naval_domain(
    view: &FowView,
    scenario: &StaticScenario,
    header: &SubPlanHeader<'_>,
    subtree_nodes: &BTreeSet<CommandNodeId>,
    request: &TacticalExecuteRequest,
    degraded_objectives: &mut Vec<DegradedObjectiveNote>,
) -> (Option<NavalMissionPlan>, Vec<ObjectiveOrigin>, bool) {
    let resolved = resolve_domain_with_fallback(
        request,
        |bundle| bundle.naval.as_ref(),
        |plan, from_prior_plan| {
            let sanitized =
                sanitize_naval_plan(view, scenario, header, subtree_nodes, plan, from_prior_plan);
            DomainSanitizationOutcome {
                plan: sanitized.plan,
                origins: sanitized.origins,
                notes: sanitized.notes,
                needs_fallback: sanitized.needs_fallback,
            }
        },
        degraded_objectives,
    );
    (resolved.plan, resolved.origins, resolved.fallback_used)
}

/// Internal entry point returning both [`ValidatedTheaterPlan`] and per-objective provenance for
/// `DeterministicTacticalExecutor`.
pub(crate) fn validate_theater_plan_bundle_internal(
    view: &FowView,
    scenario: &StaticScenario,
    role_topology: &RoleTopology,
    request: &TacticalExecuteRequest,
) -> Result<ValidatedTheaterPlanInternal, TacticalError> {
    let subtree_nodes = validate_root_scope_and_subtree(view, role_topology, request)?;
    let header = SubPlanHeader {
        major_power_id: &request.major_power_id,
        theater_command_id: &request.theater_command_id,
        role_id: &request.role_id,
        current_turn: view.turn,
    };

    let mut degraded_objectives = Vec::new();
    let (operational, ground_origins, ground_hold_fallback, ground_fallback) =
        resolve_operational_domain(
            view,
            scenario,
            &header,
            &subtree_nodes,
            request,
            &mut degraded_objectives,
        );
    let (air, air_origins, air_fallback) = resolve_air_domain(
        view,
        scenario,
        &header,
        &subtree_nodes,
        request,
        &mut degraded_objectives,
    );
    let (naval, naval_origins, naval_fallback) = resolve_naval_domain(
        view,
        scenario,
        &header,
        &subtree_nodes,
        request,
        &mut degraded_objectives,
    );

    let fallback_used = request.plan.is_none() || ground_fallback || air_fallback || naval_fallback;

    Ok(ValidatedTheaterPlanInternal {
        public_plan: ValidatedTheaterPlan {
            operational,
            air,
            naval,
            ground_hold_fallback,
            fallback_used,
            degraded_objectives,
        },
        subtree_nodes,
        ground_origins,
        air_origins,
        naval_origins,
    })
}

/// Validates root scope, `RoleTopology`, cycle-guarded command-subtree ownership, spatial rules,
/// and domain-isolated `FallbackPolicy` for `request` strictly over `view` and `scenario`.
///
/// # Errors
///
/// Returns [`TacticalErrorCode::MatchEnded`] when `view.victor.is_some()`, or
/// [`TacticalErrorCode::InvalidScope`] when root power, side, role binding, or command-tree
/// checks fail.
pub fn validate_theater_plan_bundle(
    view: &FowView,
    scenario: &StaticScenario,
    role_topology: &RoleTopology,
    request: &TacticalExecuteRequest,
) -> Result<ValidatedTheaterPlan, TacticalError> {
    validate_theater_plan_bundle_internal(view, scenario, role_topology, request)
        .map(|internal| internal.public_plan)
}

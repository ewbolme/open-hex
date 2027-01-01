//! Calls of the planners on a running game and short readers of what they return.

use fog_of_war::{FowView, SimulationEngine};
use sim_core::{
    CampaignAction, CommandNodeId, EconomyAction, GroundAction, HexCoord, NationId, TurnAction,
    UnitId,
};
use standard_ai::{
    PlannerInput, TheaterDirective, TheaterDirectivePlan, TheaterOrders, TurnOptions,
    plan_strategic_turn, plan_theater, plan_theater_directives,
};
use tactical_executor::{GroundObjective, OperationalPosture};
use turn_engine::{ReplayStep, TurnEngine};

use super::scenario::{MATCH_SEED, UK_MAIN, commander_role, slug};

/// Most production orders in one plan (design §2.3.1, the limits below the rules).
pub const MAX_PRODUCTION_CANDIDATES: usize = 24;

/// Builds the input for the active power, without prior standing orders.
pub fn planner_input(engine: &TurnEngine) -> PlannerInput<'_> {
    PlannerInput {
        view: engine
            .active_fow_view()
            .expect("fixture: the active side has a view"),
        scenario: engine.static_scenario(),
        role_topology: engine.role_topology(),
        major_power_id: engine.active_power(),
        match_seed: MATCH_SEED,
        prior_standing_orders: None,
    }
}

/// Builds the options of a turn without prior standing orders.
pub fn turn_options() -> TurnOptions {
    TurnOptions {
        match_seed: MATCH_SEED,
        prior_standing_orders: None,
    }
}

/// Plans the strategic stage of the active power and returns its candidates.
pub fn strategic_candidates(engine: &TurnEngine) -> Vec<TurnAction> {
    candidates_for(&planner_input(engine))
}

/// Plans the strategic stage for `input` and returns its candidates.
pub fn candidates_for(input: &PlannerInput<'_>) -> Vec<TurnAction> {
    plan_strategic_turn(input)
        .expect("the strategic planner returns a plan")
        .candidates
}

/// Plans the theatre directives of the active power.
pub fn directives(engine: &TurnEngine) -> TheaterDirectivePlan {
    directives_for(&planner_input(engine))
}

/// Plans the theatre directives for `input`.
pub fn directives_for(input: &PlannerInput<'_>) -> TheaterDirectivePlan {
    plan_theater_directives(input).expect("the directive planner returns a plan")
}

/// Plans `theater` of the active power with the posture `posture` and no national focus.
pub fn theater_orders(
    engine: &TurnEngine,
    theater: &str,
    posture: OperationalPosture,
) -> TheaterOrders {
    orders_for(&planner_input(engine), theater, posture, None)
}

/// Plans `theater` for `input` with the posture `posture` and the focus `national_focus`.
pub fn orders_for(
    input: &PlannerInput<'_>,
    theater: &str,
    posture: OperationalPosture,
    national_focus: Option<HexCoord>,
) -> TheaterOrders {
    plan_theater(input, &directive(theater, posture), national_focus)
        .expect("the theatre planner returns orders")
}

/// Builds a directive for `theater` that no other theatre competes with.
pub fn directive(theater: &str, posture: OperationalPosture) -> TheaterDirective {
    TheaterDirective {
        theater_command_id: slug(theater),
        role_id: slug(&commander_role(theater)),
        posture,
        priority: 2,
        main_effort: false,
    }
}

/// Tells whether `action` answers a decision or spends the economy, as every candidate must.
pub fn is_decision_or_economy(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Economy { .. }
            | TurnAction::Campaign {
                action: CampaignAction::RespondDecision { .. }
            }
    )
}

/// Tells whether `action` is a ground attack.
pub fn is_ground_attack(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Ground {
            action: GroundAction::AttackHex { .. }
        }
    )
}

/// Tells whether `action` orders a unit, wing or ship.
pub fn is_production_order(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Economy {
            action: EconomyAction::QueueProduction { .. }
        }
    )
}

/// Tells whether `action` invests in research.
pub fn is_research(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Economy {
            action: EconomyAction::InvestResearch { .. }
        }
    )
}

/// Counts the actions among `steps` for which `is_counted` holds; stage changes and ended turns are
/// no actions.
pub fn count_actions(steps: &[ReplayStep], is_counted: fn(&TurnAction) -> bool) -> u64 {
    steps
        .iter()
        .filter(|step| matches!(step, ReplayStep::Action(action) if is_counted(action)))
        .count() as u64
}

/// Returns the nation that holds `coord` as `view` shows it.
pub fn owner_in_view(view: &FowView, coord: HexCoord) -> Option<NationId> {
    let hex = view.hexes.iter().find(|hex| hex.coord == coord);
    hex.and_then(|hex| hex.owner.clone())
}

/// Lists the economy actions among `candidates`, in order.
pub fn economy_actions(candidates: &[TurnAction]) -> Vec<&EconomyAction> {
    candidates
        .iter()
        .filter_map(|candidate| match candidate {
            TurnAction::Economy { action } => Some(action),
            _ => None,
        })
        .collect()
}

/// Lists the event and the chosen option of each decision answer among `candidates`, in order.
pub fn decision_answers(candidates: &[TurnAction]) -> Vec<(&str, &str)> {
    candidates
        .iter()
        .filter_map(|candidate| match candidate {
            TurnAction::Campaign {
                action:
                    CampaignAction::RespondDecision {
                        event_id,
                        option_id,
                    },
            } => Some((event_id.as_str(), option_id.as_str())),
            _ => None,
        })
        .collect()
}

/// An item that the strategic planner wants to queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedItem {
    /// Unit type to build.
    pub unit_type: String,
    /// Hex at which the finished force arrives.
    pub arrival_hex: HexCoord,
    /// Theatre that the finished force joins.
    pub theater: CommandNodeId,
}

/// Lists the production orders among `candidates`, in order.
pub fn proposed_items(candidates: &[TurnAction]) -> Vec<ProposedItem> {
    economy_actions(candidates)
        .into_iter()
        .filter_map(|action| match action {
            EconomyAction::QueueProduction {
                unit_type_id,
                target_hex,
                command_node_id,
                ..
            } => Some(ProposedItem {
                unit_type: unit_type_id.as_str().to_owned(),
                arrival_hex: *target_hex,
                theater: command_node_id.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// Lists the ground objectives of `orders`; empty when the theatre has no ground plan.
pub fn ground_objectives(orders: &TheaterOrders) -> Vec<GroundObjective> {
    orders
        .plan
        .iter()
        .filter_map(|bundle| bundle.operational.as_ref())
        .flat_map(|plan| plan.objectives.iter().cloned())
        .collect()
}

/// Lists the targets of the capture objectives of `orders`, in order.
pub fn capture_targets(orders: &TheaterOrders) -> Vec<HexCoord> {
    ground_objectives(orders)
        .iter()
        .filter_map(|objective| match objective {
            GroundObjective::CaptureHex { target_hex, .. } => Some(*target_hex),
            _ => None,
        })
        .collect()
}

/// Returns the hex that a unit with this objective moves toward.
pub fn destination(objective: &GroundObjective) -> HexCoord {
    match objective {
        GroundObjective::CaptureHex { target_hex, .. }
        | GroundObjective::HoldHex { target_hex, .. }
        | GroundObjective::RelocateFieldHq { target_hex, .. } => *target_hex,
        GroundObjective::AdvanceAxis { waypoints, .. } => *waypoints
            .last()
            .expect("an advance objective has at least one waypoint"),
    }
}

/// Lists the units that an objective names.
pub fn assigned_units(objective: &GroundObjective) -> &[UnitId] {
    match objective {
        GroundObjective::CaptureHex { assigned_units, .. }
        | GroundObjective::HoldHex { assigned_units, .. }
        | GroundObjective::AdvanceAxis { assigned_units, .. } => assigned_units,
        GroundObjective::RelocateFieldHq { .. } => &[],
    }
}

/// Lists every unit named by the ground objectives of `orders`, in name order and with repeats.
pub fn all_assigned_units(orders: &TheaterOrders) -> Vec<String> {
    let mut units: Vec<String> = ground_objectives(orders)
        .iter()
        .flat_map(assigned_units)
        .map(|unit| unit.as_str().to_owned())
        .collect();
    units.sort();
    units
}

/// Plans `uk_main` with `posture`.
pub fn british_orders(engine: &TurnEngine, posture: OperationalPosture) -> TheaterOrders {
    theater_orders(engine, UK_MAIN, posture)
}

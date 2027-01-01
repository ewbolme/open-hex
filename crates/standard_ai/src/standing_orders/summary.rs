//! Writing of the summary that an AI turn leaves.

use sim_core::HexId;

use crate::directives::{MainEffort, TheaterDirective};
use crate::planner_input::PlannerInput;
use crate::situation::{FreeUnitTask, PowerSituation, TheaterSituation};

use super::texts::{MainEffortText, TheaterTask, national_intent, objectives_summary};
use super::{MAX_SUMMARY_ENTRIES, StandingOrderEntry, StandingOrderSource, StandingOrderSummary};

/// Summarizes `directives`, which hold one directive per theatre of `situation` in the same order.
pub(crate) fn summarize_directives(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    directives: &[TheaterDirective],
    main_effort: Option<MainEffort<'_, '_>>,
) -> StandingOrderSummary {
    let mut theaters = situation.theaters.iter();
    let source = if theaters.any(|theater| theater.binding_order.is_some()) {
        StandingOrderSource::CarriedForward
    } else {
        StandingOrderSource::FallbackSynthesized
    };
    let main_effort = main_effort.map(|effort| MainEffortText {
        theater: effort.theater.forces.command_node_id.as_str(),
        target: hex_label(situation, effort.target.hex),
    });
    StandingOrderSummary {
        side_id: input.view.viewing_side.clone(),
        major_power_id: input.major_power_id.clone(),
        turn: input.view.turn,
        source,
        fallback_reason: None,
        national_intent: national_intent(situation.war.is_at_war(), main_effort),
        theater_directives: situation
            .theaters
            .iter()
            .zip(directives)
            .take(MAX_SUMMARY_ENTRIES)
            .map(|(theater, directive)| summarize_theater(situation, theater, directive))
            .collect(),
    }
}

/// Writes the entry of one theatre.
fn summarize_theater(
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'_>,
    directive: &TheaterDirective,
) -> StandingOrderEntry {
    let task = theater_task(situation, theater, directive);
    StandingOrderEntry {
        theater_command_id: directive.theater_command_id.clone(),
        posture_guidance: directive.posture,
        priority: directive.priority,
        objectives_summary: objectives_summary(
            directive.posture,
            &task,
            theater.garrisons().count(),
        ),
        constraints: Vec::new(),
    }
}

/// Says what the free units of a theatre are to do, by the rules that its ground orders follow.
fn theater_task(
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'_>,
    directive: &TheaterDirective,
) -> TheaterTask {
    match theater.free_unit_task(directive.posture) {
        FreeUnitTask::Capture(targets) => {
            let labels = targets
                .iter()
                .map(|target| hex_label(situation, target.hex));
            TheaterTask::Capture(labels.collect())
        }
        // The text names the advance only when a free unit has a way to its target.
        FreeUnitTask::Advance => match theater.advance_target {
            Some(target) if theater.advances(directive.posture) => {
                TheaterTask::Advance(hex_label(situation, target))
            }
            _ => TheaterTask::Hold,
        },
        FreeUnitTask::Hold | FreeUnitTask::Defend => TheaterTask::Hold,
    }
}

/// Names a hex by its coordinate and, when it has one, its place name.
fn hex_label(situation: &PowerSituation<'_>, hex: HexId) -> String {
    let coord = situation.map.coord(hex);
    match situation.map.place_name(hex) {
        Some(name) => format!("({}, {}) {name}", coord.x, coord.y),
        None => format!("({}, {})", coord.x, coord.y),
    }
}

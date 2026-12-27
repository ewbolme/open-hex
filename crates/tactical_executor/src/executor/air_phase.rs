//! Phase A live air directive execution (`RebaseAirWing` + `!has_acted`-gated `SetAirDirective`)
//! (`design.md` §2.3.3 #2 Phase A).

use fog_of_war::SimulationEngine;
use sim_core::{NavalAirAction, TurnAction};

use crate::dto::AirWingObjective;
use crate::validation::ObjectiveOrigin;

use super::{ActionAttemptResult, ExecutionContext, StepControl};

/// Executes Phase A surviving air directives in ascending `AirWingId` order.
pub(super) fn execute_air_phase<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    directives: &[AirWingObjective],
    origins: &[ObjectiveOrigin],
) -> StepControl {
    let mut tracked_directives: Vec<(&AirWingObjective, ObjectiveOrigin)> =
        directives.iter().zip(origins.iter().copied()).collect();
    tracked_directives.sort_by(|(left, _), (right, _)| left.air_wing_id.cmp(&right.air_wing_id));

    for (directive, origin) in tracked_directives {
        if engine.victor().is_some() {
            return StepControl::StopRun;
        }
        let Some(wing_snapshot) = context.read_active_view(engine).map(|view| {
            view.friendly_air_wings
                .get(&directive.air_wing_id)
                .map(|wing| (wing.airfield_hex, wing.has_acted))
        }) else {
            return StepControl::StopRun;
        };
        let Some((current_airfield, mut has_acted)) = wing_snapshot else {
            continue;
        };

        if let Some(rebase_hex) = directive.rebase_to_airfield
            && rebase_hex != current_airfield
        {
            let rebase_action = TurnAction::NavalAir {
                action: NavalAirAction::RebaseAirWing {
                    air_wing_id: directive.air_wing_id.clone(),
                    target_airfield_hex: rebase_hex,
                },
            };
            match context.try_validate_and_apply(engine, rebase_action, Some(origin)) {
                ActionAttemptResult::StopRun => return StepControl::StopRun,
                ActionAttemptResult::ValidationRejected => continue,
                ActionAttemptResult::Committed => {
                    let Some(fresh_has_acted) = context.read_active_view(engine).map(|view| {
                        view.friendly_air_wings
                            .get(&directive.air_wing_id)
                            .map(|wing| wing.has_acted)
                    }) else {
                        return StepControl::StopRun;
                    };
                    let Some(updated_has_acted) = fresh_has_acted else {
                        continue;
                    };
                    has_acted = updated_has_acted;
                }
            }
        }

        if !has_acted {
            let directive_action = TurnAction::NavalAir {
                action: NavalAirAction::SetAirDirective {
                    air_wing_id: directive.air_wing_id.clone(),
                    directive: directive.directive,
                    target_hex: directive.target_hex,
                    radius_hexes: directive.radius_hexes,
                },
            };
            if matches!(
                context.try_validate_and_apply(engine, directive_action, Some(origin)),
                ActionAttemptResult::StopRun
            ) {
                return StepControl::StopRun;
            }
        }
    }

    StepControl::Continue
}

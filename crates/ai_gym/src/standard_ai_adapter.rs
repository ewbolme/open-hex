//! The only code of the gym that reads the report and the error of the Standard AI (design §2.7).
//!
//! It is compiled with each seat, so what it reads must keep its name between the versions of the
//! AI that are compared.

use standard_ai::{StandardAiError, TurnOptions, play_power_turn};

use crate::in_process_seat::TurnPlayer;
use crate::seat::{AiTurn, SeatDiagnostics, SeatFault, SeatFaultKind};

/// Returns the function that lets the Standard AI play a power turn of the game with `match_seed`.
pub(crate) fn standard_ai_player(match_seed: u64) -> TurnPlayer {
    let options = TurnOptions {
        match_seed,
        prior_standing_orders: None,
    };
    Box::new(move |engine| {
        let report = play_power_turn(engine, &options).map_err(fault_of)?;
        Ok(AiTurn {
            steps: report.steps,
            diagnostics: SeatDiagnostics {
                dropped_candidates: Some(report.dropped_candidates),
                degraded_objectives: Some(report.degraded_objectives),
                units_without_orders: Some(report.units_without_orders),
                land_contact: Some(report.land_contact),
            },
        })
    })
}

/// Converts a failure of the AI; its code keeps the spelling of its serialized form.
fn fault_of(error: StandardAiError) -> SeatFault {
    let code = serde_json::to_value(error.code)
        .ok()
        .and_then(|code| code.as_str().map(str::to_owned));
    SeatFault {
        kind: SeatFaultKind::AiError,
        message: error.message,
        code,
        steps: error.steps_applied,
    }
}

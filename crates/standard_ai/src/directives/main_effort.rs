//! Choice of the theatre that carries the power's main effort.

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::capture_targets::CaptureTarget;
use crate::situation::random_draws::AiRandomStream;
use crate::situation::{PowerSituation, TheaterSituation};

/// The theatre with the best capture target of the power, and that target.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MainEffort<'s, 'a> {
    /// Theatre that attacks the target.
    pub(crate) theater: &'s TheaterSituation<'a>,
    /// Best capture target of that theatre.
    pub(crate) target: CaptureTarget,
}

/// Finds the theatre whose best capture target has the highest score, or `None` when no theatre has
/// a capture target. Equal scores are broken by a draw under the high-command role.
pub(super) fn choose_main_effort<'s, 'a>(
    input: &PlannerInput<'_>,
    situation: &'s PowerSituation<'a>,
) -> Result<Option<MainEffort<'s, 'a>>, StandardAiError> {
    let candidates: Vec<MainEffort<'s, 'a>> = situation
        .theaters
        .iter()
        .filter_map(|theater| {
            let target = *theater.capture_targets(theater.posture).first()?;
            Some(MainEffort { theater, target })
        })
        .collect();
    let best_score = candidates.iter().map(|effort| effort.target.score).max();
    let best_candidates: Vec<MainEffort<'s, 'a>> = candidates
        .into_iter()
        .filter(|effort| Some(effort.target.score) == best_score)
        .collect();
    let mut draws = AiRandomStream::for_high_command(input)?;
    Ok(draws.choose(&best_candidates)?.copied())
}

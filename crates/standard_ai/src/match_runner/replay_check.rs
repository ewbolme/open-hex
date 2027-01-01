//! Replay of a finished game without the AI.

use std::sync::Arc;

use turn_engine::{ReplayStep, replay_from_static_scenario};

use super::MatchJob;

/// Replays `steps` on a fresh engine and compares the final state hash with `expected_hash`.
///
/// # Errors
///
/// Returns an explanation when the replay ends in another state or in an error.
pub(super) fn confirm_replay(
    job: &MatchJob,
    steps: &[ReplayStep],
    expected_hash: &str,
) -> Result<(), String> {
    let (_, replayed) = replay_from_static_scenario(Arc::clone(&job.scenario), job.seed, steps)
        .map_err(|error| format!("the step log cannot be replayed: {error}"))?;
    let replayed_hash = replayed.final_state_hash.to_hex();
    if replayed_hash == expected_hash {
        Ok(())
    } else {
        Err(format!(
            "the replayed step log gives the state hash {replayed_hash} instead of {expected_hash}"
        ))
    }
}

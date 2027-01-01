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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    //! The comparison of a replayed game with its recorded hash (design §2.2.5, `verify_replay`).

    use fog_of_war::SimulationEngine;
    use turn_engine::TurnEngine;

    use super::*;
    use crate::pack_job::pack_job;

    /// The hash from before a played step is refused and the one after it is accepted.
    #[test]
    fn a_replay_is_confirmed_only_with_the_hash_of_its_last_state() {
        let job = pack_job();
        let mut engine = TurnEngine::from_static_scenario(Arc::clone(&job.scenario), job.seed)
            .expect("fixture: the game starts");
        let first_hash = engine.state_hash().to_hex();
        engine.end_turn().expect("fixture: the turn ends");
        let last_hash = engine.state_hash().to_hex();
        let steps = [ReplayStep::EndTurn];

        assert_eq!(confirm_replay(&job, &steps, &last_hash), Ok(()));
        assert!(confirm_replay(&job, &steps, &first_hash).is_err());
    }
}

//! The start world that the start position check and the calendar sweep both begin from.

use sim_core::{SimError, WorldState};

use crate::loaded_pack::LoadedPack;
use crate::recorded::RECORDED_MATCH_SEED;

/// Builds the world of round 1 from `pack` with the harness's one match seed.
pub(crate) fn build_start_world(pack: &LoadedPack) -> Result<WorldState, SimError> {
    WorldState::from_scenario(pack.bundle.clone(), RECORDED_MATCH_SEED)
}

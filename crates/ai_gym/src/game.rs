//! The referee: one authoritative engine per game, two seats and the record.
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::sync::Arc;

use sim_core::StaticScenario;

use crate::record::GameRecord;
use crate::seat::{Seat, SeatFault};

/// The game to play.
#[derive(Debug, Clone)]
pub struct GameJob {
    /// Identifier from the scenario's metadata.
    pub scenario_id: String,
    /// The scenario, shared between the games of a run.
    pub scenario: Arc<StaticScenario>,
    /// Match seed.
    pub seed: u64,
}

/// The seat of one side.
pub enum SeatSlot<'seat> {
    /// A seat that was started.
    Ready(&'seat mut dyn Seat),
    /// A seat that could not be started.
    NotStarted {
        /// Name of the entry.
        entry_name: String,
        /// Why it could not be started.
        fault: SeatFault,
    },
}

/// What the caller chooses for a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameOptions {
    /// Stop the game after this round.
    pub round_limit: Option<u32>,
    /// Keep every applied step in the record.
    pub keep_steps: bool,
    /// Rounds between map snapshots.
    pub snapshot_every: Option<u32>,
    /// Baseline commit of the run.
    pub baseline_commit: Option<String>,
    /// Whether that baseline is clean; absent without a baseline commit.
    pub baseline_clean: Option<bool>,
    /// Most steps over land at which a hostile hex counts as in contact.
    pub land_contact_reach: u32,
    /// Ground-attack value from which an air wing counts as a ground-attack wing.
    pub support_wing_min_ground_attack: u32,
}

/// Plays one game and returns its record. It never panics: every failure is an outcome.
pub fn play_game(
    job: &GameJob,
    allies: SeatSlot<'_>,
    axis: SeatSlot<'_>,
    options: &GameOptions,
) -> GameRecord {
    let _ = (job, allies, axis, options);
    unimplemented!()
}

//! The seat for the gym's own build of the Standard AI.
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::sync::Arc;

use sim_core::StaticScenario;
use turn_engine::ReplayStep;

use crate::error::GymError;
use crate::seat::{Seat, SeatDescription, SeatFault, SeatTurn};

/// Plays one side with the Standard AI that the gym itself is built with.
pub struct InProcessSeat {
    /// Keeps the type from being built outside [`InProcessSeat::new`].
    _private: (),
}

impl InProcessSeat {
    /// Starts a seat of the entry `entry_name` for the game of `scenario` with `seed`.
    ///
    /// # Errors
    ///
    /// Returns `SeatStart` when the seat's engine cannot be created.
    pub fn new(
        entry_name: impl Into<String>,
        scenario: Arc<StaticScenario>,
        seed: u64,
    ) -> Result<Self, GymError> {
        let _ = (entry_name.into(), scenario, seed);
        unimplemented!()
    }
}

impl Seat for InProcessSeat {
    fn describe(&self) -> SeatDescription {
        unimplemented!()
    }

    fn observe(&mut self, _steps: &[ReplayStep]) -> Result<String, SeatFault> {
        unimplemented!()
    }

    fn play_power_turn(&mut self) -> Result<SeatTurn, SeatFault> {
        unimplemented!()
    }

    fn stop(&mut self) {
        unimplemented!()
    }
}

//! The seat that is a program of its own and speaks the line protocol of design §2.5.
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::path::Path;
use std::time::Duration;

use turn_engine::ReplayStep;

use crate::error::GymError;
use crate::seat::{Seat, SeatDescription, SeatFault, SeatTurn};

/// Plays one side through a seat program. Dropping it ends the process without waiting on it.
pub struct ProcessSeat {
    /// Keeps the type from being built outside [`ProcessSeat::spawn`].
    _private: (),
}

impl ProcessSeat {
    /// Starts `program seat` for the entry `entry_name` and completes the `hello` exchange.
    ///
    /// `identity_file` lies beside a seat built from a revision and gives the description its two
    /// commits. `turn_timeout` is the time limit of each exchange.
    ///
    /// # Errors
    ///
    /// Returns `SeatStart` when the program cannot be started or does not complete the exchange.
    pub fn spawn(
        entry_name: impl Into<String>,
        program: &Path,
        identity_file: Option<&Path>,
        scenario_path: &Path,
        seed: u64,
        turn_timeout: Duration,
    ) -> Result<Self, GymError> {
        let _ = (entry_name.into(), program, identity_file);
        let _ = (scenario_path, seed, turn_timeout);
        unimplemented!()
    }
}

impl Seat for ProcessSeat {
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

impl Drop for ProcessSeat {
    /// Ends the seat's process group without waiting on its streams (design §2.5).
    fn drop(&mut self) {
        unimplemented!()
    }
}

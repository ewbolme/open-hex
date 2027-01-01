//! The seat that plays inside the process of the referee.
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::sync::Arc;

use sim_core::StaticScenario;
use turn_engine::ReplayStep;

use crate::error::GymError;
use crate::restricted_engine::RestrictedEngine;
use crate::seat::{AiTurn, Seat, SeatDescription, SeatFault, SeatTurn};

/// Function that plays one power turn on the engine it is given and reports what it did.
///
/// A seat calls it once per power turn. Whatever it returns, the turn is a fault when the engine
/// had to refuse a call (design §2.2.1).
pub type TurnPlayer = Box<dyn FnMut(&mut RestrictedEngine<'_>) -> Result<AiTurn, SeatFault> + Send>;

/// Plays one side on its own engine, with the Standard AI of the gym's own build or with a
/// function of the caller.
pub struct InProcessSeat {
    /// Keeps the type from being built outside its constructors.
    _private: (),
}

impl InProcessSeat {
    /// Starts a seat of the entry `entry_name` for the game of `scenario` with `seed`, played by the
    /// Standard AI.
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

    /// Starts the same seat as [`InProcessSeat::new`], whose turns `player` plays instead of the
    /// Standard AI.
    ///
    /// # Errors
    ///
    /// Returns `SeatStart` when the seat's engine cannot be created.
    pub fn with_player(
        entry_name: impl Into<String>,
        scenario: Arc<StaticScenario>,
        seed: u64,
        player: TurnPlayer,
    ) -> Result<Self, GymError> {
        let _ = (entry_name.into(), scenario, seed, player);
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

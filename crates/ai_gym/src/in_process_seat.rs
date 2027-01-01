//! The seat that plays inside the process of the referee.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use fog_of_war::SimulationEngine;
use sim_core::StaticScenario;
use standard_ai::AI_VERSION;
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

use crate::error::{GymError, GymErrorCode};
use crate::protocol::PROTOCOL_VERSION;
use crate::restricted_engine::RestrictedEngine;
use crate::seat::{AiTurn, Seat, SeatDescription, SeatFault, SeatFaultKind, SeatTurn};
use crate::standard_ai_adapter::standard_ai_player;

/// Code of the fault of an AI that panicked.
const PANIC_CODE: &str = "PANIC";

/// Function that plays one power turn on the engine it is given and reports what it did.
///
/// A seat calls it once per power turn. Whatever it returns, the turn is a fault when the engine
/// had to refuse a call (design §2.2.1).
pub type TurnPlayer = Box<dyn FnMut(&mut RestrictedEngine<'_>) -> Result<AiTurn, SeatFault> + Send>;

/// Plays one side on its own engine, with the Standard AI of the gym's own build or with a
/// function of the caller.
pub struct InProcessSeat {
    /// What the seat says about itself, fixed before the first step.
    description: SeatDescription,
    /// The seat's replica of the game.
    engine: TurnEngine,
    /// Plays the power turns.
    player: TurnPlayer,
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
        Self::with_player(entry_name, scenario, seed, standard_ai_player(seed))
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
        let scenario_bundle_hash = scenario.bundle_hash().to_hex();
        let engine = TurnEngine::from_static_scenario(scenario, seed).map_err(|error| {
            let message = format!("the seat's engine cannot be created: {error}");
            GymError::new(GymErrorCode::SeatStart, message)
        })?;
        Ok(Self {
            description: SeatDescription {
                entry_name: entry_name.into(),
                ai_version: AI_VERSION,
                scenario_bundle_hash,
                protocol: PROTOCOL_VERSION,
                state_hash: engine.state_hash().to_hex(),
                baseline_commit: None,
                entry_commit: None,
            },
            engine,
            player,
        })
    }

    /// Lets the player play on the restricted engine and returns what it reported, unless the
    /// engine had to refuse it something.
    fn play_restricted(&mut self) -> Result<AiTurn, SeatFault> {
        let mut restricted = RestrictedEngine::new(&mut self.engine);
        // A seat whose AI panicked is at fault and is never asked again, so nobody sees the state
        // that the panic left behind.
        let reported = catch_unwind(AssertUnwindSafe(|| (self.player)(&mut restricted)))
            .unwrap_or_else(|_| Err(panic_fault()));
        match restricted.refusal() {
            Some(kind) => Err(refusal_fault(kind, reported)),
            None => reported,
        }
    }
}

/// Builds the fault of an AI that panicked. The panic itself is told on standard error.
fn panic_fault() -> SeatFault {
    SeatFault {
        kind: SeatFaultKind::AiError,
        message: "the AI panicked".to_owned(),
        code: Some(PANIC_CODE.to_owned()),
        steps: Vec::new(),
    }
}

/// Builds the fault of a turn in which the engine refused something, with the steps that the AI
/// `reported` and, if it gave up, its own message.
fn refusal_fault(kind: SeatFaultKind, reported: Result<AiTurn, SeatFault>) -> SeatFault {
    let overstep = match kind {
        SeatFaultKind::ForbiddenQuery => "the AI asked for something that its side may not see",
        _ => "the AI tried to end its turn itself",
    };
    let (message, steps) = match reported {
        Ok(turn) => (overstep.to_owned(), turn.steps),
        Err(fault) => (
            format!("{overstep}; it then failed: {}", fault.message),
            fault.steps,
        ),
    };
    SeatFault {
        kind,
        message,
        code: None,
        steps,
    }
}

impl Seat for InProcessSeat {
    fn describe(&self) -> SeatDescription {
        self.description.clone()
    }

    fn observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault> {
        let replay = replay_steps(&mut self.engine, steps).map_err(|error| {
            let message = format!("an observed step cannot be applied: {error}");
            SeatFault::new(SeatFaultKind::Diverged, message)
        })?;
        Ok(replay.final_state_hash.to_hex())
    }

    fn play_power_turn(&mut self) -> Result<SeatTurn, SeatFault> {
        let turn = self.play_restricted()?;
        Ok(SeatTurn {
            steps: turn.steps,
            diagnostics: turn.diagnostics,
            state_hash: self.engine.state_hash().to_hex(),
        })
    }

    fn stop(&mut self) {}
}

//! The game loop: power turn after power turn until a victory, the round limit or a failure.

use fog_of_war::{SimulationEngine, TurnExecutionStage};
use sim_core::SideDef;
use turn_engine::{ReplayStep, TurnEngine};

use super::diplomacy_reading::{capitulated_nations, powers_at_war};
use super::game_record::{FinalPosition, GameRecord, PowerTurn, Scores};
use super::game_timer::GameTimer;
use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::{engine_fault, failure};
use crate::match_summary::MatchOutcome;
use crate::turn_player::{TurnOptions, play_power_turn};

/// A game that is over.
pub(super) struct FinishedGame {
    /// What happened in the game.
    pub(super) record: GameRecord,
    /// Victory, round limit or failure.
    pub(super) outcome: MatchOutcome,
    /// Where the game ended, or `None` when the session is unusable.
    pub(super) final_position: Option<FinalPosition>,
}

/// A game in progress.
pub(super) struct Game {
    /// The engine that holds the game.
    engine: TurnEngine,
    /// What has happened so far.
    record: GameRecord,
    /// Options of every power turn; the runner passes no standing orders.
    turn_options: TurnOptions,
    /// The power turn that is being played, or was played last. A failure is reported with it.
    current_turn: Option<PowerTurn>,
}

impl Game {
    /// Takes over a fresh `engine` and the empty `record` of its game.
    pub(super) fn new(engine: TurnEngine, match_seed: u64, record: GameRecord) -> Self {
        Self {
            engine,
            record,
            turn_options: TurnOptions {
                match_seed,
                prior_standing_orders: None,
            },
            current_turn: None,
        }
    }

    /// Plays the game to its end. A failure is an outcome like any other.
    pub(super) fn play(
        mut self,
        round_limit: Option<u32>,
        timer: &mut impl GameTimer,
    ) -> FinishedGame {
        match self.play_to_end(round_limit, timer) {
            Ok(outcome) => {
                let final_turn = match (&outcome, round_limit) {
                    // A stopped game ends in the last round that was played, not in the one
                    // before which it stands.
                    (MatchOutcome::RoundLimitReached, Some(round_limit)) => round_limit,
                    _ => self.engine.turn(),
                };
                self.finish(outcome, Some(final_turn))
            }
            Err(error) => self.fail(error),
        }
    }

    /// Repeats power turns until the game has a victor or `round_limit` is passed.
    fn play_to_end(
        &mut self,
        round_limit: Option<u32>,
        timer: &mut impl GameTimer,
    ) -> Result<MatchOutcome, StandardAiError> {
        self.read_scores()?;
        loop {
            let turn = self.engine.turn();
            self.read_capitulations(turn)?;
            if let Some(side) = self.engine.victor() {
                self.record.open_round(turn);
                return Ok(MatchOutcome::Victory { side });
            }
            if round_limit.is_some_and(|round_limit| turn > round_limit) {
                return Ok(MatchOutcome::RoundLimitReached);
            }
            self.check_rounds_left(turn)?;
            self.record.open_round(turn);
            self.play_one_turn(turn, timer)?;
            self.read_scores()?;
            self.record.open_round(turn);
        }
    }

    /// Fails when round `turn` lies beyond every round in which the engine should have named a
    /// victor.
    fn check_rounds_left(&self, turn: u32) -> Result<(), StandardAiError> {
        let max_rounds = self.engine.static_scenario().meta().calendar.max_rounds;
        if turn <= max_rounds.saturating_add(1) {
            return Ok(());
        }
        Err(failure(
            StandardAiErrorCode::GameDidNotEnd,
            format!("no side has won before round {turn} of a game of {max_rounds} rounds"),
        ))
    }

    /// Lets the Standard AI play the active power's turn in round `turn` and ends the turn.
    fn play_one_turn(
        &mut self,
        turn: u32,
        timer: &mut impl GameTimer,
    ) -> Result<(), StandardAiError> {
        let power_turn = self.active_power_turn(turn)?;
        self.current_turn = Some(power_turn.clone());

        timer.power_turn_started();
        let result = play_power_turn(&mut self.engine, &self.turn_options);
        timer.power_turn_finished();

        match result {
            Ok(report) => self.record.record_report(&power_turn, report),
            Err(mut error) => {
                let applied_steps = std::mem::take(&mut error.steps_applied);
                self.record.record_steps(&power_turn, applied_steps);
                return Err(error);
            }
        }
        self.read_capitulations(turn)?;
        self.read_powers_at_war(turn)?;
        // The engine accepts no end of turn once the game is won.
        if self.engine.victor().is_none() {
            self.engine.end_turn().map_err(engine_fault)?;
            self.record
                .record_steps(&power_turn, vec![ReplayStep::EndTurn]);
        }
        Ok(())
    }

    /// Names the active power, its side and round `turn`.
    fn active_power_turn(&self, turn: u32) -> Result<PowerTurn, StandardAiError> {
        let side_id = self.engine.active_side_id();
        let Some(SideDef::Playable { side }) = self.engine.static_scenario().sides().get(side_id)
        else {
            return Err(failure(
                StandardAiErrorCode::EngineFault,
                format!("the active side {side_id} is not a playable side of the scenario"),
            ));
        };
        Ok(PowerTurn {
            major_power_id: self.engine.active_power().clone(),
            side: *side,
            turn,
        })
    }

    /// Records the nations that the public diplomacy shows as fallen in round `turn`.
    fn read_capitulations(&mut self, turn: u32) -> Result<(), StandardAiError> {
        let view = self.engine.active_fow_view().map_err(engine_fault)?;
        self.record
            .record_capitulations(turn, capitulated_nations(view));
        Ok(())
    }

    /// Records the powers that the public diplomacy shows at war in round `turn`.
    fn read_powers_at_war(&mut self, turn: u32) -> Result<(), StandardAiError> {
        let view = self.engine.active_fow_view().map_err(engine_fault)?;
        self.record.record_powers_at_war(turn, powers_at_war(view));
        Ok(())
    }

    /// Takes the scores from the engine. In the strategic stage, in which a game that a decision
    /// wins is left, the engine shows none, so the last ones it showed stand.
    fn read_scores(&mut self) -> Result<(), StandardAiError> {
        if self.engine.stage() == TurnExecutionStage::Stage2Strategic {
            return Ok(());
        }
        let (allies, axis) = self.engine.victory_points().map_err(engine_fault)?;
        self.record.set_scores(Scores { allies, axis });
        Ok(())
    }

    /// Ends the game with a failure. The final values are kept only when the session is usable.
    fn fail(mut self, error: StandardAiError) -> FinishedGame {
        let is_poisoned = self.engine.is_poisoned();
        let (code, message) = if is_poisoned {
            let message = format!("the session is poisoned after: {}", error.message);
            (StandardAiErrorCode::EngineFault, message)
        } else {
            (error.code, error.message)
        };
        let outcome = MatchOutcome::Failed {
            code,
            message,
            turn: self.current_turn.as_ref().map(|current| current.turn),
            major_power_id: self
                .current_turn
                .as_ref()
                .map(|current| current.major_power_id.clone()),
        };
        // A strategic stage that could not be closed blocks the session as well, and scores that
        // cannot be read show that it is broken.
        let is_usable = !is_poisoned
            && self.engine.stage() != TurnExecutionStage::Stage2Strategic
            && self.read_scores().is_ok();
        let final_turn = is_usable.then(|| self.engine.turn());
        self.finish(outcome, final_turn)
    }

    /// Closes the game with `outcome`; without a `final_turn` it has no final values.
    fn finish(self, outcome: MatchOutcome, final_turn: Option<u32>) -> FinishedGame {
        let final_position = final_turn.map(|turn| FinalPosition {
            turn,
            state_hash: self.engine.state_hash().to_hex(),
        });
        FinishedGame {
            record: self.record,
            outcome,
            final_position,
        }
    }
}

//! The referee: it holds the one authoritative engine of a game, asks the seats for their turns
//! and keeps the record (design §2.2.2).

mod air_support;
mod allegiance;
mod position;
mod record_keeper;
mod seats;
mod snapshot;
mod turn_effects;
mod victory_hexes;

use std::panic::{AssertUnwindSafe, catch_unwind};

use fog_of_war::{SimulationEngine, TurnExecutionStage};
use sim_core::{MajorPowerId, PlayableSide, TurnAction, WorldState};
use turn_engine::{ReplayStep, TurnEngine};

use self::record_keeper::RecordKeeper;
pub(crate) use self::record_keeper::new_record;
use self::seats::{ExpectedSeat, Seats};
use self::turn_effects::TurnEffects;
use crate::game::{GameJob, GameOptions, SeatSlot};
use crate::record::{GameOutcome, GameRecord};
use crate::seat::{SeatFault, SeatFaultKind, SeatTurn};
use crate::sides::opposing_side;
use crate::step_form::step_text;

/// What a part of the game returns: a value, or the outcome that ends the game.
type Progress<Value> = Result<Value, GameOutcome>;

/// One game between its first read and its end.
struct Game<'game, 'seat> {
    /// The authoritative engine.
    engine: TurnEngine,
    /// What the caller chose.
    options: &'game GameOptions,
    /// Keeps the record.
    keeper: RecordKeeper,
    /// The players.
    seats: Seats<'seat>,
}

/// Whose power turn is played.
struct PowerTurn {
    /// Its round.
    round: u32,
    /// The active power.
    power: MajorPowerId,
    /// The side of the active power.
    side: PlayableSide,
    /// Capacity of the power before the turn.
    capacity_available: Option<i64>,
}

/// Plays `job` between the two seats and returns the record. Every started seat is stopped once.
pub(crate) fn play(
    job: &GameJob,
    allies: SeatSlot<'_>,
    axis: SeatSlot<'_>,
    options: &GameOptions,
) -> GameRecord {
    let seats = Seats::new(allies, axis);
    let entry_name = |side| seats.entry_name(side);
    let record = GameRecord {
        allies: seats.description(PlayableSide::Allies),
        axis: seats.description(PlayableSide::Axis),
        ..new_record(
            job,
            entry_name(PlayableSide::Allies),
            entry_name(PlayableSide::Axis),
            options,
        )
    };
    let engine = match TurnEngine::from_static_scenario(job.scenario.clone(), job.seed) {
        Ok(engine) => engine,
        Err(error) => {
            seats.stop();
            return GameRecord {
                outcome: GameOutcome::EngineFailure {
                    message: format!("the engine cannot be created: {error}"),
                },
                ..record
            };
        }
    };
    let mut game = Game {
        keeper: RecordKeeper::new(record),
        engine,
        options,
        seats,
    };
    // The seats are only stopped after a panic, and the record is closed with the last values that
    // the engine still gives.
    let end = catch_unwind(AssertUnwindSafe(|| game.play_to_end()));
    let outcome = match end {
        Ok(Ok(())) => GameOutcome::RoundLimitReached,
        Ok(Err(outcome)) => outcome,
        Err(_) => panicked_game(),
    };
    game.seats.stop();
    game.keeper.finish(&game.engine, options, outcome)
}

/// Returns the outcome of a game during which the gym panicked. The panic itself is told on
/// standard error.
pub(crate) fn panicked_game() -> GameOutcome {
    GameOutcome::EngineFailure {
        message: "the game stopped with a panic".to_owned(),
    }
}

/// Returns the world of a sound engine; an unsound one ends the game.
fn world_of(engine: &TurnEngine) -> Progress<&WorldState> {
    engine.world().map_err(|error| GameOutcome::EngineFailure {
        message: format!("the engine failed: {error}"),
    })
}

/// Ends the game when `engine` reports a victor.
fn check_victor(engine: &TurnEngine) -> Progress<()> {
    match engine.victor() {
        Some(side) => Err(GameOutcome::Victory { side }),
        None => Ok(()),
    }
}

/// Builds the forfeit of `side` for a step that it may not take.
fn step_forfeit(side: PlayableSide, kind: SeatFaultKind, message: String) -> GameOutcome {
    GameOutcome::Forfeit {
        side,
        fault: SeatFault::new(kind, message),
    }
}

impl Game<'_, '_> {
    /// Plays the game; it returns `Ok` at the round limit and the outcome of any other end.
    fn play_to_end(&mut self) -> Progress<()> {
        self.keeper.read_start(&self.engine)?;
        check_victor(&self.engine)?;
        self.check_seats()?;
        while self
            .options
            .round_limit
            .is_none_or(|round_limit| self.engine.turn() <= round_limit)
        {
            self.play_power_turn()?;
        }
        Ok(())
    }

    /// Checks both descriptions against the referee's game, the Allied one first.
    fn check_seats(&self) -> Progress<()> {
        let state_hash = self.engine.state_hash().to_hex();
        let expected = ExpectedSeat {
            scenario_bundle_hash: self.keeper.scenario_bundle_hash(),
            state_hash: &state_hash,
            options: self.options,
        };
        self.seats.check(PlayableSide::Allies, &expected)?;
        self.seats.check(PlayableSide::Axis, &expected)
    }

    /// Plays one power turn in the order of design §2.2.2. The reads and the comparisons are in
    /// that order because it decides what the record of a forfeit holds.
    fn play_power_turn(&mut self) -> Progress<()> {
        let turn = self.begin_turn()?;
        let SeatTurn {
            mut steps,
            diagnostics,
            state_hash,
        } = self.seats.ask(turn.side, |seat| seat.play_power_turn())?;
        let effects = self.apply_steps(&turn, &steps)?;
        let is_won = self.engine.victor().is_some();
        if !is_won {
            self.compare_hash(&turn, &state_hash)?;
        }
        self.keeper
            .read_after_steps(&self.engine, self.options, &turn, &effects)?;
        self.keeper.add_diagnostics(&turn, diagnostics);
        if is_won {
            self.keeper.read_capitulations(&self.engine, turn.round)?;
            return check_victor(&self.engine);
        }
        self.end_turn(&turn)?;
        self.keeper
            .read_after_turn(&self.engine, self.options, &turn)?;
        check_victor(&self.engine)?;
        steps.push(ReplayStep::EndTurn);
        self.tell_seats(&turn, &steps)
    }

    /// Reads what has to be known before the turn.
    fn begin_turn(&mut self) -> Progress<PowerTurn> {
        let world = world_of(&self.engine)?;
        let power = self.engine.active_power().clone();
        let turn = PowerTurn {
            round: self.engine.turn(),
            side: self.engine.active_side(),
            capacity_available: world
                .economy()
                .stockpiles
                .get(&power)
                .map(|stockpile| stockpile.available_ic),
            power,
        };
        self.keeper.read_before_turn(&self.engine, turn.round)?;
        Ok(turn)
    }

    /// Applies `steps` up to the one that wins the game and returns what they did.
    fn apply_steps(&mut self, turn: &PowerTurn, steps: &[ReplayStep]) -> Progress<TurnEffects> {
        let mut effects = TurnEffects::new(world_of(&self.engine)?, &turn.power);
        for step in steps {
            if self.engine.victor().is_some() {
                break;
            }
            match step {
                ReplayStep::BeginStage2 => {
                    let begun = self.engine.begin_stage2();
                    self.check_step(turn, step, begun)?;
                }
                ReplayStep::FinishStage2 => {
                    let finished = self.engine.finish_stage2();
                    self.check_step(turn, step, finished)?;
                }
                ReplayStep::Action(action) => {
                    self.apply_action(turn, step, action, &mut effects)?;
                }
                ReplayStep::EndTurn => {
                    let message = "the seat sent the end of the turn, which the referee gives";
                    let kind = SeatFaultKind::ForeignStep;
                    return Err(step_forfeit(turn.side, kind, message.to_owned()));
                }
            }
            self.keeper.keep_step(step);
        }
        Ok(effects)
    }

    /// Validates and applies one action and adds what it did to `effects`.
    fn apply_action(
        &mut self,
        turn: &PowerTurn,
        step: &ReplayStep,
        action: &TurnAction,
        effects: &mut TurnEffects,
    ) -> Progress<()> {
        let validated = self.engine.validate_action(action);
        self.check_step(turn, step, validated)?;
        let is_supported = effects.is_supported_attack(world_of(&self.engine)?, action);
        let applied = self.engine.apply_action(action);
        self.check_step(turn, step, applied)?;
        effects.add_applied(world_of(&self.engine)?, action, is_supported);
        Ok(())
    }

    /// Turns a refusal of the engine into the forfeit of the seat that sent `step`. An engine that
    /// is no longer sound is a failure of its own.
    fn check_step<Value, Refusal: std::fmt::Display>(
        &self,
        turn: &PowerTurn,
        step: &ReplayStep,
        taken: Result<Value, Refusal>,
    ) -> Progress<()> {
        let Err(refusal) = taken else {
            return Ok(());
        };
        world_of(&self.engine)?;
        let message = format!("the engine refuses {}: {refusal}", step_text(step));
        Err(step_forfeit(turn.side, SeatFaultKind::RefusedStep, message))
    }

    /// Holds the hash that the seat reported after its own turn against the referee's.
    fn compare_hash(&self, turn: &PowerTurn, seat_hash: &str) -> Progress<()> {
        check_hash(
            turn.side,
            SeatFaultKind::HashMismatch,
            seat_hash,
            &self.engine.state_hash().to_hex(),
        )
    }

    /// Ends the turn on the referee's engine.
    fn end_turn(&mut self, turn: &PowerTurn) -> Progress<()> {
        let Err(refusal) = self.engine.end_turn() else {
            self.keeper.keep_step(&ReplayStep::EndTurn);
            return Ok(());
        };
        if self.engine.stage() == TurnExecutionStage::Stage2Strategic && !self.engine.is_poisoned()
        {
            let message = format!("the seat left the strategic stage open: {refusal}");
            let kind = SeatFaultKind::UnfinishedTurn;
            return Err(step_forfeit(turn.side, kind, message));
        }
        Err(GameOutcome::EngineFailure {
            message: format!("the engine cannot end the turn: {refusal}"),
        })
    }

    /// Tells the seat that played the end of the turn and the other one all of `steps`, which
    /// include it, and compares both hashes.
    fn tell_seats(&mut self, turn: &PowerTurn, steps: &[ReplayStep]) -> Progress<()> {
        let referee_hash = self.engine.state_hash().to_hex();
        let told = [
            (turn.side, [ReplayStep::EndTurn].as_slice()),
            (opposing_side(turn.side), steps),
        ];
        for (side, side_steps) in told {
            let seat_hash = self.seats.ask(side, |seat| seat.observe(side_steps))?;
            check_hash(side, SeatFaultKind::Diverged, &seat_hash, &referee_hash)?;
        }
        Ok(())
    }
}

/// Compares the hash of the seat of `side` with the referee's; a difference is a fault of `kind`.
fn check_hash(
    side: PlayableSide,
    kind: SeatFaultKind,
    seat_hash: &str,
    referee_hash: &str,
) -> Progress<()> {
    if seat_hash == referee_hash {
        return Ok(());
    }
    let message =
        format!("wrong state hash: the seat has {seat_hash}, the referee has {referee_hash}");
    Err(step_forfeit(side, kind, message))
}

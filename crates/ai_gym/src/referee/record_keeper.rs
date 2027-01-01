//! Fills in the record of a game from what the referee reads (design §2.3.1).

use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::SimulationEngine;
use sim_core::{MajorPowerId, NationId, WorldState};
use turn_engine::{ReplayStep, TurnEngine};

use super::position::{PowerPosition, ground_strengths};
use super::snapshot::take_snapshot;
use super::turn_effects::TurnEffects;
use super::victory_hexes::VictoryHexes;
use super::{PowerTurn, Progress, world_of};
use crate::game::{GameJob, GameOptions};
use crate::protocol::PROTOCOL_VERSION;
use crate::record::{
    Capitulation, GameOutcome, GameRecord, PowerRound, RoundRow, SeatDiagnosticsRow,
};
use crate::seat::SeatDiagnostics;

/// Builds the record of a game between the two entries of which nothing has been played.
pub(crate) fn new_record(
    job: &GameJob,
    allies_entry: String,
    axis_entry: String,
    options: &GameOptions,
) -> GameRecord {
    GameRecord {
        scenario_id: job.scenario_id.clone(),
        scenario_bundle_hash: job.scenario.bundle_hash().to_hex(),
        seed: job.seed,
        allies_entry,
        axis_entry,
        allies: None,
        axis: None,
        gym_protocol: PROTOCOL_VERSION,
        baseline_commit: options.baseline_commit.clone(),
        baseline_clean: options.baseline_clean,
        land_contact_reach: options.land_contact_reach,
        support_wing_min_ground_attack: options.support_wing_min_ground_attack,
        nations: job.scenario.nation_table().to_vec(),
        victory_hexes: Vec::new(),
        allies_starting_victory_points: None,
        axis_starting_victory_points: None,
        outcome: GameOutcome::RoundLimitReached,
        repeatable: true,
        final_round: 0,
        final_state_hash: None,
        allies_final_victory_points: None,
        axis_final_victory_points: None,
        rounds: Vec::new(),
        seat_diagnostics: Vec::new(),
        capitulations: Vec::new(),
        control_changes: Vec::new(),
        lost_undefended: Vec::new(),
        steps: options.keep_steps.then(Vec::new),
        snapshots: options.snapshot_every.map(|_| Vec::new()),
    }
}

/// The record of a running game with what the next reads are compared with.
pub(super) struct RecordKeeper {
    /// The record so far.
    record: GameRecord,
    /// Holders of the victory hexes.
    victory_hexes: VictoryHexes,
    /// Nations that had fallen at the last read.
    fallen: BTreeSet<NationId>,
    /// Round of the power turn on the move.
    current_round: u32,
    /// Ground strength of every power at the start of the current round.
    round_strengths: BTreeMap<MajorPowerId, u64>,
    /// Whether a step was applied that no read has counted yet.
    has_uncounted_steps: bool,
}

/// Lists the nations that have capitulated in `world`.
fn fallen_nations(world: &WorldState) -> BTreeSet<NationId> {
    let states = world.diplomacy_weather();
    let majors = states
        .major_powers
        .iter()
        .filter(|(_, power)| power.capitulated)
        .map(|(id, _)| NationId::Major { id: id.clone() });
    let minors = states
        .minor_nations
        .iter()
        .filter(|(_, minor)| minor.capitulated)
        .map(|(id, _)| NationId::Minor { id: id.clone() });
    majors.chain(minors).collect()
}

impl RecordKeeper {
    /// Starts to keep `record`.
    pub(super) fn new(record: GameRecord) -> Self {
        Self {
            record,
            victory_hexes: VictoryHexes::default(),
            fallen: BTreeSet::new(),
            current_round: 0,
            round_strengths: BTreeMap::new(),
            has_uncounted_steps: false,
        }
    }

    /// Returns the bundle hash of the game's scenario.
    pub(super) fn scenario_bundle_hash(&self) -> &str {
        &self.record.scenario_bundle_hash
    }

    /// Reads the fresh engine: starting holders and totals, and the nations that fell already.
    pub(super) fn read_start(&mut self, engine: &TurnEngine) -> Progress<()> {
        let (victory_hexes, header) = VictoryHexes::read(world_of(engine)?);
        self.victory_hexes = victory_hexes;
        self.record.victory_hexes = header;
        self.read_totals(engine);
        self.record.allies_starting_victory_points = self.record.allies_final_victory_points;
        self.record.axis_starting_victory_points = self.record.axis_final_victory_points;
        self.note_state_hash(engine.state_hash().to_hex());
        self.read_capitulations(engine, 1)
    }

    /// Keeps the last state hash that the referee read, which an engine that fails later no longer
    /// tells.
    pub(super) fn note_state_hash(&mut self, state_hash: String) {
        self.record.final_state_hash = Some(state_hash);
    }

    /// Reads what the figures of the coming turn are compared with.
    pub(super) fn read_before_turn(&mut self, engine: &TurnEngine, round: u32) -> Progress<()> {
        let world = world_of(engine)?;
        if self.current_round != round {
            self.current_round = round;
            self.round_strengths = ground_strengths(world);
        }
        self.victory_hexes.note_garrisons(world);
        Ok(())
    }

    /// Notes that `step` was applied, and adds it to the record when the game keeps its steps.
    pub(super) fn keep_step(&mut self, step: &ReplayStep) {
        self.has_uncounted_steps = true;
        if let Some(steps) = &mut self.record.steps {
            steps.push(step.clone());
        }
    }

    /// Reads the game after the steps of `turn`, which makes the turn count as taken.
    pub(super) fn read_after_steps(
        &mut self,
        engine: &TurnEngine,
        options: &GameOptions,
        turn: &PowerTurn,
        effects: &TurnEffects,
    ) -> Progress<()> {
        let world = world_of(engine)?;
        let figures = self.power_round(world, options, turn, effects);
        // The losses are judged by the last own turn before this one of the power that lost the
        // hex, which is never the power on the move.
        let (changes, losses) =
            self.victory_hexes
                .take_changes_in_steps(world, turn.round, |power| {
                    last_rear_idle_units(&self.record.rounds, power)
                });
        self.record.control_changes.extend(changes);
        self.record.lost_undefended.extend(losses);
        self.record.final_round = turn.round;
        self.add_figures(turn.round, figures);
        self.read_totals(engine);
        self.has_uncounted_steps = false;
        Ok(())
    }

    /// Reads the game after the end of `turn`.
    pub(super) fn read_after_turn(
        &mut self,
        engine: &TurnEngine,
        options: &GameOptions,
        turn: &PowerTurn,
    ) -> Progress<()> {
        let world = world_of(engine)?;
        self.read_capitulations(engine, turn.round)?;
        let changes = self
            .victory_hexes
            .take_changes_in_end_turn(world, turn.round);
        self.record.control_changes.extend(changes);
        self.read_totals(engine);
        let stockpile = world.economy().stockpiles.get(&turn.power);
        if let Some(figures) = (self.record.rounds.last_mut()).and_then(|row| row.powers.last_mut())
        {
            figures.capacity_available = turn.capacity_available;
            figures.capacity_unspent = stockpile.map(|stockpile| stockpile.available_ic);
        }
        if engine.turn() > turn.round {
            self.add_snapshot(world, options);
        }
        self.has_uncounted_steps = false;
        Ok(())
    }

    /// Records the nations that fell since the last read, with `round` as their round.
    pub(super) fn read_capitulations(&mut self, engine: &TurnEngine, round: u32) -> Progress<()> {
        let fallen = fallen_nations(world_of(engine)?);
        let new_falls = fallen.difference(&self.fallen).map(|nation| Capitulation {
            nation: nation.clone(),
            round,
        });
        self.record.capitulations.extend(new_falls);
        self.fallen = fallen;
        Ok(())
    }

    /// Adds what the seat said about its own turn.
    pub(super) fn add_diagnostics(&mut self, turn: &PowerTurn, diagnostics: SeatDiagnostics) {
        self.record.seat_diagnostics.push(SeatDiagnosticsRow {
            round: turn.round,
            major_power_id: turn.power.clone(),
            diagnostics,
        });
    }

    /// Reads the last values of a game that has ended, as far as the engine still gives them.
    ///
    /// Steps that no read has counted, those of a power turn that a fault cut off, show in the final
    /// totals and the final hash only. The round rows, the control changes, the capitulations and
    /// the snapshots hold counted turns, so they keep agreeing with each other.
    pub(super) fn read_end(&mut self, engine: &TurnEngine, options: &GameOptions) {
        if self.has_uncounted_steps {
            self.read_final_totals(engine);
        } else {
            self.read_totals(engine);
        }
        if let Ok(world) = engine.world() {
            self.note_state_hash(engine.state_hash().to_hex());
            if !self.has_uncounted_steps {
                // In the round in which the game ends, its end is the end of the round.
                self.add_snapshot(world, options);
            }
        }
    }

    /// Completes the record of a game that ended with `outcome`.
    pub(super) fn finish(mut self, outcome: GameOutcome) -> GameRecord {
        self.record.repeatable = match &outcome {
            GameOutcome::Forfeit { fault, .. } => fault.kind.is_repeatable(),
            _ => true,
        };
        self.record.outcome = outcome;
        self.record
    }

    /// Takes the victory-point totals as the final ones and returns them, unless the engine does not
    /// show them now; then the last ones stay.
    fn read_final_totals(&mut self, engine: &TurnEngine) -> Option<(i64, i64)> {
        let (allies, axis) = engine.victory_points().ok()?;
        self.record.allies_final_victory_points = Some(allies);
        self.record.axis_final_victory_points = Some(axis);
        Some((allies, axis))
    }

    /// Takes the victory-point totals as the final ones and as the totals of the running round.
    fn read_totals(&mut self, engine: &TurnEngine) {
        let Some((allies, axis)) = self.read_final_totals(engine) else {
            return;
        };
        let final_round = self.record.final_round;
        if let Some(row) = self.record.rounds.last_mut()
            && self.current_round == final_round
        {
            row.allies_victory_points = allies;
            row.axis_victory_points = axis;
        }
    }

    /// Adds the figures of a turn to the row of `round`, which is the last row once it exists.
    fn add_figures(&mut self, round: u32, figures: PowerRound) {
        let rounds = &mut self.record.rounds;
        match rounds.last_mut().filter(|row| row.round == round) {
            Some(row) => row.powers.push(figures),
            None => rounds.push(RoundRow {
                round,
                allies_victory_points: self.record.allies_final_victory_points.unwrap_or(0),
                axis_victory_points: self.record.axis_final_victory_points.unwrap_or(0),
                powers: vec![figures],
            }),
        }
    }

    /// Draws the map when the last played round is one that gets a snapshot and has none yet.
    fn add_snapshot(&mut self, world: &WorldState, options: &GameOptions) {
        let round = self.record.final_round;
        let is_due = round > 0
            && options
                .snapshot_every
                .and_then(|interval| round.checked_rem(interval))
                == Some(0);
        if let Some(snapshots) = &mut self.record.snapshots
            && is_due
            && snapshots
                .last()
                .is_none_or(|snapshot| snapshot.round != round)
        {
            snapshots.push(take_snapshot(world, round));
        }
    }

    /// Takes the figures of the turn that was just played.
    fn power_round(
        &self,
        world: &WorldState,
        options: &GameOptions,
        turn: &PowerTurn,
        effects: &TurnEffects,
    ) -> PowerRound {
        let position = PowerPosition::new(world, &turn.power);
        let forces = position.force_counts(options.support_wing_min_ground_attack);
        PowerRound {
            major_power_id: turn.power.clone(),
            at_war: position.is_at_war(),
            land_contact: position.has_land_contact(options.land_contact_reach),
            holds_capital: position.holds_capital(),
            ground_units: forces.ground_units,
            ground_strength: self.round_strengths.get(&turn.power).copied().unwrap_or(0),
            air_wings: forces.air_wings,
            ground_attack_air_wings: forces.ground_attack_air_wings,
            ships: forces.ships,
            rear_idle_ground_units: position.rear_idle_ground_units(&effects.used_units),
            own_turn_ground_strength_lost: effects.strength_lost,
            own_turn_enemy_ground_strength_destroyed: effects.enemy_strength_destroyed,
            ground_attacks: effects.ground_attacks,
            supported_ground_attacks: effects.supported_ground_attacks,
            // Only the end of the turn settles what the power could spend.
            capacity_available: None,
            capacity_unspent: None,
        }
    }
}

/// Returns the rear-idle ground units of `power` in its latest own turn, 0 before its first.
fn last_rear_idle_units(rounds: &[RoundRow], power: &MajorPowerId) -> u32 {
    rounds
        .iter()
        .rev()
        .flat_map(|row| row.powers.iter().rev())
        .find(|figures| figures.major_power_id == *power)
        .map_or(0, |figures| figures.rear_idle_ground_units)
}

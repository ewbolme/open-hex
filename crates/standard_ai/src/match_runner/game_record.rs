//! Counters, activity, capitulations, round digests and step log of a game while it is played.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    EconomyAction, GroundAction, MajorPowerId, NationId, PlayableSide, StaticScenario, TurnAction,
};
use turn_engine::ReplayStep;

use super::{MatchJob, MatchOptions};
use crate::match_summary::{
    CapitulationRecord, MatchOutcome, MatchSummary, PowerActivity, RoundDigest,
};
use crate::turn_player::PowerTurnReport;

/// Final values of a game with a usable session.
pub(super) struct FinalPosition {
    /// Round in which the game ended.
    pub(super) turn: u32,
    /// State hash in lower-case hexadecimal.
    pub(super) state_hash: String,
}

/// Victory points of both sides.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Scores {
    /// Victory points of the Allies.
    pub(super) allies: i64,
    /// Victory points of the Axis.
    pub(super) axis: i64,
}

/// Whose steps are recorded, and in which round.
#[derive(Debug, Clone)]
pub(super) struct PowerTurn {
    /// The active power.
    pub(super) major_power_id: MajorPowerId,
    /// Side of the power.
    pub(super) side: PlayableSide,
    /// The round.
    pub(super) turn: u32,
}

/// Everything that a summary says about a game except how it ended.
pub(super) struct GameRecord {
    power_turns: u32,
    applied_actions: u64,
    ground_attacks: u64,
    dropped_candidates: u64,
    degraded_objectives: u64,
    capitulations: Vec<CapitulationRecord>,
    fallen_nations: BTreeSet<NationId>,
    power_activity: BTreeMap<MajorPowerId, PowerActivity>,
    /// Last round counted as a round at war, per power, so that no round counts twice.
    last_round_at_war: BTreeMap<MajorPowerId, u32>,
    rounds: BTreeMap<u32, RoundDigest>,
    scores: Scores,
    /// The step log, or `None` when nobody needs it.
    steps: Option<Vec<ReplayStep>>,
}

impl GameRecord {
    /// Starts the record of a game on `scenario` in which nothing has happened yet.
    pub(super) fn new(scenario: &StaticScenario, options: &MatchOptions) -> Self {
        let power_activity = scenario
            .major_power_defs()
            .keys()
            .map(|power| (power.clone(), idle_activity(power.clone())))
            .collect();
        Self {
            power_turns: 0,
            applied_actions: 0,
            ground_attacks: 0,
            dropped_candidates: 0,
            degraded_objectives: 0,
            capitulations: Vec::new(),
            fallen_nations: BTreeSet::new(),
            power_activity,
            last_round_at_war: BTreeMap::new(),
            rounds: BTreeMap::new(),
            scores: Scores::default(),
            steps: (options.keep_steps || options.verify_replay).then(Vec::new),
        }
    }

    /// Counts a power turn that was played to its end.
    pub(super) fn record_report(&mut self, power_turn: &PowerTurn, report: PowerTurnReport) {
        self.power_turns = self.power_turns.saturating_add(1);
        add(
            &mut self.dropped_candidates,
            report.dropped_candidates.into(),
        );
        add(
            &mut self.degraded_objectives,
            report.degraded_objectives.into(),
        );
        if let Some(activity) = self.power_activity.get_mut(&power_turn.major_power_id) {
            activity.rounds_with_land_contact = activity
                .rounds_with_land_contact
                .saturating_add(report.land_contact.into());
        }
        self.record_steps(power_turn, report.steps);
    }

    /// Counts the actions among `steps` and appends the steps to the log.
    pub(super) fn record_steps(&mut self, power_turn: &PowerTurn, steps: Vec<ReplayStep>) {
        for step in &steps {
            if let ReplayStep::Action(action) = step {
                self.record_action(power_turn, action);
            }
        }
        if let Some(log) = &mut self.steps {
            log.extend(steps);
        }
    }

    /// Counts one action for the game, its round and the power that took it.
    fn record_action(&mut self, power_turn: &PowerTurn, action: &TurnAction) {
        let is_attack = matches!(
            action,
            TurnAction::Ground {
                action: GroundAction::AttackHex { .. }
            }
        );
        add(&mut self.applied_actions, 1);
        add(&mut self.ground_attacks, is_attack.into());

        let digest = self.round_digest(power_turn.turn);
        add(&mut digest.applied_actions, 1);
        let side_attacks = match power_turn.side {
            PlayableSide::Allies => &mut digest.allied_ground_attacks,
            PlayableSide::Axis => &mut digest.axis_ground_attacks,
        };
        add(side_attacks, is_attack.into());

        if let Some(activity) = self.power_activity.get_mut(&power_turn.major_power_id) {
            add(&mut activity.ground_attacks, is_attack.into());
            match action {
                TurnAction::Economy {
                    action: EconomyAction::QueueProduction { .. },
                } => add(&mut activity.production_orders, 1),
                TurnAction::Economy {
                    action: EconomyAction::InvestResearch { .. },
                } => add(&mut activity.research_investments, 1),
                _ => {}
            }
        }
    }

    /// Records each nation of `capitulated_nations` the first time it is seen, with round `turn`.
    pub(super) fn record_capitulations(&mut self, turn: u32, capitulated_nations: Vec<NationId>) {
        for nation in capitulated_nations {
            if self.fallen_nations.insert(nation.clone()) {
                self.capitulations.push(CapitulationRecord { nation, turn });
            }
        }
    }

    /// Counts round `turn` as a round at war for each of `powers`, once however often it is seen.
    pub(super) fn record_powers_at_war(&mut self, turn: u32, powers: Vec<MajorPowerId>) {
        for power in powers {
            let Some(activity) = self.power_activity.get_mut(&power) else {
                continue;
            };
            if self.last_round_at_war.insert(power, turn) != Some(turn) {
                activity.rounds_at_war = activity.rounds_at_war.saturating_add(1);
            }
        }
    }

    /// Takes over the latest scores.
    pub(super) fn set_scores(&mut self, scores: Scores) {
        self.scores = scores;
    }

    /// Makes sure that round `turn` has a digest and that it shows the latest scores.
    pub(super) fn open_round(&mut self, turn: u32) {
        let scores = self.scores;
        let digest = self.round_digest(turn);
        digest.allied_victory_points = scores.allies;
        digest.axis_victory_points = scores.axis;
    }

    /// Returns the digest of round `turn`, a new one when the round has none.
    fn round_digest(&mut self, turn: u32) -> &mut RoundDigest {
        let scores = self.scores;
        self.rounds.entry(turn).or_insert_with(|| RoundDigest {
            turn,
            allied_victory_points: scores.allies,
            axis_victory_points: scores.axis,
            applied_actions: 0,
            allied_ground_attacks: 0,
            axis_ground_attacks: 0,
            capitulations: Vec::new(),
        })
    }

    /// Returns the step log, or `None` when it is not kept.
    pub(super) fn steps(&self) -> Option<&[ReplayStep]> {
        self.steps.as_deref()
    }

    /// Builds the summary of the finished game. Without a `final_position` it has no final values.
    pub(super) fn into_summary(
        self,
        job: &MatchJob,
        options: &MatchOptions,
        outcome: MatchOutcome,
        final_position: Option<FinalPosition>,
        replay_verified: Option<bool>,
    ) -> MatchSummary {
        let rounds = options
            .record_rounds
            .then(|| digests_with_capitulations(self.rounds, &self.capitulations));
        let final_scores = final_position.as_ref().map(|_| self.scores);
        let (final_turn, final_state_hash) = final_position
            .map(|position| (position.turn, position.state_hash))
            .unzip();
        MatchSummary {
            scenario_id: job.scenario_id.clone(),
            seed: job.seed,
            outcome,
            final_turn,
            final_state_hash,
            allied_victory_points: final_scores.map(|scores| scores.allies),
            axis_victory_points: final_scores.map(|scores| scores.axis),
            power_turns: self.power_turns,
            applied_actions: self.applied_actions,
            ground_attacks: self.ground_attacks,
            dropped_candidates: self.dropped_candidates,
            degraded_objectives: self.degraded_objectives,
            capitulations: self.capitulations,
            power_activity: self.power_activity.into_values().collect(),
            replay_verified,
            rounds,
            steps: self.steps.filter(|_| options.keep_steps),
        }
    }
}

/// Builds the activity of a power that has done nothing yet.
fn idle_activity(major_power_id: MajorPowerId) -> PowerActivity {
    PowerActivity {
        major_power_id,
        rounds_at_war: 0,
        rounds_with_land_contact: 0,
        ground_attacks: 0,
        production_orders: 0,
        research_investments: 0,
    }
}

/// Lists the digests in round order, each with the nations that fell in its round.
fn digests_with_capitulations(
    mut rounds: BTreeMap<u32, RoundDigest>,
    capitulations: &[CapitulationRecord],
) -> Vec<RoundDigest> {
    for record in capitulations {
        if let Some(digest) = rounds.get_mut(&record.turn) {
            digest.capitulations.push(record.nation.clone());
        }
    }
    rounds.into_values().collect()
}

/// Adds `amount` to `counter`, which stays at its highest value instead of overflowing.
fn add(counter: &mut u64, amount: u64) {
    *counter = counter.saturating_add(amount);
}

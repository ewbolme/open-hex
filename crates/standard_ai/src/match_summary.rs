//! The record of one AI-versus-AI game. It holds no wall-clock time, so it is deterministic.

use serde::{Deserialize, Serialize};
use sim_core::{MajorPowerId, NationId, PlayableSide};
use turn_engine::ReplayStep;

use crate::error::StandardAiErrorCode;

/// How a game ended.
///
/// Serialized with a `kind` field, for example `{"kind":"victory","side":"allies"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MatchOutcome {
    /// One side won.
    Victory {
        /// Winning side.
        side: PlayableSide,
    },
    /// The game was stopped at the requested round limit.
    RoundLimitReached,
    /// The game could not be played to its end, or its replay did not match.
    Failed {
        /// Machine-readable reason.
        code: StandardAiErrorCode,
        /// Explanation for a developer.
        message: String,
        /// Round of the failure, when known.
        turn: Option<u32>,
        /// Power whose turn failed, when known.
        major_power_id: Option<MajorPowerId>,
    },
}

/// The fall of one nation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapitulationRecord {
    /// Nation that fell.
    pub nation: NationId,
    /// First round in which the public diplomacy view shows the nation as capitulated.
    pub turn: u32,
}

/// What one major power did over a whole game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerActivity {
    /// The power.
    pub major_power_id: MajorPowerId,
    /// Rounds in which the power was at war.
    pub rounds_at_war: u32,
    /// Rounds at war with a hostile hex in reach by land of at least one theatre.
    pub rounds_with_land_contact: u32,
    /// Ground attacks committed.
    pub ground_attacks: u64,
    /// Production orders committed.
    pub production_orders: u64,
    /// Research investments committed.
    pub research_investments: u64,
}

/// What happened in one round of a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundDigest {
    /// The round.
    pub turn: u32,
    /// Victory points of the Allies.
    pub allied_victory_points: i64,
    /// Victory points of the Axis.
    pub axis_victory_points: i64,
    /// Actions applied in the round.
    pub applied_actions: u64,
    /// Ground attacks by the powers of the Allies.
    pub allied_ground_attacks: u64,
    /// Ground attacks by the powers of the Axis.
    pub axis_ground_attacks: u64,
    /// Nations that fell in the round.
    pub capitulations: Vec<NationId>,
}

/// Result and counters of one game. The counters of a failed game hold what was counted up to the
/// failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchSummary {
    /// Scenario identifier of the job.
    pub scenario_id: String,
    /// Match seed of the job.
    pub seed: u64,
    /// How the game ended.
    pub outcome: MatchOutcome,
    /// Round in which the game ended, or `None` without a usable session.
    pub final_turn: Option<u32>,
    /// Final state hash in lower-case hexadecimal, or `None` without a usable session.
    pub final_state_hash: Option<String>,
    /// Final victory points of the Allies, or `None` without a usable session.
    pub allied_victory_points: Option<i64>,
    /// Final victory points of the Axis, or `None` without a usable session.
    pub axis_victory_points: Option<i64>,
    /// Power turns played.
    pub power_turns: u32,
    /// Actions applied.
    pub applied_actions: u64,
    /// Ground attacks among the applied actions.
    pub ground_attacks: u64,
    /// Candidates the engine refused.
    pub dropped_candidates: u64,
    /// Objectives the executor degraded.
    pub degraded_objectives: u64,
    /// Nations that fell.
    pub capitulations: Vec<CapitulationRecord>,
    /// Activity of each major power.
    pub power_activity: Vec<PowerActivity>,
    /// Whether the replay gave the same hash, or `None` when no replay was asked for or the game
    /// failed before there was anything to compare.
    pub replay_verified: Option<bool>,
    /// One digest per round, or `None` when they were not asked for.
    pub rounds: Option<Vec<RoundDigest>>,
    /// The step log, or `None` when it was not asked for.
    ///
    /// Left out of the serialized summary, because `ReplayStep` has no serialized form; a
    /// deserialized summary has `None`.
    #[serde(skip)]
    pub steps: Option<Vec<ReplayStep>>,
}

impl MatchSummary {
    /// Builds the summary of a game that failed before its first power turn.
    ///
    /// The outcome is [`MatchOutcome::Failed`] with `code` and `message`, every counter is zero and
    /// every optional value is absent.
    pub fn failed_before_start(
        scenario_id: String,
        seed: u64,
        code: StandardAiErrorCode,
        message: String,
    ) -> Self {
        Self {
            scenario_id,
            seed,
            outcome: MatchOutcome::Failed {
                code,
                message,
                turn: None,
                major_power_id: None,
            },
            final_turn: None,
            final_state_hash: None,
            allied_victory_points: None,
            axis_victory_points: None,
            power_turns: 0,
            applied_actions: 0,
            ground_attacks: 0,
            dropped_candidates: 0,
            degraded_objectives: 0,
            capitulations: Vec::new(),
            power_activity: Vec::new(),
            replay_verified: None,
            rounds: None,
            steps: None,
        }
    }
}

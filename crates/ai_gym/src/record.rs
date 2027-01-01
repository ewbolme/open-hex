//! The record of one game (design §2.3.1) and its reading from a file.

use std::fmt::Display;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sim_core::{HexCoord, MajorPowerId, NationId, PlayableSide};
use turn_engine::ReplayStep;

use crate::error::{GymError, GymErrorCode};
use crate::seat::{SeatDescription, SeatDiagnostics, SeatFault};

/// Everything the referee recorded about one game. An absent value is written as `null` in JSON,
/// and a missing key of an optional value reads as absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameRecord {
    /// Identifier of the scenario.
    pub scenario_id: String,
    /// Bundle hash of the scenario in lower-case hex.
    pub scenario_bundle_hash: String,
    /// Match seed.
    pub seed: u64,
    /// Entry that played the Allies.
    pub allies_entry: String,
    /// Entry that played the Axis.
    pub axis_entry: String,
    /// Description of the Allied seat, absent when it did not start.
    pub allies: Option<SeatDescription>,
    /// Description of the Axis seat, absent when it did not start.
    pub axis: Option<SeatDescription>,
    /// Protocol number of the gym.
    pub gym_protocol: u32,
    /// Baseline commit of the run.
    pub baseline_commit: Option<String>,
    /// Whether that baseline was clean; absent without a baseline commit.
    pub baseline_clean: Option<bool>,
    /// Reach that was used for land contact.
    pub land_contact_reach: u32,
    /// Ground-attack value that was used for ground-attack wings.
    pub support_wing_min_ground_attack: u32,
    /// Nations of the scenario in identifier order.
    pub nations: Vec<NationId>,
    /// Every hex with victory points.
    pub victory_hexes: Vec<VictoryHex>,
    /// Allied victory points before the first turn.
    pub allies_starting_victory_points: Option<i64>,
    /// Axis victory points before the first turn.
    pub axis_starting_victory_points: Option<i64>,
    /// How the game ended.
    pub outcome: GameOutcome,
    /// Whether another run must give the same record.
    pub repeatable: bool,
    /// Last round that was played, 0 when none was.
    pub final_round: u32,
    /// Last state hash the referee read, in lower-case hex.
    pub final_state_hash: Option<String>,
    /// Last Allied victory points the referee read.
    pub allies_final_victory_points: Option<i64>,
    /// Last Axis victory points the referee read.
    pub axis_final_victory_points: Option<i64>,
    /// One row per round.
    pub rounds: Vec<RoundRow>,
    /// What the seats said about their own turns.
    pub seat_diagnostics: Vec<SeatDiagnosticsRow>,
    /// Every capitulation.
    pub capitulations: Vec<Capitulation>,
    /// Every control change of a victory hex.
    pub control_changes: Vec<ControlChange>,
    /// Every victory hex that a side lost while none of its ground units stood on it.
    pub lost_undefended: Vec<LostUndefended>,
    /// Every applied step, when they were kept.
    #[serde(default, with = "crate::step_form::optional_steps")]
    pub steps: Option<Vec<ReplayStep>>,
    /// Map snapshots, when they were asked for.
    pub snapshots: Option<Vec<MapSnapshot>>,
}

impl GameRecord {
    /// Checks that the game was played on the scenario with `bundle_hash`, the one that the user
    /// named.
    ///
    /// # Errors
    ///
    /// Returns the problem in words, which the caller completes with the name of the record.
    pub(crate) fn check_scenario(&self, bundle_hash: &str) -> Result<(), String> {
        if self.scenario_bundle_hash == bundle_hash {
            return Ok(());
        }
        Err(format!(
            "it is of another scenario, {} with the bundle hash {}, while --scenario has \
             {bundle_hash}",
            self.scenario_id, self.scenario_bundle_hash
        ))
    }
}

/// How a game ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum GameOutcome {
    /// A side won.
    Victory {
        /// The winner.
        side: PlayableSide,
    },
    /// The game was stopped after the last round of the run.
    RoundLimitReached,
    /// A seat was at fault.
    Forfeit {
        /// Side of the seat at fault.
        side: PlayableSide,
        /// What it did.
        fault: SeatFault,
    },
    /// The referee's engine failed.
    EngineFailure {
        /// What failed.
        message: String,
    },
}

impl GameOutcome {
    /// Tells whether the game was played to an end that counts: a victory or the round limit.
    pub(crate) const fn is_complete(&self) -> bool {
        matches!(self, Self::Victory { .. } | Self::RoundLimitReached)
    }
}

/// Who holds a hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HexSide {
    /// A major power of the Allies controls it.
    Allies,
    /// A major power of the Axis controls it.
    Axis,
    /// No major power of a playable side controls it.
    Neutral,
}

/// A hex with victory points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VictoryHex {
    /// The hex.
    pub hex: HexCoord,
    /// Name of its city, when it has one.
    pub name: Option<String>,
    /// Its victory points.
    pub victory_points: u16,
    /// Who held it before the first turn.
    pub start_side: HexSide,
}

/// What a round looked like at its end, and the power turns in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundRow {
    /// The round, from 1.
    pub round: u32,
    /// Allied victory points at its end.
    pub allies_victory_points: i64,
    /// Axis victory points at its end.
    pub axis_victory_points: i64,
    /// One row for each power that took a turn, in the order of the turns.
    pub powers: Vec<PowerRound>,
}

/// One power turn in figures, all taken by the referee.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerRound {
    /// The power.
    pub major_power_id: MajorPowerId,
    /// Whether it was at war with a nation.
    pub at_war: bool,
    /// Whether a ground unit of it could reach a hostile hex over land.
    pub land_contact: bool,
    /// False while the other side holds its capital.
    pub holds_capital: bool,
    /// Ground units it controls.
    pub ground_units: u32,
    /// Strength of its ground units at the start of the round, in basis points.
    pub ground_strength: u64,
    /// Air wings it controls.
    pub air_wings: u32,
    /// Air wings of a type that is meant for ground support.
    pub ground_attack_air_wings: u32,
    /// Ships it controls.
    pub ships: u32,
    /// Ground units left idle away from the front and from victory hexes.
    pub rear_idle_ground_units: u32,
    /// Ground strength it lost in its own turn.
    pub own_turn_ground_strength_lost: u64,
    /// Ground strength of the other side destroyed in its own turn.
    pub own_turn_enemy_ground_strength_destroyed: u64,
    /// Applied ground attacks.
    pub ground_attacks: u32,
    /// Ground attacks that an air wing could support.
    pub supported_ground_attacks: u32,
    /// Industrial capacity before the turn.
    pub capacity_available: Option<i64>,
    /// Industrial capacity left after the turn.
    pub capacity_unspent: Option<i64>,
}

/// What a seat said about one of its turns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatDiagnosticsRow {
    /// Round of the turn.
    pub round: u32,
    /// The power that played.
    pub major_power_id: MajorPowerId,
    /// What the seat said.
    pub diagnostics: SeatDiagnostics,
}

/// The fall of a nation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capitulation {
    /// The nation.
    pub nation: NationId,
    /// Round in which it fell.
    pub round: u32,
}

/// A victory hex that changed hands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlChange {
    /// The hex.
    pub hex: HexCoord,
    /// Name of its city, when it has one.
    pub name: Option<String>,
    /// Round of the change.
    pub round: u32,
    /// Who held it before.
    pub from_side: HexSide,
    /// Who holds it now.
    pub to_side: HexSide,
}

/// A victory hex that fell although no ground unit of its side stood on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LostUndefended {
    /// The hex.
    pub hex: HexCoord,
    /// Round of the loss.
    pub round: u32,
    /// The power that controlled its owner.
    pub major_power_id: MajorPowerId,
    /// Rear-idle ground units of that power in its last own turn.
    pub rear_idle_ground_units: u32,
}

/// The map at the end of a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapSnapshot {
    /// The round.
    pub round: u32,
    /// Per hex, an index into the record's `nations`, or -1 for none.
    pub owners: Vec<i32>,
    /// Per hex, the major power that controls its owner.
    pub controllers: Vec<Option<MajorPowerId>>,
    /// Ground units on the map.
    pub ground_units: Vec<SnapshotGroundUnit>,
}

/// A ground unit in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotGroundUnit {
    /// Where it stands.
    pub hex: HexCoord,
    /// Index of its owner in the record's `nations`.
    pub nation: i32,
}

/// Builds the `BadArguments` error of a record that has `problem`. Its `label` is its file or what
/// else the caller knows it by.
pub(crate) fn refuse_record(label: impl Display, problem: &str) -> GymError {
    GymError::new(
        GymErrorCode::BadArguments,
        format!("record {label}: {problem}"),
    )
}

/// Reads the saved record at `path`, refusing anything that is not exactly a record.
///
/// # Errors
///
/// Returns `RecordLoad` when the file cannot be read or parsed.
pub fn load_record(path: &Path) -> Result<GameRecord, GymError> {
    let refuse = |problem: String| {
        let message = format!("record {}: {problem}", path.display());
        GymError::new(GymErrorCode::RecordLoad, message)
    };
    let text = fs::read_to_string(path).map_err(|error| refuse(error.to_string()))?;
    serde_json::from_str(&text).map_err(|error| refuse(format!("is not a game record: {error}")))
}

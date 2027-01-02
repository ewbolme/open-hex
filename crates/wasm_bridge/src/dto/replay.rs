//! Moves and status of the replay slot.

use scenario_schema::{MajorPowerId, PlayableSide};
use serde::{Deserialize, Serialize};
use sim_core::DigestHex;

/// `ReplayMoveDto` of design §2.7.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReplayMoveDto {
    /// Go to the state after the turn of this number; 0 is the start.
    ToTurn {
        /// Number of the turn.
        turn_seq: u32,
    },
    /// Go one turn on.
    StepForward {},
    /// Go one turn back.
    StepBackward {},
}

/// `ReplayStatusDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct ReplayStatusDto {
    /// Identifier of the match.
    pub match_id: String,
    /// Number of the turn after which the replay stands.
    pub turn_seq: u32,
    /// Number of the last turn of the match.
    pub latest_turn_seq: u32,
    /// The round at this point.
    pub turn: u32,
    /// The playable side whose power is active at this point.
    pub active_side: PlayableSide,
    /// The power whose turn it is at this point.
    pub active_power: MajorPowerId,
    /// The side that has won at this point.
    pub victor: Option<PlayableSide>,
    /// Hash of the state at this point.
    pub state_hash: DigestHex,
    /// The view epoch of the replay (design §2.4.1).
    pub view_epoch: u32,
}

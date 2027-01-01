//! What a record tells about nations, hexes and scores over time, as milestones ask for it.

use sim_core::{HexCoord, NationId, PlayableSide};

use crate::record::{GameOutcome, GameRecord, HexSide};

/// Who held one victory hex from some moment on.
pub(super) struct Holding {
    /// Round in which the holder took it, or `None` for the holder before the first turn.
    pub(super) since_round: Option<u32>,
    /// The holder.
    pub(super) side: HexSide,
}

/// The highest victory-point total of a side.
pub(super) struct Peak {
    /// First round at whose end the side had it.
    pub(super) round: u32,
    /// The total.
    pub(super) victory_points: i64,
}

/// Tells whether the game broke off, so that later rounds could still have changed a verdict.
pub(super) fn is_broken_off(record: &GameRecord) -> bool {
    match record.outcome {
        GameOutcome::Victory { .. } | GameOutcome::RoundLimitReached => false,
        GameOutcome::Forfeit { .. } | GameOutcome::EngineFailure { .. } => true,
    }
}

/// Returns the round in which `nation` fell.
pub(super) fn fall_round(record: &GameRecord, nation: &NationId) -> Option<u32> {
    record
        .capitulations
        .iter()
        .find(|fall| fall.nation == *nation)
        .map(|fall| fall.round)
}

/// Lists the holders of `hex` up to the end of `last_round` in order. The list is empty when the
/// record does not follow the hex.
pub(super) fn holdings(record: &GameRecord, hex: HexCoord, last_round: u32) -> Vec<Holding> {
    let start = record.victory_hexes.iter().find(|entry| entry.hex == hex);
    let Some(start) = start else {
        return Vec::new();
    };
    let first = Holding {
        since_round: None,
        side: start.start_side,
    };
    let changes = record
        .control_changes
        .iter()
        .filter(|change| change.hex == hex && change.round <= last_round)
        .map(|change| Holding {
            since_round: Some(change.round),
            side: change.to_side,
        });
    std::iter::once(first).chain(changes).collect()
}

/// Returns the name of `hex` for readers: its city, or else its coordinates.
pub(super) fn hex_name(record: &GameRecord, hex: HexCoord) -> String {
    record
        .victory_hexes
        .iter()
        .find(|entry| entry.hex == hex)
        .and_then(|entry| entry.name.clone())
        .unwrap_or_else(|| format!("hex ({}, {})", hex.x, hex.y))
}

/// Returns the victory points that `side` had before the first turn.
pub(super) fn starting_victory_points(record: &GameRecord, side: PlayableSide) -> Option<i64> {
    match side {
        PlayableSide::Allies => record.allies_starting_victory_points,
        PlayableSide::Axis => record.axis_starting_victory_points,
    }
}

/// Finds the highest total that `side` had at the end of a round.
pub(super) fn score_peak(record: &GameRecord, side: PlayableSide) -> Option<Peak> {
    let totals = record.rounds.iter().map(|row| Peak {
        round: row.round,
        victory_points: match side {
            PlayableSide::Allies => row.allies_victory_points,
            PlayableSide::Axis => row.axis_victory_points,
        },
    });
    totals.reduce(|highest, next| {
        if next.victory_points > highest.victory_points {
            next
        } else {
            highest
        }
    })
}

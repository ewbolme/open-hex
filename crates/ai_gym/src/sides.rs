//! The two playable sides, their names and how a hex relates to them.

use sim_core::{PlayableSide, SideDef, SideId, StaticScenario};

use crate::record::HexSide;

/// Returns the side that plays against `side`.
pub(crate) const fn opposing_side(side: PlayableSide) -> PlayableSide {
    match side {
        PlayableSide::Allies => PlayableSide::Axis,
        PlayableSide::Axis => PlayableSide::Allies,
    }
}

/// Returns the name of `side` for readers.
pub(crate) const fn side_name(side: PlayableSide) -> &'static str {
    match side {
        PlayableSide::Allies => "Allies",
        PlayableSide::Axis => "Axis",
    }
}

/// Returns the playable side that `side_id` stands for, or `None` for a neutral's own side.
pub(crate) fn playable_side(scenario: &StaticScenario, side_id: &SideId) -> Option<PlayableSide> {
    match scenario.sides().get(side_id) {
        Some(SideDef::Playable { side }) => Some(*side),
        Some(SideDef::Neutral) | None => None,
    }
}

impl HexSide {
    /// Returns the side of a hex whose controller is on `side`, or on neither playable side.
    pub(crate) const fn of(side: Option<PlayableSide>) -> Self {
        match side {
            Some(PlayableSide::Allies) => Self::Allies,
            Some(PlayableSide::Axis) => Self::Axis,
            None => Self::Neutral,
        }
    }
}

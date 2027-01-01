//! Milestone files: history milestones and competence thresholds (design §2.4).
#![expect(clippy::unimplemented, reason = "stub of the red phase")]

use std::path::Path;

use sim_core::{HexCoord, NationId, PlayableSide, StaticScenario};

use crate::error::GymError;

/// What a pack's owner expects of a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expectations {
    /// History milestones in the order of the file.
    pub milestones: Vec<Milestone>,
    /// Thresholds of the competence checks, when the file has a `[competence]` table.
    pub competence: Option<CompetenceThresholds>,
}

/// A dated expectation, met when all its conditions are met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    /// Identifier.
    pub id: String,
    /// One sentence for reports.
    pub text: String,
    /// One or more conditions.
    pub conditions: Vec<MilestoneCondition>,
}

/// One condition of a milestone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MilestoneCondition {
    /// All `nations` fall in the window.
    Capitulates {
        /// The nations.
        nations: Vec<NationId>,
        /// First round of the window.
        from_round: u32,
        /// Last round of the window.
        to_round: u32,
    },
    /// `nation` never falls.
    NeverCapitulates {
        /// The nation.
        nation: NationId,
    },
    /// `side` holds all `hexes` at the end of a round.
    SideHolds {
        /// The side.
        side: PlayableSide,
        /// The hexes.
        hexes: Vec<HexCoord>,
        /// The round.
        at_round: u32,
    },
    /// `side` never holds any of `hexes`.
    SideNeverHolds {
        /// The side.
        side: PlayableSide,
        /// The hexes.
        hexes: Vec<HexCoord>,
    },
    /// `side` holds `hex` again from a round of the window to its end.
    SideRegains {
        /// The side.
        side: PlayableSide,
        /// The hex.
        hex: HexCoord,
        /// First round of the window.
        from_round: u32,
        /// Last round of the window.
        to_round: u32,
    },
    /// The highest score of `side` is first reached in the window and is high enough.
    ScorePeaks {
        /// The side.
        side: PlayableSide,
        /// First round of the window.
        from_round: u32,
        /// Last round of the window.
        to_round: u32,
        /// Least peak in percent of the side's starting total.
        at_least_percent_of_start: u32,
    },
    /// `side` wins.
    Victor {
        /// The side.
        side: PlayableSide,
    },
}

/// The `[competence]` table. A check without all its thresholds does not apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompetenceThresholds {
    /// Least `exchange_percent`.
    pub min_exchange_percent: Option<i64>,
    /// Ground attacks from which the exchange is checked.
    pub min_attacks_for_exchange: Option<u32>,
    /// Most `worst_ten_round_own_turn_loss_percent`.
    pub max_ten_round_own_turn_loss_percent: Option<i64>,
    /// Most `unspent_capacity_percent`.
    pub max_unspent_capacity_percent: Option<i64>,
    /// Least `supported_attack_percent`.
    pub min_supported_attack_percent: Option<i64>,
    /// Most `rear_idle_ground_percent`.
    pub max_rear_idle_ground_percent: Option<i64>,
    /// Most `victory_hexes_lost_undefended_with_rear_idle_units`.
    pub max_victory_hexes_lost_undefended_with_rear_idle_units: Option<u32>,
    /// Most rounds from the first round at war without land contact to land contact.
    pub max_rounds_to_land_contact: Option<u32>,
    /// Rounds at war from which land contact is checked.
    pub min_rounds_at_war_for_land_contact: Option<u32>,
    /// Most steps over land at which a hostile hex counts as in contact; 6 by default.
    pub land_contact_reach: u32,
    /// Ground-attack value from which an air wing counts as a ground-attack wing; 1 by default.
    pub support_wing_min_ground_attack: u32,
}

/// Reads the milestone file at `path` and checks it against `scenario`.
///
/// # Errors
///
/// Returns `ExpectationsLoad`, with a message that names the milestone or key at fault, when the
/// file cannot be read or is refused.
pub fn load_expectations(path: &Path, scenario: &StaticScenario) -> Result<Expectations, GymError> {
    let _ = (path, scenario);
    unimplemented!()
}

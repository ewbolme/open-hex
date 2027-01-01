//! Milestones and milestone files of the border war.

use ai_gym::{CompetenceThresholds, Expectations, Milestone, MilestoneCondition};
use ai_gym::{GameRecord, MilestoneResult, score_history};
use sim_core::{HexCoord, NationId, PlayableSide};

/// Milestone file with a milestone that the small war always meets, one that it never meets, and
/// two thresholds: no power can miss that of the unspent capacity, and every power that leaves its
/// unit in the rear alone misses that of the idle units.
pub const BORDER_MILESTONES: &str = r#"
[[milestone]]
id = "B-1"
text = "The Allies hold London after the first round"
conditions = [{ kind = "side_holds", side = "allies", hexes = [{ x = 0, y = 0 }], at_round = 1 }]

[[milestone]]
id = "B-2"
text = "Germany capitulates at once"
conditions = [
  { kind = "capitulates", nations = [{ kind = "major", id = "germany" }], from_round = 1, to_round = 1 },
]

[competence]
max_rear_idle_ground_percent = 0
max_unspent_capacity_percent = 100
"#;

/// Judges one condition on `record`.
pub fn judge(record: &GameRecord, condition: MilestoneCondition) -> MilestoneResult {
    judge_all(record, vec![condition])
}

/// Judges one milestone with `conditions` on `record`.
pub fn judge_all(record: &GameRecord, conditions: Vec<MilestoneCondition>) -> MilestoneResult {
    let expectations = Expectations {
        milestones: vec![milestone("T-1", conditions)],
        competence: None,
    };
    let mut score = score_history(record, &expectations);
    assert_eq!(score.milestones.len(), 1, "one result per milestone");
    score.milestones.remove(0)
}

/// Builds the fall of `nations` in a window.
pub fn capitulates(nations: &[NationId], from_round: u32, to_round: u32) -> MilestoneCondition {
    MilestoneCondition::Capitulates {
        nations: nations.to_vec(),
        from_round,
        to_round,
    }
}

/// Builds the condition that `nation` never falls.
pub fn never_capitulates(nation: NationId) -> MilestoneCondition {
    MilestoneCondition::NeverCapitulates { nation }
}

/// Builds the holding of `hexes` at a round.
pub fn side_holds(side: PlayableSide, hexes: &[HexCoord], at_round: u32) -> MilestoneCondition {
    MilestoneCondition::SideHolds {
        side,
        hexes: hexes.to_vec(),
        at_round,
    }
}

/// Builds the condition that `side` never holds one of `hexes`.
pub fn side_never_holds(side: PlayableSide, hexes: &[HexCoord]) -> MilestoneCondition {
    MilestoneCondition::SideNeverHolds {
        side,
        hexes: hexes.to_vec(),
    }
}

/// Builds the retaking of `hex` in a window.
pub fn side_regains(
    side: PlayableSide,
    hex: HexCoord,
    from_round: u32,
    to_round: u32,
) -> MilestoneCondition {
    MilestoneCondition::SideRegains {
        side,
        hex,
        from_round,
        to_round,
    }
}

/// Builds a peak of the Axis score in a window.
pub fn axis_peaks(
    from_round: u32,
    to_round: u32,
    at_least_percent_of_start: u32,
) -> MilestoneCondition {
    MilestoneCondition::ScorePeaks {
        side: PlayableSide::Axis,
        from_round,
        to_round,
        at_least_percent_of_start,
    }
}

/// Builds a milestone.
pub fn milestone(id: &str, conditions: Vec<MilestoneCondition>) -> Milestone {
    Milestone {
        id: id.to_owned(),
        text: format!("Text of {id}"),
        conditions,
    }
}

/// Builds thresholds without any check; the two values used in play have their defaults.
pub fn no_thresholds() -> CompetenceThresholds {
    CompetenceThresholds {
        min_exchange_percent: None,
        min_attacks_for_exchange: None,
        max_ten_round_own_turn_loss_percent: None,
        max_unspent_capacity_percent: None,
        min_supported_attack_percent: None,
        max_rear_idle_ground_percent: None,
        max_victory_hexes_lost_undefended_with_rear_idle_units: None,
        max_rounds_to_land_contact: None,
        min_rounds_at_war_for_land_contact: None,
        land_contact_reach: 6,
        support_wing_min_ground_attack: 1,
    }
}

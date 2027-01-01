//! Milestone files: history milestones and competence thresholds (design §2.4).

use std::fs;
use std::path::Path;

use serde::Deserialize;
use sim_core::{HexCoord, NationId, PlayableSide, StaticScenario};

use crate::error::{GymError, GymErrorCode};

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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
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
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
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
    #[serde(default = "default_land_contact_reach")]
    pub land_contact_reach: u32,
    /// Ground-attack value from which an air wing counts as a ground-attack wing; 1 by default.
    #[serde(default = "default_support_wing_min_ground_attack")]
    pub support_wing_min_ground_attack: u32,
}

/// Returns the land-contact reach of a run without a milestone file or without the key.
pub(crate) const fn default_land_contact_reach() -> u32 {
    6
}

/// Returns the least ground-attack value of a ground-attack wing in a run without a milestone file
/// or without the key.
pub(crate) const fn default_support_wing_min_ground_attack() -> u32 {
    1
}

/// The file as TOML has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectationsForm {
    /// The `[[milestone]]` tables.
    #[serde(default)]
    milestone: Vec<MilestoneForm>,
    /// The `[competence]` table.
    competence: Option<CompetenceThresholds>,
}

/// A `[[milestone]]` table. Its conditions are converted one by one, so that the message about a
/// wrong one can name the milestone.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MilestoneForm {
    /// Identifier.
    id: String,
    /// One sentence for reports.
    text: String,
    /// The condition tables.
    conditions: Vec<toml::Value>,
}

/// Reads the milestone file at `path` and checks it against `scenario`.
///
/// # Errors
///
/// Returns `ExpectationsLoad`, with a message that names the milestone or key at fault, when the
/// file cannot be read or is refused.
pub fn load_expectations(path: &Path, scenario: &StaticScenario) -> Result<Expectations, GymError> {
    let refuse = |problem: String| {
        let message = format!("milestone file {}: {problem}", path.display());
        GymError::new(GymErrorCode::ExpectationsLoad, message)
    };
    let text = fs::read_to_string(path).map_err(|error| refuse(error.to_string()))?;
    let form: ExpectationsForm =
        toml::from_str(&text).map_err(|error| refuse(error.to_string()))?;
    let milestones = form
        .milestone
        .into_iter()
        .map(|milestone| read_milestone(milestone, scenario))
        .collect::<Result<Vec<_>, _>>()
        .map_err(refuse)?;
    Ok(Expectations {
        milestones,
        competence: form.competence,
    })
}

/// Converts and checks one milestone. The error names it.
fn read_milestone(form: MilestoneForm, scenario: &StaticScenario) -> Result<Milestone, String> {
    let MilestoneForm {
        id,
        text,
        conditions,
    } = form;
    if conditions.is_empty() {
        return Err(format!("milestone {id}: conditions is empty"));
    }
    let conditions = (1..)
        .zip(conditions)
        .map(|(position, table)| {
            let describe =
                |problem: String| format!("milestone {id}, condition {position}: {problem}");
            let condition = table
                .try_into::<MilestoneCondition>()
                .map_err(|error| describe(error.message().to_owned()))?;
            check_condition(&condition, scenario).map_err(describe)?;
            Ok(condition)
        })
        .collect::<Result<_, String>>()?;
    Ok(Milestone {
        id,
        text,
        conditions,
    })
}

/// Checks that `condition` can be judged on a game of `scenario`.
fn check_condition(
    condition: &MilestoneCondition,
    scenario: &StaticScenario,
) -> Result<(), String> {
    match condition {
        MilestoneCondition::Capitulates {
            nations,
            from_round,
            to_round,
        } => {
            check_window(*from_round, *to_round)?;
            check_each("nations", nations, |nation| check_nation(nation, scenario))
        }
        MilestoneCondition::NeverCapitulates { nation } => check_nation(nation, scenario),
        MilestoneCondition::SideHolds { hexes, .. }
        | MilestoneCondition::SideNeverHolds { hexes, .. } => {
            check_each("hexes", hexes, |hex| check_hex(*hex, scenario))
        }
        MilestoneCondition::SideRegains {
            hex,
            from_round,
            to_round,
            ..
        } => {
            check_window(*from_round, *to_round)?;
            check_hex(*hex, scenario)
        }
        MilestoneCondition::ScorePeaks {
            from_round,
            to_round,
            ..
        } => check_window(*from_round, *to_round),
        MilestoneCondition::Victor { .. } => Ok(()),
    }
}

/// Checks every entry of the list under `key`. An empty list would be met by any game, so it is
/// refused as the slip that it is.
fn check_each<Entry>(
    key: &str,
    entries: &[Entry],
    check: impl FnMut(&Entry) -> Result<(), String>,
) -> Result<(), String> {
    if entries.is_empty() {
        return Err(format!("{key} is empty"));
    }
    entries.iter().try_for_each(check)
}

/// Checks that a window does not end before it starts.
fn check_window(from_round: u32, to_round: u32) -> Result<(), String> {
    if to_round < from_round {
        return Err(format!(
            "to_round {to_round} is before from_round {from_round}"
        ));
    }
    Ok(())
}

/// Checks that the scenario has `nation`.
fn check_nation(nation: &NationId, scenario: &StaticScenario) -> Result<(), String> {
    if scenario.nation_table().contains(nation) {
        return Ok(());
    }
    let (kind, id) = match nation {
        NationId::Major { id } => ("major", id.as_str()),
        NationId::Minor { id } => ("minor", id.as_str()),
    };
    Err(format!("the scenario has no {kind} nation {id}"))
}

/// Checks that `hex` is on the map and has victory points: a record follows no other hexes.
fn check_hex(hex: HexCoord, scenario: &StaticScenario) -> Result<(), String> {
    let static_hex = scenario
        .hex_id(hex)
        .and_then(|hex_id| scenario.static_hex(hex_id))
        .map_err(|_| format!("hex ({}, {}) is outside the map", hex.x, hex.y))?;
    if static_hex.victory_points == 0 {
        return Err(format!("hex ({}, {}) has no victory points", hex.x, hex.y));
    }
    Ok(())
}

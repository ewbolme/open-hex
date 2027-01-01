//! Competence measures of a record and the checks on them (design §2.3.2).

mod checks;
mod measures;

use serde::{Deserialize, Serialize};
use sim_core::{MajorPowerId, NationId};

use crate::error::{GymError, GymErrorCode};
use crate::expectations::{CompetenceThresholds, Expectations};
use crate::record::GameRecord;

/// Measures of one major power over one game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerCompetence {
    /// The power.
    pub major_power_id: MajorPowerId,
    /// Enemy ground strength destroyed per own ground strength lost, in its own turns.
    pub exchange_percent: Option<i64>,
    /// Worst share of its ground strength lost in its own turns within ten rounds.
    pub worst_ten_round_own_turn_loss_percent: Option<i64>,
    /// Share of its industrial capacity it left unspent at war.
    pub unspent_capacity_percent: Option<i64>,
    /// Share of its ground attacks that an air wing could support.
    pub supported_attack_percent: Option<i64>,
    /// Share of its ground units that were idle in the rear at war.
    pub rear_idle_ground_percent: Option<i64>,
    /// Victory hexes it lost undefended while it had idle units in the rear.
    pub victory_hexes_lost_undefended_with_rear_idle_units: u32,
    /// Ground attacks it made.
    pub ground_attacks: u32,
    /// Rounds in which it was at war.
    pub rounds_at_war: u32,
    /// Rounds in which it had land contact.
    pub rounds_with_land_contact: u32,
    /// First round at war without land contact.
    pub first_round_at_war_without_land_contact: Option<u32>,
    /// First round with land contact after that one.
    pub first_round_with_land_contact_after_that: Option<u32>,
}

/// Outcome of one check for one power.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetenceResult {
    /// The power.
    pub major_power_id: MajorPowerId,
    /// Name of the check.
    pub check: String,
    /// Whether it passed; means nothing when it does not apply.
    pub passed: bool,
    /// The measured value.
    pub value: Option<i64>,
    /// The threshold it was compared with.
    pub limit: Option<i64>,
    /// Whether the check could be made.
    pub applies: bool,
}

impl CompetenceResult {
    /// Tells whether the check could be made and did not pass.
    pub(crate) const fn is_failed(&self) -> bool {
        self.applies && !self.passed
    }
}

/// Measures every major power of `record`, in the order of its nations.
///
/// Every percentage is rounded down to a whole number, so that a third is 33.
pub fn measure_competence(record: &GameRecord) -> Vec<PowerCompetence> {
    record
        .nations
        .iter()
        .filter_map(|nation| match nation {
            NationId::Major { id } => Some(measures::measure_power(record, id)),
            NationId::Minor { .. } => None,
        })
        .collect()
}

/// Applies every check to every major power of `record`.
///
/// # Errors
///
/// Returns `BadArguments` when the record was played with another `land_contact_reach` or
/// `support_wing_min_ground_attack` than `thresholds` asks for.
pub fn check_competence(
    record: &GameRecord,
    thresholds: &CompetenceThresholds,
) -> Result<Vec<CompetenceResult>, GymError> {
    let played_with = [
        (
            "land_contact_reach",
            record.land_contact_reach,
            thresholds.land_contact_reach,
        ),
        (
            "support_wing_min_ground_attack",
            record.support_wing_min_ground_attack,
            thresholds.support_wing_min_ground_attack,
        ),
    ];
    for (key, record_value, file_value) in played_with {
        if record_value != file_value {
            let message = format!(
                "{key}: the record was played with {record_value}, the milestone file asks for \
                 {file_value}"
            );
            return Err(GymError::new(GymErrorCode::BadArguments, message));
        }
    }
    Ok(measure_competence(record)
        .iter()
        .flat_map(|measures| checks::check_power(measures, thresholds, record.final_round))
        .collect())
}

/// Applies the checks of [`check_competence`] with the thresholds of `expectations`; without
/// thresholds there is no result.
///
/// # Errors
///
/// Returns the error of [`check_competence`].
pub(crate) fn check_expected_competence(
    record: &GameRecord,
    expectations: &Expectations,
) -> Result<Option<Vec<CompetenceResult>>, GymError> {
    expectations
        .competence
        .as_ref()
        .map(|thresholds| check_competence(record, thresholds))
        .transpose()
}

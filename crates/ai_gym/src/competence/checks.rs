//! The checks of one power's measures against the thresholds of a pack (design §2.3.2).

use super::{CompetenceResult, PowerCompetence};
use crate::expectations::CompetenceThresholds;

/// How a measure is compared with its threshold.
enum Bound {
    /// The measure must be at least the threshold.
    AtLeast,
    /// The measure must be at most the threshold.
    AtMost,
}

/// Applies every check to `measures` of a game that ended in `final_round`. A check that does not
/// apply is listed too.
pub(super) fn check_power(
    measures: &PowerCompetence,
    thresholds: &CompetenceThresholds,
    final_round: u32,
) -> [CompetenceResult; 7] {
    let has_enough_attacks = thresholds
        .min_attacks_for_exchange
        .is_some_and(|least| measures.ground_attacks >= least);
    let compare = |check, value, bound, limit| compare(measures, check, value, bound, limit);
    [
        compare(
            "exchange",
            measures.exchange_percent.filter(|_| has_enough_attacks),
            Bound::AtLeast,
            thresholds.min_exchange_percent,
        ),
        compare(
            "ten_round_loss",
            measures.worst_ten_round_own_turn_loss_percent,
            Bound::AtMost,
            thresholds.max_ten_round_own_turn_loss_percent,
        ),
        compare(
            "unspent_capacity",
            measures.unspent_capacity_percent,
            Bound::AtMost,
            thresholds.max_unspent_capacity_percent,
        ),
        compare(
            "supported_attacks",
            measures.supported_attack_percent,
            Bound::AtLeast,
            thresholds.min_supported_attack_percent,
        ),
        compare(
            "rear_idle_units",
            measures.rear_idle_ground_percent,
            Bound::AtMost,
            thresholds.max_rear_idle_ground_percent,
        ),
        compare(
            "undefended_losses",
            Some(
                measures
                    .victory_hexes_lost_undefended_with_rear_idle_units
                    .into(),
            ),
            Bound::AtMost,
            thresholds
                .max_victory_hexes_lost_undefended_with_rear_idle_units
                .map(i64::from),
        ),
        check_land_contact(measures, thresholds, final_round),
    ]
}

/// Compares one measure with its threshold. The check applies when both are there; the caller
/// leaves out the value of a check whose precondition does not hold.
fn compare(
    measures: &PowerCompetence,
    check: &str,
    value: Option<i64>,
    bound: Bound,
    limit: Option<i64>,
) -> CompetenceResult {
    let passed = value.zip(limit).map(|(value, limit)| match bound {
        Bound::AtLeast => value >= limit,
        Bound::AtMost => value <= limit,
    });
    CompetenceResult {
        major_power_id: measures.major_power_id.clone(),
        check: check.to_owned(),
        passed: passed.unwrap_or(false),
        value,
        limit,
        applies: passed.is_some(),
    }
}

/// Checks how long the power was at war before it had land contact. Contact that never followed
/// fails only when the game lasted to the deadline.
fn check_land_contact(
    measures: &PowerCompetence,
    thresholds: &CompetenceThresholds,
    final_round: u32,
) -> CompetenceResult {
    let limit = thresholds.max_rounds_to_land_contact;
    let is_long_enough_at_war = thresholds
        .min_rounds_at_war_for_land_contact
        .is_some_and(|least| measures.rounds_at_war >= least);
    let first_round = measures
        .first_round_at_war_without_land_contact
        .filter(|_| is_long_enough_at_war);
    let rounds_to_contact = first_round
        .zip(measures.first_round_with_land_contact_after_that)
        .map(|(first_round_without, first_round_with)| {
            i64::from(first_round_with) - i64::from(first_round_without)
        });
    let compared = compare(
        measures,
        "land_contact",
        rounds_to_contact,
        Bound::AtMost,
        limit.map(i64::from),
    );
    let is_deadline_missed = rounds_to_contact.is_none()
        && first_round
            .zip(limit)
            .is_some_and(|(first_round_without, limit)| {
                final_round.saturating_sub(first_round_without) >= limit
            });
    CompetenceResult {
        applies: compared.applies || is_deadline_missed,
        ..compared
    }
}

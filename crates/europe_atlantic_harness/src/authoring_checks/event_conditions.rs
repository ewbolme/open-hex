//! Questions about the condition of an event: the flags it reads, the dates it needs, and whether
//! it can hold while certain flags are unset.

use std::collections::BTreeSet;

use ground_and_supply::CalendarDate;
use scenario_schema::ConditionExpr;

/// Returns every flag that a condition reads, also below a negation.
pub(super) fn flags_read(condition: &ConditionExpr) -> BTreeSet<&str> {
    match condition {
        ConditionExpr::DecisionFlagSet { flag } => BTreeSet::from([flag.as_str()]),
        ConditionExpr::All { conditions } | ConditionExpr::Any { conditions } => {
            conditions.iter().flat_map(flags_read).collect()
        }
        ConditionExpr::Not { condition } => flags_read(condition),
        _ => BTreeSet::new(),
    }
}

/// Returns the latest date that must have been reached before a condition can hold, or `None`
/// when it can hold without a date. Only dates that the condition always requires count.
pub(super) fn latest_required_date(condition: &ConditionExpr) -> Option<CalendarDate> {
    match condition {
        ConditionExpr::DateAtLeast { year, month, day } => Some(CalendarDate {
            year: *year,
            month: *month,
            day: *day,
        }),
        ConditionExpr::All { conditions } => {
            conditions.iter().filter_map(latest_required_date).max()
        }
        _ => None,
    }
}

/// Tells whether a condition can hold while none of `unset_flags` is set.
///
/// Every other part of the condition is taken to be free, so a condition that holds only in a
/// contradictory world counts as possible.
pub(super) fn can_hold_without(condition: &ConditionExpr, unset_flags: &BTreeSet<&str>) -> bool {
    match condition {
        ConditionExpr::All { conditions } => conditions
            .iter()
            .all(|part| can_hold_without(part, unset_flags)),
        ConditionExpr::Any { conditions } => conditions
            .iter()
            .any(|part| can_hold_without(part, unset_flags)),
        ConditionExpr::Not { condition } => can_fail_without(condition, unset_flags),
        ConditionExpr::DecisionFlagSet { flag } => !unset_flags.contains(flag.as_str()),
        _ => true,
    }
}

/// Tells whether a condition can fail while none of `unset_flags` is set.
fn can_fail_without(condition: &ConditionExpr, unset_flags: &BTreeSet<&str>) -> bool {
    match condition {
        ConditionExpr::All { conditions } => conditions
            .iter()
            .any(|part| can_fail_without(part, unset_flags)),
        ConditionExpr::Any { conditions } => conditions
            .iter()
            .all(|part| can_fail_without(part, unset_flags)),
        ConditionExpr::Not { condition } => can_hold_without(condition, unset_flags),
        // An unset flag makes its condition fail, and every other condition may fail anyway.
        _ => true,
    }
}

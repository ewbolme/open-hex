//! Checks on the records of games that several test files share.

use standard_ai::MatchSummary;

/// Checks that `summary` has no final round, hash and scores, as a game without a usable session.
#[track_caller]
pub fn assert_no_final_values(summary: &MatchSummary) {
    assert_eq!(summary.final_turn, None);
    assert_eq!(summary.final_state_hash, None);
    assert_eq!(summary.allied_victory_points, None);
    assert_eq!(summary.axis_victory_points, None);
}

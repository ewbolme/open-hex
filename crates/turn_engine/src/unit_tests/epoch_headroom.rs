//! Unit tests for the pure `world_epoch.checked_add(2)` round-rollover epoch headroom guard
//! (`G-2`, `INV-7`).

use crate::has_epoch_headroom;

/// Verifies `has_epoch_headroom` accepts epochs up to `u64::MAX - 2` and rejects `u64::MAX - 1`
/// and `u64::MAX` (`G-2`, `INV-7`).
#[test]
fn epoch_headroom_enforces_two_closure_margin() {
    let cases = [
        ("zero_epoch", 0_u64, true),
        ("three_below_max", u64::MAX - 3, true),
        ("exact_boundary_two_below_max", u64::MAX - 2, true),
        ("one_below_max_rejected", u64::MAX - 1, false),
        ("max_epoch_rejected", u64::MAX, false),
    ];

    for (case_label, world_epoch, expected_has_headroom) in cases {
        assert_eq!(
            has_epoch_headroom(world_epoch),
            expected_has_headroom,
            "{case_label}"
        );
    }
}

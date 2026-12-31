//! Integration tests for `CampaignError` to `fog_of_war::FowError` conversion and reserved
//! `SimPhaseId` / ruleset constants (`G-1`, `INV-2`).

use campaign_and_events::{
    CampaignError, CampaignErrorCode, INFLUENCE_BPS_PER_IC, MAX_CONDITION_DEPTH,
    MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS, PHASE_CAMPAIGN_EVENTS, PHASE_CAPITULATION_CHECK,
    PHASE_PENDING_DECISION_TIMEOUT, PHASE_VICTORY_CHECK,
};
use fog_of_war::{FowError, FowErrorCode};
use sim_core::SimPhaseId;

/// Verifies `From<CampaignError> for FowError` maps every `CampaignErrorCode` to its normative
/// `FowErrorCode` and preserves the static message template (`G-1`, `INV-2`).
#[test]
fn from_campaign_error_maps_all_codes_and_preserves_static_messages() {
    let cases = [
        (
            CampaignErrorCode::MatchEnded,
            "match ended message",
            FowErrorCode::MatchEnded,
        ),
        (
            CampaignErrorCode::InactivePower,
            "inactive power message",
            FowErrorCode::InactiveSide,
        ),
        (
            CampaignErrorCode::PreconditionFailed,
            "precondition failed message",
            FowErrorCode::SimCoreError,
        ),
        (
            CampaignErrorCode::InvalidCalendar,
            "invalid calendar message",
            FowErrorCode::SimCoreError,
        ),
        (
            CampaignErrorCode::IntegerOverflow,
            "integer overflow message",
            FowErrorCode::IntegerOverflow,
        ),
        (
            CampaignErrorCode::SimCoreError,
            "sim core error message",
            FowErrorCode::SimCoreError,
        ),
    ];

    for (campaign_code, expected_message, expected_fow_code) in cases {
        let converted: FowError = CampaignError::new(campaign_code, expected_message).into();
        assert_eq!(converted.code, expected_fow_code, "{campaign_code:?}");
        assert_eq!(converted.message, expected_message, "{campaign_code:?}");
    }
}

/// Verifies all four reserved Cut 9 `SimPhaseId` constants and fixed v1.0 ruleset constants match
/// `design.md` §2.2.2 (`G-1`).
#[test]
fn reserved_phase_ids_and_ruleset_constants_match_design_specification() {
    assert_eq!(PHASE_CAMPAIGN_EVENTS, SimPhaseId(300));
    assert_eq!(PHASE_PENDING_DECISION_TIMEOUT, SimPhaseId(310));
    assert_eq!(PHASE_CAPITULATION_CHECK, SimPhaseId(320));
    assert_eq!(PHASE_VICTORY_CHECK, SimPhaseId(330));
    assert_eq!(INFLUENCE_BPS_PER_IC, 50);
    assert_eq!(MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS, 10_000);
    assert_eq!(MAX_CONDITION_DEPTH, 8);
}

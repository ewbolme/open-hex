//! Public constants, error conversion and domain gating of the crate (design section 2.2).

mod common;

use common::scenario::{at, slug, uk_turn};
use fog_of_war::{FowError, FowErrorCode, FowSession, ValidationErrorCode};
use ground_and_supply::GroundErrorCode;
use naval_and_air_ops as ops;
use naval_and_air_ops::{NavalAirActionValidator, NavalAirError, NavalAirErrorCode};
use sim_core::{GroundAction, SimPhaseId, TurnAction};

/// Checks the reserved phase of every random stream (INV-1).
#[test]
fn phases_match_the_design_table() {
    let phases = [
        ops::PHASE_NAVAL_COMBAT,
        ops::PHASE_CONVOY_OPERATIONS,
        ops::PHASE_AIR_COMBAT,
        ops::PHASE_AIR_DEFENSE_FIRE,
        ops::PHASE_ANTI_SHIP_STRIKE,
        ops::PHASE_AMPHIBIOUS_COMBAT,
    ];
    assert_eq!(phases, [400, 410, 420, 430, 440, 450].map(SimPhaseId));
}

/// Checks every tuning constant of design section 2.2.4.
#[test]
fn tuning_constants_match_the_design_table() {
    let constants = [
        ("base loss", i64::from(ops::BASE_ENGAGEMENT_LOSS_BPS), 2_000),
        ("least loss", i64::from(ops::MIN_EXCHANGE_LOSS_BPS), 100),
        ("largest loss", i64::from(ops::MAX_EXCHANGE_LOSS_BPS), 8_000),
        ("durability", i64::from(ops::REFERENCE_DURABILITY), 100),
        ("experience", i64::from(ops::ENGAGEMENT_XP_GAIN), 250),
        (
            "strike range",
            i64::from(ops::CARRIER_STRIKE_RANGE_HEXES),
            3,
        ),
        ("radius", i64::from(ops::MAX_AIR_DIRECTIVE_RADIUS_HEXES), 5),
        ("ferry range", i64::from(ops::FERRY_RANGE_MULTIPLIER), 3),
        ("mud yield", i64::from(ops::MUD_RAIN_SORTIE_BPS), 6_000),
        ("CAS", i64::from(ops::CAS_ATTACK_BPS_PER_POINT), 100),
        ("CAS limit", i64::from(ops::MAX_CAS_ATTACK_BPS), 5_000),
        (
            "bombardment",
            i64::from(ops::BOMBARDMENT_ATTACK_BPS_PER_POINT),
            50,
        ),
        (
            "bombardment limit",
            i64::from(ops::MAX_BOMBARDMENT_ATTACK_BPS),
            4_000,
        ),
        (
            "strategic bombing",
            i64::from(ops::STRATEGIC_BOMBING_YIELD_BPS),
            5_000,
        ),
        (
            "interdiction",
            i64::from(ops::CONVOY_INTERDICTION_BPS_PER_POINT),
            100,
        ),
        (
            "interdiction limit",
            i64::from(ops::MAX_CONVOY_INTERDICTION_BPS),
            8_000,
        ),
        (
            "landing penalty",
            i64::from(ops::AMPHIBIOUS_ASSAULT_PENALTY_BPS),
            -3_000,
        ),
        (
            "coastal defense",
            i64::from(ops::COASTAL_DEFENSE_BPS_PER_POINT),
            100,
        ),
        (
            "coastal defense limit",
            i64::from(ops::MAX_COASTAL_DEFENSE_BPS),
            4_000,
        ),
        (
            "evacuation loss",
            i64::from(ops::FACILITY_EVACUATION_LOSS_BPS),
            2_000,
        ),
        (
            "evacuation distance",
            i64::from(ops::MAX_SHIP_EVACUATION_SEA_HEXES),
            24,
        ),
    ];
    for (label, actual, expected) in constants {
        assert_eq!(actual, expected, "{label}");
    }
}

/// Checks that conversion to `FowError` keeps the codes the design names and hides the rest.
#[test]
fn errors_convert_to_the_documented_session_codes() {
    let conversions = [
        (
            NavalAirErrorCode::IntegerOverflow,
            FowErrorCode::IntegerOverflow,
        ),
        (
            NavalAirErrorCode::Fow(FowErrorCode::OutOfBounds),
            FowErrorCode::OutOfBounds,
        ),
        (
            NavalAirErrorCode::Ground(GroundErrorCode::MaxRoundsReached),
            FowErrorCode::MatchEnded,
        ),
        (
            NavalAirErrorCode::PreconditionFailed,
            FowErrorCode::SimCoreError,
        ),
        (NavalAirErrorCode::SimCoreError, FowErrorCode::SimCoreError),
    ];
    for (code, expected_code) in conversions {
        let message = "fixed text";
        let converted = FowError::from(NavalAirError { code, message });
        assert_eq!(converted.code, expected_code, "{code:?}");
    }
}

/// Checks that the validator refuses actions of another domain.
#[test]
fn ground_action_is_not_supported_by_the_naval_air_validator() {
    let ground_action = TurnAction::Ground {
        action: GroundAction::AttackHex {
            attacker_id: slug("uk_marines"),
            target_hex: at(0, 0),
        },
    };
    let error = FowSession::new(uk_turn())
        .validate_action(&NavalAirActionValidator, &ground_action)
        .expect_err("a ground action is outside this domain");
    assert_eq!(error.code(), ValidationErrorCode::DomainNotSupported);
}

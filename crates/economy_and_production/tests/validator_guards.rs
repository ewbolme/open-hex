//! Integration tests for `EconomyActionValidator` wiring under
//! `CompositeActionValidator::with_economy`, Stage 2 vs. live validation guards, non-economy
//! `DomainNotSupported`, `MatchEnded` precedence, and capitulated-power `NotActivePower` /
//! `InactivePower` rejection across all 10 `EconomyAction` variants (`G-5`, `INV-2`).

mod common;

use common::{
    assert_rejected_atomically, composite_with_economy, economy_sandbox_world, major_nation,
    material_map, safe_i64, sandbox_hex_id, set_power_stockpile, slug,
};
use economy_and_production::{EconomyActionValidator, EconomyErrorCode};
use fog_of_war::{
    DomainActionValidator, FowSession, ValidationErrorCode, ValidationView, validate_stage2_action,
};
use sim_core::{
    EconomyAction, GroundAction, HexCoord, PlayableSide, RefitEntityRef, TurnAction, WorldState,
};

/// Builds a fresh world with ample UK IC and damaged London for guard-precedence tests.
fn world_with_valid_repair_setup(match_seed: u64) -> WorldState {
    let mut world = economy_sandbox_world(match_seed);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 100), ("steel", 80), ("aluminum", 40)]),
        200,
        5_000,
        200,
        10_000,
    );
    world
        .set_hex_infra_damage(sandbox_hex_id(0, 0), 20)
        .expect("damage London");
    world
}

/// Verifies `CompositeActionValidator::with_economy` accepts valid `EconomyAction` payloads across
/// `FowSession::validate_action` and `validate_stage2_action` while Stage 2 rejects non-Stage-2
/// operational actions with `WrongTurnPhase` (`G-5`, `INV-2`).
#[test]
fn validator_mounts_in_composite_and_respects_stage2_and_live_guards() {
    let world = world_with_valid_repair_setup(401);
    let validator = composite_with_economy();
    let valid_action = TurnAction::Economy {
        action: EconomyAction::RepairInfra {
            hex: HexCoord::new(0, 0),
            ic_spend: safe_i64(10),
        },
    };
    let non_stage2_ground_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };

    let mut session = FowSession::new(world);
    session
        .validate_action(&validator, &valid_action)
        .expect("live session validation must accept valid EconomyAction");
    session.begin_stage2().expect("enter Stage 2");
    validate_stage2_action(
        &validator,
        session.stage2_validation_view().expect("Stage 2 view"),
        session.static_scenario(),
        &valid_action,
    )
    .expect("Stage 2 must permit EconomyAction");

    let stage2_ground_error = validate_stage2_action(
        &validator,
        session.stage2_validation_view().expect("Stage 2 view"),
        session.static_scenario(),
        &non_stage2_ground_action,
    )
    .expect_err("Stage 2 must reject non-Stage-2 ground action");
    assert_eq!(
        stage2_ground_error.code(),
        ValidationErrorCode::WrongTurnPhase
    );
}

/// Verifies direct `EconomyActionValidator::validate` rejects non-`TurnAction::Economy` actions
/// with `ValidationErrorCode::DomainNotSupported` (`G-5`, `INV-2`).
#[test]
fn economy_action_validator_rejects_non_economy_actions_with_domain_not_supported() {
    let world = world_with_valid_repair_setup(402);
    let live_fow = FowSession::new(world.clone())
        .fow_view(&slug("allies"))
        .expect("allies FowView");
    let direct_view = ValidationView::from_fow_view(&live_fow);
    let ground_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };

    let error = EconomyActionValidator
        .validate(&direct_view, world.static_scenario(), &ground_action)
        .expect_err("non-Economy action must fail with DomainNotSupported");
    assert_eq!(error.code(), ValidationErrorCode::DomainNotSupported);
}

/// Verifies a capitulated `active_power` fails with `NotActivePower` on direct
/// `EconomyActionValidator` and `FowSession` validation and `InactivePower` on
/// `execute_economy_action` across all 10 `EconomyAction` variants (`G-5`, `INV-2`).
#[test]
fn capitulated_active_power_is_rejected_across_all_ten_economy_action_variants() {
    let mut world = world_with_valid_repair_setup(403);
    world
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate active power UK");
    let capitulated_fow = FowSession::new(world.clone())
        .fow_view(&slug("allies"))
        .expect("capitulated FowView");
    let capitulated_view = ValidationView::from_fow_view(&capitulated_fow);

    let all_ten_actions = [
        EconomyAction::ConvertCivilianFactory {
            hex: HexCoord::new(0, 0),
            count: 1,
        },
        EconomyAction::BuildMilitaryFactory {
            hex: HexCoord::new(0, 0),
            count: 1,
        },
        EconomyAction::DevelopMine {
            hex: HexCoord::new(2, 0),
        },
        EconomyAction::RepairInfra {
            hex: HexCoord::new(0, 0),
            ic_spend: safe_i64(10),
        },
        EconomyAction::InvestResearch {
            tech_track_id: slug("industry"),
            ic_spend: safe_i64(10),
        },
        EconomyAction::QueueProduction {
            unit_type_id: slug("infantry_div"),
            target_hex: HexCoord::new(0, 0),
            command_node_id: slug("uk_theater_west"),
            owner_nation: major_nation("uk"),
        },
        EconomyAction::ReinforceGroundUnit {
            unit_id: slug("uk_infantry_1"),
        },
        EconomyAction::RepairPortShip {
            ship_id: slug("uk_destroyer_1"),
        },
        EconomyAction::ReinforceAirWing {
            air_wing_id: slug("uk_air_wing_1"),
        },
        EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
    ];

    for action in &all_ten_actions {
        let turn_action = TurnAction::Economy {
            action: action.clone(),
        };
        let direct_error = EconomyActionValidator
            .validate(&capitulated_view, world.static_scenario(), &turn_action)
            .expect_err("capitulated active power must fail direct validation");
        assert_eq!(direct_error.code(), ValidationErrorCode::NotActivePower);
        assert_rejected_atomically(
            &mut world,
            action,
            ValidationErrorCode::NotActivePower,
            &[EconomyErrorCode::InactivePower],
            "capitulated active power rejected across all 10 variants",
        );
    }
}

/// Verifies `MatchEnded` takes precedence over domain validation and execution with zero mutation
/// once a campaign victor has been declared (`G-5`, `INV-2`).
#[test]
fn ended_match_fails_closed_ahead_of_economy_domain_checks() {
    let mut world = world_with_valid_repair_setup(404);
    world
        .set_victor(PlayableSide::Allies)
        .expect("declare Allies victor");

    assert_rejected_atomically(
        &mut world,
        &EconomyAction::BuildMilitaryFactory {
            hex: HexCoord::new(99, 99),
            count: 0,
        },
        ValidationErrorCode::MatchEnded,
        &[EconomyErrorCode::MatchEnded],
        "MatchEnded precedence over invalid payload",
    );
}

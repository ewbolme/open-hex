//! Integration tests for pure cost projection helpers (`compute_infra_repair_points`,
//! `compute_reinforce_cost`), ruleset bounds, and infallible `From<EconomyError> for FowError`
//! conversions (`G-1`, `INV-2`, `INV-4`, `INV-5`).

mod common;

use std::collections::BTreeMap;

use common::{material_map, slug};
use economy_and_production::{
    EconomyError, EconomyErrorCode, INFRA_REPAIR_STEP_POINTS, InfraRepairQuoteInput,
    MAX_INFRA_DAMAGE, REINFORCE_STEP_BPS, ReinforceBaseCosts, ReinforceCostQuote,
    compute_infra_repair_points, compute_reinforce_cost,
};
use fog_of_war::{FowError, FowErrorCode};
use sim_core::MAX_JS_SAFE_INT;

/// Verifies infallible `From<EconomyError> for FowError` maps `MatchEnded` and `IntegerOverflow`
/// directly and maps all remaining error variants to `SimCoreError` (`G-1`, `INV-2`).
#[test]
fn economy_error_converts_to_fow_error_losslessly() {
    let mapping_cases = [
        (EconomyErrorCode::MatchEnded, FowErrorCode::MatchEnded),
        (
            EconomyErrorCode::IntegerOverflow,
            FowErrorCode::IntegerOverflow,
        ),
        (EconomyErrorCode::InactivePower, FowErrorCode::SimCoreError),
        (
            EconomyErrorCode::PreconditionFailed,
            FowErrorCode::SimCoreError,
        ),
        (EconomyErrorCode::SimCoreError, FowErrorCode::SimCoreError),
    ];

    for (economy_code, expected_fow_code) in mapping_cases {
        let error = EconomyError::new(economy_code, "static non-reflecting template");
        let converted = FowError::from(error);
        assert_eq!(converted.code, expected_fow_code);
        assert!(!converted.message.is_empty());
    }
}

/// Verifies `compute_infra_repair_points` across zero/negative spend, exact and fractional
/// quotients, and `MAX_INFRA_DAMAGE` clamping (`G-1`, `INV-5`).
#[test]
fn compute_infra_repair_points_computes_quotients_and_clamps_ceiling() {
    assert_eq!(INFRA_REPAIR_STEP_POINTS, 10);
    assert_eq!(MAX_INFRA_DAMAGE, 100);

    let valid_cases = [
        (0, 10, 0),
        (-25, 10, 0),
        (1, 20, 0),
        (10, 10, 10),
        (15, 10, 15),
        (99, 10, 99),
        (100, 10, 100),
        (i64::MAX, 1, 100),
    ];
    for (ic_spend, cost_per_step, expected_points) in valid_cases {
        let actual_points = compute_infra_repair_points(InfraRepairQuoteInput {
            ic_spend,
            cost_per_step,
        })
        .expect("valid infra repair quote must succeed");
        assert_eq!(actual_points, expected_points);
    }
}

/// Verifies `compute_infra_repair_points` rejects non-positive `cost_per_step` values (`G-1`,
/// `INV-5`).
#[test]
fn compute_infra_repair_points_rejects_non_positive_cost_per_step() {
    for invalid_cost in [0_i64, -1, i64::MIN] {
        let error = compute_infra_repair_points(InfraRepairQuoteInput {
            ic_spend: 20,
            cost_per_step: invalid_cost,
        })
        .expect_err("non-positive cost_per_step must fail closed");
        assert_eq!(error.code, EconomyErrorCode::PreconditionFailed);
    }
}

/// Verifies `compute_reinforce_cost` caps restoration at `REINFORCE_STEP_BPS`, bills positive
/// costs with ceiling rounding, and strips explicit zero material entries (`G-1`, `INV-4`).
#[test]
fn compute_reinforce_cost_scales_with_ceiling_and_strips_zero_materials() {
    assert_eq!(REINFORCE_STEP_BPS, 2_500);

    let standard_materials = material_map(&[("raw_materials", 5), ("steel", 8)]);
    let mixed_zero_materials =
        BTreeMap::from([(slug("raw_materials"), 0_i64), (slug("steel"), 4_i64)]);
    let zero_materials = BTreeMap::new();
    let tiny_materials = material_map(&[("aluminum", 1)]);

    let cases = [
        (
            6_000_u16,
            40_i64,
            1_000_i64,
            &standard_materials,
            ReinforceCostQuote {
                added_bps: 2_500,
                ic_cost: 10,
                manpower_cost: 250,
                material_costs: material_map(&[("raw_materials", 2), ("steel", 2)]),
            },
        ),
        (
            9_000_u16,
            40_i64,
            1_000_i64,
            &standard_materials,
            ReinforceCostQuote {
                added_bps: 1_000,
                ic_cost: 4,
                manpower_cost: 100,
                material_costs: material_map(&[("raw_materials", 1), ("steel", 1)]),
            },
        ),
        (
            7_500_u16,
            20_i64,
            400_i64,
            &mixed_zero_materials,
            ReinforceCostQuote {
                added_bps: 2_500,
                ic_cost: 5,
                manpower_cost: 100,
                material_costs: material_map(&[("steel", 1)]),
            },
        ),
        (
            9_999_u16,
            1_i64,
            1_i64,
            &tiny_materials,
            ReinforceCostQuote {
                added_bps: 1,
                ic_cost: 1,
                manpower_cost: 1,
                material_costs: material_map(&[("aluminum", 1)]),
            },
        ),
        (
            5_000_u16,
            0_i64,
            0_i64,
            &zero_materials,
            ReinforceCostQuote {
                added_bps: 2_500,
                ic_cost: 0,
                manpower_cost: 0,
                material_costs: BTreeMap::new(),
            },
        ),
    ];

    for (current_bps, ic_cost, manpower_cost, material_costs, expected_quote) in cases {
        let quote = compute_reinforce_cost(
            ReinforceBaseCosts {
                ic_cost,
                manpower_cost,
                material_costs,
            },
            current_bps,
        )
        .expect("valid reinforce cost quote must succeed");
        assert_eq!(quote, expected_quote);
    }
}

/// Verifies `compute_reinforce_cost` accepts an output equal to `MAX_JS_SAFE_INT` and rejects
/// `MAX_JS_SAFE_INT + 1` with `IntegerOverflow` (`G-1`, `INV-4`).
#[test]
fn compute_reinforce_cost_enforces_exact_max_js_safe_int_boundary() {
    let empty_materials = BTreeMap::new();
    let exact_base = 4 * MAX_JS_SAFE_INT;
    let exact_quote = compute_reinforce_cost(
        ReinforceBaseCosts {
            ic_cost: exact_base,
            manpower_cost: exact_base,
            material_costs: &empty_materials,
        },
        7_500,
    )
    .expect("scaled output equal to MAX_JS_SAFE_INT must succeed");
    assert_eq!(exact_quote.added_bps, 2_500);
    assert_eq!(exact_quote.ic_cost, MAX_JS_SAFE_INT);
    assert_eq!(exact_quote.manpower_cost, MAX_JS_SAFE_INT);

    let overflow_base = 4 * MAX_JS_SAFE_INT + 1;
    let overflow_materials = BTreeMap::from([(slug("raw_materials"), overflow_base)]);
    let overflow_cases = [
        (overflow_base, 0_i64, &empty_materials),
        (0_i64, overflow_base, &empty_materials),
        (0_i64, 0_i64, &overflow_materials),
    ];
    for (ic_cost, manpower_cost, material_costs) in overflow_cases {
        let error = compute_reinforce_cost(
            ReinforceBaseCosts {
                ic_cost,
                manpower_cost,
                material_costs,
            },
            7_500,
        )
        .expect_err("scaled output of MAX_JS_SAFE_INT + 1 must return IntegerOverflow");
        assert_eq!(error.code, EconomyErrorCode::IntegerOverflow);
    }
}

/// Verifies `compute_reinforce_cost` fails closed with `PreconditionFailed` on invalid
/// `current_bps` or negative base costs (`G-1`, `INV-4`).
#[test]
fn compute_reinforce_cost_rejects_invalid_strength_and_negative_costs() {
    let valid_materials = material_map(&[("raw_materials", 4)]);
    let negative_materials = BTreeMap::from([(slug("raw_materials"), -1_i64)]);
    let precondition_cases = [
        (0_u16, 40_i64, 1_000_i64, &valid_materials),
        (10_000_u16, 40_i64, 1_000_i64, &valid_materials),
        (10_001_u16, 40_i64, 1_000_i64, &valid_materials),
        (5_000_u16, -1_i64, 1_000_i64, &valid_materials),
        (5_000_u16, 40_i64, -1_i64, &valid_materials),
        (5_000_u16, 40_i64, 1_000_i64, &negative_materials),
    ];

    for (current_bps, ic_cost, manpower_cost, material_costs) in precondition_cases {
        let error = compute_reinforce_cost(
            ReinforceBaseCosts {
                ic_cost,
                manpower_cost,
                material_costs,
            },
            current_bps,
        )
        .expect_err("invalid reinforce cost input must fail closed");
        assert_eq!(error.code, EconomyErrorCode::PreconditionFailed);
    }
}

//! Integration tests for start-of-turn developed deposit extraction, VP × mobilization manpower
//! replenishment, pure national-aggregate Military Factory scaling, passive `MAX_JS_SAFE_INT`
//! saturation, and phase guard/frame invariants (`G-2`, `INV-1`, `INV-2`, `INV-4`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_allied_france, economy_sandbox_bundle, economy_sandbox_world, major_nation, material_map,
    minor_nation, sandbox_hex_id, set_power_stockpile, slug,
};
use economy_and_production::{
    EconomyErrorCode, MANPOWER_PER_VP_FULL_MOBILIZATION, PHASE_POWER_ECONOMY_START,
    start_power_economy_turn,
};
use fog_of_war::FowSession;
use sim_core::{
    DepositDef, MAX_JS_SAFE_INT, PlayableSide, SimPhaseId, WorldState, material_amount,
};

/// Table row describing one pure national-aggregate Military Factory scaling regime.
struct FactoryScalingCase {
    label: &'static str,
    military_factories: u16,
    infra_damage: u16,
    ic_per_factory: i64,
    recipe: &'static [(&'static str, i64)],
    starting_materials: &'static [(&'static str, i64)],
    industry_tier: u8,
    expected_nominal_ic: i64,
    expected_produced_ic: i64,
    expected_headroom_bps: u16,
    expected_consumed: &'static [(&'static str, i64)],
}

/// Verifies developed deposit extraction scales by `hex.infra_damage`, skips undeveloped and
/// enemy deposits, treats absent materials as `0`, and feeds same-turn factory scaling (`G-2`,
/// `INV-4`).
#[test]
fn start_power_economy_turn_extracts_developed_deposits_scaled_by_infra_damage() {
    assert_eq!(PHASE_POWER_ECONOMY_START, SimPhaseId(210));
    let mut world = economy_sandbox_world(101);
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 10, 500, 99, 0);
    // Damage UK's developed deposit at (1, 0) by 50% -> yields 20 raw, 10 steel, 7 fuel;
    // active aligned minor Canada's deposit at (0, 2) yields 20 raw, 10 aluminum, 5 fuel.
    world
        .set_hex_infra_damage(sandbox_hex_id(1, 0), 50)
        .expect("damage UK deposit");

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("UK economy tick");
    assert_eq!(report.power_id, slug("uk"));
    assert_eq!(
        report.extracted_materials,
        material_map(&[("raw_materials", 40), ("steel", 10), ("aluminum", 10)])
    );
    assert_eq!(report.extracted_fuel, 12);
    assert_eq!(report.nominal_ic, 20);
    assert_eq!(report.produced_ic, 20);
    assert_eq!(report.ic_headroom_bps, 10_000);
    assert_eq!(
        report.consumed_materials,
        material_map(&[("raw_materials", 8), ("steel", 4)])
    );

    let uk_stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(
        uk_stockpile.materials,
        material_map(&[("raw_materials", 32), ("steel", 6), ("aluminum", 10)])
    );
    assert_eq!(uk_stockpile.fuel, 22);
    assert_eq!(uk_stockpile.available_ic, 20);
    assert_eq!(uk_stockpile.last_ic_headroom_bps, 10_000);

    // Damage >= MAX_INFRA_DAMAGE saturates deposit efficiency at 0%.
    world
        .set_hex_infra_damage(sandbox_hex_id(1, 0), 150)
        .expect("over-damage UK deposit");
    world
        .set_hex_infra_damage(sandbox_hex_id(0, 2), 100)
        .expect("fully damage Canada deposit");
    let zero_yield_report =
        start_power_economy_turn(&mut world, &slug("uk")).expect("second UK economy tick");
    assert!(zero_yield_report.extracted_materials.is_empty());
    assert_eq!(zero_yield_report.extracted_fuel, 0);
}

/// Verifies active aligned-minor military factories contribute to controlling power IC while
/// capitulated aligned minors and belligerent allies are excluded from deposits and factories
/// (`G-2`, `INV-4`).
#[test]
fn start_power_economy_turn_includes_active_minor_factories_and_excludes_capitulated_and_allies() {
    let mut bundle = economy_sandbox_bundle();
    add_allied_france(&mut bundle);
    // Add developed deposits on Belgium (1, 2) and allied France (4, 3) to test scope boundaries.
    bundle.economy.deposit_hexes.insert(
        sandbox_hex_id(1, 2),
        DepositDef {
            yield_per_turn: material_map(&[("chromium", 25)]),
            fuel_yield: 9,
            starts_developed: true,
        },
    );
    bundle.economy.deposit_hexes.insert(
        sandbox_hex_id(4, 3),
        DepositDef {
            yield_per_turn: material_map(&[("tungsten", 30)]),
            fuel_yield: 11,
            starts_developed: true,
        },
    );
    bundle.economy.factory_rules.input_recipe.clear();
    let mut world = WorldState::from_scenario(bundle, 102).expect("scope test world");

    // Active aligned minor Canada gets 1 military factory; capitulated Belgium gets 2 military
    // factories; belligerent ally France already has 1 military factory on Paris (4, 3).
    world
        .set_hex_factories(sandbox_hex_id(0, 2), 0, 1)
        .expect("give Canada 1 military factory");
    world
        .set_hex_factories(sandbox_hex_id(1, 2), 0, 2)
        .expect("give Belgium 2 military factories");
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("UK economy tick");
    // UK owns 2 factories on London + active Canada's 1 factory = 3 factories -> 30 IC.
    // Capitulated Belgium (2 factories + chromium deposit) and ally France (1 factory + tungsten
    // deposit) must be excluded.
    assert_eq!(report.nominal_ic, 30);
    assert_eq!(report.produced_ic, 30);
    assert_eq!(
        material_amount(&report.extracted_materials, &slug("chromium")),
        0
    );
    assert_eq!(
        material_amount(&report.extracted_materials, &slug("tungsten")),
        0
    );
    assert_eq!(report.extracted_fuel, 20);
}

/// Verifies controlled land-hex VP × mobilization manpower replenishment includes active aligned
/// minors and excludes capitulated or unaligned minors (`G-2`, `INV-4`).
#[test]
fn start_power_economy_turn_replenishes_manpower_from_major_and_active_aligned_minors() {
    assert_eq!(MANPOWER_PER_VP_FULL_MOBILIZATION, 100);
    let mut world = economy_sandbox_world(103);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 50), ("steel", 50)]),
        100,
        1_000,
        0,
        0,
    );
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("UK economy tick");
    // UK (10 VP * 6_000 bps = 600) + active Canada (2 VP * 5_000 bps = 100) = 700.
    assert_eq!(report.manpower_gained, 700);
    assert_eq!(world.economy().stockpiles["uk"].manpower, 1_700);
}

/// Verifies pure national-aggregate Military Factory scaling across full capacity, single- and
/// two-material partial deficits, fractional damage, zero-stockpile starvation, `nominal_ic == 0`,
/// truncation to zero IC with positive headroom, empty recipe, and `ic_efficiency_bps` (`G-2`,
/// `INV-4`).
#[test]
fn start_power_economy_turn_scales_factories_across_all_coverage_and_recipe_regimes() {
    let cases = [
        FactoryScalingCase {
            label: "full capacity resets prior unspent IC",
            military_factories: 2,
            infra_damage: 0,
            ic_per_factory: 10,
            recipe: &[("raw_materials", 4), ("steel", 2)],
            starting_materials: &[("raw_materials", 20), ("steel", 10)],
            industry_tier: 0,
            expected_nominal_ic: 20,
            expected_produced_ic: 20,
            expected_headroom_bps: 10_000,
            expected_consumed: &[("raw_materials", 8), ("steel", 4)],
        },
        FactoryScalingCase {
            label: "two-material partial deficit uses minimum coverage and leaves remainder",
            military_factories: 2,
            infra_damage: 0,
            ic_per_factory: 10,
            recipe: &[("raw_materials", 5), ("steel", 5)],
            starting_materials: &[("raw_materials", 4), ("steel", 8)],
            industry_tier: 0,
            expected_nominal_ic: 20,
            expected_produced_ic: 8,
            expected_headroom_bps: 4_000,
            expected_consumed: &[("raw_materials", 4), ("steel", 4)],
        },
        FactoryScalingCase {
            label: "single-material partial deficit ceiling billing conserves remainders",
            military_factories: 3,
            infra_damage: 0,
            ic_per_factory: 10,
            recipe: &[("raw_materials", 4)],
            starting_materials: &[("raw_materials", 5)],
            industry_tier: 0,
            expected_nominal_ic: 30,
            expected_produced_ic: 12,
            expected_headroom_bps: 4_166,
            expected_consumed: &[("raw_materials", 5)],
        },
        FactoryScalingCase {
            label: "fractional factory damage ceiling demand prevents free IC",
            military_factories: 1,
            infra_damage: 50,
            ic_per_factory: 10,
            recipe: &[("raw_materials", 3)],
            starting_materials: &[("raw_materials", 10)],
            industry_tier: 0,
            expected_nominal_ic: 5,
            expected_produced_ic: 5,
            expected_headroom_bps: 10_000,
            expected_consumed: &[("raw_materials", 2)],
        },
        FactoryScalingCase {
            label: "zero-stockpile starvation burns zero raw materials",
            military_factories: 2,
            infra_damage: 0,
            ic_per_factory: 10,
            recipe: &[("raw_materials", 4), ("steel", 2)],
            starting_materials: &[("raw_materials", 50)],
            industry_tier: 0,
            expected_nominal_ic: 20,
            expected_produced_ic: 0,
            expected_headroom_bps: 0,
            expected_consumed: &[],
        },
        FactoryScalingCase {
            label: "positive effective factories with nominal_ic == 0 emits zero headroom",
            military_factories: 1,
            infra_damage: 99,
            ic_per_factory: 1,
            recipe: &[("raw_materials", 4)],
            starting_materials: &[("raw_materials", 50)],
            industry_tier: 0,
            expected_nominal_ic: 0,
            expected_produced_ic: 0,
            expected_headroom_bps: 0,
            expected_consumed: &[],
        },
        FactoryScalingCase {
            label: "truncation to zero IC retains positive headroom and burns zero inputs",
            military_factories: 1,
            infra_damage: 0,
            ic_per_factory: 1,
            recipe: &[("raw_materials", 10)],
            starting_materials: &[("raw_materials", 5)],
            industry_tier: 0,
            expected_nominal_ic: 1,
            expected_produced_ic: 0,
            expected_headroom_bps: 5_000,
            expected_consumed: &[],
        },
        FactoryScalingCase {
            label: "zero effective factories emits zero IC and zero headroom",
            military_factories: 2,
            infra_damage: 100,
            ic_per_factory: 10,
            recipe: &[("raw_materials", 4)],
            starting_materials: &[("raw_materials", 50)],
            industry_tier: 0,
            expected_nominal_ic: 0,
            expected_produced_ic: 0,
            expected_headroom_bps: 0,
            expected_consumed: &[],
        },
        FactoryScalingCase {
            label: "empty input_recipe runs at 10_000 headroom with zero burn",
            military_factories: 2,
            infra_damage: 0,
            ic_per_factory: 10,
            recipe: &[],
            starting_materials: &[("raw_materials", 7)],
            industry_tier: 0,
            expected_nominal_ic: 20,
            expected_produced_ic: 20,
            expected_headroom_bps: 10_000,
            expected_consumed: &[],
        },
        FactoryScalingCase {
            label: "ic_efficiency_bps tech bonus scales nominal_ic cleanly",
            military_factories: 2,
            infra_damage: 0,
            ic_per_factory: 10,
            recipe: &[("raw_materials", 2)],
            starting_materials: &[("raw_materials", 20)],
            industry_tier: 1,
            expected_nominal_ic: 24,
            expected_produced_ic: 24,
            expected_headroom_bps: 10_000,
            expected_consumed: &[("raw_materials", 4)],
        },
    ];

    for case in cases {
        let mut bundle = economy_sandbox_bundle();
        bundle.economy.deposit_hexes.clear();
        bundle.economy.factory_rules.ic_per_military_factory = case.ic_per_factory;
        bundle.economy.factory_rules.input_recipe = material_map(case.recipe);
        let mut world = WorldState::from_scenario(bundle, 104).expect("factory test world");
        world
            .set_hex_factories(sandbox_hex_id(0, 0), 0, case.military_factories)
            .expect("set London factories");
        world
            .set_hex_infra_damage(sandbox_hex_id(0, 0), case.infra_damage)
            .expect("set London infra damage");
        if case.industry_tier > 0 {
            world
                .advance_unlocked_tech_tier(&slug("uk"), &slug("industry"), case.industry_tier)
                .expect("unlock industry tier");
        }
        let initial_materials = material_map(case.starting_materials);
        set_power_stockpile(
            &mut world,
            "uk",
            initial_materials.clone(),
            100,
            1_000,
            77,
            9_999,
        );

        let report = start_power_economy_turn(&mut world, &slug("uk")).expect("economy tick");
        assert_eq!(
            report.nominal_ic, case.expected_nominal_ic,
            "{}",
            case.label
        );
        assert_eq!(
            report.produced_ic, case.expected_produced_ic,
            "{}",
            case.label
        );
        assert_eq!(
            report.ic_headroom_bps, case.expected_headroom_bps,
            "{}",
            case.label
        );
        assert_eq!(
            report.consumed_materials,
            material_map(case.expected_consumed),
            "{}",
            case.label
        );

        let stockpile = &world.economy().stockpiles["uk"];
        assert_eq!(stockpile.available_ic, case.expected_produced_ic);
        assert_eq!(stockpile.last_ic_headroom_bps, case.expected_headroom_bps);
        assert!(stockpile.materials.values().all(|&amount| amount > 0));
        for (material_id, &starting_amount) in &initial_materials {
            let consumed_amount = material_amount(&report.consumed_materials, material_id);
            assert_eq!(
                material_amount(&stockpile.materials, material_id),
                starting_amount - consumed_amount,
                "{}",
                case.label
            );
        }
    }
}

/// Verifies passive accumulations and `PowerEconomyTickReport` totals (including `nominal_ic`,
/// `produced_ic`, and `available_ic` with `2` military factories at `ic_per_military_factory ==
/// MAX_JS_SAFE_INT`) saturate cleanly at `MAX_JS_SAFE_INT` without breaking `FowSession`
/// projections (`G-2`, `INV-4`).
#[test]
fn start_power_economy_turn_clamps_passive_accumulations_at_max_js_safe_int() {
    let mut bundle = economy_sandbox_bundle();
    bundle.economy.factory_rules.input_recipe.clear();
    bundle.economy.factory_rules.ic_per_military_factory = MAX_JS_SAFE_INT;
    let uk_deposit = bundle
        .economy
        .deposit_hexes
        .get_mut(&sandbox_hex_id(1, 0))
        .expect("UK deposit");
    uk_deposit.yield_per_turn = material_map(&[("raw_materials", MAX_JS_SAFE_INT)]);
    uk_deposit.fuel_yield = MAX_JS_SAFE_INT;
    let mut world = WorldState::from_scenario(bundle, 105).expect("safe-int test world");

    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", MAX_JS_SAFE_INT - 5)]),
        MAX_JS_SAFE_INT - 3,
        MAX_JS_SAFE_INT - 10,
        0,
        0,
    );

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("clamped economy tick");
    assert_eq!(
        material_amount(&report.extracted_materials, &slug("raw_materials")),
        MAX_JS_SAFE_INT
    );
    assert_eq!(report.extracted_fuel, MAX_JS_SAFE_INT);
    assert_eq!(report.nominal_ic, MAX_JS_SAFE_INT);
    assert_eq!(report.produced_ic, MAX_JS_SAFE_INT);
    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(
        material_amount(&stockpile.materials, &slug("raw_materials")),
        MAX_JS_SAFE_INT
    );
    assert_eq!(stockpile.fuel, MAX_JS_SAFE_INT);
    assert_eq!(stockpile.manpower, MAX_JS_SAFE_INT);
    assert_eq!(stockpile.available_ic, MAX_JS_SAFE_INT);

    let session = FowSession::new(world);
    let fow_view = session
        .fow_view(&slug("allies"))
        .expect("fow_view must succeed on MAX_JS_SAFE_INT stockpiles");
    assert_eq!(
        fow_view.economy.stockpiles["uk"].fuel.get(),
        MAX_JS_SAFE_INT
    );
    assert_eq!(
        fow_view.economy.stockpiles["uk"].available_ic.get(),
        MAX_JS_SAFE_INT
    );
}

/// Verifies `start_power_economy_turn` enforces the phase guard table (`MatchEnded`, unknown
/// `PreconditionFailed`, capitulated `InactivePower`), permits non-`active_power` ticks, and
/// leaves unrelated major powers and unreferenced material keys untouched (`G-2`, `INV-2`).
#[test]
fn start_power_economy_turn_enforces_guard_table_and_frame_condition() {
    let mut world = economy_sandbox_world(106);
    set_power_stockpile(
        &mut world,
        "germany",
        material_map(&[("raw_materials", 60), ("steel", 40), ("tungsten", 19)]),
        150,
        6_000,
        0,
        0,
    );
    let uk_stockpile_before = world.economy().stockpiles["uk"].clone();
    let usa_stockpile_before = world.economy().stockpiles["usa"].clone();

    let germany_report =
        start_power_economy_turn(&mut world, &slug("germany")).expect("non-active power allowed");
    assert_eq!(germany_report.power_id, slug("germany"));
    assert_eq!(
        material_amount(
            &world.economy().stockpiles["germany"].materials,
            &slug("tungsten")
        ),
        19
    );
    assert_eq!(world.economy().stockpiles["uk"], uk_stockpile_before);
    assert_eq!(world.economy().stockpiles["usa"], usa_stockpile_before);

    let hash_before_errors = world.compute_hash();
    let unknown_error = start_power_economy_turn(&mut world, &slug("unknown_power"))
        .expect_err("unknown power must fail closed");
    assert_eq!(unknown_error.code, EconomyErrorCode::PreconditionFailed);
    assert_eq!(world.compute_hash(), hash_before_errors);

    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    let hash_after_capitulation = world.compute_hash();
    let inactive_error = start_power_economy_turn(&mut world, &slug("usa"))
        .expect_err("capitulated power must fail with InactivePower");
    assert_eq!(inactive_error.code, EconomyErrorCode::InactivePower);
    assert_eq!(world.compute_hash(), hash_after_capitulation);

    world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let hash_after_victory = world.compute_hash();
    let match_ended_error = start_power_economy_turn(&mut world, &slug("uk"))
        .expect_err("ended match must fail with MatchEnded");
    assert_eq!(match_ended_error.code, EconomyErrorCode::MatchEnded);
    assert_eq!(world.compute_hash(), hash_after_victory);
}

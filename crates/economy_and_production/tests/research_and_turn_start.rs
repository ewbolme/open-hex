//! Integration tests for monotonic Hardware Tech R&D, affinity-driven passive progress,
//! zero-investment invariance, unbiased ±10% keyed-PRNG threshold variance, pre-breakthrough
//! factory-scaling timing, and start-of-turn capitulated-order pruning (`G-2`, `G-4`, `G-6`,
//! `INV-1`, `INV-3`, `INV-5`).

mod common;

use std::collections::BTreeMap;

use common::{
    assert_accepted_and_execute, build_post_remove_field_hq_world, economy_sandbox_bundle,
    economy_sandbox_world, find_seed_matching_tech_variance, major_nation, material_map,
    power_roles, predict_tech_variance_bps, queue_item, safe_i64, sandbox_hex_id,
    set_power_stockpile, slug, with_checkpoint_override,
};
use economy_and_production::{
    BASE_PASSIVE_TECH_PROGRESS_BPS, PHASE_RESEARCH_TICK, TECH_VARIANCE_MAX_BPS, TechBreakthrough,
    advance_power_production_queue, start_power_economy_turn,
};
use sim_core::{
    EconomyAction, MAX_JS_SAFE_INT, PlayableSide, RefitEntityRef, SimPhaseId, WorldState,
};

/// Verifies tracks with zero affinity and zero accumulated progress never draw PRNG values, never
/// store progress, and never advance across turns (`G-4`, `INV-5`).
#[test]
fn start_power_economy_turn_leaves_zero_investment_tracks_untouched() {
    assert_eq!(PHASE_RESEARCH_TICK, SimPhaseId(230));
    let mut world = economy_sandbox_world(301);

    for turn_index in 1_u32..=4 {
        if turn_index > 1 {
            world
                .advance_turn(turn_index, PlayableSide::Allies, slug("uk"))
                .expect("advance turn");
        }
        let report = start_power_economy_turn(&mut world, &slug("uk")).expect("UK economy tick");
        assert!(
            report
                .breakthroughs
                .iter()
                .all(|entry| entry.track_id.as_str() != "industry")
        );
        assert_eq!(
            world
                .unlocked_tech_tier(&slug("uk"), &slug("industry"))
                .expect("read industry tier"),
            0
        );
        assert!(
            world
                .economy()
                .tech_progress_ic
                .get("uk")
                .and_then(|tracks| tracks.get("industry"))
                .is_none()
        );
    }
}

/// Verifies positive national affinity adds `((next_tier_cost * 500 * affinity_bps) / 100_000_000)
/// .max(1)` passive IC progress per turn (`G-4`, `INV-5`).
#[test]
fn start_power_economy_turn_applies_affinity_passive_progress_and_min_one_floor() {
    assert_eq!(BASE_PASSIVE_TECH_PROGRESS_BPS, 500);
    let mut bundle = economy_sandbox_bundle();
    bundle.tech.national_affinities.insert(
        slug("uk"),
        BTreeMap::from([(slug("armor"), 10_000), (slug("naval_tech"), 1)]),
    );
    let mut world = WorldState::from_scenario(bundle, 302).expect("affinity world");

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("UK economy tick");
    assert!(report.breakthroughs.is_empty());
    let uk_progress = &world.economy().tech_progress_ic["uk"];
    assert_eq!(uk_progress["armor"], 5);
    assert_eq!(uk_progress["naval_tech"], 1);
}

/// Verifies passive R&D progress near `MAX_JS_SAFE_INT` saturates deterministically before
/// breakthrough subtraction (`remaining_progress_ic == MAX_JS_SAFE_INT - 100`) (`G-4`, `INV-4`).
#[test]
fn start_power_economy_turn_saturates_passive_tech_progress_at_max_js_safe_int() {
    let mut world = economy_sandbox_world(303);
    world
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), MAX_JS_SAFE_INT - 2)
        .expect("seed armor near MAX_JS_SAFE_INT");

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("saturated R&D tick");
    assert_eq!(
        report.breakthroughs,
        vec![TechBreakthrough {
            track_id: slug("armor"),
            previous_tier: 0,
            new_tier: 1,
            remaining_progress_ic: MAX_JS_SAFE_INT - 100,
        }]
    );
    assert_eq!(
        world
            .unlocked_tech_tier(&slug("uk"), &slug("armor"))
            .expect("armor tier 1"),
        1
    );
    assert_eq!(
        world.economy().tech_progress_ic["uk"]["armor"],
        MAX_JS_SAFE_INT - 100
    );
}

/// Verifies negative keyed-PRNG variance allows a sub-cost breakthrough at exact
/// `effective_threshold` (resetting remaining progress to `0`) while `effective_threshold - 1` on
/// the same seed does not break through (`G-4`, `INV-1`, `INV-5`).
#[test]
fn start_power_economy_turn_enforces_exact_negative_variance_threshold_boundary() {
    assert_eq!(TECH_VARIANCE_MAX_BPS, 1_000);
    let (seed, variance_bps) =
        find_seed_matching_tech_variance(1, 0, "uk", "industry", |variance| variance <= -500);
    let effective_threshold = ((100_i128 * i128::from(10_000 + variance_bps)) / 10_000) as i64;
    assert!(effective_threshold < 100);

    // Below threshold by 1 IC: no breakthrough.
    let mut below_world = economy_sandbox_world(seed);
    below_world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), effective_threshold - 1)
        .expect("seed threshold - 1");
    let below_report = start_power_economy_turn(&mut below_world, &slug("uk")).expect("below tick");
    assert!(
        below_report
            .breakthroughs
            .iter()
            .all(|entry| entry.track_id.as_str() != "industry")
    );
    assert_eq!(
        below_world.economy().tech_progress_ic["uk"]["industry"],
        effective_threshold - 1
    );

    // Exact effective_threshold via InvestResearch: breaks through with 0 carryover (no free IC).
    let mut exact_world = economy_sandbox_world(seed);
    set_power_stockpile(
        &mut exact_world,
        "uk",
        material_map(&[("raw_materials", 100), ("steel", 80)]),
        200,
        5_000,
        effective_threshold,
        10_000,
    );
    assert_accepted_and_execute(
        &mut exact_world,
        &EconomyAction::InvestResearch {
            tech_track_id: slug("industry"),
            ic_spend: safe_i64(effective_threshold),
        },
        "invest exact threshold",
    );
    let exact_report =
        start_power_economy_turn(&mut exact_world, &slug("uk")).expect("exact threshold tick");
    assert_eq!(
        exact_report.breakthroughs,
        vec![TechBreakthrough {
            track_id: slug("industry"),
            previous_tier: 0,
            new_tier: 1,
            remaining_progress_ic: 0,
        }]
    );
    assert!(
        exact_world
            .economy()
            .tech_progress_ic
            .get("uk")
            .and_then(|tracks| tracks.get("industry"))
            .is_none()
    );
}

/// Computes the effective tier-1 threshold (`cost = 100`) for UK `industry` at `(turn, action_seq)`.
fn industry_tier1_threshold(match_seed: u64, turn: u32, action_seq: u64) -> i64 {
    let variance_bps = predict_tech_variance_bps(match_seed, turn, action_seq, "uk", "industry");
    ((100_i128 * i128::from(10_000 + variance_bps)) / 10_000) as i64
}

/// Verifies positive keyed-PRNG variance delays breakthrough at base tier cost and that both
/// `turn` and `action_seq` independently drive the 6-element `SimRngKey` roll (`G-4`, `INV-1`,
/// `INV-5`).
#[test]
fn start_power_economy_turn_keys_variance_roll_by_turn_and_action_seq() {
    let (seed, effective_threshold) = (1_u64..=10_000)
        .find_map(|candidate_seed| {
            let threshold_turn3_seq7 = industry_tier1_threshold(candidate_seed, 3, 7);
            let threshold_turn1_seq0 = industry_tier1_threshold(candidate_seed, 1, 0);
            let threshold_turn3_seq0 = industry_tier1_threshold(candidate_seed, 3, 0);
            let threshold_turn1_seq7 = industry_tier1_threshold(candidate_seed, 1, 7);
            let isolates_both_fields = threshold_turn3_seq7 >= 105
                && threshold_turn3_seq7 != threshold_turn1_seq0
                && threshold_turn3_seq7 != threshold_turn3_seq0
                && threshold_turn3_seq7 != threshold_turn1_seq7;
            isolates_both_fields.then_some((candidate_seed, threshold_turn3_seq7))
        })
        .expect("deterministic seed isolating turn and action_seq within 1..=10_000");
    assert_ne!(effective_threshold, industry_tier1_threshold(seed, 1, 0));
    assert_ne!(effective_threshold, industry_tier1_threshold(seed, 3, 0));
    assert_ne!(effective_threshold, industry_tier1_threshold(seed, 1, 7));

    let base_world = with_checkpoint_override(&economy_sandbox_world(seed), |dynamic_state| {
        dynamic_state.turn_meta.turn = 3;
        dynamic_state.turn_meta.action_seq = 7;
    });

    // At effective_threshold - 1: delayed (no breakthrough yet).
    let mut delayed_world = base_world.clone();
    delayed_world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), effective_threshold - 1)
        .expect("seed delayed progress");
    let delayed_report =
        start_power_economy_turn(&mut delayed_world, &slug("uk")).expect("delayed tick");
    assert!(
        delayed_report
            .breakthroughs
            .iter()
            .all(|entry| entry.track_id.as_str() != "industry")
    );

    // At effective_threshold: breaks through cleanly.
    let mut breakthrough_world = base_world;
    breakthrough_world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), effective_threshold)
        .expect("seed exact turn-3 threshold");
    let breakthrough_report =
        start_power_economy_turn(&mut breakthrough_world, &slug("uk")).expect("breakthrough tick");
    assert_eq!(
        breakthrough_report.breakthroughs,
        vec![TechBreakthrough {
            track_id: slug("industry"),
            previous_tier: 0,
            new_tier: 1,
            remaining_progress_ic: effective_threshold - 100,
        }]
    );
}

/// Verifies over-investment carries over `updated_progress - next_tier_cost` below `max_tier` and
/// strips progress to `0` upon unlocking `max_tier` (`G-4`, `INV-5`).
#[test]
fn start_power_economy_turn_carries_over_surplus_and_strips_progress_at_max_tier() {
    let mut world = economy_sandbox_world(304);
    world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), 135)
        .expect("seed tier-1 over-investment");
    let tier1_report = start_power_economy_turn(&mut world, &slug("uk")).expect("tier 1 tick");
    assert_eq!(
        tier1_report.breakthroughs,
        vec![TechBreakthrough {
            track_id: slug("industry"),
            previous_tier: 0,
            new_tier: 1,
            remaining_progress_ic: 35,
        }]
    );
    assert_eq!(world.economy().tech_progress_ic["uk"]["industry"], 35);

    world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), 250)
        .expect("seed tier-2 over-investment");
    world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to turn 2");
    let tier2_report = start_power_economy_turn(&mut world, &slug("uk")).expect("tier 2 tick");
    assert_eq!(
        tier2_report.breakthroughs,
        vec![TechBreakthrough {
            track_id: slug("industry"),
            previous_tier: 1,
            new_tier: 2,
            remaining_progress_ic: 0,
        }]
    );
    assert_eq!(
        world
            .unlocked_tech_tier(&slug("uk"), &slug("industry"))
            .expect("unlocked max tier 2"),
        2
    );
    assert!(
        world
            .economy()
            .tech_progress_ic
            .get("uk")
            .and_then(|tracks| tracks.get("industry"))
            .is_none()
    );
}

/// Verifies tracks already at `max_tier` remain capped monotonically with zero further progress
/// or breakthroughs (`G-4`, `INV-5`).
#[test]
fn start_power_economy_turn_skips_tracks_already_at_max_tier() {
    let mut world = economy_sandbox_world(305);
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 2)
        .expect("advance armor to max_tier 2");

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("maxed track tick");
    assert!(report.breakthroughs.is_empty());
    assert_eq!(
        world
            .unlocked_tech_tier(&slug("uk"), &slug("armor"))
            .expect("armor stays at max_tier"),
        2
    );
    assert!(
        world
            .economy()
            .tech_progress_ic
            .get("uk")
            .and_then(|tracks| tracks.get("armor"))
            .is_none()
    );
}

/// Verifies same-turn R&D breakthroughs evaluate breakthrough-turn factory scaling against the
/// pre-breakthrough tier, apply immediately to same-turn `RefitEntity` and deployment, and take
/// effect on factory scaling on the following turn (`G-2`, `G-4`, `INV-1`).
#[test]
fn start_power_economy_turn_applies_pre_breakthrough_factory_timing_and_immediate_same_turn_refit()
{
    let mut bundle = economy_sandbox_bundle();
    bundle.economy.deposit_hexes.clear();
    bundle.economy.factory_rules.input_recipe = material_map(&[("raw_materials", 1)]);
    let mut world = WorldState::from_scenario(bundle, 306).expect("timing test world");
    world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), 120)
        .expect("seed industry breakthrough");
    world
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), 120)
        .expect("seed armor breakthrough");
    world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 80)
        .expect("supply UK armor hex");
    world
        .set_production_queue(
            &slug("uk"),
            vec![queue_item(
                "armor_div",
                sandbox_hex_id(1, 0),
                "uk_theater_west",
                major_nation("uk"),
                10,
                80,
            )],
        )
        .expect("queue nearly complete armor division");

    let turn1_report =
        start_power_economy_turn(&mut world, &slug("uk")).expect("Turn 1 economy tick");
    assert_eq!(turn1_report.nominal_ic, 20);
    assert_eq!(turn1_report.produced_ic, 20);
    assert_eq!(
        world
            .unlocked_tech_tier(&slug("uk"), &slug("industry"))
            .expect("industry unlocked tier 1"),
        1
    );

    let refit_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
        "same-turn refit uses newly unlocked armor tier 1",
    );
    assert_eq!(refit_outcome.new_refit_tier, Some(1));

    let current_materials = world.economy().stockpiles["uk"].materials.clone();
    set_power_stockpile(&mut world, "uk", current_materials, 200, 5_000, 15, 10_000);
    let queue_report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("deploy armor div");
    assert_eq!(queue_report.deployed.len(), 1);
    let deployed_unit = world
        .entities()
        .ground_units
        .values()
        .find(|unit| {
            matches!(
                unit.location,
                sim_core::GroundUnitLocation::LandHex { hex } if hex == sandbox_hex_id(1, 0)
            )
        })
        .expect("deployed armor unit at (1, 0)");
    assert_eq!(deployed_unit.refit_tier, 1);
    assert_eq!(deployed_unit.movement_points_remaining, 6);

    world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2");
    let turn2_report =
        start_power_economy_turn(&mut world, &slug("uk")).expect("Turn 2 economy tick");
    assert_eq!(turn2_report.nominal_ic, 24);
    assert_eq!(turn2_report.produced_ic, 24);
}

/// Verifies `start_power_economy_turn` skips `set_production_queue` when
/// `pruned_capitulated_count == 0`, allowing a zero-operational-node major power to complete its
/// economy tick cleanly (`G-4`, `G-6`, `INV-2`).
#[test]
fn start_power_economy_turn_skips_queue_write_when_zero_pruned_even_without_operational_nodes() {
    let mut bundle = economy_sandbox_bundle();
    bundle.oob.command_nodes.remove("usa_theater_atlantic");
    bundle.oob.ground_units.remove("usa_infantry_1");
    bundle
        .roles
        .power_roles
        .insert(slug("usa"), power_roles("usa", "usa_high_command", &[]));
    let mut world = WorldState::from_scenario(bundle, 307).expect("zero-node USA world");

    let report = start_power_economy_turn(&mut world, &slug("usa"))
        .expect("zero-operational-node power with 0 pruned orders must succeed");
    assert_eq!(report.power_id, slug("usa"));
    assert_eq!(report.pruned_capitulated_count, 0);
    assert_eq!(report.nominal_ic, 20);
    assert_eq!(report.produced_ic, 20);
    assert!(world.economy().production_queue["usa"].is_empty());
}

/// Verifies `start_power_economy_turn` prunes capitulated aligned-minor orders while preserving
/// surviving orders' parent `TheaterBranchCommand` auto-reparented by `remove_field_hq` and
/// leaving unrelated major powers untouched (`G-4`, `G-6`, `INV-3`).
#[test]
fn start_power_economy_turn_preserves_parent_theater_when_pruning_after_field_hq_removal() {
    let mut world = build_post_remove_field_hq_world(308);
    world
        .set_production_queue(
            &slug("germany"),
            vec![queue_item(
                "infantry_div",
                sandbox_hex_id(10, 0),
                "germany_theater_west",
                major_nation("germany"),
                35,
                40,
            )],
        )
        .expect("seed Germany queue item");
    let germany_queue_before = world.economy().production_queue["germany"].clone();
    let germany_stockpile_before = world.economy().stockpiles["germany"].clone();

    let report = start_power_economy_turn(&mut world, &slug("uk")).expect("UK economy tick");
    assert_eq!(report.pruned_capitulated_count, 1);
    let uk_queue = &world.economy().production_queue["uk"];
    assert_eq!(uk_queue.len(), 1);
    assert_eq!(uk_queue[0].owner_nation, major_nation("uk"));
    assert_eq!(uk_queue[0].command_node_id, slug("uk_theater_west"));
    assert_eq!(uk_queue[0].target_hex, sandbox_hex_id(1, 0));
    assert_eq!(
        world.economy().production_queue["germany"],
        germany_queue_before
    );
    assert_eq!(
        world.economy().stockpiles["germany"],
        germany_stockpile_before
    );
    world
        .verify_cinv6()
        .expect("CINV-6 holds after turn start pruning");
}

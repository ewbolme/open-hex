//! Unit and integration tests for `compute_stage2a_delta_summary`: cross-view preconditions,
//! own-side economic/tech/queue/belligerency/decision deltas, `SafeI64` overflow, and zero
//! FoW/private-enemy leakage (`G-5`, `INV-2`, `CINV-2`).

mod common;

use std::collections::BTreeMap;

use common::{major_nation, minor_nation, sandbox_bundle, sandbox_world, slug};
use fog_of_war::testkit::ReferenceEngine;
use fog_of_war::{ProductionQueueItemView, SimulationEngine, SpottedGroundUnitView};
use sim_core::{
    CampaignAction, ConditionExpr, DecisionOptionDef, DecisionSpec, DeclarativeEventDef,
    EconomyAction, HexCoord, MAX_JS_SAFE_INT, SafeI64, TurnAction, WorldState,
};
use tactical_executor::{TacticalErrorCode, compute_stage2a_delta_summary};

/// Builds a Stage 2 world with UK armor/infantry/air tech tracks and one still-open UK decision.
fn build_rich_stage2_engine(match_seed: u64) -> ReferenceEngine {
    let mut bundle = sandbox_bundle();
    let armor_track = bundle.tech.tracks["armor"].clone();
    bundle
        .tech
        .tracks
        .insert(slug("infantry_doctrine"), armor_track.clone());
    bundle
        .tech
        .tracks
        .insert(slug("air_doctrine"), armor_track.clone());
    bundle
        .tech
        .tracks
        .insert(slug("naval_doctrine"), armor_track);
    bundle.events.events.insert(
        slug("evt_uk_still_open"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("uk"),
                prompt_key: "uk_open_prompt".to_owned(),
                default_option_id: slug("opt_hold"),
                options: BTreeMap::from([(
                    slug("opt_hold"),
                    DecisionOptionDef {
                        label_key: "hold_label".to_owned(),
                        effects: Vec::new(),
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("world with decision");
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 2)
        .expect("unlock armor tier 2");
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("infantry_doctrine"), 2)
        .expect("unlock infantry doctrine tier 2");
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("air_doctrine"), 1)
        .expect("unlock air doctrine tier 1");
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("naval_doctrine"), 1)
        .expect("unlock naval doctrine tier 1");
    world
        .set_pending_decision(slug("evt_uk_still_open"), slug("uk"))
        .expect("add still-open UK decision");

    let mut engine = ReferenceEngine::new(world);
    engine.begin_stage2().expect("begin Stage 2");
    engine
        .apply_action(&TurnAction::Economy {
            action: EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        })
        .expect("queue production");
    engine
}

/// Verifies `compute_stage2a_delta_summary` rejects each isolated cross-view precondition mismatch
/// with `TacticalErrorCode::InvalidScope` (`G-5`).
#[test]
fn compute_stage2a_delta_summary_rejects_invalid_cross_view_preconditions() {
    let mut engine = ReferenceEngine::new(sandbox_world(501));
    engine.begin_stage2().expect("begin Stage 2");
    let baseline_before = engine.active_fow_view().expect("frozen view").clone();
    let after = engine.stage2_validation_view().expect("Stage 2 view");

    let mut wrong_side = baseline_before.clone();
    wrong_side.viewing_side = slug("axis");

    let mut wrong_turn = baseline_before.clone();
    wrong_turn.turn = 2;

    let mut wrong_before_power = baseline_before.clone();
    wrong_before_power.active_power = slug("usa");

    // Match `before.active_power == requested_power` ("usa") so strictly `after.active_power` fails.
    let mut matching_before_power_for_usa = baseline_before.clone();
    matching_before_power_for_usa.active_power = slug("usa");

    let mut missing_before_stockpile = baseline_before.clone();
    missing_before_stockpile.economy.stockpiles.remove("uk");

    let cases: &[(&str, fog_of_war::FowView, sim_core::MajorPowerId)] = &[
        ("viewing_side mismatch", wrong_side, slug("uk")),
        ("turn mismatch", wrong_turn, slug("uk")),
        (
            "before active_power mismatch",
            wrong_before_power,
            slug("uk"),
        ),
        (
            "after active_power mismatch",
            matching_before_power_for_usa,
            slug("usa"),
        ),
        (
            "missing before stockpile",
            missing_before_stockpile,
            slug("uk"),
        ),
    ];

    for (case_label, candidate_before, requested_power) in cases {
        let error = compute_stage2a_delta_summary(candidate_before, after, requested_power, 0)
            .expect_err(&format!("{case_label} must fail with InvalidScope"));
        assert_eq!(
            error.code,
            TacticalErrorCode::InvalidScope,
            "unexpected error code for {case_label}: {error:?}"
        );
    }
}

/// Verifies exact `economy_before`/`economy_after` snapshots, resource/material deltas,
/// strictly-increased `unlocked_tech_tier_changes` (`after_tier`), `false -> true` belligerency
/// filtering, and own-power `resolved_pending_decisions` (`G-5`).
#[test]
fn compute_stage2a_delta_summary_projects_own_side_deltas_and_public_belligerency() {
    let engine = build_rich_stage2_engine(502);
    let mut before = engine.active_fow_view().expect("frozen before").clone();

    let uk_before = before
        .economy
        .stockpiles
        .get_mut("uk")
        .expect("uk stockpile");
    uk_before.fuel = SafeI64::new(225).expect("safe");
    uk_before.manpower = SafeI64::new(4_500).expect("safe");
    uk_before.available_ic = SafeI64::new(50).expect("safe");
    // Omit `steel` from `before` (0 -> 60 in `after`) to test `after`-only union key, keep
    // `raw_materials` unchanged (omitted), and keep `rubber` `before`-only (15 -> 0 = -15).
    uk_before.materials = BTreeMap::from([
        (slug("raw_materials"), SafeI64::new(100).expect("safe")),
        (slug("rubber"), SafeI64::new(15).expect("safe")),
    ]);
    let expected_economy_before = uk_before.clone();

    // `armor`: 1 -> 2 (included as 2), `naval_doctrine`: absent -> 1 (included as 1),
    // `infantry_doctrine`: 2 -> 2 (omitted), `air_doctrine`: 2 -> 1 (omitted).
    before.economy.unlocked_tech_tier.insert(
        slug("uk"),
        BTreeMap::from([
            (slug("armor"), 1),
            (slug("infantry_doctrine"), 2),
            (slug("air_doctrine"), 2),
        ]),
    );
    before
        .diplomacy
        .major_powers
        .get_mut("uk")
        .expect("uk")
        .belligerent = false;
    before
        .diplomacy
        .minor_nations
        .get_mut("canada")
        .expect("canada")
        .belligerent = false;
    // Negative control: `usa` transitions `true -> false` and must NOT appear in `belligerent_changed_to_true`.
    before
        .diplomacy
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .belligerent = true;
    before
        .diplomacy
        .pending_decisions
        .insert(slug("evt_uk_resolved_b"), slug("uk"));
    before
        .diplomacy
        .pending_decisions
        .insert(slug("evt_uk_resolved_a"), slug("uk"));
    before
        .diplomacy
        .pending_decisions
        .insert(slug("evt_usa_resolved"), slug("usa"));

    let after = engine.stage2_validation_view().expect("Stage 2 view");
    let expected_economy_after = after.as_fow_view().economy.stockpiles["uk"].clone();
    let summary = compute_stage2a_delta_summary(&before, after, &slug("uk"), 3)
        .expect("delta summary must succeed");

    assert_eq!(summary.major_power_id, slug("uk"));
    assert_eq!(summary.turn, 1);
    assert_eq!(summary.committed_action_count, 3);
    assert_eq!(summary.economy_before, expected_economy_before);
    assert_eq!(summary.economy_after, expected_economy_after);
    assert_eq!(summary.fuel_delta, SafeI64::new(-25).expect("safe"));
    assert_eq!(summary.manpower_delta, SafeI64::new(500).expect("safe"));
    assert_eq!(summary.available_ic_delta, SafeI64::new(-50).expect("safe"));
    assert_eq!(
        summary.material_deltas,
        BTreeMap::from([
            (slug("rubber"), SafeI64::new(-15).expect("safe")),
            (slug("steel"), SafeI64::new(60).expect("safe")),
        ])
    );
    assert_eq!(
        summary.unlocked_tech_tier_changes,
        BTreeMap::from([(slug("armor"), 2), (slug("naval_doctrine"), 1)])
    );
    assert_eq!(summary.newly_queued_production_count, 1);
    assert_eq!(
        summary.belligerent_changed_to_true,
        vec![major_nation("uk"), minor_nation("canada")]
    );
    assert_eq!(
        summary.resolved_pending_decisions,
        vec![slug("evt_uk_resolved_a"), slug("evt_uk_resolved_b")]
    );
}

/// Verifies `newly_queued_production_count` saturates cleanly to `0` when the queue shrinks (`G-5`).
#[test]
fn compute_stage2a_delta_summary_saturates_shrinking_production_queue_to_zero() {
    let engine = build_rich_stage2_engine(505);
    let mut before = engine.active_fow_view().expect("frozen before").clone();
    before.economy.production_queue.insert(
        slug("uk"),
        vec![
            ProductionQueueItemView {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
                remaining_ic: SafeI64::new(10).expect("safe"),
                total_ic: SafeI64::new(10).expect("safe"),
            },
            ProductionQueueItemView {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
                remaining_ic: SafeI64::new(10).expect("safe"),
                total_ic: SafeI64::new(10).expect("safe"),
            },
        ],
    );
    let after = engine.stage2_validation_view().expect("Stage 2 view");
    let summary = compute_stage2a_delta_summary(&before, after, &slug("uk"), 1)
        .expect("shrinking queue saturates cleanly");
    assert_eq!(summary.newly_queued_production_count, 0);
}

/// Verifies `SafeI64` economic delta overflow returns `TacticalErrorCode::IntegerOverflow` (`G-5`).
#[test]
fn compute_stage2a_delta_summary_rejects_safe_i64_delta_overflow() {
    let mut engine = ReferenceEngine::new(sandbox_world(506));
    engine.begin_stage2().expect("begin Stage 2");
    let mut before = engine.active_fow_view().expect("frozen before").clone();
    // `after.fuel` is 200; subtracting `-MAX_JS_SAFE_INT` yields `MAX_JS_SAFE_INT + 200` (out of SafeI64 range).
    before
        .economy
        .stockpiles
        .get_mut("uk")
        .expect("uk stockpile")
        .fuel = SafeI64::new(-MAX_JS_SAFE_INT).expect("minimum SafeI64");

    let after = engine.stage2_validation_view().expect("Stage 2 view");
    let error = compute_stage2a_delta_summary(&before, after, &slug("uk"), 0)
        .expect_err("SafeI64 fuel delta overflow must fail closed");
    assert_eq!(error.code, TacticalErrorCode::IntegerOverflow);
}

/// Verifies `compute_stage2a_delta_summary` works end-to-end against real `ReferenceEngine` Stage 2
/// actions (`InvestResearch`, `QueueProduction`, `DeclareWar`) (`G-5`).
#[test]
fn compute_stage2a_delta_summary_tracks_real_reference_engine_stage2_orders() {
    let mut world = sandbox_world(503);
    let mut usa_economy = world.economy().stockpiles["usa"].clone();
    usa_economy.available_ic = 80;
    world
        .set_power_economy(&slug("usa"), usa_economy)
        .expect("seed USA IC");

    let mut engine = ReferenceEngine::new(world);
    engine.end_turn().expect("advance UK -> USA");
    assert_eq!(engine.active_power(), &slug("usa"));

    engine.begin_stage2().expect("USA begin Stage 2");
    engine
        .apply_action(&TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: SafeI64::new(30).expect("safe"),
            },
        })
        .expect("USA invest research");
    engine
        .apply_action(&TurnAction::Economy {
            action: EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 5),
                command_node_id: slug("usa_theater_atlantic"),
                owner_nation: major_nation("usa"),
            },
        })
        .expect("USA queue production");
    engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::DeclareWar {
                target: major_nation("germany"),
            },
        })
        .expect("USA declare war on Germany");

    let before = engine.active_fow_view().expect("frozen before");
    let after = engine.stage2_validation_view().expect("Stage 2 after");
    let summary = compute_stage2a_delta_summary(before, after, &slug("usa"), 3)
        .expect("compute Stage 2a delta");

    assert_eq!(summary.major_power_id, slug("usa"));
    assert_eq!(summary.committed_action_count, 3);
    assert_eq!(summary.available_ic_delta, SafeI64::new(-30).expect("safe"));
    assert_eq!(summary.newly_queued_production_count, 1);
    assert_eq!(
        summary.belligerent_changed_to_true,
        vec![major_nation("usa")]
    );
}

/// Verifies `compute_stage2a_delta_summary` ignores map visibility, spotted enemy tables, private
/// diplomatic fields (`morale_bps`/`mobilization_bps`), and non-active-power stockpiles (`INV-2`).
#[test]
fn compute_stage2a_delta_summary_has_zero_visibility_or_private_enemy_leakage() {
    let mut engine = ReferenceEngine::new(sandbox_world(504));
    engine.begin_stage2().expect("begin Stage 2");

    let baseline_before = engine.active_fow_view().expect("frozen before").clone();
    let after = engine.stage2_validation_view().expect("Stage 2 view");
    let baseline_summary = compute_stage2a_delta_summary(&baseline_before, after, &slug("uk"), 0)
        .expect("baseline summary");

    let mut mutated_before = baseline_before;
    mutated_before.hexes.clear();
    mutated_before.spotted_ground_units.insert(
        slug("ghost_enemy"),
        SpottedGroundUnitView {
            unit_id: slug("ghost_enemy"),
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("germany"),
            hex: HexCoord::new(8, 1),
            strength_bps: 5_000,
            entrenchment: 2,
        },
    );
    mutated_before
        .diplomacy
        .major_powers
        .get_mut("germany")
        .expect("germany")
        .morale_bps = Some(1_234);
    mutated_before
        .diplomacy
        .major_powers
        .get_mut("uk")
        .expect("uk")
        .mobilization_bps = Some(9_999);
    mutated_before
        .economy
        .stockpiles
        .get_mut("usa")
        .expect("usa")
        .fuel = SafeI64::new(1).expect("safe");

    let isolated_summary = compute_stage2a_delta_summary(&mutated_before, after, &slug("uk"), 0)
        .expect("isolated summary");
    assert_eq!(
        isolated_summary, baseline_summary,
        "map hexes, spotted enemies, private morale/mobilization, and allied stockpiles must not affect Stage2aDeltaSummary"
    );
}

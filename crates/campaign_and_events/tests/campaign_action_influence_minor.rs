//! Integration tests for `CampaignAction::InfluenceMinor` covering validation/execution parity,
//! signed alignment shifts, zero normalization, Allies and Axis threshold joining, non-belligerent
//! alignment, excess IC consumption, and threshold-only `next_entity_seq` headroom checks (`G-2`,
//! `G-3`, `INV-1`, `INV-3`, `INV-4`).

mod common;

use campaign_and_events::{
    CampaignErrorCode, INFLUENCE_BPS_PER_IC, MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS,
    execute_campaign_action,
};
use common::{
    assert_campaign_action_accepted_and_execute, assert_campaign_action_rejected_atomically,
    campaign_sandbox_bundle, campaign_sandbox_world, live_entity_count, minor_nation, safe_i64,
    set_power_available_ic, slug, with_checkpoint_override, world_with_active_power,
    world_with_uk_active,
};
use fog_of_war::ValidationErrorCode;
use scenario_schema::MobilizationUnitDef;
use sim_core::{
    CampaignAction, DomainEvent, HexCoord, InitialAlignment, MAX_JS_SAFE_INT, PlayableSide,
};

/// Builds a sandbox bundle giving neutral `norway` one dormant ground division at `(0, 4)`.
fn bundle_with_norway_mobilization() -> sim_core::ScenarioBundle {
    let mut bundle = campaign_sandbox_bundle();
    bundle.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(0, 4),
        }],
    );
    bundle
}

/// Verifies `InfluenceMinor` rejections across unknown, aligned, spawnable, capitulated,
/// non-positive IC, and insufficient IC inputs maintain 1:1 parity and zero mutation (`G-2`, `INV-3`).
#[test]
fn influence_minor_rejections_preserve_validator_executor_parity_and_world_hash() {
    let mut world = campaign_sandbox_world(301);
    set_power_available_ic(&mut world, "uk", 20);

    let cases = [
        (
            "unknown minor nation",
            "unknown_minor",
            5,
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "already aligned minor (Canada)",
            "canada",
            5,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "spawnable_midgame minor (Poland)",
            "poland",
            5,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "zero IC spend rejected",
            "norway",
            0,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "negative IC spend rejected",
            "norway",
            -10,
            ValidationErrorCode::RuleViolation,
        ),
        (
            "IC spend exceeding available_ic rejected",
            "norway",
            21,
            ValidationErrorCode::InsufficientResources,
        ),
    ];

    for (label, minor_slug, ic_amount, expected_validation) in cases {
        assert_campaign_action_rejected_atomically(
            &mut world,
            &CampaignAction::InfluenceMinor {
                minor_nation_id: slug(minor_slug),
                ic_spend: safe_i64(ic_amount),
            },
            expected_validation,
            CampaignErrorCode::PreconditionFailed,
            label,
        );
    }

    world
        .capitulate_nation(&minor_nation("norway"))
        .expect("capitulate Norway");
    assert_campaign_action_rejected_atomically(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(5),
        },
        ValidationErrorCode::RuleViolation,
        CampaignErrorCode::PreconditionFailed,
        "capitulated unaligned minor rejected",
    );
}

/// Verifies `InfluenceMinor` shifts alignment by `INFLUENCE_BPS_PER_IC`, normalizes exact `0` to
/// `None`, crosses sides cleanly, and preserves unrelated stockpile fields (`G-2`, `G-3`, `INV-1`).
#[test]
fn influence_minor_shifts_alignment_normalizes_zero_and_preserves_unrelated_economy() {
    let mut world = campaign_sandbox_world(302);
    set_power_available_ic(&mut world, "uk", 100);
    set_power_available_ic(&mut world, "germany", 100);

    let uk_stockpile_before = world.economy().stockpiles["uk"].clone();
    let allies_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(10),
        },
        "UK shifts Norway +500 bps toward Allies",
    );
    assert_eq!(allies_outcome.ic_spent, 10);
    assert!(allies_outcome.events.is_empty());
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].alignment,
        Some(InitialAlignment {
            side: PlayableSide::Allies,
            bps: 2_500 + 10 * INFLUENCE_BPS_PER_IC,
        })
    );
    let uk_stockpile_after = &world.economy().stockpiles["uk"];
    assert_eq!(uk_stockpile_after.available_ic, 90);
    assert_eq!(uk_stockpile_after.materials, uk_stockpile_before.materials);
    assert_eq!(uk_stockpile_after.fuel, uk_stockpile_before.fuel);
    assert_eq!(uk_stockpile_after.manpower, uk_stockpile_before.manpower);
    assert_eq!(
        uk_stockpile_after.last_ic_headroom_bps,
        uk_stockpile_before.last_ic_headroom_bps
    );

    world
        .advance_turn(1, PlayableSide::Axis, slug("germany"))
        .expect("activate Germany");
    let zero_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(60),
        },
        "Germany neutralizes Norway alignment to exact zero",
    );
    assert_eq!(zero_outcome.ic_spent, 60);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].alignment,
        None
    );

    let axis_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(10),
        },
        "Germany shifts Norway from None to Axis 500",
    );
    assert_eq!(axis_outcome.ic_spent, 10);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].alignment,
        Some(InitialAlignment {
            side: PlayableSide::Axis,
            bps: 500,
        })
    );
}

/// Verifies belligerent Allies `InfluenceMinor` reaching `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS`
/// consumes excess IC without refund (even at `MAX_JS_SAFE_INT`), aligns the minor, emits
/// `MinorAligned` and `WarEntered`, and mobilizes dormant forces (`G-2`, `G-3`, `INV-1`, `INV-4`).
#[test]
fn influence_minor_reaching_threshold_aligns_belligerent_minor_and_consumes_excess_ic() {
    assert_eq!(MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS, 10_000);
    let mut uk_world = world_with_uk_active(bundle_with_norway_mobilization(), 303);
    uk_world
        .set_minor_alignment(
            &slug("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Axis,
                bps: 10_000,
            }),
        )
        .expect("seed Norway at Axis 10_000");
    set_power_available_ic(&mut uk_world, "uk", MAX_JS_SAFE_INT);

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut uk_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(MAX_JS_SAFE_INT),
        },
        "UK swings Norway across full 20_000 bps range with MAX_JS_SAFE_INT spend",
    );
    assert_eq!(outcome.ic_spent, MAX_JS_SAFE_INT);
    assert_eq!(uk_world.economy().stockpiles["uk"].available_ic, 0);
    assert_eq!(
        outcome.events,
        vec![
            DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("uk"),
                command_node_id: slug("minor_theater_norway"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("norway"),
                side_id: slug("allies"),
            },
        ]
    );
    assert!(
        uk_world
            .entities()
            .ground_units
            .values()
            .any(|unit| unit.owner_nation == minor_nation("norway"))
    );
}

/// Verifies Axis `InfluenceMinor` stays unaligned at `-9_950` bps (`Axis 9_950`) and joins Axis on
/// the final `1` IC push to `-10_000`, emitting `MinorAligned` + `WarEntered(axis)` and mobilizing
/// dormant forces (`G-3`, `INV-1`, `INV-4`).
#[test]
fn influence_minor_axis_threshold_stays_unaligned_at_9950_and_joins_at_10000() {
    let mut world = world_with_active_power(
        bundle_with_norway_mobilization(),
        304,
        PlayableSide::Axis,
        "germany",
    );
    set_power_available_ic(&mut world, "germany", 300);

    // Norway starts at +2_500 (Allies); 249 IC = -12_450 bps -> -9_950 (Axis 9_950, below threshold).
    let near_threshold = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(249),
        },
        "Germany pushes Norway to Axis 9_950 without joining",
    );
    assert_eq!(near_threshold.ic_spent, 249);
    assert!(near_threshold.events.is_empty());
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        None
    );
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].alignment,
        Some(InitialAlignment {
            side: PlayableSide::Axis,
            bps: 9_950,
        })
    );

    // Final 1 IC = -50 bps -> -10_000 joins Axis under Germany and mobilizes Norway's unit.
    let join_outcome = assert_campaign_action_accepted_and_execute(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(1),
        },
        "Germany pushes Norway from Axis 9_950 to Axis 10_000 and aligns it",
    );
    assert_eq!(join_outcome.ic_spent, 1);
    assert_eq!(
        join_outcome.events,
        vec![
            DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("germany"),
                command_node_id: slug("minor_theater_norway"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("norway"),
                side_id: slug("axis"),
            },
        ]
    );
    let norway = &world.diplomacy_weather().minor_nations["norway"];
    assert_eq!(norway.controlling_major_power, Some(slug("germany")));
    assert_eq!(norway.alignment, None);
    assert!(norway.belligerent);
    assert!(
        world
            .entities()
            .ground_units
            .values()
            .any(|unit| unit.owner_nation == minor_nation("norway"))
    );
}

/// Verifies pre-war `InfluenceMinor` reaching `MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS` aligns and
/// mobilizes the minor with `belligerent == false`, emitting `MinorAligned` without `WarEntered`
/// (`G-3`, `INV-4`).
#[test]
fn influence_minor_by_non_belligerent_power_aligns_without_emitting_war_entered() {
    let mut usa_world = world_with_active_power(
        bundle_with_norway_mobilization(),
        305,
        PlayableSide::Allies,
        "usa",
    );
    set_power_available_ic(&mut usa_world, "usa", 200);

    let outcome = assert_campaign_action_accepted_and_execute(
        &mut usa_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
        "pre-war USA aligns Norway at 10_000 bps without WarEntered",
    );
    assert_eq!(outcome.ic_spent, 150);
    assert_eq!(
        outcome.events,
        vec![DomainEvent::MinorAligned {
            minor_nation_id: slug("norway"),
            controlling_major_power: slug("usa"),
            command_node_id: slug("minor_theater_norway"),
        }]
    );
    assert!(!usa_world.diplomacy_weather().minor_nations["norway"].belligerent);
    assert!(
        usa_world
            .entities()
            .ground_units
            .values()
            .any(|unit| unit.owner_nation == minor_nation("norway"))
    );
}

/// Verifies `InfluenceMinor` bypasses the `next_entity_seq` headroom check below the join
/// threshold even at `u64::MAX`, and aborts atomically with `IntegerOverflow` upon reaching the
/// join threshold with dormant spawns (`G-2`, `INV-3`).
#[test]
fn influence_minor_headroom_check_runs_only_on_threshold_join_with_spawns() {
    let mut base_world = world_with_uk_active(bundle_with_norway_mobilization(), 306);
    set_power_available_ic(&mut base_world, "uk", 500);

    let mut sub_threshold_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX;
    });
    let sub_outcome = assert_campaign_action_accepted_and_execute(
        &mut sub_threshold_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(10),
        },
        "sub-threshold InfluenceMinor bypasses next_entity_seq headroom check",
    );
    assert_eq!(sub_outcome.ic_spent, 10);

    let live_count = live_entity_count(&base_world);
    let mut tight_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 1;
    });
    let hash_before = tight_world.compute_hash();
    let overflow_error = execute_campaign_action(
        &mut tight_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
    )
    .expect_err("threshold InfluenceMinor with spawns must abort near u64::MAX");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
    assert_eq!(tight_world.compute_hash(), hash_before);
}

/// Verifies rejected threshold-reaching `InfluenceMinor` actions (headroom overflow, insufficient
/// IC, and ineligible targets) leave `available_ic` and `WorldStateHash` unchanged, while a valid
/// threshold-reaching neighbor deducts exact `ic_spend` (`G-2`, `G-3`, `INV-3`).
#[test]
fn influence_minor_rejected_threshold_join_preserves_available_ic_while_valid_neighbor_deducts() {
    let mut base_world = world_with_uk_active(bundle_with_norway_mobilization(), 307);
    set_power_available_ic(&mut base_world, "uk", 200);

    // 1. Threshold-reaching headroom overflow preserves available_ic and WorldStateHash.
    let live_count = live_entity_count(&base_world);
    let mut overflow_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 1;
    });
    let overflow_hash_before = overflow_world.compute_hash();
    let overflow_error = execute_campaign_action(
        &mut overflow_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
    )
    .expect_err("threshold join overflowing next_entity_seq must fail closed");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
    assert_eq!(overflow_world.economy().stockpiles["uk"].available_ic, 200);
    assert_eq!(
        overflow_world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        None
    );
    assert_eq!(overflow_world.compute_hash(), overflow_hash_before);

    // 2. Threshold-reaching insufficient IC preserves available_ic and WorldStateHash.
    let mut low_ic_world = base_world.clone();
    set_power_available_ic(&mut low_ic_world, "uk", 149);
    assert_campaign_action_rejected_atomically(
        &mut low_ic_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
        ValidationErrorCode::InsufficientResources,
        CampaignErrorCode::PreconditionFailed,
        "threshold join exceeding available_ic must preserve available_ic",
    );
    assert_eq!(low_ic_world.economy().stockpiles["uk"].available_ic, 149);

    // 3. Threshold-reaching spend on already-aligned or capitulated minors preserves available_ic.
    let mut ineligible_world = base_world.clone();
    assert_campaign_action_rejected_atomically(
        &mut ineligible_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("canada"),
            ic_spend: safe_i64(150),
        },
        ValidationErrorCode::RuleViolation,
        CampaignErrorCode::PreconditionFailed,
        "threshold spend on already aligned minor must preserve available_ic",
    );
    assert_eq!(
        ineligible_world.economy().stockpiles["uk"].available_ic,
        200
    );
    ineligible_world
        .capitulate_nation(&minor_nation("norway"))
        .expect("capitulate Norway");
    assert_campaign_action_rejected_atomically(
        &mut ineligible_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
        ValidationErrorCode::RuleViolation,
        CampaignErrorCode::PreconditionFailed,
        "threshold spend on capitulated minor must preserve available_ic",
    );
    assert_eq!(
        ineligible_world.economy().stockpiles["uk"].available_ic,
        200
    );

    // 4. Valid threshold-reaching neighbor succeeds, aligns Norway, and deducts exact ic_spend.
    let valid_outcome = assert_campaign_action_accepted_and_execute(
        &mut base_world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(150),
        },
        "valid threshold join deducts exact 150 IC",
    );
    assert_eq!(valid_outcome.ic_spent, 150);
    assert_eq!(base_world.economy().stockpiles["uk"].available_ic, 50);
    assert_eq!(
        base_world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        Some(slug("uk"))
    );
}

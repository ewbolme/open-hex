//! Native and `wasm32-unknown-unknown` cross-architecture determinism and fail-closed parity
//! suite verifying bit-identical multi-phase diplomacy, minor alignment/spawning, declarative
//! event execution, timeout resolution, capitulation cleanup, and victory outcomes against both
//! a pinned SHA-256 digest and an independent `sim_core` reference `WorldStateHash` (`G-1`,
//! `G-6`, `INV-1`, `INV-4`, `INV-6`).

mod common;

use std::collections::BTreeMap;

use campaign_and_events::{
    CampaignActionValidator, CampaignErrorCode, evaluate_campaign_events, evaluate_capitulations,
    evaluate_condition, evaluate_victory, execute_campaign_action,
    resolve_expired_pending_decisions,
};
use common::{
    campaign_sandbox_bundle, campaign_sandbox_world, major_nation, make_decision_event,
    minor_nation, safe_i64, sandbox_hex_id, set_power_available_ic, slug, world_with_uk_active,
};
use fog_of_war::{FowSession, ValidationErrorCode};
use scenario_schema::{EventEffect, MobilizationUnitDef};
use sim_core::{
    CampaignAction, ConditionExpr, GroundUnitLocation, GroundUnitState, HexCoord, InitialAlignment,
    PlayableSide, TurnAction, UnitId, VeterancyXp, WorldState, WorldStateHash,
};

/// Pinned canonical SHA-256 hex digest of the independent `sim_core` reference world for seed
/// `901`, verified identically on native `x86_64` and `wasm32-unknown-unknown` (`INV-1`).
const EXPECTED_FINAL_WORLD_HASH_HEX: &str =
    "3415210be4ebc11fbbb081035ebc900b7fcc81cb740f87d22fdb401f4c5abcd0";

/// Initializes the canonical 2-turn campaign playthrough starting world for `match_seed`.
fn setup_campaign_playthrough_world(match_seed: u64) -> WorldState {
    let mut bundle = campaign_sandbox_bundle();
    bundle.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(0, 4),
        }],
    );
    bundle.oob.minor_mobilization_forces.insert(
        slug("poland"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(11, 5),
        }],
    );
    let mut poland_event = make_decision_event(
        "uk",
        "opt_support_poland",
        vec![EventEffect::AdjustMorale {
            nation: major_nation("uk"),
            delta_bps: 500,
        }],
    );
    poland_event.condition = ConditionExpr::DateAtLeast {
        year: 1939,
        month: 9,
        day: 15,
    };
    poland_event.effects = vec![
        EventEffect::SpawnMinorNation {
            minor_nation: slug("poland"),
            controlling_major_power: slug("uk"),
        },
        EventEffect::TransferHexes {
            hexes: vec![HexCoord::new(11, 5)],
            new_owner: minor_nation("poland"),
        },
        EventEffect::GrantResources {
            major_power: slug("uk"),
            materials: BTreeMap::new(),
            fuel: 50,
            manpower: 500,
        },
        EventEffect::SetDecisionFlag {
            flag: "poland_risen".to_owned(),
            value: true,
        },
    ];
    bundle
        .events
        .events
        .insert(slug("ev_breakaway_poland"), poland_event);

    let mut world = world_with_uk_active(bundle, match_seed);
    set_power_available_ic(&mut world, "uk", 100);
    world
}

/// Executes the scripted multi-phase campaign sequence across diplomacy actions, declarative
/// events, decision timeout resolution, capitulation cleanup, and victory evaluation.
fn run_campaign_playthrough(match_seed: u64) -> (WorldState, Vec<WorldStateHash>) {
    let mut world = setup_campaign_playthrough_world(match_seed);
    let mut hashes = vec![world.compute_hash()];

    let influence_outcome = execute_campaign_action(
        &mut world,
        &CampaignAction::InfluenceMinor {
            minor_nation_id: slug("norway"),
            ic_spend: safe_i64(20),
        },
    )
    .expect("Turn 1 InfluenceMinor on Norway");
    assert_eq!(influence_outcome.ic_spent, 20);
    hashes.push(world.compute_hash());

    let declare_outcome = execute_campaign_action(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    )
    .expect("Turn 1 DeclareWar on Norway");
    assert_eq!(declare_outcome.ic_spent, 0);
    hashes.push(world.compute_hash());

    world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2 (1939-09-15)");
    let events_report =
        evaluate_campaign_events(&mut world).expect("Turn 2 evaluate_campaign_events");
    assert_eq!(
        events_report.triggered_events,
        vec![slug("ev_breakaway_poland")]
    );
    hashes.push(world.compute_hash());

    let timeout_report = resolve_expired_pending_decisions(&mut world, &slug("uk"))
        .expect("Turn 2 resolve_expired_pending_decisions");
    assert_eq!(
        timeout_report.resolved_decisions,
        vec![slug("ev_breakaway_poland")]
    );
    hashes.push(world.compute_hash());

    world
        .set_nation_morale_bps(&major_nation("germany"), 0)
        .expect("collapse Germany morale");
    let capitulation_report =
        evaluate_capitulations(&mut world).expect("Turn 2 evaluate_capitulations");
    assert_eq!(
        capitulation_report.capitulated_nations,
        vec![minor_nation("norway"), major_nation("germany")]
    );
    hashes.push(world.compute_hash());

    let victory_outcome = evaluate_victory(&mut world, false).expect("Turn 2 evaluate_victory");
    assert_eq!(victory_outcome.winner, Some(PlayableSide::Allies));
    hashes.push(world.compute_hash());

    world
        .verify_cinv6()
        .expect("CINV-6 must hold at end of campaign playthrough");
    (world, hashes)
}

/// Constructs a freshly mobilized full-strength minor infantry unit at `coord`.
fn mobilized_minor_infantry(
    minor_slug: &str,
    command_node_id: sim_core::CommandNodeId,
    coord: HexCoord,
) -> GroundUnitState {
    GroundUnitState {
        unit_type_id: slug("infantry_div"),
        owner_nation: minor_nation(minor_slug),
        command_node_id,
        location: GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(coord.x, coord.y),
        },
        strength_bps: sim_core::BPS_SCALE,
        veterancy: VeterancyXp::ZERO,
        entrenchment: 0,
        movement_points_remaining: 4,
        has_acted: false,
        refit_tier: 0,
    }
}

/// Applies the Turn-1 `InfluenceMinor` and `DeclareWar` oracle transitions onto `expected`.
fn apply_expected_turn1_diplomacy(expected: &mut WorldState) -> UnitId {
    set_power_available_ic(expected, "uk", 80);
    expected
        .set_minor_alignment(
            &slug("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Allies,
                bps: 3_500,
            }),
        )
        .expect("shift Norway alignment");
    let norway_node = expected
        .align_or_spawn_minor_nation(&slug("norway"), &slug("germany"), None)
        .expect("align Norway under Germany");
    let norway_unit_id = expected.allocate_unit_id().expect("allocate dyn_u_1");
    expected
        .spawn_ground_unit(
            norway_unit_id.clone(),
            mobilized_minor_infantry("norway", norway_node, HexCoord::new(0, 4)),
        )
        .expect("mobilize Norway unit");
    norway_unit_id
}

/// Applies the Turn-2 `ev_breakaway_poland` event and default-decision timeout oracle transitions.
fn apply_expected_turn2_poland_event(expected: &mut WorldState) {
    expected
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance expected world to Turn 2");
    expected
        .mark_one_shot_event_fired(&slug("ev_breakaway_poland"))
        .expect("mark one-shot fired");
    let poland_node = expected
        .align_or_spawn_minor_nation(&slug("poland"), &slug("uk"), None)
        .expect("spawn Poland under UK");
    expected
        .set_hex_supply_level(sandbox_hex_id(11, 5), 0)
        .expect("reset (11, 5) supply");
    expected
        .set_hex_owner(sandbox_hex_id(11, 5), Some(minor_nation("poland")))
        .expect("transfer (11, 5) to Poland");
    let mut uk_stockpile = expected.economy().stockpiles["uk"].clone();
    uk_stockpile.fuel += 50;
    uk_stockpile.manpower += 500;
    expected
        .set_power_economy(&slug("uk"), uk_stockpile)
        .expect("grant resources to UK");
    expected
        .set_decision_flag("poland_risen", true)
        .expect("set poland_risen flag");
    let poland_unit_id = expected.allocate_unit_id().expect("allocate dyn_u_2");
    expected
        .spawn_ground_unit(
            poland_unit_id,
            mobilized_minor_infantry("poland", poland_node, HexCoord::new(11, 5)),
        )
        .expect("mobilize Poland unit");
    expected
        .set_nation_morale_bps(&major_nation("uk"), 8_500)
        .expect("apply default decision +500 UK morale");
}

/// Applies the Germany+Norway capitulation cleanup and Allies victory oracle transitions.
fn apply_expected_germany_capitulation_and_victory(
    expected: &mut WorldState,
    norway_unit_id: &UnitId,
) {
    expected
        .set_nation_morale_bps(&major_nation("germany"), 0)
        .expect("drop Germany morale");
    expected
        .destroy_ground_unit(norway_unit_id)
        .expect("destroy Norway dyn_u_1");
    expected
        .destroy_ground_unit(&slug("germany_infantry_1"))
        .expect("destroy germany_infantry_1");
    expected
        .remove_port_ship(&slug("germany_transport_1"))
        .expect("remove germany_transport_1");
    expected
        .destroy_air_wing(&slug("germany_air_wing_1"))
        .expect("destroy germany_air_wing_1");
    expected
        .remove_field_hq(&slug("germany_hq_front"))
        .expect("remove germany_hq_front");
    let hex_count = expected.hexes().len();
    for index in 0..hex_count {
        let hex_id = sim_core::HexId(u32::try_from(index).expect("hex index"));
        let Some(owner_slot) = expected.hex_dynamic(hex_id).expect("hex").owner else {
            continue;
        };
        let owner = expected.nation_for_slot(owner_slot).expect("owner").clone();
        if owner == minor_nation("norway") || owner == major_nation("germany") {
            expected
                .set_hex_supply_level(hex_id, 0)
                .expect("reset supply to 0");
            expected
                .set_hex_owner(hex_id, Some(major_nation("uk")))
                .expect("transfer hex to UK");
        }
    }
    expected
        .capitulate_nation(&minor_nation("norway"))
        .expect("capitulate Norway");
    expected
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany");
    expected
        .set_victor(PlayableSide::Allies)
        .expect("set Allies victor");
    expected
        .verify_cinv6()
        .expect("expected reference world satisfies CINV-6");
}

/// Independently constructs the exact expected post-playthrough `WorldState` using solely
/// `sim_core` mutators as an analytical cross-architecture hash oracle.
fn build_expected_campaign_world(match_seed: u64) -> WorldState {
    let mut expected = setup_campaign_playthrough_world(match_seed);
    let norway_unit_id = apply_expected_turn1_diplomacy(&mut expected);
    apply_expected_turn2_poland_event(&mut expected);
    apply_expected_germany_capitulation_and_victory(&mut expected, &norway_unit_id);
    expected
}

/// Verifies multi-phase campaign diplomacy, events, timeouts, capitulations, and victory match
/// both the pinned cross-architecture SHA-256 hex constant and an independent `sim_core`
/// reference `WorldStateHash` bit-for-bit across native `x86_64` and `wasm32-unknown-unknown`
/// (`G-1`, `G-6`, `INV-1`, `INV-4`, `INV-6`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_multi_phase_campaign_playthrough_matches_independent_reference_hash() {
    let expected_reference = build_expected_campaign_world(901);
    let expected_hash = expected_reference.compute_hash();
    assert_eq!(
        expected_hash.to_hex(),
        EXPECTED_FINAL_WORLD_HASH_HEX,
        "independent sim_core reference digest must match pinned cross-architecture literal"
    );

    let (first_world, first_hashes) = run_campaign_playthrough(901);
    let (_, second_hashes) = run_campaign_playthrough(901);

    assert_eq!(first_world.turn_meta().turn, 2);
    assert_eq!(first_world.turn_meta().victor, Some(PlayableSide::Allies));
    assert!(first_world.diplomacy_weather().major_powers["germany"].capitulated);
    assert!(first_world.diplomacy_weather().minor_nations["poland"].spawned);
    assert_eq!(first_hashes, second_hashes);
    assert_eq!(
        first_world.compute_hash(),
        expected_hash,
        "playthrough must match independent sim_core reference WorldStateHash bit-for-bit"
    );
    assert_eq!(
        first_world.compute_hash().to_hex(),
        EXPECTED_FINAL_WORLD_HASH_HEX,
        "playthrough digest must match pinned cross-architecture SHA-256 literal"
    );
}

/// Verifies invalid condition, validator, and post-victory executor inputs fail closed without
/// panicking across native `x86_64` and `wasm32-unknown-unknown` (`G-1`, `INV-1`, `INV-2`, `INV-3`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_invalid_campaign_inputs_fail_closed_without_panicking() {
    let mut world = campaign_sandbox_world(902);

    let invalid_date_error = evaluate_condition(
        &world,
        &ConditionExpr::DateAtLeast {
            year: 1939,
            month: 2,
            day: 29,
        },
    )
    .expect_err("non-leap Feb 29 must fail with InvalidCalendar");
    assert_eq!(invalid_date_error.code, CampaignErrorCode::InvalidCalendar);

    let session = FowSession::new(world.clone());
    let validation_error = session
        .validate_action(
            &CampaignActionValidator,
            &TurnAction::Campaign {
                action: CampaignAction::DeclareWar {
                    target: major_nation("usa"),
                },
            },
        )
        .expect_err("same-side war target must fail with InvalidTarget");
    assert_eq!(validation_error.code(), ValidationErrorCode::InvalidTarget);

    world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let hash_before = world.compute_hash();
    let ended_error = execute_campaign_action(
        &mut world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    )
    .expect_err("post-victory action must fail with MatchEnded");
    assert_eq!(ended_error.code, CampaignErrorCode::MatchEnded);
    assert_eq!(world.compute_hash(), hash_before);
}

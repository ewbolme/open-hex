//! Cross-domain supply recomputation (`CampaignAction::DeclareWar`, `EventEffect::SpawnUnit`
//! across Turn-1 init, Phase B Step 8, `RespondDecision`, and Step 1 without Step 6, plus
//! Step 3 capitulation without Step 6), capitulated-power skipping, and §2.3.5 stable
//! headline-event log prioritization across all closures (`G-2`, `G-3`, `INV-2`, `INV-4`,
//! `INV-7`).

mod common;

use std::collections::BTreeMap;

use common::{
    major_nation, make_decision_event, minor_nation, pin_autumn_weather_clear, safe_i64,
    sandbox_bundle, sandbox_hex_id, slug, spawn_air_wing, with_checkpoint_override,
};
use fog_of_war::{FilteredDomainEvent, MAX_TURN_EVENT_LOG_ENTRIES, SimulationEngine};
use scenario_schema::{
    CanonicalHexOverride, DeclarativeEventDef, EventEffect, GroundUnitPlacement,
    MobilizationUnitDef,
};
use sim_core::{
    AirDirectiveKind, BPS_SCALE, CampaignAction, ConditionExpr, EconomyAction, GroundAction,
    HexCoord, HexId, NavalAirAction, PlayableSide, ScenarioBundle, TerrainType, TurnAction,
    WorldState,
};
use turn_engine::TurnEngine;

/// Builds a canonical bundle with German hex `(4, 0)` adjacent to empty UK frontier hex `(3, 0)`
/// and registers `event_id` with `event_definition`.
fn build_frontier_spawn_bundle(
    event_id: &str,
    event_definition: DeclarativeEventDef,
) -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 0),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle
        .events
        .events
        .insert(slug(event_id), event_definition);
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("frontier spawn test bundle must be canonical");
    bundle
}

/// Returns a standard `EventEffect::SpawnUnit` placing a German infantry division on `(4, 0)`.
fn germany_frontier_spawn_effect() -> EventEffect {
    EventEffect::SpawnUnit {
        unit: MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(4, 0),
        },
        owner_nation: major_nation("germany"),
        command_node_id: Some(slug("germany_theater_west")),
    }
}

/// Builds a pinned-Clear world with belligerent USA, a USA fighter wing at Washington `(0, 5)`,
/// and a Round-2 event capitulating `uk` in Phase B Step 8.
fn build_turn_2_uk_collapse_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    pin_autumn_weather_clear(&mut bundle);
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    bundle.events.events.insert(
        slug("ev_turn_2_uk_falls"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![EventEffect::AdjustMorale {
                nation: major_nation("uk"),
                delta_bps: -10_000,
            }],
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("world");
    spawn_air_wing(
        &mut world,
        "usa_fighter_wing_1",
        major_nation("usa"),
        "usa_theater_atlantic",
        HexCoord::new(0, 5),
        None,
    );
    world
}

/// Spends 10 USA IC (`30 -> 20`), marks `usa_infantry_1` acted, and assigns a Turn-1 air
/// directive on `usa_fighter_wing_1` so Phase B Step 9/10 refresh assertions are non-vacuous.
fn spend_turn_1_usa_resources_and_orders(engine: &mut TurnEngine) {
    engine.begin_stage2().expect("USA enters Stage 2");
    let _ = engine
        .apply_action(&TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(10),
            },
        })
        .expect("USA spends 10 IC");
    let _ = engine.finish_stage2().expect("USA exits Stage 2");
    let _ = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        })
        .expect("usa_infantry_1 acts on Turn 1");
    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: slug("usa_fighter_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(0, 5),
                radius_hexes: 1,
            },
        })
        .expect("usa_fighter_wing_1 sets Round-1 directive");
}

/// Builds a `65x65` world where Germany owns `> 4_100` land hexes at `0` morale to trigger
/// Step 3 `> 4_096`-hex capitulation and victory short-circuiting.
fn build_large_capitulation_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    let map_width: u16 = 65;
    let map_height: u16 = 65;
    let hex_id_at =
        |column: u16, row: u16| HexId(u32::from(row) * u32::from(map_width) + u32::from(column));

    let mut hex_overrides = BTreeMap::new();
    for (column, owner, city_name, victory_points, airfield_level) in [
        (0, major_nation("uk"), "London", 10, 1),
        (1, major_nation("usa"), "Washington", 10, 0),
        (2, minor_nation("canada"), "Ottawa", 0, 0),
        (3, minor_nation("belgium"), "Brussels", 0, 0),
        (4, minor_nation("norway"), "Oslo", 0, 0),
        (5, major_nation("germany"), "Berlin", 10, 0),
    ] {
        hex_overrides.insert(
            hex_id_at(column, 0),
            CanonicalHexOverride {
                terrain: (victory_points > 0).then_some(TerrainType::Urban),
                initial_owner: Some(owner),
                city_name: Some(city_name.to_owned()),
                victory_points,
                airfield_level,
                ..CanonicalHexOverride::default()
            },
        );
    }
    for row in 1..map_height {
        for column in 0..map_width {
            hex_overrides.insert(
                hex_id_at(column, row),
                CanonicalHexOverride {
                    initial_owner: Some(major_nation("germany")),
                    ..CanonicalHexOverride::default()
                },
            );
        }
    }

    bundle.map.width = map_width;
    bundle.map.height = map_height;
    bundle.map.sea_zones.clear();
    bundle.map.hex_overrides = hex_overrides;
    for (power_slug, column) in [("usa", 1), ("germany", 5)] {
        bundle
            .factions
            .major_powers
            .get_mut(power_slug)
            .expect(power_slug)
            .capital_hex = HexCoord::new(column, 0);
    }
    for (minor_slug, column) in [("canada", 2), ("belgium", 3), ("norway", 4)] {
        bundle
            .factions
            .minor_nations
            .get_mut(minor_slug)
            .expect(minor_slug)
            .capital_hex = HexCoord::new(column, 0);
    }
    bundle.factions.minor_nations.remove("poland");
    bundle.factions.sides.remove("neutral_poland");
    bundle.oob.ground_units.clear();
    bundle.oob.port_ships.clear();
    bundle.oob.air_wings.clear();
    bundle.oob.command_nodes.remove("uk_hq_west");
    bundle.oob.command_nodes.remove("germany_hq_front");

    let mut world = WorldState::from_scenario(bundle, match_seed).expect("large map world");
    world
        .set_nation_morale_bps(&major_nation("germany"), 0)
        .expect("drop Germany morale to 0");
    world
}

/// Builds a world with a German air wing at `(8, 4)` and `event_definition` registered under
/// `event_id` to verify §2.3.5 stable headline partitioning across closures.
fn build_mixed_headline_world(
    event_id: &str,
    event_definition: DeclarativeEventDef,
    match_seed: u64,
) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle
        .events
        .events
        .insert(slug(event_id), event_definition);
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("mixed headline world");
    spawn_air_wing(
        &mut world,
        "germany_headline_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        None,
    );
    world
}

/// Returns mixed `TransferHexes` + `SetBelligerent` effects whose raw pre-partition order is
/// `[HexCaptured, WarEntered, FacilityReconciled]`.
fn mixed_headline_effects() -> Vec<EventEffect> {
    vec![
        EventEffect::TransferHexes {
            hexes: vec![HexCoord::new(8, 4)],
            new_owner: major_nation("uk"),
        },
        EventEffect::SetBelligerent {
            nation: major_nation("usa"),
            belligerent: true,
        },
    ]
}

/// Asserts `axis_entries` placed `WarEntered` ahead of `FacilityReconciled` and both ahead of
/// `HexCaptured` after §2.3.5 stable intra-closure partitioning.
fn assert_stable_headline_order(axis_entries: &[fog_of_war::TurnEventEntry], closure_label: &str) {
    let war_entered_index = axis_entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::WarEntered { .. }))
        .unwrap_or_else(|| panic!("{closure_label}: missing WarEntered headline"));
    let facility_reconciled_index = axis_entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::FacilityReconciled { .. }))
        .unwrap_or_else(|| panic!("{closure_label}: missing FacilityReconciled headline"));
    let first_hex_captured_index = axis_entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::HexCaptured { .. }))
        .unwrap_or_else(|| panic!("{closure_label}: missing HexCaptured entry"));
    assert!(
        war_entered_index < facility_reconciled_index
            && facility_reconciled_index < first_hex_captured_index,
        "{closure_label}: expected WarEntered ({war_entered_index}) < FacilityReconciled \
         ({facility_reconciled_index}) < HexCaptured ({first_hex_captured_index})"
    );
}

/// Verifies `CampaignAction::DeclareWar` recomputes supply inside the same `apply_action` closure
/// when pre-war `usa` joins the belligerent `allies` supply group (`G-3`, `INV-4`).
#[test]
fn declare_war_action_refreshes_supply_in_same_closure() {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 0),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("usa")),
            ..CanonicalHexOverride::default()
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("declare-war supply bundle must be canonical");

    let mut engine = TurnEngine::from_scenario(bundle, 311).expect("init TurnEngine");
    let _ = engine.end_turn().expect("UK -> USA");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(4, 0))
            .expect("isolated pre-war USA hex (4, 0)")
            .supply_level,
        0,
        "pre-war USA hex disconnected from Washington must start at 0 supply"
    );

    engine.begin_stage2().expect("USA enters Stage 2");
    let _ = engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::DeclareWar {
                target: major_nation("germany"),
            },
        })
        .expect("USA DeclareWar against Germany must succeed");

    assert!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(4, 0))
            .expect("belligerent USA hex (4, 0)")
            .supply_level
            > 0,
        "DeclareWar WarEntered must recompute supply through adjacent UK territory in same closure"
    );
}

/// Verifies `EventEffect::SpawnUnit` during Turn-1 initialization refreshes supply on adjacent
/// empty frontier hex `(3, 0)` (`G-3`, `INV-4`).
#[test]
fn spawn_unit_in_turn_one_init_refreshes_adjacent_supply() {
    let bundle = build_frontier_spawn_bundle(
        "ev_turn_1_spawn",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![germany_frontier_spawn_effect()],
        },
    );
    let engine = TurnEngine::from_scenario(bundle, 307).expect("Turn-1 spawn init");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("frontier hex (3, 0)")
            .supply_level,
        0,
        "Turn-1 SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );
}

/// Verifies `EventEffect::SpawnUnit` during Phase B Step 8 round rollover refreshes supply on
/// adjacent empty frontier hex `(3, 0)` (`G-3`, `INV-4`).
#[test]
fn spawn_unit_in_phase_b_step_8_refreshes_adjacent_supply() {
    let bundle = build_frontier_spawn_bundle(
        "ev_turn_2_spawn",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![germany_frontier_spawn_effect()],
        },
    );
    let mut engine = TurnEngine::from_scenario(bundle, 307).expect("Turn-1 init");
    assert!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level
            > 0
    );
    let _ = engine.end_turn().expect("UK -> USA");
    let _ = engine.end_turn().expect("USA -> Germany");
    let _ = engine.end_turn().expect("Germany -> Turn 2 UK");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level,
        0,
        "Phase B Step 8 SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );
}

/// Verifies `EventEffect::SpawnUnit` inside `CampaignAction::RespondDecision` refreshes supply on
/// adjacent empty frontier hex `(3, 0)` in the same closure (`G-3`, `INV-4`).
#[test]
fn spawn_unit_in_respond_decision_refreshes_adjacent_supply() {
    let bundle = build_frontier_spawn_bundle(
        "ev_decision_spawn",
        make_decision_event(
            "uk",
            "opt_spawn",
            vec![("opt_spawn", vec![germany_frontier_spawn_effect()])],
            1,
        ),
    );
    let mut engine = TurnEngine::from_scenario(bundle, 307).expect("init with pending decision");
    assert!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level
            > 0
    );
    let _ = engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_decision_spawn"),
                option_id: slug("opt_spawn"),
            },
        })
        .expect("RespondDecision spawning unit must succeed");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level,
        0,
        "RespondDecision SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );
}

/// Verifies Step 1 expired pending decision with ONLY `EventEffect::SpawnUnit` (no `TransferHexes`)
/// refreshes supply before Step 4 `max_rounds == 1` tiebreak exits early without running Step 6
/// (`G-3`, `INV-4`).
#[test]
fn step_1_expired_decision_spawn_unit_refreshes_supply_without_step_6() {
    let mut bundle = build_frontier_spawn_bundle(
        "ev_germany_step_1_spawn",
        make_decision_event(
            "germany",
            "opt_spawn",
            vec![("opt_spawn", vec![germany_frontier_spawn_effect()])],
            1,
        ),
    );
    bundle.meta.calendar.max_rounds = 1;
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");

    let mut engine = TurnEngine::from_scenario(bundle, 314).expect("init Turn 1");
    let _ = engine.end_turn().expect("UK -> USA");
    let _ = engine.end_turn().expect("USA -> Germany");
    assert!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level
            > 0,
        "UK frontier hex (3, 0) must be supplied before Germany Step 1 SpawnUnit"
    );

    let final_turn_end = engine
        .end_turn()
        .expect("Germany end_turn runs Step 1 SpawnUnit then exits on Step 4 max_rounds == 1");
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(engine.turn(), 1);
    assert_eq!(final_turn_end.next_turn, 1);
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level,
        0,
        "Step 1 SpawnUnit supply refresh must drop (3, 0) to 0 without running Step 6"
    );
}

/// Verifies Step 3 `evaluate_capitulations` refreshes supply independently of Step 6 when a
/// non-fatal minor capitulation coincides with a Step 4 `max_rounds == 1` tiebreak victory
/// (`G-3`, `INV-4`).
#[test]
fn step_3_capitulation_refreshes_supply_without_step_6() {
    let mut bundle = sandbox_bundle();
    bundle.meta.calendar.max_rounds = 1;
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(7, 0),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(minor_nation("canada")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.oob.ground_units.insert(
        slug("canada_frontier_unit"),
        GroundUnitPlacement {
            unit_type_id: slug("infantry_div"),
            owner_nation: minor_nation("canada"),
            command_node_id: slug("uk_theater_west"),
            hex: HexCoord::new(7, 0),
            strength_bps: BPS_SCALE,
            experience_bps: 0,
        },
    );
    bundle.events.events.insert(
        slug("ev_germany_morale_shock"),
        make_decision_event(
            "germany",
            "opt_shock",
            vec![(
                "opt_shock",
                vec![EventEffect::AdjustMorale {
                    nation: minor_nation("canada"),
                    delta_bps: -10_000,
                }],
            )],
            1,
        ),
    );
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");

    let mut engine = TurnEngine::from_scenario(bundle, 315).expect("init Turn 1");
    let _ = engine.end_turn().expect("UK -> USA");
    let _ = engine.end_turn().expect("USA -> Germany");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(8, 0))
            .expect("German frontier hex (8, 0)")
            .supply_level,
        0,
        "Canadian ZOC from (7, 0) must block German (8, 0) supply before Step 3 capitulation"
    );

    let final_turn_end = engine
        .end_turn()
        .expect("Germany end_turn capitulates Canada in Step 3 then exits on Step 4 tiebreak");
    assert_eq!(engine.turn(), 1);
    assert_eq!(final_turn_end.next_turn, 1);
    assert!(engine.victor().is_some());
    let post_world = engine.world().expect("world");
    assert!(post_world.diplomacy_weather().minor_nations["canada"].capitulated);
    assert!(
        post_world
            .hex_dynamic(sandbox_hex_id(8, 0))
            .expect("German frontier hex (8, 0)")
            .supply_level
            > 0,
        "Step 3 capitulation must recompute supply on (8, 0) without running Step 6"
    );
}

/// Verifies Turn-1 capitulation of the opening power (`uk`) skips cleanly to the next surviving
/// `Allies` power (`usa`) and runs opening economy activation for `usa` (`G-2`, `INV-7`).
#[test]
fn turn_one_capitulation_skips_opening_power_and_activates_next_survivor() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_1_uk_falls"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::AdjustMorale {
                nation: major_nation("uk"),
                delta_bps: -10_000,
            }],
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");
    let engine =
        TurnEngine::from_scenario(bundle, 308).expect("Turn-1 UK capitulation skips to USA");
    assert_eq!(engine.active_power(), &slug("usa"));
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["usa"].available_ic,
        30,
        "opening economy turn must run for surviving USA after skipping capitulated UK"
    );
}

/// Verifies Phase B Step 9 skips a power (`uk`) capitulated in Round 2 Step 8, refreshes the
/// next survivor's (`usa`) unit readiness and expires its Round-1 air directive, and runs Step 10
/// economy activation (`usa.available_ic`: `20 -> 30`) (`G-2`, `INV-7`).
#[test]
fn phase_b_step_9_skips_capitulated_power_and_refreshes_next_survivor() {
    let mut engine = TurnEngine::new(build_turn_2_uk_collapse_world(308)).expect("init Turn 1");
    let _ = engine.end_turn().expect("UK -> USA");
    spend_turn_1_usa_resources_and_orders(&mut engine);
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["usa"].available_ic,
        20
    );

    let _ = engine.end_turn().expect("USA -> Germany");
    let rollover = engine
        .end_turn()
        .expect("Turn 2 Step 8 UK capitulation must skip to USA in Step 9");

    assert_eq!(rollover.next_turn, 2);
    assert_eq!(rollover.next_active_power, slug("usa"));
    assert_eq!(engine.active_power(), &slug("usa"));
    let post_world = engine.world().expect("world");
    assert_eq!(
        post_world.economy().stockpiles["usa"].available_ic,
        30,
        "Step 10 must refresh USA available_ic from 20 to 30"
    );
    assert!(
        !post_world.entities().ground_units["usa_infantry_1"].has_acted,
        "Step 9 must refresh USA unit readiness"
    );
    assert!(
        post_world.entities().air_wings["usa_fighter_wing_1"]
            .directive
            .is_none(),
        "Step 9 must expire USA's Turn-1 air directive"
    );
}

/// Verifies a `> 4_096`-hex capitulation (with Step 3 early-victory short-circuit) stably
/// partitions `NationCapitulated` ahead of `VictoryTriggered`, both ahead of bulk `HexCaptured`
/// entries so headlines survive `SideLogBuffer` truncation (`G-3`, `INV-2`).
#[test]
fn large_capitulation_preserves_headline_events_ahead_of_bulk_hex_captures() {
    let mut engine = TurnEngine::from_world_unmodified(build_large_capitulation_world(309));
    let end_turn_result = engine
        .end_turn()
        .expect("Step 3 > 4096-hex capitulation + victory short-circuit must succeed");

    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(
        end_turn_result.turn_event_log.entries.len(),
        MAX_TURN_EVENT_LOG_ENTRIES
    );
    assert!(end_turn_result.turn_event_log.truncated_count > 0);

    let capitulated_index = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::NationCapitulated { .. }))
        .expect("NationCapitulated headline must survive truncation");
    let victory_index = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::VictoryTriggered { .. }))
        .expect("VictoryTriggered headline must survive truncation");
    let first_hex_captured_index = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::HexCaptured { .. }))
        .expect("bulk HexCaptured entries must appear after headlines");
    assert!(
        capitulated_index < victory_index && victory_index < first_hex_captured_index,
        "stable partition must preserve NationCapitulated < VictoryTriggered < HexCaptured"
    );
}

/// Verifies §2.3.5 stable headline-ahead-of-`HexCaptured` partitioning executes across
/// `TurnEngine::new`, `apply_action` (`RespondDecision`), and `end_turn` Phase B (`G-3`,
/// `INV-2`).
#[test]
fn headline_events_partition_stably_ahead_of_hex_captured_across_all_closures() {
    let init_world = build_mixed_headline_world(
        "ev_init_order",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: mixed_headline_effects(),
        },
        313,
    );
    let init_engine = TurnEngine::new(init_world).expect("TurnEngine::new");
    assert_stable_headline_order(
        &init_engine
            .turn_event_log(&slug("axis"))
            .expect("axis log")
            .entries,
        "TurnEngine::new",
    );

    let action_world = build_mixed_headline_world(
        "ev_action_order",
        make_decision_event(
            "uk",
            "opt_apply",
            vec![("opt_apply", mixed_headline_effects())],
            1,
        ),
        313,
    );
    let mut action_engine = TurnEngine::new(action_world).expect("init action engine");
    let _ = action_engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_action_order"),
                option_id: slug("opt_apply"),
            },
        })
        .expect("RespondDecision");
    assert_stable_headline_order(
        &action_engine
            .turn_event_log(&slug("axis"))
            .expect("axis log")
            .entries,
        "apply_action(RespondDecision)",
    );

    let phase_b_world = build_mixed_headline_world(
        "ev_phase_b_order",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: mixed_headline_effects(),
        },
        313,
    );
    let phase_b_world = with_checkpoint_override(&phase_b_world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });
    let mut phase_b_engine = TurnEngine::from_world_unmodified(phase_b_world);
    let _ = phase_b_engine
        .end_turn()
        .expect("Germany Turn 1 -> Turn 2 Phase B");
    assert_stable_headline_order(
        &phase_b_engine
            .turn_event_log(&slug("axis"))
            .expect("axis Turn 2 log")
            .entries,
        "end_turn Phase B",
    );
}

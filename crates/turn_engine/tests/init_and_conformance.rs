//! `TurnEngine` initialization preconditions, `fog_of_war::testkit` 4-domain conformance,
//! negative 4-domain action validation, checkpoint wrapping, observer gating, sub-viewport
//! `render_slice` revision tracking, `victory_points()` gating, post-victory rejection,
//! `action_seq` overflow boundaries, and non-reflecting static error checks (`G-1`, `G-7`,
//! `INV-2`, `INV-3`, `INV-5`, `INV-7`).

mod common;

use std::collections::BTreeMap;

use common::{
    SANDBOX_WIDTH, major_nation, safe_i64, sandbox_bundle, sandbox_hex_id, sandbox_viewport,
    sandbox_world, slug, with_checkpoint_override,
};
use fog_of_war::testkit::{
    ConformanceFixture, EngineCapabilities, run_simulation_engine_conformance_suite,
};
use fog_of_war::{ApplyActionError, FowErrorCode, SimulationEngine, ValidationErrorCode};
use sim_core::{
    CampaignAction, CommandableEntityRef, EconomyAction, GroundAction, HexCoord, HexId, HexRect,
    NavalAirAction, PlayableSide, SideDef, SideId, StaticScenario, TurnAction, WeatherState,
    WorldState,
};
use turn_engine::{ReplayStep, TurnEngine, TurnEngineErrorCode, replay_steps};

/// Builds a full 4-domain [`ConformanceFixture`] (`supports_economy/campaign/naval_air = true`).
fn build_conformance_fixture(match_seed: u64) -> ConformanceFixture {
    ConformanceFixture {
        initial_world: sandbox_world(match_seed),
        capabilities: EngineCapabilities {
            supports_economy: true,
            supports_campaign: true,
            supports_naval_air: true,
        },
        stage2_reassign_action: TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        },
        stage2_economy_action: Some(TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(10),
            },
        }),
        stage2_campaign_action: Some(TurnAction::Campaign {
            action: CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(10),
            },
        }),
        live_move_action: TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        },
        live_naval_air_action: Some(TurnAction::NavalAir {
            action: NavalAirAction::AssembleTaskForce {
                port_hex: HexCoord::new(5, 5),
                ship_ids: vec![slug("uk_destroyer_1")],
                sea_hex: HexCoord::new(6, 5),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        }),
        viewport: sandbox_viewport(),
    }
}

/// Expands [`sandbox_bundle`] onto a `32x16` two-chunk map while keeping all unit placements in
/// chunk `(0, 0)` so sub-viewport queries exclude chunk `(1, 0)`.
fn build_two_chunk_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    let expanded_width: u16 = 32;
    let expanded_height: u16 = 16;
    let remapped_overrides = bundle
        .map
        .hex_overrides
        .into_iter()
        .map(|(old_hex_id, hex_override)| {
            let column = old_hex_id.0 % u32::from(SANDBOX_WIDTH);
            let row = old_hex_id.0 / u32::from(SANDBOX_WIDTH);
            let new_hex_id = HexId(row * u32::from(expanded_width) + column);
            (new_hex_id, hex_override)
        })
        .collect();
    bundle.map.width = expanded_width;
    bundle.map.height = expanded_height;
    bundle.map.hex_overrides = remapped_overrides;
    WorldState::from_scenario(bundle, match_seed).expect("expanded two-chunk world")
}

/// Builds a canonical world whose playable side identifiers use distinct non-dictionary slugs
/// (`coalition_blue_side`, `axis_custom_side`) to verify dynamic `SideId` non-reflection.
fn build_custom_side_slug_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    let allies_slug: SideId = slug("coalition_blue_side");
    let axis_slug: SideId = slug("axis_custom_side");
    let mut renamed_sides = BTreeMap::new();
    for (side_id, side_definition) in bundle.factions.sides {
        match side_definition {
            SideDef::Playable {
                side: PlayableSide::Allies,
            } => {
                renamed_sides.insert(allies_slug.clone(), side_definition);
            }
            SideDef::Playable {
                side: PlayableSide::Axis,
            } => {
                renamed_sides.insert(axis_slug.clone(), side_definition);
            }
            SideDef::Neutral => {
                renamed_sides.insert(side_id, side_definition);
            }
        }
    }
    bundle.factions.sides = renamed_sides;
    for power in bundle.factions.major_powers.values_mut() {
        if power.side_id.as_str() == "allies" {
            power.side_id = allies_slug.clone();
        } else if power.side_id.as_str() == "axis" {
            power.side_id = axis_slug.clone();
        }
    }
    for minor in bundle.factions.minor_nations.values_mut() {
        if minor.side_id.as_str() == "allies" {
            minor.side_id = allies_slug.clone();
        } else if minor.side_id.as_str() == "axis" {
            minor.side_id = axis_slug.clone();
        }
    }
    WorldState::from_scenario(bundle, match_seed).expect("custom side slug world")
}

/// Verifies `TurnEngine` passes the shared `fog_of_war::testkit` conformance suite with all four
/// simulation domains mounted (`G-1`, `INV-2`, `INV-3`, `INV-5`).
#[test]
fn turn_engine_passes_four_domain_fog_of_war_conformance_suite() {
    let fixture = build_conformance_fixture(101);
    run_simulation_engine_conformance_suite(
        |current_fixture| {
            TurnEngine::new(current_fixture.initial_world.clone())
                .expect("TurnEngine::new must succeed for canonical conformance fixture")
        },
        &fixture,
    )
    .expect("TurnEngine must pass fog_of_war 4-domain SimulationEngine conformance suite");
}

/// Verifies `from_scenario`, `from_static_scenario`, and `new` produce bit-identical Turn-1 state
/// hashes with initial land supply and opening power Military IC populated (`G-1`, `G-2`).
#[test]
fn turn_engine_constructors_initialize_turn_one_identically() {
    let bundle = sandbox_bundle();
    let static_scenario =
        StaticScenario::from_bundle(bundle.clone()).expect("canonical static scenario");

    let from_bundle =
        TurnEngine::from_scenario(bundle, 102).expect("from_scenario must initialize Turn 1");
    let from_static = TurnEngine::from_static_scenario(static_scenario, 102)
        .expect("from_static_scenario must initialize Turn 1");
    let from_new = TurnEngine::new(sandbox_world(102)).expect("new must initialize Turn 1");

    assert_eq!(from_bundle.state_hash(), from_static.state_hash());
    assert_eq!(from_bundle.state_hash(), from_new.state_hash());
    assert!(!from_bundle.is_poisoned());

    let world = from_bundle.world().expect("unpoisoned world borrow");
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("uk capital")
            .supply_level,
        100
    );
    assert_eq!(world.economy().stockpiles["uk"].available_ic, 30);
}

/// Verifies `TurnEngine::new` checks `MatchEnded` ahead of `PreconditionFailed` and rejects
/// non-fresh Turn-1 initial worlds (`G-1`, `G-7`, `INV-3`).
#[test]
fn turn_engine_new_rejects_invalid_turn_one_preconditions() {
    let base_world = sandbox_world(103);

    let cases = [
        (
            "victor_declared_takes_precedence_over_turn_check",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.turn = 3;
                dynamic.turn_meta.victor = Some(PlayableSide::Allies);
            }),
            TurnEngineErrorCode::MatchEnded,
        ),
        (
            "turn_not_one_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.turn = 2;
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
        (
            "action_seq_nonzero_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.action_seq = 1;
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
        (
            "non_allies_active_side_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.active_side = PlayableSide::Axis;
                dynamic.turn_meta.active_power = slug("germany");
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
        (
            "non_first_active_allies_power_rejected",
            with_checkpoint_override(&base_world, |dynamic| {
                dynamic.turn_meta.active_power = slug("usa");
            }),
            TurnEngineErrorCode::PreconditionFailed,
        ),
    ];

    for (case_label, invalid_world, expected_code) in cases {
        let error = TurnEngine::new(invalid_world).expect_err(case_label);
        assert_eq!(error.code, expected_code, "{case_label}");
    }
}

/// Verifies `TurnEngine::from_scenario` rejects `calendar.max_rounds == 0` with `SimCoreError`
/// (`G-1`, `G-7`).
#[test]
fn from_scenario_rejects_zero_max_rounds_with_sim_core_error() {
    let mut zero_rounds_bundle = sandbox_bundle();
    zero_rounds_bundle.meta.calendar.max_rounds = 0;
    let zero_rounds_error = TurnEngine::from_scenario(zero_rounds_bundle, 104)
        .expect_err("max_rounds == 0 must be rejected");
    assert_eq!(zero_rounds_error.code, TurnEngineErrorCode::SimCoreError);
}

/// Verifies `TurnEngine::new` accepts the second `Allies` power when the lexicographically first
/// `Allies` power is already capitulated (`G-1`, `G-7`).
#[test]
fn turn_engine_new_accepts_second_allies_power_when_first_is_capitulated() {
    let uk_capitulated_world = with_checkpoint_override(&sandbox_world(104), |dynamic| {
        dynamic
            .diplomacy_weather
            .major_powers
            .get_mut("uk")
            .expect("uk major power")
            .capitulated = true;
        dynamic.turn_meta.active_power = slug("usa");
    });
    let engine = TurnEngine::new(uk_capitulated_world)
        .expect("usa is the smallest non-capitulated Allies power when uk is capitulated");
    assert_eq!(engine.active_power(), &slug("usa"));
}

/// Verifies all four mounted domain validators reject semantically invalid actions in their legal
/// turn stages with zero state mutation and `!is_poisoned()` (`G-1`, `INV-3`).
#[test]
fn validate_and_apply_reject_invalid_actions_across_all_four_domains() {
    let invalid_cases = [
        (
            "economy_invest_exceeding_available_ic",
            true,
            TurnAction::Economy {
                action: EconomyAction::InvestResearch {
                    tech_track_id: slug("armor"),
                    ic_spend: safe_i64(50),
                },
            },
        ),
        (
            "campaign_declare_war_on_same_side_ally",
            true,
            TurnAction::Campaign {
                action: CampaignAction::DeclareWar {
                    target: major_nation("usa"),
                },
            },
        ),
        (
            "ground_move_unit_with_empty_path",
            false,
            TurnAction::Ground {
                action: GroundAction::MoveUnit {
                    unit_id: slug("uk_infantry_1"),
                    path: Vec::new(),
                },
            },
        ),
        (
            "naval_air_move_unknown_task_force",
            false,
            TurnAction::NavalAir {
                action: NavalAirAction::MoveTaskForce {
                    task_force_id: slug("nonexistent_task_force"),
                    path: vec![HexCoord::new(6, 5)],
                },
            },
        ),
    ];

    for (case_label, requires_stage2, invalid_action) in invalid_cases {
        let mut engine = TurnEngine::new(sandbox_world(110)).expect("init engine");
        if requires_stage2 {
            engine.begin_stage2().expect("enter Stage 2");
        }
        let hash_before = engine.state_hash();

        assert!(
            engine.validate_action(&invalid_action).is_err(),
            "{case_label}: validate_action must reject invalid domain action"
        );
        let apply_error = engine.apply_action(&invalid_action).expect_err(case_label);
        assert!(
            matches!(apply_error, ApplyActionError::Validation(_)),
            "{case_label}: apply_action must fail at validator boundary, got {apply_error:?}"
        );
        assert_eq!(engine.state_hash(), hash_before, "{case_label}");
        assert!(!engine.is_poisoned(), "{case_label}");
    }
}

/// Verifies `TurnEngine::from_world_unmodified` wraps an arbitrary mid-round checkpoint with zero
/// mutation and empty per-side event and combat report logs (`G-1`, `INV-2`).
#[test]
fn from_world_unmodified_preserves_checkpoint_state_and_empty_logs() {
    let mut checkpoint_world = sandbox_world(105);
    checkpoint_world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 42)
        .expect("set sentinel supply");
    checkpoint_world
        .set_weather_zone_state(&slug("temperate"), WeatherState::MudRain)
        .expect("set sentinel weather");
    let checkpoint_world = with_checkpoint_override(&checkpoint_world, |dynamic| {
        dynamic.turn_meta.turn = 2;
        dynamic.turn_meta.action_seq = 7;
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });
    let checkpoint_hash = checkpoint_world.compute_hash();

    let engine = TurnEngine::from_world_unmodified(checkpoint_world);
    assert!(!engine.is_poisoned());
    assert_eq!(engine.state_hash(), checkpoint_hash);
    assert_eq!(engine.turn(), 2);
    assert_eq!(engine.active_power(), &slug("germany"));
    assert_eq!(
        engine
            .world()
            .expect("unpoisoned world")
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("uk capital")
            .supply_level,
        42
    );
    assert!(
        engine
            .turn_event_log(&slug("allies"))
            .expect("allies event log")
            .entries
            .is_empty()
    );
    assert!(
        engine
            .combat_reports(&slug("axis"))
            .expect("axis combat reports")
            .reports
            .is_empty()
    );
}

/// Verifies `observer_view` and `observer_render_slice` fail with `ObserverNotAllowed` pre-victory
/// and unlock once `victor().is_some()` (`INV-2`, `INV-5`).
#[test]
fn observer_views_gate_pre_victory_and_unlock_after_victory() {
    let viewport = sandbox_viewport();
    let pre_victory_engine = TurnEngine::new(sandbox_world(106)).expect("init pre-victory engine");

    assert_eq!(
        pre_victory_engine
            .observer_view()
            .expect_err("observer_view must fail pre-victory")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        pre_victory_engine
            .observer_render_slice(viewport)
            .expect_err("observer_render_slice must fail pre-victory")
            .code,
        FowErrorCode::ObserverNotAllowed
    );

    let mut victorious_world = sandbox_world(106);
    victorious_world
        .set_victor(PlayableSide::Allies)
        .expect("declare Allies victor");
    let post_victory_engine = TurnEngine::from_world_unmodified(victorious_world);

    let observer_view = post_victory_engine
        .observer_view()
        .expect("observer_view unlocks after victory");
    assert_eq!(observer_view.victor, Some(PlayableSide::Allies));
    let observer_slice = post_victory_engine
        .observer_render_slice(viewport)
        .expect("observer_render_slice unlocks after victory");
    assert!(!observer_slice.chunks().is_empty());
}

/// Verifies `render_slice` forwards sub-viewport chunk bounds without full-map leakage and bumps
/// `state_revision` plus dirty chunk revision stamps after a live move (`INV-5`).
#[test]
fn render_slice_forwards_sub_viewport_bounds_and_increments_dirty_chunk_revision() {
    let mut engine = TurnEngine::new(build_two_chunk_world(111)).expect("init two-chunk engine");
    let allies_side = slug("allies");
    let sub_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 5,
        max_y: 5,
    };

    let slice_before = engine
        .render_slice(&allies_side, sub_viewport)
        .expect("initial sub-viewport render_slice");
    assert_eq!(
        slice_before.chunks().len(),
        1,
        "sub-viewport must exclude out-of-viewport chunk (1, 0)"
    );
    assert_eq!(slice_before.chunks()[0].chunk_x, 0);
    assert_eq!(slice_before.chunks()[0].chunk_y, 0);

    let _ = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        })
        .expect("move uk_infantry_1 inside chunk (0, 0)");

    let slice_after = engine
        .render_slice(&allies_side, sub_viewport)
        .expect("post-move sub-viewport render_slice");
    assert_eq!(slice_after.chunks().len(), 1);
    assert!(
        slice_after.state_revision() > slice_before.state_revision(),
        "live mutation must increment side state_revision"
    );
    assert!(
        slice_after.chunks()[0].chunk_revision > slice_before.chunks()[0].chunk_revision,
        "mutated chunk (0, 0) must increment its chunk_revision stamp"
    );
}

/// Verifies post-victory calls reject with `MatchEnded` (`FowErrorCode::MatchEnded` on
/// `begin_stage2`/`end_turn`, `ValidationErrorCode::MatchEnded` on `validate_action`/
/// `apply_action`), zero state mutation, `!is_poisoned()`, and preserved read access to
/// `observer_view()` and `victory_points()` (`G-7`, `INV-3`).
#[test]
fn post_victory_mutations_reject_with_match_ended_without_poisoning() {
    let mut victorious_world = sandbox_world(112);
    victorious_world
        .set_victor(PlayableSide::Allies)
        .expect("declare Allies victor");
    let mut engine = TurnEngine::from_world_unmodified(victorious_world);
    let hash_before = engine.state_hash();
    let entrench_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };

    assert_eq!(
        engine
            .begin_stage2()
            .expect_err("post-victory begin_stage2 must fail")
            .code,
        FowErrorCode::MatchEnded
    );
    assert_eq!(
        engine
            .validate_action(&entrench_action)
            .expect_err("post-victory validate_action must fail")
            .code(),
        ValidationErrorCode::MatchEnded
    );
    let apply_error = engine
        .apply_action(&entrench_action)
        .expect_err("post-victory apply_action must fail");
    assert!(matches!(
        apply_error,
        ApplyActionError::Validation(ref validation_error)
            if validation_error.code() == ValidationErrorCode::MatchEnded
    ));
    assert_eq!(
        engine
            .end_turn()
            .expect_err("post-victory end_turn must fail")
            .code,
        FowErrorCode::MatchEnded
    );

    assert_eq!(engine.state_hash(), hash_before);
    assert!(!engine.is_poisoned());
    assert_eq!(
        engine
            .observer_view()
            .expect("observer_view stays open")
            .victor,
        Some(PlayableSide::Allies)
    );
    assert_eq!(
        engine
            .victory_points()
            .expect("victory_points stays readable"),
        (25, 12)
    );
}

/// Verifies `victory_points()` reports `(allies_vp, axis_vp)` in `TurnStart`, `LiveExecution`,
/// and post-victory while rejecting `Stage2Strategic` with `Fow(StageViolation)` (`G-1`, `INV-3`).
#[test]
fn victory_points_enforces_stage2_gate_and_reports_scores_mid_and_post_campaign() {
    let mut engine = TurnEngine::new(sandbox_world(107)).expect("init engine");

    // Allies: UK London (10) + USA Washington (10) + Canada Ottawa (2) + Belgium Brussels (3) = 25.
    // Axis: Germany Berlin (12).
    assert_eq!(
        engine.victory_points().expect("TurnStart victory_points"),
        (25, 12)
    );

    engine.begin_stage2().expect("enter Stage 2");
    let stage2_error = engine
        .victory_points()
        .expect_err("Stage2Strategic victory_points must fail closed");
    assert_eq!(
        stage2_error.code,
        TurnEngineErrorCode::Fow(FowErrorCode::StageViolation)
    );

    engine.finish_stage2().expect("exit Stage 2");
    assert_eq!(
        engine
            .victory_points()
            .expect("LiveExecution victory_points"),
        (25, 12)
    );

    let mut victorious_world = engine.world().expect("unpoisoned world").clone();
    victorious_world
        .set_victor(PlayableSide::Allies)
        .expect("set victor");
    let post_victory_engine = TurnEngine::from_world_unmodified(victorious_world);
    assert_eq!(
        post_victory_engine
            .victory_points()
            .expect("post-victory victory_points"),
        (25, 12)
    );
}

/// Verifies `apply_action` succeeds at `action_seq == u64::MAX - 1` (advancing to `u64::MAX`)
/// and rejects the next action at `u64::MAX` with `FowErrorCode::IntegerOverflow`, zero mutation,
/// and `!is_poisoned()` (`G-7`, `INV-3`).
#[test]
fn action_seq_boundary_commits_at_max_minus_one_and_rejects_at_u64_max() {
    let boundary_world = with_checkpoint_override(&sandbox_world(108), |dynamic| {
        dynamic.turn_meta.action_seq = u64::MAX - 1;
    });
    let mut engine = TurnEngine::from_world_unmodified(boundary_world);

    let _ = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        })
        .expect("action_seq == u64::MAX - 1 must commit and advance to u64::MAX");
    assert_eq!(
        engine.world().expect("world").turn_meta().action_seq,
        u64::MAX
    );

    let hash_at_max = engine.state_hash();
    let error = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_armor_1"),
                path: vec![HexCoord::new(3, 2)],
            },
        })
        .expect_err("action_seq == u64::MAX must fail");
    assert!(matches!(
        error,
        ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::IntegerOverflow
    ));
    assert_eq!(engine.state_hash(), hash_at_max);
    assert!(!engine.is_poisoned());
}

/// Verifies `TurnEngineError`, `ReplayError`, and `FowError` diagnostic templates never reflect
/// power slugs, unit identifiers, city names, or dynamic `SideId` strings (`CINV-3`, `G-7`,
/// `INV-7`).
#[test]
fn engine_and_replay_errors_never_reflect_entity_or_side_strings() {
    let forbidden_tokens = [
        "uk_infantry_1",
        "germany",
        "usa",
        "london",
        "coalition_blue_side",
        "axis_custom_side",
    ];
    let custom_world = build_custom_side_slug_world(109);

    let bad_turn_world = with_checkpoint_override(&custom_world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });
    let init_error = TurnEngine::new(bad_turn_world).expect_err("must reject Axis Turn-1 init");
    let init_text = init_error.to_string().to_ascii_lowercase();

    let mut engine = TurnEngine::new(custom_world).expect("init engine");
    let replay_error = replay_steps(
        &mut engine,
        &[ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(11, 0),
            },
        })],
    )
    .expect_err("out-of-range attack must fail replay");
    let replay_text = replay_error.to_string().to_ascii_lowercase();

    let observer_error = engine
        .observer_view()
        .expect_err("observer_view must fail pre-victory");
    let observer_text = observer_error.to_string().to_ascii_lowercase();

    for token in forbidden_tokens {
        assert!(!init_text.contains(token), "init_error reflected {token}");
        assert!(
            !replay_text.contains(token),
            "replay_error reflected {token}"
        );
        assert!(
            !observer_text.contains(token),
            "observer_error reflected {token}"
        );
    }
}

/// Verifies `TurnEngine::from_scenario` maps `SimErrorCode::IntegerOverflow` from a Turn-0
/// `dyn_u_<u64::MAX>` unit identifier to `TurnEngineErrorCode::IntegerOverflow` (`G-1`, `G-7`).
#[test]
fn from_scenario_maps_sim_integer_overflow_to_turn_engine_integer_overflow() {
    let mut overflow_bundle = sandbox_bundle();
    let unit_placement = overflow_bundle
        .oob
        .ground_units
        .remove("uk_infantry_1")
        .expect("uk_infantry_1 placement");
    overflow_bundle
        .oob
        .ground_units
        .insert(slug("dyn_u_18446744073709551615"), unit_placement);

    let overflow_error = TurnEngine::from_scenario(overflow_bundle, 113)
        .expect_err("Turn-0 dyn_u_<u64::MAX> must fail with IntegerOverflow");
    assert_eq!(overflow_error.code, TurnEngineErrorCode::IntegerOverflow);
}

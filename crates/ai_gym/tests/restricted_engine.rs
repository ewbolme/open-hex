//! The restricted engine that a seat hands to its AI (design §2.2.1; G-2, INV-4): the AI reads
//! only the view of the side it plays and cannot end the turn.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{RestrictedEngine, SeatFaultKind};
use common::orders::entrench;
use common::scenario::{MATCH_SEED, UK, berlin_falls_bundle, slug, small_war, theater};
use fog_of_war::SimulationEngine;
use sim_core::{HexRect, SideId};
use standard_ai::{TurnOptions, play_power_turn};
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

/// The corner of the map.
const VIEWPORT: HexRect = HexRect {
    min_x: 0,
    min_y: 0,
    max_x: 3,
    max_y: 3,
};

/// One query of the engine interface about the side `SideId`, which reports whether it succeeded.
type SideQuery = fn(&dyn SimulationEngine, &SideId) -> bool;

/// One query of the engine interface that reads both sides, which reports whether it succeeded.
type ObserverQuery = fn(&dyn SimulationEngine) -> bool;

/// Every query of the engine interface that names a side.
const SIDE_QUERIES: [(&str, SideQuery); 5] = [
    ("fow_view", |engine, side| engine.fow_view(side).is_ok()),
    ("theater_fow_slice", |engine, side| {
        engine
            .theater_fow_slice(side, &slug(UK), &slug(&theater(UK)), None)
            .is_ok()
    }),
    ("render_slice", |engine, side| {
        engine.render_slice(side, VIEWPORT).is_ok()
    }),
    ("turn_event_log", |engine, side| {
        engine.turn_event_log(side).is_ok()
    }),
    ("combat_reports", |engine, side| {
        engine.combat_reports(side).is_ok()
    }),
];

/// Starts the small war, in which Britain is to move.
fn small_war_engine() -> TurnEngine {
    TurnEngine::from_scenario(small_war(), MATCH_SEED).expect("fixture: the game starts")
}

/// Every query about the active side is answered and is no fault.
#[test]
fn queries_about_the_active_side_are_forwarded() {
    for (query_name, query) in SIDE_QUERIES {
        let mut engine = small_war_engine();
        let restricted = RestrictedEngine::new(&mut engine);
        assert!(query(&restricted, &slug("allies")), "{query_name}");
        assert_eq!(restricted.refusal(), None, "{query_name}");
    }
}

/// Every query about the other side is refused and remembered as a forbidden query.
#[test]
fn queries_about_the_other_side_are_refused_and_remembered() {
    for (query_name, query) in SIDE_QUERIES {
        let mut engine = small_war_engine();
        let restricted = RestrictedEngine::new(&mut engine);
        assert!(!query(&restricted, &slug("axis")), "{query_name}");
        assert_eq!(
            restricted.refusal(),
            Some(SeatFaultKind::ForbiddenQuery),
            "{query_name}"
        );
    }
}

/// The observer views are refused even after a victory, when the engine itself would give them.
#[test]
fn observer_views_are_refused_after_a_victory() {
    let queries: [(&str, ObserverQuery); 2] = [
        ("observer_view", |engine| engine.observer_view().is_ok()),
        ("observer_render_slice", |engine| {
            engine.observer_render_slice(VIEWPORT).is_ok()
        }),
    ];
    for (query_name, query) in queries {
        let mut engine = won_engine();
        assert!(query(&engine), "fixture: {query_name} is open to all");
        let restricted = RestrictedEngine::new(&mut engine);
        assert!(!query(&restricted), "{query_name}");
        assert_eq!(
            restricted.refusal(),
            Some(SeatFaultKind::ForbiddenQuery),
            "{query_name}"
        );
    }
}

/// Plays the war that Britain wins when its first turn ends.
fn won_engine() -> TurnEngine {
    let mut engine = TurnEngine::from_scenario(berlin_falls_bundle(), MATCH_SEED)
        .expect("fixture: the game starts");
    let march = common::orders::march("uk_spearhead", &[common::scenario::BERLIN]);
    replay_steps(&mut engine, &[march, ReplayStep::EndTurn]).expect("fixture: Berlin falls");
    assert!(engine.victor().is_some(), "fixture: the game is won");
    engine
}

/// The end of the turn is refused, leaves the engine as it was and is remembered as foreign.
#[test]
fn end_turn_is_refused_without_effect() {
    let mut engine = small_war_engine();
    let hash_before = engine.state_hash();
    let mut restricted = RestrictedEngine::new(&mut engine);
    assert!(restricted.end_turn().is_err());
    assert_eq!(restricted.refusal(), Some(SeatFaultKind::ForeignStep));
    assert_eq!(engine.state_hash(), hash_before);
}

/// A refused query counts before a refused end of the turn, whichever came first.
#[test]
fn refused_query_counts_before_refused_end_turn() {
    let mut engine = small_war_engine();
    let mut restricted = RestrictedEngine::new(&mut engine);
    let _ = restricted.end_turn();
    let _ = restricted.fow_view(&slug("axis"));
    assert_eq!(restricted.refusal(), Some(SeatFaultKind::ForbiddenQuery));
}

/// A step through the restricted engine changes the engine behind it.
#[test]
fn actions_reach_the_engine() {
    let mut engine = small_war_engine();
    let mut direct_engine = small_war_engine();
    let steps = [
        ReplayStep::BeginStage2,
        ReplayStep::FinishStage2,
        entrench("uk_rear"),
    ];
    let mut restricted = RestrictedEngine::new(&mut engine);
    replay_steps(&mut restricted, &steps).expect("the steps are permitted");
    replay_steps(&mut direct_engine, &steps).expect("fixture: the steps are legal");
    assert_eq!(engine.state_hash(), direct_engine.state_hash());
}

/// The Standard AI plays its turn through the restricted engine without a refusal.
#[test]
fn standard_ai_needs_nothing_that_is_refused() {
    let mut engine = small_war_engine();
    let mut restricted = RestrictedEngine::new(&mut engine);
    let options = TurnOptions {
        match_seed: MATCH_SEED,
        prior_standing_orders: None,
    };
    play_power_turn(&mut restricted, &options).expect("the AI plays its turn");
    assert_eq!(restricted.refusal(), None);
}

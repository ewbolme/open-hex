//! Round-end convoy phase ordering (`resolve_convoy_operations` combat-report forwarding ahead of
//! `resolve_convoy_routes`), side-half `expire_air_interdiction` before supply recomputation
//! (plus same-side preservation control), power-start `expire_power_missions`, and once-per-round
//! campaign event cadence vs. end-of-turn pending decision expiry (`G-2`, `INV-7`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_atlantic_convoy_route, insert_task_force_via_checkpoint, major_nation, make_decision_event,
    sandbox_bundle, sandbox_hex_id, sandbox_world, slug, with_checkpoint_override,
};
use fog_of_war::{CombatDomain, SimulationEngine};
use scenario_schema::{DeclarativeEventDef, EventEffect};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, ConditionExpr, HexCoord,
    PlayableSide, WorldState,
};
use turn_engine::TurnEngine;

/// Verifies round-end convoys execute `resolve_convoy_operations` before `resolve_convoy_routes`,
/// forward raider-vs-escort naval combat reports into `EndTurnResult.combat_reports`, and apply
/// freshly computed interdiction to economic deliveries on that same rollover (`G-2`, `INV-7`).
#[test]
fn round_end_convoys_forward_battle_outputs_and_apply_interdiction_before_routes() {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    add_atlantic_convoy_route(&mut bundle);

    let world = WorldState::from_scenario(bundle, 406).expect("world");
    let world = insert_task_force_via_checkpoint(
        &world,
        "germany_raider_task_force",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(6, 5),
        &[
            (
                "germany_raider_destroyer_1",
                "destroyer",
                major_nation("germany"),
            ),
            (
                "germany_raider_destroyer_2",
                "destroyer",
                major_nation("germany"),
            ),
        ],
        Some(("atlantic_convoy", ActiveConvoyMissionKind::Raid)),
    );
    let world = insert_task_force_via_checkpoint(
        &world,
        "uk_escort_task_force",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(2, 5),
        &[("uk_escort_destroyer_1", "destroyer", major_nation("uk"))],
        Some(("atlantic_convoy", ActiveConvoyMissionKind::Escort)),
    );
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });

    let uk_fuel_before = world.economy().stockpiles["uk"].fuel;
    let mut engine = TurnEngine::from_world_unmodified(world);
    let rollover = engine
        .end_turn()
        .expect("round rollover executes convoy operations before convoy routes");

    assert!(
        rollover
            .combat_reports
            .reports
            .iter()
            .any(|report| report.domain == CombatDomain::Naval),
        "Step 4(a) resolve_convoy_operations must forward naval combat reports into EndTurnResult"
    );
    let post_world = engine.world().expect("world");
    let interdiction_bps = post_world.economy().convoy_interdiction_bps["atlantic_convoy"];
    assert!(
        interdiction_bps > 0,
        "resolve_convoy_operations must update convoy_interdiction_bps from surviving German raiders"
    );
    let fuel_delivered = post_world.economy().stockpiles["uk"].fuel - uk_fuel_before;
    assert!(
        fuel_delivered > 0 && fuel_delivered < 30,
        "resolve_convoy_routes must apply the freshly computed interdiction ({fuel_delivered} < 30)"
    );
}

/// Verifies side-half `expire_air_interdiction` runs before `run_land_turn_transition` recomputes
/// supply, and `expire_power_missions` clears only the entering power's directives (`G-2`,
/// `INV-7`).
#[test]
fn side_half_interdiction_expires_before_supply_and_power_missions_expire_on_entry() {
    let mut world = sandbox_world(407);
    world
        .set_hex_air_interdiction(sandbox_hex_id(1, 0), 80)
        .expect("seed air interdiction on UK hex (1, 0)");
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Allies;
        dynamic.turn_meta.active_power = slug("usa");
        dynamic
            .entities
            .air_wings
            .get_mut("uk_air_wing_1")
            .expect("uk_air_wing_1")
            .directive = Some(ActiveAirDirective {
            directive: ActiveAirDirectiveKind::AirSuperiority,
            target_hex: sandbox_hex_id(2, 1),
            radius_hexes: 1,
        });
        dynamic
            .entities
            .air_wings
            .get_mut("germany_air_wing_1")
            .expect("germany_air_wing_1")
            .directive = Some(ActiveAirDirective {
            directive: ActiveAirDirectiveKind::AirSuperiority,
            target_hex: sandbox_hex_id(9, 1),
            radius_hexes: 1,
        });
    });

    let mut engine = TurnEngine::from_world_unmodified(world);
    let transition = engine.end_turn().expect("USA -> Germany");
    assert_eq!(transition.next_active_power, slug("germany"));

    let post_world = engine.world().expect("world");
    let corridor_hex = post_world
        .hex_dynamic(sandbox_hex_id(1, 0))
        .expect("UK hex (1, 0)");
    assert_eq!(corridor_hex.air_interdiction, 0);
    assert_eq!(
        corridor_hex.supply_level, 85,
        "supply recomputation must observe cleared air_interdiction (100 - 15 Plains cost = 85)"
    );
    assert!(
        post_world.entities().air_wings["germany_air_wing_1"]
            .directive
            .is_none(),
        "entering power Germany must have its prior missions expired"
    );
    assert!(
        post_world.entities().air_wings["uk_air_wing_1"]
            .directive
            .is_some(),
        "opposing power UK must keep its missions until UK's next turn starts"
    );
}

/// Verifies a same-side transition (`uk -> usa`) does NOT invoke Step 5 `expire_air_interdiction`,
/// preserving `air_interdiction > 0` on German territory until the side half rolls back to
/// `Allies` (`G-2`, `INV-7`).
#[test]
fn same_side_turn_transition_preserves_enemy_air_interdiction() {
    let mut world = sandbox_world(413);
    world
        .set_hex_air_interdiction(sandbox_hex_id(8, 0), 80)
        .expect("seed Allies air interdiction on German hex (8, 0)");

    let mut engine = TurnEngine::from_world_unmodified(world);
    let transition = engine.end_turn().expect("same-side UK -> USA");
    assert_eq!(transition.next_active_power, slug("usa"));
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(8, 0))
            .expect("German hex (8, 0)")
            .air_interdiction,
        80,
        "same-side transition must preserve air_interdiction on enemy hexes"
    );
}

/// Builds a canonical bundle with one recurring per-round UK lend-lease event and one pending
/// USA decision event to verify round-start vs. end-of-turn cadence.
fn build_campaign_cadence_bundle() -> sim_core::ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_recurring_lend_lease"),
        DeclarativeEventDef {
            one_shot: false,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::GrantResources {
                major_power: slug("uk"),
                materials: BTreeMap::new(),
                fuel: 10,
                manpower: 0,
            }],
        },
    );
    bundle.events.events.insert(
        slug("ev_usa_prompt"),
        make_decision_event(
            "usa",
            "opt_default",
            vec![(
                "opt_default",
                vec![EventEffect::GrantResources {
                    major_power: slug("usa"),
                    materials: BTreeMap::new(),
                    fuel: 25,
                    manpower: 0,
                }],
            )],
            1,
        ),
    );
    scenario_schema::validate_canonical_bundle(&bundle).expect("cadence bundle must be canonical");
    bundle
}

/// Verifies `evaluate_campaign_events` runs strictly once per round while pending decisions stay
/// open across earlier powers' turns and resolve at the owning power's end-of-turn Step 1 (`G-2`,
/// `INV-7`).
#[test]
fn campaign_events_run_once_per_round_and_decisions_expire_at_owner_end_turn() {
    let mut engine =
        TurnEngine::from_scenario(build_campaign_cadence_bundle(), 408).expect("init engine");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        250
    );
    assert!(
        engine
            .world()
            .expect("world")
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_usa_prompt")
    );

    let _ = engine.end_turn().expect("UK -> USA");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        250
    );
    assert!(
        engine
            .world()
            .expect("world")
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_usa_prompt")
    );
    engine.begin_stage2().expect("USA enters Stage 2");
    let _ = engine.finish_stage2().expect("USA exits Stage 2");

    let _ = engine.end_turn().expect("USA -> Germany");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["usa"].fuel,
        425
    );
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        250
    );
    assert!(
        !engine
            .world()
            .expect("world")
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_usa_prompt")
    );

    let _ = engine.end_turn().expect("Germany -> Turn 2 UK");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        260
    );
}

//! Determinism of a two-turn naval and air scenario, natively and on `wasm32-unknown-unknown`
//! (INV-1, CINV-1). The recorded hashes come from the native build.

mod common;

use common::actions::{air_mission, assault, assemble, convoy_mission, naval_attack, sail};
use common::forces::{
    dock_ship, place_battery, place_embarked_unit, place_task_force, place_unit, place_wing,
    place_wing_on_mission, set_owner,
};
use common::scenario::{
    DOVER, GERMAN_BEACH, KIEL, at, give_turn_to_germany, hex, nation, slug, uk_turn, usa_enters_war,
};
use common::session::execute;
use naval_and_air_ops::{
    NavalAirOutcome, expire_air_interdiction, expire_power_missions, reconcile_captured_facility,
    resolve_convoy_operations,
};
use sim_core::{
    ActiveAirDirectiveKind, AirDirectiveKind, ConvoyMissionKind, NavalAirAction, PlayableSide,
    WorldState,
};

/// `WorldStateHash` after each step of [`play_scenario`], recorded from the native build.
const RECORDED_HASHES: [&str; 11] = ["not recorded yet"; 11];

/// World of the scenario together with the hash and outcome of every step so far.
struct Playthrough {
    world: WorldState,
    hashes: Vec<String>,
    outcomes: Vec<NavalAirOutcome>,
}

impl Playthrough {
    /// Runs one player action and records it.
    fn act(&mut self, action: &NavalAirAction) {
        let (world, outcome) = execute(&self.world, action);
        self.world = world;
        self.record(outcome);
    }

    /// Records the outcome of a step and the hash of the world after it.
    fn record(&mut self, outcome: NavalAirOutcome) {
        self.hashes.push(self.world.compute_hash().to_hex());
        self.outcomes.push(outcome);
    }
}

/// Places the fleets, wings and landing force of both sides.
fn starting_world() -> WorldState {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    dock_ship(&mut world, "sloop", "destroyer", "uk", DOVER);
    let uk_ships = [("frigate", "destroyer"), ("warspite", "battleship")];
    place_task_force(&mut world, "home_fleet", "uk", at(10, 2), &uk_ships);
    place_task_force(
        &mut world,
        "landing_force",
        "uk",
        at(26, 3),
        &[("lst", "transport")],
    );
    place_embarked_unit(&mut world, "marines", "uk", "landing_force");
    place_wing(&mut world, "bomber_1", "bomber", "uk", DOVER);

    let german_ships = [("bismarck", "battleship"), ("u_1", "submarine")];
    place_task_force(
        &mut world,
        "high_seas_fleet",
        "germany",
        at(12, 2),
        &german_ships,
    );
    place_task_force(
        &mut world,
        "wolfpack",
        "germany",
        at(5, 4),
        &[("u_2", "submarine")],
    );
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    place_unit(&mut world, "garrison", "germany", GERMAN_BEACH);
    place_battery(&mut world, "germany", GERMAN_BEACH, 10, 15);
    let fighter = ("jagd_1", "fighter", "germany", KIEL);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(&mut world, fighter, cover, (GERMAN_BEACH, 1));
    world
}

/// Plays a UK turn, a German turn, the steps between rounds and the start of the next UK turn.
fn play_scenario() -> Playthrough {
    let mut game = Playthrough {
        world: starting_world(),
        hashes: Vec::new(),
        outcomes: Vec::new(),
    };
    game.act(&assemble(DOVER, &["sloop"], at(3, 2)));
    game.act(&sail("home_fleet", &[at(11, 2)]));
    game.act(&naval_attack("home_fleet", at(12, 2)));
    let bombing = AirDirectiveKind::StrategicBombing;
    game.act(&air_mission("bomber_1", bombing, GERMAN_BEACH, 0));
    game.act(&assault("marines", "landing_force", GERMAN_BEACH));

    give_turn_to_germany(&mut game.world);
    game.act(&naval_attack("high_seas_fleet", at(11, 2)));
    let raid = ConvoyMissionKind::Raid;
    game.act(&convoy_mission("wolfpack", "convoy_uk_usa", raid));

    let convoys = resolve_convoy_operations(&mut game.world).expect("convoys resolve");
    game.record(convoys);
    set_owner(&mut game.world, KIEL, "uk");
    let evacuation = reconcile_captured_facility(&mut game.world, hex(KIEL), &nation("uk"))
        .expect("Kiel is evacuated");
    game.record(evacuation);
    expire_air_interdiction(&mut game.world, PlayableSide::Allies).expect("interdiction expires");
    expire_power_missions(&mut game.world, &slug("germany")).expect("missions expire");
    game.record(NavalAirOutcome::default());

    game.world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("the second round starts");
    game.world
        .refresh_power_turn_readiness(&slug("uk"))
        .expect("UK forces are ready again");
    game.act(&naval_attack("home_fleet", at(12, 2)));
    game
}

/// Checks every step's hash against the native recording.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn scenario_hashes_match_the_native_recording() {
    assert_eq!(play_scenario().hashes, RECORDED_HASHES);
}

/// Checks that playing the scenario twice gives the same hashes, events and reports.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn replayed_scenario_gives_identical_results() {
    let first = play_scenario();
    let second = play_scenario();
    assert_eq!(first.hashes, second.hashes);
    assert_eq!(first.outcomes, second.outcomes);
}

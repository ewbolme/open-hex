//! Small scenarios: one plain map on which the United Kingdom faces a Germany that holds only its
//! capital, and direct helpers that change the bundle before a game starts.
//!
//! The United Kingdom moves first. Every unit type costs at least as much industrial capacity as
//! the engine spends on one item per turn, so queue lengths follow from the capacity alone.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;
use std::sync::Arc;

use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, DecisionOptionDef, DecisionSpec,
    DeclarativeEventDef, EconomySpec, EventEffect, FactionsSpec, GroundUnitPlacement, MapBundle,
    NationEconomyInit, NavalShipPlacement, OobSpec, PortShipPlacement, RolesSpec,
    TaskForcePlacement,
};
use sim_core::{
    AirWingTypeDef, BPS_SCALE, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeKind,
    ConditionExpr, EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef,
    MaterialMap, NationId, NavalShipClass, NavalShipTypeDef, PlayableSide, RULESET_VERSION,
    RoleArchetype, RoleBindingDef, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SeaZoneDef,
    Season, SideDef, StaffStageDef, StaffStagePhase, StaticScenario, TechSpec, TechTierModifiers,
    TechTrackDef, TerrainType, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef,
    WorldState,
};
use standard_ai::MatchJob;
use turn_engine::TurnEngine;

/// Seed of every game and plan that does not test seeds.
pub const MATCH_SEED: u64 = 1939;
/// The only British theatre of [`front_bundle`].
pub const UK_MAIN: &str = "uk_main";
/// The only German theatre of [`front_bundle`].
pub const GERMANY_MAIN: &str = "germany_main";
/// Scenario identifier of [`front_bundle`].
pub const SCENARIO_ID: &str = "standard_ai_front";

/// Cheaper ground unit type; it needs no steel.
pub const INFANTRY: &str = "ground_type_1";
/// Costlier ground unit type; it needs steel.
pub const ARMOR: &str = "ground_type_2";
// The names of the ship and wing types carry no class: §2.3.2 reads classes from statistics only.
/// Warship of the escort class.
pub const DESTROYER: &str = "ship_type_1";
/// Warship that raids convoys.
pub const SUBMARINE: &str = "ship_type_2";
/// Costliest warship.
pub const BATTLESHIP: &str = "ship_type_3";
/// Unarmed ship that neither escorts nor raids.
pub const TRANSPORT: &str = "ship_type_4";
/// Wing whose strongest value is its attack on aircraft.
pub const FIGHTER: &str = "wing_type_1";
/// Wing whose strongest value is its attack on ground units.
pub const TACTICAL_BOMBER: &str = "wing_type_2";
/// Wing whose strongest value is strategic bombing.
pub const STRATEGIC_BOMBER: &str = "wing_type_3";
/// Wing whose strongest value is its attack on ships.
pub const NAVAL_PATROL: &str = "wing_type_4";
/// Mission range of every wing type; the ferry range is three times as long.
pub const WING_RANGE: u32 = 6;

/// Parses an identifier from a fixed text.
pub fn slug<Identifier>(text: &str) -> Identifier
where
    Identifier: FromStr,
    Identifier::Err: Debug,
{
    text.parse().expect("fixture: valid identifier")
}

/// Shortens the construction of a coordinate.
pub const fn at(x: u16, y: u16) -> HexCoord {
    HexCoord::new(x, y)
}

/// Names a major power as a nation.
pub fn major_nation(power: &str) -> NationId {
    NationId::Major { id: slug(power) }
}

/// Lists the coordinates of a rectangle; both ends are included.
pub fn rectangle(first: HexCoord, last: HexCoord) -> Vec<HexCoord> {
    (first.y..=last.y)
        .flat_map(|y| (first.x..=last.x).map(move |x| at(x, y)))
        .collect()
}

/// Names the commander role of a theatre.
pub fn commander_role(theater: &str) -> String {
    format!("{theater}_commander")
}

/// Builds a plain map on which Britain holds every hex except the German capital.
///
/// London lies at `(0, 0)` and Berlin at `(width - 1, 0)`; each has 10 victory points, 10 factories
/// of each kind and, in London only, an airfield. Both powers are at war and have no unit yet.
pub fn front_bundle(width: u16, height: u16) -> ScenarioBundle {
    let london = at(0, 0);
    let berlin = at(width - 1, 0);
    let mut bundle = ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: SCENARIO_ID.to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1940,
                start_month: 4,
                start_day: 1,
                days_per_round: 7,
                max_rounds: 40,
            },
        },
        map: MapBundle {
            width,
            height,
            default_terrain: TerrainType::Plains,
            default_weather_zone: slug("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
            hex_overrides: BTreeMap::new(),
        },
        weather: clear_weather(),
        factions: FactionsSpec {
            sides: BTreeMap::from([
                (
                    slug("allies"),
                    SideDef::Playable {
                        side: PlayableSide::Allies,
                    },
                ),
                (
                    slug("axis"),
                    SideDef::Playable {
                        side: PlayableSide::Axis,
                    },
                ),
            ]),
            major_powers: BTreeMap::new(),
            minor_nations: BTreeMap::new(),
        },
        unit_types: unit_types(),
        oob: empty_order_of_battle(),
        economy: EconomySpec {
            initial_stockpiles: BTreeMap::new(),
            factory_rules: FactoryRules {
                ic_per_military_factory: 10,
                input_recipe: materials(&[("coal", 2)]),
                conversion_ic_cost: 20,
                min_mobilization_bps_for_conversion: 4_000,
                new_military_factory_ic_cost: 50,
                mine_build_ic_cost: 30,
                infra_repair_ic_cost: 10,
            },
            deposit_hexes: BTreeMap::new(),
            convoy_routes: BTreeMap::new(),
        },
        tech: TechSpec {
            tracks: BTreeMap::new(),
            national_affinities: BTreeMap::new(),
            initial_tech_tiers: BTreeMap::new(),
        },
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: RolesSpec {
            staff_cycle: staff_cycle(),
            power_roles: BTreeMap::new(),
        },
    };
    give_hexes(
        &mut bundle,
        "uk",
        rectangle(at(0, 0), at(width - 1, height - 1)),
    );
    add_power(&mut bundle, "uk", "allies", london, "London");
    add_power(&mut bundle, "germany", "axis", berlin, "Berlin");
    hex_mut(&mut bundle, london).airfield_level = 2;
    add_theater(&mut bundle, "uk", UK_MAIN);
    add_theater(&mut bundle, "germany", GERMANY_MAIN);
    bundle
}

/// Builds the small war that whole turns and games are played on: two British theatres with a
/// garrison, free units, a weak unit and a wing against three German units, a research track and a
/// pending British decision. The game ends after four rounds at the latest.
pub fn small_war() -> ScenarioBundle {
    let mut bundle = front_bundle(16, 5);
    bundle.meta.calendar.max_rounds = 4;
    give_hexes(&mut bundle, "germany", rectangle(at(11, 0), at(15, 4)));
    add_city(&mut bundle, at(8, 2), "York", 3);
    hex_mut(&mut bundle, at(8, 2)).airfield_level = 1;
    add_city(&mut bundle, at(12, 3), "Hamburg", 2);
    add_theater(&mut bundle, "uk", "uk_north");
    add_ground_unit(&mut bundle, "uk_garrison", INFANTRY, UK_MAIN, at(8, 2));
    add_ground_unit(&mut bundle, "uk_south", ARMOR, UK_MAIN, at(9, 3));
    add_ground_unit(&mut bundle, "uk_weak", INFANTRY, UK_MAIN, at(1, 1));
    add_ground_unit(&mut bundle, "uk_north_1", ARMOR, "uk_north", at(9, 0));
    add_ground_unit(&mut bundle, "uk_north_2", INFANTRY, "uk_north", at(9, 1));
    add_air_wing(&mut bundle, "uk_wing", FIGHTER, UK_MAIN, at(8, 2));
    add_ground_unit(&mut bundle, "germany_1", INFANTRY, GERMANY_MAIN, at(11, 1));
    add_ground_unit(&mut bundle, "germany_2", INFANTRY, GERMANY_MAIN, at(12, 3));
    add_ground_unit(&mut bundle, "germany_3", INFANTRY, GERMANY_MAIN, at(15, 0));
    set_ground_strength(&mut bundle, "uk_weak", 4_000);
    add_tech_track(&mut bundle, "engines", 2);
    add_decision(&mut bundle, "aid_offer", "uk", Vec::new());
    bundle
}

/// Builds a war that Britain wins early: five strong units stand before Berlin at `(11, 0)`, which
/// one weak unit holds and which has no factories to send another. German morale is so low that the
/// loss of Berlin makes Germany capitulate.
pub fn short_war() -> ScenarioBundle {
    let mut bundle = front_bundle(12, 4);
    let germany = bundle.factions.major_powers.get_mut("germany");
    germany
        .expect("fixture: the power exists")
        .initial_morale_bps = 1_000;
    let berlin = hex_mut(&mut bundle, at(11, 0));
    berlin.civilian_factories = 0;
    berlin.military_factories = 0;
    add_city(&mut bundle, at(8, 1), "York", 0);
    for (number, (x, y)) in [(9, 0), (9, 1), (8, 0), (8, 1), (8, 2)]
        .into_iter()
        .enumerate()
    {
        let unit = format!("british_{number}");
        add_ground_unit(&mut bundle, &unit, INFANTRY, UK_MAIN, at(x, y));
    }
    add_ground_unit(&mut bundle, "german", INFANTRY, GERMANY_MAIN, at(11, 0));
    set_ground_strength(&mut bundle, "german", 3_000);
    bundle
}

/// Builds a valid scenario on which no game can start: the industrial capacity of Britain in the
/// first round leaves the range of the engine's numbers.
pub fn unplayable_scenario() -> ScenarioBundle {
    let mut bundle = front_bundle(12, 4);
    add_tech_track(&mut bundle, "boom", 1);
    let track = bundle.tech.tracks.get_mut("boom");
    track.expect("fixture: the track exists").tier_modifiers[0].ic_efficiency_bps = i32::MAX;
    unlock_british_tier(&mut bundle, "boom", 1);
    bundle.economy.factory_rules.ic_per_military_factory = i64::MAX;
    for coord in rectangle(at(0, 0), at(10, 3)) {
        hex_mut(&mut bundle, coord).military_factories = u16::MAX;
    }
    bundle
}

/// Describes the game that is played on `bundle` with `seed`.
pub fn match_job(bundle: ScenarioBundle, seed: u64) -> MatchJob {
    MatchJob {
        scenario_id: bundle.meta.scenario_id.clone(),
        scenario: static_scenario(bundle),
        seed,
    }
}

/// Starts a game on `bundle` with [`MATCH_SEED`].
pub fn start(bundle: ScenarioBundle) -> TurnEngine {
    TurnEngine::from_scenario(bundle, MATCH_SEED)
        .expect("fixture: the small scenario starts a game")
}

/// Checks `bundle` and returns the form that match jobs hold.
pub fn static_scenario(bundle: ScenarioBundle) -> Arc<StaticScenario> {
    StaticScenario::from_bundle(bundle).expect("fixture: the small scenario is valid")
}

/// Continues `engine` with the equipment of every ground unit and air wing set back to the oldest
/// tier. A scenario cannot start so, because placed forces have the equipment of their power.
pub fn outdate_forces(engine: &TurnEngine) -> TurnEngine {
    let world = engine.world().expect("fixture: the session is sound");
    let mut dynamic_state = world.to_dynamic_state();
    for unit in dynamic_state.entities.ground_units.values_mut() {
        unit.refit_tier = 0;
    }
    for wing in dynamic_state.entities.air_wings.values_mut() {
        wing.refit_tier = 0;
    }
    let outdated = WorldState::from_checkpoint(world.static_scenario().clone(), dynamic_state)
        .expect("fixture: the changed world is valid");
    TurnEngine::from_world_unmodified(outdated)
}

/// Returns the map entry of a hex, creating it if the map has none.
pub fn hex_mut(bundle: &mut ScenarioBundle, coord: HexCoord) -> &mut CanonicalHexOverride {
    let hex_id = HexId(u32::from(coord.y) * u32::from(bundle.map.width) + u32::from(coord.x));
    bundle.map.hex_overrides.entry(hex_id).or_default()
}

/// Gives `hexes` to the major power `owner`.
pub fn give_hexes(bundle: &mut ScenarioBundle, owner: &str, hexes: Vec<HexCoord>) {
    for coord in hexes {
        hex_mut(bundle, coord).initial_owner = Some(major_nation(owner));
    }
}

/// Puts a city on an owned hex; a city is a source of supply.
pub fn add_city(bundle: &mut ScenarioBundle, coord: HexCoord, name: &str, victory_points: u16) {
    let hex = hex_mut(bundle, coord);
    hex.city_name = Some(name.to_owned());
    hex.victory_points = victory_points;
}

/// Turns `hexes` into sea of the zone `zone`, which is created without neighbours if it is new.
pub fn make_sea(bundle: &mut ScenarioBundle, zone: &str, hexes: Vec<HexCoord>) {
    bundle
        .map
        .sea_zones
        .entry(slug(zone))
        .or_insert_with(|| SeaZoneDef {
            name: zone.to_owned(),
            adjacent_sea_zones: BTreeSet::new(),
        });
    for coord in hexes {
        *hex_mut(bundle, coord) = CanonicalHexOverride {
            terrain: Some(TerrainType::Ocean),
            sea_zone_id: Some(slug(zone)),
            ..CanonicalHexOverride::default()
        };
    }
}

/// Makes two sea zones neighbours of each other.
pub fn link_sea_zones(bundle: &mut ScenarioBundle, first: &str, second: &str) {
    for (zone, neighbour) in [(first, second), (second, first)] {
        bundle
            .map
            .sea_zones
            .get_mut(zone)
            .expect("fixture: the sea zone exists")
            .adjacent_sea_zones
            .insert(slug(neighbour));
    }
}

/// Adds a major power at war with a capital, factories, ample stocks and its high command.
pub fn add_power(
    bundle: &mut ScenarioBundle,
    power: &str,
    side: &str,
    capital: HexCoord,
    capital_name: &str,
) {
    give_hexes(bundle, power, vec![capital]);
    add_city(bundle, capital, capital_name, 10);
    let capital_hex = hex_mut(bundle, capital);
    capital_hex.terrain = Some(TerrainType::Urban);
    capital_hex.civilian_factories = 10;
    capital_hex.military_factories = 10;
    bundle.factions.major_powers.insert(
        slug(power),
        MajorPowerDef {
            side_id: slug(side),
            initial_belligerent: true,
            initial_morale_bps: 8_000,
            initial_mobilization_bps: 6_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: capital,
        },
    );
    bundle.economy.initial_stockpiles.insert(
        slug(power),
        NationEconomyInit {
            materials: materials(&[("coal", 100_000), ("steel", 100_000)]),
            fuel: 100_000,
            manpower: 1_000_000,
        },
    );
    let high_command = format!("{power}_high_command");
    bundle.oob.command_nodes.insert(
        slug(&high_command),
        CommandNodeDef {
            major_power_id: slug(power),
            parent: None,
            kind: CommandNodeKind::NationalHighCommand,
        },
    );
    let staff = [
        ("civilian", RoleArchetype::CivilianLeadership),
        ("intelligence", RoleArchetype::IntelligenceOffice),
        ("chief", RoleArchetype::HighCommand),
    ];
    let roles = staff.map(|(name, archetype)| {
        let binding = RoleBindingDef {
            archetype,
            command_node_id: slug(&high_command),
        };
        (slug(&format!("{power}_{name}")), binding)
    });
    bundle
        .roles
        .power_roles
        .insert(slug(power), BTreeMap::from(roles));
}

/// Adds a theatre of `power` and binds its commander role.
pub fn add_theater(bundle: &mut ScenarioBundle, power: &str, theater: &str) {
    bundle.oob.command_nodes.insert(
        slug(theater),
        CommandNodeDef {
            major_power_id: slug(power),
            parent: Some(slug(&format!("{power}_high_command"))),
            kind: CommandNodeKind::TheaterBranchCommand,
        },
    );
    bundle
        .roles
        .power_roles
        .get_mut(power)
        .expect("fixture: the power exists")
        .insert(
            slug(&commander_role(theater)),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: slug(theater),
            },
        );
}

/// Names the power that commands `theater`, as the owner of a new force.
fn owner_of_theater(bundle: &ScenarioBundle, theater: &str) -> NationId {
    let node = bundle
        .oob
        .command_nodes
        .get(theater)
        .expect("fixture: the theatre exists");
    NationId::Major {
        id: node.major_power_id.clone(),
    }
}

/// Places a ground unit at full strength under `theater`.
pub fn add_ground_unit(
    bundle: &mut ScenarioBundle,
    unit: &str,
    unit_type: &str,
    theater: &str,
    hex: HexCoord,
) {
    let placement = GroundUnitPlacement {
        unit_type_id: slug(unit_type),
        owner_nation: owner_of_theater(bundle, theater),
        command_node_id: slug(theater),
        hex,
        strength_bps: BPS_SCALE,
        experience_bps: 0,
    };
    bundle.oob.ground_units.insert(slug(unit), placement);
}

/// Changes the strength of a placed ground unit.
pub fn set_ground_strength(bundle: &mut ScenarioBundle, unit: &str, strength_bps: u16) {
    bundle
        .oob
        .ground_units
        .get_mut(unit)
        .expect("fixture: the ground unit exists")
        .strength_bps = strength_bps;
}

/// Places an air wing at full strength under `theater`.
pub fn add_air_wing(
    bundle: &mut ScenarioBundle,
    wing: &str,
    wing_type: &str,
    theater: &str,
    airfield_hex: HexCoord,
) {
    let placement = AirWingPlacement {
        unit_type_id: slug(wing_type),
        owner_nation: owner_of_theater(bundle, theater),
        command_node_id: slug(theater),
        airfield_hex,
        strength_bps: BPS_SCALE,
    };
    bundle.oob.air_wings.insert(slug(wing), placement);
}

/// Places an undamaged ship in a port under `theater`.
pub fn add_port_ship(
    bundle: &mut ScenarioBundle,
    ship: &str,
    ship_type: &str,
    theater: &str,
    port_hex: HexCoord,
) {
    let placement = PortShipPlacement {
        unit_type_id: slug(ship_type),
        owner_nation: owner_of_theater(bundle, theater),
        command_node_id: slug(theater),
        port_hex,
        hp_bps: BPS_SCALE,
    };
    bundle.oob.port_ships.insert(slug(ship), placement);
}

/// Places a task force of one undamaged ship at sea under `theater`.
pub fn add_task_force(
    bundle: &mut ScenarioBundle,
    task_force: &str,
    ship_type: &str,
    theater: &str,
    sea_hex: HexCoord,
) {
    let ship = NavalShipPlacement {
        unit_type_id: slug(ship_type),
        hp_bps: BPS_SCALE,
    };
    let placement = TaskForcePlacement {
        owner_nation: owner_of_theater(bundle, theater),
        command_node_id: slug(theater),
        sea_hex,
        ships: BTreeMap::from([(slug(&format!("{task_force}_ship")), ship)]),
    };
    bundle.oob.task_forces.insert(slug(task_force), placement);
}

/// Starts the game with no power at war.
pub fn set_peace(bundle: &mut ScenarioBundle) {
    for power in bundle.factions.major_powers.values_mut() {
        power.initial_belligerent = false;
    }
}

/// Changes the military factories of the British capital; each gives 10 industrial capacity.
pub fn set_british_factories(bundle: &mut ScenarioBundle, military_factories: u16) {
    hex_mut(bundle, at(0, 0)).military_factories = military_factories;
}

/// Adds a technology track whose tiers are too costly to unlock during a test.
pub fn add_tech_track(bundle: &mut ScenarioBundle, track: &str, max_tier: u8) {
    let modifiers = TechTierModifiers {
        attack_bonus_bps: 0,
        defense_bonus_bps: 0,
        movement_bonus: 0,
        range_bonus: 0,
        sensor_bonus: 0,
        ic_efficiency_bps: 0,
    };
    bundle.tech.tracks.insert(
        slug(track),
        TechTrackDef {
            max_tier,
            tier_costs_ic: vec![1_000_000; usize::from(max_tier)],
            tier_modifiers: vec![modifiers; usize::from(max_tier)],
        },
    );
}

/// Sets the tier of a track that Britain has unlocked at the start.
pub fn unlock_british_tier(bundle: &mut ScenarioBundle, track: &str, tier: u8) {
    bundle
        .tech
        .initial_tech_tiers
        .entry(slug("uk"))
        .or_default()
        .insert(slug(track), tier);
}

/// Adds a decision that `power` faces from the first round. Its default option `take` has
/// `default_effects`; the other option, `refuse`, sorts before it and does nothing.
pub fn add_decision(
    bundle: &mut ScenarioBundle,
    event: &str,
    power: &str,
    default_effects: Vec<EventEffect>,
) {
    let option = |name: &str, effects| {
        let definition = DecisionOptionDef {
            label_key: format!("label_{name}"),
            effects,
        };
        (slug(name), definition)
    };
    bundle.events.events.insert(
        slug(event),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug(power),
                prompt_key: format!("prompt_{event}"),
                default_option_id: slug("take"),
                options: BTreeMap::from([
                    option("take", default_effects),
                    option("refuse", Vec::new()),
                ]),
            }),
            effects: Vec::new(),
        },
    );
}

/// Adds an event without a decision that happens once, in round `turn`.
pub fn add_event(bundle: &mut ScenarioBundle, event: &str, turn: u32, effects: Vec<EventEffect>) {
    bundle.events.events.insert(
        slug(event),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn },
            decision_prompt: None,
            effects,
        },
    );
}

/// Builds a map of materials from names and amounts.
pub fn materials(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(name, amount)| (slug(name), amount))
        .collect()
}

/// Builds one weather zone that is clear in every season, so that no weather roll changes a test.
fn clear_weather() -> WeatherSpec {
    let seasons = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];
    let zone = WeatherZoneDef {
        name: "Temperate".to_owned(),
        initial_weather: WeatherState::Clear,
        transitions: seasons.map(|season| (season, [BPS_SCALE, 0, 0, 0])).into(),
    };
    WeatherSpec {
        zones: BTreeMap::from([(slug("temperate"), zone)]),
    }
}

/// Builds an order of battle without nodes and forces.
fn empty_order_of_battle() -> OobSpec {
    OobSpec {
        command_nodes: BTreeMap::new(),
        ground_units: BTreeMap::new(),
        port_ships: BTreeMap::new(),
        task_forces: BTreeMap::new(),
        air_wings: BTreeMap::new(),
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds the staff cycle that the schema asks of every scenario.
fn staff_cycle() -> Vec<StaffStageDef> {
    let commanders = BTreeSet::from([RoleArchetype::TheaterBranchCommander]);
    let leaders = BTreeSet::from([
        RoleArchetype::CivilianLeadership,
        RoleArchetype::IntelligenceOffice,
        RoleArchetype::HighCommand,
    ]);
    let stages = [
        ("report", StaffStagePhase::Report, commanders.clone()),
        ("strategic", StaffStagePhase::Strategic, leaders),
        ("operational", StaffStagePhase::Operational, commanders),
    ];
    stages
        .into_iter()
        .map(|(name, phase, roles)| StaffStageDef {
            stage_id: slug(name),
            phase,
            roles,
        })
        .collect()
}

/// Builds the unit catalogue.
fn unit_types() -> UnitTypesSpec {
    let transport = NavalShipTypeDef {
        surface_attack: 0,
        ..ship_type(NavalShipClass::Transport, 0, 65)
    };
    UnitTypesSpec {
        ground: BTreeMap::from([
            (slug(INFANTRY), ground_type(60, &[("coal", 1)])),
            (slug(ARMOR), ground_type(80, &[("steel", 1)])),
        ]),
        naval: BTreeMap::from([
            (slug(DESTROYER), ship_type(NavalShipClass::Surface, 12, 60)),
            (slug(SUBMARINE), ship_type(NavalShipClass::Submarine, 0, 70)),
            (slug(BATTLESHIP), ship_type(NavalShipClass::Capital, 0, 90)),
            (slug(TRANSPORT), transport),
        ]),
        air: BTreeMap::from([
            (slug(FIGHTER), wing_type([20, 2, 2, 2])),
            (slug(TACTICAL_BOMBER), wing_type([2, 20, 2, 2])),
            (slug(STRATEGIC_BOMBER), wing_type([2, 2, 2, 20])),
            (slug(NAVAL_PATROL), wing_type([2, 2, 20, 2])),
        ]),
    }
}

/// Builds a ground unit type; both types fight equally well.
fn ground_type(ic_cost: i64, material_costs: &[(&str, i64)]) -> GroundUnitTypeDef {
    GroundUnitTypeDef {
        max_strength: 100,
        soft_attack: 12,
        hard_attack: 12,
        hardness_bps: 2_000,
        defense: 12,
        movement_points: 4,
        sensor_range: 4,
        supply_use: 1,
        fuel_use: 0,
        ic_cost,
        manpower_cost: 100,
        material_costs: materials(material_costs),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

/// Builds a ship type of the class `ship_class`; only `asw` and the class tell its duty.
fn ship_type(ship_class: NavalShipClass, asw: u16, ic_cost: i64) -> NavalShipTypeDef {
    NavalShipTypeDef {
        max_hp: 100,
        surface_attack: 10,
        anti_air: 4,
        asw,
        armor: 6,
        speed_knots: 6,
        range_hexes: 8,
        sensor_range: 2,
        fuel_use: 1,
        ship_class,
        amphibious_capacity: 0,
        ic_cost,
        manpower_cost: 100,
        material_costs: materials(&[("steel", 1)]),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

/// Builds a wing type from its attack on aircraft, ground units and ships and its strategic
/// bombing, in this order.
fn wing_type(
    [air_attack, ground_attack, naval_attack, strategic_bombing]: [u16; 4],
) -> AirWingTypeDef {
    AirWingTypeDef {
        max_strength: 100,
        air_attack,
        ground_attack,
        naval_attack,
        strategic_bombing,
        defense: 10,
        range_hexes: WING_RANGE as u16,
        sensor_range: 1,
        fuel_use: 1,
        ic_cost: 60,
        manpower_cost: 100,
        material_costs: materials(&[("coal", 1)]),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

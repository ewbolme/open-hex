//! The border war: a plain map of 20 by 4 hexes that Britain and Germany share, and direct helpers
//! that change it before a game starts.
//!
//! Britain holds the columns 0 to 9 with London and Ostend, Germany the columns 10 to 19 with
//! Aachen and Berlin. Britain moves first. [`border_bundle`] places no forces.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;
use std::sync::Arc;

use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    GroundUnitPlacement, MapBundle, NationEconomyInit, NavalShipPlacement, OobSpec, RolesSpec,
    TaskForcePlacement,
};
use sim_core::{
    BPS_SCALE, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeKind, ConditionExpr,
    DecisionOptionDef, DecisionSpec, DeclarativeEventDef, EventEffect, EventsSpec, FactoryRules,
    HexCoord, HexId, MajorPowerDef, MaterialMap, MinorNationDef, NationId, PlayableSide,
    RULESET_VERSION, RoleArchetype, RoleBindingDef, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta,
    SeaZoneDef, SideDef, StaticScenario, TechSpec, TechTierModifiers, TechTrackDef, TerrainType,
};

use super::catalog::{BOMBER, CLEAR_ZONE, INFANTRY, TRANSPORT, weather};
use super::catalog::{staff_cycle, unit_types};

/// The Allied power.
pub const UK: &str = "uk";
/// The Axis power.
pub const GERMANY: &str = "germany";
/// The neutral of [`add_belgium`].
pub const BELGIUM: &str = "belgium";
/// Scenario identifier.
pub const SCENARIO_ID: &str = "border_war";
/// Seed of every game that does not test seeds.
pub const MATCH_SEED: u64 = 1939;
/// British capital, 10 victory points.
pub const LONDON: HexCoord = HexCoord { x: 0, y: 0 };
/// British town at the border, 5 victory points.
pub const OSTEND: HexCoord = HexCoord { x: 9, y: 1 };
/// German town at the border, 3 victory points.
pub const AACHEN: HexCoord = HexCoord { x: 10, y: 3 };
/// German capital, 10 victory points.
pub const BERLIN: HexCoord = HexCoord { x: 19, y: 0 };
/// Capital and only hex of Belgium, 4 victory points.
pub const BRUSSELS: HexCoord = HexCoord { x: 5, y: 3 };
/// Where the German unit of [`battle_bundle`] stands.
pub const GERMAN_HEX: HexCoord = at(10, 1);
/// Victory points of the Allies and of the Axis at the start of [`border_bundle`].
pub const STARTING_VICTORY_POINTS: (i64, i64) = (15, 13);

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
    HexCoord { x, y }
}

/// Names a major power as a nation.
pub fn major(power: &str) -> NationId {
    NationId::Major { id: slug(power) }
}

/// Names a minor nation as a nation.
pub fn minor(nation: &str) -> NationId {
    NationId::Minor { id: slug(nation) }
}

/// Builds a map of materials from names and amounts.
pub fn materials(amounts: &[(&str, i64)]) -> MaterialMap {
    amounts
        .iter()
        .map(|&(name, amount)| (slug(name), amount))
        .collect()
}

/// Names the only theatre of `power`.
pub fn theater(power: &str) -> String {
    format!("{power}_main")
}

/// Builds the border war without forces. Both powers are at war from the start.
pub fn border_bundle() -> ScenarioBundle {
    let mut bundle = empty_bundle(20, 4);
    for y in 0..4 {
        for x in 0..20 {
            let owner = if x < 10 { UK } else { GERMANY };
            hex_mut(&mut bundle, at(x, y)).initial_owner = Some(major(owner));
        }
    }
    add_power(&mut bundle, UK, "allies", LONDON);
    add_power(&mut bundle, GERMANY, "axis", BERLIN);
    add_town(&mut bundle, LONDON, "London", 10);
    add_town(&mut bundle, OSTEND, "Ostend", 5);
    add_town(&mut bundle, AACHEN, "Aachen", 3);
    add_town(&mut bundle, BERLIN, "Berlin", 10);
    bundle
}

/// Builds the small war that whole AI games are played on: two strong British units and a wing
/// against two weaker German ones, each side with one unit more in the rear. It ends after four
/// rounds at the latest.
pub fn small_war() -> ScenarioBundle {
    let mut bundle = border_bundle();
    bundle.meta.calendar.max_rounds = 4;
    add_ground_unit(&mut bundle, "uk_north", UK, at(8, 0), BPS_SCALE);
    add_ground_unit(&mut bundle, "uk_south", UK, at(9, 2), BPS_SCALE);
    add_ground_unit(&mut bundle, "uk_rear", UK, at(1, 1), BPS_SCALE);
    add_air_wing(&mut bundle, "uk_wing", BOMBER, UK, LONDON);
    add_ground_unit(&mut bundle, "germany_north", GERMANY, at(11, 0), 4_000);
    add_ground_unit(&mut bundle, "germany_south", GERMANY, at(11, 2), 4_000);
    add_ground_unit(&mut bundle, "germany_rear", GERMANY, at(18, 1), BPS_SCALE);
    bundle
}

/// Builds a battle: two British units beside a German one of `german_strength_bps`.
pub fn battle_bundle(german_strength_bps: u16) -> ScenarioBundle {
    let mut bundle = border_bundle();
    add_ground_unit(&mut bundle, "uk_first", UK, at(9, 0), 9_000);
    add_ground_unit(&mut bundle, "uk_second", UK, at(9, 1), 10_000);
    add_ground_unit(
        &mut bundle,
        "german",
        GERMANY,
        GERMAN_HEX,
        german_strength_bps,
    );
    bundle
}

/// Builds a war that Britain wins by walking into the empty Berlin from `(18, 0)`: German morale is
/// so low that Germany capitulates when the British turn ends.
pub fn berlin_falls_bundle() -> ScenarioBundle {
    let mut bundle = border_bundle();
    power_mut(&mut bundle, GERMANY).initial_morale_bps = 1_000;
    // A scenario may place a unit only on a hex of its own side.
    hex_mut(&mut bundle, at(18, 0)).initial_owner = Some(major(UK));
    add_ground_unit(&mut bundle, "uk_spearhead", UK, at(18, 0), BPS_SCALE);
    bundle
}

/// Builds a valid scenario on which no engine can be created: the industrial capacity of Britain
/// in the first round leaves the range of the engine's numbers.
pub fn unplayable_bundle() -> ScenarioBundle {
    let mut bundle = border_bundle();
    bundle.tech.tracks.insert(
        slug("boom"),
        TechTrackDef {
            max_tier: 1,
            tier_costs_ic: vec![1],
            tier_modifiers: vec![TechTierModifiers {
                attack_bonus_bps: 0,
                defense_bonus_bps: 0,
                movement_bonus: 0,
                range_bonus: 0,
                sensor_bonus: 0,
                ic_efficiency_bps: i32::MAX,
            }],
        },
    );
    bundle
        .tech
        .initial_tech_tiers
        .insert(slug(UK), BTreeMap::from([(slug("boom"), 1)]));
    bundle.economy.factory_rules.ic_per_military_factory = i64::MAX;
    for y in 0..4 {
        for x in 0..10 {
            hex_mut(&mut bundle, at(x, y)).military_factories = u16::MAX;
        }
    }
    bundle
}

/// Checks `bundle` and returns the form that games hold.
pub fn static_scenario(bundle: ScenarioBundle) -> Arc<StaticScenario> {
    StaticScenario::from_bundle(bundle).expect("fixture: the scenario is valid")
}

/// Builds a plain map without nations and forces; the game ends after 20 rounds at the latest.
fn empty_bundle(width: u16, height: u16) -> ScenarioBundle {
    ScenarioBundle {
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
                max_rounds: 20,
            },
        },
        map: MapBundle {
            width,
            height,
            default_terrain: TerrainType::Plains,
            default_weather_zone: slug(CLEAR_ZONE),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
            hex_overrides: BTreeMap::new(),
        },
        weather: weather(),
        factions: two_sides(),
        unit_types: unit_types(),
        oob: empty_order_of_battle(),
        economy: empty_economy(),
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
    }
}

/// Builds the two playable sides without any nation.
fn two_sides() -> FactionsSpec {
    let side = |name: &str, side| (slug(name), SideDef::Playable { side });
    FactionsSpec {
        sides: BTreeMap::from([
            side("allies", PlayableSide::Allies),
            side("axis", PlayableSide::Axis),
        ]),
        major_powers: BTreeMap::new(),
        minor_nations: BTreeMap::new(),
    }
}

/// Builds the factory rules of an economy without stocks, deposits and convoys.
fn empty_economy() -> EconomySpec {
    EconomySpec {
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

/// Returns the map entry of a hex, creating it if the map has none.
pub fn hex_mut(bundle: &mut ScenarioBundle, coord: HexCoord) -> &mut CanonicalHexOverride {
    let hex_id = HexId(u32::from(coord.y) * u32::from(bundle.map.width) + u32::from(coord.x));
    bundle.map.hex_overrides.entry(hex_id).or_default()
}

/// Returns the definition of a major power.
pub fn power_mut<'bundle>(
    bundle: &'bundle mut ScenarioBundle,
    power: &str,
) -> &'bundle mut MajorPowerDef {
    bundle
        .factions
        .major_powers
        .get_mut(power)
        .expect("fixture: the power exists")
}

/// Puts a town, which is a source of supply, on an owned hex.
fn add_town(bundle: &mut ScenarioBundle, coord: HexCoord, name: &str, victory_points: u16) {
    let hex = hex_mut(bundle, coord);
    hex.city_name = Some(name.to_owned());
    hex.victory_points = victory_points;
}

/// Adds a major power at war with ten factories of each kind, an airfield in its capital, ample
/// stocks, a high command and one theatre.
fn add_power(bundle: &mut ScenarioBundle, power: &str, side: &str, capital: HexCoord) {
    let capital_entry = hex_mut(bundle, capital);
    capital_entry.terrain = Some(TerrainType::Urban);
    capital_entry.civilian_factories = 10;
    capital_entry.military_factories = 10;
    capital_entry.airfield_level = 2;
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
            materials: materials(&[("coal", 100_000)]),
            fuel: 100_000,
            manpower: 1_000_000,
        },
    );
    add_command(bundle, power);
}

/// Adds the high command and the theatre of `power` with their roles.
fn add_command(bundle: &mut ScenarioBundle, power: &str) {
    let high_command = format!("{power}_high_command");
    let nodes = [
        (
            high_command.clone(),
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            theater(power),
            Some(slug(&high_command)),
            CommandNodeKind::TheaterBranchCommand,
        ),
    ];
    for (name, parent, kind) in nodes {
        let node = CommandNodeDef {
            major_power_id: slug(power),
            parent,
            kind,
        };
        bundle.oob.command_nodes.insert(slug(&name), node);
    }
    let roles = [
        ("civilian", RoleArchetype::CivilianLeadership, &high_command),
        (
            "intelligence",
            RoleArchetype::IntelligenceOffice,
            &high_command,
        ),
        ("chief", RoleArchetype::HighCommand, &high_command),
        (
            "commander",
            RoleArchetype::TheaterBranchCommander,
            &theater(power),
        ),
    ]
    .map(|(name, archetype, node)| {
        let binding = RoleBindingDef {
            archetype,
            command_node_id: slug(node),
        };
        (slug(&format!("{power}_{name}")), binding)
    });
    bundle
        .roles
        .power_roles
        .insert(slug(power), BTreeMap::from(roles));
}

/// Adds the neutral Belgium, which holds only its capital Brussels.
pub fn add_belgium(bundle: &mut ScenarioBundle) {
    bundle
        .factions
        .sides
        .insert(slug("belgian_neutrality"), SideDef::Neutral);
    bundle.factions.minor_nations.insert(
        slug(BELGIUM),
        MinorNationDef {
            side_id: slug("belgian_neutrality"),
            controlling_major_power: None,
            default_command_node_id: None,
            initial_belligerent: false,
            initial_alignment: None,
            initial_morale_bps: 8_000,
            initial_mobilization_bps: 6_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: BRUSSELS,
            spawnable_midgame: false,
        },
    );
    hex_mut(bundle, BRUSSELS).initial_owner = Some(minor(BELGIUM));
    add_town(bundle, BRUSSELS, "Brussels", 4);
}

/// Makes Belgium an ally under British control that is at war.
pub fn add_allied_belgium(bundle: &mut ScenarioBundle) {
    add_belgium(bundle);
    bundle.factions.sides.remove("belgian_neutrality");
    let belgium = bundle.factions.minor_nations.get_mut(BELGIUM);
    let belgium = belgium.expect("fixture: Belgium was added");
    belgium.side_id = slug("allies");
    belgium.controlling_major_power = Some(slug(UK));
    belgium.default_command_node_id = Some(slug(&theater(UK)));
    belgium.initial_belligerent = true;
}

/// Places an infantry unit of `power` with the given strength.
pub fn add_ground_unit(
    bundle: &mut ScenarioBundle,
    unit: &str,
    power: &str,
    hex: HexCoord,
    strength_bps: u16,
) {
    let placement = GroundUnitPlacement {
        unit_type_id: slug(INFANTRY),
        owner_nation: major(power),
        command_node_id: slug(&theater(power)),
        hex,
        strength_bps,
        experience_bps: 0,
    };
    bundle.oob.ground_units.insert(slug(unit), placement);
}

/// Places an air wing of `power` at full strength.
pub fn add_air_wing(
    bundle: &mut ScenarioBundle,
    wing: &str,
    wing_type: &str,
    power: &str,
    airfield_hex: HexCoord,
) {
    let placement = AirWingPlacement {
        unit_type_id: slug(wing_type),
        owner_nation: major(power),
        command_node_id: slug(&theater(power)),
        airfield_hex,
        strength_bps: BPS_SCALE,
    };
    bundle.oob.air_wings.insert(slug(wing), placement);
}

/// Places a British task force of two transports, named `convoy`, on a sea hex.
pub fn add_convoy(bundle: &mut ScenarioBundle, sea_hex: HexCoord) {
    let ship = |name: &str| {
        let placement = NavalShipPlacement {
            unit_type_id: slug(TRANSPORT),
            hp_bps: BPS_SCALE,
        };
        (slug(name), placement)
    };
    let placement = TaskForcePlacement {
        owner_nation: major(UK),
        command_node_id: slug(&theater(UK)),
        sea_hex,
        ships: BTreeMap::from([ship("first_ship"), ship("second_ship")]),
    };
    bundle.oob.task_forces.insert(slug("convoy"), placement);
}

/// Turns the whole columns `columns` into one sea.
pub fn flood_columns(bundle: &mut ScenarioBundle, columns: &[u16]) {
    let channel = SeaZoneDef {
        name: "Channel".to_owned(),
        adjacent_sea_zones: BTreeSet::new(),
    };
    bundle.map.sea_zones.insert(slug("channel"), channel);
    for &x in columns {
        for y in 0..4 {
            *hex_mut(bundle, at(x, y)) = CanonicalHexOverride {
                terrain: Some(TerrainType::Ocean),
                sea_zone_id: Some(slug("channel")),
                ..CanonicalHexOverride::default()
            };
        }
    }
}

/// Adds an event that happens once, at the start of `round`.
pub fn add_event(bundle: &mut ScenarioBundle, event: &str, round: u32, effects: Vec<EventEffect>) {
    bundle.events.events.insert(
        slug(event),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: round },
            decision_prompt: None,
            effects,
        },
    );
}

/// Breaks the morale of `nation`, so that it capitulates.
pub fn collapse(nation: NationId) -> EventEffect {
    EventEffect::AdjustMorale {
        nation,
        delta_bps: -10_000,
    }
}

/// Adds the decision `event` that Britain faces from the first round. The option `accept` has
/// `effects`; the default option `decline` does nothing.
pub fn add_british_decision(bundle: &mut ScenarioBundle, event: &str, effects: Vec<EventEffect>) {
    let option = |name: &str, effects| {
        let definition = DecisionOptionDef {
            label_key: format!("label_{name}"),
            effects,
        };
        (slug(name), definition)
    };
    add_event(bundle, event, 1, Vec::new());
    let definition = bundle.events.events.get_mut(event);
    definition
        .expect("fixture: the event was added")
        .decision_prompt = Some(DecisionSpec {
        target_major_power: slug(UK),
        prompt_key: format!("prompt_{event}"),
        default_option_id: slug("decline"),
        options: BTreeMap::from([option("accept", effects), option("decline", Vec::new())]),
    });
}

/// Adds the Axis power `power` at war, which holds `capital`.
pub fn add_third_power(bundle: &mut ScenarioBundle, power: &str, capital: HexCoord) {
    hex_mut(bundle, capital).initial_owner = Some(major(power));
    add_power(bundle, power, "axis", capital);
}

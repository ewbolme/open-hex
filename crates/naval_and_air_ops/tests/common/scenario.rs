//! The `30x6` two-coast scenario every test starts from.
//!
//! Columns `0..=2` are the Allied coast, `27..=29` the Axis coast, and everything between is sea
//! except one unowned island. All sensors have range `0`, so a side sees only its own hexes and
//! the ring around its cities, ports and airfields, and forces at sea are hidden by default.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;

use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec, MapBundle, NationEconomyInit,
    OobSpec, RolesSpec,
};
use sim_core::{
    AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeKind, ConvoyRouteDef,
    EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef, MinorNationDef,
    NationId, NavalShipClass, NavalShipTypeDef, PlayableSide, RULESET_VERSION, RoleArchetype,
    RoleBindingDef, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SeaZoneDef, Season, SideDef,
    StaffStageDef, StaffStagePhase, TechSpec, TechTierModifiers, TechTrackDef, TerrainType,
    UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef, WorldState,
};

/// Map width in columns.
pub const MAP_WIDTH: u16 = 30;
/// Map height in rows.
pub const MAP_HEIGHT: u16 = 6;

/// UK capital with an airfield.
pub const LONDON: HexCoord = at(0, 0);
/// UK port without an airfield; its only sea hex is `(3, 0)`.
pub const SCAPA: HexCoord = at(2, 0);
/// UK port and airfield; its sea hexes are `(3, 1)` and `(3, 2)`.
pub const DOVER: HexCoord = at(2, 2);
/// USA port and airfield; its sea hexes are `(3, 4)` and `(3, 5)`.
pub const NORFOLK: HexCoord = at(2, 5);
/// German capital with an airfield, in the inland weather zone.
pub const BERLIN: HexCoord = at(29, 0);
/// German port in a bay whose only sea hex is `(27, 0)`.
pub const DANZIG: HexCoord = at(28, 0);
/// German port and airfield; its sea hexes are `(26, 2)` and `(26, 3)`.
pub const KIEL: HexCoord = at(27, 2);
/// German port without an airfield; its only sea hex is `(26, 5)`.
pub const EMDEN: HexCoord = at(27, 5);
/// German airfield in the inland weather zone.
pub const POSEN: HexCoord = at(29, 4);
/// Plain German coast next to the sea hexes `(26, 3)` and `(26, 4)`.
pub const GERMAN_BEACH: HexCoord = at(27, 3);
/// Plain UK coast next to the sea hexes `(3, 2)` and `(3, 3)`.
pub const UK_BEACH: HexCoord = at(2, 3);
/// Unowned land in the middle of the western sea zone.
pub const ISLAND: HexCoord = at(8, 3);

/// Builds a coordinate from its column and row.
pub const fn at(column: u16, row: u16) -> HexCoord {
    HexCoord { x: column, y: row }
}

/// The convoy route that raiders and escorts meet on.
pub const RAIDED_ROUTE: &str = "convoy_uk_usa";

/// Converts a coordinate to its row-major identifier.
pub const fn hex(coordinate: HexCoord) -> HexId {
    HexId(coordinate.y as u32 * MAP_WIDTH as u32 + coordinate.x as u32)
}

/// Parses an identifier from a test slug.
pub fn slug<T>(raw_slug: &str) -> T
where
    T: FromStr,
    T::Err: Debug,
{
    raw_slug.parse().expect("valid identifier slug")
}

/// Names a nation: `canada` is the UK's minor nation, `finland` is Germany's, and every other slug
/// is a major power.
pub fn nation(nation_slug: &str) -> NationId {
    if ["canada", "finland"].contains(&nation_slug) {
        NationId::Minor {
            id: slug(nation_slug),
        }
    } else {
        NationId::Major {
            id: slug(nation_slug),
        }
    }
}

/// Starts the scenario with the UK as the active power.
pub fn uk_turn() -> WorldState {
    WorldState::from_scenario(bundle(), 77).expect("the scenario bundle is valid")
}

/// Starts the scenario and hands the turn to Germany.
pub fn german_turn() -> WorldState {
    let mut world = uk_turn();
    give_turn_to_germany(&mut world);
    world
}

/// Makes Germany the active power within the current round.
pub fn give_turn_to_germany(world: &mut WorldState) {
    let turn = world.turn_meta().turn;
    world
        .advance_turn(turn, PlayableSide::Axis, slug("germany"))
        .expect("Germany takes the turn");
}

/// Brings the pre-war USA into the war, which activates both convoy routes.
pub fn usa_enters_war(world: &mut WorldState) {
    world
        .set_nation_belligerent_true(&nation("usa"))
        .expect("the USA enters the war");
}

/// Builds the complete scenario bundle with command trees but no forces.
pub fn bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "naval_and_air_sandbox".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 52,
            },
        },
        map: map(),
        weather: weather(),
        factions: factions(),
        unit_types: unit_types(),
        oob: orders_of_battle(),
        economy: economy(),
        tech: tech(),
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: roles(),
    }
}

/// Returns the starting owner of a land hex, or `None` for the island.
fn land_owner(coordinate: HexCoord) -> Option<NationId> {
    let owner = match (coordinate.x, coordinate.y) {
        (0..=1, 3) => "canada",
        (0..=2, 5) | (2, 4) => "usa",
        (0..=2, _) => "uk",
        (29, 5) => "finland",
        (27.., _) => "germany",
        _ => return None,
    };
    Some(nation(owner))
}

/// Describes one land hex with its owner, city, port and airfield.
fn land_hex(coordinate: HexCoord) -> CanonicalHexOverride {
    let city_name = match (coordinate.x, coordinate.y) {
        (0, 0) => Some("London"),
        (0, 3) => Some("Ottawa"),
        (0, 5) => Some("Washington"),
        (29, 0) => Some("Berlin"),
        (29, 5) => Some("Helsinki"),
        _ => None,
    };
    let has_port = [SCAPA, DOVER, NORFOLK, DANZIG, KIEL, EMDEN].contains(&coordinate);
    let has_airfield = [LONDON, DOVER, NORFOLK, BERLIN, KIEL, POSEN].contains(&coordinate);
    CanonicalHexOverride {
        terrain: Some(TerrainType::Plains),
        initial_owner: land_owner(coordinate),
        city_name: city_name.map(str::to_owned),
        victory_points: if city_name.is_some() { 10 } else { 0 },
        port_level: u8::from(has_port),
        airfield_level: u8::from(has_airfield),
        ..CanonicalHexOverride::default()
    }
}

/// Builds the map: weather zones `west` (columns `0..=14`), `east` (`15..=27`) and `inland`
/// (`28..=29`); sea zones `sz_west` (columns up to `14`) and `sz_east`.
fn map() -> MapBundle {
    let mut hex_overrides = BTreeMap::new();
    for row in 0..MAP_HEIGHT {
        for column in 0..MAP_WIDTH {
            let coordinate = at(column, row);
            let is_bay = coordinate == at(27, 0);
            let is_land = column <= 2 || (column >= 27 && !is_bay) || coordinate == ISLAND;
            let mut hex_override = if is_land {
                land_hex(coordinate)
            } else {
                CanonicalHexOverride {
                    sea_zone_id: (column <= 14).then(|| slug("sz_west")),
                    ..CanonicalHexOverride::default()
                }
            };
            hex_override.weather_zone_id = match column {
                0..=14 => Some(slug("west")),
                15..=27 => None,
                _ => Some(slug("inland")),
            };
            if hex_override != CanonicalHexOverride::default() {
                hex_overrides.insert(hex(coordinate), hex_override);
            }
        }
    }
    let sea_zone = |name: &str, neighbor: &str| SeaZoneDef {
        name: name.to_owned(),
        adjacent_sea_zones: BTreeSet::from([slug(neighbor)]),
    };
    MapBundle {
        width: MAP_WIDTH,
        height: MAP_HEIGHT,
        default_terrain: TerrainType::Ocean,
        default_weather_zone: slug("east"),
        default_sea_zone_id: Some(slug("sz_east")),
        sea_zones: BTreeMap::from([
            (slug("sz_west"), sea_zone("Western Sea", "sz_east")),
            (slug("sz_east"), sea_zone("Eastern Sea", "sz_west")),
        ]),
        hex_overrides,
    }
}

/// Builds three weather zones that start clear and stay clear unless a test changes them.
fn weather() -> WeatherSpec {
    let always_clear = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ]
    .map(|season| (season, [10_000, 0, 0, 0]));
    WeatherSpec {
        zones: ["west", "east", "inland"]
            .map(|zone| {
                (
                    slug(zone),
                    WeatherZoneDef {
                        name: zone.to_owned(),
                        initial_weather: WeatherState::Clear,
                        transitions: BTreeMap::from(always_clear),
                    },
                )
            })
            .into(),
    }
}

/// Builds the UK and Germany at war with one minor nation each, and the pre-war USA.
fn factions() -> FactionsSpec {
    let power = |side: &str, is_belligerent: bool, capital_hex: HexCoord| MajorPowerDef {
        side_id: slug(side),
        initial_belligerent: is_belligerent,
        initial_morale_bps: 8_000,
        initial_mobilization_bps: 6_000,
        capitulation_threshold_bps: 2_000,
        capital_hex,
    };
    let minor = |side: &str, controller: &str, capital_hex: HexCoord| MinorNationDef {
        side_id: slug(side),
        controlling_major_power: Some(slug(controller)),
        default_command_node_id: Some(slug(&format!("{controller}_theater"))),
        initial_belligerent: true,
        initial_alignment: None,
        initial_morale_bps: 8_000,
        initial_mobilization_bps: 6_000,
        capitulation_threshold_bps: 2_000,
        capital_hex,
        spawnable_midgame: false,
    };
    let playable = |side| SideDef::Playable { side };
    FactionsSpec {
        sides: BTreeMap::from([
            (slug("allies"), playable(PlayableSide::Allies)),
            (slug("axis"), playable(PlayableSide::Axis)),
        ]),
        major_powers: BTreeMap::from([
            (slug("uk"), power("allies", true, LONDON)),
            (slug("usa"), power("allies", false, at(0, 5))),
            (slug("germany"), power("axis", true, BERLIN)),
        ]),
        minor_nations: BTreeMap::from([
            (slug("canada"), minor("allies", "uk", at(0, 3))),
            (slug("finland"), minor("axis", "germany", at(29, 5))),
        ]),
    }
}

/// Combat stats that tests vary between ship types.
struct ShipStats {
    max_hp: u16,
    surface_attack: u16,
    anti_air: u16,
    asw: u16,
    armor: u16,
    speed_knots: u8,
    fuel_use: u16,
    amphibious_capacity: u8,
}

/// Builds one ship type; only destroyers follow the `hardware` tech track.
fn ship_type(ship_class: NavalShipClass, stats: ShipStats) -> NavalShipTypeDef {
    NavalShipTypeDef {
        max_hp: stats.max_hp,
        surface_attack: stats.surface_attack,
        anti_air: stats.anti_air,
        asw: stats.asw,
        armor: stats.armor,
        speed_knots: stats.speed_knots,
        range_hexes: 10,
        sensor_range: 0,
        fuel_use: stats.fuel_use,
        ship_class,
        amphibious_capacity: stats.amphibious_capacity,
        ic_cost: 10,
        manpower_cost: 100,
        material_costs: BTreeMap::new(),
        refit_material_costs: BTreeMap::new(),
        tech_track: (ship_class == NavalShipClass::Surface).then(|| slug("hardware")),
    }
}

/// Builds the six ship types. Durability at full strength is `armor * max_hp / 100`:
/// destroyer 20, battleship 100, carrier 20, submarine 10, transport 7.5. The barge has no armor,
/// which counts as 1.
fn naval_types() -> [(&'static str, NavalShipTypeDef); 6] {
    let stats = |max_hp, surface_attack, anti_air, asw, armor| ShipStats {
        max_hp,
        surface_attack,
        anti_air,
        asw,
        armor,
        speed_knots: 4,
        fuel_use: 6,
        amphibious_capacity: 0,
    };
    let destroyer = ShipStats {
        speed_knots: 6,
        fuel_use: 3,
        ..stats(100, 20, 10, 30, 20)
    };
    let carrier = ShipStats {
        speed_knots: 6,
        fuel_use: 4,
        ..stats(100, 40, 10, 10, 20)
    };
    let submarine = ShipStats {
        fuel_use: 2,
        ..stats(100, 40, 0, 0, 10)
    };
    let transport = ShipStats {
        fuel_use: 1,
        amphibious_capacity: 2,
        ..stats(150, 0, 0, 0, 5)
    };
    [
        ("destroyer", ship_type(NavalShipClass::Surface, destroyer)),
        (
            "battleship",
            ship_type(NavalShipClass::Capital, stats(200, 60, 20, 0, 50)),
        ),
        ("carrier", ship_type(NavalShipClass::Carrier, carrier)),
        ("submarine", ship_type(NavalShipClass::Submarine, submarine)),
        ("transport", ship_type(NavalShipClass::Transport, transport)),
        (
            "barge",
            ship_type(NavalShipClass::Transport, stats(100, 0, 0, 0, 0)),
        ),
    ]
}

/// Builds one air wing type from its air attack, its attack against every other target, its
/// defense, range and fuel use; only bombers follow the `hardware` tech track.
fn wing_type(
    air_attack: u16,
    other_attack: u16,
    defense: u16,
    range_hexes: u16,
    fuel_use: u16,
) -> AirWingTypeDef {
    AirWingTypeDef {
        max_strength: 100,
        air_attack,
        ground_attack: other_attack,
        naval_attack: other_attack,
        strategic_bombing: other_attack,
        defense,
        range_hexes,
        sensor_range: 0,
        fuel_use,
        ic_cost: 10,
        manpower_cost: 100,
        material_costs: BTreeMap::new(),
        refit_material_costs: BTreeMap::new(),
        tech_track: (other_attack == 40).then(|| slug("hardware")),
    }
}

/// Builds the marine division, the six ship types and the three air wing types.
fn unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: BTreeMap::from([(
            slug("marine_division"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 20,
                hard_attack: 10,
                hardness_bps: 0,
                defense: 10,
                movement_points: 4,
                sensor_range: 0,
                supply_use: 1,
                fuel_use: 4,
                ic_cost: 10,
                manpower_cost: 1_000,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        )]),
        naval: naval_types()
            .map(|(type_slug, definition)| (slug(type_slug), definition))
            .into(),
        air: BTreeMap::from([
            (slug("fighter"), wing_type(30, 10, 30, 26, 4)),
            (slug("bomber"), wing_type(10, 40, 20, 26, 6)),
            (slug("scout"), wing_type(0, 10, 10, 2, 2)),
        ]),
    }
}

/// Builds one tech track whose single tier adds half to every attack stat and two knots.
fn tech() -> TechSpec {
    TechSpec {
        tracks: BTreeMap::from([(
            slug("hardware"),
            TechTrackDef {
                max_tier: 1,
                tier_costs_ic: vec![100],
                tier_modifiers: vec![TechTierModifiers {
                    attack_bonus_bps: 5_000,
                    defense_bonus_bps: 0,
                    movement_bonus: 2,
                    range_bonus: 0,
                    sensor_bonus: 0,
                    ic_efficiency_bps: 0,
                }],
            },
        )]),
        national_affinities: BTreeMap::new(),
        initial_tech_tiers: BTreeMap::new(),
    }
}

/// Builds a high command and one theater, `<power>_theater`, for each major power.
fn orders_of_battle() -> OobSpec {
    let mut command_nodes = BTreeMap::new();
    for power in ["uk", "usa", "germany"] {
        let high_command = format!("{power}_high_command");
        command_nodes.insert(
            slug(&high_command),
            CommandNodeDef {
                major_power_id: slug(power),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        );
        command_nodes.insert(
            slug(&format!("{power}_theater")),
            CommandNodeDef {
                major_power_id: slug(power),
                parent: Some(slug(&high_command)),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        );
    }
    OobSpec {
        command_nodes,
        ground_units: BTreeMap::new(),
        port_ships: BTreeMap::new(),
        task_forces: BTreeMap::new(),
        air_wings: BTreeMap::new(),
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds equal stockpiles of `100` fuel and one convoy route each way between the UK and the USA.
fn economy() -> EconomySpec {
    let stockpile = || NationEconomyInit {
        materials: BTreeMap::new(),
        fuel: 100,
        manpower: 1_000,
    };
    let route = |sender: (&str, HexCoord), receiver: (&str, HexCoord)| ConvoyRouteDef {
        sender: slug(sender.0),
        receiver: slug(receiver.0),
        origin_port: sender.1,
        dest_port: receiver.1,
        sea_zone_path: vec![slug("sz_west")],
        materials: BTreeMap::new(),
        fuel: 10,
    };
    EconomySpec {
        initial_stockpiles: ["uk", "usa", "germany"]
            .map(|power| (slug(power), stockpile()))
            .into(),
        factory_rules: FactoryRules {
            ic_per_military_factory: 10,
            input_recipe: BTreeMap::new(),
            conversion_ic_cost: 20,
            min_mobilization_bps_for_conversion: 4_000,
            new_military_factory_ic_cost: 50,
            mine_build_ic_cost: 30,
            infra_repair_ic_cost: 10,
        },
        deposit_hexes: BTreeMap::new(),
        convoy_routes: BTreeMap::from([
            (slug(RAIDED_ROUTE), route(("uk", DOVER), ("usa", NORFOLK))),
            (
                slug("convoy_usa_uk"),
                route(("usa", NORFOLK), ("uk", DOVER)),
            ),
        ]),
    }
}

/// Builds the staff cycle and the four roles of each major power.
fn roles() -> RolesSpec {
    let stage = |stage_id: &str, phase, archetypes: &[RoleArchetype]| StaffStageDef {
        stage_id: slug(stage_id),
        phase,
        roles: archetypes.iter().copied().collect(),
    };
    let headquarters_roles = [
        RoleArchetype::CivilianLeadership,
        RoleArchetype::IntelligenceOffice,
        RoleArchetype::HighCommand,
    ];
    let commander = [RoleArchetype::TheaterBranchCommander];
    let power_roles = |power: &str| {
        let bind = |role: &str, archetype, node: &str| {
            (
                slug(&format!("{power}_{role}")),
                RoleBindingDef {
                    archetype,
                    command_node_id: slug(&format!("{power}_{node}")),
                },
            )
        };
        BTreeMap::from([
            bind("civilian", headquarters_roles[0], "high_command"),
            bind("intelligence", headquarters_roles[1], "high_command"),
            bind("commander_in_chief", headquarters_roles[2], "high_command"),
            bind("theater_commander", commander[0], "theater"),
        ])
    };
    RolesSpec {
        staff_cycle: vec![
            stage("stage_report", StaffStagePhase::Report, &commander),
            stage(
                "stage_strategic",
                StaffStagePhase::Strategic,
                &headquarters_roles,
            ),
            stage(
                "stage_operational",
                StaffStagePhase::Operational,
                &commander,
            ),
        ],
        power_roles: ["uk", "usa", "germany"]
            .map(|power| (slug(power), power_roles(power)))
            .into(),
    }
}

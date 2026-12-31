//! Static `12x6` sandbox scenario fixture builders shared across `campaign_and_events`
//! integration tests (`native` and `wasm32`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    GroundUnitPlacement, MapBundle, NationEconomyInit, OobSpec, PortShipPlacement, RolesSpec,
};
use sim_core::{
    AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind,
    EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexId, InitialAlignment, MajorPowerDef,
    MinorNationDef, NavalShipClass, NavalShipTypeDef, PlayableSide, RULESET_VERSION, RoleArchetype,
    RoleBindingDef, RoleId, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SeaZoneDef, Season,
    SideDef, StaffStageDef, StaffStagePhase, TechSpec, TechTierModifiers, TechTrackDef,
    TerrainType, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef, WorldState,
};

use super::{major_nation, material_map, minor_nation, sandbox_hex_id, slug};

/// Map width of the canonical `12x6` Cut 9 campaign sandbox scenario.
pub const SANDBOX_WIDTH: u16 = 12;
/// Map height of the canonical `12x6` Cut 9 campaign sandbox scenario.
pub const SANDBOX_HEIGHT: u16 = 6;

/// Parameter struct for adding an extra major power to a sandbox [`ScenarioBundle`].
pub struct MajorPowerParameters<'a> {
    /// Unique major power slug.
    pub power_slug: &'a str,
    /// Playable side slug (`"allies"` or `"axis"`).
    pub side_slug: &'a str,
    /// Initial belligerency state.
    pub initial_belligerent: bool,
    /// Starting morale in basis points.
    pub initial_morale_bps: u16,
    /// Starting mobilization in basis points.
    pub initial_mobilization_bps: u16,
    /// Capitulation morale threshold in basis points.
    pub capitulation_threshold_bps: u16,
    /// Capital coordinate and display name.
    pub capital_coord: HexCoord,
    /// Capital city display name.
    pub capital_name: &'a str,
    /// Capital victory points.
    pub capital_victory_points: u16,
    /// Optional secondary land hex `(coord, port_level)`.
    pub secondary_hex: Option<(HexCoord, u8)>,
    /// Optional weather zone override for owned hexes.
    pub weather_zone_slug: Option<&'a str>,
    /// Theater command node slug under `<power>_high_command`.
    pub theater_slug: &'a str,
}

/// Parameter struct for adding a pre-aligned minor nation to a sandbox [`ScenarioBundle`].
pub struct AlignedMinorParameters<'a> {
    /// Unique minor nation slug.
    pub minor_slug: &'a str,
    /// Playable side slug matching controlling power.
    pub side_slug: &'a str,
    /// Controlling major power slug.
    pub controller_slug: &'a str,
    /// Default operational command node slug.
    pub default_command_node_slug: &'a str,
    /// Initial belligerency matching controlling power.
    pub initial_belligerent: bool,
    /// Capital hex coordinate.
    pub capital_coord: HexCoord,
    /// Capital city display name.
    pub city_name: &'a str,
    /// Capital victory points.
    pub victory_points: u16,
    /// Optional weather zone override for the capital hex.
    pub weather_zone_slug: Option<&'a str>,
}

/// Builds three weather zones (`temperate`, `atlantic`, `continental`) with valid seasonal tables.
fn sandbox_weather() -> WeatherSpec {
    let transitions = BTreeMap::from([
        (Season::Spring, [5_000, 3_000, 1_000, 1_000]),
        (Season::Summer, [7_000, 2_000, 0, 1_000]),
        (Season::Autumn, [4_000, 4_000, 1_000, 1_000]),
        (Season::Winter, [2_000, 2_000, 4_000, 2_000]),
    ]);
    let zones = [
        ("temperate", "Temperate West"),
        ("atlantic", "North Atlantic"),
        ("continental", "Continental East"),
    ]
    .into_iter()
    .map(|(zone_slug, display_name)| {
        (
            slug(zone_slug),
            WeatherZoneDef {
                name: display_name.to_owned(),
                initial_weather: WeatherState::Clear,
                transitions: transitions.clone(),
            },
        )
    })
    .collect();
    WeatherSpec { zones }
}

/// Builds the 3-stage `Report -> Strategic -> Operational` staff cycle.
fn sandbox_staff_cycle() -> Vec<StaffStageDef> {
    vec![
        StaffStageDef {
            stage_id: slug("stage_report"),
            phase: StaffStagePhase::Report,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
        StaffStageDef {
            stage_id: slug("stage_strategic"),
            phase: StaffStagePhase::Strategic,
            roles: BTreeSet::from([
                RoleArchetype::CivilianLeadership,
                RoleArchetype::IntelligenceOffice,
                RoleArchetype::HighCommand,
            ]),
        },
        StaffStageDef {
            stage_id: slug("stage_operational"),
            phase: StaffStagePhase::Operational,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
    ]
}

/// Builds canonical high-command and theater role bindings for one major power.
fn build_power_roles(
    prefix: &str,
    high_command_node: &str,
    theater_nodes: &[(&str, &str)],
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = slug(high_command_node);
    let mut roles = BTreeMap::from([
        (
            slug(&format!("{prefix}_civilian")),
            RoleBindingDef {
                archetype: RoleArchetype::CivilianLeadership,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug(&format!("{prefix}_intel")),
            RoleBindingDef {
                archetype: RoleArchetype::IntelligenceOffice,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug(&format!("{prefix}_high_command")),
            RoleBindingDef {
                archetype: RoleArchetype::HighCommand,
                command_node_id: high_command_id,
            },
        ),
    ]);
    for &(role_slug, theater_slug) in theater_nodes {
        roles.insert(
            slug(role_slug),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: slug(theater_slug),
            },
        );
    }
    roles
}

/// Builds the three contiguous sandbox sea zones (`sz_west`, `sz_mid`, `sz_east`).
fn sandbox_sea_zones() -> BTreeMap<sim_core::SeaZoneId, SeaZoneDef> {
    [
        ("sz_west", "West Approaches", &["sz_mid"][..]),
        ("sz_mid", "Mid Atlantic", &["sz_west", "sz_east"][..]),
        ("sz_east", "East Channel", &["sz_mid"][..]),
    ]
    .into_iter()
    .map(|(zone_slug, display_name, neighbors)| {
        (
            slug(zone_slug),
            SeaZoneDef {
                name: display_name.to_owned(),
                adjacent_sea_zones: neighbors.iter().map(|neighbor| slug(neighbor)).collect(),
            },
        )
    })
    .collect()
}

/// Populates baseline west/east territory and continental weather overrides across the `12x6` grid.
fn base_grid_overrides() -> BTreeMap<HexId, CanonicalHexOverride> {
    let mut hex_overrides = BTreeMap::new();
    for row in 0..SANDBOX_HEIGHT {
        for column in 0..SANDBOX_WIDTH {
            let weather_zone_id = (column >= 7).then(|| slug("continental"));
            let initial_owner = if row < 5 && column <= 3 {
                Some(major_nation("uk"))
            } else if row < 5 && column >= 8 {
                Some(major_nation("germany"))
            } else {
                None
            };
            if weather_zone_id.is_some() || initial_owner.is_some() {
                hex_overrides.insert(
                    sandbox_hex_id(column, row),
                    CanonicalHexOverride {
                        weather_zone_id,
                        initial_owner,
                        ..CanonicalHexOverride::default()
                    },
                );
            }
        }
    }
    hex_overrides
}

/// Constructs an urban capital hex override with factories, victory points, and airfield.
fn urban_capital_override(
    owner: sim_core::NationId,
    city_name: &str,
    victory_points: u16,
    civilian_factories: u16,
    military_factories: u16,
    weather_zone_slug: Option<&str>,
) -> CanonicalHexOverride {
    CanonicalHexOverride {
        terrain: Some(TerrainType::Urban),
        weather_zone_id: weather_zone_slug.map(slug),
        initial_owner: Some(owner),
        city_name: Some(city_name.to_owned()),
        victory_points,
        airfield_level: 2,
        civilian_factories,
        military_factories,
        ..CanonicalHexOverride::default()
    }
}

/// Inserts named major and minor capitals into `overrides`.
fn apply_capital_overrides(overrides: &mut BTreeMap<HexId, CanonicalHexOverride>) {
    overrides.insert(
        sandbox_hex_id(0, 0),
        urban_capital_override(major_nation("uk"), "London", 10, 3, 2, None),
    );
    overrides.insert(
        sandbox_hex_id(0, 5),
        urban_capital_override(major_nation("usa"), "Washington", 10, 3, 2, None),
    );
    overrides.insert(
        sandbox_hex_id(11, 0),
        urban_capital_override(
            major_nation("germany"),
            "Berlin",
            12,
            3,
            3,
            Some("continental"),
        ),
    );
    overrides.insert(
        sandbox_hex_id(0, 2),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("canada")),
            city_name: Some("Ottawa".to_owned()),
            victory_points: 2,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    overrides.insert(
        sandbox_hex_id(1, 2),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("belgium")),
            city_name: Some("Brussels".to_owned()),
            victory_points: 3,
            ..CanonicalHexOverride::default()
        },
    );
    overrides.insert(
        sandbox_hex_id(0, 4),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            city_name: Some("Oslo".to_owned()),
            victory_points: 2,
            ..CanonicalHexOverride::default()
        },
    );
    overrides.insert(
        sandbox_hex_id(1, 4),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            port_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Inserts row-5 ports, sea lanes, German southern land hexes, and unowned Warsaw into `overrides`.
fn apply_maritime_and_row5_overrides(overrides: &mut BTreeMap<HexId, CanonicalHexOverride>) {
    for (column, owner, weather_slug) in [
        (1, major_nation("usa"), None),
        (5, major_nation("uk"), None),
        (7, major_nation("germany"), Some("continental")),
    ] {
        overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                weather_zone_id: weather_slug.map(slug),
                initial_owner: Some(owner),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        );
    }
    for (column, terrain, weather_slug, sea_slug) in [
        (2, TerrainType::Coastal, "atlantic", "sz_west"),
        (3, TerrainType::Ocean, "atlantic", "sz_mid"),
        (4, TerrainType::Coastal, "continental", "sz_east"),
        (6, TerrainType::Coastal, "continental", "sz_east"),
    ] {
        overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                terrain: Some(terrain),
                weather_zone_id: Some(slug(weather_slug)),
                sea_zone_id: Some(slug(sea_slug)),
                ..CanonicalHexOverride::default()
            },
        );
    }
    for column in 8..=10 {
        overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    overrides.insert(
        sandbox_hex_id(11, 5),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            city_name: Some("Warsaw".to_owned()),
            victory_points: 4,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Builds the `12x6` land-and-sea sandbox [`MapBundle`].
fn sandbox_map() -> MapBundle {
    let mut hex_overrides = base_grid_overrides();
    apply_capital_overrides(&mut hex_overrides);
    apply_maritime_and_row5_overrides(&mut hex_overrides);
    MapBundle {
        width: SANDBOX_WIDTH,
        height: SANDBOX_HEIGHT,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones: sandbox_sea_zones(),
        hex_overrides,
    }
}

/// Builds sandbox major powers (`uk`, pre-war `usa`, `germany`).
fn sandbox_major_powers() -> BTreeMap<sim_core::MajorPowerId, MajorPowerDef> {
    BTreeMap::from([
        (
            slug("uk"),
            MajorPowerDef {
                side_id: slug("allies"),
                initial_belligerent: true,
                initial_morale_bps: 8_000,
                initial_mobilization_bps: 6_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(0, 0),
            },
        ),
        (
            slug("usa"),
            MajorPowerDef {
                side_id: slug("allies"),
                initial_belligerent: false,
                initial_morale_bps: 7_500,
                initial_mobilization_bps: 3_000,
                capitulation_threshold_bps: 1_500,
                capital_hex: HexCoord::new(0, 5),
            },
        ),
        (
            slug("germany"),
            MajorPowerDef {
                side_id: slug("axis"),
                initial_belligerent: true,
                initial_morale_bps: 8_500,
                initial_mobilization_bps: 8_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(11, 0),
            },
        ),
    ])
}

/// Builds sandbox minor nations (aligned `canada`/`belgium`, neutral `norway`, spawnable `poland`).
fn sandbox_minor_nations() -> BTreeMap<sim_core::MinorNationId, MinorNationDef> {
    BTreeMap::from([
        (
            slug("canada"),
            MinorNationDef {
                side_id: slug("allies"),
                controlling_major_power: Some(slug("uk")),
                default_command_node_id: Some(slug("uk_theater_west")),
                initial_belligerent: true,
                initial_alignment: None,
                initial_morale_bps: 7_500,
                initial_mobilization_bps: 5_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(0, 2),
                spawnable_midgame: false,
            },
        ),
        (
            slug("belgium"),
            MinorNationDef {
                side_id: slug("allies"),
                controlling_major_power: Some(slug("uk")),
                default_command_node_id: Some(slug("uk_theater_reserve")),
                initial_belligerent: true,
                initial_alignment: None,
                initial_morale_bps: 7_000,
                initial_mobilization_bps: 4_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(1, 2),
                spawnable_midgame: false,
            },
        ),
        (
            slug("norway"),
            MinorNationDef {
                side_id: slug("neutral_norway"),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: Some(InitialAlignment {
                    side: PlayableSide::Allies,
                    bps: 2_500,
                }),
                initial_morale_bps: 6_000,
                initial_mobilization_bps: 2_000,
                capitulation_threshold_bps: 3_000,
                capital_hex: HexCoord::new(0, 4),
                spawnable_midgame: false,
            },
        ),
        (
            slug("poland"),
            MinorNationDef {
                side_id: slug("neutral_poland"),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: None,
                initial_morale_bps: 7_000,
                initial_mobilization_bps: 4_000,
                capitulation_threshold_bps: 2_500,
                capital_hex: HexCoord::new(11, 5),
                spawnable_midgame: true,
            },
        ),
    ])
}

/// Builds the 3-tier [`FactionsSpec`] for the sandbox scenario.
fn sandbox_factions() -> FactionsSpec {
    FactionsSpec {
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
            (slug("neutral_norway"), SideDef::Neutral),
            (slug("neutral_poland"), SideDef::Neutral),
        ]),
        major_powers: sandbox_major_powers(),
        minor_nations: sandbox_minor_nations(),
    }
}

/// Builds hardware R&D tracks (`armor`) for testing tier-stamped spawned units.
fn sandbox_tech() -> TechSpec {
    TechSpec {
        tracks: BTreeMap::from([(
            slug("armor"),
            TechTrackDef {
                max_tier: 2,
                tier_costs_ic: vec![100, 200],
                tier_modifiers: vec![
                    TechTierModifiers {
                        attack_bonus_bps: 2_000,
                        defense_bonus_bps: 1_000,
                        movement_bonus: 1,
                        range_bonus: 0,
                        sensor_bonus: 1,
                        ic_efficiency_bps: 0,
                    },
                    TechTierModifiers {
                        attack_bonus_bps: 4_000,
                        defense_bonus_bps: 2_000,
                        movement_bonus: 2,
                        range_bonus: 0,
                        sensor_bonus: 2,
                        ic_efficiency_bps: 0,
                    },
                ],
            },
        )]),
        national_affinities: BTreeMap::new(),
        initial_tech_tiers: BTreeMap::new(),
    }
}

/// Builds ground unit templates (`infantry_div`, `armor_div`).
fn sandbox_ground_unit_types() -> BTreeMap<sim_core::UnitTypeId, GroundUnitTypeDef> {
    BTreeMap::from([
        (
            slug("infantry_div"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 12,
                hard_attack: 4,
                hardness_bps: 1_500,
                defense: 14,
                movement_points: 4,
                sensor_range: 1,
                supply_use: 2,
                fuel_use: 0,
                ic_cost: 40,
                manpower_cost: 1_000,
                material_costs: material_map(&[("raw_materials", 10)]),
                refit_material_costs: material_map(&[("raw_materials", 4)]),
                tech_track: None,
            },
        ),
        (
            slug("armor_div"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 20,
                hard_attack: 16,
                hardness_bps: 7_000,
                defense: 12,
                movement_points: 5,
                sensor_range: 1,
                supply_use: 4,
                fuel_use: 4,
                ic_cost: 80,
                manpower_cost: 800,
                material_costs: material_map(&[("raw_materials", 12), ("steel", 8)]),
                refit_material_costs: material_map(&[("raw_materials", 5), ("steel", 3)]),
                tech_track: Some(slug("armor")),
            },
        ),
    ])
}

/// Builds naval ship templates (`destroyer`, `transport`).
fn sandbox_naval_unit_types() -> BTreeMap<sim_core::UnitTypeId, NavalShipTypeDef> {
    BTreeMap::from([
        (
            slug("destroyer"),
            NavalShipTypeDef {
                max_hp: 100,
                surface_attack: 10,
                anti_air: 8,
                asw: 12,
                armor: 5,
                speed_knots: 6,
                range_hexes: 8,
                sensor_range: 1,
                fuel_use: 2,
                ship_class: NavalShipClass::Surface,
                amphibious_capacity: 0,
                ic_cost: 60,
                manpower_cost: 300,
                material_costs: material_map(&[("raw_materials", 8), ("steel", 6)]),
                refit_material_costs: material_map(&[("steel", 4)]),
                tech_track: None,
            },
        ),
        (
            slug("transport"),
            NavalShipTypeDef {
                max_hp: 80,
                surface_attack: 2,
                anti_air: 2,
                asw: 0,
                armor: 2,
                speed_knots: 4,
                range_hexes: 10,
                sensor_range: 1,
                fuel_use: 1,
                ship_class: NavalShipClass::Transport,
                amphibious_capacity: 2,
                ic_cost: 20,
                manpower_cost: 150,
                material_costs: material_map(&[("raw_materials", 4)]),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        ),
    ])
}

/// Builds the complete ground, naval, and air unit template catalog.
fn sandbox_unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: sandbox_ground_unit_types(),
        naval: sandbox_naval_unit_types(),
        air: BTreeMap::from([(
            slug("fighter_wing"),
            AirWingTypeDef {
                max_strength: 100,
                air_attack: 18,
                ground_attack: 6,
                naval_attack: 4,
                strategic_bombing: 2,
                defense: 14,
                range_hexes: 4,
                sensor_range: 1,
                fuel_use: 2,
                ic_cost: 50,
                manpower_cost: 200,
                material_costs: material_map(&[("raw_materials", 6), ("aluminum", 4)]),
                refit_material_costs: material_map(&[("aluminum", 3)]),
                tech_track: None,
            },
        )]),
    }
}

/// Builds the 3-tier command hierarchy for `uk`, `usa`, and `germany`.
fn sandbox_command_nodes() -> BTreeMap<CommandNodeId, CommandNodeDef> {
    [
        (
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "uk_theater_reserve",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "uk_theater_west",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "uk_hq_west",
            "uk",
            Some("uk_theater_west"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 1),
            },
        ),
        (
            "usa_high_command",
            "usa",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "usa_theater_atlantic",
            "usa",
            Some("usa_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "germany_high_command",
            "germany",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "germany_theater_west",
            "germany",
            Some("germany_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "germany_hq_front",
            "germany",
            Some("germany_theater_west"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(10, 1),
            },
        ),
    ]
    .into_iter()
    .map(|(node_slug, power_slug, parent_slug, kind)| {
        (
            slug(node_slug),
            CommandNodeDef {
                major_power_id: slug(power_slug),
                parent: parent_slug.map(slug),
                kind,
            },
        )
    })
    .collect()
}

/// Builds Turn-0 ground unit placements across all sandbox powers.
fn sandbox_ground_placements() -> BTreeMap<sim_core::UnitId, GroundUnitPlacement> {
    [
        (
            "uk_infantry_1",
            "infantry_div",
            major_nation("uk"),
            "uk_hq_west",
            (2, 1),
        ),
        (
            "uk_armor_1",
            "armor_div",
            major_nation("uk"),
            "uk_theater_west",
            (3, 1),
        ),
        (
            "canada_infantry_1",
            "infantry_div",
            minor_nation("canada"),
            "uk_theater_west",
            (0, 2),
        ),
        (
            "usa_infantry_1",
            "infantry_div",
            major_nation("usa"),
            "usa_theater_atlantic",
            (1, 5),
        ),
        (
            "germany_infantry_1",
            "infantry_div",
            major_nation("germany"),
            "germany_hq_front",
            (9, 1),
        ),
    ]
    .into_iter()
    .map(
        |(unit_slug, type_slug, owner_nation, node_slug, (column, row))| {
            (
                slug(unit_slug),
                GroundUnitPlacement {
                    unit_type_id: slug(type_slug),
                    owner_nation,
                    command_node_id: slug(node_slug),
                    hex: HexCoord::new(column, row),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            )
        },
    )
    .collect()
}

/// Builds Turn-0 port ships and air wings across all sandbox powers.
fn sandbox_naval_and_air_placements() -> (
    BTreeMap<sim_core::ShipId, PortShipPlacement>,
    BTreeMap<sim_core::AirWingId, AirWingPlacement>,
) {
    let port_ships = [
        (
            "uk_destroyer_1",
            "destroyer",
            major_nation("uk"),
            "uk_theater_west",
            (5, 5),
        ),
        (
            "uk_transport_1",
            "transport",
            major_nation("uk"),
            "uk_theater_west",
            (5, 5),
        ),
        (
            "germany_transport_1",
            "transport",
            major_nation("germany"),
            "germany_theater_west",
            (7, 5),
        ),
    ]
    .into_iter()
    .map(
        |(ship_slug, type_slug, owner_nation, node_slug, (column, row))| {
            (
                slug(ship_slug),
                PortShipPlacement {
                    unit_type_id: slug(type_slug),
                    owner_nation,
                    command_node_id: slug(node_slug),
                    port_hex: HexCoord::new(column, row),
                    hp_bps: 10_000,
                },
            )
        },
    )
    .collect();
    let air_wings = [
        (
            "uk_air_wing_1",
            major_nation("uk"),
            "uk_theater_west",
            (0, 0),
        ),
        (
            "germany_air_wing_1",
            major_nation("germany"),
            "germany_theater_west",
            (11, 0),
        ),
    ]
    .into_iter()
    .map(|(wing_slug, owner_nation, node_slug, (column, row))| {
        (
            slug(wing_slug),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation,
                command_node_id: slug(node_slug),
                airfield_hex: HexCoord::new(column, row),
                strength_bps: 10_000,
            },
        )
    })
    .collect();
    (port_ships, air_wings)
}

/// Builds the complete Turn-0 [`OobSpec`] across all sandbox powers.
fn sandbox_oob() -> OobSpec {
    let (port_ships, air_wings) = sandbox_naval_and_air_placements();
    OobSpec {
        command_nodes: sandbox_command_nodes(),
        ground_units: sandbox_ground_placements(),
        port_ships,
        task_forces: BTreeMap::new(),
        air_wings,
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline national stockpiles and factory rules.
fn sandbox_economy() -> EconomySpec {
    EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                slug("uk"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 120),
                        ("steel", 80),
                        ("aluminum", 40),
                    ]),
                    fuel: 200,
                    manpower: 5_000,
                },
            ),
            (
                slug("usa"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 240),
                        ("steel", 160),
                        ("aluminum", 80),
                    ]),
                    fuel: 400,
                    manpower: 9_000,
                },
            ),
            (
                slug("germany"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 110),
                        ("steel", 100),
                        ("aluminum", 50),
                    ]),
                    fuel: 150,
                    manpower: 6_000,
                },
            ),
        ]),
        factory_rules: FactoryRules {
            ic_per_military_factory: 10,
            input_recipe: material_map(&[("raw_materials", 4), ("steel", 2)]),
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

/// Builds baseline staff cycle and role bindings matching [`sandbox_oob`].
fn sandbox_roles() -> RolesSpec {
    RolesSpec {
        staff_cycle: sandbox_staff_cycle(),
        power_roles: BTreeMap::from([
            (
                slug("uk"),
                build_power_roles(
                    "uk",
                    "uk_high_command",
                    &[
                        ("uk_theater_west_role", "uk_theater_west"),
                        ("uk_theater_reserve_role", "uk_theater_reserve"),
                    ],
                ),
            ),
            (
                slug("usa"),
                build_power_roles(
                    "usa",
                    "usa_high_command",
                    &[("usa_theater_role", "usa_theater_atlantic")],
                ),
            ),
            (
                slug("germany"),
                build_power_roles(
                    "germany",
                    "germany_high_command",
                    &[("germany_theater_role", "germany_theater_west")],
                ),
            ),
        ]),
    }
}

/// Constructs a canonically normalized `12x6` [`ScenarioBundle`] for Cut 9 integration tests.
pub fn campaign_sandbox_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "campaign_and_events_sandbox".to_owned(),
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
        map: sandbox_map(),
        weather: sandbox_weather(),
        factions: sandbox_factions(),
        unit_types: sandbox_unit_types(),
        oob: sandbox_oob(),
        economy: sandbox_economy(),
        tech: sandbox_tech(),
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: sandbox_roles(),
    }
}

/// Validates `bundle`, initializes a [`WorldState`] with `match_seed`, and activates Turn-1
/// `active_power_slug` on `active_side`.
pub fn world_with_active_power(
    bundle: ScenarioBundle,
    match_seed: u64,
    active_side: PlayableSide,
    active_power_slug: &str,
) -> WorldState {
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("custom Cut 9 sandbox bundle must pass canonical scenario validation");
    let mut world = WorldState::from_scenario(bundle, match_seed)
        .expect("custom Cut 9 sandbox bundle must initialize WorldState");
    world
        .advance_turn(1, active_side, slug(active_power_slug))
        .expect("set Turn-1 active_power");
    world
}

/// Validates `bundle`, initializes a [`WorldState`] with `match_seed`, and ensures Turn-1
/// `active_power` is `"uk"`.
pub fn world_with_uk_active(bundle: ScenarioBundle, match_seed: u64) -> WorldState {
    world_with_active_power(bundle, match_seed, PlayableSide::Allies, "uk")
}

/// Initializes a fresh `12x6` [`WorldState`] from [`campaign_sandbox_bundle`] with `match_seed`.
pub fn campaign_sandbox_world(match_seed: u64) -> WorldState {
    world_with_uk_active(campaign_sandbox_bundle(), match_seed)
}

/// Inserts a parameterized major power, capital/secondary hexes, command tree, stockpile, and
/// staff roles into `bundle`.
pub fn add_major_power(bundle: &mut ScenarioBundle, parameters: MajorPowerParameters<'_>) {
    let high_command_slug = format!("{}_high_command", parameters.power_slug);
    let theater_role_slug = format!("{}_theater_role", parameters.power_slug);
    bundle.factions.major_powers.insert(
        slug(parameters.power_slug),
        MajorPowerDef {
            side_id: slug(parameters.side_slug),
            initial_belligerent: parameters.initial_belligerent,
            initial_morale_bps: parameters.initial_morale_bps,
            initial_mobilization_bps: parameters.initial_mobilization_bps,
            capitulation_threshold_bps: parameters.capitulation_threshold_bps,
            capital_hex: parameters.capital_coord,
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(parameters.capital_coord.x, parameters.capital_coord.y),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            weather_zone_id: parameters.weather_zone_slug.map(slug),
            initial_owner: Some(major_nation(parameters.power_slug)),
            city_name: Some(parameters.capital_name.to_owned()),
            victory_points: parameters.capital_victory_points,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    if let Some((secondary_coord, port_level)) = parameters.secondary_hex {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(secondary_coord.x, secondary_coord.y),
            CanonicalHexOverride {
                weather_zone_id: parameters.weather_zone_slug.map(slug),
                initial_owner: Some(major_nation(parameters.power_slug)),
                port_level,
                ..CanonicalHexOverride::default()
            },
        );
    }
    bundle.oob.command_nodes.insert(
        slug(&high_command_slug),
        CommandNodeDef {
            major_power_id: slug(parameters.power_slug),
            parent: None,
            kind: CommandNodeKind::NationalHighCommand,
        },
    );
    bundle.oob.command_nodes.insert(
        slug(parameters.theater_slug),
        CommandNodeDef {
            major_power_id: slug(parameters.power_slug),
            parent: Some(slug(&high_command_slug)),
            kind: CommandNodeKind::TheaterBranchCommand,
        },
    );
    bundle.economy.initial_stockpiles.insert(
        slug(parameters.power_slug),
        NationEconomyInit {
            materials: material_map(&[("raw_materials", 60)]),
            fuel: 100,
            manpower: 4_000,
        },
    );
    bundle.roles.power_roles.insert(
        slug(parameters.power_slug),
        build_power_roles(
            parameters.power_slug,
            &high_command_slug,
            &[(&theater_role_slug, parameters.theater_slug)],
        ),
    );
}

/// Inserts a parameterized pre-aligned minor nation and its capital hex into `bundle`.
pub fn add_aligned_minor(bundle: &mut ScenarioBundle, parameters: AlignedMinorParameters<'_>) {
    bundle.factions.minor_nations.insert(
        slug(parameters.minor_slug),
        MinorNationDef {
            side_id: slug(parameters.side_slug),
            controlling_major_power: Some(slug(parameters.controller_slug)),
            default_command_node_id: Some(slug(parameters.default_command_node_slug)),
            initial_belligerent: parameters.initial_belligerent,
            initial_alignment: None,
            initial_morale_bps: 6_500,
            initial_mobilization_bps: 3_500,
            capitulation_threshold_bps: 2_000,
            capital_hex: parameters.capital_coord,
            spawnable_midgame: false,
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(parameters.capital_coord.x, parameters.capital_coord.y),
        CanonicalHexOverride {
            weather_zone_id: parameters.weather_zone_slug.map(slug),
            initial_owner: Some(minor_nation(parameters.minor_slug)),
            city_name: Some(parameters.city_name.to_owned()),
            victory_points: parameters.victory_points,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Adds belligerent Allied major power `france` owning capital `(4, 3)` and coastal port `(4, 4)`.
pub fn add_allied_france(bundle: &mut ScenarioBundle) {
    add_major_power(
        bundle,
        MajorPowerParameters {
            power_slug: "france",
            side_slug: "allies",
            initial_belligerent: true,
            initial_morale_bps: 7_500,
            initial_mobilization_bps: 5_000,
            capitulation_threshold_bps: 2_000,
            capital_coord: HexCoord::new(4, 3),
            capital_name: "Paris",
            capital_victory_points: 8,
            secondary_hex: Some((HexCoord::new(4, 4), 2)),
            weather_zone_slug: None,
            theater_slug: "france_theater_home",
        },
    );
}

/// Adds Axis major power `italy` owning capital `(8, 4)` and land hex `(8, 3)`.
pub fn add_axis_italy(bundle: &mut ScenarioBundle, initial_belligerent: bool) {
    add_major_power(
        bundle,
        MajorPowerParameters {
            power_slug: "italy",
            side_slug: "axis",
            initial_belligerent,
            initial_morale_bps: 7_000,
            initial_mobilization_bps: 4_500,
            capitulation_threshold_bps: 2_500,
            capital_coord: HexCoord::new(8, 4),
            capital_name: "Rome",
            capital_victory_points: 6,
            secondary_hex: Some((HexCoord::new(8, 3), 0)),
            weather_zone_slug: Some("continental"),
            theater_slug: "italy_theater_med",
        },
    );
}

/// Adds Axis aligned minor `hungary` under `germany` owning capital `(8, 2)`.
pub fn add_axis_minor_hungary(bundle: &mut ScenarioBundle) {
    add_aligned_minor(
        bundle,
        AlignedMinorParameters {
            minor_slug: "hungary",
            side_slug: "axis",
            controller_slug: "germany",
            default_command_node_slug: "germany_theater_west",
            initial_belligerent: true,
            capital_coord: HexCoord::new(8, 2),
            city_name: "Budapest",
            victory_points: 2,
            weather_zone_slug: Some("continental"),
        },
    );
}

/// Adds Axis aligned minor `albania` under `italy` owning capital `(8, 1)`.
pub fn add_italy_minor_albania(bundle: &mut ScenarioBundle, initial_belligerent: bool) {
    add_aligned_minor(
        bundle,
        AlignedMinorParameters {
            minor_slug: "albania",
            side_slug: "axis",
            controller_slug: "italy",
            default_command_node_slug: "italy_theater_med",
            initial_belligerent,
            capital_coord: HexCoord::new(8, 1),
            city_name: "Tirana",
            victory_points: 1,
            weather_zone_slug: Some("continental"),
        },
    );
}

/// Adds pre-war Allied aligned minor `philippines` under `usa` owning capital `(1, 3)`.
pub fn add_usa_minor_philippines(bundle: &mut ScenarioBundle) {
    add_aligned_minor(
        bundle,
        AlignedMinorParameters {
            minor_slug: "philippines",
            side_slug: "allies",
            controller_slug: "usa",
            default_command_node_slug: "usa_theater_atlantic",
            initial_belligerent: false,
            capital_coord: HexCoord::new(1, 3),
            city_name: "Manila",
            victory_points: 2,
            weather_zone_slug: None,
        },
    );
}

/// Adds a second `spawnable_midgame` minor `czech` with capital `(10, 4)` and neutral side.
pub fn add_spawnable_czech(bundle: &mut ScenarioBundle) {
    bundle
        .factions
        .sides
        .insert(slug("neutral_czech"), SideDef::Neutral);
    bundle.factions.minor_nations.insert(
        slug("czech"),
        MinorNationDef {
            side_id: slug("neutral_czech"),
            controlling_major_power: None,
            default_command_node_id: None,
            initial_belligerent: false,
            initial_alignment: None,
            initial_morale_bps: 7_000,
            initial_mobilization_bps: 4_000,
            capitulation_threshold_bps: 2_500,
            capital_hex: HexCoord::new(10, 4),
            spawnable_midgame: true,
        },
    );
}

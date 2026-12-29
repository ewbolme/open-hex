//! Integration tests for deterministic sea convoy route resolution (`resolve_convoy_routes`),
//! diplomatic/port/capitulation gating, weather and port-damage capacity scaling, interdiction
//! loss conservation, canonical multi-route sender capping, and non-chaining same-tick settlement
//! (`G-3`, `INV-1`, `INV-2`, `INV-4`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_allied_france, add_usa_to_uk_convoy, economy_sandbox_bundle, major_nation, material_map,
    minor_nation, sandbox_hex_id, set_power_stockpile, slug,
};
use economy_and_production::{
    CONVOY_WEATHER_CLEAR_BPS, CONVOY_WEATHER_MUD_RAIN_BPS, CONVOY_WEATHER_SNOW_BLIZZARD_BPS,
    CONVOY_WEATHER_STORM_BPS, EconomyErrorCode, PHASE_CONVOY_TRANSFERS, resolve_convoy_routes,
};
use sim_core::{
    ConvoyRouteDef, HexCoord, MAX_JS_SAFE_INT, PlayableSide, Season, SimPhaseId, WeatherState,
    WeatherZoneDef, WorldState, material_amount,
};

/// Diplomatic, port-ownership, or capitulation condition expected to deactivate a convoy route.
enum GateScenario {
    PreWarNeutralSender,
    BelligerentSenderPreWarReceiver,
    EnemyCapturedOriginPort,
    EnemyCapturedDestinationPort,
    UnownedOriginPort,
    UnownedDestinationPort,
    CapitulatedAlignedMinorPort,
    CapitulatedSender,
    CapitulatedReceiver,
}

/// Verifies an active belligerent convoy route transfers materials and fuel accurately while
/// preserving unrelated stockpile fields (`G-3`, `INV-1`).
#[test]
fn resolve_convoy_routes_transfers_payload_on_active_belligerent_route() {
    assert_eq!(PHASE_CONVOY_TRANSFERS, SimPhaseId(200));
    let mut bundle = economy_sandbox_bundle();
    add_usa_to_uk_convoy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 201).expect("convoy world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    set_power_stockpile(
        &mut world,
        "usa",
        material_map(&[("raw_materials", 100), ("steel", 50), ("tungsten", 13)]),
        80,
        9_000,
        35,
        8_500,
    );
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 10)]),
        25,
        5_000,
        20,
        10_000,
    );

    let report = resolve_convoy_routes(&mut world).expect("resolve active convoy");
    assert_eq!(report.routes.len(), 1);
    let route = &report.routes[0];
    assert_eq!(route.route_id, slug("convoy_usa_uk"));
    assert_eq!(route.sender, slug("usa"));
    assert_eq!(route.receiver, slug("uk"));
    assert!(route.active);
    assert_eq!(route.capacity_bps, 10_000);
    assert_eq!(route.interdiction_bps, 0);
    assert_eq!(
        route.shipped_materials,
        material_map(&[("raw_materials", 60), ("steel", 40)])
    );
    assert_eq!(route.delivered_materials, route.shipped_materials);
    assert!(route.lost_materials.is_empty());
    assert_eq!(route.shipped_fuel, 50);
    assert_eq!(route.delivered_fuel, 50);
    assert_eq!(route.lost_fuel, 0);

    let usa = &world.economy().stockpiles["usa"];
    assert_eq!(
        usa.materials,
        material_map(&[("raw_materials", 40), ("steel", 10), ("tungsten", 13)])
    );
    assert_eq!(usa.fuel, 30);
    assert_eq!(usa.manpower, 9_000);
    assert_eq!(usa.available_ic, 35);
    assert_eq!(usa.last_ic_headroom_bps, 8_500);

    let uk = &world.economy().stockpiles["uk"];
    assert_eq!(
        uk.materials,
        material_map(&[("raw_materials", 70), ("steel", 40)])
    );
    assert_eq!(uk.fuel, 75);
    assert_eq!(uk.manpower, 5_000);
    assert_eq!(uk.available_ic, 20);
    assert_eq!(uk.last_ic_headroom_bps, 10_000);
}

/// Verifies pre-war neutral gating (`RSK-121` in both directions), enemy/unowned/capitulated-minor
/// ports, and capitulated endpoints deactivate routes (clearing reported `interdiction_bps` to
/// `0`) with zero mutation (`G-3`, `INV-2`).
#[test]
fn resolve_convoy_routes_deactivates_routes_failing_access_port_or_capitulation_gates() {
    let inactive_scenarios = [
        ("pre-war neutral sender", GateScenario::PreWarNeutralSender),
        (
            "belligerent sender to pre-war neutral receiver",
            GateScenario::BelligerentSenderPreWarReceiver,
        ),
        (
            "enemy captured origin",
            GateScenario::EnemyCapturedOriginPort,
        ),
        (
            "enemy captured destination",
            GateScenario::EnemyCapturedDestinationPort,
        ),
        ("unowned origin port", GateScenario::UnownedOriginPort),
        (
            "unowned destination port",
            GateScenario::UnownedDestinationPort,
        ),
        (
            "capitulated aligned-minor destination port",
            GateScenario::CapitulatedAlignedMinorPort,
        ),
        ("capitulated sender", GateScenario::CapitulatedSender),
        ("capitulated receiver", GateScenario::CapitulatedReceiver),
    ];

    for (label, scenario_kind) in inactive_scenarios {
        let mut bundle = economy_sandbox_bundle();
        if matches!(scenario_kind, GateScenario::BelligerentSenderPreWarReceiver) {
            bundle.economy.convoy_routes.insert(
                slug("convoy_uk_usa"),
                ConvoyRouteDef {
                    sender: slug("uk"),
                    receiver: slug("usa"),
                    origin_port: HexCoord::new(5, 5),
                    dest_port: HexCoord::new(1, 5),
                    sea_zone_path: vec![slug("sz_east"), slug("sz_mid"), slug("sz_west")],
                    materials: material_map(&[("raw_materials", 30)]),
                    fuel: 20,
                },
            );
        } else {
            add_usa_to_uk_convoy(&mut bundle);
        }
        let mut world = WorldState::from_scenario(bundle, 202).expect("gate test world");
        let route_id = if matches!(scenario_kind, GateScenario::BelligerentSenderPreWarReceiver) {
            slug("convoy_uk_usa")
        } else {
            slug("convoy_usa_uk")
        };
        // Pre-seed non-zero interdiction to verify inactive routes always report interdiction_bps == 0.
        world
            .set_convoy_interdiction_bps(&route_id, 2_500)
            .expect("seed non-zero interdiction");
        if !matches!(
            scenario_kind,
            GateScenario::PreWarNeutralSender | GateScenario::BelligerentSenderPreWarReceiver
        ) {
            world
                .set_nation_belligerent_true(&major_nation("usa"))
                .expect("USA enters war");
        }
        match scenario_kind {
            GateScenario::PreWarNeutralSender | GateScenario::BelligerentSenderPreWarReceiver => {}
            GateScenario::EnemyCapturedOriginPort => {
                world
                    .set_hex_owner(sandbox_hex_id(1, 5), Some(major_nation("germany")))
                    .expect("Germany captures origin");
            }
            GateScenario::EnemyCapturedDestinationPort => {
                world
                    .set_hex_owner(sandbox_hex_id(5, 5), Some(major_nation("germany")))
                    .expect("Germany captures destination");
            }
            GateScenario::UnownedOriginPort => {
                world
                    .set_hex_owner(sandbox_hex_id(1, 5), None)
                    .expect("clear origin owner");
            }
            GateScenario::UnownedDestinationPort => {
                world
                    .set_hex_owner(sandbox_hex_id(5, 5), None)
                    .expect("clear destination owner");
            }
            GateScenario::CapitulatedAlignedMinorPort => {
                world
                    .set_hex_owner(sandbox_hex_id(5, 5), Some(minor_nation("canada")))
                    .expect("Canada holds destination port");
                world
                    .capitulate_nation(&minor_nation("canada"))
                    .expect("capitulate Canada");
            }
            GateScenario::CapitulatedSender => {
                world
                    .capitulate_nation(&major_nation("usa"))
                    .expect("capitulate sender");
            }
            GateScenario::CapitulatedReceiver => {
                world
                    .capitulate_nation(&major_nation("uk"))
                    .expect("capitulate receiver");
            }
        }
        let hash_before = world.compute_hash();
        let report = resolve_convoy_routes(&mut world).expect("inactive route must still resolve");
        assert_eq!(report.routes.len(), 1, "{label}");
        let route = &report.routes[0];
        assert!(!route.active, "{label}");
        assert_eq!(route.capacity_bps, 0, "{label}");
        assert_eq!(route.interdiction_bps, 0, "{label}");
        assert!(route.shipped_materials.is_empty(), "{label}");
        assert!(route.delivered_materials.is_empty(), "{label}");
        assert!(route.lost_materials.is_empty(), "{label}");
        assert_eq!(route.shipped_fuel, 0, "{label}");
        assert_eq!(route.delivered_fuel, 0, "{label}");
        assert_eq!(route.lost_fuel, 0, "{label}");
        assert_eq!(world.compute_hash(), hash_before, "{label}");
    }
}

/// Verifies an active aligned minor holding a port endpoint satisfies `can_share_friendly_access`
/// and keeps the convoy route active (`G-3`, `INV-2`).
#[test]
fn resolve_convoy_routes_allows_active_aligned_minor_owned_port() {
    let mut bundle = economy_sandbox_bundle();
    add_usa_to_uk_convoy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 203).expect("minor port world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    world
        .set_hex_owner(sandbox_hex_id(5, 5), Some(minor_nation("canada")))
        .expect("Canada owns UK destination port");

    let report = resolve_convoy_routes(&mut world).expect("minor port convoy must succeed");
    assert!(report.routes[0].active);
    assert_eq!(report.routes[0].delivered_fuel, 50);
}

/// Verifies all four `WeatherState` multipliers across distinct origin-port, destination-port,
/// and sea-zone weather zones (taking the worst `min`, not product) plus empty intermediate sea
/// zones defaulting to `CONVOY_WEATHER_CLEAR_BPS` (`G-3`, `INV-1`).
#[test]
fn resolve_convoy_routes_applies_worst_weather_across_distinct_zones_and_empty_sea_zone() {
    assert_eq!(CONVOY_WEATHER_CLEAR_BPS, 10_000);
    assert_eq!(CONVOY_WEATHER_MUD_RAIN_BPS, 9_000);
    assert_eq!(CONVOY_WEATHER_SNOW_BLIZZARD_BPS, 7_500);
    assert_eq!(CONVOY_WEATHER_STORM_BPS, 5_000);

    let transitions = BTreeMap::from([
        (Season::Spring, [5_000, 3_000, 1_000, 1_000]),
        (Season::Summer, [7_000, 2_000, 0, 1_000]),
        (Season::Autumn, [4_000, 4_000, 1_000, 1_000]),
        (Season::Winter, [2_000, 2_000, 4_000, 2_000]),
    ]);
    let weather_cases = [
        ("all clear", &[][..], 10_000_u16, 60_i64, 50_i64),
        (
            "sea zone MudRain",
            &[("atlantic", WeatherState::MudRain)][..],
            9_000_u16,
            54_i64,
            45_i64,
        ),
        (
            "origin port SnowBlizzard",
            &[("temperate", WeatherState::SnowBlizzard)][..],
            7_500_u16,
            45_i64,
            37_i64,
        ),
        (
            "destination port Storm and sea MudRain takes worst min 5_000 not product 4_500",
            &[
                ("atlantic", WeatherState::MudRain),
                ("north_sea", WeatherState::RoughSeasStorm),
            ][..],
            5_000_u16,
            30_i64,
            25_i64,
        ),
    ];

    for (label, zone_overrides, expected_capacity_bps, expected_raw, expected_fuel) in weather_cases
    {
        let mut bundle = economy_sandbox_bundle();
        add_usa_to_uk_convoy(&mut bundle);
        bundle.weather.zones.insert(
            slug("north_sea"),
            WeatherZoneDef {
                name: "North Sea".to_owned(),
                initial_weather: WeatherState::Clear,
                transitions: transitions.clone(),
            },
        );
        bundle
            .map
            .hex_overrides
            .get_mut(&sandbox_hex_id(5, 5))
            .expect("UK destination port")
            .weather_zone_id = Some(slug("north_sea"));

        let mut world = WorldState::from_scenario(bundle, 204).expect("weather convoy world");
        world
            .set_nation_belligerent_true(&major_nation("usa"))
            .expect("USA enters war");
        for &(zone_slug, state) in zone_overrides {
            world
                .set_weather_zone_state(&slug(zone_slug), state)
                .expect("set weather zone");
        }

        let report = resolve_convoy_routes(&mut world).expect("weather convoy resolution");
        let route = &report.routes[0];
        assert!(route.active, "{label}");
        assert_eq!(route.capacity_bps, expected_capacity_bps, "{label}");
        assert_eq!(
            material_amount(&route.delivered_materials, &slug("raw_materials")),
            expected_raw,
            "{label}"
        );
        assert_eq!(route.delivered_fuel, expected_fuel, "{label}");
    }

    // Route crossing `sz_empty_lane` (zero sea hexes on map) defaults that zone to Clear (10_000).
    let mut empty_lane_bundle = economy_sandbox_bundle();
    empty_lane_bundle.economy.convoy_routes.insert(
        slug("convoy_empty_lane"),
        ConvoyRouteDef {
            sender: slug("usa"),
            receiver: slug("uk"),
            origin_port: HexCoord::new(1, 5),
            dest_port: HexCoord::new(5, 5),
            sea_zone_path: vec![slug("sz_west"), slug("sz_empty_lane"), slug("sz_east")],
            materials: material_map(&[("raw_materials", 40)]),
            fuel: 20,
        },
    );
    let mut world = WorldState::from_scenario(empty_lane_bundle, 205).expect("empty lane world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    let report = resolve_convoy_routes(&mut world).expect("empty lane convoy resolution");
    assert!(report.routes[0].active);
    assert_eq!(report.routes[0].capacity_bps, CONVOY_WEATHER_CLEAR_BPS);
    assert_eq!(report.routes[0].delivered_fuel, 20);
}

/// Verifies port `infra_damage` (testing both `origin < dest`, `origin > dest`, and `> 100`
/// saturation) combines with weather and `convoy_interdiction_bps` with exact `delivered + lost
/// == shipped` conservation (`G-3`, `INV-4`).
#[test]
fn resolve_convoy_routes_combines_port_damage_and_interdiction_with_conservation() {
    let mut bundle = economy_sandbox_bundle();
    add_usa_to_uk_convoy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 206).expect("damage interdiction world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    // Origin damaged 20% (8_000 bps), dest damaged 40% (6_000 bps) -> port_factor = 6_000.
    // Atlantic MudRain (9_000 bps) -> capacity_bps = 5_400; interdiction = 3_333 bps.
    world
        .set_hex_infra_damage(sandbox_hex_id(1, 5), 20)
        .expect("damage origin port");
    world
        .set_hex_infra_damage(sandbox_hex_id(5, 5), 40)
        .expect("damage destination port");
    world
        .set_weather_zone_state(&slug("atlantic"), WeatherState::MudRain)
        .expect("set MudRain");
    world
        .set_convoy_interdiction_bps(&slug("convoy_usa_uk"), 3_333)
        .expect("set interdiction");

    let report = resolve_convoy_routes(&mut world).expect("resolve damaged interdicted convoy");
    let route = &report.routes[0];
    assert_eq!(route.capacity_bps, 5_400);
    assert_eq!(route.interdiction_bps, 3_333);
    assert_eq!(
        route.shipped_materials,
        material_map(&[("raw_materials", 32), ("steel", 21)])
    );
    assert_eq!(
        route.delivered_materials,
        material_map(&[("raw_materials", 21), ("steel", 14)])
    );
    assert_eq!(
        route.lost_materials,
        material_map(&[("raw_materials", 11), ("steel", 7)])
    );
    assert_eq!(route.shipped_fuel, 27);
    assert_eq!(route.delivered_fuel, 18);
    assert_eq!(route.lost_fuel, 9);

    // Reverse port damage asymmetry (`origin_damage 60 > dest_damage 20`) -> port_factor = 4_000.
    // Route payload is 60 raw_materials, 40 steel, 50 fuel -> 24 raw_materials, 16 steel, 20 fuel.
    let usa_before_total_loss = world.economy().stockpiles["usa"].clone();
    let uk_before_total_loss = world.economy().stockpiles["uk"].clone();
    world
        .set_weather_zone_state(&slug("atlantic"), WeatherState::Clear)
        .expect("clear Atlantic weather");
    world
        .set_convoy_interdiction_bps(&slug("convoy_usa_uk"), 10_000)
        .expect("set total interdiction");
    world
        .set_hex_infra_damage(sandbox_hex_id(1, 5), 60)
        .expect("heavily damage origin port");
    world
        .set_hex_infra_damage(sandbox_hex_id(5, 5), 20)
        .expect("lightly damage destination port");
    let total_loss_report =
        resolve_convoy_routes(&mut world).expect("resolve totally interdicted convoy");
    let sunk = &total_loss_report.routes[0];
    let expected_sunk_materials = material_map(&[("raw_materials", 24), ("steel", 16)]);
    assert_eq!(sunk.capacity_bps, 4_000);
    assert_eq!(sunk.interdiction_bps, 10_000);
    assert_eq!(sunk.shipped_materials, expected_sunk_materials);
    assert_eq!(sunk.shipped_fuel, 20);
    assert!(sunk.delivered_materials.is_empty());
    assert_eq!(sunk.lost_materials, expected_sunk_materials);
    assert_eq!(sunk.delivered_fuel, 0);
    assert_eq!(sunk.lost_fuel, 20);
    let usa_after_total_loss = &world.economy().stockpiles["usa"];
    assert_eq!(
        material_amount(&usa_after_total_loss.materials, &slug("raw_materials")),
        material_amount(&usa_before_total_loss.materials, &slug("raw_materials")) - 24
    );
    assert_eq!(
        material_amount(&usa_after_total_loss.materials, &slug("steel")),
        material_amount(&usa_before_total_loss.materials, &slug("steel")) - 16
    );
    assert_eq!(usa_after_total_loss.fuel, usa_before_total_loss.fuel - 20);
    assert_eq!(world.economy().stockpiles["uk"], uk_before_total_loss);

    // Saturated port damage (`infra_damage = 150 > MAX_INFRA_DAMAGE`) clamps capacity_bps to 0.
    world
        .set_hex_infra_damage(sandbox_hex_id(1, 5), 150)
        .expect("saturate origin port damage");
    let saturated_report =
        resolve_convoy_routes(&mut world).expect("resolve saturated port damage convoy");
    assert!(saturated_report.routes[0].active);
    assert_eq!(saturated_report.routes[0].capacity_bps, 0);
    assert!(saturated_report.routes[0].shipped_materials.is_empty());
    assert_eq!(saturated_report.routes[0].shipped_fuel, 0);
}

/// Verifies multi-route sender stockpile capping executes strictly in ascending `ConvoyRouteId`
/// order with zero negative balances and zero same-tick `A -> B -> C` relay (`G-3`, `INV-1`,
/// `INV-4`).
#[test]
fn resolve_convoy_routes_caps_sender_in_canonical_order_without_chaining() {
    let mut bundle = economy_sandbox_bundle();
    add_allied_france(&mut bundle);
    bundle.economy.convoy_routes = BTreeMap::from([
        (
            slug("convoy_1_usa_to_uk"),
            ConvoyRouteDef {
                sender: slug("usa"),
                receiver: slug("uk"),
                origin_port: HexCoord::new(1, 5),
                dest_port: HexCoord::new(5, 5),
                sea_zone_path: vec![slug("sz_west"), slug("sz_mid"), slug("sz_east")],
                materials: material_map(&[("steel", 30)]),
                fuel: 40,
            },
        ),
        (
            slug("convoy_2_usa_to_france"),
            ConvoyRouteDef {
                sender: slug("usa"),
                receiver: slug("france"),
                origin_port: HexCoord::new(1, 5),
                dest_port: HexCoord::new(4, 4),
                sea_zone_path: vec![slug("sz_west"), slug("sz_mid"), slug("sz_east")],
                materials: material_map(&[("steel", 30)]),
                fuel: 40,
            },
        ),
        (
            slug("convoy_3_uk_to_france"),
            ConvoyRouteDef {
                sender: slug("uk"),
                receiver: slug("france"),
                origin_port: HexCoord::new(5, 5),
                dest_port: HexCoord::new(4, 4),
                sea_zone_path: vec![slug("sz_east")],
                materials: material_map(&[("steel", 25)]),
                fuel: 20,
            },
        ),
    ]);
    let mut world = WorldState::from_scenario(bundle, 207).expect("multi-route world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    set_power_stockpile(
        &mut world,
        "usa",
        material_map(&[("steel", 45)]),
        50,
        9_000,
        0,
        0,
    );
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 5, 5_000, 0, 0);
    set_power_stockpile(&mut world, "france", BTreeMap::new(), 0, 4_000, 0, 0);

    let report = resolve_convoy_routes(&mut world).expect("resolve multi-route convoys");
    let route_ids: Vec<&str> = report
        .routes
        .iter()
        .map(|entry| entry.route_id.as_str())
        .collect();
    assert_eq!(
        route_ids,
        vec![
            "convoy_1_usa_to_uk",
            "convoy_2_usa_to_france",
            "convoy_3_uk_to_france"
        ]
    );
    assert_eq!(
        material_amount(&report.routes[0].delivered_materials, &slug("steel")),
        30
    );
    assert_eq!(report.routes[0].delivered_fuel, 40);
    assert_eq!(
        material_amount(&report.routes[1].delivered_materials, &slug("steel")),
        15
    );
    assert_eq!(report.routes[1].delivered_fuel, 10);
    assert_eq!(
        material_amount(&report.routes[2].shipped_materials, &slug("steel")),
        0
    );
    assert_eq!(report.routes[2].shipped_fuel, 5);

    assert!(world.economy().stockpiles["usa"].materials.is_empty());
    assert_eq!(world.economy().stockpiles["usa"].fuel, 0);
    assert_eq!(
        world.economy().stockpiles["uk"].materials,
        material_map(&[("steel", 30)])
    );
    assert_eq!(world.economy().stockpiles["uk"].fuel, 40);
    assert_eq!(
        world.economy().stockpiles["france"].materials,
        material_map(&[("steel", 15)])
    );
    assert_eq!(world.economy().stockpiles["france"].fuel, 15);
}

/// Verifies receiver stockpile storage saturates at `MAX_JS_SAFE_INT` while `ConvoyRouteOutcome`
/// records pre-clamp `delivered_*` amounts conserving `delivered + lost == shipped` (`G-3`,
/// `INV-4`).
#[test]
fn resolve_convoy_routes_saturates_receiver_while_preserving_pre_clamp_conservation() {
    let mut bundle = economy_sandbox_bundle();
    add_usa_to_uk_convoy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 208).expect("saturation convoy world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    world
        .set_convoy_interdiction_bps(&slug("convoy_usa_uk"), 2_000)
        .expect("20% interdiction");
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", MAX_JS_SAFE_INT - 3)]),
        MAX_JS_SAFE_INT - 2,
        5_000,
        0,
        0,
    );

    let report = resolve_convoy_routes(&mut world).expect("saturated convoy resolution");
    let route = &report.routes[0];
    assert_eq!(
        material_amount(&route.shipped_materials, &slug("raw_materials")),
        60
    );
    assert_eq!(
        material_amount(&route.delivered_materials, &slug("raw_materials")),
        48
    );
    assert_eq!(
        material_amount(&route.lost_materials, &slug("raw_materials")),
        12
    );
    assert_eq!(route.shipped_fuel, 50);
    assert_eq!(route.delivered_fuel, 40);
    assert_eq!(route.lost_fuel, 10);

    let uk = &world.economy().stockpiles["uk"];
    assert_eq!(
        material_amount(&uk.materials, &slug("raw_materials")),
        MAX_JS_SAFE_INT
    );
    assert_eq!(uk.fuel, MAX_JS_SAFE_INT);
}

/// Verifies `resolve_convoy_routes` fails closed with `MatchEnded` and zero mutation once a
/// campaign victor has been declared (`G-3`, `INV-2`).
#[test]
fn resolve_convoy_routes_fails_closed_after_victory_with_zero_mutation() {
    let mut bundle = economy_sandbox_bundle();
    add_usa_to_uk_convoy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 209).expect("ended match convoy world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    world
        .set_victor(PlayableSide::Axis)
        .expect("declare Axis victor");
    let hash_before = world.compute_hash();

    let error =
        resolve_convoy_routes(&mut world).expect_err("ended match convoy must return MatchEnded");
    assert_eq!(error.code, EconomyErrorCode::MatchEnded);
    assert_eq!(world.compute_hash(), hash_before);
}

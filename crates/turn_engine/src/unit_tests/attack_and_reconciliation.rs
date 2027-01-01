//! Crate-internal unit tests for deliberate `AttackHex` read-only pre-checks, error-path
//! unconditional `combat_support` teardown, and `reconcile_captured_facilities` (`owner.is_none()`
//! skip and deduplicated ascending `HexId` order) (`G-3`, `G-7`, `INV-4`, `INV-6`).

use std::collections::{BTreeMap, BTreeSet};

use fog_of_war::FowErrorCode;
use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    GroundUnitPlacement, MapBundle, NationEconomyInit, OobSpec, RolesSpec,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, AirWingTypeDef, BPS_SCALE, CANONICAL_HASH_VERSION,
    CalendarSpec, CommandNodeId, CommandNodeKind, DomainEvent, EventsSpec, FactoryRules,
    GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef, NationId, NavalShipClass, NavalShipTypeDef,
    PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION,
    ScenarioBundle, ScenarioMeta, SeaZoneDef, Season, ShipRecord, SideDef, StaffStageDef,
    StaffStagePhase, TaskForceState, TechSpec, TerrainType, UnitTypesSpec, VeterancyXp,
    WeatherSpec, WeatherState, WeatherZoneDef, WorldState,
};

use crate::{execute_attack_hex_step, precheck_attack_hex_inputs, reconcile_captured_facilities};

/// Parses a validated test slug into `Identifier`.
fn slug<Identifier>(raw_slug: &str) -> Identifier
where
    Identifier: std::str::FromStr,
    Identifier::Err: std::fmt::Debug,
{
    raw_slug.parse().expect("valid unit test slug")
}

/// Computes a row-major [`HexId`] on the compact `6x2` unit test map.
const fn compact_hex_id(column: u16, row: u16) -> HexId {
    HexId((row as u32) * 6 + (column as u32))
}

/// Builds canonical role bindings for one major power on the compact unit test map.
fn compact_power_roles(
    prefix: &str,
    high_command_slug: &str,
    theater_slug: &str,
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = slug(high_command_slug);
    BTreeMap::from([
        (
            slug::<RoleId>(&format!("{prefix}_civilian")),
            RoleBindingDef {
                archetype: RoleArchetype::CivilianLeadership,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug::<RoleId>(&format!("{prefix}_intelligence")),
            RoleBindingDef {
                archetype: RoleArchetype::IntelligenceOffice,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug::<RoleId>(&format!("{prefix}_high_command")),
            RoleBindingDef {
                archetype: RoleArchetype::HighCommand,
                command_node_id: high_command_id,
            },
        ),
        (
            slug::<RoleId>(&format!("{prefix}_theater")),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: slug(theater_slug),
            },
        ),
    ])
}

/// Builds the `6x2` land-and-channel [`MapBundle`] for crate-internal unit tests.
fn compact_unit_map(uk: &NationId, germany: &NationId) -> MapBundle {
    let mut hex_overrides = BTreeMap::from([
        (
            compact_hex_id(0, 0),
            CanonicalHexOverride {
                initial_owner: Some(uk.clone()),
                city_name: Some("London".to_owned()),
                airfield_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            compact_hex_id(2, 0),
            CanonicalHexOverride {
                initial_owner: Some(uk.clone()),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            compact_hex_id(2, 1),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Coastal),
                sea_zone_id: Some(slug("sz_channel")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            compact_hex_id(5, 0),
            CanonicalHexOverride {
                initial_owner: Some(germany.clone()),
                city_name: Some("Berlin".to_owned()),
                airfield_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
    ]);
    for (column, row) in [(3, 0), (4, 1)] {
        hex_overrides.insert(
            compact_hex_id(column, row),
            CanonicalHexOverride {
                initial_owner: Some(germany.clone()),
                airfield_level: 1,
                ..CanonicalHexOverride::default()
            },
        );
    }
    MapBundle {
        width: 6,
        height: 2,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones: BTreeMap::from([(
            slug("sz_channel"),
            SeaZoneDef {
                name: "Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::new(),
            },
        )]),
        hex_overrides,
    }
}

/// Builds the two-side (`uk` vs `germany`) [`FactionsSpec`] for crate-internal unit tests.
fn compact_unit_factions() -> FactionsSpec {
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
        ]),
        major_powers: BTreeMap::from([
            (
                slug("uk"),
                MajorPowerDef {
                    side_id: slug("allies"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 5_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(0, 0),
                },
            ),
            (
                slug("germany"),
                MajorPowerDef {
                    side_id: slug("axis"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 5_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(5, 0),
                },
            ),
        ]),
        minor_nations: BTreeMap::new(),
    }
}

/// Builds minimal ground, naval, and air unit types for crate-internal unit tests.
fn compact_unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: BTreeMap::from([(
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
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        )]),
        naval: BTreeMap::from([(
            slug("destroyer"),
            NavalShipTypeDef {
                max_hp: 100,
                surface_attack: 14,
                anti_air: 8,
                asw: 12,
                armor: 6,
                speed_knots: 6,
                range_hexes: 8,
                sensor_range: 1,
                fuel_use: 2,
                ship_class: NavalShipClass::Surface,
                amphibious_capacity: 0,
                ic_cost: 60,
                manpower_cost: 300,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        )]),
        air: BTreeMap::from([(
            slug("fighter_wing"),
            AirWingTypeDef {
                max_strength: 100,
                air_attack: 18,
                ground_attack: 8,
                naval_attack: 6,
                strategic_bombing: 4,
                defense: 14,
                range_hexes: 5,
                sensor_range: 1,
                fuel_use: 2,
                ic_cost: 50,
                manpower_cost: 200,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        )]),
    }
}

/// Builds command nodes, front-line units, and air wings for crate-internal unit tests.
fn compact_unit_oob(uk: &NationId, germany: &NationId) -> OobSpec {
    let command_nodes = [
        ("uk_high", "uk", None, CommandNodeKind::NationalHighCommand),
        (
            "uk_theater",
            "uk",
            Some("uk_high"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "germany_high",
            "germany",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "germany_theater",
            "germany",
            Some("germany_high"),
            CommandNodeKind::TheaterBranchCommand,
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
    .collect();
    let ground_units = [
        ("uk_attacker", uk.clone(), "uk_theater", HexCoord::new(2, 0)),
        (
            "germany_defender",
            germany.clone(),
            "germany_theater",
            HexCoord::new(3, 0),
        ),
    ]
    .into_iter()
    .map(|(unit_slug, owner_nation, command_slug, hex)| {
        (
            slug(unit_slug),
            GroundUnitPlacement {
                unit_type_id: slug("infantry_div"),
                owner_nation,
                command_node_id: slug(command_slug),
                hex,
                strength_bps: BPS_SCALE,
                experience_bps: 0,
            },
        )
    })
    .collect();
    let air_wings = [
        ("uk_cas_wing", uk.clone(), "uk_theater", HexCoord::new(0, 0)),
        (
            "germany_airfield_wing_first",
            germany.clone(),
            "germany_theater",
            HexCoord::new(3, 0),
        ),
        (
            "germany_airfield_wing_second",
            germany.clone(),
            "germany_theater",
            HexCoord::new(4, 1),
        ),
    ]
    .into_iter()
    .map(|(wing_slug, owner_nation, command_slug, airfield_hex)| {
        (
            slug(wing_slug),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation,
                command_node_id: slug(command_slug),
                airfield_hex,
                strength_bps: BPS_SCALE,
            },
        )
    })
    .collect();
    OobSpec {
        command_nodes,
        ground_units,
        port_ships: BTreeMap::new(),
        task_forces: BTreeMap::new(),
        air_wings,
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds a compact `6x2` world with adjacent UK/Germany front hexes, airfields, and a sea hex.
pub(super) fn compact_unit_test_world(match_seed: u64) -> WorldState {
    let uk = NationId::Major { id: slug("uk") };
    let germany = NationId::Major {
        id: slug("germany"),
    };
    let clear_transitions = BTreeMap::from([
        (Season::Spring, [10_000, 0, 0, 0]),
        (Season::Summer, [10_000, 0, 0, 0]),
        (Season::Autumn, [10_000, 0, 0, 0]),
        (Season::Winter, [10_000, 0, 0, 0]),
    ]);
    let bundle = ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "turn_engine_unit_compact".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 8,
            },
        },
        map: compact_unit_map(&uk, &germany),
        weather: WeatherSpec {
            zones: BTreeMap::from([(
                slug("temperate"),
                WeatherZoneDef {
                    name: "Temperate".to_owned(),
                    initial_weather: WeatherState::Clear,
                    transitions: clear_transitions,
                },
            )]),
        },
        factions: compact_unit_factions(),
        unit_types: compact_unit_types(),
        oob: compact_unit_oob(&uk, &germany),
        economy: EconomySpec {
            initial_stockpiles: ["uk", "germany"]
                .into_iter()
                .map(|power_slug| {
                    (
                        slug(power_slug),
                        NationEconomyInit {
                            materials: BTreeMap::new(),
                            fuel: 100,
                            manpower: 2_000,
                        },
                    )
                })
                .collect(),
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
            staff_cycle: vec![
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
            ],
            power_roles: BTreeMap::from([
                (
                    slug("uk"),
                    compact_power_roles("uk", "uk_high", "uk_theater"),
                ),
                (
                    slug("germany"),
                    compact_power_roles("germany", "germany_high", "germany_theater"),
                ),
            ]),
        },
    };
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("compact unit test bundle must pass canonical validation");
    WorldState::from_scenario(bundle, match_seed).expect("compact unit test world")
}

/// Verifies `precheck_attack_hex_inputs` accepts valid combatants and rejects out-of-bounds
/// targets, missing attackers, and unoccupied target hexes with `FowErrorCode::SimCoreError`
/// (`G-3`, `G-7`, `INV-6`).
#[test]
fn precheck_attack_hex_inputs_validates_read_only_combatant_preconditions() {
    let world = compact_unit_test_world(701);
    let expected_target_id = world.hex_id(HexCoord::new(3, 0)).expect("target hex id");

    assert_eq!(
        precheck_attack_hex_inputs(&world, &slug("uk_attacker"), HexCoord::new(3, 0))
            .expect("valid AttackHex pre-check must succeed"),
        expected_target_id
    );

    let invalid_cases = [
        ("out_of_bounds_target", "uk_attacker", HexCoord::new(99, 99)),
        ("missing_attacker", "missing_unit", HexCoord::new(3, 0)),
        ("unoccupied_target_hex", "uk_attacker", HexCoord::new(1, 0)),
    ];
    for (case_label, attacker_slug, target_coordinate) in invalid_cases {
        let error = precheck_attack_hex_inputs(&world, &slug(attacker_slug), target_coordinate)
            .expect_err(case_label);
        assert_eq!(error.code, FowErrorCode::SimCoreError, "{case_label}");
    }
}

/// Verifies `execute_attack_hex_step` unconditionally clears `turn_meta.combat_support` when
/// `resolve_ground_attack_support` succeeds and sets `combat_support` before
/// `execute_ground_action` returns `GroundErrorCode::PreconditionFailed` (`G-3`, `INV-6`).
#[test]
fn execute_attack_hex_step_clears_combat_support_on_post_support_ground_error() {
    let base_world = compact_unit_test_world(702);
    let target_hex_id = base_world.hex_id(HexCoord::new(3, 0)).expect("target");
    let sea_hex_id = base_world.hex_id(HexCoord::new(2, 1)).expect("sea");
    let mut dynamic = base_world.to_dynamic_state();
    // Mark attacker already acted so resolve_ground_attack_support commits CAS + bombardment
    // before execute_ground_action fails with GroundErrorCode::PreconditionFailed.
    dynamic
        .entities
        .ground_units
        .get_mut("uk_attacker")
        .expect("uk_attacker")
        .has_acted = true;
    dynamic
        .entities
        .air_wings
        .get_mut("uk_cas_wing")
        .expect("uk_cas_wing")
        .directive = Some(ActiveAirDirective {
        directive: ActiveAirDirectiveKind::CloseAirSupport,
        target_hex: target_hex_id,
        radius_hexes: 1,
    });
    dynamic.entities.task_forces.insert(
        slug("uk_bombardment_task_force"),
        TaskForceState {
            owner_nation: NationId::Major { id: slug("uk") },
            command_node_id: slug("uk_theater"),
            sea_hex: sea_hex_id,
            ships: BTreeMap::from([(
                slug("uk_destroyer"),
                ShipRecord {
                    unit_type_id: slug("destroyer"),
                    owner_nation: NationId::Major { id: slug("uk") },
                    hp_bps: BPS_SCALE,
                    veterancy: VeterancyXp::ZERO,
                    refit_tier: 0,
                },
            )]),
            embarked_ground_units: BTreeSet::new(),
            movement_points_remaining: 6,
            has_acted: false,
            convoy_mission: None,
        },
    );
    let mut world = WorldState::from_checkpoint(base_world.static_scenario().clone(), dynamic)
        .expect("checkpoint");

    let error = execute_attack_hex_step(&mut world, &slug("uk_attacker"), HexCoord::new(3, 0))
        .expect_err("spent attacker must fail execute_ground_action");
    assert_eq!(error.code, FowErrorCode::SimCoreError);
    assert!(
        world.turn_meta().combat_support.is_none(),
        "combat_support must be unconditionally cleared even when execute_ground_action fails"
    );
}

/// Verifies `reconcile_captured_facilities` skips facility hexes whose live owner is `None`
/// cleanly without returning an error (`G-3`, `INV-4`).
#[test]
fn reconcile_captured_facilities_skips_unowned_hex_without_error() {
    let mut world = compact_unit_test_world(703);
    let uk = NationId::Major { id: slug("uk") };
    let germany = NationId::Major {
        id: slug("germany"),
    };
    let hex_3_0 = world.hex_id(HexCoord::new(3, 0)).expect("(3, 0)");

    world
        .set_hex_owner(hex_3_0, None)
        .expect("clear owner on (3, 0)");
    let unowned_events = vec![DomainEvent::HexCaptured {
        hex: HexCoord::new(3, 0),
        old_owner: Some(germany),
        new_owner: uk,
        has_port: false,
        has_airfield: true,
    }];
    let skipped = reconcile_captured_facilities(&mut world, &unowned_events)
        .expect("owner.is_none() facility hex must skip without error");
    assert!(skipped.is_empty());
}

/// Verifies `reconcile_captured_facilities` deduplicates repeated `HexCaptured` events and
/// reconciles captured facilities in strictly ascending `HexId` order (`G-3`, `INV-4`).
#[test]
fn reconcile_captured_facilities_deduplicates_in_ascending_hex_id_order() {
    let mut world = compact_unit_test_world(704);
    let uk = NationId::Major { id: slug("uk") };
    let germany = NationId::Major {
        id: slug("germany"),
    };
    let hex_3_0 = world.hex_id(HexCoord::new(3, 0)).expect("(3, 0)");
    let hex_4_1 = world.hex_id(HexCoord::new(4, 1)).expect("(4, 1)");
    world
        .set_hex_owner(hex_3_0, Some(uk.clone()))
        .expect("UK owns (3, 0)");
    world
        .set_hex_owner(hex_4_1, Some(uk.clone()))
        .expect("UK owns (4, 1)");

    let events = vec![
        DomainEvent::HexCaptured {
            hex: HexCoord::new(4, 1),
            old_owner: Some(germany.clone()),
            new_owner: uk.clone(),
            has_port: false,
            has_airfield: true,
        },
        DomainEvent::HexCaptured {
            hex: HexCoord::new(3, 0),
            old_owner: Some(germany.clone()),
            new_owner: uk.clone(),
            has_port: false,
            has_airfield: true,
        },
        DomainEvent::HexCaptured {
            hex: HexCoord::new(4, 1),
            old_owner: Some(germany),
            new_owner: uk,
            has_port: false,
            has_airfield: true,
        },
    ];
    let reconciled =
        reconcile_captured_facilities(&mut world, &events).expect("reconcile captured airfields");
    let reconciled_hexes: Vec<HexCoord> = reconciled
        .iter()
        .filter_map(|annotated| match annotated.event {
            DomainEvent::FacilityReconciled { hex, .. } => Some(hex),
            _ => None,
        })
        .collect();
    assert_eq!(
        reconciled_hexes,
        vec![HexCoord::new(3, 0), HexCoord::new(4, 1)],
        "captured facilities must reconcile once each in ascending HexId order"
    );
}

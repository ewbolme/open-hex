//! Crate-internal white-box unit tests proving pre-mutation [`FowErrorCode::IntegerOverflow`]
//! fail-closed guards across all six [`FowSession`] mutators, [`ReplayObserverSession`],
//! standalone [`FowTracker`], and poison-safe `Mutex<FowTracker>` recovery (`§2.4 #6`, `INV-5`,
//! `RSK-123`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use scenario_schema::{
    CANONICAL_HASH_VERSION, CalendarSpec, CanonicalHexOverride, CommandNodeDef, CommandNodeId,
    CommandNodeKind, EconomySpec, EventsSpec, FactionsSpec, FactoryRules, GroundUnitPlacement,
    GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef, MapBundle, MaterialId, NationEconomyInit,
    NationId, OobSpec, PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId,
    RolesSpec, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, Season, SideDef, SideId,
    StaffStageDef, StaffStagePhase, TechSpec, TechTierModifiers, TechTrackDef, TerrainType,
    UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef,
};
use sim_core::{GroundAction, MAX_JS_SAFE_INT, StaticScenario, TurnAction, WorldState};

use crate::error::{ApplyActionError, FowErrorCode, ValidationError};
use crate::session::FowSession;
use crate::tracker::{FowTracker, ReplayObserverSession, lock_tracker};
use crate::validation::{DomainActionValidator, ValidationView};

/// Minimal test validator accepting all actions to isolate overflow pre-checks.
struct AcceptAllValidator;

impl DomainActionValidator for AcceptAllValidator {
    fn validate(
        &self,
        _view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Parses a validated scenario identifier from a string literal in tests.
fn parse_id<T>(raw: &str) -> T
where
    T: std::str::FromStr,
    T::Err: std::fmt::Debug,
{
    raw.parse().expect("valid test slug")
}

/// Builds the `4x4` map and temperate weather definitions for white-box overflow scenarios.
fn build_overflow_map_and_weather() -> (MapBundle, WeatherSpec) {
    let uk_nation = NationId::Major { id: parse_id("uk") };
    let germany_nation = NationId::Major {
        id: parse_id("germany"),
    };
    let hex_overrides = BTreeMap::from([
        (
            HexId(0),
            CanonicalHexOverride {
                initial_owner: Some(uk_nation),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexId(15),
            CanonicalHexOverride {
                initial_owner: Some(germany_nation),
                ..CanonicalHexOverride::default()
            },
        ),
    ]);
    let map = MapBundle {
        width: 4,
        height: 4,
        default_terrain: TerrainType::Plains,
        default_weather_zone: parse_id("temperate"),
        default_sea_zone_id: None,
        sea_zones: BTreeMap::new(),
        hex_overrides,
    };
    let weather_transitions = BTreeMap::from([
        (Season::Spring, [10_000, 0, 0, 0]),
        (Season::Summer, [10_000, 0, 0, 0]),
        (Season::Autumn, [10_000, 0, 0, 0]),
        (Season::Winter, [10_000, 0, 0, 0]),
    ]);
    let weather = WeatherSpec {
        zones: BTreeMap::from([(
            parse_id("temperate"),
            WeatherZoneDef {
                name: "Temperate".to_owned(),
                initial_weather: WeatherState::Clear,
                transitions: weather_transitions,
            },
        )]),
    };
    (map, weather)
}

/// Builds the two-power `allies`/`axis` faction configuration for white-box overflow tests.
fn build_overflow_factions() -> FactionsSpec {
    FactionsSpec {
        sides: BTreeMap::from([
            (
                parse_id("allies"),
                SideDef::Playable {
                    side: PlayableSide::Allies,
                },
            ),
            (
                parse_id("axis"),
                SideDef::Playable {
                    side: PlayableSide::Axis,
                },
            ),
        ]),
        major_powers: BTreeMap::from([
            (
                parse_id("uk"),
                MajorPowerDef {
                    side_id: parse_id("allies"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 6_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(0, 0),
                },
            ),
            (
                parse_id("germany"),
                MajorPowerDef {
                    side_id: parse_id("axis"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 6_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(3, 3),
                },
            ),
        ]),
        minor_nations: BTreeMap::new(),
    }
}

/// Builds minimal infantry unit templates, command hierarchy, and starting OOB.
fn build_overflow_unit_types_and_oob() -> (UnitTypesSpec, OobSpec) {
    let unit_types = UnitTypesSpec {
        ground: BTreeMap::from([(
            parse_id("infantry_div"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 10,
                hard_attack: 4,
                hardness_bps: 1_000,
                defense: 10,
                movement_points: 3,
                sensor_range: 1,
                supply_use: 1,
                fuel_use: 0,
                ic_cost: 10,
                manpower_cost: 500,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        )]),
        naval: BTreeMap::new(),
        air: BTreeMap::new(),
    };
    let oob = OobSpec {
        command_nodes: BTreeMap::from([
            (
                parse_id("uk_high"),
                CommandNodeDef {
                    major_power_id: parse_id("uk"),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            ),
            (
                parse_id("uk_theater"),
                CommandNodeDef {
                    major_power_id: parse_id("uk"),
                    parent: Some(parse_id("uk_high")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            ),
            (
                parse_id("germany_high"),
                CommandNodeDef {
                    major_power_id: parse_id("germany"),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            ),
            (
                parse_id("germany_theater"),
                CommandNodeDef {
                    major_power_id: parse_id("germany"),
                    parent: Some(parse_id("germany_high")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            ),
        ]),
        ground_units: BTreeMap::from([(
            parse_id("uk_infantry_1"),
            GroundUnitPlacement {
                unit_type_id: parse_id("infantry_div"),
                owner_nation: NationId::Major { id: parse_id("uk") },
                command_node_id: parse_id("uk_theater"),
                hex: HexCoord::new(0, 0),
                strength_bps: 10_000,
                experience_bps: 0,
            },
        )]),
        port_ships: BTreeMap::new(),
        task_forces: BTreeMap::new(),
        air_wings: BTreeMap::new(),
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    };
    (unit_types, oob)
}

/// Builds minimal economy stockpiles, factory rules, and a single technology track.
fn build_overflow_economy_and_tech() -> (EconomySpec, TechSpec) {
    let raw_materials: MaterialId = parse_id("raw_materials");
    let economy = EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                parse_id("uk"),
                NationEconomyInit {
                    materials: BTreeMap::from([(raw_materials.clone(), 50)]),
                    fuel: 50,
                    manpower: 2_000,
                },
            ),
            (
                parse_id("germany"),
                NationEconomyInit {
                    materials: BTreeMap::from([(raw_materials.clone(), 50)]),
                    fuel: 50,
                    manpower: 2_000,
                },
            ),
        ]),
        factory_rules: FactoryRules {
            ic_per_military_factory: 10,
            input_recipe: BTreeMap::from([(raw_materials, 1)]),
            conversion_ic_cost: 20,
            min_mobilization_bps_for_conversion: 4_000,
            new_military_factory_ic_cost: 50,
            mine_build_ic_cost: 30,
            infra_repair_ic_cost: 10,
        },
        deposit_hexes: BTreeMap::new(),
        convoy_routes: BTreeMap::new(),
    };
    let tech = TechSpec {
        tracks: BTreeMap::from([(
            parse_id("armor"),
            TechTrackDef {
                max_tier: 1,
                tier_costs_ic: vec![100],
                tier_modifiers: vec![TechTierModifiers {
                    attack_bonus_bps: 250,
                    defense_bonus_bps: 250,
                    movement_bonus: 0,
                    range_bonus: 0,
                    sensor_bonus: 0,
                    ic_efficiency_bps: 0,
                }],
            },
        )]),
        national_affinities: BTreeMap::new(),
        initial_tech_tiers: BTreeMap::new(),
    };
    (economy, tech)
}

/// Builds role bindings for a single major power in white-box overflow scenarios.
fn build_power_role_bindings(
    prefix: &str,
    high_command: &str,
    theater: &str,
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = parse_id(high_command);
    BTreeMap::from([
        (
            parse_id::<RoleId>(&format!("{prefix}_civilian")),
            RoleBindingDef {
                archetype: RoleArchetype::CivilianLeadership,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            parse_id::<RoleId>(&format!("{prefix}_intel")),
            RoleBindingDef {
                archetype: RoleArchetype::IntelligenceOffice,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            parse_id::<RoleId>(&format!("{prefix}_high_command")),
            RoleBindingDef {
                archetype: RoleArchetype::HighCommand,
                command_node_id: high_command_id,
            },
        ),
        (
            parse_id::<RoleId>(&format!("{prefix}_theater_role")),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: parse_id(theater),
            },
        ),
    ])
}

/// Builds the 3-stage staff cycle and per-power role bindings for overflow tests.
fn build_overflow_roles() -> RolesSpec {
    RolesSpec {
        staff_cycle: vec![
            StaffStageDef {
                stage_id: parse_id("stage_report"),
                phase: StaffStagePhase::Report,
                roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
            },
            StaffStageDef {
                stage_id: parse_id("stage_strategic"),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([
                    RoleArchetype::CivilianLeadership,
                    RoleArchetype::IntelligenceOffice,
                    RoleArchetype::HighCommand,
                ]),
            },
            StaffStageDef {
                stage_id: parse_id("stage_operational"),
                phase: StaffStagePhase::Operational,
                roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
            },
        ],
        power_roles: BTreeMap::from([
            (
                parse_id("uk"),
                build_power_role_bindings("uk", "uk_high", "uk_theater"),
            ),
            (
                parse_id("germany"),
                build_power_role_bindings("germany", "germany_high", "germany_theater"),
            ),
        ]),
    }
}

/// Builds a minimal valid `4x4` two-power [`WorldState`] for white-box overflow testing.
fn minimal_overflow_world(match_seed: u64) -> WorldState {
    let (map, weather) = build_overflow_map_and_weather();
    let (unit_types, oob) = build_overflow_unit_types_and_oob();
    let (economy, tech) = build_overflow_economy_and_tech();
    let bundle = ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "overflow_whitebox".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 20,
            },
        },
        map,
        weather,
        factions: build_overflow_factions(),
        unit_types,
        oob,
        economy,
        tech,
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: build_overflow_roles(),
    };
    WorldState::from_scenario(bundle, match_seed).expect("minimal overflow world must build")
}

/// Overflow ceiling condition seeded prior to invoking a session mutator.
#[derive(Debug, Clone, Copy)]
enum OverflowCeiling {
    WorldEpoch,
    FactionRevision,
    ObserverRevision,
}

/// Mutator under test on [`FowSession`].
#[derive(Debug, Clone, Copy)]
enum SessionMutator {
    ExecuteAction,
    MutateWorld,
    ApplyReconSweep,
    ApplyReconSweepRadius,
    ClearSideTransientReveals,
    CompleteTurn,
}

/// Seeds the selected [`OverflowCeiling`] on `session`.
fn seed_session_ceiling(session: &mut FowSession, ceiling: OverflowCeiling) {
    let allies: SideId = parse_id("allies");
    match ceiling {
        OverflowCeiling::WorldEpoch => session.seed_world_epoch_for_test(u64::MAX),
        OverflowCeiling::FactionRevision => session
            .seed_side_revision_for_test(&allies, u32::MAX)
            .expect("seed faction revision to u32::MAX"),
        OverflowCeiling::ObserverRevision => session
            .seed_observer_revision_for_test(u32::MAX)
            .expect("seed observer revision to u32::MAX"),
    }
}

/// Runs one [`SessionMutator`] expecting an overflow rejection, returning `(error_code, closure_invoked)`.
fn run_mutator_expecting_overflow(
    session: &mut FowSession,
    allies: &SideId,
    move_action: &TurnAction,
    mutator: SessionMutator,
) -> (FowErrorCode, bool) {
    let mut closure_invoked = false;
    let error_code = match mutator {
        SessionMutator::ExecuteAction => {
            let error = session
                .execute_action(&AcceptAllValidator, move_action, |world| {
                    closure_invoked = true;
                    world
                        .move_ground_unit(&parse_id("uk_infantry_1"), HexId(1), 2, true)
                        .expect("move");
                    Ok((Vec::new(), Vec::new()))
                })
                .expect_err("execute_action must reject overflow");
            match error {
                ApplyActionError::Engine(engine_error) => engine_error.code,
                ApplyActionError::Validation(validation_error) => {
                    panic!("expected Engine(IntegerOverflow), got {validation_error:?}")
                }
            }
        }
        SessionMutator::MutateWorld => {
            session
                .mutate_world(|world| {
                    closure_invoked = true;
                    world
                        .set_hex_owner(HexId(5), Some(NationId::Major { id: parse_id("uk") }))
                        .expect("set owner");
                    Ok(((), Vec::new(), Vec::new()))
                })
                .expect_err("mutate_world must reject overflow")
                .code
        }
        SessionMutator::ApplyReconSweep => {
            session
                .apply_recon_sweep(allies, &[HexId(11)])
                .expect_err("apply_recon_sweep must reject overflow")
                .code
        }
        SessionMutator::ApplyReconSweepRadius => {
            session
                .apply_recon_sweep_radius(allies, HexId(11), 1)
                .expect_err("apply_recon_sweep_radius must reject overflow")
                .code
        }
        SessionMutator::ClearSideTransientReveals => {
            session
                .clear_side_transient_reveals(allies)
                .expect_err("clear_side_transient_reveals must reject overflow")
                .code
        }
        SessionMutator::CompleteTurn => {
            session
                .complete_turn(|world| {
                    closure_invoked = true;
                    world
                        .advance_turn(1, PlayableSide::Axis, parse_id("germany"))
                        .expect("advance");
                    Ok((Vec::new(), Vec::new()))
                })
                .expect_err("complete_turn must reject overflow")
                .code
        }
    };
    (error_code, closure_invoked)
}

/// Proves all six [`FowSession`] mutators fail closed with [`FowErrorCode::IntegerOverflow`] and
/// zero `WorldState` mutation across `world_epoch = u64::MAX`, faction `state_revision = u32::MAX`,
/// and `ObserverTrackerState::state_revision = u32::MAX` (`§2.4 #6`, `INV-5`).
#[test]
fn fow_session_mutators_fail_closed_with_zero_mutation_at_revision_and_epoch_ceilings() {
    let ceilings = [
        OverflowCeiling::WorldEpoch,
        OverflowCeiling::FactionRevision,
        OverflowCeiling::ObserverRevision,
    ];
    let mutators = [
        SessionMutator::ExecuteAction,
        SessionMutator::MutateWorld,
        SessionMutator::ApplyReconSweep,
        SessionMutator::ApplyReconSweepRadius,
        SessionMutator::ClearSideTransientReveals,
        SessionMutator::CompleteTurn,
    ];
    let allies: SideId = parse_id("allies");
    let move_action = TurnAction::Ground {
        action: GroundAction::MoveUnit {
            unit_id: parse_id("uk_infantry_1"),
            path: vec![HexCoord::new(1, 0)],
        },
    };

    for ceiling in ceilings {
        for mutator in mutators {
            let mut session = FowSession::new(minimal_overflow_world(701));
            session
                .apply_recon_sweep(&allies, &[HexId(10)])
                .expect("seed transient reveal before ceiling");
            seed_session_ceiling(&mut session, ceiling);

            let hash_before = session.state_hash();
            let epoch_before = session.world_epoch();
            let (error_code, closure_invoked) =
                run_mutator_expecting_overflow(&mut session, &allies, &move_action, mutator);

            assert_eq!(
                error_code,
                FowErrorCode::IntegerOverflow,
                "case ({ceiling:?}, {mutator:?})"
            );
            assert!(
                !closure_invoked,
                "closure must never run on overflow ({ceiling:?}, {mutator:?})"
            );
            assert_eq!(
                session.state_hash(),
                hash_before,
                "WorldState must remain unchanged ({ceiling:?}, {mutator:?})"
            );
            assert_eq!(
                session.world_epoch(),
                epoch_before,
                "world_epoch must remain unchanged ({ceiling:?}, {mutator:?})"
            );
        }
    }
}

/// Proves [`ReplayObserverSession::load_replay_snapshot`] fails closed with
/// [`FowErrorCode::IntegerOverflow`] and preserves the loaded snapshot across all three ceilings
/// (`§2.4 #6`, `INV-5`).
#[test]
fn replay_observer_load_snapshot_fails_closed_at_revision_and_epoch_ceilings() {
    let ceilings = [
        OverflowCeiling::WorldEpoch,
        OverflowCeiling::FactionRevision,
        OverflowCeiling::ObserverRevision,
    ];
    let allies: SideId = parse_id("allies");

    for ceiling in ceilings {
        let initial_world = minimal_overflow_world(702);
        let mut replacement_world = initial_world.clone();
        replacement_world
            .set_hex_owner(HexId(6), Some(NationId::Major { id: parse_id("uk") }))
            .expect("modify replacement snapshot");

        let mut replay = ReplayObserverSession::from_replay_snapshot(initial_world);
        match ceiling {
            OverflowCeiling::WorldEpoch => replay.seed_world_epoch_for_test(u64::MAX),
            OverflowCeiling::FactionRevision => replay
                .seed_side_revision_for_test(&allies, u32::MAX)
                .expect("seed faction revision"),
            OverflowCeiling::ObserverRevision => replay
                .seed_observer_revision_for_test(u32::MAX)
                .expect("seed observer revision"),
        }

        let hash_before = replay.state_hash();
        let error = replay
            .load_replay_snapshot(replacement_world)
            .expect_err("load_replay_snapshot must fail on overflow");
        assert_eq!(
            error.code,
            FowErrorCode::IntegerOverflow,
            "replay ceiling {ceiling:?}"
        );
        assert_eq!(
            replay.state_hash(),
            hash_before,
            "loaded snapshot must stay unchanged on overflow ({ceiling:?})"
        );
    }
}

/// Proves standalone [`FowTracker`] rejects `u32::MAX` revision bumps fail-closed on both faction
/// and observer states without corrupting the stored revision (`INV-5`).
#[test]
fn standalone_fow_tracker_rejects_revision_overflow_for_faction_and_observer() {
    let mut world = minimal_overflow_world(703);
    world.set_victor(PlayableSide::Allies).expect("set victor");
    let allies: SideId = parse_id("allies");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    tracker
        .seed_side_revision_for_test(&world, &allies, u32::MAX)
        .expect("seed allies revision");
    tracker
        .seed_observer_revision_for_test(&world, u32::MAX)
        .expect("seed observer revision");

    world
        .set_hex_owner(HexId(5), Some(NationId::Major { id: parse_id("uk") }))
        .expect("mutate visible territory");

    assert_eq!(
        tracker
            .sync_side(&world, &allies)
            .expect_err("faction sync must overflow")
            .code,
        FowErrorCode::IntegerOverflow
    );
    assert_eq!(tracker.side_state_revision(&allies), Some(u32::MAX));

    assert_eq!(
        tracker
            .project_live_observer_view(&world)
            .expect_err("observer sync must overflow")
            .code,
        FowErrorCode::IntegerOverflow
    );
}

/// Proves [`lock_tracker`] recovers from a poisoned `Mutex<FowTracker>` by resetting cached state
/// cleanly instead of panicking or serving corrupt revisions (`RSK-123`).
#[test]
fn poisoned_tracker_mutex_recovers_by_resetting_cache_without_panicking() {
    let world = minimal_overflow_world(704);
    let bundle_hash = world.static_scenario().bundle_hash();
    let allies: SideId = parse_id("allies");
    let mutex = Mutex::new(FowTracker::new(bundle_hash));

    {
        let mut tracker = lock_tracker(&mutex, bundle_hash);
        let revision = tracker.sync_side(&world, &allies).expect("initial sync");
        assert_eq!(revision, 1);
        assert_eq!(tracker.allocated_side_count(), 1);
    }

    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = mutex.lock().expect("lock before simulated panic");
        panic!("simulated panic while holding FowTracker mutex");
    }));
    assert!(mutex.is_poisoned(), "mutex must be poisoned after panic");

    let mut recovered = lock_tracker(&mutex, bundle_hash);
    assert_eq!(
        recovered.allocated_side_count(),
        0,
        "poison recovery must reset cached FowTracker state"
    );
    assert_eq!(
        recovered
            .sync_side(&world, &allies)
            .expect("resync after recovery"),
        1
    );
}

/// Proves economy quantities exceeding `sim_core::MAX_JS_SAFE_INT` (`available_ic` and
/// `tech_progress_ic`) fail closed with [`FowErrorCode::IntegerOverflow`] on both faction
/// [`FowTracker::project_fow_view`] and post-victory [`FowTracker::project_live_observer_view`]
/// (`CODE-008`, `INV-5`).
#[test]
fn economy_safe_i64_bounds_reject_overflow_in_fow_view_and_observer_view() {
    type EconomyFieldSeeder = (&'static str, fn(&mut WorldState, i64));
    let allies: SideId = parse_id("allies");
    let unsafe_amount = MAX_JS_SAFE_INT + 1;
    let seeders: &[EconomyFieldSeeder] = &[
        ("available_ic", |world, amount| {
            let mut uk_economy = world.economy().stockpiles["uk"].clone();
            uk_economy.available_ic = amount;
            world
                .set_power_economy(&parse_id("uk"), uk_economy)
                .expect("seed unsafe available_ic");
        }),
        ("tech_progress_ic", |world, amount| {
            world
                .set_tech_progress_ic(&parse_id("uk"), &parse_id("armor"), amount)
                .expect("seed unsafe tech_progress_ic");
        }),
    ];

    for &(field_name, seed_unsafe_field) in seeders {
        let mut world = minimal_overflow_world(705);
        world.set_victor(PlayableSide::Allies).expect("set victor");
        seed_unsafe_field(&mut world, unsafe_amount);

        let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
        assert_eq!(
            tracker
                .project_fow_view(&world, &allies)
                .expect_err("project_fow_view must reject unsafe economy i64")
                .code,
            FowErrorCode::IntegerOverflow,
            "project_fow_view overflow for `{field_name}`"
        );
        assert_eq!(
            tracker
                .project_live_observer_view(&world)
                .expect_err("project_live_observer_view must reject unsafe economy i64")
                .code,
            FowErrorCode::IntegerOverflow,
            "project_live_observer_view overflow for `{field_name}`"
        );
    }
}

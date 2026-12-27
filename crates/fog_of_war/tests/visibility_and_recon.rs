//! Persistent and transient visibility derivation, 8-sensor source coverage, own-active-nation
//! filtering, paid-refit `refit_tier` sensor gating, recon sweep atomicity/clamping, and
//! `is_last_active_power_on_side` tests (`INV-1 / G-1`).

mod common;

use std::collections::BTreeSet;

use common::{baseline_bundle, baseline_world, hex_id, major_nation, minor_nation, slug};
use fog_of_war::{
    FACILITY_SENSOR_RANGE, FIELD_HQ_SENSOR_RANGE, FIXED_ATTACHMENT_SENSOR_RANGE, FowErrorCode,
    HexVisibility, apply_recon_sweep, apply_recon_sweep_radius, clear_side_transient_reveals,
    derive_side_visibility, is_last_active_power_on_side,
};
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    AirWingState, FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexCoord, HexId,
    PortShipState, SideId, VeterancyXp, WorldState, hex_distance,
};

/// Verifies valid playable/active-neutral sides succeed while undeclared, unspawned, and vacated
/// neutral sides fail closed with `UnknownSide` or `InactiveSide` (`INV-1 / G-1`).
#[test]
fn viewing_side_validity_gates_playable_active_unspawned_vacated_and_unknown_sides() {
    let mut world = baseline_world(1);

    assert!(derive_side_visibility(&world, &slug("allies")).is_ok());
    assert!(derive_side_visibility(&world, &slug("axis")).is_ok());
    assert!(derive_side_visibility(&world, &slug("neutral_norway")).is_ok());

    let error_cases: &[(&str, FowErrorCode)] = &[
        ("unknown_side", FowErrorCode::UnknownSide),
        ("neutral_poland", FowErrorCode::InactiveSide),
    ];
    for &(side_slug, expected_code) in error_cases {
        let error = derive_side_visibility(&world, &slug(side_slug))
            .expect_err("invalid or inactive side must fail closed");
        assert_eq!(error.code, expected_code, "side `{side_slug}` mismatch");
    }

    // Aligning Norway vacates `neutral_norway`, turning it into an inactive side.
    world
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), Some(slug("uk_theater_west")))
        .expect("align Norway to UK");
    let vacated_error = derive_side_visibility(&world, &slug("neutral_norway"))
        .expect_err("vacated neutral side must fail closed");
    assert_eq!(vacated_error.code, FowErrorCode::InactiveSide);
}

/// Verifies plain owned land hexes project range 0 while each of the 5 facility triggers projects
/// `FACILITY_SENSOR_RANGE` (1) (`INV-1 / G-1`).
#[test]
fn persistent_visibility_distinguishes_plain_owned_hex_from_five_facility_triggers() {
    assert_eq!(FACILITY_SENSOR_RANGE, 1);

    type FacilityCase = (&'static str, fn(&mut CanonicalHexOverride));
    let facility_cases: &[FacilityCase] = &[
        ("plain_owned_no_neighbor_vision", |_| {}),
        ("city_name_facility", |entry| {
            entry.city_name = Some("Outpost".to_owned());
        }),
        ("victory_points_facility", |entry| {
            entry.victory_points = 1;
        }),
        ("port_level_facility", |entry| {
            entry.port_level = 1;
        }),
        ("airfield_level_facility", |entry| {
            entry.airfield_level = 1;
        }),
        ("depot_level_facility", |entry| {
            entry.depot_level = 1;
        }),
    ];

    for &(case_name, configure_override) in facility_cases {
        let mut bundle = baseline_bundle();
        let mut override_entry = CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("uk")),
            ..CanonicalHexOverride::default()
        };
        configure_override(&mut override_entry);
        bundle
            .map
            .hex_overrides
            .insert(hex_id(4, 4), override_entry);
        let world = WorldState::from_scenario(bundle, 10).expect("build facility variant world");
        let allies_visibility =
            derive_side_visibility(&world, &slug("allies")).expect("derive allies");

        assert!(
            allies_visibility.is_persistent(hex_id(4, 4)),
            "{case_name}: owned land hex itself must be persistent"
        );
        let expects_neighbor_vision = case_name != "plain_owned_no_neighbor_vision";
        assert_eq!(
            allies_visibility.is_persistent(hex_id(5, 4)),
            expects_neighbor_vision,
            "{case_name}: distance-1 neighbor visibility mismatch"
        );
        assert!(
            !allies_visibility.is_persistent(hex_id(6, 4)),
            "{case_name}: distance-2 hex must remain unseen"
        );
    }
}

/// Verifies fixed attachments and `FieldHq` nodes project exact range-1 persistent visibility
/// (`INV-1 / G-1`).
#[test]
fn persistent_visibility_covers_fixed_attachment_and_field_hq_sensors() {
    assert_eq!(FIELD_HQ_SENSOR_RANGE, 1);
    assert_eq!(FIXED_ATTACHMENT_SENSOR_RANGE, 1);

    let mut world = baseline_world(11);
    world
        .set_hex_owner(hex_id(4, 4), Some(major_nation("uk")))
        .expect("grant UK plain hex (4, 4)");
    world
        .set_hex_owner(hex_id(6, 4), Some(major_nation("uk")))
        .expect("grant UK plain hex (6, 4)");
    let before_sensors = derive_side_visibility(&world, &slug("allies")).expect("before sensors");
    assert!(!before_sensors.is_persistent(hex_id(3, 4)));
    assert!(!before_sensors.is_persistent(hex_id(5, 4)));
    assert!(!before_sensors.is_persistent(hex_id(7, 4)));

    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("uk_aa_4_4"),
            owner_power: slug("uk"),
            hex: hex_id(4, 4),
            fort_bonus: 0,
            aa_rating: 2,
            coastal_battery: 0,
        })
        .expect("add UK fixed attachment at (4, 4)");
    let after_attachment =
        derive_side_visibility(&world, &slug("allies")).expect("derive allies after attachment");
    assert!(
        after_attachment.is_persistent(hex_id(3, 4)),
        "fixed attachment at (4, 4) must project distance-1 visibility to (3, 4)"
    );
    assert!(
        after_attachment.is_persistent(hex_id(5, 4)),
        "fixed attachment at (4, 4) must project distance-1 visibility to (5, 4)"
    );
    assert!(
        !after_attachment.is_persistent(hex_id(4, 2)),
        "distance-2 hex (4, 2) must remain non-persistent after range-1 fixed attachment"
    );
    assert!(
        !after_attachment.is_persistent(hex_id(7, 4)),
        "distant hex (7, 4) must remain non-persistent before FieldHq is added"
    );

    world
        .add_field_hq(
            slug("uk_hq_forward"),
            slug("uk"),
            slug("uk_theater_west"),
            hex_id(6, 4),
        )
        .expect("add UK FieldHq at (6, 4)");

    let after_field_hq =
        derive_side_visibility(&world, &slug("allies")).expect("derive allies after FieldHq");
    assert!(
        after_field_hq.is_persistent(hex_id(7, 4)),
        "FieldHq at (6, 4) must project distance-1 visibility to (7, 4)"
    );
    assert_eq!(
        after_field_hq.visibility_of(hex_id(6, 2)),
        HexVisibility::Unseen,
        "distance-2 hex (6, 2) must remain unseen after range-1 FieldHq"
    );
}

/// Verifies land-deployed ground units project their sensor range while embarked ground units
/// contribute zero independent vision beyond their carrying task force (`INV-1 / G-1`).
#[test]
fn persistent_visibility_covers_land_ground_unit_and_excludes_embarked_cargo() {
    let mut world = baseline_world(12);
    world
        .set_hex_owner(hex_id(4, 4), Some(major_nation("uk")))
        .expect("grant (4, 4)");
    let scout_unit_id = world.allocate_unit_id().expect("allocate unit");
    world
        .spawn_ground_unit(
            scout_unit_id.clone(),
            GroundUnitState {
                unit_type_id: slug("armor_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                location: GroundUnitLocation::LandHex { hex: hex_id(4, 4) },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 4,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn armor_div at (4, 4)");
    let with_land_armor = derive_side_visibility(&world, &slug("allies")).expect("derive allies");
    assert!(with_land_armor.is_persistent(hex_id(6, 4)));
    assert!(!with_land_armor.is_persistent(hex_id(7, 4)));

    // Embark armor_div (range 2) onto a transport-only task force (range 1) at (3, 4).
    let transport_task_force_id = world.allocate_task_force_id().expect("allocate task force");
    world
        .assemble_task_force(
            transport_task_force_id.clone(),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK transport-only task force");
    world
        .move_task_force(&transport_task_force_id, hex_id(3, 4), 2, false)
        .expect("move transport task force to (3, 4)");
    world
        .embark_ground_unit(&scout_unit_id, &transport_task_force_id)
        .expect("embark armor_div onto transport task force");

    let after_embark = derive_side_visibility(&world, &slug("allies")).expect("derive allies");
    assert!(
        after_embark.is_persistent(hex_id(4, 4)),
        "distance-1 hex from transport task force at (3, 4) remains visible"
    );
    assert!(
        !after_embark.is_persistent(hex_id(5, 4)),
        "embarked armor_div (range 2) must not extend transport range-1 vision to (5, 4)"
    );
}

/// Verifies task force `max(ship sensor_range)`, port ship range, and an isolated `refit_tier = 0`
/// air wing projecting exact distance-2 visibility while leaving distance-3 unseen (`INV-1 / G-1`).
#[test]
fn persistent_visibility_covers_task_force_port_ship_and_isolated_air_wing() {
    // 1. Task force max(ship sensor_range): sinking destroyer drops range from 2 to 1.
    let mut naval_world = baseline_world(13);
    let axis_before = derive_side_visibility(&naval_world, &slug("axis")).expect("axis before");
    assert!(axis_before.is_persistent(hex_id(1, 0)));
    naval_world
        .sink_ships_in_task_force(
            &slug("germany_task_force_1"),
            &BTreeSet::from([slug("germany_destroyer_1")]),
        )
        .expect("sink destroyer leaving transport");
    let axis_after_sink = derive_side_visibility(&naval_world, &slug("axis")).expect("axis after");
    assert!(axis_after_sink.is_persistent(hex_id(2, 0)));
    assert!(!axis_after_sink.is_persistent(hex_id(1, 0)));

    // 2. Port ship (range 2) and isolated refit_tier = 0 air wing (range 2, distance-3 unseen).
    let mut air_world = baseline_world(14);
    let allies_baseline =
        derive_side_visibility(&air_world, &slug("allies")).expect("allies baseline");
    assert!(allies_baseline.is_persistent(hex_id(3, 2)));
    assert_eq!(
        allies_baseline.visibility_of(hex_id(7, 0)),
        HexVisibility::Unseen
    );

    air_world
        .set_hex_owner(hex_id(6, 0), Some(major_nation("uk")))
        .expect("grant UK airfield hex (6, 0)");
    let isolated_wing_id = air_world.allocate_air_wing_id().expect("allocate air wing");
    air_world
        .add_air_wing(
            isolated_wing_id,
            AirWingState {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                airfield_hex: hex_id(6, 0),
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("add isolated UK fighter_wing at (6, 0)");
    assert_eq!(hex_distance(HexCoord::new(6, 0), HexCoord::new(6, 2)), 2);
    assert_eq!(hex_distance(HexCoord::new(6, 0), HexCoord::new(6, 3)), 3);

    let after_air_wing = derive_side_visibility(&air_world, &slug("allies")).expect("derive");
    assert!(
        after_air_wing.is_persistent(hex_id(6, 2)),
        "refit_tier = 0 fighter_wing (sensor_range = 2) must see distance-2 hex (6, 2)"
    );
    assert_eq!(
        after_air_wing.visibility_of(hex_id(6, 3)),
        HexVisibility::Unseen,
        "refit_tier = 0 fighter_wing must leave distance-3 hex (6, 3) unseen"
    );
}

/// Verifies neutral minor vision isolation around Oslo and persistent visibility expansion when
/// aligning Norway or spawning Poland under UK (`INV-1 / G-1`).
#[test]
fn neutral_visibility_alignment_and_midgame_spawn_expand_persistent_vision() {
    let mut world = baseline_world(19);
    let norway_visibility =
        derive_side_visibility(&world, &slug("neutral_norway")).expect("derive neutral_norway");
    let expected_norway_hexes = [hex_id(0, 3), hex_id(1, 3), hex_id(0, 4), hex_id(1, 4)];
    for visible_hex in expected_norway_hexes {
        assert!(
            norway_visibility.is_persistent(visible_hex),
            "neutral_norway must see Oslo and its distance-1 neighbors ({visible_hex:?})"
        );
    }
    assert_eq!(norway_visibility.visible_hex_count(), 4);
    assert!(!norway_visibility.is_visible(hex_id(0, 0)));
    assert!(!norway_visibility.is_visible(hex_id(7, 0)));

    // Grant Norway an isolated outpost at (5, 4) unseen by Allies, then align Norway to UK.
    world
        .set_hex_owner(hex_id(5, 4), Some(minor_nation("norway")))
        .expect("grant Norway (5, 4)");
    assert!(
        !derive_side_visibility(&world, &slug("allies"))
            .expect("allies before alignment")
            .is_persistent(hex_id(5, 4))
    );
    world
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), Some(slug("uk_theater_west")))
        .expect("align Norway to UK");
    assert!(
        derive_side_visibility(&world, &slug("allies"))
            .expect("allies after Norway alignment")
            .is_persistent(hex_id(5, 4)),
        "aligning Norway must expand Allied persistent visibility"
    );

    // Spawn Poland mid-game under UK and assign its capital (7, 4) to Poland.
    assert!(
        !derive_side_visibility(&world, &slug("allies"))
            .expect("allies before Poland spawn")
            .is_persistent(hex_id(7, 4))
    );
    world
        .align_or_spawn_minor_nation(&slug("poland"), &slug("uk"), Some(slug("uk_theater_west")))
        .expect("spawn Poland under UK");
    world
        .set_hex_owner(hex_id(7, 4), Some(minor_nation("poland")))
        .expect("assign Poland capital (7, 4)");
    assert!(
        derive_side_visibility(&world, &slug("allies"))
            .expect("allies after Poland spawn")
            .is_persistent(hex_id(7, 4)),
        "spawning Poland must expand Allied persistent visibility"
    );
}

/// Verifies own-active-nation filtering includes pre-war `belligerent == false` allies while
/// capitulation immediately strips vision across all 8 sensor sources (`INV-1 / G-1`).
#[test]
fn capitulation_strips_persistent_visibility_across_prewar_allies_and_all_sensor_sources() {
    let mut world = baseline_world(20);
    let initial_allies = derive_side_visibility(&world, &slug("allies")).expect("derive allies");
    assert!(initial_allies.is_persistent(hex_id(0, 0)));
    assert!(initial_allies.is_persistent(hex_id(3, 0)));

    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    world
        .set_hex_owner(hex_id(4, 4), Some(major_nation("usa")))
        .expect("assign (4, 4) to capitulated USA");
    let after_usa_capitulation =
        derive_side_visibility(&world, &slug("allies")).expect("derive allies");
    assert!(
        !after_usa_capitulation.is_persistent(hex_id(3, 0)),
        "capitulated USA port ship must stop projecting persistent vision"
    );
    assert!(
        !after_usa_capitulation.is_persistent(hex_id(4, 4)),
        "hex owned by capitulated ally must not grant persistent visibility"
    );

    // Germany holds all 8 sensor source types; capitulating Germany drops Axis vision to zero.
    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany");
    let axis_after_capitulation =
        derive_side_visibility(&world, &slug("axis")).expect("derive axis");
    assert_eq!(
        axis_after_capitulation.visible_hex_count(),
        0,
        "capitulating Germany must strip all 8 persistent sensor sources"
    );
}

/// Verifies paid-refit `refit_tier` gates sensor expansion on ground units and naval port/task
/// force ships: unlocking a higher tech tier alone never expands field vision (`INV-1 / G-1`).
#[test]
fn paid_refit_tier_gates_ground_port_ship_and_task_force_sensor_expansion() {
    // 1. Ground unit: germany_armor_1 at (4, 1) -> target (1, 2) at distance 3.
    let mut ground_world = baseline_world(30);
    let target_ground_hex = hex_id(1, 2);
    assert_eq!(hex_distance(HexCoord::new(4, 1), HexCoord::new(1, 2)), 3);
    ground_world
        .advance_unlocked_tech_tier(&slug("germany"), &slug("armor"), 2)
        .expect("unlock armor tier 2");
    assert!(
        !derive_side_visibility(&ground_world, &slug("axis"))
            .expect("axis unlock only")
            .is_persistent(target_ground_hex)
    );
    ground_world
        .set_ground_unit_strength_and_xp(
            &slug("germany_armor_1"),
            10_000,
            VeterancyXp::new(4_000).expect("valid xp"),
            Some(2),
            None,
        )
        .expect("refit germany_armor_1 to tier 2");
    assert!(
        derive_side_visibility(&ground_world, &slug("axis"))
            .expect("axis ground refit")
            .is_persistent(target_ground_hex)
    );

    // 2. Port ship: uk_destroyer_1 at (1, 2) -> target (4, 2) at distance 3.
    let mut port_world = baseline_world(31);
    let target_port_hex = hex_id(4, 2);
    assert_eq!(hex_distance(HexCoord::new(1, 2), HexCoord::new(4, 2)), 3);
    port_world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("naval_doctrine"), 1)
        .expect("unlock naval_doctrine tier 1");
    assert!(
        !derive_side_visibility(&port_world, &slug("allies"))
            .expect("allies unlock only")
            .is_persistent(target_port_hex)
    );
    port_world
        .set_port_ship_hp_and_xp(&slug("uk_destroyer_1"), 10_000, VeterancyXp::ZERO, Some(1))
        .expect("refit uk_destroyer_1 to tier 1");
    assert!(
        derive_side_visibility(&port_world, &slug("allies"))
            .expect("allies port refit")
            .is_persistent(target_port_hex)
    );

    // 3. Task force ship: germany_destroyer_1 inside germany_task_force_1 at (3, 0) -> (0, 0) at dist 3.
    let mut task_force_world = baseline_world(32);
    let target_task_force_hex = hex_id(0, 0);
    assert_eq!(hex_distance(HexCoord::new(3, 0), HexCoord::new(0, 0)), 3);
    task_force_world
        .advance_unlocked_tech_tier(&slug("germany"), &slug("naval_doctrine"), 1)
        .expect("unlock Germany naval_doctrine tier 1");
    assert!(
        !derive_side_visibility(&task_force_world, &slug("axis"))
            .expect("axis task force unlock only")
            .is_persistent(target_task_force_hex)
    );
    task_force_world
        .set_task_force_ship_hp_and_xp(
            &slug("germany_task_force_1"),
            &slug("germany_destroyer_1"),
            10_000,
            VeterancyXp::ZERO,
            Some(1),
        )
        .expect("refit task force destroyer to tier 1");
    assert!(
        derive_side_visibility(&task_force_world, &slug("axis"))
            .expect("axis task force refit")
            .is_persistent(target_task_force_hex)
    );
}

/// Verifies paid-refit `refit_tier` gates air-wing sensor expansion strictly after paid refit
/// (`INV-1 / G-1`).
#[test]
fn paid_refit_tier_gates_air_wing_sensor_expansion() {
    let mut air_world = baseline_world(33);
    let target_air_hex = hex_id(4, 1);
    assert_eq!(hex_distance(HexCoord::new(1, 1), HexCoord::new(4, 1)), 3);
    let forward_wing_id = air_world.allocate_air_wing_id().expect("allocate air wing");
    air_world
        .add_air_wing(
            forward_wing_id.clone(),
            AirWingState {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                airfield_hex: hex_id(1, 1),
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("add UK fighter wing at (1, 1)");
    air_world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("air_doctrine"), 1)
        .expect("unlock air_doctrine tier 1");
    assert!(
        !derive_side_visibility(&air_world, &slug("allies"))
            .expect("allies air unlock only")
            .is_persistent(target_air_hex)
    );
    air_world
        .set_air_wing_strength_and_xp(&forward_wing_id, 10_000, VeterancyXp::ZERO, Some(1), None)
        .expect("refit air wing to tier 1");
    assert!(
        derive_side_visibility(&air_world, &slug("allies"))
            .expect("allies air refit")
            .is_persistent(target_air_hex)
    );
}

/// Verifies `apply_recon_sweep`, `apply_recon_sweep_radius`, and `clear_side_transient_reveals`
/// fail closed on unknown, inactive, and out-of-bounds inputs with zero partial writes (`INV-1`).
#[test]
fn transient_recon_helpers_reject_unknown_inactive_and_out_of_bounds_inputs() {
    let mut world = baseline_world(39);
    let allies: SideId = slug("allies");
    let out_of_bounds_hex = HexId(9_999);

    let invalid_side_cases: &[(&str, FowErrorCode)] = &[
        ("unknown_side", FowErrorCode::UnknownSide),
        ("neutral_poland", FowErrorCode::InactiveSide),
    ];
    for &(side_slug, expected_code) in invalid_side_cases {
        let side_id: SideId = slug(side_slug);
        assert_eq!(
            apply_recon_sweep(&mut world, &side_id, &[hex_id(7, 0)])
                .expect_err("invalid side sweep must fail")
                .code,
            expected_code,
            "apply_recon_sweep `{side_slug}`"
        );
        assert_eq!(
            apply_recon_sweep_radius(&mut world, &side_id, hex_id(7, 0), 1)
                .expect_err("invalid side radius sweep must fail")
                .code,
            expected_code,
            "apply_recon_sweep_radius `{side_slug}`"
        );
        assert_eq!(
            clear_side_transient_reveals(&mut world, &side_id)
                .expect_err("invalid side clear must fail")
                .code,
            expected_code,
            "clear_side_transient_reveals `{side_slug}`"
        );
    }

    // Atomic OutOfBounds failure on apply_recon_sweep performs zero partial writes.
    let atomic_error = apply_recon_sweep(&mut world, &allies, &[hex_id(7, 0), out_of_bounds_hex])
        .expect_err("any out-of-bounds hex must fail atomically");
    assert_eq!(atomic_error.code, FowErrorCode::OutOfBounds);
    assert!(!world.transient_reveals().contains_key(&allies));

    let bad_center = apply_recon_sweep_radius(&mut world, &allies, out_of_bounds_hex, 2)
        .expect_err("out-of-bounds center must fail");
    assert_eq!(bad_center.code, FowErrorCode::OutOfBounds);
    assert!(!world.transient_reveals().contains_key(&allies));
}

/// Verifies recon sweep deduplication, idempotency, `radius == 0`, corner clamping, effective
/// visibility union (`Persistent` dominates `Transient`), `iter_visible_hexes` exactness, and
/// isolated side clearing (`INV-1 / G-1`).
#[test]
fn transient_recon_sweeps_deduplicate_clamp_merge_and_clear_deterministically() {
    assert!(!HexVisibility::Unseen.is_visible());
    assert!(HexVisibility::Transient.is_visible());
    assert!(HexVisibility::Persistent.is_visible());

    let mut world = baseline_world(40);
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");
    let out_of_bounds_hex = HexId(9_999);

    assert_eq!(
        apply_recon_sweep(&mut world, &allies, &[hex_id(6, 3), hex_id(6, 3)])
            .expect("duplicate hexes deduplicate"),
        1
    );
    assert_eq!(
        apply_recon_sweep(&mut world, &allies, &[hex_id(6, 3)]).expect("idempotent re-sweep"),
        0
    );
    assert_eq!(
        apply_recon_sweep(&mut world, &allies, &[]).expect("empty sweep returns 0"),
        0
    );
    assert_eq!(
        apply_recon_sweep_radius(&mut world, &allies, hex_id(6, 2), 0)
            .expect("radius 0 reveals center only"),
        1
    );
    assert_eq!(
        apply_recon_sweep(&mut world, &allies, &[hex_id(7, 0), hex_id(0, 1)])
            .expect("initial sweep counts newly added hexes"),
        2
    );
    assert_eq!(
        apply_recon_sweep_radius(&mut world, &allies, hex_id(7, 4), 1)
            .expect("corner radius sweep clamps off-map hexes"),
        3
    );
    assert_eq!(
        apply_recon_sweep(&mut world, &axis, &[hex_id(0, 0)]).expect("axis sweep"),
        1
    );

    let allies_visibility = derive_side_visibility(&world, &allies).expect("derive allies");
    assert_eq!(allies_visibility.side_id(), &allies);
    assert_eq!(allies_visibility.map_width(), 8);
    assert_eq!(allies_visibility.map_height(), 5);
    assert_eq!(
        allies_visibility.visibility_of(hex_id(0, 1)),
        HexVisibility::Persistent
    );
    assert!(allies_visibility.is_persistent(hex_id(0, 1)));
    assert!(allies_visibility.is_transient(hex_id(0, 1)));
    assert_eq!(
        allies_visibility.visibility_of(hex_id(7, 0)),
        HexVisibility::Transient
    );
    assert!(allies_visibility.is_visible(hex_id(6, 2)));
    assert!(!allies_visibility.is_visible(hex_id(6, 1)));
    assert!(!allies_visibility.is_visible(out_of_bounds_hex));
    assert_eq!(
        allies_visibility.visibility_of(out_of_bounds_hex),
        HexVisibility::Unseen
    );

    let iterated_hexes: Vec<HexId> = allies_visibility.iter_visible_hexes().collect();
    let expected_visible_hexes: Vec<HexId> = (0..(8_u32 * 5_u32))
        .map(HexId)
        .filter(|&candidate_hex| allies_visibility.is_visible(candidate_hex))
        .collect();
    assert_eq!(iterated_hexes, expected_visible_hexes);
    assert_eq!(
        iterated_hexes.len() as u32,
        allies_visibility.visible_hex_count()
    );

    clear_side_transient_reveals(&mut world, &allies).expect("clear allies transient reveals");
    let cleared_allies = derive_side_visibility(&world, &allies).expect("re-derive allies");
    assert_eq!(
        cleared_allies.visibility_of(hex_id(7, 0)),
        HexVisibility::Unseen
    );
    assert_eq!(
        cleared_allies.visibility_of(hex_id(0, 1)),
        HexVisibility::Persistent
    );
    let axis_visibility = derive_side_visibility(&world, &axis).expect("axis transient preserved");
    assert_eq!(
        axis_visibility.visibility_of(hex_id(0, 0)),
        HexVisibility::Transient
    );
}

/// Verifies `is_last_active_power_on_side` across multi-power sides, capitulation, all-capitulated
/// sides, and unknown powers (`INV-1 / G-1`).
#[test]
fn is_last_active_power_on_side_handles_lexicographic_order_capitulation_and_unknown_power() {
    let mut world = baseline_world(50);

    assert!(!is_last_active_power_on_side(&world, &slug("uk")).expect("check uk"));
    assert!(is_last_active_power_on_side(&world, &slug("usa")).expect("check usa"));
    assert!(is_last_active_power_on_side(&world, &slug("germany")).expect("check germany"));

    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate usa");
    assert!(is_last_active_power_on_side(&world, &slug("uk")).expect("uk now last"));
    assert!(is_last_active_power_on_side(&world, &slug("usa")).expect("usa self-cap last"));

    world
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate uk");
    assert!(is_last_active_power_on_side(&world, &slug("uk")).expect("all-cap uk"));

    let unknown_error = is_last_active_power_on_side(&world, &slug("unknown_power"))
        .expect_err("unknown power must fail");
    assert_eq!(unknown_error.code, FowErrorCode::UnknownPower);
}

/// Verifies adding a port ship via `sim_core` immediately updates persistent visibility (`INV-1`).
#[test]
fn dynamically_added_port_ship_expands_persistent_visibility() {
    let mut world = baseline_world(51);
    world
        .set_hex_owner(hex_id(4, 0), Some(major_nation("uk")))
        .expect("capture (4, 0) port for UK");
    let ship_id = world.allocate_ship_id().expect("allocate ship");
    world
        .add_port_ship(
            ship_id,
            PortShipState {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: hex_id(4, 0),
                hp_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add UK destroyer at captured port (4, 0)");

    let allies_visibility = derive_side_visibility(&world, &slug("allies")).expect("derive allies");
    assert!(allies_visibility.is_persistent(hex_id(6, 0)));
    assert!(!allies_visibility.is_persistent(hex_id(7, 0)));
}

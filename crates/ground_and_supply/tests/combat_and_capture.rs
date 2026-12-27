//! Seeded ground combat (`resolve_ground_combat`) and hex capture reconciliation
//! (`capture_land_hex`) verification: Phase 1 preconditions, exact `u128` modifier and
//! `SimRngKey` casualty exchange, non-saturating and saturated `VeterancyXp`, fortification/loss/
//! support clamping, `CombatSupportInput` side gating and shore bombardment, destroyed
//! participants and nations, `FowSession` air-wing redaction, reachable retreat-trigger
//! boundaries, retreat selection total order, unowned retreat capture, encirclement loss/XP/
//! destruction, `Embarked` amphibious advance/repulse, capture `infra_damage` guards, friendly vs
//! hostile attachment handling, overrun `FieldHq` evacuation, and 4-class reparenting (`G-5`,
//! `INV-1`, `INV-3`, `INV-4`, `INV-5`).

mod common;

use std::collections::BTreeSet;

use common::{
    add_prewar_italy, major_nation, minor_nation, predict_base_combat_losses, sandbox_bundle,
    sandbox_hex_id, sandbox_world, slug, spawn_land_unit, with_action_seq,
};
use fog_of_war::{CombatDomain, CombatParticipantRef, FowSession};
use ground_and_supply::{
    CAPTURE_INFRA_DAMAGE_DELTA, ENCIRCLED_EXTRA_LOSS_BPS, FIELD_HQ_COMBAT_BONUS_BPS,
    GroundCombatRequest, GroundErrorCode, MAX_COMBAT_LOSS_BPS, MIN_COMBAT_LOSS_BPS,
    PHASE_GROUND_COMBAT, capture_land_hex, resolve_ground_combat,
};
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    CombatSupportInput, CommandNodeKind, CommandableEntityRef, DomainEvent, FixedAttachmentState,
    GroundUnitLocation, HexCoord, HexDir, HexId, MAX_VETERANCY_XP, PlayableSide, TerrainType,
    VeterancyXp, WeatherState, WorldState,
};

/// Constructs a standard `GroundCombatRequest` between adjacent land units at `attacker_hex` and
/// `target_hex`.
fn ground_request(
    attacker_slug: &str,
    attacker_hex: HexCoord,
    defender_slug: &str,
    target_hex: HexCoord,
) -> GroundCombatRequest {
    GroundCombatRequest {
        domain: CombatDomain::Ground,
        phase_id: PHASE_GROUND_COMBAT,
        attacker_id: slug(attacker_slug),
        attacker_hex: sandbox_hex_id(attacker_hex.x, attacker_hex.y),
        defender_id: slug(defender_slug),
        target_hex: sandbox_hex_id(target_hex.x, target_hex.y),
        allow_combat_support: true,
        allow_retreat: true,
        allow_advance_and_capture: true,
        extra_attacker_bps: 0,
        extra_defender_bps: 0,
    }
}

/// Assembles a UK transport task force at sea hex `(5, 5)` and embarks `unit_slug` onto it.
fn embark_uk_unit_on_channel(world: &mut WorldState, unit_slug: &str, task_force_slug: &str) {
    world
        .assemble_task_force(
            slug(task_force_slug),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK transport task force at (4, 5)");
    world
        .move_task_force(&slug(task_force_slug), sandbox_hex_id(5, 5), 3, false)
        .expect("move transport task force to (5, 5)");
    world
        .embark_ground_unit(&slug(unit_slug), &slug(task_force_slug))
        .expect("embark ground unit");
}

/// Transfers every UK- or Canada-owned land hex on `world` except `keep_hexes` to Germany.
fn transfer_uk_and_canada_hexes_except(world: &mut WorldState, keep_hexes: &[HexId]) {
    let uk_slot = world
        .hex_dynamic(sandbox_hex_id(0, 0))
        .expect("uk capital")
        .owner;
    let canada_slot = world
        .hex_dynamic(sandbox_hex_id(0, 2))
        .expect("canada capital")
        .owner;
    for hex_index in 0..world.hexes().len() {
        let hex_id = HexId(hex_index as u32);
        if keep_hexes.contains(&hex_id) {
            continue;
        }
        let owner = world.hex_dynamic(hex_id).expect("hex").owner;
        if owner == uk_slot || owner == canada_slot {
            world
                .set_hex_owner(hex_id, Some(major_nation("germany")))
                .expect("transfer non-candidate hex to germany");
        }
    }
}

/// Builds an isolated single-retreat-hex combat world (`uk` attacker at `(4, 2)` vs German
/// defender at `(5, 2)`, sole open German retreat hex at `(6, 2)`, both hexes supplied at `60`,
/// both units detached from Field HQs).
fn build_retreat_boundary_world(
    attacker_slug: &str,
    attacker_strength: u16,
    defender_strength: u16,
) -> WorldState {
    let mut world = sandbox_world(64);
    world
        .set_hex_owner(sandbox_hex_id(5, 2), Some(major_nation("germany")))
        .expect("germany owns (5, 2)");
    world
        .set_hex_owner(sandbox_hex_id(6, 2), Some(major_nation("germany")))
        .expect("germany owns retreat (6, 2)");
    for coordinate in [
        HexCoord::new(5, 1),
        HexCoord::new(6, 3),
        HexCoord::new(5, 3),
        HexCoord::new(4, 3),
    ] {
        world
            .set_hex_owner(
                world.hex_id(coordinate).expect("id"),
                Some(major_nation("uk")),
            )
            .expect("block other neighbors");
    }
    world
        .move_ground_unit(&slug(attacker_slug), sandbox_hex_id(4, 2), 4, false)
        .expect("place attacker at (4, 2)");
    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug(attacker_slug),
            },
            slug("uk_theater_west"),
        )
        .expect("detach attacker from HQ");
    world
        .set_ground_unit_strength_and_xp(
            &slug(attacker_slug),
            attacker_strength,
            VeterancyXp::ZERO,
            None,
            None,
        )
        .expect("set attacker strength");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 2), 4, false)
        .expect("place defender at (5, 2)");
    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("germany_infantry_1"),
            },
            slug("germany_theater_west"),
        )
        .expect("detach defender from HQ");
    world
        .set_ground_unit_strength_and_xp(
            &slug("germany_infantry_1"),
            defender_strength,
            VeterancyXp::ZERO,
            None,
            None,
        )
        .expect("set defender strength");
    world
        .set_hex_supply_level(sandbox_hex_id(4, 2), 60)
        .expect("supply 60");
    world
        .set_hex_supply_level(sandbox_hex_id(5, 2), 60)
        .expect("supply 60");
    world
}

/// Verifies `resolve_ground_combat` rejects post-victory worlds, invalid `LandHex` domains,
/// self-combat, adjacent `attacker_hex` mismatch, non-adjacent units, and non-belligerent targets
/// with zero mutation (`G-5`, `INV-3`).
#[test]
fn resolve_ground_combat_rejects_post_victory_domain_and_geometry_preconditions() {
    let mut victory_world = sandbox_world(50);
    victory_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place defender at (3, 1)");
    victory_world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let victory_hash = victory_world.compute_hash();
    assert_eq!(
        resolve_ground_combat(
            &mut victory_world,
            &ground_request(
                "uk_infantry_1",
                HexCoord::new(2, 1),
                "germany_infantry_1",
                HexCoord::new(3, 1),
            ),
        )
        .expect_err("post-victory combat must fail")
        .code,
        GroundErrorCode::PreconditionFailed
    );
    assert_eq!(victory_world.compute_hash(), victory_hash);

    let mut bundle = sandbox_bundle();
    add_prewar_italy(&mut bundle);
    let mut structural_world = WorldState::from_scenario(bundle, 51).expect("structural world");
    structural_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place German defender at (3, 1)");
    structural_world
        .move_ground_unit(&slug("italy_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place pre-war Italian unit at (3, 2)");
    let structural_hash = structural_world.compute_hash();
    let structural_cases = [
        (
            "naval_domain",
            GroundCombatRequest {
                domain: CombatDomain::Naval,
                ..ground_request(
                    "uk_infantry_1",
                    HexCoord::new(2, 1),
                    "germany_infantry_1",
                    HexCoord::new(3, 1),
                )
            },
        ),
        (
            "air_domain",
            GroundCombatRequest {
                domain: CombatDomain::Air,
                ..ground_request(
                    "uk_infantry_1",
                    HexCoord::new(2, 1),
                    "germany_infantry_1",
                    HexCoord::new(3, 1),
                )
            },
        ),
        (
            "strategic_bombing_domain",
            GroundCombatRequest {
                domain: CombatDomain::StrategicBombing,
                ..ground_request(
                    "uk_infantry_1",
                    HexCoord::new(2, 1),
                    "germany_infantry_1",
                    HexCoord::new(3, 1),
                )
            },
        ),
        (
            "amphibious_on_land_attacker",
            GroundCombatRequest {
                domain: CombatDomain::Amphibious,
                ..ground_request(
                    "uk_infantry_1",
                    HexCoord::new(2, 1),
                    "germany_infantry_1",
                    HexCoord::new(3, 1),
                )
            },
        ),
        (
            "attacker_equals_defender",
            ground_request(
                "uk_infantry_1",
                HexCoord::new(2, 1),
                "uk_infantry_1",
                HexCoord::new(2, 1),
            ),
        ),
        (
            "attacker_hex_mismatch_on_adjacent_land_hex",
            ground_request(
                "uk_infantry_1",
                HexCoord::new(3, 0),
                "germany_infantry_1",
                HexCoord::new(3, 1),
            ),
        ),
        (
            "non_adjacent_units",
            ground_request(
                "uk_infantry_1",
                HexCoord::new(2, 1),
                "germany_armor_1",
                HexCoord::new(9, 2),
            ),
        ),
        (
            "non_belligerent_target",
            ground_request(
                "uk_armor_1",
                HexCoord::new(2, 2),
                "italy_infantry_1",
                HexCoord::new(3, 2),
            ),
        ),
    ];
    for (label, request) in structural_cases {
        let error = resolve_ground_combat(&mut structural_world, &request)
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code, GroundErrorCode::PreconditionFailed, "{label}");
        assert_eq!(structural_world.compute_hash(), structural_hash, "{label}");
    }
}

/// Verifies `resolve_ground_combat` rejects non-`Amphibious` domains and capitulated aligned minor
/// attackers when the attacker is `Embarked`, with zero mutation (`G-5`, `INV-3`).
#[test]
fn resolve_ground_combat_rejects_non_amphibious_embarked_and_capitulated_embarked() {
    let mut embarked_world = sandbox_world(52);
    embark_uk_unit_on_channel(&mut embarked_world, "canada_infantry_1", "uk_amphib_tf");
    embarked_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 4), 4, false)
        .expect("place coastal defender at (5, 4)");
    let embarked_hash = embarked_world.compute_hash();
    for bad_domain in [CombatDomain::Ground, CombatDomain::SurpriseAmbush] {
        let request = GroundCombatRequest {
            domain: bad_domain,
            phase_id: PHASE_GROUND_COMBAT,
            attacker_id: slug("canada_infantry_1"),
            attacker_hex: sandbox_hex_id(5, 5),
            defender_id: slug("germany_infantry_1"),
            target_hex: sandbox_hex_id(5, 4),
            allow_combat_support: false,
            allow_retreat: false,
            allow_advance_and_capture: true,
            extra_attacker_bps: 0,
            extra_defender_bps: 0,
        };
        assert_eq!(
            resolve_ground_combat(&mut embarked_world, &request)
                .expect_err("non-Amphibious domain for Embarked attacker must fail")
                .code,
            GroundErrorCode::PreconditionFailed
        );
    }
    assert_eq!(embarked_world.compute_hash(), embarked_hash);

    embarked_world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada");
    let embarked_capitulated_hash = embarked_world.compute_hash();
    let embarked_capitulated_request = GroundCombatRequest {
        domain: CombatDomain::Amphibious,
        phase_id: PHASE_GROUND_COMBAT,
        attacker_id: slug("canada_infantry_1"),
        attacker_hex: sandbox_hex_id(5, 5),
        defender_id: slug("germany_infantry_1"),
        target_hex: sandbox_hex_id(5, 4),
        allow_combat_support: false,
        allow_retreat: false,
        allow_advance_and_capture: true,
        extra_attacker_bps: 0,
        extra_defender_bps: 0,
    };
    assert_eq!(
        resolve_ground_combat(&mut embarked_world, &embarked_capitulated_request)
            .expect_err("capitulated aligned minor Embarked attacker must fail")
            .code,
        GroundErrorCode::PreconditionFailed
    );
    assert_eq!(embarked_world.compute_hash(), embarked_capitulated_hash);
}

/// Verifies `resolve_ground_combat` rejects capitulated aligned minor `LandHex` attackers and
/// defenders with zero mutation (`G-5`, `INV-3`).
#[test]
fn resolve_ground_combat_rejects_capitulated_land_minor_attacker_and_defender() {
    let mut land_capitulated_world = sandbox_world(53);
    land_capitulated_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(1, 2), 4, false)
        .expect("place defender adjacent to canada at (0, 2)");
    land_capitulated_world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada");
    let land_capitulated_hash = land_capitulated_world.compute_hash();
    assert_eq!(
        resolve_ground_combat(
            &mut land_capitulated_world,
            &ground_request(
                "canada_infantry_1",
                HexCoord::new(0, 2),
                "germany_infantry_1",
                HexCoord::new(1, 2),
            ),
        )
        .expect_err("capitulated aligned minor LandHex attacker must fail")
        .code,
        GroundErrorCode::PreconditionFailed
    );
    assert_eq!(
        resolve_ground_combat(
            &mut land_capitulated_world,
            &ground_request(
                "germany_infantry_1",
                HexCoord::new(1, 2),
                "canada_infantry_1",
                HexCoord::new(0, 2),
            ),
        )
        .expect_err("capitulated aligned minor LandHex defender must fail")
        .code,
        GroundErrorCode::PreconditionFailed
    );
    assert_eq!(land_capitulated_world.compute_hash(), land_capitulated_hash);
}

/// Verifies exact deterministic `u128` combat formula across `refit_tier`, terrain, weather,
/// supply curve, river crossing, entrenchment, friendly vs ignored fort attachments, Direct
/// `FieldHq`, `VeterancyXp`, CAS `CombatSupportInput`, `action_seq` seeding, and participant
/// origin-hex recording (`G-5`, `INV-1`).
#[test]
fn resolve_ground_combat_matches_exact_modifiers_prng_and_participants() {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(2, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            river_edges: BTreeSet::from([HexDir::SE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 1),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Hills),
            initial_owner: Some(major_nation("germany")),
            fort_level: 2,
            river_edges: BTreeSet::from([HexDir::NW]),
            ..CanonicalHexOverride::default()
        },
    );
    let mut world = WorldState::from_scenario(bundle, 54).expect("world");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 1), 4, false)
        .expect("vacate (2, 1)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(2, 1), 5, false)
        .expect("place uk_armor_1 at (2, 1)");
    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
            slug("uk_hq_west"),
        )
        .expect("attach uk_armor_1 to uk_hq_west");
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_armor_1"),
            10_000,
            VeterancyXp::new(4_500).expect("Seasoned xp"),
            Some(1),
            None,
        )
        .expect("upgrade uk_armor_1 to tier 1 Seasoned");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place defender at (3, 1)");
    world
        .entrench_ground_unit(&slug("germany_infantry_1"), 2, false)
        .expect("entrench defender");
    world
        .set_ground_unit_strength_and_xp(
            &slug("germany_infantry_1"),
            10_000,
            VeterancyXp::new(2_500).expect("Regular xp"),
            None,
            None,
        )
        .expect("set Regular xp");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("att_german_fort"),
            owner_power: slug("germany"),
            hex: sandbox_hex_id(3, 1),
            fort_bonus: 2,
            aa_rating: 0,
            coastal_battery: 0,
        })
        .expect("add friendly German fort");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("att_uk_ignored_fort"),
            owner_power: slug("uk"),
            hex: sandbox_hex_id(3, 1),
            fort_bonus: 5,
            aa_rating: 0,
            coastal_battery: 0,
        })
        .expect("add non-friendly UK attachment");
    world
        .set_hex_supply_level(sandbox_hex_id(2, 1), 40)
        .expect("attacker supply 40");
    world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 60)
        .expect("defender supply 60");
    world
        .set_weather_zone_state(&slug("temperate"), WeatherState::SnowBlizzard)
        .expect("set SnowBlizzard");
    world
        .set_combat_support(CombatSupportInput {
            target_hex: sandbox_hex_id(3, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 1_500,
            cas_defense_penalty_bps: 1_000,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("set Allies CAS support");

    let mut world = with_action_seq(&world, 3);
    let attacker_stats = world
        .static_scenario()
        .effective_ground_stats(&slug("armor_div"), 1)
        .expect("tier-1 armor stats");
    let defender_stats = world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("infantry stats");
    let (expected_attacker_loss, expected_defender_loss) = predict_base_combat_losses(
        54,
        1,
        PHASE_GROUND_COMBAT,
        3,
        "uk_armor_1",
        "germany_infantry_1",
        attacker_stats,
        defender_stats,
        10_000,
        10_000,
        -500 - 2_500 - 2_000 + i64::from(FIELD_HQ_COMBAT_BONUS_BPS) + 1_000 + 1_500,
        2_500 + 1_000 + 2_000 + 4_000 + 500 - 1_000,
    );

    let mut request = ground_request(
        "uk_armor_1",
        HexCoord::new(2, 1),
        "germany_infantry_1",
        HexCoord::new(3, 1),
    );
    request.allow_retreat = false;
    request.allow_advance_and_capture = false;

    let outcome = resolve_ground_combat(&mut world, &request).expect("combat must succeed");
    assert_eq!(outcome.combat_reports.len(), 1);
    let report = &outcome.combat_reports[0];
    assert_eq!(
        report.attacker_losses_bps,
        u32::from(expected_attacker_loss)
    );
    assert_eq!(
        report.defender_losses_bps,
        u32::from(expected_defender_loss)
    );
    assert!(report.cas_applied);
    assert!(!report.shore_bombardment_applied);
    assert!(report.own_combat_support_summary.is_some());
    assert_eq!(
        report.attacker_nations,
        BTreeSet::from([major_nation("uk")])
    );
    assert_eq!(
        report.defender_nations,
        BTreeSet::from([major_nation("germany")])
    );

    let air_participant = report
        .attacker_participants
        .iter()
        .find(|entry| {
            entry.participant
                == CombatParticipantRef::AirWing {
                    id: slug("uk_air_wing_1"),
                }
        })
        .expect("supporting air wing included in attacker_participants");
    assert_eq!(air_participant.hex, HexCoord::new(0, 0));
    assert!(report.defender_participants.iter().any(|entry| {
        entry.participant
            == CombatParticipantRef::FixedAttachment {
                id: slug("att_german_fort"),
            }
    }));
    assert!(!report.defender_participants.iter().any(|entry| {
        entry.participant
            == CombatParticipantRef::FixedAttachment {
                id: slug("att_uk_ignored_fort"),
            }
    }));
}

/// Verifies exact non-saturating `VeterancyXp` gain `250 + (enemy_loss_bps / 20)` starting from
/// `0` XP for BOTH surviving attacker and surviving defender in standard combat (`G-5`).
#[test]
fn resolve_ground_combat_awards_exact_non_saturating_veterancy_xp_to_both_survivors() {
    let mut world = sandbox_world(55);
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place defender at (3, 1)");
    world
        .set_hex_supply_level(sandbox_hex_id(2, 1), 60)
        .expect("attacker supply 60");
    world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 60)
        .expect("defender supply 60");

    let mut request = ground_request(
        "uk_infantry_1",
        HexCoord::new(2, 1),
        "germany_infantry_1",
        HexCoord::new(3, 1),
    );
    request.allow_retreat = false;
    request.allow_advance_and_capture = false;

    let outcome = resolve_ground_combat(&mut world, &request).expect("combat must succeed");
    let report = &outcome.combat_reports[0];
    let expected_attacker_xp = 250 + (report.defender_losses_bps / 20);
    let expected_defender_xp = 250 + (report.attacker_losses_bps / 20);

    assert_eq!(
        world.entities().ground_units["uk_infantry_1"]
            .veterancy
            .get(),
        expected_attacker_xp,
        "surviving attacker XP must equal 250 + defender_losses_bps / 20"
    );
    assert_eq!(
        world.entities().ground_units["germany_infantry_1"]
            .veterancy
            .get(),
        expected_defender_xp,
        "surviving defender XP must equal 250 + attacker_losses_bps / 20"
    );
}

/// Verifies fortification cap `min(6_000, 1_000 * total_fort)` (`total_fort == 7`) and strait
/// crossing penalty `-3_500` on `CombatDomain::Ground` (`G-5`).
#[test]
fn resolve_ground_combat_caps_fortifications_and_applies_ground_strait_penalty() {
    let mut strait_bundle = sandbox_bundle();
    strait_bundle.map.hex_overrides.insert(
        sandbox_hex_id(2, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            strait_edges: BTreeSet::from([HexDir::SE]),
            ..CanonicalHexOverride::default()
        },
    );
    strait_bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            fort_level: 3,
            strait_edges: BTreeSet::from([HexDir::NW]),
            ..CanonicalHexOverride::default()
        },
    );
    let mut strait_world = WorldState::from_scenario(strait_bundle, 56).expect("strait world");
    strait_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place defender at (3, 1)");
    strait_world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("att_fort_four"),
            owner_power: slug("germany"),
            hex: sandbox_hex_id(3, 1),
            fort_bonus: 4,
            aa_rating: 0,
            coastal_battery: 0,
        })
        .expect("add fort_bonus 4 attachment");
    strait_world
        .set_hex_supply_level(sandbox_hex_id(2, 1), 60)
        .expect("supply 60");
    strait_world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 60)
        .expect("supply 60");
    let infantry_stats = strait_world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("infantry stats");
    let expected_strait = predict_base_combat_losses(
        56,
        1,
        PHASE_GROUND_COMBAT,
        0,
        "uk_infantry_1",
        "germany_infantry_1",
        infantry_stats,
        infantry_stats,
        10_000,
        10_000,
        -3_500 + i64::from(FIELD_HQ_COMBAT_BONUS_BPS),
        6_000,
    );
    let mut strait_request = ground_request(
        "uk_infantry_1",
        HexCoord::new(2, 1),
        "germany_infantry_1",
        HexCoord::new(3, 1),
    );
    strait_request.allow_retreat = false;
    strait_request.allow_advance_and_capture = false;
    let strait_outcome = resolve_ground_combat(&mut strait_world, &strait_request).expect("strait");
    assert_eq!(
        strait_outcome.combat_reports[0].attacker_losses_bps,
        u32::from(expected_strait.0)
    );
    assert_eq!(
        strait_outcome.combat_reports[0].defender_losses_bps,
        u32::from(expected_strait.1)
    );
}

/// Verifies Direct `FieldHq` combat bonus applies strictly at `hex_distance <= 5` (`+1_500`) and
/// drops to `0` at distance `6` (`G-5`).
#[test]
fn resolve_ground_combat_enforces_field_hq_range_five_versus_six() {
    for (label, hq_coordinate, expected_hq_bonus) in [
        ("field_hq_distance_five", HexCoord::new(1, 1), 1_500_i64),
        ("field_hq_distance_six", HexCoord::new(0, 1), 0_i64),
    ] {
        let mut range_world = sandbox_world(57);
        range_world
            .move_field_hq(
                &slug("uk_hq_west"),
                sandbox_hex_id(hq_coordinate.x, hq_coordinate.y),
            )
            .expect("position uk_hq_west");
        range_world
            .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(6, 1), 4, false)
            .expect("place attacker at (6, 1)");
        range_world
            .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(7, 1), 4, false)
            .expect("place defender at (7, 1)");
        range_world
            .reassign_command(
                CommandableEntityRef::GroundUnit {
                    id: slug("germany_infantry_1"),
                },
                slug("germany_theater_west"),
            )
            .expect("detach defender from HQ");
        range_world
            .set_hex_supply_level(sandbox_hex_id(6, 1), 60)
            .expect("supply 60");
        range_world
            .set_hex_supply_level(sandbox_hex_id(7, 1), 60)
            .expect("supply 60");
        let infantry_stats = range_world
            .static_scenario()
            .effective_ground_stats(&slug("infantry_div"), 0)
            .expect("infantry stats");
        let expected_range = predict_base_combat_losses(
            57,
            1,
            PHASE_GROUND_COMBAT,
            0,
            "uk_infantry_1",
            "germany_infantry_1",
            infantry_stats,
            infantry_stats,
            10_000,
            10_000,
            expected_hq_bonus,
            0,
        );
        let mut range_request = ground_request(
            "uk_infantry_1",
            HexCoord::new(6, 1),
            "germany_infantry_1",
            HexCoord::new(7, 1),
        );
        range_request.allow_retreat = false;
        range_request.allow_advance_and_capture = false;
        let range_outcome = resolve_ground_combat(&mut range_world, &range_request).expect(label);
        assert_eq!(
            range_outcome.combat_reports[0].attacker_losses_bps,
            u32::from(expected_range.0),
            "{label}"
        );
        assert_eq!(
            range_outcome.combat_reports[0].defender_losses_bps,
            u32::from(expected_range.1),
            "{label}"
        );
    }
}

/// Verifies extreme modifier disparity clamps exchange casualties to
/// `[MIN_COMBAT_LOSS_BPS = 200, MAX_COMBAT_LOSS_BPS = 8_000]` (`G-5`).
#[test]
fn resolve_ground_combat_clamps_losses_to_min_and_max_bounds() {
    let mut clamp_world = sandbox_world(58);
    clamp_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place defender at (3, 2)");
    let clamp_request = GroundCombatRequest {
        domain: CombatDomain::Ground,
        phase_id: PHASE_GROUND_COMBAT,
        attacker_id: slug("uk_armor_1"),
        attacker_hex: sandbox_hex_id(2, 2),
        defender_id: slug("germany_infantry_1"),
        target_hex: sandbox_hex_id(3, 2),
        allow_combat_support: false,
        allow_retreat: false,
        allow_advance_and_capture: false,
        extra_attacker_bps: 90_000,
        extra_defender_bps: -9_000,
    };
    let clamp_outcome =
        resolve_ground_combat(&mut clamp_world, &clamp_request).expect("extreme combat");
    assert_eq!(
        clamp_outcome.combat_reports[0].attacker_losses_bps,
        u32::from(MIN_COMBAT_LOSS_BPS)
    );
    assert_eq!(
        clamp_outcome.combat_reports[0].defender_losses_bps,
        u32::from(MAX_COMBAT_LOSS_BPS)
    );
}

/// Verifies `CombatSupportInput` whose `attacker_side` does not match the attacking unit's
/// `PlayableSide` is completely ignored (`G-5`, `INV-2`).
#[test]
fn resolve_ground_combat_ignores_mismatched_attacker_side_combat_support() {
    let mut mismatch_world = sandbox_world(59);
    mismatch_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place defender at (3, 1)");
    mismatch_world
        .set_hex_supply_level(sandbox_hex_id(2, 1), 60)
        .expect("supply 60");
    mismatch_world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 60)
        .expect("supply 60");
    mismatch_world
        .set_combat_support(CombatSupportInput {
            target_hex: sandbox_hex_id(3, 1),
            attacker_side: PlayableSide::Axis,
            cas_attack_bonus_bps: 5_000,
            cas_defense_penalty_bps: 4_000,
            shore_bombardment_attack_bonus_bps: 2_000,
            shore_bombardment_defense_penalty_bps: 2_000,
            supporting_air_wings: BTreeSet::from([slug("germany_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("set mismatched Axis support");
    let infantry_stats = mismatch_world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("infantry stats");
    let expected_unassisted = predict_base_combat_losses(
        59,
        1,
        PHASE_GROUND_COMBAT,
        0,
        "uk_infantry_1",
        "germany_infantry_1",
        infantry_stats,
        infantry_stats,
        10_000,
        10_000,
        i64::from(FIELD_HQ_COMBAT_BONUS_BPS),
        0,
    );
    let mut mismatch_request = ground_request(
        "uk_infantry_1",
        HexCoord::new(2, 1),
        "germany_infantry_1",
        HexCoord::new(3, 1),
    );
    mismatch_request.allow_retreat = false;
    mismatch_request.allow_advance_and_capture = false;
    let mismatch_outcome =
        resolve_ground_combat(&mut mismatch_world, &mismatch_request).expect("mismatch combat");
    let mismatch_report = &mismatch_outcome.combat_reports[0];
    assert!(!mismatch_report.cas_applied);
    assert!(!mismatch_report.shore_bombardment_applied);
    assert!(mismatch_report.own_combat_support_summary.is_none());
    assert_eq!(
        mismatch_report.attacker_losses_bps,
        u32::from(expected_unassisted.0)
    );
    assert_eq!(
        mismatch_report.defender_losses_bps,
        u32::from(expected_unassisted.1)
    );
}

/// Verifies matching shore bombardment `TaskForceId` records its live `sea_hex` participant entry
/// and out-of-range support bonuses/penalties clamp to `[-5_000, 10_000]` and `[0, 8_000]`
/// (`G-5`, `INV-2`).
#[test]
fn resolve_ground_combat_applies_shore_bombardment_and_clamps_support_modifiers() {
    let mut support_bundle = sandbox_bundle();
    support_bundle.map.hex_overrides.insert(
        sandbox_hex_id(5, 4),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Mountain),
            initial_owner: Some(major_nation("germany")),
            fort_level: 2,
            ..CanonicalHexOverride::default()
        },
    );
    let mut support_world = WorldState::from_scenario(support_bundle, 60).expect("support world");
    support_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 4), 4, false)
        .expect("place attacker at (4, 4)");
    support_world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("uk_infantry_1"),
            },
            slug("uk_theater_west"),
        )
        .expect("detach attacker from HQ");
    support_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 4), 4, false)
        .expect("place defender at (5, 4)");
    support_world
        .entrench_ground_unit(&slug("germany_infantry_1"), 3, false)
        .expect("entrench defender");
    support_world
        .set_hex_supply_level(sandbox_hex_id(4, 4), 60)
        .expect("supply 60");
    support_world
        .set_hex_supply_level(sandbox_hex_id(5, 4), 60)
        .expect("supply 60");
    support_world
        .assemble_task_force(
            slug("uk_shore_tf"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_destroyer_1")],
        )
        .expect("assemble shore bombardment TF");
    support_world
        .move_task_force(&slug("uk_shore_tf"), sandbox_hex_id(5, 5), 5, false)
        .expect("move shore TF to (5, 5)");
    support_world
        .set_combat_support(CombatSupportInput {
            target_hex: sandbox_hex_id(5, 4),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 20_000,
            cas_defense_penalty_bps: 15_000,
            shore_bombardment_attack_bonus_bps: -9_000,
            shore_bombardment_defense_penalty_bps: -2_000,
            supporting_air_wings: BTreeSet::new(),
            supporting_task_forces: BTreeSet::from([slug("uk_shore_tf")]),
        })
        .expect("set clamped support with shore TF");

    let infantry_stats = support_world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("infantry stats");
    let expected_clamped = predict_base_combat_losses(
        60,
        1,
        PHASE_GROUND_COMBAT,
        0,
        "uk_infantry_1",
        "germany_infantry_1",
        infantry_stats,
        infantry_stats,
        10_000,
        10_000,
        5_000,
        2_000,
    );
    let mut support_request = ground_request(
        "uk_infantry_1",
        HexCoord::new(4, 4),
        "germany_infantry_1",
        HexCoord::new(5, 4),
    );
    support_request.allow_retreat = false;
    support_request.allow_advance_and_capture = false;
    let support_outcome =
        resolve_ground_combat(&mut support_world, &support_request).expect("clamped support");
    let support_report = &support_outcome.combat_reports[0];
    assert!(support_report.cas_applied);
    assert!(support_report.shore_bombardment_applied);
    assert!(support_report.own_combat_support_summary.is_some());
    assert_eq!(
        support_report.attacker_losses_bps,
        u32::from(expected_clamped.0)
    );
    assert_eq!(
        support_report.defender_losses_bps,
        u32::from(expected_clamped.1)
    );
    let task_force_participant = support_report
        .attacker_participants
        .iter()
        .find(|entry| {
            entry.participant
                == CombatParticipantRef::TaskForce {
                    id: slug("uk_shore_tf"),
                }
        })
        .expect("supporting task force must appear in attacker_participants");
    assert_eq!(
        task_force_participant.hex,
        HexCoord::new(5, 5),
        "supporting task force must record live sea_hex, never target_hex"
    );
}

/// Verifies `RawCombatReport` exact `attacker_destroyed`, `defender_destroyed` (including a
/// `fort_bonus == 0` non-friendly `FixedAttachmentState` removed upon `target_hex` capture),
/// `attacker_nations`, `defender_nations`, and `infra_damage_delta` (`G-5`).
#[test]
fn resolve_ground_combat_populates_destroyed_participants_nations_and_capture_delta() {
    // Subcase A: Defender and fort_bonus == 0 attachment destroyed on capture of road hex (3, 1).
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            road: true,
            ..CanonicalHexOverride::default()
        },
    );
    let mut world = WorldState::from_scenario(bundle, 61).expect("world");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place weak defender at (3, 1)");
    world
        .set_ground_unit_strength_and_xp(
            &slug("germany_infantry_1"),
            500,
            VeterancyXp::ZERO,
            None,
            None,
        )
        .expect("weaken defender");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("att_zero_fort_aa"),
            owner_power: slug("germany"),
            hex: sandbox_hex_id(3, 1),
            fort_bonus: 0,
            aa_rating: 3,
            coastal_battery: 0,
        })
        .expect("add fort_bonus == 0 attachment");

    let capture_outcome = resolve_ground_combat(
        &mut world,
        &ground_request(
            "uk_infantry_1",
            HexCoord::new(2, 1),
            "germany_infantry_1",
            HexCoord::new(3, 1),
        ),
    )
    .expect("capture combat");
    let report = &capture_outcome.combat_reports[0];
    assert!(report.hex_captured);
    assert_eq!(report.infra_damage_delta, CAPTURE_INFRA_DAMAGE_DELTA);
    assert!(report.attacker_destroyed.is_empty());
    assert_eq!(
        report.attacker_nations,
        BTreeSet::from([major_nation("uk")])
    );
    assert_eq!(
        report.defender_nations,
        BTreeSet::from([major_nation("germany")])
    );
    assert!(report.defender_destroyed.iter().any(|entry| {
        entry.participant
            == CombatParticipantRef::GroundUnit {
                id: slug("germany_infantry_1"),
            }
            && entry.hex == HexCoord::new(3, 1)
    }));
    assert!(
        !report.defender_participants.iter().any(|entry| {
            entry.participant
                == CombatParticipantRef::FixedAttachment {
                    id: slug("att_zero_fort_aa"),
                }
        }),
        "fort_bonus == 0 attachment must not appear in defender_participants"
    );
    assert!(report.defender_destroyed.iter().any(|entry| {
        entry.participant
            == CombatParticipantRef::FixedAttachment {
                id: slug("att_zero_fort_aa"),
            }
            && entry.hex == HexCoord::new(3, 1)
    }));

    // Subcase B: Attacker destroyed populates attacker_destroyed at pre-combat attacker_hex.
    let mut attacker_loss_world = sandbox_world(62);
    attacker_loss_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place defender at (3, 1)");
    attacker_loss_world
        .set_ground_unit_strength_and_xp(&slug("uk_infantry_1"), 200, VeterancyXp::ZERO, None, None)
        .expect("weaken attacker to 200 bps");
    let loss_outcome = resolve_ground_combat(
        &mut attacker_loss_world,
        &ground_request(
            "uk_infantry_1",
            HexCoord::new(2, 1),
            "germany_infantry_1",
            HexCoord::new(3, 1),
        ),
    )
    .expect("attacker destruction combat");
    let loss_report = &loss_outcome.combat_reports[0];
    assert_eq!(loss_report.attacker_destroyed.len(), 1);
    assert_eq!(
        loss_report.attacker_destroyed[0].participant,
        CombatParticipantRef::GroundUnit {
            id: slug("uk_infantry_1")
        }
    );
    assert_eq!(loss_report.attacker_destroyed[0].hex, HexCoord::new(2, 1));
    assert_eq!(
        loss_report.attacker_nations,
        BTreeSet::from([major_nation("uk")])
    );
}

/// Verifies `FowSession` redacts an unspotted remote supporting `AirWing` and
/// `own_combat_support_summary` from the defending side's filtered `CombatReport` (`G-5`,
/// `INV-2`).
#[test]
fn fow_session_redacts_unspotted_supporting_air_wing_and_support_summary_for_defender() {
    let mut session = FowSession::new(sandbox_world(63));
    session
        .mutate_world(|world_ref| {
            world_ref
                .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 1), 4, false)
                .expect("place defender");
            world_ref
                .set_combat_support(CombatSupportInput {
                    target_hex: sandbox_hex_id(3, 1),
                    attacker_side: PlayableSide::Allies,
                    cas_attack_bonus_bps: 1_000,
                    cas_defense_penalty_bps: 0,
                    shore_bombardment_attack_bonus_bps: 0,
                    shore_bombardment_defense_penalty_bps: 0,
                    supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
                    supporting_task_forces: BTreeSet::new(),
                })
                .expect("set CAS");
            let outcome = resolve_ground_combat(
                world_ref,
                &ground_request(
                    "uk_infantry_1",
                    HexCoord::new(2, 1),
                    "germany_infantry_1",
                    HexCoord::new(3, 1),
                ),
            )
            .expect("resolve combat");
            Ok(((), outcome.events, outcome.combat_reports))
        })
        .expect("mutate_world combat");

    let axis_reports = session
        .combat_reports(&slug("axis"))
        .expect("axis combat reports");
    assert_eq!(axis_reports.reports.len(), 1);
    assert!(axis_reports.reports[0].own_combat_support_summary.is_none());
    assert!(!axis_reports.reports[0].attacker_participants.contains(
        &CombatParticipantRef::AirWing {
            id: slug("uk_air_wing_1")
        }
    ));
}

/// Asserts that `predict_base_combat_losses` places a retreat-trigger case squarely in its
/// intended mathematical quadrant before executing `resolve_ground_combat`.
fn assert_retreat_boundary_quadrant(
    label: &str,
    attacker_strength: u16,
    defender_strength: u16,
    predicted_attacker_loss: u16,
    predicted_defender_loss: u16,
) {
    let predicted_post_strength = defender_strength - predicted_defender_loss;
    match label {
        "def_gt_atk_high_loss_high_post_strength_retreats" => assert!(
            predicted_defender_loss > predicted_attacker_loss
                && predicted_defender_loss >= 1_500
                && predicted_post_strength >= 5_000,
            "{label}: ({predicted_attacker_loss}, {predicted_defender_loss})"
        ),
        "def_gt_atk_high_loss_low_post_strength_retreats" => assert!(
            predicted_defender_loss > predicted_attacker_loss
                && predicted_defender_loss >= 1_500
                && predicted_post_strength < 5_000,
            "{label}: ({predicted_attacker_loss}, {predicted_defender_loss})"
        ),
        "def_le_atk_high_loss_low_post_strength_holds" => assert!(
            predicted_defender_loss <= predicted_attacker_loss
                && predicted_defender_loss >= 1_500
                && predicted_post_strength < 5_000,
            "{label}: ({predicted_attacker_loss}, {predicted_defender_loss})"
        ),
        "def_le_atk_low_loss_high_post_strength_holds" => assert!(
            predicted_defender_loss <= predicted_attacker_loss
                && predicted_defender_loss < 1_500
                && predicted_post_strength >= 5_000,
            "{label}: ({predicted_attacker_loss}, {predicted_defender_loss})"
        ),
        "def_le_atk_low_loss_low_post_strength_holds" => assert!(
            predicted_defender_loss <= predicted_attacker_loss
                && predicted_defender_loss < 1_500
                && predicted_post_strength < 5_000,
            "{label}: ({predicted_attacker_loss}, {predicted_defender_loss})"
        ),
        "attacker_destroyed_blocks_retreat" => assert!(
            predicted_attacker_loss == attacker_strength
                && predicted_defender_loss > predicted_attacker_loss
                && predicted_post_strength > 0,
            "{label}: ({predicted_attacker_loss}, {predicted_defender_loss})"
        ),
        _ => {}
    }
}

/// Verifies every mathematically reachable off-diagonal retreat-trigger boundary (under
/// `BASE_EXCHANGE_LOSS_BPS = 2_000 > RETREAT_TRIGGER_LOSS_BPS = 1_500`, `def_loss > atk_loss`
/// with both units surviving forces `def_loss >= 2_000`, so `def_loss > atk_loss && def_loss <
/// 1_500` is algebraically unreachable) (`G-5`).
#[test]
fn resolve_ground_combat_enforces_reachable_retreat_trigger_boundaries() {
    let cases = [
        (
            "def_gt_atk_high_loss_high_post_strength_retreats",
            "uk_armor_1",
            10_000_u16,
            10_000_u16,
            2_000_i32,
            0_i32,
            true,
            true,
        ),
        (
            "def_gt_atk_high_loss_low_post_strength_retreats",
            "uk_armor_1",
            10_000,
            10_000,
            25_000,
            0,
            true,
            true,
        ),
        (
            "def_le_atk_high_loss_low_post_strength_holds",
            "uk_infantry_1",
            10_000,
            5_500,
            0,
            6_000,
            true,
            false,
        ),
        (
            "def_le_atk_low_loss_high_post_strength_holds",
            "uk_infantry_1",
            10_000,
            10_000,
            0,
            15_000,
            true,
            false,
        ),
        (
            "def_le_atk_low_loss_low_post_strength_holds",
            "uk_infantry_1",
            10_000,
            4_500,
            0,
            30_000,
            true,
            false,
        ),
        (
            "attacker_destroyed_blocks_retreat",
            "uk_armor_1",
            300,
            10_000,
            90_000,
            -9_000,
            true,
            false,
        ),
        (
            "allow_retreat_false_blocks_retreat",
            "uk_armor_1",
            10_000,
            10_000,
            15_000,
            0,
            false,
            false,
        ),
    ];

    let reference_world = sandbox_world(64);
    let defender_stats = reference_world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("defender stats");
    for (
        label,
        attacker_slug,
        attacker_strength,
        defender_strength,
        extra_attacker_bps,
        extra_defender_bps,
        _,
        _,
    ) in cases
    {
        let attacker_stats = reference_world
            .static_scenario()
            .effective_ground_stats(
                &reference_world.entities().ground_units[attacker_slug].unit_type_id,
                0,
            )
            .expect("attacker stats");
        let (predicted_attacker_loss, predicted_defender_loss) = predict_base_combat_losses(
            64,
            1,
            PHASE_GROUND_COMBAT,
            0,
            attacker_slug,
            "germany_infantry_1",
            attacker_stats,
            defender_stats,
            attacker_strength,
            defender_strength,
            i64::from(extra_attacker_bps),
            i64::from(extra_defender_bps),
        );
        assert_retreat_boundary_quadrant(
            label,
            attacker_strength,
            defender_strength,
            predicted_attacker_loss,
            predicted_defender_loss,
        );
    }

    for (
        label,
        attacker_slug,
        attacker_strength,
        defender_strength,
        extra_attacker_bps,
        extra_defender_bps,
        allow_retreat,
        expect_retreat,
    ) in cases
    {
        let mut world =
            build_retreat_boundary_world(attacker_slug, attacker_strength, defender_strength);
        let mut request = ground_request(
            attacker_slug,
            HexCoord::new(4, 2),
            "germany_infantry_1",
            HexCoord::new(5, 2),
        );
        request.allow_retreat = allow_retreat;
        request.extra_attacker_bps = extra_attacker_bps;
        request.extra_defender_bps = extra_defender_bps;

        resolve_ground_combat(&mut world, &request).expect(label);
        let expected_defender_hex = if expect_retreat {
            sandbox_hex_id(6, 2)
        } else {
            sandbox_hex_id(5, 2)
        };
        assert_eq!(
            world.entities().ground_units["germany_infantry_1"].location,
            GroundUnitLocation::LandHex {
                hex: expected_defender_hex
            },
            "{label}"
        );
    }
}

/// Verifies deterministic retreat candidate selection maximizing `(not_in_hostile_zoc,
/// supply_level)` with lowest `HexId` tie-breaker (`G-5`, `INV-4`).
#[test]
fn resolve_ground_combat_selects_retreat_by_zoc_supply_and_lowest_hex_id() {
    // Case A: non-ZOC (6, 3) [supply 20] beats hostile-ZOC (5, 1) [supply 90].
    let mut zoc_world = sandbox_world(65);
    for (coordinate, supply_level) in [
        (HexCoord::new(5, 2), 50),
        (HexCoord::new(5, 1), 90),
        (HexCoord::new(6, 3), 20),
    ] {
        let hex_id = zoc_world.hex_id(coordinate).expect("id");
        zoc_world
            .set_hex_owner(hex_id, Some(major_nation("germany")))
            .expect("germany owns candidate");
        zoc_world
            .set_hex_supply_level(hex_id, supply_level)
            .expect("set supply");
    }
    for coordinate in [
        HexCoord::new(6, 2),
        HexCoord::new(5, 3),
        HexCoord::new(4, 3),
    ] {
        zoc_world
            .set_hex_owner(
                zoc_world.hex_id(coordinate).expect("id"),
                Some(major_nation("uk")),
            )
            .expect("block neighbor");
    }
    spawn_land_unit(
        &mut zoc_world,
        "uk_zoc_flank",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 0),
        10_000,
        0,
    );
    zoc_world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(4, 2), 5, false)
        .expect("place attacker");
    zoc_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 2), 4, true)
        .expect("place defender");
    let mut zoc_request = ground_request(
        "uk_armor_1",
        HexCoord::new(4, 2),
        "germany_infantry_1",
        HexCoord::new(5, 2),
    );
    zoc_request.extra_attacker_bps = 15_000;
    resolve_ground_combat(&mut zoc_world, &zoc_request).expect("zoc vs supply retreat");
    assert_eq!(
        zoc_world.entities().ground_units["germany_infantry_1"].location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 3)
        },
        "not_in_hostile_zoc must override higher supply_level"
    );

    // Case B & C: Higher supply beats lower HexId; equal (zoc, supply) breaks tie by lowest HexId.
    for (label, supply_6_2, supply_6_3, expected_coordinate) in [
        ("higher_supply_wins", 30_u16, 60_u16, HexCoord::new(6, 3)),
        ("lowest_hex_id_tie_break", 40, 40, HexCoord::new(6, 2)),
    ] {
        let mut world = sandbox_world(66);
        world
            .set_hex_owner(sandbox_hex_id(5, 2), Some(major_nation("germany")))
            .expect("germany owns (5, 2)");
        world
            .set_hex_owner(sandbox_hex_id(6, 2), Some(major_nation("germany")))
            .expect("germany owns (6, 2)");
        world
            .set_hex_owner(sandbox_hex_id(6, 3), Some(major_nation("germany")))
            .expect("germany owns (6, 3)");
        world
            .set_hex_supply_level(sandbox_hex_id(6, 2), supply_6_2)
            .expect("supply (6, 2)");
        world
            .set_hex_supply_level(sandbox_hex_id(6, 3), supply_6_3)
            .expect("supply (6, 3)");
        for coordinate in [
            HexCoord::new(5, 1),
            HexCoord::new(5, 3),
            HexCoord::new(4, 3),
        ] {
            world
                .set_hex_owner(
                    world.hex_id(coordinate).expect("id"),
                    Some(major_nation("uk")),
                )
                .expect("block non-candidate");
        }
        world
            .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(4, 2), 5, false)
            .expect("place attacker");
        world
            .entrench_ground_unit(&slug("uk_armor_1"), 2, false)
            .expect("entrench attacker");
        world
            .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 2), 4, true)
            .expect("place defender with has_acted = true");
        world
            .entrench_ground_unit(&slug("germany_infantry_1"), 3, true)
            .expect("entrench defender");

        let mut request = ground_request(
            "uk_armor_1",
            HexCoord::new(4, 2),
            "germany_infantry_1",
            HexCoord::new(5, 2),
        );
        request.extra_attacker_bps = 15_000;
        let outcome = resolve_ground_combat(&mut world, &request).expect(label);

        let retreated = &world.entities().ground_units["germany_infantry_1"];
        assert_eq!(
            retreated.location,
            GroundUnitLocation::LandHex {
                hex: sandbox_hex_id(expected_coordinate.x, expected_coordinate.y)
            },
            "{label}"
        );
        assert_eq!(retreated.entrenchment, 0);
        assert_eq!(retreated.movement_points_remaining, 0);
        assert!(retreated.has_acted);
        let advanced = &world.entities().ground_units["uk_armor_1"];
        assert_eq!(
            advanced.location,
            GroundUnitLocation::LandHex {
                hex: sandbox_hex_id(5, 2)
            }
        );
        assert_eq!(advanced.entrenchment, 0);
        assert!(outcome.combat_reports[0].hex_captured);
        world.verify_cinv6().expect("CINV-6 holds");
    }
}

/// Verifies retreating onto an unowned hex claims ownership via `capture_land_hex` while leaving
/// `RawCombatReport::hex_captured == false` when `allow_advance_and_capture == false` (`G-5`).
#[test]
fn resolve_ground_combat_retreat_captures_unowned_hex_without_setting_report_hex_captured() {
    let mut world = sandbox_world(67);
    world
        .set_hex_owner(sandbox_hex_id(5, 2), Some(major_nation("germany")))
        .expect("germany owns (5, 2)");
    for coordinate in [
        HexCoord::new(5, 1),
        HexCoord::new(6, 3),
        HexCoord::new(5, 3),
        HexCoord::new(4, 3),
    ] {
        world
            .set_hex_owner(
                world.hex_id(coordinate).expect("id"),
                Some(major_nation("uk")),
            )
            .expect("block non-target retreat hex");
    }
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(4, 2), 5, false)
        .expect("place attacker");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 2), 4, false)
        .expect("place defender");
    let mut request = ground_request(
        "uk_armor_1",
        HexCoord::new(4, 2),
        "germany_infantry_1",
        HexCoord::new(5, 2),
    );
    request.extra_attacker_bps = 15_000;
    request.allow_advance_and_capture = false;

    let outcome = resolve_ground_combat(&mut world, &request).expect("unowned retreat combat");
    let retreated_defender = &world.entities().ground_units["germany_infantry_1"];
    assert_eq!(
        retreated_defender.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 2)
        }
    );
    assert!(
        !retreated_defender.has_acted,
        "retreat must preserve prior has_acted = false"
    );
    assert!(
        world
            .hex_dynamic(sandbox_hex_id(6, 2))
            .expect("(6, 2)")
            .owner
            .is_some()
    );
    assert!(!outcome.combat_reports[0].hex_captured);
    assert!(outcome.events.iter().any(|entry| matches!(
        entry.event,
        DomainEvent::HexCaptured {
            hex,
            old_owner: None,
            ..
        } if hex == HexCoord::new(6, 2)
    )));
}

/// Verifies encircled defender suffers `+1_500` `ENCIRCLED_EXTRA_LOSS_BPS` included in both
/// `defender_losses_bps` and non-saturating attacker `VeterancyXp` (`0 -> 725`), saturates at
/// `MAX_VETERANCY_XP`, and destroys a `9_000`-bps defender enabling attacker advance and capture
/// (`G-5`, `INV-4`).
#[test]
fn resolve_ground_combat_encirclement_adds_extra_loss_xp_and_destroys_low_strength_defender() {
    let build_encircled = |match_seed: u64, attacker_xp: u32, defender_strength: u16| {
        let mut world = sandbox_world(match_seed);
        world
            .set_hex_owner(sandbox_hex_id(5, 2), Some(major_nation("germany")))
            .expect("germany owns (5, 2)");
        for coordinate in [
            HexCoord::new(5, 1),
            HexCoord::new(6, 2),
            HexCoord::new(6, 3),
            HexCoord::new(5, 3),
            HexCoord::new(4, 3),
        ] {
            world
                .set_hex_owner(
                    world.hex_id(coordinate).expect("id"),
                    Some(major_nation("uk")),
                )
                .expect("encircle (5, 2)");
        }
        world
            .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(4, 2), 5, false)
            .expect("place attacker");
        world
            .set_ground_unit_strength_and_xp(
                &slug("uk_armor_1"),
                10_000,
                VeterancyXp::new(attacker_xp).expect("xp"),
                None,
                None,
            )
            .expect("set attacker xp");
        world
            .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 2), 4, false)
            .expect("place defender");
        world
            .set_ground_unit_strength_and_xp(
                &slug("germany_infantry_1"),
                defender_strength,
                VeterancyXp::ZERO,
                None,
                None,
            )
            .expect("set defender strength");
        world
    };

    // Subcase A: Non-saturating XP proves +1_500 encirclement loss enters attacker xp_delta.
    let mut non_saturating_world = build_encircled(68, 0, 10_000);
    let mut request = ground_request(
        "uk_armor_1",
        HexCoord::new(4, 2),
        "germany_infantry_1",
        HexCoord::new(5, 2),
    );
    request.extra_attacker_bps = 90_000;
    request.extra_defender_bps = -9_000;
    let non_saturating_outcome = resolve_ground_combat(&mut non_saturating_world, &request)
        .expect("encircled non-saturating");
    let expected_total_loss = u32::from(MAX_COMBAT_LOSS_BPS + ENCIRCLED_EXTRA_LOSS_BPS);
    assert_eq!(
        non_saturating_outcome.combat_reports[0].defender_losses_bps,
        expected_total_loss
    );
    assert_eq!(
        non_saturating_world.entities().ground_units["uk_armor_1"]
            .veterancy
            .get(),
        250 + (expected_total_loss / 20),
        "attacker XP from 0 must equal 250 + 9_500 / 20 = 725"
    );

    // Subcase B: Saturation boundary at MAX_VETERANCY_XP.
    let mut saturating_world = build_encircled(69, 9_800, 10_000);
    resolve_ground_combat(&mut saturating_world, &request).expect("encircled saturation");
    assert_eq!(
        saturating_world.entities().ground_units["uk_armor_1"]
            .veterancy
            .get(),
        MAX_VETERANCY_XP
    );

    // Subcase C: 9_000-bps defender destroyed by +1_500 encirclement loss enables advance & capture.
    let mut kill_world = build_encircled(70, 0, 9_000);
    let kill_outcome = resolve_ground_combat(&mut kill_world, &request).expect("encircled kill");
    assert_eq!(
        kill_outcome.combat_reports[0].defender_losses_bps, 9_000,
        "encirclement loss must clamp to pre-combat defender strength_bps (9_000)"
    );
    assert!(
        !kill_world
            .entities()
            .ground_units
            .contains_key("germany_infantry_1")
    );
    assert_eq!(
        kill_world.entities().ground_units["uk_armor_1"].location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(5, 2)
        }
    );
    assert!(kill_outcome.combat_reports[0].hex_captured);
    kill_world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `Embarked` `resolve_ground_combat` (`CombatDomain::Amphibious`) across BOTH advancing
/// disembark-and-capture AND repulsed non-advancing outcomes, asserting exact losses to prove `0`
/// sea-hex supply penalty and `0` Direct `FieldHq` bonus (`G-5`, `INV-4`).
#[test]
fn resolve_ground_combat_embarked_amphibious_handles_advance_and_repulse() {
    // Subcase A: Advancing disembark-and-capture (defender destroyed at (5, 4)).
    let mut advance_world = sandbox_world(71);
    advance_world
        .set_hex_owner(sandbox_hex_id(5, 4), Some(major_nation("germany")))
        .expect("germany owns coastal (5, 4)");
    advance_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 4), 4, false)
        .expect("place weak coastal defender");
    advance_world
        .set_ground_unit_strength_and_xp(
            &slug("germany_infantry_1"),
            500,
            VeterancyXp::ZERO,
            None,
            None,
        )
        .expect("weaken defender");
    embark_uk_unit_on_channel(&mut advance_world, "uk_infantry_1", "uk_amphib_advance");

    let advance_request = GroundCombatRequest {
        domain: CombatDomain::Amphibious,
        phase_id: PHASE_GROUND_COMBAT,
        attacker_id: slug("uk_infantry_1"),
        attacker_hex: sandbox_hex_id(5, 5),
        defender_id: slug("germany_infantry_1"),
        target_hex: sandbox_hex_id(5, 4),
        allow_combat_support: false,
        allow_retreat: false,
        allow_advance_and_capture: true,
        extra_attacker_bps: 0,
        extra_defender_bps: 0,
    };
    let advance_outcome = resolve_ground_combat(&mut advance_world, &advance_request)
        .expect("advancing amphibious assault must succeed");
    assert!(
        !advance_world
            .entities()
            .ground_units
            .contains_key("germany_infantry_1")
    );
    let landed = &advance_world.entities().ground_units["uk_infantry_1"];
    assert_eq!(
        landed.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(5, 4)
        }
    );
    assert_eq!(landed.movement_points_remaining, 0);
    assert!(landed.has_acted);
    assert!(advance_outcome.combat_reports[0].hex_captured);
    advance_world.verify_cinv6().expect("CINV-6 holds");

    // Subcase B: Repulsed Embarked attacker with uk_hq_west within range 2 at (3, 4) proves 0
    // sea-hex supply penalty and 0 FieldHq bonus via exact predicted losses!
    let mut repulse_world = sandbox_world(72);
    repulse_world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(3, 4))
        .expect("place uk_hq_west within range 2 of sea hex (5, 5)");
    repulse_world
        .set_hex_owner(sandbox_hex_id(5, 4), Some(major_nation("germany")))
        .expect("germany owns coastal (5, 4)");
    repulse_world
        .set_hex_supply_level(sandbox_hex_id(5, 4), 60)
        .expect("defender supply 60");
    repulse_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(5, 4), 4, false)
        .expect("place full-strength coastal defender");
    embark_uk_unit_on_channel(&mut repulse_world, "uk_infantry_1", "uk_amphib_repulse");

    let infantry_stats = repulse_world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("infantry stats");
    let expected_repulse = predict_base_combat_losses(
        72,
        1,
        PHASE_GROUND_COMBAT,
        0,
        "uk_infantry_1",
        "germany_infantry_1",
        infantry_stats,
        infantry_stats,
        10_000,
        10_000,
        -2_000,
        2_000,
    );
    let repulse_request = GroundCombatRequest {
        domain: CombatDomain::Amphibious,
        phase_id: PHASE_GROUND_COMBAT,
        attacker_id: slug("uk_infantry_1"),
        attacker_hex: sandbox_hex_id(5, 5),
        defender_id: slug("germany_infantry_1"),
        target_hex: sandbox_hex_id(5, 4),
        allow_combat_support: false,
        allow_retreat: false,
        allow_advance_and_capture: true,
        extra_attacker_bps: -2_000,
        extra_defender_bps: 2_000,
    };
    let repulse_outcome = resolve_ground_combat(&mut repulse_world, &repulse_request)
        .expect("repulsed amphibious assault must succeed");
    assert_eq!(
        repulse_outcome.combat_reports[0].attacker_losses_bps,
        u32::from(expected_repulse.0)
    );
    assert_eq!(
        repulse_outcome.combat_reports[0].defender_losses_bps,
        u32::from(expected_repulse.1)
    );
    let repulsed = &repulse_world.entities().ground_units["uk_infantry_1"];
    assert_eq!(
        repulsed.location,
        GroundUnitLocation::Embarked {
            task_force_id: slug("uk_amphib_repulse")
        }
    );
    assert_eq!(repulsed.movement_points_remaining, 0);
    assert!(repulsed.has_acted);
    assert!(!repulse_outcome.combat_reports[0].hex_captured);
    repulse_world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `capture_land_hex` fails closed with zero mutation on post-victory worlds, sea hexes,
/// out-of-bounds hexes, capitulated nations, and unspawned minor nations (`G-5`, `INV-3`).
#[test]
fn capture_land_hex_rejects_invalid_preconditions_with_zero_mutation() {
    let mut victory_world = sandbox_world(73);
    victory_world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let victory_hash = victory_world.compute_hash();
    assert_eq!(
        capture_land_hex(
            &mut victory_world,
            sandbox_hex_id(8, 0),
            &major_nation("uk")
        )
        .expect_err("post-victory capture must fail")
        .code,
        GroundErrorCode::PreconditionFailed
    );
    assert_eq!(victory_world.compute_hash(), victory_hash);

    let mut world = sandbox_world(74);
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada");
    let baseline_hash = world.compute_hash();
    let cases = [
        ("sea_hex", sandbox_hex_id(4, 5), major_nation("uk")),
        ("out_of_bounds_hex", HexId(9_999), major_nation("uk")),
        (
            "capitulated_capturing_nation",
            sandbox_hex_id(8, 0),
            minor_nation("canada"),
        ),
        (
            "unspawned_capturing_nation",
            sandbox_hex_id(8, 0),
            minor_nation("poland"),
        ),
    ];
    for (label, target_hex, capturing_nation) in cases {
        let error = capture_land_hex(&mut world, target_hex, &capturing_nation)
            .expect_err(&format!("{label}: must fail"));
        assert!(
            matches!(
                error.code,
                GroundErrorCode::PreconditionFailed | GroundErrorCode::SimCoreError
            ),
            "{label}: unexpected error code {:?}",
            error.code
        );
        assert_eq!(world.compute_hash(), baseline_hash, "{label}");
    }
}

/// Verifies `capture_land_hex` returns a no-op on already friendly-access hexes and applies zero
/// `infra_damage_delta` on hostile zero-infrastructure hexes and unowned road hexes (`G-5`,
/// `INV-4`).
#[test]
fn capture_land_hex_skips_friendly_and_zero_damage_for_unowned_or_non_infra_hexes() {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(5, 2),
        CanonicalHexOverride {
            road: true,
            ..CanonicalHexOverride::default()
        },
    );
    let mut world = WorldState::from_scenario(bundle, 75).expect("world");

    let friendly_outcome = capture_land_hex(&mut world, sandbox_hex_id(0, 2), &major_nation("uk"))
        .expect("friendly access check");
    assert!(!friendly_outcome.captured);
    assert_eq!(friendly_outcome.infra_damage_delta, 0);
    assert!(friendly_outcome.events.is_empty());

    let zero_infra_outcome =
        capture_land_hex(&mut world, sandbox_hex_id(8, 1), &major_nation("uk"))
            .expect("capture zero-infra German hex");
    assert!(zero_infra_outcome.captured);
    assert_eq!(zero_infra_outcome.infra_damage_delta, 0);
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(8, 1))
            .expect("(8, 1)")
            .infra_damage,
        0
    );

    let unowned_road_outcome =
        capture_land_hex(&mut world, sandbox_hex_id(5, 2), &major_nation("uk"))
            .expect("capture unowned road hex");
    assert!(unowned_road_outcome.captured);
    assert_eq!(unowned_road_outcome.infra_damage_delta, 0);
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(5, 2))
            .expect("(5, 2)")
            .infra_damage,
        0
    );
}

/// Verifies `capture_land_hex` on hostile infrastructure-bearing hexes resets supply to `0`,
/// applies `+20` `infra_damage` capped at `100` (preserving `>= 100`), removes non-friendly
/// attachments in ascending order while preserving friendly attachments, and emits all-`None`
/// `HexCaptured` attribution (`G-5`, `INV-4`).
#[test]
fn capture_land_hex_applies_clamped_infra_damage_preserves_friendly_attachments_and_emits_public_event()
 {
    let mut world = sandbox_world(75);
    world
        .set_hex_supply_level(sandbox_hex_id(11, 0), 95)
        .expect("seed berlin supply 95");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("att_b_zero_fort"),
            owner_power: slug("germany"),
            hex: sandbox_hex_id(11, 0),
            fort_bonus: 0,
            aa_rating: 3,
            coastal_battery: 0,
        })
        .expect("add att_b");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("att_a_fort"),
            owner_power: slug("germany"),
            hex: sandbox_hex_id(11, 0),
            fort_bonus: 1,
            aa_rating: 0,
            coastal_battery: 0,
        })
        .expect("add att_a");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("att_uk_friendly_stay"),
            owner_power: slug("uk"),
            hex: sandbox_hex_id(11, 0),
            fort_bonus: 1,
            aa_rating: 0,
            coastal_battery: 0,
        })
        .expect("add friendly UK attachment");

    let berlin_outcome = capture_land_hex(&mut world, sandbox_hex_id(11, 0), &major_nation("uk"))
        .expect("capture berlin");
    assert!(berlin_outcome.captured);
    assert_eq!(
        berlin_outcome.infra_damage_delta,
        CAPTURE_INFRA_DAMAGE_DELTA
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(11, 0))
            .expect("berlin")
            .infra_damage,
        20
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(11, 0))
            .expect("berlin")
            .supply_level,
        0
    );
    let removed_ids: Vec<&str> = berlin_outcome
        .removed_attachments
        .iter()
        .map(|attachment| attachment.id.as_str())
        .collect();
    assert_eq!(removed_ids, vec!["att_a_fort", "att_b_zero_fort"]);
    assert!(
        world
            .entities()
            .fixed_attachments
            .contains_key("att_uk_friendly_stay"),
        "friendly attachment must be preserved during capture"
    );
    assert_eq!(berlin_outcome.events.len(), 1);
    assert_eq!(
        berlin_outcome.events[0]
            .attribution
            .former_facility_owner_side,
        None
    );
    assert_eq!(
        berlin_outcome.events[0].attribution.moving_entity_side,
        None
    );
    assert_eq!(
        berlin_outcome.events[0].attribution.contacted_entity_side,
        None
    );

    world
        .set_hex_infra_damage(sandbox_hex_id(11, 0), 90)
        .expect("set damage 90");
    let capture_at_90 =
        capture_land_hex(&mut world, sandbox_hex_id(11, 0), &major_nation("germany"))
            .expect("recapture at 90");
    assert_eq!(capture_at_90.infra_damage_delta, 10);
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(11, 0))
            .expect("berlin")
            .infra_damage,
        100
    );
    world
        .set_hex_infra_damage(sandbox_hex_id(11, 0), 120)
        .expect("set damage 120");
    let capture_at_120 = capture_land_hex(&mut world, sandbox_hex_id(11, 0), &major_nation("uk"))
        .expect("recapture at 120");
    assert_eq!(capture_at_120.infra_damage_delta, 0);
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(11, 0))
            .expect("berlin")
            .infra_damage,
        120
    );
}

/// Verifies overrun `FieldHq` evacuation follows the single total order `(in_hostile_zoc,
/// is_occupied_by_ground_unit, hex_distance, hex_id)` and excludes hexes occupied by non-friendly
/// ground units (`G-5`, `INV-4`).
#[test]
fn capture_land_hex_evacuates_overrun_field_hq_by_total_order() {
    let mut evacuation_world = sandbox_world(76);
    transfer_uk_and_canada_hexes_except(
        &mut evacuation_world,
        &[
            sandbox_hex_id(0, 0),
            sandbox_hex_id(0, 1),
            sandbox_hex_id(1, 0),
            sandbox_hex_id(1, 1),
            sandbox_hex_id(2, 1),
        ],
    );
    evacuation_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 1), 4, false)
        .expect("friendly occupies (0, 1)");
    evacuation_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(2, 1), 4, false)
        .expect("hostile occupies UK-owned (2, 1) and projects ZOC onto (1, 0)");

    capture_land_hex(
        &mut evacuation_world,
        sandbox_hex_id(1, 1),
        &major_nation("germany"),
    )
    .expect("capture uk_hq_west hex (1, 1)");
    assert_eq!(
        evacuation_world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(0, 0)
        },
        "unoccupied non-ZOC (0, 0) must beat occupied (0, 1), ZOC (1, 0), and excluded (2, 1)"
    );

    evacuation_world
        .set_hex_owner(sandbox_hex_id(1, 1), Some(major_nation("uk")))
        .expect("restore (1, 1)");
    evacuation_world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(1, 1))
        .expect("return uk_hq_west to (1, 1)");
    evacuation_world
        .set_hex_owner(sandbox_hex_id(0, 0), Some(major_nation("germany")))
        .expect("remove (0, 0)");
    capture_land_hex(
        &mut evacuation_world,
        sandbox_hex_id(1, 1),
        &major_nation("germany"),
    )
    .expect("recapture (1, 1)");
    assert_eq!(
        evacuation_world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(0, 1)
        },
        "friendly-occupied non-ZOC (0, 1) must beat unoccupied hostile-ZOC (1, 0)"
    );

    // Third capture: remove (0, 1) so only hostile-ZOC (1, 0) and non-ZOC hostile-occupied (2, 1)
    // remain; evacuation must strictly exclude hostile-occupied (2, 1) and choose (1, 0).
    evacuation_world
        .set_hex_owner(sandbox_hex_id(1, 1), Some(major_nation("uk")))
        .expect("restore (1, 1)");
    evacuation_world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(1, 1))
        .expect("return uk_hq_west to (1, 1)");
    evacuation_world
        .set_hex_owner(sandbox_hex_id(0, 1), Some(major_nation("germany")))
        .expect("remove (0, 1)");
    capture_land_hex(
        &mut evacuation_world,
        sandbox_hex_id(1, 1),
        &major_nation("germany"),
    )
    .expect("third recapture (1, 1)");
    assert_eq!(
        evacuation_world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(1, 0)
        },
        "hostile-occupied non-ZOC (2, 1) must be excluded in favor of hostile-ZOC (1, 0)"
    );
    evacuation_world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies overrun `FieldHq` with zero evacuation candidates reparents all four
/// `CommandableEntityRef` classes (including `Embarked` `GroundUnit`, `PortShip`, `TaskForce`,
/// and `AirWing`) onto `hq.parent` before removing the HQ (`G-5`, `INV-4`).
#[test]
fn capture_land_hex_reparents_all_four_entity_classes_when_zero_evacuation_hexes_exist() {
    let mut reparent_world = sandbox_world(77);
    reparent_world
        .assemble_task_force(
            slug("uk_hq_tf"),
            major_nation("uk"),
            slug("uk_hq_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble task force under uk_hq_west");
    reparent_world
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_hq_tf"))
        .expect("embark uk_infantry_1 under uk_hq_west");
    reparent_world
        .reassign_command(
            CommandableEntityRef::PortShip {
                id: slug("uk_destroyer_1"),
            },
            slug("uk_hq_west"),
        )
        .expect("attach port ship to uk_hq_west");
    reparent_world
        .reassign_command(
            CommandableEntityRef::AirWing {
                id: slug("uk_air_wing_1"),
            },
            slug("uk_hq_west"),
        )
        .expect("attach air wing to uk_hq_west");

    transfer_uk_and_canada_hexes_except(&mut reparent_world, &[sandbox_hex_id(1, 1)]);

    let hq_capture = capture_land_hex(
        &mut reparent_world,
        sandbox_hex_id(1, 1),
        &major_nation("germany"),
    )
    .expect("overrun uk_hq_west with zero evacuation hexes");
    assert!(hq_capture.captured);
    assert!(
        !reparent_world
            .entities()
            .command_nodes
            .contains_key("uk_hq_west")
    );
    assert_eq!(
        reparent_world.entities().ground_units["uk_infantry_1"].command_node_id,
        slug("uk_theater_west")
    );
    assert_eq!(
        reparent_world.entities().port_ships["uk_destroyer_1"].command_node_id,
        slug("uk_theater_west")
    );
    assert_eq!(
        reparent_world.entities().task_forces["uk_hq_tf"].command_node_id,
        slug("uk_theater_west")
    );
    assert_eq!(
        reparent_world.entities().air_wings["uk_air_wing_1"].command_node_id,
        slug("uk_theater_west")
    );
    reparent_world.verify_cinv6().expect("CINV-6 holds");
}

//! Compatibility tests for additive Cut 2 (`sim_core`) helpers in `scenario_schema`:
//! `validate_canonical_bundle` and `is_valid_key_string` (`INV-7`, `G-5`).

mod common;

use std::collections::BTreeMap;

use common::{Format, minimal_valid_zip_bytes};
use scenario_schema::{
    AttachmentId, CanonicalHexOverride, DepositDef, ErrorCode, EventEffect, HexCoord, HexId,
    InitialAlignment, MajorPowerId, MaterialId, MinorNationId, MobilizationUnitDef, NationId,
    PlayableSide, ScenarioBundle, TechTrackId, UnitTypeId, is_valid_key_string,
    load_from_zip_bytes, validate_canonical_bundle,
};

/// Loads a fresh canonically normalized baseline `ScenarioBundle` for read-only validation tests.
fn load_canonical_baseline_bundle() -> ScenarioBundle {
    let archive_bytes = minimal_valid_zip_bytes(Format::Json);
    load_from_zip_bytes(&archive_bytes)
        .expect("baseline minimal scenario must load cleanly")
        .bundle
}

/// Verifies `validate_canonical_bundle` accepts a canonically normalized bundle without mutation (`INV-7`).
#[test]
fn validate_canonical_bundle_accepts_loaded_canonical_bundle() {
    let canonical_bundle = load_canonical_baseline_bundle();
    let expected_snapshot = canonical_bundle.clone();

    let validation_outcome = validate_canonical_bundle(&canonical_bundle);
    assert_eq!(validation_outcome, Ok(()));
    assert_eq!(canonical_bundle, expected_snapshot);
}

/// Verifies `validate_canonical_bundle` rejects header version mismatches with `VersionMismatch` (`INV-7`).
#[test]
fn validate_canonical_bundle_rejects_version_mismatches() {
    type BundleMutator = fn(&mut ScenarioBundle);
    let version_cases: &[(&str, BundleMutator)] = &[
        ("schema_version mismatch", |bundle| {
            bundle.meta.schema_version = "9.9".to_owned();
        }),
        ("ruleset_version mismatch", |bundle| {
            bundle.meta.ruleset_version = "2.0".to_owned();
        }),
        ("canonical_hash_version mismatch", |bundle| {
            bundle.meta.canonical_hash_version = "2.0".to_owned();
        }),
    ];

    for (case_label, apply_mutation) in version_cases {
        let mut mutated_bundle = load_canonical_baseline_bundle();
        apply_mutation(&mut mutated_bundle);

        let error = validate_canonical_bundle(&mutated_bundle)
            .expect_err("mutated version header must fail validation");
        assert_eq!(
            error.code,
            ErrorCode::VersionMismatch,
            "case `{case_label}` must return VersionMismatch"
        );
    }
}

/// Verifies `validate_canonical_bundle` rejects unnormalized canonical fields and broken domain rules (`INV-7`).
#[test]
fn validate_canonical_bundle_rejects_unnormalized_and_invalid_bundles() {
    type BundleMutator = fn(&mut ScenarioBundle);
    let invalid_cases: &[(&str, BundleMutator)] = &[
        ("zero-valued material stockpile entry", |bundle| {
            let uk_power = MajorPowerId::new("uk").expect("valid major power slug");
            let steel = MaterialId::new("steel").expect("valid material slug");
            bundle
                .economy
                .initial_stockpiles
                .get_mut(&uk_power)
                .expect("uk stockpile exists")
                .materials
                .insert(steel, 0);
        }),
        ("zero-valued unit_types material_costs entry", |bundle| {
            let steel = MaterialId::new("steel").expect("valid material slug");
            bundle
                .unit_types
                .ground
                .values_mut()
                .next()
                .expect("ground unit type exists")
                .material_costs
                .insert(steel, 0);
        }),
        ("zero-valued factory_rules input_recipe entry", |bundle| {
            let steel = MaterialId::new("steel").expect("valid material slug");
            bundle.economy.factory_rules.input_recipe.insert(steel, 0);
        }),
        ("zero-valued deposit yield_per_turn entry", |bundle| {
            let steel = MaterialId::new("steel").expect("valid material slug");
            bundle
                .economy
                .deposit_hexes
                .values_mut()
                .next()
                .expect("deposit exists")
                .yield_per_turn
                .insert(steel, 0);
        }),
        ("zero-valued convoy_routes materials entry", |bundle| {
            let oil = MaterialId::new("oil").expect("valid material slug");
            bundle
                .economy
                .convoy_routes
                .values_mut()
                .next()
                .expect("convoy route exists")
                .materials
                .insert(oil, 0);
        }),
        ("zero-valued GrantResources materials entry", |bundle| {
            let oil = MaterialId::new("oil").expect("valid material slug");
            let first_event = bundle
                .events
                .events
                .values_mut()
                .next()
                .expect("event exists");
            first_event.effects.push(EventEffect::GrantResources {
                major_power: MajorPowerId::new("uk").expect("valid slug"),
                materials: BTreeMap::from([(oil, 0)]),
                fuel: 0,
                manpower: 0,
            });
        }),
        ("noop CanonicalHexOverride entry", |bundle| {
            bundle
                .map
                .hex_overrides
                .insert(HexId(3 * 6 + 4), CanonicalHexOverride::default());
        }),
        (
            "redundant default_terrain on non-empty hex override",
            |bundle| {
                let existing_override = bundle
                    .map
                    .hex_overrides
                    .get_mut(&HexId(6 + 1))
                    .expect("non-empty override at (1, 1) exists");
                existing_override.terrain = Some(bundle.map.default_terrain);
            },
        ),
        (
            "redundant default_weather_zone on non-empty hex override",
            |bundle| {
                let default_zone = bundle.map.default_weather_zone.clone();
                let existing_override = bundle
                    .map
                    .hex_overrides
                    .get_mut(&HexId(6 + 1))
                    .expect("non-empty override at (1, 1) exists");
                existing_override.weather_zone_id = Some(default_zone);
            },
        ),
        ("out-of-bounds HexId in map hex_overrides", |bundle| {
            let invalid_override = CanonicalHexOverride {
                road: true,
                ..CanonicalHexOverride::default()
            };
            bundle
                .map
                .hex_overrides
                .insert(HexId(999), invalid_override);
        }),
        ("out-of-bounds HexId in economy deposit_hexes", |bundle| {
            bundle.economy.deposit_hexes.insert(
                HexId(999),
                DepositDef {
                    yield_per_turn: BTreeMap::new(),
                    fuel_yield: 5,
                    starts_developed: false,
                },
            );
        }),
        ("zero-bps minor initial_alignment", |bundle| {
            let norway = MinorNationId::new("norway").expect("valid minor slug");
            bundle
                .factions
                .minor_nations
                .get_mut(&norway)
                .expect("norway exists")
                .initial_alignment = Some(InitialAlignment {
                side: PlayableSide::Allies,
                bps: 0,
            });
        }),
        (
            "unsorted TransferHexes event effect coordinates",
            |bundle| {
                let first_event = bundle
                    .events
                    .events
                    .values_mut()
                    .next()
                    .expect("at least one event exists");
                first_event.effects.push(EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(1, 1), HexCoord::new(0, 1)],
                    new_owner: NationId::Major {
                        id: MajorPowerId::new("uk").expect("valid slug"),
                    },
                });
            },
        ),
        (
            "duplicate sorted TransferHexes event effect coordinates",
            |bundle| {
                let first_event = bundle
                    .events
                    .events
                    .values_mut()
                    .next()
                    .expect("at least one event exists");
                first_event.effects.push(EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(0, 1), HexCoord::new(0, 1)],
                    new_owner: NationId::Major {
                        id: MajorPowerId::new("uk").expect("valid slug"),
                    },
                });
            },
        ),
        ("empty minor_mobilization_forces entry", |bundle| {
            let norway = MinorNationId::new("norway").expect("valid minor slug");
            bundle
                .oob
                .minor_mobilization_forces
                .insert(norway, Vec::new());
        }),
        ("unsorted minor_mobilization_forces roster", |bundle| {
            let norway = MinorNationId::new("norway").expect("valid minor slug");
            let unit_type = UnitTypeId::new("infantry_div").expect("valid unit type");
            bundle.oob.minor_mobilization_forces.insert(
                norway,
                vec![
                    MobilizationUnitDef {
                        unit_type_id: unit_type.clone(),
                        hex: HexCoord::new(1, 3),
                    },
                    MobilizationUnitDef {
                        unit_type_id: unit_type,
                        hex: HexCoord::new(0, 3),
                    },
                ],
            );
        }),
        ("explicit zero entry in initial_tech_tiers", |bundle| {
            let uk_power = MajorPowerId::new("uk").expect("valid slug");
            let armor_track = TechTrackId::new("armor").expect("valid slug");
            bundle
                .tech
                .initial_tech_tiers
                .entry(uk_power)
                .or_default()
                .insert(armor_track, 0);
        }),
        (
            "explicit zero entry in tech national_affinities",
            |bundle| {
                let uk_power = MajorPowerId::new("uk").expect("valid slug");
                let armor_track = TechTrackId::new("armor").expect("valid slug");
                bundle
                    .tech
                    .national_affinities
                    .entry(uk_power)
                    .or_default()
                    .insert(armor_track, 0);
            },
        ),
        ("empty inner map in tech national_affinities", |bundle| {
            let usa_power = MajorPowerId::new("usa").expect("valid slug");
            bundle
                .tech
                .national_affinities
                .insert(usa_power, BTreeMap::new());
        }),
        ("corrupted weather transition weight sum", |bundle| {
            let first_zone = bundle
                .weather
                .zones
                .values_mut()
                .next()
                .expect("at least one weather zone exists");
            let spring_weights = first_zone
                .transitions
                .values_mut()
                .next()
                .expect("spring weights exist");
            spring_weights[0] = spring_weights[0].saturating_sub(1);
        }),
        ("unsorted fixed_attachments list", |bundle| {
            if let Some(first_attachment) = bundle.oob.fixed_attachments.first().cloned() {
                let mut unsorted_attachment = first_attachment;
                unsorted_attachment.id =
                    AttachmentId::new("aaa_unsorted").expect("valid attachment");
                bundle.oob.fixed_attachments.push(unsorted_attachment);
            }
        }),
    ];

    for (case_label, apply_mutation) in invalid_cases {
        let mut mutated_bundle = load_canonical_baseline_bundle();
        apply_mutation(&mut mutated_bundle);

        let error = validate_canonical_bundle(&mutated_bundle)
            .expect_err("unnormalized or invalid bundle must fail validation");
        assert_eq!(
            error.code,
            ErrorCode::ValidationFailed,
            "case `{case_label}` must return ValidationFailed"
        );
    }
}

/// Verifies `is_valid_key_string` enforces UTF-8 byte length, non-empty, control, Bidi, and
/// invisible joiner hygiene (`INV-7`).
#[test]
fn is_valid_key_string_enforces_machine_key_hygiene() {
    let max_ascii_key = "k".repeat(256);
    let oversized_ascii_key = "k".repeat(257);
    let max_multibyte_key = "ф".repeat(128);
    let oversized_multibyte_key = "ф".repeat(129);
    assert_eq!(max_multibyte_key.len(), 256);
    assert_eq!(oversized_multibyte_key.len(), 258);

    let key_cases: &[(&str, &str, bool)] = &[
        ("simple ascii flag", "barbarossa_launched", true),
        (
            "namespaced punctuation key",
            "event.prompt:v1/option-2",
            true,
        ),
        ("non-latin graphic letters", "флаг_востока", true),
        ("exact 256-byte ascii limit", &max_ascii_key, true),
        (
            "exact 256-byte multibyte utf-8 limit",
            &max_multibyte_key,
            true,
        ),
        ("empty string", "", false),
        ("whitespace only", "   ", false),
        ("257-byte ascii overflow", &oversized_ascii_key, false),
        (
            "258-byte multibyte utf-8 overflow",
            &oversized_multibyte_key,
            false,
        ),
        ("embedded nul C0 control", "flag\u{0000}name", false),
        ("embedded newline C0 control", "flag\nname", false),
        ("embedded tab C0 control", "flag\tname", false),
        ("DEL C1 control", "flag\u{007F}name", false),
        ("NEL C1 control", "flag\u{0085}name", false),
        ("Arabic letter mark Bidi", "flag\u{061C}name", false),
        ("LRM Bidi mark", "flag\u{200E}name", false),
        ("RLO Trojan Source Bidi override", "flag\u{202E}name", false),
        ("LRI Bidi isolate", "flag\u{2066}name", false),
        ("zero-width space", "flag\u{200B}name", false),
        ("UTF-8 BOM / ZWNBSP", "flag\u{FEFF}name", false),
        (
            "zero-width non-joiner rejected in keys",
            "flag\u{200C}name",
            false,
        ),
        (
            "zero-width joiner rejected in keys",
            "flag\u{200D}name",
            false,
        ),
    ];

    for &(case_label, candidate, expected_valid) in key_cases {
        assert_eq!(
            is_valid_key_string(candidate),
            expected_valid,
            "key hygiene mismatch for `{case_label}`"
        );
    }
}

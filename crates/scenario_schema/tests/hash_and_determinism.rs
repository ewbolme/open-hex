#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use common::{
    Format, PackFixture, TempDir, attach_id, default_hex_override, event_id,
    gameplay_mutation_variants, major_id, major_nation, manual_canonical_bundle_hash, mat_id,
    materials, minor_id, opt_id, sea_zone_id, tech_id, unit_type_id, weather_zone_id,
};
use scenario_schema::{
    AirWingId, AssetManifest, AssetVersion, AtlasDef, AttachmentId, CommandNodeId, ConvoyRouteId,
    DecisionOptionId, DepositPlacement, ErrorCode, EventEffect, EventId, HexCoord, HexDir,
    HexOverride, InitialAlignment, MajorPowerId, MaterialId, MinorNationId, MobilizationUnitDef,
    PackMetadata, PlayableSide, RoleId, ScenarioBundleHash, SeaZoneId, ShipId, SideId, SpriteRef,
    StageId, TaskForceId, TechTrackId, TerrainType, UnitId, UnitTypeId, WeatherZoneId,
    compute_bundle_hash, load_from_dir, load_from_zip_bytes, pack_dir_to_openhex,
};
use serde::de::DeserializeOwned;

#[test]
fn dir_vs_zip_and_json_vs_toml_yield_identical_bundle_and_hash() {
    let json_fixture = PackFixture::minimal(Format::Json);
    let toml_fixture = PackFixture::minimal(Format::Toml);

    let json_dir = json_fixture.to_temp_dir("parity_json");
    let toml_dir = toml_fixture.to_temp_dir("parity_toml");

    let from_json_dir = load_from_dir(json_dir.path()).expect("load JSON directory");
    let from_json_zip =
        load_from_zip_bytes(&json_fixture.to_zip_bytes()).expect("load JSON .openhex");
    let from_toml_dir = load_from_dir(toml_dir.path()).expect("load TOML directory");
    let from_toml_zip =
        load_from_zip_bytes(&toml_fixture.to_zip_bytes()).expect("load TOML .openhex");

    // Mixed-format pack: TOML root manifest pointing to a mix of .json and .toml domain modules.
    let mut mixed = PackFixture::minimal(Format::Toml);
    mixed.manifest.files.map = "data/map.json".to_owned();
    mixed.manifest.files.factions = "data/factions.json".to_owned();
    mixed.manifest.files.economy = "data/economy.json".to_owned();
    mixed.manifest.files.events = "data/events.json".to_owned();
    let from_mixed_zip = load_from_zip_bytes(&mixed.to_zip_bytes()).expect("load mixed .openhex");

    for loaded in [
        &from_json_dir,
        &from_json_zip,
        &from_toml_dir,
        &from_toml_zip,
        &from_mixed_zip,
    ] {
        common::assert_minimal_loaded_parity(loaded);
        assert!(loaded.warnings.is_empty());
        assert_eq!(loaded.metadata.display_name, "Europe Mini Test");
        assert_eq!(loaded.metadata.license.as_deref(), Some("MIT"));
        assert_eq!(
            loaded.metadata.attribution.as_deref(),
            Some("Open Hex Test Fixtures")
        );
    }

    assert_eq!(from_json_dir.bundle, from_json_zip.bundle);
    assert_eq!(from_json_dir.bundle, from_toml_dir.bundle);
    assert_eq!(from_json_dir.bundle, from_toml_zip.bundle);
    assert_eq!(from_json_dir.bundle, from_mixed_zip.bundle);

    assert_eq!(from_json_dir.bundle_hash, from_json_zip.bundle_hash);
    assert_eq!(from_json_dir.bundle_hash, from_toml_dir.bundle_hash);
    assert_eq!(from_json_dir.bundle_hash, from_toml_zip.bundle_hash);
    assert_eq!(from_json_dir.bundle_hash, from_mixed_zip.bundle_hash);
}

#[test]
fn bundle_hash_invariant_across_metadata_assets_filenames_and_root_docs() {
    let base = load_from_zip_bytes(&PackFixture::minimal(Format::Json).to_zip_bytes())
        .expect("baseline load");

    // 1. Differing PackMetadata (display_name, license, attribution).
    let mut meta_changed = PackFixture::minimal(Format::Json);
    meta_changed.manifest.display_name = "Totally Different Display Title".to_owned();
    meta_changed.manifest.license = Some("CC-BY-4.0".to_owned());
    meta_changed.manifest.attribution = None;
    let loaded_meta = load_from_zip_bytes(&meta_changed.to_zip_bytes()).expect("meta variant");
    assert_eq!(loaded_meta.bundle_hash, base.bundle_hash);
    assert_eq!(loaded_meta.bundle, base.bundle);
    assert_eq!(
        loaded_meta.metadata.display_name,
        "Totally Different Display Title"
    );
    assert_eq!(loaded_meta.metadata.license.as_deref(), Some("CC-BY-4.0"));
    assert_eq!(loaded_meta.metadata.attribution, None);

    // 2. With valid AssetManifest + PNG atlas, and with a different PNG atlas/manifest.
    let assets_a = PackFixture::minimal(Format::Json).with_valid_assets();
    let loaded_assets_a = load_from_zip_bytes(&assets_a.to_zip_bytes()).expect("assets A");
    assert_eq!(loaded_assets_a.bundle_hash, base.bundle_hash);
    assert!(loaded_assets_a.assets.is_some());

    let mut assets_b = PackFixture::minimal(Format::Toml);
    assets_b.manifest.files.assets = Some("art/overrides.toml".to_owned());
    assets_b.assets = Some(AssetManifest {
        asset_manifest_version: AssetVersion { major: 1, minor: 3 },
        atlases: BTreeMap::from([(
            "alt".to_owned(),
            AtlasDef {
                path: "art/sheet_v2.png".to_owned(),
                width: 512,
                height: 128,
            },
        )]),
        terrain_overrides: BTreeMap::from([(
            "urban".to_owned(),
            SpriteRef {
                atlas: "alt".to_owned(),
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
        )]),
        unit_overrides: BTreeMap::new(),
        stamp_overrides: BTreeMap::new(),
    });
    assets_b.png_files.insert(
        "art/sheet_v2.png".to_owned(),
        common::make_valid_png(512, 128),
    );
    let loaded_assets_b = load_from_zip_bytes(&assets_b.to_zip_bytes()).expect("assets B");
    assert_eq!(loaded_assets_b.bundle_hash, base.bundle_hash);

    // 3. Differing PackFiles filenames.
    let mut renamed = PackFixture::minimal(Format::Json);
    renamed.manifest.files.map = "geo/hex_map.json".to_owned();
    renamed.manifest.files.weather = "climate/seasons.toml".to_owned();
    renamed.manifest.files.factions = "pol/nations.json".to_owned();
    renamed.manifest.files.unit_types = "mil/templates.toml".to_owned();
    renamed.manifest.files.oob = "mil/starting_oob.json".to_owned();
    renamed.manifest.files.economy = "econ/industry.toml".to_owned();
    renamed.manifest.files.tech = "rnd/tracks.json".to_owned();
    renamed.manifest.files.events = "script/events.toml".to_owned();
    renamed.manifest.files.roles = "ai/staff.json".to_owned();
    let loaded_renamed = load_from_zip_bytes(&renamed.to_zip_bytes()).expect("renamed files");
    assert_eq!(loaded_renamed.bundle_hash, base.bundle_hash);

    // 4. Presence & differing content of allowlisted root metadata docs: LICENSE, NOTICE, README.md.
    let mut with_docs = PackFixture::minimal(Format::Json);
    with_docs
        .extra_files
        .insert("LICENSE".to_owned(), b"MIT License text v1".to_vec());
    with_docs
        .extra_files
        .insert("NOTICE".to_owned(), b"Attribution notice A".to_vec());
    with_docs
        .extra_files
        .insert("README.md".to_owned(), b"# Scenario Readme A\n".to_vec());
    let loaded_docs_a = load_from_zip_bytes(&with_docs.to_zip_bytes()).expect("root docs A");
    assert_eq!(loaded_docs_a.bundle_hash, base.bundle_hash);

    with_docs.extra_files.insert(
        "README.md".to_owned(),
        b"# Totally different readme B\n".to_vec(),
    );
    let loaded_docs_b = load_from_zip_bytes(&with_docs.to_zip_bytes()).expect("root docs B");
    assert_eq!(loaded_docs_b.bundle_hash, base.bundle_hash);
}

#[test]
fn compute_bundle_hash_matches_loader_and_manual_sha256() {
    let loaded = load_from_zip_bytes(&PackFixture::minimal(Format::Json).to_zip_bytes())
        .expect("load valid minimal zip");
    let computed = compute_bundle_hash(&loaded.bundle).expect("compute_bundle_hash");
    let manual = manual_canonical_bundle_hash(&loaded.bundle);
    assert_eq!(loaded.bundle_hash, computed);
    assert_eq!(loaded.bundle_hash, manual);
    assert_eq!(loaded.bundle_hash.to_hex().len(), 64);
    assert!(
        loaded
            .bundle_hash
            .to_hex()
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "digest hex must be lowercase"
    );
}

#[test]
fn bundle_hash_changes_on_canonical_gameplay_mutations() {
    let base = load_from_zip_bytes(&PackFixture::minimal(Format::Json).to_zip_bytes())
        .expect("load baseline");
    let variants = gameplay_mutation_variants();
    let mut distinct_hashes = BTreeSet::new();

    for (label, variant) in &variants {
        let mutated = load_from_zip_bytes(&variant.to_zip_bytes())
            .unwrap_or_else(|err| panic!("load gameplay mutation `{label}`: {err}"));
        assert_ne!(
            mutated.bundle, base.bundle,
            "mutation `{label}` must alter canonical ScenarioBundle"
        );
        assert_ne!(
            mutated.bundle_hash, base.bundle_hash,
            "mutation `{label}` must alter ScenarioBundleHash"
        );
        let recomputed = compute_bundle_hash(&mutated.bundle)
            .unwrap_or_else(|err| panic!("compute_bundle_hash for `{label}`: {err}"));
        let manual = manual_canonical_bundle_hash(&mutated.bundle);
        assert_eq!(
            mutated.bundle_hash, recomputed,
            "mutation `{label}` loader hash must match compute_bundle_hash"
        );
        assert_eq!(
            mutated.bundle_hash, manual,
            "mutation `{label}` loader hash must match manual_canonical_bundle_hash"
        );
        distinct_hashes.insert(mutated.bundle_hash);
    }

    assert_eq!(
        distinct_hashes.len(),
        variants.len(),
        "each distinct canonical gameplay mutation must produce a unique bundle_hash"
    );
}

#[test]
fn exact_version_equality_rejections() {
    for format in [Format::Json, Format::Toml] {
        // schema_version mismatch
        for bad in ["0.9", "1.1", "2.0", "1.0.0"] {
            let mut f = PackFixture::minimal(format);
            f.manifest.schema_version = bad.to_owned();
            let err = load_from_zip_bytes(&f.to_zip_bytes())
                .expect_err("schema_version mismatch must fail");
            assert_eq!(err.code, ErrorCode::VersionMismatch);
        }

        // ruleset_version mismatch
        let mut f = PackFixture::minimal(format);
        f.manifest.ruleset_version = "1.1".to_owned();
        let err =
            load_from_zip_bytes(&f.to_zip_bytes()).expect_err("ruleset_version mismatch must fail");
        assert_eq!(err.code, ErrorCode::VersionMismatch);

        // canonical_hash_version mismatch
        let mut f = PackFixture::minimal(format);
        f.manifest.canonical_hash_version = "2.0".to_owned();
        let err = load_from_zip_bytes(&f.to_zip_bytes())
            .expect_err("canonical_hash_version mismatch must fail");
        assert_eq!(err.code, ErrorCode::VersionMismatch);
    }
}

#[test]
fn canonicalization_zero_material_maps_stripped_everywhere() {
    // Baseline: add a top-level GrantResources event too so we test both top-level and nested
    // DecisionOptionDef::effects MaterialMap zero-stripping.
    let mut base_fix = PackFixture::minimal(Format::Json);
    base_fix
        .events
        .events
        .get_mut(&event_id("ev_usa_entry"))
        .expect("ev_usa_entry")
        .effects
        .push(EventEffect::GrantResources {
            major_power: major_id("uk"),
            materials: materials(&[("raw_materials", 10)]),
            fuel: 5,
            manpower: 100,
        });

    let mut zero_fix = base_fix.clone();
    // 1. UnitTypesSpec (ground, naval, air; both material_costs and refit_material_costs)
    for def in zero_fix.unit_types.ground.values_mut() {
        def.material_costs.insert(mat_id("zero_ground"), 0);
        def.refit_material_costs.insert(mat_id("zero_refit"), 0);
    }
    for def in zero_fix.unit_types.naval.values_mut() {
        def.material_costs.insert(mat_id("zero_naval"), 0);
        def.refit_material_costs.insert(mat_id("zero_refit"), 0);
    }
    for def in zero_fix.unit_types.air.values_mut() {
        def.material_costs.insert(mat_id("zero_air"), 0);
        def.refit_material_costs.insert(mat_id("zero_refit"), 0);
    }
    // 2. EconomySpec (initial_stockpiles, factory_rules.input_recipe, deposits, convoy_routes)
    for init in zero_fix.economy.initial_stockpiles.values_mut() {
        init.materials.insert(mat_id("zero_stock"), 0);
    }
    zero_fix
        .economy
        .factory_rules
        .input_recipe
        .insert(mat_id("zero_recipe"), 0);
    for dep in &mut zero_fix.economy.deposits {
        dep.yield_per_turn.insert(mat_id("zero_dep"), 0);
    }
    for route in zero_fix.economy.convoy_routes.values_mut() {
        route.materials.insert(mat_id("zero_convoy"), 0);
    }
    // 3. EventsSpec (top-level GrantResources AND nested DecisionOptionDef::effects GrantResources)
    let ev = zero_fix
        .events
        .events
        .get_mut(&event_id("ev_usa_entry"))
        .expect("ev_usa_entry");
    for eff in &mut ev.effects {
        if let EventEffect::GrantResources { materials, .. } = eff {
            materials.insert(mat_id("zero_top_ev"), 0);
        }
    }
    if let Some(prompt) = &mut ev.decision_prompt {
        let opt = prompt
            .options
            .get_mut(&opt_id("opt_join"))
            .expect("opt_join");
        for eff in &mut opt.effects {
            if let EventEffect::GrantResources { materials, .. } = eff {
                materials.insert(mat_id("zero_nested_ev"), 0);
            }
        }
    }

    let base_loaded = load_from_zip_bytes(&base_fix.to_zip_bytes()).expect("load baseline");
    let zero_loaded = load_from_zip_bytes(&zero_fix.to_zip_bytes()).expect("load zero-padded");

    assert_eq!(base_loaded.bundle, zero_loaded.bundle);
    assert_eq!(base_loaded.bundle_hash, zero_loaded.bundle_hash);

    // Explicitly verify zero-valued entries were stripped in the loaded bundle.
    for def in zero_loaded.bundle.unit_types.ground.values() {
        assert!(def.material_costs.values().all(|&v| v > 0));
        assert!(def.refit_material_costs.values().all(|&v| v > 0));
    }
    for init in zero_loaded.bundle.economy.initial_stockpiles.values() {
        assert!(init.materials.values().all(|&v| v > 0));
    }
    let loaded_ev = &zero_loaded.bundle.events.events[&event_id("ev_usa_entry")];
    for eff in &loaded_ev.effects {
        if let EventEffect::GrantResources { materials, .. } = eff {
            assert!(materials.values().all(|&v| v > 0));
        }
    }
    let nested_opt =
        &loaded_ev.decision_prompt.as_ref().expect("prompt").options[&opt_id("opt_join")];
    for eff in &nested_opt.effects {
        if let EventEffect::GrantResources { materials, .. } = eff {
            assert!(materials.values().all(|&v| v > 0));
        }
    }
}

#[test]
fn canonicalization_zero_tech_affinities_and_empty_power_map_stripped() {
    let base = load_from_zip_bytes(&PackFixture::minimal(Format::Json).to_zip_bytes())
        .expect("baseline load");

    let mut padded = PackFixture::minimal(Format::Json);
    // Explicit 0 entry on an existing power + all-zero power map for "usa".
    padded
        .tech
        .national_affinities
        .get_mut(&major_id("uk"))
        .expect("uk affinities")
        .insert(tech_id("armor"), 0);
    padded.tech.national_affinities.insert(
        major_id("usa"),
        BTreeMap::from([(tech_id("armor"), 0), (tech_id("naval_doctrine"), 0)]),
    );

    let loaded = load_from_zip_bytes(&padded.to_zip_bytes()).expect("padded affinities load");
    assert_eq!(loaded.bundle, base.bundle);
    assert_eq!(loaded.bundle_hash, base.bundle_hash);
    assert!(
        !loaded
            .bundle
            .tech
            .national_affinities
            .contains_key(&major_id("usa")),
        "empty per-power affinity map must be stripped"
    );
    assert!(
        !loaded.bundle.tech.national_affinities[&major_id("uk")].contains_key(&tech_id("armor")),
        "explicit 0 affinity entry must be stripped"
    );
}

#[test]
fn canonicalization_zero_and_omitted_initial_tech_tiers_round_trip() {
    for format in [Format::Json, Format::Toml] {
        let base = load_from_zip_bytes(&PackFixture::minimal(format).to_zip_bytes())
            .expect("baseline load");

        // 1. Explicit 0 entries (single key and multi-key per-power map) normalize to empty map.
        let mut padded = PackFixture::minimal(format);
        padded
            .tech
            .initial_tech_tiers
            .insert(major_id("uk"), BTreeMap::from([(tech_id("armor"), 0)]));
        padded.tech.initial_tech_tiers.insert(
            major_id("usa"),
            BTreeMap::from([(tech_id("armor"), 0), (tech_id("naval_doctrine"), 0)]),
        );

        let loaded_padded =
            load_from_zip_bytes(&padded.to_zip_bytes()).expect("padded initial_tech_tiers load");
        assert_eq!(loaded_padded.bundle, base.bundle);
        assert_eq!(loaded_padded.bundle_hash, base.bundle_hash);
        assert!(
            loaded_padded.bundle.tech.initial_tech_tiers.is_empty(),
            "explicit 0 initial_tech_tiers and resulting empty power maps must be stripped ({format:?})"
        );

        // 2. Completely omitted `initial_tech_tiers` field in raw JSON/TOML deserializes via
        //    #[serde(default)] identically to baseline.
        let mut omitted = PackFixture::minimal(format);
        let tech_path = omitted.manifest.files.tech.clone();
        let mut tech_val = serde_json::to_value(&omitted.tech).expect("tech to_value");
        strip_empty_object_keys(&mut tech_val, &["initial_tech_tiers"]);
        let raw_tech = common::serialize_for_format(&tech_val, format);
        let raw_text = std::str::from_utf8(&raw_tech).expect("utf8 tech doc");
        assert!(
            !raw_text.contains("initial_tech_tiers"),
            "{format:?} tech doc must literally omit initial_tech_tiers, got:\n{raw_text}"
        );
        omitted.raw_overrides.insert(tech_path, raw_tech);

        let loaded_omitted =
            load_from_zip_bytes(&omitted.to_zip_bytes()).expect("omitted initial_tech_tiers load");
        assert_eq!(loaded_omitted.bundle, base.bundle);
        assert_eq!(loaded_omitted.bundle_hash, base.bundle_hash);
        assert!(loaded_omitted.bundle.tech.initial_tech_tiers.is_empty());
    }
}

#[test]
fn nonzero_initial_tech_tiers_round_trips_identically_json_toml_dir_and_zip() {
    let base = load_from_zip_bytes(&PackFixture::minimal(Format::Json).to_zip_bytes())
        .expect("baseline load");

    let mut json_fix = PackFixture::minimal(Format::Json);
    json_fix
        .tech
        .initial_tech_tiers
        .insert(major_id("uk"), BTreeMap::from([(tech_id("armor"), 1)]));

    let mut toml_fix = PackFixture::minimal(Format::Toml);
    toml_fix
        .tech
        .initial_tech_tiers
        .insert(major_id("uk"), BTreeMap::from([(tech_id("armor"), 1)]));

    let json_dir = json_fix.to_temp_dir("initial_tech_json");
    let toml_dir = toml_fix.to_temp_dir("initial_tech_toml");

    let from_json_dir = load_from_dir(json_dir.path()).expect("load JSON dir");
    let from_json_zip = load_from_zip_bytes(&json_fix.to_zip_bytes()).expect("load JSON zip");
    let from_toml_dir = load_from_dir(toml_dir.path()).expect("load TOML dir");
    let from_toml_zip = load_from_zip_bytes(&toml_fix.to_zip_bytes()).expect("load TOML zip");

    for loaded in [
        &from_json_dir,
        &from_json_zip,
        &from_toml_dir,
        &from_toml_zip,
    ] {
        assert_eq!(loaded.bundle, from_json_dir.bundle);
        assert_eq!(loaded.bundle_hash, from_json_dir.bundle_hash);
        assert_ne!(loaded.bundle_hash, base.bundle_hash);
        assert_eq!(
            loaded.bundle.tech.initial_tech_tiers,
            BTreeMap::from([(major_id("uk"), BTreeMap::from([(tech_id("armor"), 1)]))])
        );
    }
}

#[test]
fn canonicalization_collection_ordering_and_empty_mobilization_stripped() {
    let mut base_fix = PackFixture::minimal(Format::Json);
    // Give poland 4 mobilization units in canonical row-major (y, x, unit_type_id) order:
    //   (4, 0) destroyer    [y=0, x=4]
    //   (4, 0) fighter_wing [y=0, x=4, tie-break on unit_type_id]
    //   (5, 0) infantry_div [y=0, x=5]  <-- precedes (4, 2) under row-major (y, x), unlike (x, y)!
    //   (4, 2) infantry_div [y=2, x=4]
    // Remove norway's entry completely in baseline.
    let expected_poland_order = vec![
        MobilizationUnitDef {
            unit_type_id: unit_type_id("destroyer"),
            hex: HexCoord::new(4, 0),
        },
        MobilizationUnitDef {
            unit_type_id: unit_type_id("fighter_wing"),
            hex: HexCoord::new(4, 0),
        },
        MobilizationUnitDef {
            unit_type_id: unit_type_id("infantry_div"),
            hex: HexCoord::new(5, 0),
        },
        MobilizationUnitDef {
            unit_type_id: unit_type_id("infantry_div"),
            hex: HexCoord::new(4, 2),
        },
    ];
    base_fix
        .oob
        .minor_mobilization_forces
        .remove(&minor_id("norway"));
    base_fix
        .oob
        .minor_mobilization_forces
        .insert(minor_id("poland"), expected_poland_order.clone());

    // Top-level AND nested TransferHexes with 3 land hexes in canonical (y, x) order.
    let expected_transfer_hexes = vec![
        HexCoord::new(4, 2),
        HexCoord::new(5, 2),
        HexCoord::new(4, 3),
    ];
    let ev = base_fix
        .events
        .events
        .get_mut(&event_id("ev_usa_entry"))
        .expect("ev_usa_entry");
    ev.effects.push(EventEffect::TransferHexes {
        hexes: expected_transfer_hexes.clone(),
        new_owner: major_nation("uk"),
    });
    let opt = ev
        .decision_prompt
        .as_mut()
        .expect("prompt")
        .options
        .get_mut(&opt_id("opt_join"))
        .expect("opt_join");
    for eff in &mut opt.effects {
        if let EventEffect::TransferHexes { hexes, .. } = eff {
            *hexes = expected_transfer_hexes.clone();
        }
    }

    // Scrambled variant:
    let mut scrambled = base_fix.clone();
    // 1. Empty Vec for norway -> must be stripped.
    scrambled
        .oob
        .minor_mobilization_forces
        .insert(minor_id("norway"), vec![]);
    // 2. Column-major / reversed minor_mobilization_forces for poland: (4,2) before (5,0) and
    //    "fighter_wing" before "destroyer".
    scrambled
        .oob
        .minor_mobilization_forces
        .get_mut(&minor_id("poland"))
        .expect("poland")
        .reverse();
    // 3. Reversed fixed_attachments.
    scrambled.oob.fixed_attachments.reverse();
    // 4. Scrambled TransferHexes in BOTH top-level AND nested DecisionOptionDef::effects.
    let sev = scrambled
        .events
        .events
        .get_mut(&event_id("ev_usa_entry"))
        .expect("ev_usa_entry");
    for eff in &mut sev.effects {
        if let EventEffect::TransferHexes { hexes, .. } = eff {
            *hexes = vec![
                HexCoord::new(4, 3),
                HexCoord::new(5, 2),
                HexCoord::new(4, 2),
            ];
        }
    }
    let sopt = sev
        .decision_prompt
        .as_mut()
        .expect("prompt")
        .options
        .get_mut(&opt_id("opt_join"))
        .expect("opt_join");
    for eff in &mut sopt.effects {
        if let EventEffect::TransferHexes { hexes, .. } = eff {
            *hexes = vec![
                HexCoord::new(5, 2),
                HexCoord::new(4, 3),
                HexCoord::new(4, 2),
            ];
        }
    }

    let base_loaded = load_from_zip_bytes(&base_fix.to_zip_bytes()).expect("load base");
    let scrambled_loaded = load_from_zip_bytes(&scrambled.to_zip_bytes()).expect("load scrambled");

    assert_eq!(base_loaded.bundle, scrambled_loaded.bundle);
    assert_eq!(base_loaded.bundle_hash, scrambled_loaded.bundle_hash);
    assert!(
        !scrambled_loaded
            .bundle
            .oob
            .minor_mobilization_forces
            .contains_key(&minor_id("norway")),
        "empty minor_mobilization_forces vec must be stripped"
    );
    assert_eq!(
        scrambled_loaded.bundle.oob.minor_mobilization_forces[&minor_id("poland")],
        expected_poland_order,
        "minor_mobilization_forces must sort strictly in row-major (y, x, unit_type_id) order"
    );
    assert_eq!(
        scrambled_loaded.bundle.oob.fixed_attachments[0].id,
        attach_id("ger_fort_1")
    );
    assert_eq!(
        scrambled_loaded.bundle.oob.fixed_attachments[1].id,
        attach_id("uk_coastal_1")
    );
    let loaded_ev = &scrambled_loaded.bundle.events.events[&event_id("ev_usa_entry")];
    for eff in &loaded_ev.effects {
        if let EventEffect::TransferHexes { hexes, .. } = eff {
            assert_eq!(hexes, &expected_transfer_hexes);
        }
    }
}

#[test]
fn canonicalization_initial_alignment_zero_bps_equals_none() {
    let mut none_fix = PackFixture::minimal(Format::Json);
    none_fix
        .factions
        .minor_nations
        .get_mut(&minor_id("norway"))
        .expect("norway")
        .initial_alignment = None;

    let mut zero_allies = none_fix.clone();
    zero_allies
        .factions
        .minor_nations
        .get_mut(&minor_id("norway"))
        .expect("norway")
        .initial_alignment = Some(InitialAlignment {
        side: PlayableSide::Allies,
        bps: 0,
    });

    let mut zero_axis = none_fix.clone();
    zero_axis
        .factions
        .minor_nations
        .get_mut(&minor_id("norway"))
        .expect("norway")
        .initial_alignment = Some(InitialAlignment {
        side: PlayableSide::Axis,
        bps: 0,
    });

    let loaded_none = load_from_zip_bytes(&none_fix.to_zip_bytes()).expect("none");
    let loaded_allies = load_from_zip_bytes(&zero_allies.to_zip_bytes()).expect("zero allies");
    let loaded_axis = load_from_zip_bytes(&zero_axis.to_zip_bytes()).expect("zero axis");

    assert_eq!(loaded_none.bundle, loaded_allies.bundle);
    assert_eq!(loaded_none.bundle, loaded_axis.bundle);
    assert_eq!(loaded_none.bundle_hash, loaded_allies.bundle_hash);
    assert_eq!(loaded_none.bundle_hash, loaded_axis.bundle_hash);
    assert_eq!(
        loaded_allies.bundle.factions.minor_nations[&minor_id("norway")].initial_alignment,
        None
    );
}

#[test]
fn canonicalization_explicit_default_hex_overrides_and_ocean_default_map() {
    // 1. Plains-default map: explicit no-op HexOverride + redundant default terrain/weather_zone
    //    on an existing non-noop HexOverride normalize identically to omitted defaults.
    let base = load_from_zip_bytes(&PackFixture::minimal(Format::Json).to_zip_bytes())
        .expect("baseline load");

    let mut explicit = PackFixture::minimal(Format::Json);
    // Add wholly no-op explicit-default override on (5, 3).
    explicit.map.hex_overrides.push(HexOverride {
        terrain: Some(TerrainType::Plains),
        weather_zone_id: Some(weather_zone_id("temperate")),
        ..default_hex_override(5, 3)
    });
    // Populate default-matching terrain and weather_zone_id on (1, 0) which is already non-noop.
    let ov_1_0 = explicit
        .map
        .hex_overrides
        .iter_mut()
        .find(|ov| ov.coord == HexCoord::new(1, 0))
        .expect("(1,0) override");
    ov_1_0.terrain = Some(TerrainType::Plains);
    ov_1_0.weather_zone_id = Some(weather_zone_id("temperate"));

    let loaded_explicit =
        load_from_zip_bytes(&explicit.to_zip_bytes()).expect("explicit defaults load");
    assert_eq!(loaded_explicit.bundle, base.bundle);
    assert_eq!(loaded_explicit.bundle_hash, base.bundle_hash);
    assert!(
        !loaded_explicit
            .bundle
            .map
            .hex_overrides
            .contains_key(&HexCoord::new(5, 3).checked_to_hex_id(6, 4).expect("id")),
        "wholly default HexOverride must be stripped"
    );

    // 2. Ocean-default map with land overrides and explicit-default ocean override (REV-051/REV-078).
    let mut ocean_base = PackFixture::minimal(Format::Json);
    ocean_base.map.default_terrain = TerrainType::Ocean;
    ocean_base.map.default_sea_zone_id = Some(sea_zone_id("sz_east"));
    // Convert omitted default land hexes (4,3) & (5,3) to explicit Plains overrides so events stay valid,
    // and ensure every existing land override explicitly specifies a land TerrainType.
    for ov in &mut ocean_base.map.hex_overrides {
        if ov.terrain.is_none() {
            ov.terrain = Some(TerrainType::Plains);
        }
    }
    // Remove (3,0)..(3,3) ocean/sz_east overrides because they now match the Ocean/sz_east map default!
    ocean_base
        .map
        .hex_overrides
        .retain(|ov| !(ov.coord.x == 3 && ov.terrain == Some(TerrainType::Ocean)));
    // Add (4,3) as explicit Plains land hex (used by TransferHexes event).
    ocean_base.map.hex_overrides.push(HexOverride {
        terrain: Some(TerrainType::Plains),
        ..default_hex_override(4, 3)
    });

    // Variant with explicit-default Ocean override on (3, 1) and explicit default_sea_zone_id on Coastal (2, 2).
    let mut ocean_explicit = ocean_base.clone();
    ocean_explicit.map.hex_overrides.push(HexOverride {
        terrain: Some(TerrainType::Ocean),
        weather_zone_id: Some(weather_zone_id("temperate")),
        sea_zone_id: Some(sea_zone_id("sz_east")),
        ..default_hex_override(3, 1)
    });

    let loaded_ocean_base =
        load_from_zip_bytes(&ocean_base.to_zip_bytes()).expect("ocean-default base");
    let loaded_ocean_explicit =
        load_from_zip_bytes(&ocean_explicit.to_zip_bytes()).expect("ocean-default explicit");
    assert_eq!(loaded_ocean_base.bundle, loaded_ocean_explicit.bundle);
    assert_eq!(
        loaded_ocean_base.bundle_hash,
        loaded_ocean_explicit.bundle_hash
    );

    // Verify MapBundle::hex_at resolution semantics (REV-051).
    let map = &loaded_ocean_base.bundle.map;
    assert_eq!(map.hex_at(HexCoord::new(6, 0)), None);
    assert_eq!(map.hex_at(HexCoord::new(0, 4)), None);

    let default_ocean = map
        .hex_at(HexCoord::new(3, 1))
        .expect("in-bounds ocean hex");
    assert_eq!(default_ocean.terrain, TerrainType::Ocean);
    assert_eq!(default_ocean.sea_zone_id, Some(sea_zone_id("sz_east")));
    assert_eq!(default_ocean.weather_zone_id, weather_zone_id("temperate"));

    let land_override = map
        .hex_at(HexCoord::new(4, 3))
        .expect("in-bounds land override");
    assert_eq!(land_override.terrain, TerrainType::Plains);
    assert_eq!(
        land_override.sea_zone_id, None,
        "land override on Ocean-default map MUST NOT inherit default_sea_zone_id"
    );
}

#[test]
fn toml_omitted_none_round_trips_for_all_option_fields() {
    // Construct a pack where EVERY Option<T> field is None on at least one record:
    // - ScenarioManifest::{license, attribution}
    // - PackFiles::assets
    // - RawMapSpec::default_sea_zone_id
    // - HexOverride::{terrain, weather_zone_id, sea_zone_id, initial_owner, city_name}
    // - MinorNationDef::{controlling_major_power, default_command_node_id, initial_alignment}
    // - GroundUnitTypeDef/NavalShipTypeDef/AirWingTypeDef::tech_track
    // - CommandNodeDef::parent
    // - DeclarativeEventDef::decision_prompt
    // - EventEffect::SpawnUnit::command_node_id
    let mut json_fix = PackFixture::minimal(Format::Json);
    json_fix.manifest.license = None;
    json_fix.manifest.attribution = None;
    json_fix.manifest.files.assets = None;
    json_fix
        .unit_types
        .naval
        .get_mut(&unit_type_id("destroyer"))
        .expect("destroyer")
        .tech_track = None;

    let mut toml_fix = json_fix.clone();
    toml_fix.format = Format::Toml;
    toml_fix.manifest.files.map = "data/map.toml".to_owned();
    toml_fix.manifest.files.weather = "data/weather.toml".to_owned();
    toml_fix.manifest.files.factions = "data/factions.toml".to_owned();
    toml_fix.manifest.files.unit_types = "data/unit_types.toml".to_owned();
    toml_fix.manifest.files.oob = "data/oob.toml".to_owned();
    toml_fix.manifest.files.economy = "data/economy.toml".to_owned();
    toml_fix.manifest.files.tech = "data/tech.toml".to_owned();
    toml_fix.manifest.files.events = "data/events.toml".to_owned();
    toml_fix.manifest.files.roles = "data/roles.toml".to_owned();

    // Verify rendered TOML actually omits None fields (no "null" tokens) and loads identically to JSON.
    let toml_files = toml_fix.render_files();
    let manifest_toml = std::str::from_utf8(&toml_files["scenario.toml"]).expect("utf8");
    assert!(!manifest_toml.contains("license"));
    assert!(!manifest_toml.contains("attribution"));
    assert!(!manifest_toml.contains("assets"));

    let from_json = load_from_zip_bytes(&json_fix.to_zip_bytes()).expect("load JSON explicit null");
    let from_toml = load_from_zip_bytes(&toml_fix.to_zip_bytes()).expect("load TOML omitted None");

    assert_eq!(from_json.bundle, from_toml.bundle);
    assert_eq!(from_json.bundle_hash, from_toml.bundle_hash);
    assert_eq!(from_json.metadata, from_toml.metadata);
}

#[test]
fn scenario_bundle_hash_hex_display_and_serde_round_trip() {
    let raw = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32,
        0x10, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
        0xee, 0xff,
    ];
    let hash = ScenarioBundleHash(raw);
    let expected_hex = "0123456789abcdeffedcba987654321000112233445566778899aabbccddeeff";

    assert_eq!(hash.to_hex(), expected_hex);
    assert_eq!(hash.to_string(), expected_hex);
    assert_eq!(
        ScenarioBundleHash::from_hex(expected_hex).expect("from_hex"),
        hash
    );

    let serialized = serde_json::to_string(&hash).expect("serialize hash");
    assert_eq!(serialized, format!("\"{expected_hex}\""));
    let roundtripped: ScenarioBundleHash =
        serde_json::from_str(&serialized).expect("deserialize hash");
    assert_eq!(roundtripped, hash);

    // Reject uppercase, wrong length, non-hex, and byte-array forms.
    assert!(ScenarioBundleHash::from_hex(&expected_hex.to_uppercase()).is_err());
    assert!(ScenarioBundleHash::from_hex(&expected_hex[..63]).is_err());
    assert!(ScenarioBundleHash::from_hex(&format!("{expected_hex}0")).is_err());
    assert!(
        ScenarioBundleHash::from_hex(
            "g123456789abcdeffedcba987654321000112233445566778899aabbccddeeff"
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<ScenarioBundleHash>(&format!("\"{}\"", expected_hex.to_uppercase()))
            .is_err()
    );
    assert!(serde_json::from_str::<ScenarioBundleHash>("[0,1,2,3]").is_err());
}

#[test]
fn hex_id_numeric_ordering_in_serialized_maps() {
    // 1. Minimal pack already has HexId(2) = (2,0) and HexId(10) = (4,1) in map.hex_overrides,
    //    and HexId(4) = (4,0) and HexId(10) = (4,1) in economy.deposit_hexes.
    let loaded = load_from_zip_bytes(&PackFixture::minimal(Format::Json).to_zip_bytes())
        .expect("load minimal");

    let map_json =
        serde_json::to_string(&loaded.bundle.map.hex_overrides).expect("serialize hex_overrides");
    let pos_2 = map_json.find("\"2\":").expect("HexId 2 present");
    let pos_10 = map_json.find("\"10\":").expect("HexId 10 present");
    assert!(
        pos_2 < pos_10,
        "HexId(2) must serialize BEFORE HexId(10) numerically, got: {map_json}"
    );

    let dep_json =
        serde_json::to_string(&loaded.bundle.economy.deposit_hexes).expect("serialize deposits");
    let pos_4 = dep_json.find("\"4\":").expect("HexId 4 present");
    let pos_dep_10 = dep_json.find("\"10\":").expect("HexId 10 present");
    assert!(
        pos_4 < pos_dep_10,
        "HexId(4) must serialize BEFORE HexId(10) numerically, got: {dep_json}"
    );

    // 2. Also explicitly test deposit_hexes with exact HexId(2) vs HexId(10) by adding a deposit at
    //    (2,0) on a wider map (width=10 where (2,0) is land HexId(2) and (0,1) is land HexId(10))!
    let mut wide = PackFixture::minimal(Format::Json);
    wide.map.width = 10;
    // (0,1) on width=10 has HexId = 1*10 + 0 = 10; (1,0) has HexId = 1; (4,0) has HexId = 4.
    // Put deposits at (0,1) [HexId(10)] FIRST in input vec, and (4,0) [HexId(4)] + (5,0) [HexId(5)] AFTER,
    // plus verify (2,0) in map_overrides [HexId(2)] precedes (0,1) [HexId(10)].
    wide.economy.deposits = vec![
        DepositPlacement {
            coord: HexCoord::new(0, 1), // HexId(10)
            yield_per_turn: materials(&[("raw_materials", 5)]),
            fuel_yield: 0,
            starts_developed: true,
        },
        DepositPlacement {
            coord: HexCoord::new(4, 0), // HexId(4)
            yield_per_turn: materials(&[("steel", 10)]),
            fuel_yield: 0,
            starts_developed: true,
        },
    ];
    // For exact "2" vs "10" in deposit_hexes, make (2,0) a land hex by shifting width=6,
    // wait — (2,0) is sea in baseline; instead let's test (1,0) vs (0,1) on width=10 AND (2,0) on
    // a map where (2,0) is Plains (still keeping ports adjacent to sea (2,1),(2,2),(3,0)!).
    // Check (1,0) neighbors: NE=(2,0), SE=(2,1) [sz_west!]. So (1,0) STILL borders sz_west even if (2,0) is Plains!
    let mut land_2_0 = wide;
    land_2_0
        .map
        .hex_overrides
        .retain(|ov| ov.coord != HexCoord::new(2, 0));
    land_2_0.economy.deposits.push(DepositPlacement {
        coord: HexCoord::new(2, 0), // HexId(2)
        yield_per_turn: materials(&[("aluminum", 7)]),
        fuel_yield: 0,
        starts_developed: true,
    });
    let loaded_wide = load_from_zip_bytes(&land_2_0.to_zip_bytes()).expect("load wide deposits");
    let wide_dep_json = serde_json::to_string(&loaded_wide.bundle.economy.deposit_hexes)
        .expect("serialize wide deposits");
    let wide_pos_2 = wide_dep_json.find("\"2\":").expect("HexId 2 in deposits");
    let wide_pos_10 = wide_dep_json.find("\"10\":").expect("HexId 10 in deposits");
    assert!(
        wide_pos_2 < wide_pos_10,
        "HexId(2) must serialize BEFORE HexId(10) in deposit_hexes, got: {wide_dep_json}"
    );
}

#[test]
fn id_newtype_validation_constructors_and_deserialize() {
    // 1. MaterialId: ^[a-z][a-z0-9_]{0,31}$ (NO hyphens, max 32 chars).
    let max_mat = "a".repeat(32);
    let over_mat = "a".repeat(33);
    for good in ["a", "raw_materials", "steel_99", max_mat.as_str()] {
        let via_new = MaterialId::new(good).expect("MaterialId::new");
        let via_try_str = MaterialId::try_from(good).expect("MaterialId::try_from(&str)");
        let via_try_string =
            MaterialId::try_from(good.to_owned()).expect("MaterialId::try_from(String)");
        let via_from_str = MaterialId::from_str(good).expect("MaterialId::from_str");
        let via_json: MaterialId =
            serde_json::from_str(&format!("\"{good}\"")).expect("MaterialId json deserialize");
        assert_eq!(via_new.as_str(), good);
        assert_eq!(via_new, via_try_str);
        assert_eq!(via_new, via_try_string);
        assert_eq!(via_new, via_from_str);
        assert_eq!(via_new, via_json);
    }
    for bad in [
        "",
        "A",
        "1steel",
        "_steel",
        "raw-materials", // hyphen forbidden in MaterialId
        "raw materials",
        "steel/ore",
        over_mat.as_str(),
    ] {
        assert!(MaterialId::new(bad).is_err(), "reject MaterialId `{bad}`");
        assert!(MaterialId::try_from(bad.to_owned()).is_err());
        assert!(serde_json::from_str::<MaterialId>(&format!("\"{bad}\"")).is_err());
    }

    // 2. All 18 domain *Id newtypes: ^[a-z][a-z0-9_-]{0,63}$ (hyphens allowed, max 64 chars).
    macro_rules! check_domain_id {
        ($ty:ty) => {{
            let max_dom = "z".repeat(64);
            let over_dom = "z".repeat(65);
            for good in ["a", "uk_1-west", max_dom.as_str()] {
                let v1 = <$ty>::new(good).expect("valid domain id");
                let v2 = <$ty>::try_from(good.to_owned()).expect("try_from String");
                let v3 = <$ty>::from_str(good).expect("from_str");
                let v4: $ty =
                    serde_json::from_str(&format!("\"{good}\"")).expect("json deserialize");
                assert_eq!(v1.as_str(), good);
                assert_eq!(v1, v2);
                assert_eq!(v1, v3);
                assert_eq!(v1, v4);
            }
            for bad in [
                "",
                "Upper",
                "9digit",
                "-lead",
                "_lead",
                "a b",
                "a/b",
                over_dom.as_str(),
            ] {
                assert!(
                    <$ty>::new(bad).is_err(),
                    "reject {} `{bad}`",
                    stringify!($ty)
                );
                assert!(<$ty>::try_from(bad.to_owned()).is_err());
                assert!(serde_json::from_str::<$ty>(&format!("\"{bad}\"")).is_err());
            }
        }};
    }

    check_domain_id!(WeatherZoneId);
    check_domain_id!(SeaZoneId);
    check_domain_id!(SideId);
    check_domain_id!(MajorPowerId);
    check_domain_id!(MinorNationId);
    check_domain_id!(UnitTypeId);
    check_domain_id!(CommandNodeId);
    check_domain_id!(UnitId);
    check_domain_id!(ShipId);
    check_domain_id!(TaskForceId);
    check_domain_id!(AirWingId);
    check_domain_id!(AttachmentId);
    check_domain_id!(ConvoyRouteId);
    check_domain_id!(TechTrackId);
    check_domain_id!(EventId);
    check_domain_id!(DecisionOptionId);
    check_domain_id!(StageId);
    check_domain_id!(RoleId);
}

#[test]
fn pack_dir_to_openhex_works_without_cli_feature_and_preserves_hash() {
    // Verifies REV-039: pack_dir_to_openhex is available without feature = "cli"
    // and produces a reproducible archive whose bundle_hash matches load_from_dir.
    let fixture = PackFixture::minimal(Format::Json).with_valid_assets();
    let src_dir = fixture.to_temp_dir("pack_api_src");
    let out_dir = TempDir::new("pack_api_out");
    let out_a = out_dir.path().join("a.openhex");
    let out_b = out_dir.path().join("b.openhex");

    let loaded_dir = load_from_dir(src_dir.path()).expect("load_from_dir");
    let summary_a = pack_dir_to_openhex(src_dir.path(), &out_a).expect("pack a");
    let summary_b = pack_dir_to_openhex(src_dir.path(), &out_b).expect("pack b");

    assert_eq!(summary_a.bundle_hash, loaded_dir.bundle_hash);
    assert_eq!(summary_b.bundle_hash, loaded_dir.bundle_hash);
    assert_eq!(summary_a.entry_count, summary_b.entry_count);
    assert_eq!(summary_a.archive_bytes, summary_b.archive_bytes);
    assert!(summary_a.warnings.is_empty());

    let bytes_a = std::fs::read(&out_a).expect("read a.openhex");
    let bytes_b = std::fs::read(&out_b).expect("read b.openhex");
    assert_eq!(
        bytes_a, bytes_b,
        "reproducible .openhex archives must be byte-identical"
    );
    assert_eq!(bytes_a.len() as u64, summary_a.archive_bytes);

    let loaded_zip = load_from_zip_bytes(&bytes_a).expect("load packed .openhex");
    assert_eq!(loaded_zip.bundle, loaded_dir.bundle);
    assert_eq!(loaded_zip.bundle_hash, loaded_dir.bundle_hash);
}

#[test]
fn odd_q_neighbor_checked_arithmetic_symmetry_and_hex_dir_serde() {
    // Boundary safety at (0, 0) and (u16::MAX, u16::MAX) (REV-073).
    assert_eq!(HexDir::N.neighbor(HexCoord::new(0, 0), 6, 4), None);
    assert_eq!(HexDir::NW.neighbor(HexCoord::new(0, 0), 6, 4), None);
    assert_eq!(HexDir::SW.neighbor(HexCoord::new(0, 0), 6, 4), None);
    assert_eq!(
        HexDir::SE.neighbor(HexCoord::new(u16::MAX, u16::MAX), u16::MAX, u16::MAX),
        None
    );

    // Pin exact odd-q neighbor coordinates for an interior even column (2, 1) across all 6 HexDirs.
    let even_cell = HexCoord::new(2, 1);
    let expected_even = [
        (HexDir::N, HexCoord::new(2, 0)),
        (HexDir::NE, HexCoord::new(3, 0)),
        (HexDir::SE, HexCoord::new(3, 1)),
        (HexDir::S, HexCoord::new(2, 2)),
        (HexDir::SW, HexCoord::new(1, 1)),
        (HexDir::NW, HexCoord::new(1, 0)),
    ];
    for (dir, expected_coord) in expected_even {
        assert_eq!(
            dir.neighbor(even_cell, 6, 4),
            Some(expected_coord),
            "even-column odd-q neighbor mismatch for (2, 1) {dir:?}"
        );
    }

    // Pin exact odd-q neighbor coordinates for an interior odd column (1, 1) across all 6 HexDirs.
    let odd_cell = HexCoord::new(1, 1);
    let expected_odd = [
        (HexDir::N, HexCoord::new(1, 0)),
        (HexDir::NE, HexCoord::new(2, 1)),
        (HexDir::SE, HexCoord::new(2, 2)),
        (HexDir::S, HexCoord::new(1, 2)),
        (HexDir::SW, HexCoord::new(0, 2)),
        (HexDir::NW, HexCoord::new(0, 1)),
    ];
    for (dir, expected_coord) in expected_odd {
        assert_eq!(
            dir.neighbor(odd_cell, 6, 4),
            Some(expected_coord),
            "odd-column odd-q neighbor mismatch for (1, 1) {dir:?}"
        );
    }

    // Pin lowercase HexDir wire encoding ("n", "ne", "se", "s", "sw", "nw") and reject uppercase.
    let expected_wire = [
        (HexDir::N, "n"),
        (HexDir::NE, "ne"),
        (HexDir::SE, "se"),
        (HexDir::S, "s"),
        (HexDir::SW, "sw"),
        (HexDir::NW, "nw"),
    ];
    for (dir, expected_str) in expected_wire {
        let json = serde_json::to_string(&dir).expect("serialize HexDir");
        assert_eq!(json, format!("\"{expected_str}\""));
        let parsed: HexDir = serde_json::from_str(&json).expect("deserialize HexDir");
        assert_eq!(parsed, dir);
    }
    for upper in ["\"N\"", "\"NE\"", "\"SE\"", "\"S\"", "\"SW\"", "\"NW\""] {
        assert!(
            serde_json::from_str::<HexDir>(upper).is_err(),
            "uppercase HexDir `{upper}` must be rejected"
        );
    }

    // Exhaustive symmetry across all interior and boundary cells of a 6x4 grid.
    for x in 0..6u16 {
        for y in 0..4u16 {
            let c = HexCoord::new(x, y);
            for dir in HexDir::ALL {
                if let Some(n) = dir.neighbor(c, 6, 4) {
                    assert_eq!(
                        dir.opposite().neighbor(n, 6, 4),
                        Some(c),
                        "odd-q neighbor symmetry failed for {c:?} {dir:?} -> {n:?}"
                    );
                }
            }
        }
    }
}

fn parse_fixture_doc<T: DeserializeOwned>(bytes: &[u8], format: Format, label: &str) -> T {
    match format {
        Format::Json => {
            serde_json::from_slice(bytes).unwrap_or_else(|err| panic!("parse {label} JSON: {err}"))
        }
        Format::Toml => {
            let text = std::str::from_utf8(bytes).expect("utf8 toml");
            toml::from_str(text).unwrap_or_else(|err| panic!("parse {label} TOML: {err}"))
        }
    }
}

#[test]
fn minimal_fixture_json_and_toml_roundtrip_into_public_types() {
    use scenario_schema::{
        EventsSpec, FactionsSpec, OobSpec, RawEconomySpec, RawMapSpec, RolesSpec, ScenarioManifest,
        TechSpec, UnitTypesSpec, WeatherSpec,
    };

    for format in [Format::Json, Format::Toml] {
        let fix = PackFixture::minimal(format).with_valid_assets();
        let files = fix.render_files();
        let bytes_for = |path: &str| -> &[u8] { files[path].as_slice() };

        let manifest: ScenarioManifest =
            parse_fixture_doc(bytes_for(format.manifest_name()), format, "manifest");
        assert_eq!(manifest, fix.manifest);
        assert_eq!(
            parse_fixture_doc::<RawMapSpec>(bytes_for(&manifest.files.map), format, "map"),
            fix.map
        );
        assert_eq!(
            parse_fixture_doc::<WeatherSpec>(bytes_for(&manifest.files.weather), format, "weather"),
            fix.weather
        );
        assert_eq!(
            parse_fixture_doc::<FactionsSpec>(
                bytes_for(&manifest.files.factions),
                format,
                "factions"
            ),
            fix.factions
        );
        assert_eq!(
            parse_fixture_doc::<UnitTypesSpec>(
                bytes_for(&manifest.files.unit_types),
                format,
                "unit_types"
            ),
            fix.unit_types
        );
        assert_eq!(
            parse_fixture_doc::<OobSpec>(bytes_for(&manifest.files.oob), format, "oob"),
            fix.oob
        );
        assert_eq!(
            parse_fixture_doc::<RawEconomySpec>(
                bytes_for(&manifest.files.economy),
                format,
                "economy"
            ),
            fix.economy
        );
        assert_eq!(
            parse_fixture_doc::<TechSpec>(bytes_for(&manifest.files.tech), format, "tech"),
            fix.tech
        );
        assert_eq!(
            parse_fixture_doc::<EventsSpec>(bytes_for(&manifest.files.events), format, "events"),
            fix.events
        );
        assert_eq!(
            parse_fixture_doc::<RolesSpec>(bytes_for(&manifest.files.roles), format, "roles"),
            fix.roles
        );
        assert_eq!(
            parse_fixture_doc::<AssetManifest>(
                bytes_for(manifest.files.assets.as_deref().expect("assets path")),
                format,
                "assets"
            ),
            fix.assets.expect("assets")
        );
    }

    let expected_hash = manual_canonical_bundle_hash(&common::expected_minimal_bundle());
    assert_eq!(expected_hash.to_hex(), common::EXPECTED_MINIMAL_BUNDLE_HASH);
}

fn strip_empty_object_keys(value: &mut serde_json::Value, keys: &[&str]) {
    match value {
        serde_json::Value::Object(map) => {
            map.retain(|k, v| {
                !(keys.contains(&k.as_str())
                    && matches!(v, serde_json::Value::Object(inner) if inner.is_empty()))
            });
            for v in map.values_mut() {
                strip_empty_object_keys(v, keys);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                strip_empty_object_keys(item, keys);
            }
        }
        _ => {}
    }
}

#[test]
fn omitted_empty_material_map_fields_round_trip_in_json_and_toml() {
    // Build a valid baseline where every MaterialMap field across unit_types, economy, and events
    // is empty, then literally omit those keys from both JSON and TOML serialized documents.
    let mut base_fix = PackFixture::minimal(Format::Json);
    for def in base_fix.unit_types.ground.values_mut() {
        def.material_costs.clear();
        def.refit_material_costs.clear();
    }
    for def in base_fix.unit_types.naval.values_mut() {
        def.material_costs.clear();
        def.refit_material_costs.clear();
    }
    for def in base_fix.unit_types.air.values_mut() {
        def.material_costs.clear();
        def.refit_material_costs.clear();
    }
    for init in base_fix.economy.initial_stockpiles.values_mut() {
        init.materials.clear();
    }
    base_fix.economy.factory_rules.input_recipe.clear();
    for dep in &mut base_fix.economy.deposits {
        dep.yield_per_turn.clear();
    }
    for route in base_fix.economy.convoy_routes.values_mut() {
        route.materials.clear();
    }
    let usa_ev = base_fix
        .events
        .events
        .get_mut(&event_id("ev_usa_entry"))
        .expect("ev_usa_entry");
    usa_ev.effects.push(EventEffect::GrantResources {
        major_power: major_id("uk"),
        materials: BTreeMap::new(),
        fuel: 10,
        manpower: 50,
    });
    for eff in &mut usa_ev
        .decision_prompt
        .as_mut()
        .expect("prompt")
        .options
        .get_mut(&opt_id("opt_join"))
        .expect("opt_join")
        .effects
    {
        if let EventEffect::GrantResources { materials, .. } = eff {
            materials.clear();
        }
    }

    let base_loaded = load_from_zip_bytes(&base_fix.to_zip_bytes())
        .expect("load explicit empty MaterialMap baseline");

    let material_keys = [
        "material_costs",
        "refit_material_costs",
        "materials",
        "input_recipe",
        "yield_per_turn",
    ];

    for format in [Format::Json, Format::Toml] {
        let ext = format.ext();
        let mut omitted = base_fix.clone();
        omitted.format = format;
        omitted.manifest.files.map = format!("data/map.{ext}");
        omitted.manifest.files.weather = format!("data/weather.{ext}");
        omitted.manifest.files.factions = format!("data/factions.{ext}");
        omitted.manifest.files.unit_types = format!("data/unit_types.{ext}");
        omitted.manifest.files.oob = format!("data/oob.{ext}");
        omitted.manifest.files.economy = format!("data/economy.{ext}");
        omitted.manifest.files.tech = format!("data/tech.{ext}");
        omitted.manifest.files.events = format!("data/events.{ext}");
        omitted.manifest.files.roles = format!("data/roles.{ext}");

        let serialize_omitted = |val: &serde_json::Value| -> Vec<u8> {
            let mut stripped = val.clone();
            strip_empty_object_keys(&mut stripped, &material_keys);
            let bytes = common::serialize_for_format(&stripped, format);
            let text = std::str::from_utf8(&bytes).expect("utf8 serialized doc");
            for key in material_keys {
                assert!(
                    !text.contains(key),
                    "{format:?} document must literally omit empty `{key}` field, got:\n{text}"
                );
            }
            bytes
        };

        omitted.raw_overrides.insert(
            omitted.manifest.files.unit_types.clone(),
            serialize_omitted(&serde_json::to_value(&omitted.unit_types).expect("unit_types val")),
        );
        omitted.raw_overrides.insert(
            omitted.manifest.files.economy.clone(),
            serialize_omitted(&serde_json::to_value(&omitted.economy).expect("economy val")),
        );
        omitted.raw_overrides.insert(
            omitted.manifest.files.events.clone(),
            serialize_omitted(&serde_json::to_value(&omitted.events).expect("events val")),
        );

        let loaded = load_from_zip_bytes(&omitted.to_zip_bytes())
            .unwrap_or_else(|err| panic!("load omitted MaterialMaps ({format:?}): {err}"));
        assert_eq!(loaded.bundle, base_loaded.bundle);
        assert_eq!(loaded.bundle_hash, base_loaded.bundle_hash);

        // Verify omitted MaterialMaps remain strictly empty (never auto-populated).
        assert!(loaded.bundle.economy.factory_rules.input_recipe.is_empty());
        assert!(
            loaded
                .bundle
                .economy
                .initial_stockpiles
                .values()
                .all(|s| s.materials.is_empty())
        );
        assert!(
            loaded
                .bundle
                .unit_types
                .ground
                .values()
                .all(|u| u.material_costs.is_empty() && u.refit_material_costs.is_empty())
        );
    }
}

#[test]
fn pack_metadata_direct_deserialization_optionals_and_unknown_fields() {
    // Omitted optionals deserialize to None in both JSON and TOML.
    let json_minimal: PackMetadata =
        serde_json::from_str(r#"{"display_name":"Europe Mini"}"#).expect("minimal JSON metadata");
    assert_eq!(
        json_minimal,
        PackMetadata {
            display_name: "Europe Mini".to_owned(),
            license: None,
            attribution: None,
        }
    );

    let toml_minimal: PackMetadata =
        toml::from_str("display_name = \"Europe Mini\"\n").expect("minimal TOML metadata");
    assert_eq!(toml_minimal, json_minimal);

    // Populated optionals round-trip cleanly.
    let json_full: PackMetadata = serde_json::from_str(
        r#"{"display_name":"Europe Mini","license":"MIT","attribution":"Open Hex"}"#,
    )
    .expect("full JSON metadata");
    assert_eq!(json_full.license.as_deref(), Some("MIT"));
    assert_eq!(json_full.attribution.as_deref(), Some("Open Hex"));

    // Unknown fields are rejected in both JSON and TOML (`#[serde(deny_unknown_fields)]`).
    assert!(
        serde_json::from_str::<PackMetadata>(r#"{"display_name":"Europe Mini","unexpected":true}"#)
            .is_err(),
        "PackMetadata JSON must reject unknown fields"
    );
    assert!(
        toml::from_str::<PackMetadata>("display_name = \"Europe Mini\"\nunexpected = true\n")
            .is_err(),
        "PackMetadata TOML must reject unknown fields"
    );
}

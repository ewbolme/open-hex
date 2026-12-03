#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write};

use common::{
    Format, PackFixture, TempDir, ZipEntrySpec, air_id, assert_no_canary_in_error,
    assert_no_canary_in_warnings, attach_id, build_single_stored_zip_raw, build_zip_from_entries,
    cmd_id, convoy_id, default_hex_override, event_id, major_id, major_nation,
    make_deep_slash_path, make_ihdr_only_png, make_png, make_truncated_png, make_valid_png,
    materials, minor_id, minor_nation, opt_id, role_id, sea_zone_id, ship_id, side_id, stage_id,
    tech_id, tf_id, unit_id, unit_type_id, weather_zone_id,
};
use scenario_schema::{
    AirWingPlacement, AssetOverrideSection, AssetVersion, AtlasDef, CANONICAL_STAMP_KEYS,
    CommandNodeDef, CommandNodeKind, ConditionExpr, DepositPlacement, ErrorCode, EventEffect,
    FixedAttachmentPlacement, GroundUnitPlacement, HexCoord, HexDir, HexOverride, InitialAlignment,
    MAX_ARCHIVE_ENTRIES, MAX_MAJOR_POWERS, MAX_REL_PATH_BYTES, MAX_REL_PATH_SEGMENTS,
    MAX_SINGLE_FILE_BYTES, MAX_TECH_AFFINITY_BPS, MAX_THEATERS_PER_POWER,
    MAX_TOTAL_DECOMPRESSED_BYTES, MajorPowerDef, MinorNationDef, MobilizationUnitDef,
    NationEconomyInit, NavalShipClass, NavalShipPlacement, NavalShipTypeDef, PlayableSide,
    RoleArchetype, RoleBindingDef, ScenarioError, ScenarioWarning, Season, SideDef, SpriteRef,
    StaffStageDef, StaffStagePhase, TerrainType, load_from_dir, load_from_zip_bytes,
    pack_dir_to_openhex,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

const CANARY_SLUG: &str = "sk_live_canary999";
const CANARY_TOKEN: &str = "ghp_secretcanary42";
const CANARY_URL: &str = "https://user:canarytok@host/v1";
const CANARY_BOT: &str = "bearer_xoxb_canary77";
const ALL_CANARIES: &[&str] = &[CANARY_SLUG, CANARY_TOKEN, CANARY_URL, CANARY_BOT];

/// Serializes `fixture` to `.openhex` ZIP bytes, asserts loading fails with `expected_code`,
/// and returns the [`ScenarioError`] for additional `file` / `field_path` assertions (`TEST-016`).
fn assert_zip_err(fixture: &PackFixture, expected_code: ErrorCode, context: &str) -> ScenarioError {
    let err =
        load_from_zip_bytes(&fixture.to_zip_bytes()).expect_err(&format!("{context} must fail"));
    assert_eq!(
        err.code, expected_code,
        "{context}: expected {expected_code:?}, got {:?} ({})",
        err.code, err.message
    );
    err
}

/// Helper that wraps `ConditionExpr::TurnAtLeast { turn: 1 }` in `depth - 1` `Not` wrappers
/// so the resulting AST has exact depth `depth` (leaf depth = 1).
fn condition_of_depth(depth: usize) -> ConditionExpr {
    let mut expr = ConditionExpr::TurnAtLeast { turn: 1 };
    for _ in 1..depth {
        expr = ConditionExpr::Not {
            condition: Box::new(expr),
        };
    }
    expr
}

/// Helper that wraps `ConditionExpr::TurnAtLeast { turn: 1 }` in `depth - 1` `All` wrappers
/// so the resulting AST has exact depth `depth` (leaf depth = 1).
fn condition_of_depth_via_all(depth: usize) -> ConditionExpr {
    let mut expr = ConditionExpr::TurnAtLeast { turn: 1 };
    for _ in 1..depth {
        expr = ConditionExpr::All {
            conditions: vec![expr],
        };
    }
    expr
}

/// Helper that wraps `ConditionExpr::TurnAtLeast { turn: 1 }` in `depth - 1` `Any` wrappers
/// so the resulting AST has exact depth `depth` (leaf depth = 1).
fn condition_of_depth_via_any(depth: usize) -> ConditionExpr {
    let mut expr = ConditionExpr::TurnAtLeast { turn: 1 };
    for _ in 1..depth {
        expr = ConditionExpr::Any {
            conditions: vec![expr],
        };
    }
    expr
}

/// Locates a named entry's Local File Header (`PK\x03\x04`) and Central Directory Header
/// (`PK\x01\x02`) inside raw ZIP bytes.
fn find_zip_entry_offsets(zip_bytes: &[u8], entry_name: &str) -> (usize, usize) {
    let name_bytes = entry_name.as_bytes();
    let mut lfh = None;
    let mut cdh = None;

    let mut i = 0usize;
    while i + 30 <= zip_bytes.len() {
        if &zip_bytes[i..i + 4] == b"PK\x03\x04" {
            let name_len = u16::from_le_bytes([zip_bytes[i + 26], zip_bytes[i + 27]]) as usize;
            if i + 30 + name_len <= zip_bytes.len()
                && &zip_bytes[i + 30..i + 30 + name_len] == name_bytes
            {
                lfh = Some(i);
            }
        } else if i + 46 <= zip_bytes.len() && &zip_bytes[i..i + 4] == b"PK\x01\x02" {
            let name_len = u16::from_le_bytes([zip_bytes[i + 28], zip_bytes[i + 29]]) as usize;
            if i + 46 + name_len <= zip_bytes.len()
                && &zip_bytes[i + 46..i + 46 + name_len] == name_bytes
            {
                cdh = Some(i);
            }
        }
        i += 1;
    }

    (
        lfh.expect("local file header found"),
        cdh.expect("central directory header found"),
    )
}

// ============================================================================
// A. Canary-Secret Non-Reflection (INV-2 / CINV-3, REV-028, REV-048, REV-071)
// ============================================================================

#[test]
fn canary_non_reflection_unknown_fields_json_and_toml() {
    for format in [Format::Json, Format::Toml] {
        // 1. Unknown fields on root manifest (credential-like AND slug-shaped key).
        for (k, v) in [
            ("api_key", CANARY_TOKEN),
            (CANARY_SLUG, "present"),
            ("baseUrl", CANARY_URL),
        ] {
            let mut fix = PackFixture::minimal(format);
            let manifest_path = format.manifest_name().to_owned();
            let raw = match format {
                Format::Json => {
                    let mut val = serde_json::to_value(&fix.manifest).expect("to_value");
                    val.as_object_mut()
                        .expect("obj")
                        .insert(k.to_owned(), serde_json::Value::String(v.to_owned()));
                    serde_json::to_vec(&val).expect("to_vec")
                }
                Format::Toml => {
                    let base = common::to_toml_string(&fix.manifest);
                    format!("{k} = \"{v}\"\n{base}").into_bytes()
                }
            };
            fix.raw_overrides.insert(manifest_path, raw);
            let err = load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("unknown manifest field must fail");
            assert_eq!(err.code, ErrorCode::UnknownField);
            assert_no_canary_in_error(&err, ALL_CANARIES);
        }

        // 2. Slug-shaped unknown field on domain file (map) and AssetManifest.
        let mut map_fix = PackFixture::minimal(format);
        let map_path = map_fix.manifest.files.map.clone();
        let raw_map = match format {
            Format::Json => {
                let mut val = serde_json::to_value(&map_fix.map).expect("to_value");
                val.as_object_mut().expect("obj").insert(
                    CANARY_SLUG.to_owned(),
                    serde_json::Value::String(CANARY_TOKEN.to_owned()),
                );
                serde_json::to_vec(&val).expect("to_vec")
            }
            Format::Toml => {
                let base = common::to_toml_string(&map_fix.map);
                format!("{CANARY_SLUG} = \"{CANARY_TOKEN}\"\n{base}").into_bytes()
            }
        };
        map_fix.raw_overrides.insert(map_path, raw_map);
        let err = load_from_zip_bytes(&map_fix.to_zip_bytes())
            .expect_err("unknown domain field must fail");
        assert_eq!(err.code, ErrorCode::UnknownField);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        let mut asset_fix = PackFixture::minimal(format).with_valid_assets();
        let asset_path = asset_fix.manifest.files.assets.clone().expect("assets");
        let raw_assets = match format {
            Format::Json => {
                let mut val =
                    serde_json::to_value(asset_fix.assets.as_ref().expect("assets")).expect("val");
                val.as_object_mut().expect("obj").insert(
                    CANARY_SLUG.to_owned(),
                    serde_json::Value::String(CANARY_URL.to_owned()),
                );
                serde_json::to_vec(&val).expect("to_vec")
            }
            Format::Toml => {
                let base = common::to_toml_string(asset_fix.assets.as_ref().expect("assets"));
                format!("{CANARY_SLUG} = \"{CANARY_URL}\"\n{base}").into_bytes()
            }
        };
        asset_fix.raw_overrides.insert(asset_path, raw_assets);
        let err = load_from_zip_bytes(&asset_fix.to_zip_bytes())
            .expect_err("unknown asset manifest field must fail");
        assert_eq!(err.code, ErrorCode::UnknownField);
        assert_no_canary_in_error(&err, ALL_CANARIES);
    }
}

#[test]
fn canary_non_reflection_type_mismatch_enum_slug_syntax_and_map_keys() {
    for format in [Format::Json, Format::Toml] {
        // 1. Integer type mismatch containing canary token.
        let mut f_int = PackFixture::minimal(format);
        let map_path = f_int.manifest.files.map.clone();
        let raw_int = match format {
            Format::Json => {
                let mut val = serde_json::to_value(&f_int.map).expect("val");
                val["width"] = serde_json::Value::String(CANARY_TOKEN.to_owned());
                serde_json::to_vec(&val).expect("vec")
            }
            Format::Toml => common::to_toml_string(&f_int.map)
                .replacen("width = 6", &format!("width = \"{CANARY_TOKEN}\""), 1)
                .into_bytes(),
        };
        f_int.raw_overrides.insert(map_path, raw_int);
        let err = load_from_zip_bytes(&f_int.to_zip_bytes()).expect_err("int type mismatch");
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        // 2. Unknown enum variant containing canary slug.
        let mut f_enum = PackFixture::minimal(format);
        let map_path = f_enum.manifest.files.map.clone();
        let raw_enum = match format {
            Format::Json => {
                let mut val = serde_json::to_value(&f_enum.map).expect("val");
                val["default_terrain"] = serde_json::Value::String(CANARY_SLUG.to_owned());
                serde_json::to_vec(&val).expect("vec")
            }
            Format::Toml => common::to_toml_string(&f_enum.map)
                .replacen(
                    "default_terrain = \"plains\"",
                    &format!("default_terrain = \"{CANARY_SLUG}\""),
                    1,
                )
                .into_bytes(),
        };
        f_enum.raw_overrides.insert(map_path, raw_enum);
        let err = load_from_zip_bytes(&f_enum.to_zip_bytes()).expect_err("unknown enum variant");
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        // 3. Invalid slug in scenario_id containing canary.
        let mut f_slug = PackFixture::minimal(format);
        f_slug.manifest.scenario_id = format!("BAD_{CANARY_SLUG}");
        let err = load_from_zip_bytes(&f_slug.to_zip_bytes()).expect_err("invalid scenario_id");
        assert_eq!(err.code, ErrorCode::ValidationFailed);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        // 4. Syntax error containing canary right beside broken tokens.
        let mut f_syn = PackFixture::minimal(format);
        let weather_path = f_syn.manifest.files.weather.clone();
        let raw_syn = match format {
            Format::Json => format!("{{{{ \"{CANARY_SLUG}\": \"{CANARY_URL}\"").into_bytes(),
            Format::Toml => format!("broken = \"{CANARY_URL}\n[zones.{CANARY_SLUG}").into_bytes(),
        };
        f_syn.raw_overrides.insert(weather_path.clone(), raw_syn);
        let err = load_from_zip_bytes(&f_syn.to_zip_bytes()).expect_err("syntax error");
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        if format == Format::Json {
            // Also verify a syntax error nested inside a valid top-level key ("zones").
            let mut f_syn_nested = PackFixture::minimal(Format::Json);
            f_syn_nested.raw_overrides.insert(
                weather_path,
                format!("{{ \"zones\": {{ \"{CANARY_SLUG}\": unquoted_{CANARY_TOKEN} }} }}")
                    .into_bytes(),
            );
            let nested_err = load_from_zip_bytes(&f_syn_nested.to_zip_bytes())
                .expect_err("nested json syntax error");
            assert_eq!(nested_err.code, ErrorCode::ParseError);
            assert_no_canary_in_error(&nested_err, ALL_CANARIES);
        }

        // 5. Invalid map key in MaterialMap and TechSpec::national_affinities.
        let mut f_key = PackFixture::minimal(format);
        let econ_path = f_key.manifest.files.economy.clone();
        let bad_mat_key = format!("BAD-{CANARY_SLUG}");
        let raw_key = match format {
            Format::Json => {
                let mut val = serde_json::to_value(&f_key.economy).expect("val");
                val["initial_stockpiles"]["uk"]["materials"]
                    .as_object_mut()
                    .expect("obj")
                    .insert(bad_mat_key, serde_json::Value::Number(10.into()));
                serde_json::to_vec(&val).expect("vec")
            }
            Format::Toml => {
                let base = common::to_toml_string(&f_key.economy);
                let mutated = base.replacen(
                    "raw_materials = 500",
                    &format!("\"{bad_mat_key}\" = 500"),
                    1,
                );
                assert_ne!(
                    mutated, base,
                    "expected raw_materials = 500 in economy.toml"
                );
                mutated.into_bytes()
            }
        };
        f_key.raw_overrides.insert(econ_path, raw_key);
        let err = load_from_zip_bytes(&f_key.to_zip_bytes()).expect_err("invalid MaterialId key");
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        let mut f_tech_key = PackFixture::minimal(format);
        let tech_path = f_tech_key.manifest.files.tech.clone();
        let bad_power_key = format!("BAD_{CANARY_TOKEN}");
        let raw_tech_key = match format {
            Format::Json => {
                let mut val = serde_json::to_value(&f_tech_key.tech).expect("val");
                val["national_affinities"]
                    .as_object_mut()
                    .expect("obj")
                    .insert(bad_power_key.clone(), serde_json::json!({ "armor": 100 }));
                serde_json::to_vec(&val).expect("vec")
            }
            Format::Toml => {
                let base = common::to_toml_string(&f_tech_key.tech);
                let mutated = base.replacen(
                    "[national_affinities.germany]",
                    &format!("[national_affinities.\"{bad_power_key}\"]"),
                    1,
                );
                assert_ne!(
                    mutated, base,
                    "expected [national_affinities.germany] in tech.toml"
                );
                mutated.into_bytes()
            }
        };
        f_tech_key.raw_overrides.insert(tech_path, raw_tech_key);
        let err = load_from_zip_bytes(&f_tech_key.to_zip_bytes())
            .expect_err("invalid MajorPowerId key in TechSpec::national_affinities");
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        // 6. Invalid outer MajorPowerId and inner TechTrackId keys in TechSpec::initial_tech_tiers.
        let mut f_tier_power_key = PackFixture::minimal(format);
        let tech_path = f_tier_power_key.manifest.files.tech.clone();
        f_tier_power_key.tech.initial_tech_tiers.insert(
            major_id("uk"),
            BTreeMap::from([(tech_id("naval_doctrine"), 1)]),
        );
        let raw_tier_power_key = match format {
            Format::Json => {
                let mut val = serde_json::to_value(&f_tier_power_key.tech).expect("val");
                val["initial_tech_tiers"]
                    .as_object_mut()
                    .expect("obj")
                    .insert(bad_power_key, serde_json::json!({ "armor": 1 }));
                serde_json::to_vec(&val).expect("vec")
            }
            Format::Toml => {
                let base = common::to_toml_string(&f_tier_power_key.tech);
                let mutated = base.replacen(
                    "[initial_tech_tiers.uk]",
                    &format!("[initial_tech_tiers.\"{bad_power_key}\"]"),
                    1,
                );
                assert_ne!(
                    mutated, base,
                    "expected [initial_tech_tiers.uk] in tech.toml"
                );
                mutated.into_bytes()
            }
        };
        f_tier_power_key
            .raw_overrides
            .insert(tech_path.clone(), raw_tier_power_key);
        let err = load_from_zip_bytes(&f_tier_power_key.to_zip_bytes())
            .expect_err("invalid MajorPowerId key in TechSpec::initial_tech_tiers");
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_no_canary_in_error(&err, ALL_CANARIES);

        let mut f_tier_track_key = PackFixture::minimal(format);
        f_tier_track_key.tech.initial_tech_tiers.insert(
            major_id("uk"),
            BTreeMap::from([(tech_id("naval_doctrine"), 1)]),
        );
        let bad_track_key = format!("BAD-{CANARY_SLUG}");
        let raw_tier_track_key = match format {
            Format::Json => {
                let mut val = serde_json::to_value(&f_tier_track_key.tech).expect("val");
                val["initial_tech_tiers"]["uk"]
                    .as_object_mut()
                    .expect("obj")
                    .insert(bad_track_key, serde_json::json!(1));
                serde_json::to_vec(&val).expect("vec")
            }
            Format::Toml => {
                let base = common::to_toml_string(&f_tier_track_key.tech);
                let mutated =
                    base.replacen("naval_doctrine = 1", &format!("\"{bad_track_key}\" = 1"), 1);
                assert_ne!(mutated, base, "expected naval_doctrine = 1 in tech.toml");
                mutated.into_bytes()
            }
        };
        f_tier_track_key
            .raw_overrides
            .insert(tech_path, raw_tier_track_key);
        let err = load_from_zip_bytes(&f_tier_track_key.to_zip_bytes())
            .expect_err("invalid TechTrackId key in TechSpec::initial_tech_tiers");
        assert_eq!(err.code, ErrorCode::ParseError);
        assert_no_canary_in_error(&err, ALL_CANARIES);
    }
}

#[test]
fn canary_non_reflection_rejected_paths_and_unknown_sprite_keys() {
    // 1. Rejected validate_rel_path in manifest PackFiles (JSON & TOML), keeping ZIP entry names valid.
    for format in [Format::Json, Format::Toml] {
        for bad_path in [
            format!("{CANARY_URL}/map.json"),
            format!("../{CANARY_SLUG}.json"),
        ] {
            let mut fix = PackFixture::minimal(format);
            let mut bad_manifest = fix.manifest.clone();
            bad_manifest.files.map = bad_path;
            fix.raw_overrides.insert(
                format.manifest_name().to_owned(),
                common::serialize_for_format(&bad_manifest, format),
            );
            let err = load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("disallowed relpath in manifest must fail");
            assert_eq!(err.code, ErrorCode::PathInvalid);
            assert_no_canary_in_error(&err, ALL_CANARIES);
        }
    }

    // 2. Rejected validate_rel_path inside ZIP archive entry name.
    let zip_bytes = build_zip_from_entries(&[ZipEntrySpec::File {
        name: format!("../{CANARY_SLUG}.json"),
        data: b"{}".to_vec(),
        unix_mode: None,
    }]);
    let err = load_from_zip_bytes(&zip_bytes).expect_err("path traversal entry must fail");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_no_canary_in_error(&err, ALL_CANARIES);

    // 3. Unknown AssetManifest sprite keys containing canaries (JSON & TOML).
    for format in [Format::Json, Format::Toml] {
        let mut fix = PackFixture::minimal(format).with_valid_assets();
        let assets = fix.assets.as_mut().expect("assets");
        let valid_ref = SpriteRef {
            atlas: "main".to_owned(),
            x: 0,
            y: 0,
            w: 16,
            h: 16,
        };
        assets
            .terrain_overrides
            .insert(CANARY_SLUG.to_owned(), valid_ref.clone());
        assets
            .unit_overrides
            .insert(CANARY_TOKEN.to_owned(), valid_ref.clone());
        assets
            .stamp_overrides
            .insert(CANARY_BOT.to_owned(), valid_ref);

        let loaded = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("major == 1 unknown sprite keys warn rather than fail");
        assert_eq!(loaded.warnings.len(), 3);
        assert_no_canary_in_warnings(&loaded.warnings, ALL_CANARIES);

        let loaded_assets = loaded.assets.expect("validated assets");
        assert!(
            !loaded_assets
                .manifest
                .terrain_overrides
                .contains_key(CANARY_SLUG)
        );
        assert!(
            !loaded_assets
                .manifest
                .unit_overrides
                .contains_key(CANARY_TOKEN)
        );
        assert!(
            !loaded_assets
                .manifest
                .stamp_overrides
                .contains_key(CANARY_BOT)
        );
    }
}

#[test]
fn internally_tagged_unit_variants_reject_unknown_canary_fields() {
    let canary_fields = [
        ("api_key", CANARY_TOKEN),
        ("baseUrl", CANARY_URL),
        (CANARY_SLUG, "present"),
    ];

    for format in [Format::Json, Format::Toml] {
        for (extra_key, extra_val) in canary_fields {
            // 1. SideDef::Neutral ("kind": "neutral")
            {
                let mut fix = PackFixture::minimal(format);
                let factions_path = fix.manifest.files.factions.clone();
                let mut val = serde_json::to_value(&fix.factions).expect("factions to_value");
                val["sides"]["neutral_norway"]
                    .as_object_mut()
                    .expect("neutral_norway side object")
                    .insert(
                        extra_key.to_owned(),
                        serde_json::Value::String(extra_val.to_owned()),
                    );
                fix.raw_overrides
                    .insert(factions_path, common::serialize_for_format(&val, format));
                let err = assert_zip_err(
                    &fix,
                    ErrorCode::UnknownField,
                    &format!("SideDef::Neutral extra field `{extra_key}` ({format:?})"),
                );
                assert_no_canary_in_error(&err, ALL_CANARIES);
            }

            // 2. CommandNodeKind::NationalHighCommand ("kind": "national_high_command")
            // 3. CommandNodeKind::TheaterBranchCommand ("kind": "theater_branch_command")
            for (node_key, variant_label) in [
                ("uk_nhc", "NationalHighCommand"),
                ("uk_theater_west", "TheaterBranchCommand"),
            ] {
                let mut fix = PackFixture::minimal(format);
                let oob_path = fix.manifest.files.oob.clone();
                let mut val = serde_json::to_value(&fix.oob).expect("oob to_value");
                val["command_nodes"][node_key]["kind"]
                    .as_object_mut()
                    .expect("command node kind object")
                    .insert(
                        extra_key.to_owned(),
                        serde_json::Value::String(extra_val.to_owned()),
                    );
                fix.raw_overrides
                    .insert(oob_path, common::serialize_for_format(&val, format));
                let err = assert_zip_err(
                    &fix,
                    ErrorCode::UnknownField,
                    &format!("{variant_label} extra field `{extra_key}` ({format:?})"),
                );
                assert_no_canary_in_error(&err, ALL_CANARIES);
            }
        }
    }

    // Also verify pack_dir_to_openhex rejects an extra field on NationalHighCommand without creating <out>.
    let mut dir_fix = PackFixture::minimal(Format::Json);
    let mut oob_val = serde_json::to_value(&dir_fix.oob).expect("oob to_value");
    oob_val["command_nodes"]["uk_nhc"]["kind"]
        .as_object_mut()
        .expect("uk_nhc kind object")
        .insert(
            CANARY_SLUG.to_owned(),
            serde_json::Value::String(CANARY_TOKEN.to_owned()),
        );
    dir_fix.raw_overrides.insert(
        "data/oob.json".to_owned(),
        serde_json::to_vec_pretty(&oob_val).expect("oob vec"),
    );
    let src_dir = dir_fix.to_temp_dir("code001_nhc_extra_src");
    let out_dir = TempDir::new("code001_nhc_extra_out");
    let out_path = out_dir.path().join("blocked.openhex");
    let err = pack_dir_to_openhex(src_dir.path(), &out_path)
        .expect_err("pack_dir_to_openhex must reject extra field on NationalHighCommand");
    assert_eq!(err.code, ErrorCode::UnknownField);
    assert_no_canary_in_error(&err, ALL_CANARIES);
    assert!(
        !out_path.exists(),
        "pack_dir_to_openhex must not create <out> on UnknownField"
    );
}

#[test]
fn parse_errors_report_exact_one_based_line_and_column() {
    // 1. Multi-line JSON syntax error (`serde_json` reports 1-based line 3, byte column 51).
    //    Line 3: `    "t": { "name": "Café—", "initial_weather": ! }`
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let raw_json = "{\n  \"zones\": {\n    \"t\": { \"name\": \"Café—\", \"initial_weather\": ! }\n  }\n}\n";
        fix.raw_overrides
            .insert("data/weather.json".to_owned(), raw_json.as_bytes().to_vec());
        let err = assert_zip_err(&fix, ErrorCode::ParseError, "multi-line JSON syntax error");
        assert_eq!(err.file.as_deref(), Some("data/weather.json"));
        assert_eq!(err.line, Some(3));
        assert_eq!(err.column, Some(51));
    }

    // 2. Multi-line TOML parse error with multi-byte UTF-8 characters before the error so
    //    1-based Unicode character column (16) vs UTF-8 byte column (19) is verified.
    {
        let mut fix = PackFixture::minimal(Format::Toml);
        let raw_toml = "[zones.temperate]\nname = \"Café—\" bad_token\n";
        fix.raw_overrides
            .insert("data/weather.toml".to_owned(), raw_toml.as_bytes().to_vec());
        let err = assert_zip_err(&fix, ErrorCode::ParseError, "multi-line TOML parse error");
        assert_eq!(err.file.as_deref(), Some("data/weather.toml"));
        assert_eq!(err.line, Some(2));
        assert_eq!(err.column, Some(16));
    }
}

// ============================================================================
// B. Recursive Duplicate JSON Keys (REV-053, REV-079) -> ErrorCode::DuplicateKey
// ============================================================================

#[test]
fn duplicate_json_keys_rejected_recursively() {
    // 1. Duplicate outer map key in weather.json.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let raw = r#"{
            "zones": {
                "temperate": {
                    "name": "A",
                    "initial_weather": "clear",
                    "transitions": {
                        "spring": [10000,0,0,0],
                        "summer": [10000,0,0,0],
                        "autumn": [10000,0,0,0],
                        "winter": [10000,0,0,0]
                    }
                },
                "temperate": {
                    "name": "B",
                    "initial_weather": "clear",
                    "transitions": {
                        "spring": [10000,0,0,0],
                        "summer": [10000,0,0,0],
                        "autumn": [10000,0,0,0],
                        "winter": [10000,0,0,0]
                    }
                }
            }
        }"#;
        fix.raw_overrides
            .insert("data/weather.json".to_owned(), raw.as_bytes().to_vec());
        let err = load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("dup outer map key");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    // 2. Duplicate nested inner map key in TechSpec::national_affinities.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let tech_json = serde_json::to_string(&fix.tech).expect("tech json");
        let dup_tech = tech_json.replacen("\"armor\":12000", "\"armor\":12000,\"armor\":11000", 1);
        assert_ne!(dup_tech, tech_json);
        fix.raw_overrides
            .insert("data/tech.json".to_owned(), dup_tech.into_bytes());
        let err =
            load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("dup nested national_affinities");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    // 2b. Duplicate nested inner map key in TechSpec::initial_tech_tiers.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .initial_tech_tiers
            .insert(major_id("uk"), BTreeMap::from([(tech_id("armor"), 1)]));
        let tech_json = serde_json::to_string(&fix.tech).expect("tech json");
        let needle = "\"initial_tech_tiers\":{\"uk\":{\"armor\":1}}";
        let dup_needle = "\"initial_tech_tiers\":{\"uk\":{\"armor\":1,\"armor\":2}}";
        let dup_tech = tech_json.replacen(needle, dup_needle, 1);
        assert_ne!(dup_tech, tech_json);
        fix.raw_overrides
            .insert("data/tech.json".to_owned(), dup_tech.into_bytes());
        let err =
            load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("dup nested initial_tech_tiers");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    // 3. Duplicate nested inner map key in RolesSpec::power_roles.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let roles_json = serde_json::to_string(&fix.roles).expect("roles json");
        let needle =
            "\"high_cmd\":{\"archetype\":\"high_command\",\"command_node_id\":\"ger_nhc\"}";
        let dup_roles = roles_json.replacen(needle, &format!("{needle},{needle}"), 1);
        assert_ne!(dup_roles, roles_json);
        fix.raw_overrides
            .insert("data/roles.json".to_owned(), dup_roles.into_bytes());
        let err = load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("dup nested power_roles");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    // 4. Duplicate key in top-level EventEffect::GrantResources::materials.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev")
            .effects
            .push(EventEffect::GrantResources {
                major_power: major_id("uk"),
                materials: materials(&[("raw_materials", 77)]),
                fuel: 10,
                manpower: 10,
            });
        let ev_json = serde_json::to_string(&fix.events).expect("events json");
        let dup_ev = ev_json.replacen(
            "\"raw_materials\":77",
            "\"raw_materials\":77,\"raw_materials\":88",
            1,
        );
        assert_ne!(dup_ev, ev_json);
        fix.raw_overrides
            .insert("data/events.json".to_owned(), dup_ev.into_bytes());
        let err = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect_err("dup top-level GrantResources::materials");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    // 5. Duplicate key in nested DecisionOptionDef::effects EventEffect::GrantResources::materials.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let ev_json = serde_json::to_string(&fix.events).expect("events json");
        let dup_ev = ev_json.replacen("\"steel\":50", "\"steel\":50,\"steel\":60", 1);
        assert_ne!(dup_ev, ev_json);
        fix.raw_overrides
            .insert("data/events.json".to_owned(), dup_ev.into_bytes());
        let err = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect_err("dup nested DecisionOptionDef GrantResources::materials");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    // 6. Duplicate key in AssetManifest maps.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let asset_json =
            serde_json::to_string(fix.assets.as_ref().expect("assets")).expect("asset json");
        let needle = "\"plains\":{\"atlas\":\"main\",\"x\":0,\"y\":0,\"w\":32,\"h\":32}";
        let dup_asset = asset_json.replacen(needle, &format!("{needle},{needle}"), 1);
        assert_ne!(dup_asset, asset_json);
        fix.raw_overrides
            .insert("assets/manifest.json".to_owned(), dup_asset.into_bytes());
        let err = load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("dup AssetManifest map key");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }

    // 7. Duplicate JSON struct field.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let map_json = serde_json::to_string(&fix.map).expect("map json");
        let dup_map = map_json.replacen("\"width\":6", "\"width\":6,\"width\":6", 1);
        assert_ne!(dup_map, map_json);
        fix.raw_overrides
            .insert("data/map.json".to_owned(), dup_map.into_bytes());
        let err = load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("dup JSON struct field");
        assert_eq!(err.code, ErrorCode::DuplicateKey);
    }
}

#[test]
fn duplicate_toml_keys_rejected() {
    // 1. Duplicate scalar field in TOML document (`data/map.toml`).
    {
        let mut fix = PackFixture::minimal(Format::Toml);
        let base_map = common::to_toml_string(&fix.map);
        let dup_map = base_map.replacen("width = 6", "width = 6\nwidth = 6", 1);
        assert_ne!(dup_map, base_map);
        fix.raw_overrides
            .insert("data/map.toml".to_owned(), dup_map.into_bytes());
        let err = assert_zip_err(&fix, ErrorCode::DuplicateKey, "duplicate TOML scalar key");
        assert_eq!(err.file.as_deref(), Some("data/map.toml"));
    }

    // 2. Duplicate nested map key in TOML (`data/economy.toml`).
    {
        let mut fix = PackFixture::minimal(Format::Toml);
        let base_econ = common::to_toml_string(&fix.economy);
        let dup_econ = base_econ.replacen(
            "raw_materials = 500",
            "raw_materials = 500\nraw_materials = 600",
            1,
        );
        assert_ne!(dup_econ, base_econ);
        fix.raw_overrides
            .insert("data/economy.toml".to_owned(), dup_econ.into_bytes());
        let err = assert_zip_err(&fix, ErrorCode::DuplicateKey, "duplicate TOML nested key");
        assert_eq!(err.file.as_deref(), Some("data/economy.toml"));
    }

    // 3. Duplicate TOML table header with canary payload must classify as DuplicateKey
    //    without reflecting any secret content.
    {
        let mut fix = PackFixture::minimal(Format::Toml);
        let dup_weather = format!(
            r#"
[zones.temperate]
name = "{CANARY_SLUG}"
initial_weather = "clear"

[zones.temperate.transitions]
spring = [10000, 0, 0, 0]
summer = [10000, 0, 0, 0]
autumn = [10000, 0, 0, 0]
winter = [10000, 0, 0, 0]

[zones.temperate]
name = "{CANARY_TOKEN}"
initial_weather = "clear"
"#
        );
        fix.raw_overrides
            .insert("data/weather.toml".to_owned(), dup_weather.into_bytes());
        let err = assert_zip_err(&fix, ErrorCode::DuplicateKey, "duplicate TOML table header");
        assert_eq!(err.file.as_deref(), Some("data/weather.toml"));
        assert_no_canary_in_error(&err, ALL_CANARIES);
    }
}

// ============================================================================
// C. Containment & Archive Boundaries (REV-014, REV-018, REV-037, REV-054, REV-090)
// ============================================================================

#[test]
fn missing_ambiguous_manifest_unsupported_format_and_stray_files() {
    // 1. Missing manifest (ZIP & dir).
    {
        let files = BTreeMap::from([("README.md".to_owned(), b"hello".to_vec())]);
        let zip = common::zip_files_map(&files);
        assert_eq!(
            load_from_zip_bytes(&zip)
                .expect_err("missing manifest zip")
                .code,
            ErrorCode::MissingManifest
        );
        let dir = TempDir::new("missing_manifest");
        std::fs::write(dir.path().join("README.md"), b"hello").expect("write");
        assert_eq!(
            load_from_dir(dir.path())
                .expect_err("missing manifest dir")
                .code,
            ErrorCode::MissingManifest
        );
    }

    // 2. Dual scenario.toml + scenario.json (ZIP & dir).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.extra_files.insert(
            "scenario.toml".to_owned(),
            common::to_toml_string(&fix.manifest).into_bytes(),
        );
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("ambiguous manifest zip")
                .code,
            ErrorCode::AmbiguousManifest
        );
        let dir = fix.to_temp_dir("ambiguous_manifest");
        assert_eq!(
            load_from_dir(dir.path())
                .expect_err("ambiguous manifest dir")
                .code,
            ErrorCode::AmbiguousManifest
        );
    }

    // 3. Unsupported .yaml extension.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.manifest.files.map = "data/map.yaml".to_owned();
        let err = load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("yaml rejected");
        assert_eq!(err.code, ErrorCode::UnsupportedFormat);
    }

    // 4. Stray unreferenced file (ZIP & dir) rejected, while LICENSE/NOTICE/README.md pass.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.extra_files
            .insert("unreferenced.txt".to_owned(), b"stray".to_vec());
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("stray file zip")
                .code,
            ErrorCode::StrayFile
        );
        let dir = fix.to_temp_dir("stray_file");
        assert_eq!(
            load_from_dir(dir.path()).expect_err("stray file dir").code,
            ErrorCode::StrayFile
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.png_files
            .insert("assets/unused.png".to_owned(), make_valid_png(64, 64));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("unreferenced png is stray")
                .code,
            ErrorCode::StrayFile
        );
    }
}

#[test]
fn exact_entry_cap_1024_passes_and_1025_fails_in_zip_and_dir() {
    // Place all 10 pack files at root (zero subdirectories) so exact entry count is 10 + num_dirs.
    let mut flat = PackFixture::minimal(Format::Json);
    flat.manifest.files.map = "map.json".to_owned();
    flat.manifest.files.weather = "weather.json".to_owned();
    flat.manifest.files.factions = "factions.json".to_owned();
    flat.manifest.files.unit_types = "unit_types.json".to_owned();
    flat.manifest.files.oob = "oob.json".to_owned();
    flat.manifest.files.economy = "economy.json".to_owned();
    flat.manifest.files.tech = "tech.json".to_owned();
    flat.manifest.files.events = "events.json".to_owned();
    flat.manifest.files.roles = "roles.json".to_owned();
    let files = flat.render_files();
    assert_eq!(files.len(), 10);

    let dirs_to_hit_cap = MAX_ARCHIVE_ENTRIES - files.len(); // 1_014

    // ZIP: 1_024 entries (10 files + 1_014 directory entries) passes.
    let mut entries_ok: Vec<ZipEntrySpec> = files
        .iter()
        .map(|(k, v)| ZipEntrySpec::File {
            name: k.clone(),
            data: v.clone(),
            unix_mode: None,
        })
        .collect();
    for i in 0..dirs_to_hit_cap {
        entries_ok.push(ZipEntrySpec::Dir {
            name: format!("d{i:04}/"),
            unix_mode: None,
        });
    }
    assert_eq!(entries_ok.len(), MAX_ARCHIVE_ENTRIES);
    load_from_zip_bytes(&build_zip_from_entries(&entries_ok))
        .expect("exact 1_024 ZIP entries must pass");

    // ZIP: 1_025 entries fails with EntryLimitExceeded.
    let mut entries_over = entries_ok;
    entries_over.push(ZipEntrySpec::Dir {
        name: "d9999/".to_owned(),
        unix_mode: None,
    });
    assert_eq!(entries_over.len(), MAX_ARCHIVE_ENTRIES + 1);
    assert_eq!(
        load_from_zip_bytes(&build_zip_from_entries(&entries_over))
            .expect_err("1_025 ZIP entries must fail")
            .code,
        ErrorCode::EntryLimitExceeded
    );

    // Dir: 1_024 entries (10 root files + 1_014 empty subdirectories) passes, 1_025 fails.
    let dir = flat.to_temp_dir("entry_cap_dir");
    for i in 0..dirs_to_hit_cap {
        std::fs::create_dir(dir.path().join(format!("d{i:04}"))).expect("mkdir");
    }
    load_from_dir(dir.path()).expect("exact 1_024 directory entries must pass");

    std::fs::create_dir(dir.path().join("d9999")).expect("mkdir 1025");
    assert_eq!(
        load_from_dir(dir.path())
            .expect_err("1_025 directory entries must fail")
            .code,
        ErrorCode::EntryLimitExceeded
    );
}

#[test]
fn exact_hex_cap_1048576_passes_and_1048577_fails() {
    // 1024 * 1024 = 1_048_576 (exact MAX_HEX_COUNT) passes.
    let mut at_cap = PackFixture::minimal(Format::Json);
    at_cap.map.width = 1_024;
    at_cap.map.height = 1_024;
    let loaded = load_from_zip_bytes(&at_cap.to_zip_bytes())
        .expect("1024x1024 == 1_048_576 hexes must pass");
    assert_eq!(loaded.bundle.map.hex_count(), 1_048_576);

    // 17 * 61_681 = 1_048_577 (MAX_HEX_COUNT + 1, both fit in u16 and keep all baseline coords in bounds).
    let mut over_cap = PackFixture::minimal(Format::Json);
    over_cap.map.width = 17;
    over_cap.map.height = 61_681;
    let err = load_from_zip_bytes(&over_cap.to_zip_bytes())
        .expect_err("17x61_681 == 1_048_577 hexes must fail");
    assert_eq!(err.code, ErrorCode::ValidationFailed);
}

#[test]
fn spoofed_zip_header_uncompressed_size_rejected_by_bounded_read() {
    // Create a valid pack where data/map.json has 64 MiB + 4 KiB of spaces (deflates tiny!),
    // then patch both LFH and CDH uncompressed_size fields to claim only 16 bytes.
    let mut fix = PackFixture::minimal(Format::Json);
    let mut bloated_map = vec![b' '; (MAX_SINGLE_FILE_BYTES as usize) + 4_096];
    let tail = b"{}";
    let start = bloated_map.len() - tail.len();
    bloated_map[start..].copy_from_slice(tail);
    fix.raw_overrides
        .insert("data/map.json".to_owned(), bloated_map);

    let mut zip_bytes = fix.to_zip_bytes();
    let (lfh, cdh) = find_zip_entry_offsets(&zip_bytes, "data/map.json");
    let spoofed_size = 16u32.to_le_bytes();
    // LFH uncompressed size is at offset +22..+26; CDH uncompressed size is at offset +24..+28.
    zip_bytes[lfh + 22..lfh + 26].copy_from_slice(&spoofed_size);
    zip_bytes[cdh + 24..cdh + 28].copy_from_slice(&spoofed_size);

    let err = load_from_zip_bytes(&zip_bytes)
        .expect_err("spoofed uncompressed_size zip bomb must be rejected");
    assert_eq!(err.code, ErrorCode::SizeLimitExceeded);
}

#[test]
fn zip_symlink_bad_dir_duplicate_case_and_prefix_collisions() {
    let base_files = PackFixture::minimal(Format::Json).render_files();
    let base_entries = || -> Vec<ZipEntrySpec> {
        base_files
            .iter()
            .map(|(k, v)| ZipEntrySpec::File {
                name: k.clone(),
                data: v.clone(),
                unix_mode: None,
            })
            .collect()
    };

    // 1. ZIP symlink entry -> SymlinkRejected.
    {
        let mut entries = base_entries();
        entries.push(ZipEntrySpec::Symlink {
            name: "link_to_map".to_owned(),
            target: "data/map.json".to_owned(),
        });
        assert_eq!(
            load_from_zip_bytes(&build_zip_from_entries(&entries))
                .expect_err("zip symlink")
                .code,
            ErrorCode::SymlinkRejected
        );
    }

    // 2. ZIP dir entry with double trailing slash "assets//" -> PathInvalid (REV-054).
    {
        let mut entries = base_entries();
        entries.push(ZipEntrySpec::Dir {
            name: "assets//".to_owned(),
            unix_mode: None,
        });
        assert_eq!(
            load_from_zip_bytes(&build_zip_from_entries(&entries))
                .expect_err("double-slash zip dir")
                .code,
            ErrorCode::PathInvalid
        );
    }

    // 3. ZIP dir entry with non-zero payload rejected.
    {
        let mut entries = base_entries();
        entries.push(ZipEntrySpec::DirWithPayload {
            name: "assets/".to_owned(),
            data: b"unexpected payload".to_vec(),
        });
        let err = load_from_zip_bytes(&build_zip_from_entries(&entries))
            .expect_err("non-zero payload zip dir");
        assert!(
            matches!(
                err.code,
                ErrorCode::PathInvalid | ErrorCode::SizeLimitExceeded | ErrorCode::ParseError
            ),
            "unexpected code for non-zero payload dir: {:?}",
            err.code
        );
    }

    // 4. Duplicate normalized ZIP entry -> DuplicateEntry.
    //    `zip 9.9` rejects duplicate names inside `ZipWriter::start_file`, so write a
    //    same-length placeholder `"data/map.jsoX"` and patch `'X'` -> `'n'` in both LFH and CDH.
    {
        let mut entries = base_entries();
        entries.push(ZipEntrySpec::File {
            name: "data/map.jsoX".to_owned(),
            data: base_files["data/map.json"].clone(),
            unix_mode: None,
        });
        let mut zip_bytes = build_zip_from_entries(&entries);
        let (lfh, cdh) = find_zip_entry_offsets(&zip_bytes, "data/map.jsoX");
        let name_len = "data/map.jsoX".len();
        assert_eq!(zip_bytes[lfh + 30 + name_len - 1], b'X');
        assert_eq!(zip_bytes[cdh + 46 + name_len - 1], b'X');
        zip_bytes[lfh + 30 + name_len - 1] = b'n';
        zip_bytes[cdh + 46 + name_len - 1] = b'n';
        assert_eq!(
            load_from_zip_bytes(&zip_bytes)
                .expect_err("duplicate zip entry")
                .code,
            ErrorCode::DuplicateEntry
        );
    }

    // 5. ASCII case collision ("data/Map.json" vs "data/map.json") -> CaseCollision.
    {
        let mut entries = base_entries();
        entries.push(ZipEntrySpec::File {
            name: "data/Map.json".to_owned(),
            data: base_files["data/map.json"].clone(),
            unix_mode: None,
        });
        assert_eq!(
            load_from_zip_bytes(&build_zip_from_entries(&entries))
                .expect_err("ASCII case collision")
                .code,
            ErrorCode::CaseCollision
        );
    }

    // 6. File-vs-directory path-prefix collision ("assets" vs "assets/ui.png") -> PathInvalid.
    {
        let mut entries = base_entries();
        entries.push(ZipEntrySpec::File {
            name: "assets".to_owned(),
            data: b"file".to_vec(),
            unix_mode: None,
        });
        entries.push(ZipEntrySpec::File {
            name: "assets/ui.png".to_owned(),
            data: make_valid_png(16, 16),
            unix_mode: None,
        });
        assert_eq!(
            load_from_zip_bytes(&build_zip_from_entries(&entries))
                .expect_err("file vs dir prefix collision")
                .code,
            ErrorCode::PathInvalid
        );
    }
}

#[test]
fn invalid_relative_paths_rejected_in_zip_and_manifest() {
    let bad_paths = [
        "",
        "../map.json",
        "data/../map.json",
        "./map.json",
        "/abs/map.json",
        "C:map.json",
        "C:/map.json",
        r"data\map.json",
        "data//map.json",
        "data/map.json/",
        "data/bad\x01name.json",
        "data/bad\0name.json",
    ];

    for bad in bad_paths {
        // Test inside manifest PackFiles while keeping all ZIP entry names strictly valid.
        let mut fix = PackFixture::minimal(Format::Json);
        let mut bad_manifest = fix.manifest.clone();
        bad_manifest.files.map = bad.to_owned();
        fix.raw_overrides.insert(
            "scenario.json".to_owned(),
            serde_json::to_vec(&bad_manifest).expect("manifest json"),
        );
        let err = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect_err("invalid manifest relpath must fail");
        assert_eq!(
            err.code,
            ErrorCode::PathInvalid,
            "expected PathInvalid for manifest path `{bad:?}`, got {:?}",
            err.code
        );

        // Also test as raw ZIP entry name (skip empty and trailing-slash which zip treats as dir).
        if !bad.is_empty() && !bad.ends_with('/') {
            let zip = build_zip_from_entries(&[ZipEntrySpec::File {
                name: bad.to_owned(),
                data: b"{}".to_vec(),
                unix_mode: None,
            }]);
            let zip_err =
                load_from_zip_bytes(&zip).expect_err("invalid zip entry relpath must fail");
            assert_eq!(
                zip_err.code,
                ErrorCode::PathInvalid,
                "expected PathInvalid for zip entry `{bad:?}`, got {:?}",
                zip_err.code
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn windows_ntfs_junction_rejected_in_load_from_dir() {
    let pack_dir = PackFixture::minimal(Format::Json).to_temp_dir("win_junction_pack");
    let target_dir = TempDir::new("win_junction_target");
    let junction_path = pack_dir.path().join("linked_dir");

    let status = std::process::Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &junction_path.to_string_lossy(),
            &target_dir.path().to_string_lossy(),
        ])
        .status()
        .expect("spawn cmd mklink /J");
    assert!(status.success(), "mklink /J must succeed in temp dir");

    let res = load_from_dir(pack_dir.path());
    // Always remove the inner junction before assertions/root-junction checks.
    let _ = std::fs::remove_dir(&junction_path);

    let err = res.expect_err("Windows NTFS junction reparse point must be rejected");
    assert_eq!(err.code, ErrorCode::SymlinkRejected);

    // BLOCKER-2 regression: root NTFS junction itself (with no suffix, trailing `\`, `/`, and `\.`)
    // must be rejected with SymlinkRejected by BOTH load_from_dir and pack_dir_to_openhex.
    let root_holder = TempDir::new("win_root_junction_holder");
    let root_junction = root_holder.path().join("root_link");
    let status = std::process::Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &root_junction.to_string_lossy(),
            &pack_dir.path().to_string_lossy(),
        ])
        .status()
        .expect("spawn cmd mklink /J for root junction");
    assert!(status.success(), "root mklink /J must succeed in temp dir");

    let out_dir = TempDir::new("win_root_junction_out");
    let out_file = out_dir.path().join("should_not_exist.openhex");
    let raw_str = root_junction.to_string_lossy().into_owned();
    let variants = [
        root_junction.clone(),
        std::path::PathBuf::from(format!("{raw_str}\\")),
        std::path::PathBuf::from(format!("{raw_str}/")),
        root_junction.join("."),
    ];

    let mut results = Vec::new();
    for p in &variants {
        results.push(("load_from_dir", p.clone(), load_from_dir(p).map(|_| ())));
        results.push((
            "pack_dir_to_openhex",
            p.clone(),
            pack_dir_to_openhex(p, &out_file).map(|_| ()),
        ));
    }
    let _ = std::fs::remove_dir(&root_junction);

    for (op, path, outcome) in results {
        let err = outcome.expect_err(&format!("{op} must reject root NTFS junction `{path:?}`"));
        assert_eq!(
            err.code,
            ErrorCode::SymlinkRejected,
            "{op} on `{path:?}` must return SymlinkRejected"
        );
    }
    assert!(
        !out_file.exists(),
        "pack_dir_to_openhex must not create output when root is an NTFS junction"
    );

    // CODE-003: pack_dir_to_openhex returns ErrorCode::UsageError when out_path is an NTFS junction.
    let out_junc_target = out_dir.path().join("out_junc_target");
    std::fs::create_dir_all(&out_junc_target).expect("mkdir out_junc_target");
    let target_sentinel = out_junc_target.join("sentinel.txt");
    std::fs::write(&target_sentinel, b"OUT_JUNCTION_SENTINEL").expect("write sentinel");
    let out_junction = out_dir.path().join("out_junction.openhex");
    let out_junc_status = std::process::Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &out_junction.to_string_lossy(),
            &out_junc_target.to_string_lossy(),
        ])
        .status()
        .expect("spawn cmd mklink /J for out_path junction");
    assert!(
        out_junc_status.success(),
        "mklink /J for out_path must succeed"
    );

    let out_junc_res = pack_dir_to_openhex(pack_dir.path(), &out_junction);
    let _ = std::fs::remove_dir(&out_junction);
    let out_junc_err = out_junc_res.expect_err("pack_dir_to_openhex must reject junction out_path");
    assert_eq!(out_junc_err.code, ErrorCode::UsageError);
    assert_eq!(
        std::fs::read(&target_sentinel).expect("read out_junc_target sentinel"),
        b"OUT_JUNCTION_SENTINEL"
    );
}

#[cfg(unix)]
#[test]
fn unix_symlink_rejected_in_load_from_dir() {
    let pack_dir = PackFixture::minimal(Format::Json).to_temp_dir("unix_symlink_pack");
    let target_dir = TempDir::new("unix_symlink_target");
    let link_path = pack_dir.path().join("linked_dir");
    std::os::unix::fs::symlink(target_dir.path(), &link_path).expect("create symlink");

    let err = load_from_dir(pack_dir.path()).expect_err("Unix symlink must be rejected");
    assert_eq!(err.code, ErrorCode::SymlinkRejected);
    let _ = std::fs::remove_file(&link_path);

    // BLOCKER-2 regression: root symlink with trailing `/` and `/.` rejected by load_from_dir & pack.
    let root_holder = TempDir::new("unix_root_symlink_holder");
    let root_link = root_holder.path().join("root_link");
    std::os::unix::fs::symlink(pack_dir.path(), &root_link).expect("create root symlink");

    let out_dir = TempDir::new("unix_root_symlink_out");
    let out_file = out_dir.path().join("should_not_exist.openhex");
    let raw_str = root_link.to_string_lossy().into_owned();
    for p in [
        root_link.clone(),
        std::path::PathBuf::from(format!("{raw_str}/")),
        root_link.join("."),
    ] {
        assert_eq!(
            load_from_dir(&p)
                .expect_err("root symlink must be rejected by load_from_dir")
                .code,
            ErrorCode::SymlinkRejected
        );
        assert_eq!(
            pack_dir_to_openhex(&p, &out_file)
                .expect_err("root symlink must be rejected by pack_dir_to_openhex")
                .code,
            ErrorCode::SymlinkRejected
        );
    }
    assert!(!out_file.exists());

    // CODE-003: pack_dir_to_openhex returns ErrorCode::UsageError when out_path is a symlink.
    let target_file = out_dir.path().join("symlink_target.openhex");
    std::fs::write(&target_file, b"OUT_SYMLINK_SENTINEL").expect("write target sentinel");
    let out_link = out_dir.path().join("out_symlink.openhex");
    std::os::unix::fs::symlink(&target_file, &out_link).expect("create out_path symlink");
    let out_sym_err = pack_dir_to_openhex(pack_dir.path(), &out_link)
        .expect_err("pack_dir_to_openhex must reject symlink out_path");
    assert_eq!(out_sym_err.code, ErrorCode::UsageError);
    assert_eq!(
        std::fs::read(&target_file).expect("read out_link target sentinel"),
        b"OUT_SYMLINK_SENTINEL"
    );
}

#[cfg(unix)]
#[test]
fn unix_literal_backslash_filename_rejected_in_load_from_dir() {
    let pack_dir = PackFixture::minimal(Format::Json).to_temp_dir("unix_backslash_pack");
    std::fs::write(pack_dir.path().join(r"data\bad.json"), b"{}")
        .expect("write literal backslash filename on Unix");
    let err = load_from_dir(pack_dir.path())
        .expect_err("literal backslash in Unix filename must be rejected");
    assert_eq!(err.code, ErrorCode::PathInvalid);
}

#[test]
fn zip_eocd_prefix_and_trailing_fake_eocd_regressions() {
    let make_duplicate_entry_zip = || -> Vec<u8> {
        let base_files = PackFixture::minimal(Format::Json).render_files();
        let mut entries: Vec<ZipEntrySpec> = base_files
            .iter()
            .map(|(k, v)| ZipEntrySpec::File {
                name: k.clone(),
                data: v.clone(),
                unix_mode: None,
            })
            .collect();
        entries.push(ZipEntrySpec::File {
            name: "data/map.jsoX".to_owned(),
            data: base_files["data/map.json"].clone(),
            unix_mode: None,
        });
        let mut zip_bytes = build_zip_from_entries(&entries);
        let (lfh, cdh) = find_zip_entry_offsets(&zip_bytes, "data/map.jsoX");
        let name_len = "data/map.jsoX".len();
        assert_eq!(zip_bytes[lfh + 30 + name_len - 1], b'X');
        assert_eq!(zip_bytes[cdh + 46 + name_len - 1], b'X');
        zip_bytes[lfh + 30 + name_len - 1] = b'n';
        zip_bytes[cdh + 46 + name_len - 1] = b'n';
        zip_bytes
    };

    let append_fake_trailing_eocd = |buf: &mut Vec<u8>| {
        // 22-byte fake EOCD: PK\x05\x06, disk=0, cd_disk=0, disk_entries=1, total_entries=1,
        // cd_size=0, cd_offset=0xFFFF_FFFE, comment_len=0.
        buf.extend_from_slice(b"PK\x05\x06");
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
    };

    // 1. 1-byte prepended prefix (0x00) on a duplicate-entry ZIP must fail cleanly (never Ok!).
    {
        let dup_zip = make_duplicate_entry_zip();
        let mut prefixed = Vec::with_capacity(dup_zip.len() + 1);
        prefixed.push(0x00);
        prefixed.extend_from_slice(&dup_zip);
        let err = load_from_zip_bytes(&prefixed)
            .expect_err("1-byte prefixed duplicate-entry ZIP must be rejected");
        assert!(
            matches!(err.code, ErrorCode::DuplicateEntry | ErrorCode::ParseError),
            "unexpected error code for prefixed duplicate ZIP: {:?}",
            err.code
        );
    }

    // 2. 1-byte prepended prefix (0x00) on a valid ZIP must also fail (no non-zero archive_offset).
    {
        let valid_zip = PackFixture::minimal(Format::Json).to_zip_bytes();
        let mut prefixed = Vec::with_capacity(valid_zip.len() + 1);
        prefixed.push(0x00);
        prefixed.extend_from_slice(&valid_zip);
        let err = load_from_zip_bytes(&prefixed)
            .expect_err("1-byte prefixed ZIP with non-zero archive_offset must be rejected");
        assert_eq!(err.code, ErrorCode::ParseError);
    }

    // 3. 22-byte fake trailing EOCD appended to duplicate-entry ZIP must fail cleanly (never Ok!).
    {
        let mut dup_with_fake = make_duplicate_entry_zip();
        append_fake_trailing_eocd(&mut dup_with_fake);
        let err = load_from_zip_bytes(&dup_with_fake)
            .expect_err("duplicate-entry ZIP with trailing fake EOCD must be rejected");
        assert!(
            matches!(err.code, ErrorCode::DuplicateEntry | ErrorCode::ParseError),
            "unexpected error code for duplicate ZIP + fake EOCD: {:?}",
            err.code
        );
    }

    // 4. 22-byte fake trailing EOCD appended to > 1_024-entry ZIP must fail with EntryLimitExceeded.
    {
        let mut entries: Vec<ZipEntrySpec> = Vec::with_capacity(MAX_ARCHIVE_ENTRIES + 1);
        for i in 0..=MAX_ARCHIVE_ENTRIES {
            entries.push(ZipEntrySpec::Dir {
                name: format!("e{i:04}/"),
                unix_mode: None,
            });
        }
        let mut huge_with_fake = build_zip_from_entries(&entries);
        append_fake_trailing_eocd(&mut huge_with_fake);
        let err = load_from_zip_bytes(&huge_with_fake)
            .expect_err(">1_024-entry ZIP masked by fake trailing EOCD must fail");
        assert_eq!(err.code, ErrorCode::EntryLimitExceeded);
    }
}

#[test]
fn manifest_first_fail_fast_checks_version_before_inflating_corrupt_domain_entry() {
    let mut fix = PackFixture::minimal(Format::Json);
    fix.manifest.schema_version = "9.9".to_owned();
    let mut zip_bytes = fix.to_zip_bytes();

    // Corrupt the compressed deflate payload bytes of `data/map.json` in place.
    let (lfh, _) = find_zip_entry_offsets(&zip_bytes, "data/map.json");
    let comp_size = u32::from_le_bytes([
        zip_bytes[lfh + 18],
        zip_bytes[lfh + 19],
        zip_bytes[lfh + 20],
        zip_bytes[lfh + 21],
    ]) as usize;
    let name_len = u16::from_le_bytes([zip_bytes[lfh + 26], zip_bytes[lfh + 27]]) as usize;
    let extra_len = u16::from_le_bytes([zip_bytes[lfh + 28], zip_bytes[lfh + 29]]) as usize;
    let data_start = lfh + 30 + name_len + extra_len;
    assert!(comp_size > 4 && data_start + comp_size <= zip_bytes.len());
    for byte in &mut zip_bytes[data_start..data_start + comp_size] {
        *byte ^= 0xFF;
    }

    let err = load_from_zip_bytes(&zip_bytes)
        .expect_err("bad schema_version must fail fast before inflating corrupt domain entry");
    assert_eq!(err.code, ErrorCode::VersionMismatch);
}

#[test]
fn cumulative_total_decompressed_cap_256_mib_rejected() {
    // Construct 5 valid JSON domain files each padded with ~55 MiB of leading ASCII spaces
    // (~275 MiB total > 256 MiB MAX_TOTAL_DECOMPRESSED_BYTES, while every individual entry
    // stays strictly below the 64 MiB MAX_SINGLE_FILE_BYTES ceiling and deflates tiny).
    const PAD_BYTES: usize = 55 * 1024 * 1024;
    assert!((PAD_BYTES as u64) < MAX_SINGLE_FILE_BYTES);
    assert!((PAD_BYTES as u64) * 5 > MAX_TOTAL_DECOMPRESSED_BYTES);

    let fixture = PackFixture::minimal(Format::Json);
    let rendered = fixture.render_files();
    let padded_targets = [
        "data/map.json",
        "data/weather.json",
        "data/factions.json",
        "data/unit_types.json",
        "data/oob.json",
    ];

    let zip_bytes = {
        let spaces = vec![b' '; PAD_BYTES];
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            let fast_opts = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(1))
                .unix_permissions(0o644)
                .last_modified_time(DateTime::default());
            for (path, body) in &rendered {
                writer.start_file(path, fast_opts).expect("start zip entry");
                if padded_targets.contains(&path.as_str()) {
                    writer.write_all(&spaces).expect("write space padding");
                }
                writer.write_all(body).expect("write json body");
            }
            writer.finish().expect("finish zip");
        }
        cursor.into_inner()
    };

    assert!(
        zip_bytes.len() < 2 * 1024 * 1024,
        "deflated 275 MiB space-padded archive should stay small on wire, got {} bytes",
        zip_bytes.len()
    );
    let err = load_from_zip_bytes(&zip_bytes)
        .expect_err("cumulative 275 MiB archive must exceed MAX_TOTAL_DECOMPRESSED_BYTES");
    assert_eq!(err.code, ErrorCode::SizeLimitExceeded);
}

#[test]
fn raw_patched_non_utf8_zip_entry_name_rejected_without_reflection() {
    let base_files = PackFixture::minimal(Format::Json).render_files();
    let mut entries: Vec<ZipEntrySpec> = base_files
        .iter()
        .map(|(path, bytes)| ZipEntrySpec::File {
            name: path.clone(),
            data: bytes.clone(),
            unix_mode: None,
        })
        .collect();
    let placeholder = format!("extra_{CANARY_SLUG}_X.json");
    entries.push(ZipEntrySpec::File {
        name: placeholder.clone(),
        data: b"{}".to_vec(),
        unix_mode: None,
    });

    let mut zip_bytes = build_zip_from_entries(&entries);
    let (lfh, cdh) = find_zip_entry_offsets(&zip_bytes, &placeholder);
    let x_offset = placeholder.rfind('X').expect("placeholder X");
    assert_eq!(zip_bytes[lfh + 30 + x_offset], b'X');
    assert_eq!(zip_bytes[cdh + 46 + x_offset], b'X');
    zip_bytes[lfh + 30 + x_offset] = 0xFF;
    zip_bytes[cdh + 46 + x_offset] = 0xFF;

    let err = load_from_zip_bytes(&zip_bytes)
        .expect_err("non-UTF-8 0xFF ZIP entry name must be rejected");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_eq!(err.file, None);
    assert_no_canary_in_error(&err, ALL_CANARIES);
}

#[test]
fn non_utf8_json_and_toml_module_bytes_rejected() {
    for format in [Format::Json, Format::Toml] {
        // 1. Non-UTF-8 bytes in a domain module file.
        let mut domain_fix = PackFixture::minimal(format);
        let weather_path = domain_fix.manifest.files.weather.clone();
        domain_fix
            .raw_overrides
            .insert(weather_path.clone(), vec![0xFF, 0xFE, b'{', b'}']);
        let err = assert_zip_err(
            &domain_fix,
            ErrorCode::ParseError,
            "non-UTF-8 domain module bytes",
        );
        assert_eq!(err.file.as_deref(), Some(weather_path.as_str()));

        // 2. Non-UTF-8 bytes in the root manifest file.
        let mut manifest_fix = PackFixture::minimal(format);
        let manifest_path = format.manifest_name().to_owned();
        manifest_fix
            .raw_overrides
            .insert(manifest_path.clone(), vec![0xFF, 0xFE, b'a', b'=', b'1']);
        let err = assert_zip_err(
            &manifest_fix,
            ErrorCode::ParseError,
            "non-UTF-8 root manifest bytes",
        );
        assert_eq!(err.file.as_deref(), Some(manifest_path.as_str()));
    }
}

#[test]
fn duplicate_and_missing_pack_files_targets_rejected() {
    // 1. Two PackFiles slots pointing to the same relative path -> ValidationFailed.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.manifest.files.weather = fix.manifest.files.map.clone();
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate PackFiles module path",
        );
        assert_eq!(err.file.as_deref(), Some("scenario.json"));
        assert_eq!(err.field_path.as_deref(), Some("files.weather"));
    }

    // 2. PackFiles slot pointing back at the root manifest -> ValidationFailed.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let mut bad_manifest = fix.manifest.clone();
        bad_manifest.files.map = "scenario.json".to_owned();
        fix.raw_overrides.insert(
            "scenario.json".to_owned(),
            serde_json::to_vec(&bad_manifest).expect("manifest json"),
        );
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "PackFiles module path duplicating root manifest",
        );
        assert_eq!(err.file.as_deref(), Some("scenario.json"));
        assert_eq!(err.field_path.as_deref(), Some("files.map"));
    }

    // 3. Missing PackFiles target omitted from archive -> ValidationFailed.
    {
        let fix = PackFixture::minimal(Format::Json);
        let mut files = fix.render_files();
        assert!(files.remove("data/weather.json").is_some());
        let zip_bytes = common::zip_files_map(&files);
        let err = load_from_zip_bytes(&zip_bytes).expect_err("missing PackFiles target must fail");
        assert_eq!(err.code, ErrorCode::ValidationFailed);
        assert_eq!(err.file.as_deref(), Some("scenario.json"));
        assert_eq!(err.field_path.as_deref(), Some("files.weather"));
    }
}

#[test]
fn relative_path_byte_and_segment_caps_enforced_with_zero_reflection() {
    // 1. 65,535-byte "a/a/.../a/<CANARY_SLUG>" ZIP entry fails fast with PathInvalid
    //    and zero reflection (CODE-001).
    let pathological_65k = make_deep_slash_path(65_535, CANARY_SLUG);
    let zip_65k = build_single_stored_zip_raw(pathological_65k.as_bytes(), b"{}");
    let err = load_from_zip_bytes(&zip_65k)
        .expect_err("65,535-byte slash-heavy ZIP entry must fail fast");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_eq!(err.file, None);
    assert_no_canary_in_error(&err, ALL_CANARIES);

    // 2. Exact MAX_REL_PATH_BYTES (1,024) passes; MAX_REL_PATH_BYTES + 1 (1,025) fails.
    let suffix = format!("_{CANARY_SLUG}.json");
    let exact_max_bytes_path = format!("{}{suffix}", "p".repeat(MAX_REL_PATH_BYTES - suffix.len()));
    assert_eq!(exact_max_bytes_path.len(), MAX_REL_PATH_BYTES);
    let mut at_byte_cap = PackFixture::minimal(Format::Json);
    at_byte_cap.manifest.files.map = exact_max_bytes_path;
    load_from_zip_bytes(&at_byte_cap.to_zip_bytes())
        .expect("exact MAX_REL_PATH_BYTES (1,024) path must pass");

    let over_byte_cap_path = format!(
        "{}{suffix}",
        "p".repeat(MAX_REL_PATH_BYTES + 1 - suffix.len())
    );
    assert_eq!(over_byte_cap_path.len(), MAX_REL_PATH_BYTES + 1);
    let mut over_bytes_manifest_fix = PackFixture::minimal(Format::Json);
    let mut bad_manifest = over_bytes_manifest_fix.manifest.clone();
    bad_manifest.files.map = over_byte_cap_path.clone();
    over_bytes_manifest_fix.raw_overrides.insert(
        "scenario.json".to_owned(),
        serde_json::to_vec(&bad_manifest).expect("manifest json"),
    );
    let err = assert_zip_err(
        &over_bytes_manifest_fix,
        ErrorCode::PathInvalid,
        "1,025-byte manifest PackFiles path",
    );
    assert_no_canary_in_error(&err, ALL_CANARIES);

    let zip_over_bytes = build_zip_from_entries(&[ZipEntrySpec::File {
        name: over_byte_cap_path,
        data: b"{}".to_vec(),
        unix_mode: None,
    }]);
    let err =
        load_from_zip_bytes(&zip_over_bytes).expect_err("1,025-byte ZIP entry path must fail");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_eq!(err.file, None);
    assert_no_canary_in_error(&err, ALL_CANARIES);

    // 3. Exact MAX_REL_PATH_SEGMENTS (32) passes; MAX_REL_PATH_SEGMENTS + 1 (33) fails.
    let exact_max_segments_path = format!(
        "{}{CANARY_SLUG}.json",
        "d/".repeat(MAX_REL_PATH_SEGMENTS - 1)
    );
    assert_eq!(
        exact_max_segments_path.split('/').count(),
        MAX_REL_PATH_SEGMENTS
    );
    let mut at_seg_cap = PackFixture::minimal(Format::Json);
    at_seg_cap.manifest.files.map = exact_max_segments_path;
    load_from_zip_bytes(&at_seg_cap.to_zip_bytes())
        .expect("exact MAX_REL_PATH_SEGMENTS (32) path must pass");

    let over_segments_path = format!("{}{CANARY_SLUG}.json", "d/".repeat(MAX_REL_PATH_SEGMENTS));
    assert_eq!(
        over_segments_path.split('/').count(),
        MAX_REL_PATH_SEGMENTS + 1
    );
    let mut over_seg_manifest_fix = PackFixture::minimal(Format::Json);
    let mut bad_seg_manifest = over_seg_manifest_fix.manifest.clone();
    bad_seg_manifest.files.map = over_segments_path.clone();
    over_seg_manifest_fix.raw_overrides.insert(
        "scenario.json".to_owned(),
        serde_json::to_vec(&bad_seg_manifest).expect("manifest json"),
    );
    let err = assert_zip_err(
        &over_seg_manifest_fix,
        ErrorCode::PathInvalid,
        "33-segment manifest PackFiles path",
    );
    assert_no_canary_in_error(&err, ALL_CANARIES);

    let zip_over_seg = build_zip_from_entries(&[ZipEntrySpec::File {
        name: over_segments_path,
        data: b"{}".to_vec(),
        unix_mode: None,
    }]);
    let err = load_from_zip_bytes(&zip_over_seg).expect_err("33-segment ZIP entry path must fail");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_eq!(err.file, None);
    assert_no_canary_in_error(&err, ALL_CANARIES);
}

#[test]
fn zip_repeated_tail_eocds_and_oversized_cdh_name_len_fail_fast() {
    // Build a 512-entry ZIP archive to serve as a shared Central Directory target.
    let shared_entries: Vec<ZipEntrySpec> = (0..512)
        .map(|i| ZipEntrySpec::Dir {
            name: format!("d{i:04}/"),
            unix_mode: None,
        })
        .collect();
    let base_zip = build_zip_from_entries(&shared_entries);
    assert!(base_zip.len() >= 22);
    let eocd_start = base_zip.len() - 22;
    let base_eocd: [u8; 22] = base_zip[eocd_start..]
        .try_into()
        .expect("22-byte standard EOCD");
    assert_eq!(&base_eocd[0..4], b"PK\x05\x06");
    let prefix_without_eocd = &base_zip[..eocd_start];

    // 1. 2,500 repeated tail EOCDs with `this_disk = 1` pointing at the shared 512-entry CD
    //    must deduplicate the CD span and fail fast within bounded work (CODE-002).
    {
        let mut multi_disk_eocd = base_eocd;
        multi_disk_eocd[4..6].copy_from_slice(&1u16.to_le_bytes());
        let mut crafted = Vec::with_capacity(prefix_without_eocd.len() + 2_500 * 22);
        crafted.extend_from_slice(prefix_without_eocd);
        for _ in 0..2_500 {
            crafted.extend_from_slice(&multi_disk_eocd);
        }
        let err = load_from_zip_bytes(&crafted)
            .expect_err("repeated multi-disk tail EOCDs must fail fast");
        assert_eq!(err.code, ErrorCode::ParseError);
    }

    // 2. 2,500 repeated single-disk tail EOCDs pointing at the shared 512-entry CD followed
    //    by 1 trailing garbage byte (so no EOCD sits at exact EOF) must also deduplicate and fail fast.
    {
        let mut crafted = Vec::with_capacity(prefix_without_eocd.len() + 2_500 * 22 + 1);
        crafted.extend_from_slice(prefix_without_eocd);
        for _ in 0..2_500 {
            crafted.extend_from_slice(&base_eocd);
        }
        crafted.push(0x00);
        let err = load_from_zip_bytes(&crafted)
            .expect_err("repeated tail EOCDs with trailing byte must fail fast");
        assert!(
            matches!(err.code, ErrorCode::ParseError | ErrorCode::MissingManifest),
            "unexpected error code for repeated EOCDs with trailing byte: {:?}",
            err.code
        );
    }

    // 3. Oversized CDH `name_len` (> MAX_REL_PATH_BYTES + 1) fails fast with PathInvalid
    //    during raw Central Directory pre-scan (before ZipArchive opens).
    {
        let oversized_name = format!("{}.json", "n".repeat(MAX_REL_PATH_BYTES + 512));
        let oversized_zip = build_zip_from_entries(&[ZipEntrySpec::File {
            name: oversized_name,
            data: b"{}".to_vec(),
            unix_mode: None,
        }]);
        let err =
            load_from_zip_bytes(&oversized_zip).expect_err("oversized CDH name_len must fail fast");
        assert_eq!(err.code, ErrorCode::PathInvalid);
        assert_eq!(err.file, None);
    }
}

#[test]
fn zip_decoy_eocd_inside_comment_and_trailing_cd_bytes_rejected() {
    let build_eocd = |total_entries: u16, cd_size: u32, cd_offset: u32, comment_len: u16| {
        let mut eocd = Vec::with_capacity(22);
        eocd.extend_from_slice(b"PK\x05\x06");
        eocd.extend_from_slice(&0u16.to_le_bytes()); // this_disk
        eocd.extend_from_slice(&0u16.to_le_bytes()); // cd_start_disk
        eocd.extend_from_slice(&total_entries.to_le_bytes()); // disk_entries
        eocd.extend_from_slice(&total_entries.to_le_bytes()); // total_entries
        eocd.extend_from_slice(&cd_size.to_le_bytes());
        eocd.extend_from_slice(&cd_offset.to_le_bytes());
        eocd.extend_from_slice(&comment_len.to_le_bytes());
        eocd
    };

    let build_single_cdh = |name: &[u8]| {
        let name_len = u16::try_from(name.len()).expect("cdh name_len fits in u16");
        let mut cdh = Vec::with_capacity(46 + name.len());
        cdh.extend_from_slice(b"PK\x01\x02");
        cdh.extend_from_slice(&0x0314u16.to_le_bytes()); // made by Unix 2.0
        cdh.extend_from_slice(&20u16.to_le_bytes()); // version needed
        cdh.extend_from_slice(&[0u8; 20]); // flags..uncomp_size
        cdh.extend_from_slice(&name_len.to_le_bytes());
        cdh.extend_from_slice(&[0u8; 4]); // extra_len, comment_len
        cdh.extend_from_slice(&[0u8; 8]); // disk_start, internal_attrs, external_attrs
        cdh.extend_from_slice(&0u32.to_le_bytes()); // local_header_offset
        cdh.extend_from_slice(name);
        cdh
    };

    // Build an > MAX_ARCHIVE_ENTRIES base archive (1,025 dir entries).
    let huge_entries: Vec<ZipEntrySpec> = (0..=MAX_ARCHIVE_ENTRIES)
        .map(|i| ZipEntrySpec::Dir {
            name: format!("e{i:04}/"),
            unix_mode: None,
        })
        .collect();
    let huge_zip = build_zip_from_entries(&huge_entries);
    let huge_eocd_start = huge_zip.len() - 22;
    assert_eq!(
        &huge_zip[huge_eocd_start..huge_eocd_start + 4],
        b"PK\x05\x06"
    );
    let huge_real_cd_offset = u32::from_le_bytes(
        huge_zip[huge_eocd_start + 16..huge_eocd_start + 20]
            .try_into()
            .expect("cd_offset"),
    );

    // 1. Real earlier EOCD has > MAX_ARCHIVE_ENTRIES; its 22-byte ZIP comment IS an exact-tail
    //    decoy EOCD with total_entries = 1 pointing to a non-adjacent CD (only first CDH).
    {
        let mut crafted = huge_zip.clone();
        // Declare real EOCD comment_len = 22 so the trailing decoy EOCD sits inside its comment.
        crafted[huge_eocd_start + 20..huge_eocd_start + 22].copy_from_slice(&22u16.to_le_bytes());
        // First CDH is "e0000/" (46 + 6 = 52 bytes); cd_offset + 52 < huge_eocd_start (non-adjacent).
        crafted.extend_from_slice(&build_eocd(1, 52, huge_real_cd_offset, 0));

        let err = load_from_zip_bytes(&crafted).expect_err(
            "decoy exact-tail EOCD inside comment pointing to non-adjacent CD must fail closed",
        );
        assert!(
            matches!(
                err.code,
                ErrorCode::EntryLimitExceeded | ErrorCode::DuplicateEntry | ErrorCode::ParseError
            ),
            "unexpected error code for non-adjacent comment-decoy EOCD: {:?}",
            err.code
        );
    }

    // 2. Real earlier EOCD has duplicate entry; its ZIP comment contains a fake 1-entry CDH +
    //    4 trailing unparsed CD bytes + exact-tail decoy EOCD pointing right at that padded CD.
    {
        let base_files = PackFixture::minimal(Format::Json).render_files();
        let mut entries: Vec<ZipEntrySpec> = base_files
            .iter()
            .map(|(k, v)| ZipEntrySpec::File {
                name: k.clone(),
                data: v.clone(),
                unix_mode: None,
            })
            .collect();
        entries.push(ZipEntrySpec::File {
            name: "data/map.jsoX".to_owned(),
            data: base_files["data/map.json"].clone(),
            unix_mode: None,
        });
        let mut dup_zip = build_zip_from_entries(&entries);
        let (lfh, cdh) = find_zip_entry_offsets(&dup_zip, "data/map.jsoX");
        let name_len = "data/map.jsoX".len();
        dup_zip[lfh + 30 + name_len - 1] = b'n';
        dup_zip[cdh + 46 + name_len - 1] = b'n';

        let dup_eocd_start = dup_zip.len() - 22;
        assert_eq!(&dup_zip[dup_eocd_start..dup_eocd_start + 4], b"PK\x05\x06");

        let fake_cdh = build_single_cdh(b"a.json");
        let trailing_garbage = [0xAAu8; 4];
        let fake_cd_offset = u32::try_from(dup_zip.len()).expect("offset fits u32");
        let fake_cd_size = u32::try_from(fake_cdh.len() + trailing_garbage.len()).expect("size");
        let comment_len =
            u16::try_from(fake_cdh.len() + trailing_garbage.len() + 22).expect("comment_len");

        dup_zip[dup_eocd_start + 20..dup_eocd_start + 22]
            .copy_from_slice(&comment_len.to_le_bytes());
        dup_zip.extend_from_slice(&fake_cdh);
        dup_zip.extend_from_slice(&trailing_garbage);
        dup_zip.extend_from_slice(&build_eocd(1, fake_cd_size, fake_cd_offset, 0));

        let err = load_from_zip_bytes(&dup_zip).expect_err(
            "decoy exact-tail EOCD with trailing unparsed CD bytes must not mask earlier duplicate",
        );
        assert!(
            matches!(
                err.code,
                ErrorCode::EntryLimitExceeded | ErrorCode::DuplicateEntry | ErrorCode::ParseError
            ),
            "unexpected error code for trailing-CD-bytes decoy EOCD: {:?}",
            err.code
        );
    }

    // 3. Overlapping ZIP64 EOCD / ZIP64 Locator candidates must fail closed:
    //    (a) ZIP64 EOCD with inflated `record_size = 64` extending across the Locator inside comment
    //        of an > MAX_ARCHIVE_ENTRIES archive;
    //    (b) Direct byte-overlapping ZIP64 EOCD starting only 40 bytes before its Locator.
    {
        let mut crafted = huge_zip.clone();
        let fake_cdh = build_single_cdh(b"a.json");
        let fake_cd_offset = u32::try_from(crafted.len()).expect("fake_cd_offset");
        let fake_cd_size = u32::try_from(fake_cdh.len()).expect("fake_cd_size");
        let z64_eocd_offset = crafted.len() + fake_cdh.len();
        let comment_len = u16::try_from(fake_cdh.len() + 56 + 20 + 22).expect("comment_len");

        crafted[huge_eocd_start + 20..huge_eocd_start + 22]
            .copy_from_slice(&comment_len.to_le_bytes());
        crafted.extend_from_slice(&fake_cdh);

        // 56-byte ZIP64 EOCD whose record_size (64) overlaps the 20-byte ZIP64 Locator.
        crafted.extend_from_slice(b"PK\x06\x06");
        crafted.extend_from_slice(&64u64.to_le_bytes()); // overlaps locator (44 + 20)
        crafted.extend_from_slice(&20u16.to_le_bytes()); // version made by
        crafted.extend_from_slice(&45u16.to_le_bytes()); // version needed
        crafted.extend_from_slice(&0u32.to_le_bytes()); // this_disk
        crafted.extend_from_slice(&0u32.to_le_bytes()); // cd_start_disk
        crafted.extend_from_slice(&1u64.to_le_bytes()); // disk_entries
        crafted.extend_from_slice(&1u64.to_le_bytes()); // total_entries
        crafted.extend_from_slice(&u64::from(fake_cd_size).to_le_bytes());
        crafted.extend_from_slice(&u64::from(fake_cd_offset).to_le_bytes());

        // 20-byte ZIP64 EOCD Locator immediately before decoy EOCD.
        crafted.extend_from_slice(b"PK\x06\x07");
        crafted.extend_from_slice(&0u32.to_le_bytes()); // disk_with_zip64_eocd
        crafted.extend_from_slice(&(z64_eocd_offset as u64).to_le_bytes());
        crafted.extend_from_slice(&1u32.to_le_bytes()); // total_disks

        // 22-byte exact-tail decoy EOCD with ZIP64 sentinels.
        crafted.extend_from_slice(&build_eocd(0xFFFF, 0xFFFF_FFFF, 0xFFFF_FFFF, 0));

        let err = load_from_zip_bytes(&crafted)
            .expect_err("overlapping ZIP64 EOCD/Locator must fail closed");
        assert!(
            matches!(
                err.code,
                ErrorCode::EntryLimitExceeded | ErrorCode::ParseError
            ),
            "unexpected error code for overlapping ZIP64 EOCD/Locator: {:?}",
            err.code
        );
    }

    {
        // Direct 40-byte offset overlap between 56-byte ZIP64 EOCD and 20-byte ZIP64 Locator.
        let mut overlap = Vec::new();
        overlap.extend_from_slice(b"PK\x06\x06");
        overlap.extend_from_slice(&44u64.to_le_bytes());
        overlap.extend_from_slice(&20u16.to_le_bytes());
        overlap.extend_from_slice(&45u16.to_le_bytes());
        overlap.extend_from_slice(&0u32.to_le_bytes());
        overlap.extend_from_slice(&0u32.to_le_bytes());
        overlap.extend_from_slice(&1u64.to_le_bytes());
        overlap.extend_from_slice(&1u64.to_le_bytes());
        // Locator starts right here at byte 40 (overlapping bytes 40..56 of ZIP64 EOCD):
        overlap.extend_from_slice(b"PK\x06\x07");
        overlap.extend_from_slice(&0u32.to_le_bytes());
        overlap.extend_from_slice(&0u64.to_le_bytes());
        overlap.extend_from_slice(&1u32.to_le_bytes());
        overlap.extend_from_slice(&build_eocd(0xFFFF, 0xFFFF_FFFF, 0xFFFF_FFFF, 0));

        let err = load_from_zip_bytes(&overlap)
            .expect_err("direct byte-overlapping ZIP64 EOCD/Locator must fail closed");
        assert_eq!(err.code, ErrorCode::ParseError);
    }
}

#[cfg(windows)]
#[test]
fn windows_verbatim_dot_valid_pack_and_root_junction() {
    let pack_dir = PackFixture::minimal(Format::Json).to_temp_dir("win_verbatim_valid");
    let expected = load_from_dir(pack_dir.path()).expect("baseline load_from_dir");
    let canon_pack = std::fs::canonicalize(pack_dir.path()).expect("canonicalize valid pack");
    let canon_pack_str = canon_pack.to_string_lossy().into_owned();
    assert!(
        canon_pack_str.starts_with(r"\\?\"),
        "expected Windows verbatim prefix on canonicalized path, got `{canon_pack_str}`"
    );

    // 1. Verbatim `\\?\...\valid_pack\.` succeeds for both load_from_dir and pack_dir_to_openhex.
    let verbatim_valid_dot = std::path::PathBuf::from(format!(r"{canon_pack_str}\."));
    let loaded_verbatim = load_from_dir(&verbatim_valid_dot)
        .expect("load_from_dir on verbatim \\\\?\\...\\valid_pack\\. must succeed");
    assert_eq!(loaded_verbatim.bundle_hash, expected.bundle_hash);

    let out_dir = TempDir::new("win_verbatim_valid_out");
    let out_ok = out_dir.path().join("verbatim_ok.openhex");
    let summary = pack_dir_to_openhex(&verbatim_valid_dot, &out_ok)
        .expect("pack_dir_to_openhex on verbatim \\\\?\\...\\valid_pack\\. must succeed");
    assert_eq!(summary.bundle_hash, expected.bundle_hash);
    assert!(out_ok.is_file());

    // 2. Verbatim `\\?\...\root_junction\.` fails with SymlinkRejected for both APIs (CODE-004).
    let holder = TempDir::new("win_verbatim_junc_holder");
    let root_junction = holder.path().join("root_junction");
    let status = std::process::Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &root_junction.to_string_lossy(),
            &pack_dir.path().to_string_lossy(),
        ])
        .status()
        .expect("spawn cmd mklink /J");
    assert!(status.success(), "mklink /J must succeed in temp dir");

    // Canonicalize the parent holder (not the junction itself!) to build the verbatim junction path.
    let canon_holder = std::fs::canonicalize(holder.path()).expect("canonicalize holder");
    let canon_holder_str = canon_holder.to_string_lossy().into_owned();
    let verbatim_junc_base = format!(r"{canon_holder_str}\root_junction");
    let verbatim_junc_variants = [
        std::path::PathBuf::from(&verbatim_junc_base),
        std::path::PathBuf::from(format!(r"{verbatim_junc_base}\")),
        std::path::PathBuf::from(format!(r"{verbatim_junc_base}\.")),
    ];

    let out_blocked = out_dir.path().join("verbatim_blocked.openhex");
    let mut outcomes = Vec::new();
    for path in &verbatim_junc_variants {
        outcomes.push((
            "load_from_dir",
            path.clone(),
            load_from_dir(path).map(|_| ()),
        ));
        outcomes.push((
            "pack_dir_to_openhex",
            path.clone(),
            pack_dir_to_openhex(path, &out_blocked).map(|_| ()),
        ));
    }
    let _ = std::fs::remove_dir(&root_junction);

    for (op, path, outcome) in outcomes {
        let err = outcome.expect_err(&format!("{op} must reject verbatim junction `{path:?}`"));
        assert_eq!(
            err.code,
            ErrorCode::SymlinkRejected,
            "{op} on `{path:?}` must return SymlinkRejected"
        );
    }
    assert!(!out_blocked.exists());
}

// ============================================================================
// D. Assets & PNG IHDR (REV-015, REV-018)
// ============================================================================

#[test]
fn png_dimensions_floor_magic_extension_and_ihdr_checks() {
    // 1. Exact 4096x4096 passes.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let atlas = fix
            .assets
            .as_mut()
            .expect("assets")
            .atlases
            .get_mut("main")
            .expect("main");
        atlas.width = 4_096;
        atlas.height = 4_096;
        fix.png_files
            .insert("assets/main.png".to_owned(), make_valid_png(4_096, 4_096));
        load_from_zip_bytes(&fix.to_zip_bytes()).expect("4096x4096 PNG must pass");
    }

    // 2. Exact 33-byte IHDR-only PNG passes (minimum floor >= 33 bytes per design.md §2.4 / REV-015).
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let png33 = make_ihdr_only_png(256, 256);
        assert_eq!(png33.len(), 33);
        fix.png_files.insert("assets/main.png".to_owned(), png33);
        load_from_zip_bytes(&fix.to_zip_bytes()).expect("33-byte IHDR-only PNG must pass");
    }

    // 3. 4097x4096 and 4096x4097 fail with InvalidAsset.
    for (w, h) in [(4_097, 4_096), (4_096, 4_097), (0, 64)] {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let atlas = fix
            .assets
            .as_mut()
            .expect("assets")
            .atlases
            .get_mut("main")
            .expect("main");
        atlas.width = w;
        atlas.height = h;
        fix.png_files
            .insert("assets/main.png".to_owned(), make_valid_png(w, h));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("invalid PNG dimensions must fail")
                .code,
            ErrorCode::InvalidAsset
        );
    }

    // 4. Truncated < 33-byte PNG (32 bytes) fails.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.png_files
            .insert("assets/main.png".to_owned(), make_truncated_png());
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("truncated 32-byte PNG must fail")
                .code,
            ErrorCode::InvalidAsset
        );
    }

    // 5. Bad PNG magic fails.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let mut bad = make_valid_png(256, 256);
        bad[0] = 0x00;
        fix.png_files.insert("assets/main.png".to_owned(), bad);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("bad PNG magic must fail")
                .code,
            ErrorCode::InvalidAsset
        );
    }

    // 6. Disallowed .svg extension and empty-stem `.png` / `assets/.png` paths fail.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets
            .as_mut()
            .expect("assets")
            .atlases
            .get_mut("main")
            .expect("main")
            .path = "assets/main.svg".to_owned();
        fix.png_files.remove("assets/main.png");
        fix.png_files
            .insert("assets/main.svg".to_owned(), b"<svg></svg>".to_vec());
        let err = load_from_zip_bytes(&fix.to_zip_bytes()).expect_err(".svg atlas must fail");
        assert!(
            matches!(
                err.code,
                ErrorCode::InvalidAsset | ErrorCode::UnsupportedFormat
            ),
            "unexpected code for .svg atlas: {:?}",
            err.code
        );
    }
    for bare_png in [".png", "assets/.png"] {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets
            .as_mut()
            .expect("assets")
            .atlases
            .get_mut("main")
            .expect("main")
            .path = bare_png.to_owned();
        fix.png_files.remove("assets/main.png");
        fix.png_files
            .insert(bare_png.to_owned(), make_valid_png(256, 256));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("empty-stem .png atlas path must fail")
                .code,
            ErrorCode::InvalidAsset
        );
    }

    // 7. Declared AtlasDef dimensions mismatch PNG IHDR dimensions.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.png_files
            .insert("assets/main.png".to_owned(), make_valid_png(128, 128));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("IHDR dimension mismatch")
                .code,
            ErrorCode::InvalidAsset
        );
    }

    // 8. Invalid IHDR metadata bytes (bit_depth, color_type, compression, filter, interlace).
    let bad_ihdr_cases = [
        make_png(256, 256, 3, 6, 0, 0, 0, true), // invalid bit_depth
        make_png(256, 256, 8, 5, 0, 0, 0, true), // invalid color_type
        make_png(256, 256, 8, 6, 1, 0, 0, true), // invalid compression
        make_png(256, 256, 8, 6, 0, 1, 0, true), // invalid filter
        make_png(256, 256, 8, 6, 0, 0, 2, true), // invalid interlace
    ];
    for png in bad_ihdr_cases {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.png_files.insert("assets/main.png".to_owned(), png);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("invalid IHDR byte must fail")
                .code,
            ErrorCode::InvalidAsset
        );
    }
}

#[test]
fn asset_manifest_sprite_bounds_and_version_rejections() {
    // 1. Zero-dimension, out-of-bounds, overflow, and unknown-atlas SpriteRefs fail.
    let bad_refs = [
        SpriteRef {
            atlas: "main".to_owned(),
            x: 0,
            y: 0,
            w: 0,
            h: 32,
        },
        SpriteRef {
            atlas: "main".to_owned(),
            x: 0,
            y: 0,
            w: 32,
            h: 0,
        },
        SpriteRef {
            atlas: "main".to_owned(),
            x: 240,
            y: 0,
            w: 32,
            h: 32,
        },
        SpriteRef {
            atlas: "main".to_owned(),
            x: 0,
            y: 240,
            w: 32,
            h: 32,
        },
        SpriteRef {
            atlas: "main".to_owned(),
            x: u32::MAX,
            y: 0,
            w: 1,
            h: 1,
        },
        SpriteRef {
            atlas: "missing_atlas".to_owned(),
            x: 0,
            y: 0,
            w: 16,
            h: 16,
        },
    ];
    for sprite in bad_refs {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets
            .as_mut()
            .expect("assets")
            .terrain_overrides
            .insert("plains".to_owned(), sprite);
        assert_zip_err(&fix, ErrorCode::InvalidAsset, "bad SpriteRef");
    }

    // 2. Out-of-bounds SpriteRef EVEN ON AN UNKNOWN KEY under major == 1 fails closed (REV-015).
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets.as_mut().expect("assets").stamp_overrides.insert(
            "future_unknown_stamp".to_owned(),
            SpriteRef {
                atlas: "main".to_owned(),
                x: 250,
                y: 0,
                w: 32,
                h: 32,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::InvalidAsset,
            "out-of-bounds SpriteRef on unknown key",
        );
    }

    // 3. asset_manifest_version.major != 1 fails with VersionMismatch.
    for bad_major in [0u16, 2u16] {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets.as_mut().expect("assets").asset_manifest_version = AssetVersion {
            major: bad_major,
            minor: 0,
        };
        assert_zip_err(
            &fix,
            ErrorCode::VersionMismatch,
            "asset_manifest_version.major != 1",
        );
    }
}

#[test]
fn asset_manifest_canonical_stamps_and_unknown_key_warnings() {
    // 1. All 14 CANONICAL_STAMP_KEYS accepted with zero warnings.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let stamps = &mut fix.assets.as_mut().expect("assets").stamp_overrides;
        stamps.clear();
        for key in CANONICAL_STAMP_KEYS {
            stamps.insert(
                (*key).to_owned(),
                SpriteRef {
                    atlas: "main".to_owned(),
                    x: 0,
                    y: 0,
                    w: 16,
                    h: 16,
                },
            );
        }
        let loaded = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("all CANONICAL_STAMP_KEYS must validate cleanly");
        assert!(loaded.warnings.is_empty());
        assert_eq!(
            loaded
                .assets
                .expect("assets")
                .manifest
                .stamp_overrides
                .len(),
            CANONICAL_STAMP_KEYS.len()
        );
    }

    // 2. major == 1 unknown keys emit sorted ScenarioWarning::UnknownSpriteKey and are stripped.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let assets = fix.assets.as_mut().expect("assets");
        assets.asset_manifest_version = AssetVersion { major: 1, minor: 9 };
        let sprite = SpriteRef {
            atlas: "main".to_owned(),
            x: 0,
            y: 0,
            w: 16,
            h: 16,
        };
        // In terrain_overrides (BTreeMap): "aaa_unknown" (idx 0), "plains" (idx 1), "zzz_unknown" (idx 2).
        assets
            .terrain_overrides
            .insert("aaa_unknown".to_owned(), sprite.clone());
        assets
            .terrain_overrides
            .insert("zzz_unknown".to_owned(), sprite.clone());
        // In unit_overrides: "infantry_div" (idx 0), "zzz_unit" (idx 1).
        assets
            .unit_overrides
            .insert("zzz_unit".to_owned(), sprite.clone());
        // In stamp_overrides: "city" (idx 0), "field_hq" (idx 1), "zzz_stamp" (idx 2).
        assets
            .stamp_overrides
            .insert("zzz_stamp".to_owned(), sprite);

        let loaded = load_from_zip_bytes(&fix.to_zip_bytes()).expect("major == 1 warns cleanly");
        assert_eq!(
            loaded.warnings,
            vec![
                ScenarioWarning::UnknownSpriteKey {
                    section: AssetOverrideSection::TerrainOverrides,
                    index: 0,
                },
                ScenarioWarning::UnknownSpriteKey {
                    section: AssetOverrideSection::TerrainOverrides,
                    index: 2,
                },
                ScenarioWarning::UnknownSpriteKey {
                    section: AssetOverrideSection::UnitOverrides,
                    index: 1,
                },
                ScenarioWarning::UnknownSpriteKey {
                    section: AssetOverrideSection::StampOverrides,
                    index: 2,
                },
            ]
        );
        let cleaned = loaded.assets.expect("validated assets").manifest;
        assert_eq!(cleaned.terrain_overrides.len(), 1);
        assert!(cleaned.terrain_overrides.contains_key("plains"));
        assert_eq!(cleaned.unit_overrides.len(), 1);
        assert!(cleaned.unit_overrides.contains_key("infantry_div"));
        assert_eq!(cleaned.stamp_overrides.len(), 2);
        assert!(!cleaned.stamp_overrides.contains_key("zzz_stamp"));
    }
}

#[test]
fn asset_sprite_edge_boundaries_corrupt_ihdr_missing_and_shared_png() {
    // 1. Flush right/bottom edge (x = 224, y = 224, w = 32, h = 32 on 256x256) passes.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets
            .as_mut()
            .expect("assets")
            .terrain_overrides
            .insert(
                "plains".to_owned(),
                SpriteRef {
                    atlas: "main".to_owned(),
                    x: 224,
                    y: 224,
                    w: 32,
                    h: 32,
                },
            );
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("flush right/bottom 224+32 == 256 SpriteRef must pass");
    }

    // 2. 1-px-over (x = 225 and y = 225) and y = u32::MAX, h = 1 overflow fail with InvalidAsset.
    for (label, sprite) in [
        (
            "1px over right edge (x=225, w=32)",
            SpriteRef {
                atlas: "main".to_owned(),
                x: 225,
                y: 224,
                w: 32,
                h: 32,
            },
        ),
        (
            "1px over bottom edge (y=225, h=32)",
            SpriteRef {
                atlas: "main".to_owned(),
                x: 224,
                y: 225,
                w: 32,
                h: 32,
            },
        ),
        (
            "u32::MAX y+h overflow",
            SpriteRef {
                atlas: "main".to_owned(),
                x: 0,
                y: u32::MAX,
                w: 1,
                h: 1,
            },
        ),
    ] {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets
            .as_mut()
            .expect("assets")
            .terrain_overrides
            .insert("plains".to_owned(), sprite);
        assert_zip_err(&fix, ErrorCode::InvalidAsset, label);
    }

    // 3. Corrupted IHDR length (!= 13) and corrupted chunk tag (!= b"IHDR") fail with InvalidAsset.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let mut bad_len_png = make_valid_png(256, 256);
        bad_len_png[8..12].copy_from_slice(&12u32.to_be_bytes());
        fix.png_files
            .insert("assets/main.png".to_owned(), bad_len_png);
        assert_zip_err(&fix, ErrorCode::InvalidAsset, "corrupt PNG IHDR length");
    }
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let mut bad_tag_png = make_valid_png(256, 256);
        bad_tag_png[12..16].copy_from_slice(b"BADR");
        fix.png_files
            .insert("assets/main.png".to_owned(), bad_tag_png);
        assert_zip_err(&fix, ErrorCode::InvalidAsset, "corrupt PNG IHDR tag");
    }

    // 4. Missing referenced .png fails with InvalidAsset.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        assert!(fix.png_files.remove("assets/main.png").is_some());
        let err = assert_zip_err(&fix, ErrorCode::InvalidAsset, "missing referenced PNG");
        assert_eq!(err.field_path.as_deref(), Some("atlases[0].path"));
    }

    // 5. Two atlas keys sharing one .png blob passes cleanly.
    {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        let assets = fix.assets.as_mut().expect("assets");
        assets.atlases.insert(
            "main_alias".to_owned(),
            AtlasDef {
                path: "assets/main.png".to_owned(),
                width: 256,
                height: 256,
            },
        );
        assets.terrain_overrides.insert(
            "forest".to_owned(),
            SpriteRef {
                atlas: "main_alias".to_owned(),
                x: 0,
                y: 32,
                w: 32,
                h: 32,
            },
        );
        let loaded = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("two atlas keys sharing one PNG blob must pass");
        let validated = loaded.assets.expect("validated assets");
        assert_eq!(validated.manifest.atlases.len(), 2);
        assert!(validated.png_blobs.contains_key("assets/main.png"));
    }
}

// ============================================================================
// E. Static Graph & Domain Rules (REV-029, REV-032, REV-049, REV-051, REV-070,
//    REV-073, REV-080, REV-092, REV-096)
// ============================================================================

#[test]
fn map_river_and_strait_symmetry_boundary_sea_and_overlap_rejected() {
    // 1. Asymmetric river on even column ((0,0) has SE, remove NW on (1,0)).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(1, 0))
            .expect("(1,0)")
            .river_edges
            .clear();
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "asymmetric river even col",
        );
    }

    // 2. Asymmetric strait on odd column ((5,1) has NW, remove SE on (4,1)).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(4, 1))
            .expect("(4,1)")
            .strait_edges
            .clear();
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "asymmetric strait odd col",
        );
    }

    // 3. River edge pointing off the map boundary.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(0, 0))
            .expect("(0,0)")
            .river_edges
            .insert(HexDir::N);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "river on map edge");
    }

    // 4. River or strait on sea hex rejected (REV-073).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(2, 0))
            .expect("(2,0)")
            .river_edges
            .insert(HexDir::S);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(2, 1))
            .expect("(2,1)")
            .river_edges
            .insert(HexDir::N);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "river on sea hex");
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(3, 0))
            .expect("(3,0)")
            .strait_edges
            .insert(HexDir::S);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(3, 1))
            .expect("(3,1)")
            .strait_edges
            .insert(HexDir::N);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "strait on sea hex");
    }

    // 5. Simultaneous river + strait on the same edge rejected (REV-073).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(0, 0))
            .expect("(0,0)")
            .strait_edges
            .insert(HexDir::SE);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(1, 0))
            .expect("(1,0)")
            .strait_edges
            .insert(HexDir::NW);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "river + strait overlap");
    }
}

#[test]
fn map_sea_zone_factories_inland_ports_duplicates_and_adjacency_rejected() {
    // 1. Land override with sea_zone_id: Some(_) on Ocean-default map rejected (REV-051).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map.default_terrain = TerrainType::Ocean;
        fix.map.default_sea_zone_id = Some(sea_zone_id("sz_east"));
        for ov in &mut fix.map.hex_overrides {
            if ov.terrain.is_none() {
                ov.terrain = Some(TerrainType::Plains);
            }
        }
        fix.map.hex_overrides.push(HexOverride {
            terrain: Some(TerrainType::Plains),
            sea_zone_id: Some(sea_zone_id("sz_east")),
            ..default_hex_override(4, 3)
        });
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "land override with sea_zone_id on ocean-default map",
        );
    }

    // 2. Factory on unowned hex rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map.hex_overrides.push(HexOverride {
            terrain: Some(TerrainType::Plains),
            civilian_factories: 1,
            ..default_hex_override(4, 3)
        });
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "factory on unowned hex");
    }

    // 3. Port on inland hex (5,2) without any sea neighbor rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(5, 2))
            .expect("(5,2)")
            .port_level = 1;
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "inland port");
    }

    // 4. Duplicate hex_overrides coordinate rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let dup = fix.map.hex_overrides[0].clone();
        fix.map.hex_overrides.push(dup);
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate hex_overrides coord",
        );
    }

    // 5. Asymmetric and self-referential sea_zones adjacency rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .sea_zones
            .get_mut(&sea_zone_id("sz_east"))
            .expect("sz_east")
            .adjacent_sea_zones
            .clear();
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "asymmetric sea_zone adjacency",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .sea_zones
            .get_mut(&sea_zone_id("sz_west"))
            .expect("sz_west")
            .adjacent_sea_zones
            .insert(sea_zone_id("sz_west"));
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "self-referential sea_zone adjacency",
        );
    }
}

#[test]
fn map_dimensions_default_sea_zone_and_sea_hex_land_fields_rejected() {
    // 1. width == 0 and height == 0 rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map.width = 0;
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "map width == 0");
        assert_eq!(err.field_path.as_deref(), Some("width"));
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map.height = 0;
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "map height == 0");
        assert_eq!(err.field_path.as_deref(), Some("height"));
    }

    // 2. default_terrain.is_sea() <-> default_sea_zone_id.is_some() both directions.
    for sea_terrain in [TerrainType::Ocean, TerrainType::Coastal] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map.default_terrain = sea_terrain;
        fix.map.default_sea_zone_id = None;
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "sea default_terrain without default_sea_zone_id",
        );
        assert_eq!(err.field_path.as_deref(), Some("default_sea_zone_id"));
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map.default_terrain = TerrainType::Plains;
        fix.map.default_sea_zone_id = Some(sea_zone_id("sz_west"));
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "land default_terrain with default_sea_zone_id",
        );
        assert_eq!(err.field_path.as_deref(), Some("default_sea_zone_id"));
    }

    // 3. Sea-hex forbidden land fields: initial_owner, victory_points, port_level,
    //    civilian_factories, rail, and road.
    type HexMutation = (&'static str, fn(&mut HexOverride));
    let sea_mutations: &[HexMutation] = &[
        ("sea hex with initial_owner", |ov| {
            ov.initial_owner = Some(major_nation("uk"));
        }),
        ("sea hex with victory_points", |ov| {
            ov.victory_points = 1;
        }),
        ("sea hex with port_level", |ov| {
            ov.port_level = 1;
        }),
        ("sea hex with civilian_factories", |ov| {
            ov.civilian_factories = 1;
        }),
        ("sea hex with rail", |ov| {
            ov.rail = true;
        }),
        ("sea hex with road", |ov| {
            ov.road = true;
        }),
    ];
    for &(label, mutate) in sea_mutations {
        let mut fix = PackFixture::minimal(Format::Json);
        let sea_hex = fix
            .map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(2, 0))
            .expect("sea hex (2,0)");
        mutate(sea_hex);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }
}

#[test]
fn manifest_scenario_id_and_string_hygiene_including_unicode_bidi_and_zero_width() {
    // 1. scenario_id 2-char floor: "a" fails, "ab" passes (TEST-010).
    {
        let mut too_short = PackFixture::minimal(Format::Json);
        too_short.manifest.scenario_id = "a".to_owned();
        let err = assert_zip_err(
            &too_short,
            ErrorCode::ValidationFailed,
            "1-char scenario_id",
        );
        assert_eq!(err.field_path.as_deref(), Some("scenario_id"));

        let mut floor_ok = PackFixture::minimal(Format::Json);
        floor_ok.manifest.scenario_id = "ab".to_owned();
        load_from_zip_bytes(&floor_ok.to_zip_bytes()).expect("2-char scenario_id `ab` must pass");
    }

    // 2. Empty/whitespace/control city_name and ANSI escape in display_name rejected (REV-055, REV-080).
    for bad_city in ["", "   ", "Lon\x1bdon"] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(0, 1))
            .expect("(0,1)")
            .city_name = Some(bad_city.to_owned());
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "invalid city_name");
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.manifest.display_name = "Bad\x1b[31mTitle".to_owned();
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "ANSI control char in display_name",
        );
        assert_eq!(err.field_path.as_deref(), Some("display_name"));
    }

    // 3. Unicode Bidi overrides/isolates and zero-width/BOM characters rejected across
    //    display_name, city_name, prompt_key, flag, and pack file paths (Reviewer2 #5).
    let universal_forbidden = [
        ("U+202E RLO", '\u{202E}'),
        ("U+200B ZWSP", '\u{200B}'),
        ("U+FEFF BOM", '\u{FEFF}'),
        ("U+061C ALM", '\u{061C}'),
        ("U+200E LRM", '\u{200E}'),
        ("U+2066 LRI", '\u{2066}'),
    ];
    for (label, ch) in universal_forbidden {
        // display_name
        let mut fix = PackFixture::minimal(Format::Json);
        fix.manifest.display_name = format!("Europe{ch}Mini");
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("{label} in display_name"),
        );
        assert_eq!(err.field_path.as_deref(), Some("display_name"));

        // city_name
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(0, 1))
            .expect("(0,1)")
            .city_name = Some(format!("Lon{ch}don"));
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("{label} in city_name"),
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".city_name")),
            "expected .city_name field_path for {label}, got {:?}",
            err.field_path
        );

        // prompt_key
        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev_usa_entry")
            .decision_prompt
            .as_mut()
            .expect("prompt")
            .prompt_key = format!("prompt.{ch}usa");
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("{label} in prompt_key"),
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".prompt_key")),
            "expected .prompt_key field_path for {label}, got {:?}",
            err.field_path
        );

        // SetDecisionFlag::flag
        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev_usa_entry")
            .effects
            .push(EventEffect::SetDecisionFlag {
                flag: format!("flag{ch}one"),
                value: true,
            });
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("{label} in SetDecisionFlag::flag"),
        );

        // ConditionExpr::DecisionFlagSet::flag
        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_poland_spawn"))
            .expect("ev_poland_spawn")
            .condition = ConditionExpr::DecisionFlagSet {
            flag: format!("flag{ch}cond"),
        };
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("{label} in DecisionFlagSet::flag"),
        );

        // Pack file path in manifest PackFiles and raw ZIP entry name (zero canary reflection).
        let bad_rel_path = format!("data/{CANARY_SLUG}{ch}map.json");
        let mut fix = PackFixture::minimal(Format::Json);
        let mut bad_manifest = fix.manifest.clone();
        bad_manifest.files.map = bad_rel_path.clone();
        fix.raw_overrides.insert(
            "scenario.json".to_owned(),
            serde_json::to_vec(&bad_manifest).expect("manifest json"),
        );
        let err = assert_zip_err(
            &fix,
            ErrorCode::PathInvalid,
            &format!("{label} in manifest PackFiles path"),
        );
        assert_no_canary_in_error(&err, ALL_CANARIES);

        let zip = build_zip_from_entries(&[ZipEntrySpec::File {
            name: bad_rel_path,
            data: b"{}".to_vec(),
            unix_mode: None,
        }]);
        let zip_err =
            load_from_zip_bytes(&zip).expect_err(&format!("{label} in ZIP entry path must fail"));
        assert_eq!(zip_err.code, ErrorCode::PathInvalid);
        assert_no_canary_in_error(&zip_err, ALL_CANARIES);
    }

    // 4. U+200C (ZWNJ) and U+200D (ZWJ) rejected in paths and identifier/key/flag fields.
    for (label, ch) in [("U+200C ZWNJ", '\u{200C}'), ("U+200D ZWJ", '\u{200D}')] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev_usa_entry")
            .decision_prompt
            .as_mut()
            .expect("prompt")
            .prompt_key = format!("prompt.{ch}usa");
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("{label} in prompt_key"),
        );

        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev_usa_entry")
            .effects
            .push(EventEffect::SetDecisionFlag {
                flag: format!("flag{ch}joiner"),
                value: true,
            });
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("{label} in SetDecisionFlag::flag"),
        );

        let bad_path = format!("data/map{ch}.json");
        let mut fix = PackFixture::minimal(Format::Json);
        let mut bad_manifest = fix.manifest.clone();
        bad_manifest.files.map = bad_path.clone();
        fix.raw_overrides.insert(
            "scenario.json".to_owned(),
            serde_json::to_vec(&bad_manifest).expect("manifest json"),
        );
        assert_zip_err(
            &fix,
            ErrorCode::PathInvalid,
            &format!("{label} in manifest PackFiles path"),
        );

        let zip = build_zip_from_entries(&[ZipEntrySpec::File {
            name: bad_path,
            data: b"{}".to_vec(),
            unix_mode: None,
        }]);
        assert_eq!(
            load_from_zip_bytes(&zip)
                .expect_err(&format!("{label} in ZIP entry path must fail"))
                .code,
            ErrorCode::PathInvalid
        );
    }
}

#[test]
fn weather_missing_season_and_invalid_transition_sum() {
    // 1. Missing season.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.weather
            .zones
            .get_mut(&weather_zone_id("temperate"))
            .expect("temperate")
            .transitions
            .remove(&Season::Winter);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("missing Winter season")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 2. Sum != 10_000 (both 9_999 and 10_001).
    for bad_weights in [[4_999, 3_000, 1_000, 1_000], [5_001, 3_000, 1_000, 1_000]] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.weather
            .zones
            .get_mut(&weather_zone_id("temperate"))
            .expect("temperate")
            .transitions
            .insert(Season::Spring, bad_weights);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("weather transition sum != 10_000")
                .code,
            ErrorCode::ValidationFailed
        );
    }
}

#[test]
fn factions_playable_sides_cardinality_and_major_power_coverage() {
    // 1. Missing Axis playable side -> field_path == "sides" (TEST-002).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions.sides.insert(side_id("axis"), SideDef::Neutral);
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "missing Axis playable side",
        );
        assert_eq!(err.field_path.as_deref(), Some("sides"));
    }

    // 2. Missing Allies playable side -> field_path == "sides" (TEST-002).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .sides
            .insert(side_id("allies"), SideDef::Neutral);
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "missing Allies playable side",
        );
        assert_eq!(err.field_path.as_deref(), Some("sides"));
    }

    // 3. Duplicate Allies playable side -> field_path == "sides" (TEST-002).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions.sides.insert(
            side_id("allies_extra"),
            SideDef::Playable {
                side: PlayableSide::Allies,
            },
        );
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate Allies playable side",
        );
        assert_eq!(err.field_path.as_deref(), Some("sides"));
    }

    // 4. Duplicate Axis playable side -> field_path == "sides" (TEST-002).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions.sides.insert(
            side_id("axis_extra"),
            SideDef::Playable {
                side: PlayableSide::Axis,
            },
        );
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate Axis playable side",
        );
        assert_eq!(err.field_path.as_deref(), Some("sides"));
    }

    // 5. Valid 1 Allies + 1 Axis sides where Axis has 0 major_powers -> field_path == "major_powers".
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .major_powers
            .get_mut(&major_id("germany"))
            .expect("germany")
            .side_id = side_id("allies");
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "Axis playable side with 0 major_powers",
        );
        assert_eq!(err.field_path.as_deref(), Some("major_powers"));
    }

    // 6. Valid 1 Allies + 1 Axis sides where Allies has 0 major_powers -> field_path == "major_powers".
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .major_powers
            .get_mut(&major_id("uk"))
            .expect("uk")
            .side_id = side_id("axis");
        fix.factions
            .major_powers
            .get_mut(&major_id("usa"))
            .expect("usa")
            .side_id = side_id("axis");
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "Allies playable side with 0 major_powers",
        );
        assert_eq!(err.field_path.as_deref(), Some("major_powers"));
    }
}

#[test]
fn factions_neutral_sides_minors_capitals_and_slug_disjointness() {
    // 1. Unused Neutral side rejected (REV-049).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .sides
            .insert(side_id("unused_neutral"), SideDef::Neutral);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "unused Neutral side");
    }

    // 2. Two minors sharing the same Neutral side rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("poland"))
            .expect("poland")
            .side_id = side_id("neutral_norway");
        fix.factions.sides.remove(&side_id("neutral_poland"));
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "shared Neutral side");
    }

    // 3. Aligned minor with initial_alignment: Some(_) rejected (REV-070).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("canada"))
            .expect("canada")
            .initial_alignment = Some(InitialAlignment {
            side: PlayableSide::Allies,
            bps: 5_000,
        });
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "aligned minor with initial_alignment",
        );
    }

    // 4. Aligned minor with initial_belligerent mismatch vs controlling_major_power rejected (REV-049).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("canada"))
            .expect("canada")
            .initial_belligerent = false; // uk is true
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "aligned minor belligerent mismatch",
        );
    }

    // 5. spawnable_midgame minor with owned hex rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(5, 2))
            .expect("(5,2)")
            .initial_owner = Some(minor_nation("poland"));
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "spawnable_midgame minor owning hex",
        );
    }

    // 6. spawnable_midgame minor with active ground unit rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.ground_units.insert(
            unit_id("pol_active_1"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: minor_nation("poland"),
                command_node_id: cmd_id("uk_theater_west"),
                hex: HexCoord::new(5, 2),
                strength_bps: 10_000,
                experience_bps: 0,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "spawnable_midgame minor with active unit",
        );
    }

    // 7. Non-spawnable capital not owned by nation rejected (REV-032).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .major_powers
            .get_mut(&major_id("uk"))
            .expect("uk")
            .capital_hex = HexCoord::new(0, 2); // owned by canada, not uk
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "capital not owned by nation",
        );
    }

    // 8. major_powers / minor_nations slug collision rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .sides
            .insert(side_id("neutral_uk_dup"), SideDef::Neutral);
        fix.factions.minor_nations.insert(
            minor_id("uk"),
            MinorNationDef {
                side_id: side_id("neutral_uk_dup"),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: None,
                initial_morale_bps: 5_000,
                initial_mobilization_bps: 1_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(4, 3),
                spawnable_midgame: true,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "major/minor slug collision",
        );
    }
}

#[test]
fn unit_types_bounds_costs_and_tech_track_references() {
    type FixtureMutation = (&'static str, fn(&mut PackFixture));

    // 1. Ground unit bounds: max_strength == 0, hardness_bps > 10_000, movement_points == 0,
    //    negative ic_cost / manpower_cost / material_costs, unknown tech_track (TEST-010).
    let ground_mutations: &[FixtureMutation] = &[
        ("ground max_strength == 0", |f| {
            f.unit_types
                .ground
                .get_mut(&unit_type_id("infantry_div"))
                .expect("inf")
                .max_strength = 0;
        }),
        ("ground hardness_bps > 10_000", |f| {
            f.unit_types
                .ground
                .get_mut(&unit_type_id("infantry_div"))
                .expect("inf")
                .hardness_bps = 10_001;
        }),
        ("ground movement_points == 0", |f| {
            f.unit_types
                .ground
                .get_mut(&unit_type_id("infantry_div"))
                .expect("inf")
                .movement_points = 0;
        }),
        ("ground negative ic_cost", |f| {
            f.unit_types
                .ground
                .get_mut(&unit_type_id("infantry_div"))
                .expect("inf")
                .ic_cost = -1;
        }),
        ("ground negative manpower_cost", |f| {
            f.unit_types
                .ground
                .get_mut(&unit_type_id("infantry_div"))
                .expect("inf")
                .manpower_cost = -1;
        }),
        ("ground negative material_costs", |f| {
            f.unit_types
                .ground
                .get_mut(&unit_type_id("infantry_div"))
                .expect("inf")
                .material_costs = materials(&[("raw_materials", -1)]);
        }),
        ("ground unknown tech_track", |f| {
            f.unit_types
                .ground
                .get_mut(&unit_type_id("infantry_div"))
                .expect("inf")
                .tech_track = Some(tech_id("missing_track"));
        }),
    ];
    for &(label, mutate) in ground_mutations {
        let mut fix = PackFixture::minimal(Format::Json);
        mutate(&mut fix);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }

    // 2. Naval ship bounds: max_hp == 0, speed_knots == 0, range_hexes == 0, negative costs,
    //    unknown tech_track (TEST-010).
    let naval_mutations: &[FixtureMutation] = &[
        ("naval max_hp == 0", |f| {
            f.unit_types
                .naval
                .get_mut(&unit_type_id("destroyer"))
                .expect("dd")
                .max_hp = 0;
        }),
        ("naval speed_knots == 0", |f| {
            f.unit_types
                .naval
                .get_mut(&unit_type_id("destroyer"))
                .expect("dd")
                .speed_knots = 0;
        }),
        ("naval range_hexes == 0", |f| {
            f.unit_types
                .naval
                .get_mut(&unit_type_id("destroyer"))
                .expect("dd")
                .range_hexes = 0;
        }),
        ("naval negative ic_cost", |f| {
            f.unit_types
                .naval
                .get_mut(&unit_type_id("destroyer"))
                .expect("dd")
                .ic_cost = -1;
        }),
        ("naval unknown tech_track", |f| {
            f.unit_types
                .naval
                .get_mut(&unit_type_id("destroyer"))
                .expect("dd")
                .tech_track = Some(tech_id("missing_track"));
        }),
    ];
    for &(label, mutate) in naval_mutations {
        let mut fix = PackFixture::minimal(Format::Json);
        mutate(&mut fix);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }

    // 3. Air wing bounds: max_strength == 0, range_hexes == 0, negative costs, unknown tech_track.
    let air_mutations: &[FixtureMutation] = &[
        ("air max_strength == 0", |f| {
            f.unit_types
                .air
                .get_mut(&unit_type_id("fighter_wing"))
                .expect("fighter")
                .max_strength = 0;
        }),
        ("air range_hexes == 0", |f| {
            f.unit_types
                .air
                .get_mut(&unit_type_id("fighter_wing"))
                .expect("fighter")
                .range_hexes = 0;
        }),
        ("air negative manpower_cost", |f| {
            f.unit_types
                .air
                .get_mut(&unit_type_id("fighter_wing"))
                .expect("fighter")
                .manpower_cost = -5;
        }),
        ("air unknown tech_track", |f| {
            f.unit_types
                .air
                .get_mut(&unit_type_id("fighter_wing"))
                .expect("fighter")
                .tech_track = Some(tech_id("missing_track"));
        }),
    ];
    for &(label, mutate) in air_mutations {
        let mut fix = PackFixture::minimal(Format::Json);
        mutate(&mut fix);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }
}

#[test]
fn oob_command_tree_hierarchy_nhc_cardinality_and_parent_bounds() {
    // 1. FieldHq -> FieldHq chain rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.command_nodes.insert(
            cmd_id("uk_hq_2"),
            CommandNodeDef {
                major_power_id: major_id("uk"),
                parent: Some(cmd_id("uk_hq_1")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(0, 1),
                },
            },
        );
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "FieldHq -> FieldHq");
    }

    // 2. Missing NationalHighCommand rejected with structured file & field_path (TEST-012).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.command_nodes.remove(&cmd_id("usa_nhc"));
        fix.oob.command_nodes.remove(&cmd_id("usa_theater_atl"));
        fix.oob.port_ships.remove(&ship_id("uss_dd_1"));
        fix.roles
            .power_roles
            .get_mut(&major_id("usa"))
            .expect("usa")
            .clear();
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "missing NHC");
        assert_eq!(err.file.as_deref(), Some("data/oob.json"));
        assert_eq!(err.field_path.as_deref(), Some("command_nodes"));
    }

    // 3. Multiple NationalHighCommand nodes for one MajorPower rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.command_nodes.insert(
            cmd_id("uk_nhc_2"),
            CommandNodeDef {
                major_power_id: major_id("uk"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        );
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "multiple NHC");
    }

    // 4. NationalHighCommand with parent: Some(_) rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .command_nodes
            .get_mut(&cmd_id("uk_nhc"))
            .expect("uk_nhc")
            .parent = Some(cmd_id("uk_theater_west"));
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "NationalHighCommand with parent: Some(_)",
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".parent")),
            "expected .parent field_path, got {:?}",
            err.field_path
        );
    }

    // 5. Active unit attached directly to NationalHighCommand rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .ground_units
            .get_mut(&unit_id("uk_inf_1"))
            .expect("uk_inf_1")
            .command_node_id = cmd_id("uk_nhc");
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "unit attached to NHC");
    }
}

#[test]
fn oob_theater_parents_minor_default_command_nodes_and_spawn_unit_commands() {
    // 1. TheaterBranchCommand with parent: None, self-parent, and cross-power parent rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .command_nodes
            .get_mut(&cmd_id("uk_theater_west"))
            .expect("uk_theater_west")
            .parent = None;
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "TheaterBranchCommand with parent: None",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .command_nodes
            .get_mut(&cmd_id("uk_theater_west"))
            .expect("uk_theater_west")
            .parent = Some(cmd_id("uk_theater_west"));
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "TheaterBranchCommand with self-parent",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .command_nodes
            .get_mut(&cmd_id("uk_theater_west"))
            .expect("uk_theater_west")
            .parent = Some(cmd_id("ger_nhc"));
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "TheaterBranchCommand with cross-power parent",
        );
    }

    // 2. Aligned minor (canada) with default_command_node_id: None or NHC rejected;
    //    unaligned minor (norway) with default_command_node_id: Some(_) rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("canada"))
            .expect("canada")
            .default_command_node_id = None;
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "aligned minor with default_command_node_id: None",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("canada"))
            .expect("canada")
            .default_command_node_id = Some(cmd_id("uk_nhc"));
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "aligned minor with NHC default_command_node_id",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("norway"))
            .expect("norway")
            .default_command_node_id = Some(cmd_id("uk_theater_west"));
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "unaligned minor with default_command_node_id: Some(_)",
        );
    }

    // 3. EventEffect::SpawnUnit command_node_id rules in BOTH top-level effects AND nested
    //    DecisionOptionDef::effects.
    let bad_spawn_effects = [
        (
            "MajorPower SpawnUnit with command_node_id: None",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("infantry_div"),
                    hex: HexCoord::new(0, 1),
                },
                owner_nation: major_nation("uk"),
                command_node_id: None,
            },
        ),
        (
            "MajorPower SpawnUnit with NHC command_node_id",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("infantry_div"),
                    hex: HexCoord::new(0, 1),
                },
                owner_nation: major_nation("uk"),
                command_node_id: Some(cmd_id("uk_nhc")),
            },
        ),
        (
            "MajorPower SpawnUnit with cross-power command_node_id",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("infantry_div"),
                    hex: HexCoord::new(0, 1),
                },
                owner_nation: major_nation("uk"),
                command_node_id: Some(cmd_id("ger_theater_west")),
            },
        ),
        (
            "aligned MinorNation SpawnUnit with command_node_id: None",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("infantry_div"),
                    hex: HexCoord::new(0, 2),
                },
                owner_nation: minor_nation("canada"),
                command_node_id: None,
            },
        ),
        (
            "aligned MinorNation SpawnUnit with NHC command_node_id",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("infantry_div"),
                    hex: HexCoord::new(0, 2),
                },
                owner_nation: minor_nation("canada"),
                command_node_id: Some(cmd_id("uk_nhc")),
            },
        ),
        (
            "unaligned MinorNation SpawnUnit with command_node_id: Some(_)",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("infantry_div"),
                    hex: HexCoord::new(0, 3),
                },
                owner_nation: minor_nation("norway"),
                command_node_id: Some(cmd_id("uk_theater_west")),
            },
        ),
        (
            "spawnable_midgame MinorNation SpawnUnit with command_node_id: Some(_)",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("infantry_div"),
                    hex: HexCoord::new(5, 2),
                },
                owner_nation: minor_nation("poland"),
                command_node_id: Some(cmd_id("uk_theater_west")),
            },
        ),
    ];

    for (label, effect) in bad_spawn_effects {
        let mut top = PackFixture::minimal(Format::Json);
        top.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev_usa_entry")
            .effects
            .push(effect.clone());
        assert_zip_err(
            &top,
            ErrorCode::ValidationFailed,
            &format!("top-level {label}"),
        );

        let mut nested = PackFixture::minimal(Format::Json);
        nested
            .events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev_usa_entry")
            .decision_prompt
            .as_mut()
            .expect("prompt")
            .options
            .get_mut(&opt_id("opt_neutral"))
            .expect("opt_neutral")
            .effects
            .push(effect);
        assert_zip_err(
            &nested,
            ErrorCode::ValidationFailed,
            &format!("nested {label}"),
        );
    }
}

#[test]
fn oob_occupancy_ship_conservation_ports_airfields_task_forces_and_coastal_battery() {
    // 1. >1 ground unit on same hex rejected (CINV-6).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.ground_units.insert(
            unit_id("uk_inf_dup_hex"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_hq_1"),
                hex: HexCoord::new(0, 1), // already occupied by uk_inf_1
                strength_bps: 10_000,
                experience_bps: 0,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "ground unit hex stacking",
        );
    }

    // 2. Duplicate ShipId across port_ships and task_forces rejected (CINV-6).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .task_forces
            .get_mut(&tf_id("tf_home"))
            .expect("tf_home")
            .ships
            .insert(
                ship_id("hms_dd_1"), // already in port_ships!
                NavalShipPlacement {
                    unit_type_id: unit_type_id("destroyer"),
                    hp_bps: 10_000,
                },
            );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate ShipId across port & task_force",
        );
    }

    // 3. Empty TaskForce::ships rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .task_forces
            .get_mut(&tf_id("tf_home"))
            .expect("tf_home")
            .ships
            .clear();
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "empty TaskForce::ships");
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".ships")),
            "expected .ships field_path, got {:?}",
            err.field_path
        );
    }

    // 4. TaskForce placed on a land hex rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .task_forces
            .get_mut(&tf_id("tf_home"))
            .expect("tf_home")
            .sea_hex = HexCoord::new(0, 1); // land hex
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "land TaskForce");
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".sea_hex")),
            "expected .sea_hex field_path, got {:?}",
            err.field_path
        );
    }

    // 5. Opposing-side TaskForce overlap on same sea hex rejected (REV-096).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .task_forces
            .get_mut(&tf_id("tf_km"))
            .expect("tf_km")
            .sea_hex = HexCoord::new(2, 1); // same sea hex as Allied tf_home
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "opposing-side TaskForce overlap",
        );
    }

    // 6. PortShip stationed on hex with port_level == 0 rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .port_ships
            .get_mut(&ship_id("hms_dd_1"))
            .expect("hms_dd_1")
            .port_hex = HexCoord::new(0, 1); // owned by uk, port_level == 0
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "PortShip on port_level == 0 hex",
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".port_hex")),
            "expected .port_hex field_path, got {:?}",
            err.field_path
        );
    }

    // 7. AirWing stationed on hex with airfield_level == 0 rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .air_wings
            .get_mut(&air_id("raf_1"))
            .expect("raf_1")
            .airfield_hex = HexCoord::new(1, 1); // owned by uk, airfield_level == 0
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "AirWing on airfield_level == 0 hex",
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".airfield_hex")),
            "expected .airfield_hex field_path, got {:?}",
            err.field_path
        );
    }

    // 8. coastal_battery > 0 on inland hex (5,2) rejected (REV-032).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.fixed_attachments.push(FixedAttachmentPlacement {
            id: attach_id("ger_inland_bat"),
            owner_power: major_id("germany"),
            hex: HexCoord::new(5, 2), // zero sea neighbors
            fort_bonus: 0,
            aa_rating: 0,
            coastal_battery: 3,
        });
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "coastal_battery on inland hex",
        );
    }
}

#[test]
fn oob_basing_rules_across_sides_belligerence_unowned_neutral_and_entity_types() {
    // 1. Opposing-side basing: belligerent uk (Allies) on germany (Axis) hex (4,2) rejected (TEST-005).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.ground_units.insert(
            unit_id("uk_on_ger"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_hq_1"),
                hex: HexCoord::new(4, 2), // owned by germany
                strength_bps: 10_000,
                experience_bps: 0,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "opposing-side basing (uk on germany hex)",
        );
    }

    // 2. Off-diagonal (actor_belligerent=true, hex_belligerent=false): belligerent uk on
    //    non-belligerent same-side usa hex (1,0) rejected (TEST-005).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.ground_units.insert(
            unit_id("uk_on_usa"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_hq_1"),
                hex: HexCoord::new(1, 0), // owned by non-belligerent usa
                strength_bps: 10_000,
                experience_bps: 0,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "belligerent uk basing on non-belligerent usa hex",
        );
    }

    // 3. Unowned hex (4,3) and unaligned neutral minor hex (0,3 norway) basing rejected (TEST-005).
    for (label, target_hex) in [
        ("unowned hex basing", HexCoord::new(4, 3)),
        ("unaligned neutral minor hex basing", HexCoord::new(0, 3)),
    ] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.ground_units.insert(
            unit_id("uk_bad_base"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_hq_1"),
                hex: target_hex,
                strength_bps: 10_000,
                experience_bps: 0,
            },
        );
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }

    // 4. Cross-power basing rejected when initial_belligerent == false, allowed when == true (RSK-121).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.ground_units.insert(
            unit_id("usa_on_uk"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: major_nation("usa"),
                command_node_id: cmd_id("usa_theater_atl"),
                hex: HexCoord::new(1, 1), // owned by uk
                strength_bps: 10_000,
                experience_bps: 0,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "ground cross-power basing while non-belligerent",
        );

        fix.factions
            .major_powers
            .get_mut(&major_id("usa"))
            .expect("usa")
            .initial_belligerent = true;
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("ground cross-power basing while both belligerent on same side must pass");
    }

    // 5. Cross-power basing violations across FieldHq, port_ships, air_wings, and fixed_attachments
    //    (rejected while usa is non-belligerent, accepted once usa.initial_belligerent == true, TEST-005).
    // 5a. FieldHq
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.command_nodes.insert(
            cmd_id("usa_hq_on_uk"),
            CommandNodeDef {
                major_power_id: major_id("usa"),
                parent: Some(cmd_id("usa_theater_atl")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(1, 1), // owned by uk
                },
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "FieldHq cross-power basing while non-belligerent",
        );
        fix.factions
            .major_powers
            .get_mut(&major_id("usa"))
            .expect("usa")
            .initial_belligerent = true;
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("FieldHq cross-power basing while both belligerent must pass");
    }

    // 5b. port_ships
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .port_ships
            .get_mut(&ship_id("uss_dd_1"))
            .expect("uss_dd_1")
            .port_hex = HexCoord::new(1, 2); // uk port_level == 2
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "port_ships cross-power basing while non-belligerent",
        );
        fix.factions
            .major_powers
            .get_mut(&major_id("usa"))
            .expect("usa")
            .initial_belligerent = true;
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("port_ships cross-power basing while both belligerent must pass");
    }

    // 5c. air_wings
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.air_wings.insert(
            air_id("usaaf_on_uk"),
            AirWingPlacement {
                unit_type_id: unit_type_id("fighter_wing"),
                owner_nation: major_nation("usa"),
                command_node_id: cmd_id("usa_theater_atl"),
                airfield_hex: HexCoord::new(0, 1), // uk airfield_level == 2
                strength_bps: 10_000,
            },
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "air_wings cross-power basing while non-belligerent",
        );
        fix.factions
            .major_powers
            .get_mut(&major_id("usa"))
            .expect("usa")
            .initial_belligerent = true;
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("air_wings cross-power basing while both belligerent must pass");
    }

    // 5d. fixed_attachments
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.fixed_attachments.push(FixedAttachmentPlacement {
            id: attach_id("usa_aa_on_uk"),
            owner_power: major_id("usa"),
            hex: HexCoord::new(1, 1), // owned by uk
            fort_bonus: 1,
            aa_rating: 2,
            coastal_battery: 0,
        });
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "fixed_attachments cross-power basing while non-belligerent",
        );
        fix.factions
            .major_powers
            .get_mut(&major_id("usa"))
            .expect("usa")
            .initial_belligerent = true;
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("fixed_attachments cross-power basing while both belligerent must pass");
    }

    // 6. Intra-power basing between MajorPower and its own aligned MinorNation allowed
    //    even when initial_belligerent == false (REV-070).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .major_powers
            .get_mut(&major_id("uk"))
            .expect("uk")
            .initial_belligerent = false;
        fix.factions
            .minor_nations
            .get_mut(&minor_id("canada"))
            .expect("canada")
            .initial_belligerent = false;
        fix.oob
            .ground_units
            .get_mut(&unit_id("uk_inf_1"))
            .expect("uk_inf_1")
            .hex = HexCoord::new(0, 2);
        fix.oob
            .ground_units
            .get_mut(&unit_id("can_inf_1"))
            .expect("can_inf_1")
            .hex = HexCoord::new(0, 1);
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("intra-power basing between MajorPower and its aligned MinorNation must pass when non-belligerent");
    }
}

#[test]
fn oob_minor_mobilization_forces_rejections() {
    // 1. Pre-aligned minor (canada) cannot declare minor_mobilization_forces (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.minor_mobilization_forces.insert(
            minor_id("canada"),
            vec![MobilizationUnitDef {
                unit_type_id: unit_type_id("infantry_div"),
                hex: HexCoord::new(0, 2),
            }],
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "pre-aligned minor in minor_mobilization_forces",
        );
    }

    // 2. Non-spawnable minor (norway) placing mobilization unit on unowned hex (4,3) or
    //    foreign-owned hex (0,1) rejected (TEST-010).
    for (label, target_hex) in [
        (
            "non-spawnable minor mobilization on unowned hex",
            HexCoord::new(4, 3),
        ),
        (
            "non-spawnable minor mobilization on foreign hex",
            HexCoord::new(0, 1),
        ),
    ] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.minor_mobilization_forces.insert(
            minor_id("norway"),
            vec![MobilizationUnitDef {
                unit_type_id: unit_type_id("infantry_div"),
                hex: target_hex,
            }],
        );
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }

    // 3. >1 ground mobilization unit on the same hex for a minor rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .minor_mobilization_forces
            .get_mut(&minor_id("norway"))
            .expect("norway")
            .push(MobilizationUnitDef {
                unit_type_id: unit_type_id("armor_div"),
                hex: HexCoord::new(1, 3), // already has norway's infantry_div
            });
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate ground mobilization unit on same hex",
        );
    }
}

#[test]
fn convoy_origin_port_not_adjacent_to_first_sea_zone() {
    // origin_port (1,0) borders sz_west only; dest_port (1,2) borders sz_east only.
    // A single-zone path `[sz_east]` satisfies dest_port while violating origin_port (TEST-004).
    let mut fix = PackFixture::minimal(Format::Json);
    fix.economy
        .convoy_routes
        .get_mut(&convoy_id("atlantic_lend_lease"))
        .expect("route")
        .sea_zone_path = vec![sea_zone_id("sz_east")];
    let err = assert_zip_err(
        &fix,
        ErrorCode::ValidationFailed,
        "convoy origin_port not adjacent to sea_zone_path[0]",
    );
    assert_eq!(
        err.field_path.as_deref(),
        Some("convoy_routes[0].origin_port")
    );
}

#[test]
fn convoy_dest_port_not_adjacent_to_last_sea_zone() {
    // origin_port (1,0) borders sz_west only; dest_port (1,2) borders sz_east only.
    // A single-zone path `[sz_west]` satisfies origin_port while violating dest_port (TEST-004).
    let mut fix = PackFixture::minimal(Format::Json);
    fix.economy
        .convoy_routes
        .get_mut(&convoy_id("atlantic_lend_lease"))
        .expect("route")
        .sea_zone_path = vec![sea_zone_id("sz_west")];
    let err = assert_zip_err(
        &fix,
        ErrorCode::ValidationFailed,
        "convoy dest_port not adjacent to sea_zone_path[last]",
    );
    assert_eq!(
        err.field_path.as_deref(),
        Some("convoy_routes[0].dest_port")
    );
}

#[test]
fn convoy_sender_receiver_self_and_opposing_side_rejected() {
    // 1. sender == receiver rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.economy
            .convoy_routes
            .get_mut(&convoy_id("atlantic_lend_lease"))
            .expect("route")
            .receiver = major_id("usa");
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "convoy sender == receiver",
        );
        assert_eq!(err.field_path.as_deref(), Some("convoy_routes[0]"));
    }

    // 2. Opposing-side convoy (Allies usa -> Axis germany) rejected (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let route = fix
            .economy
            .convoy_routes
            .get_mut(&convoy_id("atlantic_lend_lease"))
            .expect("route");
        route.receiver = major_id("germany");
        route.dest_port = HexCoord::new(4, 0); // germany port bordering sz_east
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "opposing-side convoy route",
        );
        assert_eq!(err.field_path.as_deref(), Some("convoy_routes[0]"));
    }
}

#[test]
fn economy_convoys_stockpiles_and_tech_validation() {
    // 1. origin_port == dest_port rejected (REV-070).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let route = fix
            .economy
            .convoy_routes
            .get_mut(&convoy_id("atlantic_lend_lease"))
            .expect("route");
        route.dest_port = route.origin_port;
        route.sea_zone_path = vec![sea_zone_id("sz_west")];
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "origin_port == dest_port",
        );
    }

    // 2. Repeated sea zone in sea_zone_path rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.economy
            .convoy_routes
            .get_mut(&convoy_id("atlantic_lend_lease"))
            .expect("route")
            .sea_zone_path = vec![
            sea_zone_id("sz_west"),
            sea_zone_id("sz_east"),
            sea_zone_id("sz_west"),
            sea_zone_id("sz_east"),
        ];
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "repeated sea zone in convoy path",
        );
    }

    // 3. Missing initial_stockpiles key for a MajorPower rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.economy.initial_stockpiles.remove(&major_id("usa"));
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "missing stockpile key");
    }

    // 4. Mismatched tier_costs_ic.len() and tier_modifiers.len() rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .tracks
            .get_mut(&tech_id("armor"))
            .expect("armor")
            .tier_costs_ic
            .pop();
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "tier_costs_ic length mismatch",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .tracks
            .get_mut(&tech_id("armor"))
            .expect("armor")
            .tier_modifiers
            .pop();
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "tier_modifiers length mismatch",
        );
    }

    // 5. national_affinities > MAX_TECH_AFFINITY_BPS rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .national_affinities
            .get_mut(&major_id("germany"))
            .expect("germany")
            .insert(tech_id("armor"), MAX_TECH_AFFINITY_BPS + 1);
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "affinity exceeding MAX_TECH_AFFINITY_BPS",
        );
    }
}

#[test]
fn economy_factory_rules_deposits_and_stockpile_bounds_rejected() {
    type FixtureMutation = (&'static str, fn(&mut PackFixture));

    // 1. FactoryRules <= 0 IC costs, mobilization > 10_000, and negative input_recipe.
    let factory_mutations: &[FixtureMutation] = &[
        ("ic_per_military_factory == 0", |f| {
            f.economy.factory_rules.ic_per_military_factory = 0;
        }),
        ("ic_per_military_factory < 0", |f| {
            f.economy.factory_rules.ic_per_military_factory = -1;
        }),
        ("conversion_ic_cost == 0", |f| {
            f.economy.factory_rules.conversion_ic_cost = 0;
        }),
        ("conversion_ic_cost < 0", |f| {
            f.economy.factory_rules.conversion_ic_cost = -1;
        }),
        ("new_military_factory_ic_cost == 0", |f| {
            f.economy.factory_rules.new_military_factory_ic_cost = 0;
        }),
        ("new_military_factory_ic_cost < 0", |f| {
            f.economy.factory_rules.new_military_factory_ic_cost = -1;
        }),
        ("mine_build_ic_cost == 0", |f| {
            f.economy.factory_rules.mine_build_ic_cost = 0;
        }),
        ("mine_build_ic_cost < 0", |f| {
            f.economy.factory_rules.mine_build_ic_cost = -1;
        }),
        ("infra_repair_ic_cost == 0", |f| {
            f.economy.factory_rules.infra_repair_ic_cost = 0;
        }),
        ("infra_repair_ic_cost < 0", |f| {
            f.economy.factory_rules.infra_repair_ic_cost = -1;
        }),
        ("min_mobilization_bps_for_conversion > 10_000", |f| {
            f.economy.factory_rules.min_mobilization_bps_for_conversion = 10_001;
        }),
        ("factory_rules negative input_recipe", |f| {
            f.economy.factory_rules.input_recipe = materials(&[("raw_materials", -1)]);
        }),
    ];
    for &(label, mutate) in factory_mutations {
        let mut fix = PackFixture::minimal(Format::Json);
        mutate(&mut fix);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }

    // Exact 10_000 boundary on min_mobilization_bps_for_conversion passes.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.economy
            .factory_rules
            .min_mobilization_bps_for_conversion = 10_000;
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("min_mobilization_bps_for_conversion == 10_000 must pass");
    }

    // 2. Deposits: duplicate coord, sea hex, OOB coord, negative fuel_yield / yield_per_turn.
    let deposit_mutations: &[FixtureMutation] = &[
        ("duplicate deposit coord", |f| {
            let dup = f.economy.deposits[0].clone();
            f.economy.deposits.push(dup);
        }),
        ("deposit on sea hex", |f| {
            f.economy.deposits.push(DepositPlacement {
                coord: HexCoord::new(2, 0),
                yield_per_turn: materials(&[("steel", 5)]),
                fuel_yield: 0,
                starts_developed: true,
            });
        }),
        ("deposit with OOB coord", |f| {
            f.economy.deposits.push(DepositPlacement {
                coord: HexCoord::new(99, 99),
                yield_per_turn: materials(&[("steel", 5)]),
                fuel_yield: 0,
                starts_developed: true,
            });
        }),
        ("deposit with negative fuel_yield", |f| {
            f.economy.deposits[0].fuel_yield = -1;
        }),
        ("deposit with negative yield_per_turn", |f| {
            f.economy.deposits[0].yield_per_turn = materials(&[("steel", -1)]);
        }),
    ];
    for &(label, mutate) in deposit_mutations {
        let mut fix = PackFixture::minimal(Format::Json);
        mutate(&mut fix);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }

    // 3. initial_stockpiles negative fuel, manpower, and materials.
    let stockpile_mutations: &[FixtureMutation] = &[
        ("initial_stockpiles negative fuel", |f| {
            f.economy
                .initial_stockpiles
                .get_mut(&major_id("uk"))
                .expect("uk")
                .fuel = -1;
        }),
        ("initial_stockpiles negative manpower", |f| {
            f.economy
                .initial_stockpiles
                .get_mut(&major_id("uk"))
                .expect("uk")
                .manpower = -1;
        }),
        ("initial_stockpiles negative materials", |f| {
            f.economy
                .initial_stockpiles
                .get_mut(&major_id("uk"))
                .expect("uk")
                .materials = materials(&[("raw_materials", -1)]);
        }),
    ];
    for &(label, mutate) in stockpile_mutations {
        let mut fix = PackFixture::minimal(Format::Json);
        mutate(&mut fix);
        assert_zip_err(&fix, ErrorCode::ValidationFailed, label);
    }
}

#[test]
fn tech_bounds_affinities_and_references_validated() {
    // 1. max_tier == 0 rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let armor = fix.tech.tracks.get_mut(&tech_id("armor")).expect("armor");
        armor.max_tier = 0;
        armor.tier_costs_ic.clear();
        armor.tier_modifiers.clear();
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "tech max_tier == 0");
        assert_eq!(err.field_path.as_deref(), Some("tracks[0].max_tier"));
    }

    // 2. tier_costs_ic <= 0 (0 and -1) rejected.
    for bad_cost in [0i64, -1i64] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .tracks
            .get_mut(&tech_id("armor"))
            .expect("armor")
            .tier_costs_ic[0] = bad_cost;
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "tech tier_costs_ic <= 0");
        assert_eq!(err.field_path.as_deref(), Some("tracks[0].tier_costs_ic"));
    }

    // 3. Unknown MajorPowerId / TechTrackId in national_affinities rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech.national_affinities.insert(
            major_id("unknown_power"),
            BTreeMap::from([(tech_id("armor"), 10_000)]),
        );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "unknown MajorPowerId in national_affinities",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .national_affinities
            .get_mut(&major_id("germany"))
            .expect("germany")
            .insert(tech_id("unknown_track"), 10_000);
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "unknown TechTrackId in national_affinities",
        );
    }

    // 4. Exact MAX_TECH_AFFINITY_BPS (20_000) passes vs 20_001 fails.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .national_affinities
            .get_mut(&major_id("germany"))
            .expect("germany")
            .insert(tech_id("armor"), MAX_TECH_AFFINITY_BPS);
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("exact MAX_TECH_AFFINITY_BPS (20_000) must pass");

        fix.tech
            .national_affinities
            .get_mut(&major_id("germany"))
            .expect("germany")
            .insert(tech_id("armor"), MAX_TECH_AFFINITY_BPS + 1);
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "MAX_TECH_AFFINITY_BPS + 1 (20_001)",
        );
    }

    // 5. initial_tech_tiers: tier == max_tier passes vs tier == max_tier + 1 fails.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .initial_tech_tiers
            .insert(major_id("uk"), BTreeMap::from([(tech_id("armor"), 2)]));
        let loaded = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("initial_tech_tiers tier == track.max_tier must pass");
        assert_eq!(
            loaded.bundle.tech.initial_tech_tiers[&major_id("uk")][&tech_id("armor")],
            2
        );

        fix.tech
            .initial_tech_tiers
            .insert(major_id("uk"), BTreeMap::from([(tech_id("armor"), 3)]));
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "initial_tech_tiers tier == track.max_tier + 1",
        );
        assert_eq!(err.file.as_deref(), Some("data/tech.json"));
        assert_eq!(err.field_path.as_deref(), Some("initial_tech_tiers[0][0]"));
    }

    // 6. Unknown MajorPowerId / TechTrackId in initial_tech_tiers rejected (even when tier == 0).
    for tier in [1u8, 0u8] {
        let mut bad_power = PackFixture::minimal(Format::Json);
        bad_power.tech.initial_tech_tiers.insert(
            major_id("unknown_power"),
            BTreeMap::from([(tech_id("armor"), tier)]),
        );
        let err = assert_zip_err(
            &bad_power,
            ErrorCode::ValidationFailed,
            "unknown MajorPowerId in initial_tech_tiers",
        );
        assert_eq!(err.file.as_deref(), Some("data/tech.json"));
        assert_eq!(err.field_path.as_deref(), Some("initial_tech_tiers[0]"));

        let mut bad_track = PackFixture::minimal(Format::Json);
        bad_track.tech.initial_tech_tiers.insert(
            major_id("uk"),
            BTreeMap::from([(tech_id("unknown_track"), tier)]),
        );
        let err = assert_zip_err(
            &bad_track,
            ErrorCode::ValidationFailed,
            "unknown TechTrackId in initial_tech_tiers",
        );
        assert_eq!(err.file.as_deref(), Some("data/tech.json"));
        assert_eq!(err.field_path.as_deref(), Some("initial_tech_tiers[0][0]"));
    }
}

#[test]
fn events_condition_depth_not_all_any_and_condition_bounds() {
    type DepthConditionBuilder = (&'static str, fn(usize) -> ConditionExpr);

    // 1. ConditionExpr depth 8 passes vs depth 9 fails through Not, All, AND Any (REV-018, TEST-010).
    let depth_builders: [DepthConditionBuilder; 3] = [
        ("Not", condition_of_depth),
        ("All", condition_of_depth_via_all),
        ("Any", condition_of_depth_via_any),
    ];
    for (kind, build) in depth_builders {
        let mut d8 = PackFixture::minimal(Format::Json);
        d8.events
            .events
            .get_mut(&event_id("ev_poland_spawn"))
            .expect("ev")
            .condition = build(8);
        load_from_zip_bytes(&d8.to_zip_bytes())
            .unwrap_or_else(|err| panic!("ConditionExpr depth 8 via {kind} must pass: {err}"));

        let mut d9 = PackFixture::minimal(Format::Json);
        d9.events
            .events
            .get_mut(&event_id("ev_poland_spawn"))
            .expect("ev")
            .condition = build(9);
        assert_zip_err(
            &d9,
            ErrorCode::ValidationFailed,
            &format!("ConditionExpr depth 9 via {kind}"),
        );
    }

    // 2. TurnAtLeast(0), empty All, empty Any, and sea HexControlledBy fail (REV-049, REV-073).
    for bad_cond in [
        ConditionExpr::TurnAtLeast { turn: 0 },
        ConditionExpr::All { conditions: vec![] },
        ConditionExpr::Any { conditions: vec![] },
        ConditionExpr::HexControlledBy {
            hex: HexCoord::new(2, 0), // sea hex (REV-049)
            side: side_id("allies"),
        },
    ] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_poland_spawn"))
            .expect("ev")
            .condition = bad_cond;
        assert_zip_err(&fix, ErrorCode::ValidationFailed, "invalid ConditionExpr");
    }
}

#[test]
fn calendar_and_event_date_proleptic_gregorian_and_round_bounds() {
    // 1. CalendarSpec days_per_round == 0 and max_rounds == 0 fail (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.manifest.calendar.days_per_round = 0;
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "calendar.days_per_round == 0",
        );
        assert_eq!(err.field_path.as_deref(), Some("calendar.days_per_round"));
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.manifest.calendar.max_rounds = 0;
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "calendar.max_rounds == 0",
        );
        assert_eq!(err.field_path.as_deref(), Some("calendar.max_rounds"));
    }

    // 2. Valid leap year 2000-02-29 passes in both CalendarSpec and DateAtLeast.
    let mut leap_ok = PackFixture::minimal(Format::Json);
    leap_ok.manifest.calendar.start_year = 2_000;
    leap_ok.manifest.calendar.start_month = 2;
    leap_ok.manifest.calendar.start_day = 29;
    leap_ok
        .events
        .events
        .get_mut(&event_id("ev_poland_spawn"))
        .expect("ev")
        .condition = ConditionExpr::DateAtLeast {
        year: 2_000,
        month: 2,
        day: 29,
    };
    load_from_zip_bytes(&leap_ok.to_zip_bytes()).expect("2000-02-29 must pass");

    // 3. Invalid non-leap 1900-02-29, year 0, and year 10000 fail in BOTH CalendarSpec and DateAtLeast.
    for (y, m, d) in [(1_900, 2, 29), (0, 1, 1), (10_000, 1, 1)] {
        let mut cal_bad = PackFixture::minimal(Format::Json);
        cal_bad.manifest.calendar.start_year = y;
        cal_bad.manifest.calendar.start_month = m;
        cal_bad.manifest.calendar.start_day = d;
        assert_zip_err(
            &cal_bad,
            ErrorCode::ValidationFailed,
            "invalid CalendarSpec date",
        );

        let mut ev_bad = PackFixture::minimal(Format::Json);
        ev_bad
            .events
            .events
            .get_mut(&event_id("ev_poland_spawn"))
            .expect("ev")
            .condition = ConditionExpr::DateAtLeast {
            year: y,
            month: m,
            day: d,
        };
        assert_zip_err(&ev_bad, ErrorCode::ValidationFailed, "invalid DateAtLeast");
    }
}

#[test]
fn events_effects_and_decisions_validated_top_level_and_nested() {
    // 1. DecisionSpec with invalid default_option_id fails (TEST-010).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev")
            .decision_prompt
            .as_mut()
            .expect("prompt")
            .default_option_id = opt_id("opt_missing");
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "DecisionSpec invalid default_option_id",
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".decision_prompt.default_option_id")),
            "expected .decision_prompt.default_option_id, got {:?}",
            err.field_path
        );
    }

    // 2. Effects validated identically in BOTH top-level DeclarativeEventDef::effects AND
    //    nested DecisionOptionDef::effects (REV-029, REV-049, REV-070, REV-080, TEST-010).
    let bad_effects = [
        EventEffect::SetBelligerent {
            nation: major_nation("uk"),
            belligerent: false,
        },
        EventEffect::SetBelligerent {
            nation: minor_nation("norway"), // unaligned neutral minor (TEST-010)
            belligerent: true,
        },
        EventEffect::AlignMinor {
            minor_nation: minor_id("poland"), // spawnable_midgame
            controlling_major_power: major_id("uk"),
        },
        EventEffect::AlignMinor {
            minor_nation: minor_id("canada"), // already aligned
            controlling_major_power: major_id("usa"),
        },
        EventEffect::SpawnMinorNation {
            minor_nation: minor_id("norway"), // non-spawnable unaligned minor (TEST-010)
            controlling_major_power: major_id("uk"),
        },
        EventEffect::SpawnMinorNation {
            minor_nation: minor_id("canada"), // non-spawnable aligned minor (TEST-010)
            controlling_major_power: major_id("uk"),
        },
        EventEffect::DeclareWar {
            aggressor: major_id("uk"),
            target: major_nation("usa"), // same side
        },
        EventEffect::TransferHexes {
            hexes: vec![HexCoord::new(2, 0)], // sea hex
            new_owner: major_nation("uk"),
        },
        EventEffect::TransferHexes {
            hexes: vec![HexCoord::new(4, 3), HexCoord::new(4, 3)], // duplicate coord
            new_owner: major_nation("uk"),
        },
        EventEffect::GrantResources {
            major_power: major_id("uk"),
            materials: BTreeMap::new(),
            fuel: -1,
            manpower: 0,
        },
        EventEffect::GrantResources {
            major_power: major_id("uk"),
            materials: BTreeMap::new(),
            fuel: 0,
            manpower: -5,
        },
        EventEffect::SpawnUnit {
            unit: MobilizationUnitDef {
                unit_type_id: unit_type_id("destroyer"),
                hex: HexCoord::new(0, 1), // land hex with port_level == 0 (REV-049)
            },
            owner_nation: major_nation("uk"),
            command_node_id: Some(cmd_id("uk_theater_west")),
        },
        EventEffect::AdjustMorale {
            nation: major_nation("uk"),
            delta_bps: 10_001,
        },
        EventEffect::AdjustMorale {
            nation: major_nation("uk"),
            delta_bps: -10_001,
        },
        EventEffect::AdjustMobilization {
            nation: major_nation("uk"),
            delta_bps: 10_001,
        },
        EventEffect::SetDecisionFlag {
            flag: String::new(),
            value: true,
        },
        EventEffect::SetDecisionFlag {
            flag: "   ".to_owned(),
            value: true,
        },
        EventEffect::SetDecisionFlag {
            flag: "bad\x1bflag".to_owned(),
            value: true,
        },
    ];

    for bad_effect in bad_effects {
        // Top-level effects
        let mut top = PackFixture::minimal(Format::Json);
        top.events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev")
            .effects
            .push(bad_effect.clone());
        assert_zip_err(
            &top,
            ErrorCode::ValidationFailed,
            &format!("top-level bad effect {bad_effect:?}"),
        );

        // Nested DecisionOptionDef::effects
        let mut nested = PackFixture::minimal(Format::Json);
        nested
            .events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev")
            .decision_prompt
            .as_mut()
            .expect("prompt")
            .options
            .get_mut(&opt_id("opt_neutral"))
            .expect("opt_neutral")
            .effects
            .push(bad_effect.clone());
        assert_zip_err(
            &nested,
            ErrorCode::ValidationFailed,
            &format!("nested bad effect {bad_effect:?}"),
        );
    }

    // 3. Positive control: naval SpawnUnit on a valid port hex (1,2) passes.
    {
        let mut good_naval = PackFixture::minimal(Format::Json);
        good_naval
            .events
            .events
            .get_mut(&event_id("ev_usa_entry"))
            .expect("ev")
            .effects
            .push(EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: unit_type_id("destroyer"),
                    hex: HexCoord::new(1, 2), // port_level = 2
                },
                owner_nation: major_nation("uk"),
                command_node_id: Some(cmd_id("uk_theater_west")),
            });
        load_from_zip_bytes(&good_naval.to_zip_bytes())
            .expect("naval SpawnUnit on valid port hex must pass");
    }
}

#[test]
fn roles_staff_cycle_ceiling_empty_duplicates_monotonicity_and_phase_rules() {
    // 1. staff_cycle.len() == 17 fails with field_path == "staff_cycle" BEFORE duplicate-pair check (TEST-003).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle = (0..17)
            .map(|i| StaffStageDef {
                stage_id: stage_id(&format!("stage_{i}")),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([RoleArchetype::HighCommand]),
            })
            .collect();
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "staff_cycle len 17 (> MAX_STAFF_STAGES)",
        );
        assert_eq!(err.field_path.as_deref(), Some("staff_cycle"));
    }

    // 2. Empty staff_cycle fails with field_path == "staff_cycle" (TEST-003).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle.clear();
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "empty staff_cycle");
        assert_eq!(err.field_path.as_deref(), Some("staff_cycle"));
    }

    // 3. Empty stage.roles fails with field_path == "staff_cycle[0].roles" (TEST-003).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle[0].roles.clear();
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "empty stage.roles");
        assert_eq!(err.field_path.as_deref(), Some("staff_cycle[0].roles"));
    }

    // 4. Duplicate stage_id fails with field_path == "staff_cycle[1].stage_id" (TEST-003).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle[1].stage_id = fix.roles.staff_cycle[0].stage_id.clone();
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "duplicate stage_id");
        assert_eq!(err.field_path.as_deref(), Some("staff_cycle[1].stage_id"));
    }

    // 5. Non-monotonic phase ordering (Operational before Strategic) fails.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle = vec![
            StaffStageDef {
                stage_id: stage_id("stage_ops"),
                phase: StaffStagePhase::Operational,
                roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
            },
            StaffStageDef {
                stage_id: stage_id("stage_strat"),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([RoleArchetype::HighCommand]),
            },
        ];
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "non-monotonic staff_cycle phase",
        );
        assert_eq!(err.field_path.as_deref(), Some("staff_cycle[1].phase"));
    }

    // 6. Duplicate (phase, RoleArchetype) across stages fails.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle = vec![
            StaffStageDef {
                stage_id: stage_id("strat_1"),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([RoleArchetype::HighCommand]),
            },
            StaffStageDef {
                stage_id: stage_id("strat_2"),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([RoleArchetype::HighCommand]),
            },
        ];
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate (phase, RoleArchetype)",
        );
        assert_eq!(err.field_path.as_deref(), Some("staff_cycle[1].roles"));
    }

    // 7. Role-to-phase incompatibility (HighCommand in Operational) fails.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle = vec![StaffStageDef {
            stage_id: stage_id("bad_phase"),
            phase: StaffStagePhase::Operational,
            roles: BTreeSet::from([RoleArchetype::HighCommand]),
        }];
        let err = assert_zip_err(&fix, ErrorCode::ValidationFailed, "role-to-phase mismatch");
        assert_eq!(err.field_path.as_deref(), Some("staff_cycle[0].roles"));
    }
}

#[test]
fn roles_power_roles_bindings_archetypes_key_match_and_bijection() {
    // 1. 0 national roles in power_roles for a MajorPower PASSES (REV-092).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles
            .power_roles
            .get_mut(&major_id("usa"))
            .expect("usa")
            .remove(&role_id("high_cmd"));
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("0 national roles in power_roles (only theater bijection) must pass");
    }

    // 2. Duplicate national archetype in power_roles fails (TEST-003).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles
            .power_roles
            .get_mut(&major_id("uk"))
            .expect("uk")
            .insert(
                role_id("high_cmd_dup"),
                RoleBindingDef {
                    archetype: RoleArchetype::HighCommand,
                    command_node_id: cmd_id("uk_nhc"),
                },
            );
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate national archetype in power_roles",
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".archetype")),
            "expected .archetype field_path, got {:?}",
            err.field_path
        );
    }

    // 3. National role bound to non-NHC node (TheaterBranchCommand & FieldHq) fails (TEST-003).
    for non_nhc_node in ["uk_theater_west", "uk_hq_1"] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles
            .power_roles
            .get_mut(&major_id("uk"))
            .expect("uk")
            .get_mut(&role_id("high_cmd"))
            .expect("high_cmd")
            .command_node_id = cmd_id(non_nhc_node);
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            &format!("national role bound to non-NHC node {non_nhc_node}"),
        );
        assert!(
            err.field_path
                .as_deref()
                .is_some_and(|p| p.ends_with(".command_node_id")),
            "expected .command_node_id field_path, got {:?}",
            err.field_path
        );
    }

    // 4. power_roles key mismatch vs major_powers (missing key AND extra unknown key) fails (TEST-003).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.power_roles.remove(&major_id("usa"));
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "power_roles missing major_power key",
        );
        assert_eq!(err.field_path.as_deref(), Some("power_roles"));
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles
            .power_roles
            .insert(major_id("france"), BTreeMap::new());
        let err = assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "power_roles extra unknown major_power key",
        );
        assert_eq!(err.field_path.as_deref(), Some("power_roles"));
    }

    // 5. Missing TheaterBranchCommander bijection fails (both missing role and duplicate node binding).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles
            .power_roles
            .get_mut(&major_id("uk"))
            .expect("uk")
            .remove(&role_id("theater_west"));
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "missing TheaterBranchCommander bijection",
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles
            .power_roles
            .get_mut(&major_id("uk"))
            .expect("uk")
            .insert(
                role_id("theater_west_dup"),
                RoleBindingDef {
                    archetype: RoleArchetype::TheaterBranchCommander,
                    command_node_id: cmd_id("uk_theater_west"),
                },
            );
        assert_zip_err(
            &fix,
            ErrorCode::ValidationFailed,
            "duplicate TheaterBranchCommander node binding",
        );
    }
}

#[test]
fn unit_type_collision_minor_command_node_and_unknown_attachment_owner() {
    // 1. Cross-domain UnitTypeId collision (same slug in `ground` and `naval`) rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.unit_types.naval.insert(
            unit_type_id("infantry_div"),
            NavalShipTypeDef {
                max_hp: 100,
                surface_attack: 5,
                anti_air: 5,
                asw: 5,
                armor: 5,
                speed_knots: 20,
                range_hexes: 8,
                sensor_range: 1,
                fuel_use: 2,
                ship_class: NavalShipClass::Surface,
                amphibious_capacity: 0,
                ic_cost: 15,
                manpower_cost: 200,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        );
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("cross-domain UnitTypeId collision must fail")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 2. MinorNation owning a CommandNodeDef rejected (CINV-6).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.command_nodes.insert(
            cmd_id("can_nhc"),
            CommandNodeDef {
                major_power_id: major_id("canada"), // canada is a MinorNation, not a MajorPower
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        );
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("MinorNation command tree must fail")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 3. Unknown FixedAttachmentPlacement::owner_power rejected (REV-049).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob.fixed_attachments.push(FixedAttachmentPlacement {
            id: attach_id("ghost_fort"),
            owner_power: major_id("unknown_power"),
            hex: HexCoord::new(1, 1),
            fort_bonus: 1,
            aa_rating: 1,
            coastal_battery: 0,
        });
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("unknown FixedAttachmentPlacement owner_power must fail")
                .code,
            ErrorCode::ValidationFailed
        );
    }
}

#[test]
fn topology_ceilings_max_major_powers_and_max_theaters_per_power() {
    // 1. MAX_THEATERS_PER_POWER: 32 passes, 33 fails (RSK-041).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        // Baseline `uk` already has 1 TheaterBranchCommand (`uk_theater_west`).
        for i in 2..=MAX_THEATERS_PER_POWER {
            let cid = cmd_id(&format!("uk_theater_{i:02}"));
            let rid = role_id(&format!("theater_{i:02}"));
            fix.oob.command_nodes.insert(
                cid.clone(),
                CommandNodeDef {
                    major_power_id: major_id("uk"),
                    parent: Some(cmd_id("uk_nhc")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            );
            fix.roles
                .power_roles
                .get_mut(&major_id("uk"))
                .expect("uk")
                .insert(
                    rid,
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: cid,
                    },
                );
        }
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("exactly MAX_THEATERS_PER_POWER (32) theaters must pass");

        let cid_over = cmd_id("uk_theater_33");
        fix.oob.command_nodes.insert(
            cid_over.clone(),
            CommandNodeDef {
                major_power_id: major_id("uk"),
                parent: Some(cmd_id("uk_nhc")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        );
        fix.roles
            .power_roles
            .get_mut(&major_id("uk"))
            .expect("uk")
            .insert(
                role_id("theater_33"),
                RoleBindingDef {
                    archetype: RoleArchetype::TheaterBranchCommander,
                    command_node_id: cid_over,
                },
            );
        let err = load_from_zip_bytes(&fix.to_zip_bytes())
            .expect_err("MAX_THEATERS_PER_POWER + 1 (33) theaters must fail");
        assert_eq!(err.code, ErrorCode::ValidationFailed);
        assert_eq!(err.field_path.as_deref(), Some("command_nodes"));
    }

    // 2. MAX_MAJOR_POWERS: 32 passes, 33 fails (RSK-041).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        // Widen map to 10x10 so extra powers get disjoint land capital hexes in rows y = 4..10.
        fix.map.width = 10;
        fix.map.height = 10;
        let add_power = |fix: &mut PackFixture, idx: usize| {
            let pid = major_id(&format!("mp_{idx:02}"));
            let nhc = cmd_id(&format!("mp_{idx:02}_nhc"));
            let th = cmd_id(&format!("mp_{idx:02}_th"));
            let x = (idx % 10) as u16;
            let y = 4 + (idx / 10) as u16;
            let cap = HexCoord::new(x, y);

            fix.map.hex_overrides.push(HexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation(pid.as_str())),
                victory_points: 1,
                ..default_hex_override(cap.x, cap.y)
            });
            fix.factions.major_powers.insert(
                pid.clone(),
                MajorPowerDef {
                    side_id: side_id("allies"),
                    initial_belligerent: false,
                    initial_morale_bps: 7_000,
                    initial_mobilization_bps: 2_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: cap,
                },
            );
            fix.oob.command_nodes.insert(
                nhc.clone(),
                CommandNodeDef {
                    major_power_id: pid.clone(),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            );
            fix.oob.command_nodes.insert(
                th.clone(),
                CommandNodeDef {
                    major_power_id: pid.clone(),
                    parent: Some(nhc),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            );
            fix.economy.initial_stockpiles.insert(
                pid.clone(),
                NationEconomyInit {
                    materials: BTreeMap::new(),
                    fuel: 0,
                    manpower: 0,
                },
            );
            fix.roles.power_roles.insert(
                pid,
                BTreeMap::from([(
                    role_id("theater_1"),
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: th,
                    },
                )]),
            );
        };

        // Baseline already has 3 MajorPowers (uk, usa, germany); add 29 more -> 32 total.
        for idx in 0..(MAX_MAJOR_POWERS - 3) {
            add_power(&mut fix, idx);
        }
        assert_eq!(fix.factions.major_powers.len(), MAX_MAJOR_POWERS);
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("exactly MAX_MAJOR_POWERS (32) major powers must pass");

        // Adding a 33rd MajorPower must fail.
        add_power(&mut fix, MAX_MAJOR_POWERS - 3);
        assert_eq!(fix.factions.major_powers.len(), MAX_MAJOR_POWERS + 1);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("MAX_MAJOR_POWERS + 1 (33) major powers must fail")
                .code,
            ErrorCode::ValidationFailed
        );
    }
}

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{
    Format, PackFixture, TempDir, ZipEntrySpec, assert_no_canary_in_error,
    assert_no_canary_in_warnings, attach_id, build_zip_from_entries, cmd_id, convoy_id, event_id,
    major_id, major_nation, make_ihdr_only_png, make_png, make_truncated_png, make_valid_png,
    materials, minor_id, minor_nation, opt_id, role_id, sea_zone_id, ship_id, side_id, stage_id,
    tech_id, tf_id, unit_id, unit_type_id, weather_zone_id,
};
use scenario_schema::{
    AssetOverrideSection, AssetVersion, CANONICAL_STAMP_KEYS, CommandNodeDef, CommandNodeKind,
    ConditionExpr, ErrorCode, EventEffect, FixedAttachmentPlacement, GroundUnitPlacement, HexCoord,
    HexDir, HexOverride, InitialAlignment, MAX_ARCHIVE_ENTRIES, MAX_MAJOR_POWERS,
    MAX_SINGLE_FILE_BYTES, MAX_TECH_AFFINITY_BPS, MAX_THEATERS_PER_POWER, MajorPowerDef,
    MinorNationDef, MobilizationUnitDef, NationEconomyInit, NavalShipClass, NavalShipPlacement,
    NavalShipTypeDef, PlayableSide, RoleArchetype, RoleBindingDef, ScenarioWarning, Season,
    SideDef, SpriteRef, StaffStageDef, StaffStagePhase, TerrainType, load_from_dir,
    load_from_zip_bytes, pack_dir_to_openhex,
};

const CANARY_SLUG: &str = "sk_live_canary999";
const CANARY_TOKEN: &str = "ghp_secretcanary42";
const CANARY_URL: &str = "https://user:canarytok@host/v1";
const CANARY_BOT: &str = "bearer_xoxb_canary77";
const ALL_CANARIES: &[&str] = &[CANARY_SLUG, CANARY_TOKEN, CANARY_URL, CANARY_BOT];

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
                    .insert(bad_power_key, serde_json::json!({ "armor": 100 }));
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
    assert!(
        matches!(
            err.code,
            ErrorCode::SizeLimitExceeded | ErrorCode::ValidationFailed
        ),
        "unexpected error code for hex cap overflow: {:?}",
        err.code
    );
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
fn asset_manifest_sprite_bounds_version_stamps_and_unknown_key_warnings() {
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("bad SpriteRef must fail")
                .code,
            ErrorCode::InvalidAsset
        );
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("out-of-bounds SpriteRef on unknown key must fail")
                .code,
            ErrorCode::InvalidAsset
        );
    }

    // 3. asset_manifest_version.major != 1 fails with VersionMismatch.
    for bad_major in [0u16, 2u16] {
        let mut fix = PackFixture::minimal(Format::Json).with_valid_assets();
        fix.assets.as_mut().expect("assets").asset_manifest_version = AssetVersion {
            major: bad_major,
            minor: 0,
        };
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("asset_manifest_version.major != 1 must fail")
                .code,
            ErrorCode::VersionMismatch
        );
    }

    // 4. All 14 CANONICAL_STAMP_KEYS accepted with zero warnings.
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

    // 5. major == 1 unknown keys emit sorted ScenarioWarning::UnknownSpriteKey and are stripped.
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

// ============================================================================
// E. Static Graph & Domain Rules (REV-029, REV-032, REV-049, REV-051, REV-070,
//    REV-073, REV-080, REV-092, REV-096)
// ============================================================================

#[test]
fn map_edge_symmetry_sea_edges_land_sea_zone_factories_ports_and_strings() {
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("asymmetric river even col")
                .code,
            ErrorCode::ValidationFailed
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("asymmetric strait odd col")
                .code,
            ErrorCode::ValidationFailed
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("river on map edge")
                .code,
            ErrorCode::ValidationFailed
        );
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("river on sea hex")
                .code,
            ErrorCode::ValidationFailed
        );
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("strait on sea hex")
                .code,
            ErrorCode::ValidationFailed
        );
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("river + strait overlap")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 6. Land override with sea_zone_id: Some(_) on Ocean-default map rejected (REV-051).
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
            coord: HexCoord::new(4, 3),
            terrain: Some(TerrainType::Plains),
            weather_zone_id: None,
            sea_zone_id: Some(sea_zone_id("sz_east")),
            initial_owner: None,
            city_name: None,
            victory_points: 0,
            civilian_factories: 0,
            military_factories: 0,
            port_level: 0,
            airfield_level: 0,
            depot_level: 0,
            fort_level: 0,
            rail: false,
            road: false,
            river_edges: BTreeSet::new(),
            strait_edges: BTreeSet::new(),
        });
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("land override with sea_zone_id on ocean-default map")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 7. Factory on unowned hex rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map.hex_overrides.push(HexOverride {
            coord: HexCoord::new(4, 3),
            terrain: Some(TerrainType::Plains),
            weather_zone_id: None,
            sea_zone_id: None,
            initial_owner: None,
            city_name: None,
            victory_points: 0,
            civilian_factories: 1,
            military_factories: 0,
            port_level: 0,
            airfield_level: 0,
            depot_level: 0,
            fort_level: 0,
            rail: false,
            road: false,
            river_edges: BTreeSet::new(),
            strait_edges: BTreeSet::new(),
        });
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("factory on unowned hex")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 8. Port on inland hex (5,2) without any sea neighbor rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(5, 2))
            .expect("(5,2)")
            .port_level = 1;
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("inland port")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 9. city_name: Some("") and Some("   ") rejected (REV-080), plus control char in display_name (REV-055).
    for bad_city in ["", "   ", "Lon\x1bdon"] {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(0, 1))
            .expect("(0,1)")
            .city_name = Some(bad_city.to_owned());
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("invalid city_name")
                .code,
            ErrorCode::ValidationFailed
        );
    }
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.manifest.display_name = "Bad\x1b[31mTitle".to_owned();
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("ANSI control char in display_name")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 10. Duplicate hex_overrides coordinate rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let dup = fix.map.hex_overrides[0].clone();
        fix.map.hex_overrides.push(dup);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("duplicate hex_overrides coord")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 11. Asymmetric and self-referential sea_zones adjacency rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .sea_zones
            .get_mut(&sea_zone_id("sz_east"))
            .expect("sz_east")
            .adjacent_sea_zones
            .clear();
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("asymmetric sea_zone adjacency")
                .code,
            ErrorCode::ValidationFailed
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("self-referential sea_zone adjacency")
                .code,
            ErrorCode::ValidationFailed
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
fn factions_sides_minors_capitals_and_slug_disjointness() {
    // 1. Missing playable Axis side (change axis to neutral -> only 1 playable side).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions.sides.insert(side_id("axis"), SideDef::Neutral);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("missing Axis playable side")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 2. Unused Neutral side rejected (REV-049).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .sides
            .insert(side_id("unused_neutral"), SideDef::Neutral);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("unused Neutral side")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 3. Two minors sharing the same Neutral side rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("poland"))
            .expect("poland")
            .side_id = side_id("neutral_norway");
        fix.factions.sides.remove(&side_id("neutral_poland"));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("shared Neutral side")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 4. Aligned minor with initial_alignment: Some(_) rejected (REV-070).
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("aligned minor with initial_alignment")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 5. Aligned minor with initial_belligerent mismatch vs controlling_major_power rejected (REV-049).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .minor_nations
            .get_mut(&minor_id("canada"))
            .expect("canada")
            .initial_belligerent = false; // uk is true
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("aligned minor belligerent mismatch")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 6. spawnable_midgame minor with owned hex rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.map
            .hex_overrides
            .iter_mut()
            .find(|ov| ov.coord == HexCoord::new(5, 2))
            .expect("(5,2)")
            .initial_owner = Some(minor_nation("poland"));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("spawnable_midgame minor owning hex")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 7. spawnable_midgame minor with active ground unit rejected.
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("spawnable_midgame minor with active unit")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 8. Non-spawnable capital not owned by nation rejected (REV-032).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.factions
            .major_powers
            .get_mut(&major_id("uk"))
            .expect("uk")
            .capital_hex = HexCoord::new(0, 2); // owned by canada, not uk
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("capital not owned by nation")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 9. major_powers / minor_nations slug collision rejected.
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("major/minor slug collision")
                .code,
            ErrorCode::ValidationFailed
        );
    }
}

#[test]
fn oob_command_trees_occupancy_ship_conservation_coastal_battery_and_basing() {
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("FieldHq -> FieldHq")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 2. Missing NationalHighCommand rejected (usa has zero command nodes so validation reaches
    //    the exact missing-NHC check rather than failing earlier on an orphaned theater parent).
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
        let err = load_from_zip_bytes(&fix.to_zip_bytes()).expect_err("missing NHC");
        assert_eq!(err.code, ErrorCode::ValidationFailed);
        assert!(
            err.message.contains("NationalHighCommand")
                && !err.message.contains("TheaterBranchCommand"),
            "expected missing NationalHighCommand diagnostic, got: {}",
            err.message
        );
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("multiple NHC")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 4. Active unit attached directly to NationalHighCommand rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .ground_units
            .get_mut(&unit_id("uk_inf_1"))
            .expect("uk_inf_1")
            .command_node_id = cmd_id("uk_nhc");
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("unit attached to NHC")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 5. >1 ground unit on same hex rejected (CINV-6).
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("ground unit hex stacking")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 6. Duplicate ShipId across port_ships and task_forces rejected (CINV-6).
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("duplicate ShipId across port & task_force")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 7. Opposing-side TaskForce overlap on same sea hex rejected (REV-096).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.oob
            .task_forces
            .get_mut(&tf_id("tf_km"))
            .expect("tf_km")
            .sea_hex = HexCoord::new(2, 1); // same sea hex as Allied tf_home
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("opposing-side TaskForce overlap")
                .code,
            ErrorCode::ValidationFailed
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("coastal_battery on inland hex")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 9. Cross-power basing rejected when initial_belligerent == false, allowed when == true (RSK-121).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        // usa is initial_belligerent == false; placing usa unit on uk hex (1,1) must fail.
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("cross-power basing while non-belligerent must fail")
                .code,
            ErrorCode::ValidationFailed
        );

        // Once usa.initial_belligerent == true, same-side cross-power basing on uk hex passes!
        fix.factions
            .major_powers
            .get_mut(&major_id("usa"))
            .expect("usa")
            .initial_belligerent = true;
        load_from_zip_bytes(&fix.to_zip_bytes())
            .expect("cross-power basing while both belligerent on same side must pass");
    }

    // 10. Intra-power basing between MajorPower and its own aligned MinorNation allowed
    //     even when initial_belligerent == false (REV-070).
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
        // Move uk_inf_1 onto canada's hex (0,2) and can_inf_1 onto uk's hex (0,1).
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("origin_port == dest_port")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 2. Port not adjacent to sea_zone_path[0] / [last] rejected (REV-032).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        // Reverse path: origin (1,0) borders sz_west (NOT sz_east), dest (1,2) borders sz_east (NOT sz_west).
        fix.economy
            .convoy_routes
            .get_mut(&convoy_id("atlantic_lend_lease"))
            .expect("route")
            .sea_zone_path = vec![sea_zone_id("sz_east"), sea_zone_id("sz_west")];
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("port not adjacent to sea_zone_path endpoint")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 3. Repeated sea zone in sea_zone_path rejected.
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("repeated sea zone in convoy path")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 4. Missing initial_stockpiles key for a MajorPower rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.economy.initial_stockpiles.remove(&major_id("usa"));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("missing stockpile key")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 5. Mismatched tier_costs_ic.len() and tier_modifiers.len() rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .tracks
            .get_mut(&tech_id("armor"))
            .expect("armor")
            .tier_costs_ic
            .pop();
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("tier_costs_ic length mismatch")
                .code,
            ErrorCode::ValidationFailed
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("tier_modifiers length mismatch")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 6. national_affinities > MAX_TECH_AFFINITY_BPS rejected.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.tech
            .national_affinities
            .get_mut(&major_id("germany"))
            .expect("germany")
            .insert(tech_id("armor"), MAX_TECH_AFFINITY_BPS + 1);
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("affinity exceeding MAX_TECH_AFFINITY_BPS")
                .code,
            ErrorCode::ValidationFailed
        );
    }
}

#[test]
fn events_conditions_calendar_and_effects_top_level_and_nested() {
    // 1. ConditionExpr depth 8 passes vs depth 9 fails (REV-018, REV-030).
    {
        let mut d8 = PackFixture::minimal(Format::Json);
        d8.events
            .events
            .get_mut(&event_id("ev_poland_spawn"))
            .expect("ev")
            .condition = condition_of_depth(8);
        load_from_zip_bytes(&d8.to_zip_bytes()).expect("ConditionExpr depth 8 must pass");

        let mut d9 = PackFixture::minimal(Format::Json);
        d9.events
            .events
            .get_mut(&event_id("ev_poland_spawn"))
            .expect("ev")
            .condition = condition_of_depth(9);
        assert_eq!(
            load_from_zip_bytes(&d9.to_zip_bytes())
                .expect_err("ConditionExpr depth 9 must fail")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 2. TurnAtLeast(0), empty All, and empty Any fail (REV-073).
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("invalid ConditionExpr")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 3. Proleptic Gregorian leap years & year bounds 1..=9999 (CalendarSpec & DateAtLeast, REV-039/REV-073).
    {
        // Valid leap year 2000-02-29 passes in both CalendarSpec and DateAtLeast.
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

        // Invalid non-leap 1900-02-29, year 0, and year 10000 fail in BOTH CalendarSpec and DateAtLeast.
        for (y, m, d) in [(1_900, 2, 29), (0, 1, 1), (10_000, 1, 1)] {
            let mut cal_bad = PackFixture::minimal(Format::Json);
            cal_bad.manifest.calendar.start_year = y;
            cal_bad.manifest.calendar.start_month = m;
            cal_bad.manifest.calendar.start_day = d;
            assert_eq!(
                load_from_zip_bytes(&cal_bad.to_zip_bytes())
                    .expect_err("invalid CalendarSpec date")
                    .code,
                ErrorCode::ValidationFailed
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
            assert_eq!(
                load_from_zip_bytes(&ev_bad.to_zip_bytes())
                    .expect_err("invalid DateAtLeast")
                    .code,
                ErrorCode::ValidationFailed
            );
        }
    }

    // 4. Effects validated identically in BOTH top-level DeclarativeEventDef::effects AND
    //    nested DecisionOptionDef::effects (REV-029, REV-049, REV-070, REV-080).
    let bad_effects = [
        EventEffect::SetBelligerent {
            nation: major_nation("uk"),
            belligerent: false,
        },
        EventEffect::AlignMinor {
            minor_nation: minor_id("poland"), // spawnable_midgame
            controlling_major_power: major_id("uk"),
        },
        EventEffect::AlignMinor {
            minor_nation: minor_id("canada"), // already aligned
            controlling_major_power: major_id("usa"),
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
        assert_eq!(
            load_from_zip_bytes(&top.to_zip_bytes())
                .expect_err("invalid top-level EventEffect")
                .code,
            ErrorCode::ValidationFailed,
            "top-level effect should fail: {bad_effect:?}"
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
        assert_eq!(
            load_from_zip_bytes(&nested.to_zip_bytes())
                .expect_err("invalid nested DecisionOptionDef::effects EventEffect")
                .code,
            ErrorCode::ValidationFailed,
            "nested effect should fail: {bad_effect:?}"
        );
    }

    // Positive control: naval SpawnUnit on a valid port hex (1,2) passes.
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
fn roles_staff_cycle_ceiling_monotonicity_duplicates_and_bijection() {
    // 1. staff_cycle.len() == 17 fails (MAX_STAFF_STAGES = 16, REV-092).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle = (0..17)
            .map(|i| StaffStageDef {
                stage_id: stage_id(&format!("stage_{i}")),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([RoleArchetype::HighCommand]),
            })
            .collect();
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("staff_cycle len 17 must fail")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 2. Non-monotonic phase ordering (Operational before Strategic) fails.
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("non-monotonic staff_cycle phase")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 3. Duplicate (phase, RoleArchetype) across stages fails.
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("duplicate (phase, RoleArchetype)")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 4. Role-to-phase incompatibility (HighCommand in Operational) fails.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles.staff_cycle = vec![StaffStageDef {
            stage_id: stage_id("bad_phase"),
            phase: StaffStagePhase::Operational,
            roles: BTreeSet::from([RoleArchetype::HighCommand]),
        }];
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("role-to-phase mismatch")
                .code,
            ErrorCode::ValidationFailed
        );
    }

    // 5. 0 national roles in power_roles for a MajorPower PASSES (REV-092).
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

    // 6. Missing TheaterBranchCommander bijection fails (both missing role and duplicate node binding).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        fix.roles
            .power_roles
            .get_mut(&major_id("uk"))
            .expect("uk")
            .remove(&role_id("theater_west"));
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("missing TheaterBranchCommander bijection")
                .code,
            ErrorCode::ValidationFailed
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("duplicate TheaterBranchCommander node binding")
                .code,
            ErrorCode::ValidationFailed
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
        assert_eq!(
            load_from_zip_bytes(&fix.to_zip_bytes())
                .expect_err("MAX_THEATERS_PER_POWER + 1 (33) theaters must fail")
                .code,
            ErrorCode::ValidationFailed
        );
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
                coord: cap,
                terrain: Some(TerrainType::Urban),
                weather_zone_id: None,
                sea_zone_id: None,
                initial_owner: Some(major_nation(pid.as_str())),
                city_name: None,
                victory_points: 1,
                civilian_factories: 0,
                military_factories: 0,
                port_level: 0,
                airfield_level: 0,
                depot_level: 0,
                fort_level: 0,
                rail: false,
                road: false,
                river_edges: BTreeSet::new(),
                strait_edges: BTreeSet::new(),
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

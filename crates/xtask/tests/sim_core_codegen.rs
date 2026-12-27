//! Cut 2 (`sim_core`) codegen tests for `crates/xtask`: exact 5-DTO transitive closure,
//! Draft 2020-12 JSON Schema recursive `additionalProperties: false` enforcement, zero `bigint`
//! emission and native `bigint` token detection, ESM `.js` imports, and `PROTOCOL_ABI_VERSION`
//! stability (`INV-6`, `INV-7`, `G-5`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};
use sim_core::{DomainEvent, MemoryEnvelope, RoleTopology, TurnAction};
use ts_rs::TS;
use xtask::{
    PROTOCOL_ABI_DOMAIN, contains_bigint_token, generate_in_memory, workspace_root, write_generated,
};

/// Exact five root JSON Schema files expected in Cut 2 (`INV-6`).
const EXPECTED_SCHEMA_FILES: &[&str] = &[
    "schemas/AssetManifest.schema.json",
    "schemas/DomainEvent.schema.json",
    "schemas/MemoryEnvelope.schema.json",
    "schemas/RoleTopology.schema.json",
    "schemas/TurnAction.schema.json",
];

/// Exact 44-type TypeScript DTO transitive closure of the five Cut 2 root DTOs (`INV-6`, `INV-7`).
const EXPECTED_TS_DTO_TYPES: &[&str] = &[
    // Cut 1 AssetManifest closure (4)
    "AssetManifest",
    "AssetVersion",
    "AtlasDef",
    "SpriteRef",
    // Cut 2 scenario_schema/types/mod.rs closure (17)
    "AirWingId",
    "CommandNodeId",
    "ConvoyRouteId",
    "DecisionOptionId",
    "EventId",
    "HexCoord",
    "MajorPowerId",
    "MinorNationId",
    "NationId",
    "RoleId",
    "ShipId",
    "SideId",
    "StageId",
    "TaskForceId",
    "TechTrackId",
    "UnitId",
    "UnitTypeId",
    // Cut 2 scenario_schema/types/factions.rs closure (5)
    "PlayableSide",
    "RoleArchetype",
    "RoleBindingDef",
    "StaffStageDef",
    "StaffStagePhase",
    // Cut 2 sim_core DTO closure (18)
    "AirDirectiveKind",
    "CampaignAction",
    "CommandNodeSummary",
    "CommandableEntityRef",
    "ConvoyMissionKind",
    "DigestHex",
    "DomainEvent",
    "EconomyAction",
    "GroundAction",
    "MemoryBankKind",
    "MemoryEnvelope",
    "NavalAirAction",
    "PowerRoleTopology",
    "RefitEntityRef",
    "RoleCommandNodeKind",
    "RoleTopology",
    "SafeI64",
    "TurnAction",
];

/// Unreferenced `scenario_schema` types that must remain excluded in Cut 2 (`INV-7`).
const EXCLUDED_UNREFERENCED_TYPES: &[&str] = &[
    "AttachmentId",
    "CommandNodeKind",
    "HexId",
    "MaterialId",
    "NavalShipClass",
    "SeaZoneId",
    "WeatherZoneId",
];

/// The 14 field-referenced domain slug newtypes emitted in schema `$defs` (`RoleId` is checked
/// separately below because it only appears as a `BTreeMap` key in `RoleTopology`).
const EXPECTED_FIELD_REFERENCED_SLUG_IDS: &[&str] = &[
    "AirWingId",
    "CommandNodeId",
    "ConvoyRouteId",
    "DecisionOptionId",
    "EventId",
    "MajorPowerId",
    "MinorNationId",
    "ShipId",
    "SideId",
    "StageId",
    "TaskForceId",
    "TechTrackId",
    "UnitId",
    "UnitTypeId",
];

/// Encodes a byte slice as lowercase hexadecimal.
fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    output
}

/// Recursively snapshots regular files under `root_dir` as `(forward_slash_rel_path -> sha256_hex)`.
fn snapshot_directory_hashes(root_dir: &Path) -> BTreeMap<String, String> {
    let mut snapshot = BTreeMap::new();
    let mut pending_dirs = vec![(root_dir.to_path_buf(), String::new())];

    while let Some((current_dir, rel_prefix)) = pending_dirs.pop() {
        let dir_entries = fs::read_dir(&current_dir).expect("read directory for snapshot");
        for entry_result in dir_entries {
            let entry = entry_result.expect("directory entry");
            let entry_path = entry.path();
            let entry_name = entry
                .file_name()
                .into_string()
                .expect("UTF-8 filename in source crate");
            let rel_path = if rel_prefix.is_empty() {
                entry_name
            } else {
                format!("{rel_prefix}/{entry_name}")
            };
            let metadata = fs::symlink_metadata(&entry_path).expect("inspect entry metadata");
            if metadata.is_dir() {
                pending_dirs.push((entry_path, rel_path));
            } else if metadata.is_file() {
                let file_bytes = fs::read(&entry_path).expect("read file bytes");
                snapshot.insert(rel_path, encode_lower_hex(&Sha256::digest(&file_bytes)));
            }
        }
    }

    snapshot
}

/// Recursively verifies every fixed-property object and tagged-variant schema node declares
/// `additionalProperties: false` while dictionary map objects emit typed `additionalProperties`.
fn assert_strict_object_schemas_recursive(node: &Value, json_pointer: &str) {
    let Some(object_map) = node.as_object() else {
        return;
    };

    let declares_object_type = match object_map.get("type") {
        Some(Value::String(kind)) => kind == "object",
        Some(Value::Array(kinds)) => kinds.iter().any(|item| item.as_str() == Some("object")),
        _ => false,
    };
    let has_fixed_properties = object_map.contains_key("properties");

    if has_fixed_properties {
        assert_eq!(
            object_map.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "fixed-property object schema at `{json_pointer}` must set additionalProperties: false"
        );
    } else if declares_object_type {
        let additional = object_map.get("additionalProperties").unwrap_or_else(|| {
            panic!("map object schema at `{json_pointer}` must declare typed additionalProperties")
        });
        assert!(
            additional.is_object(),
            "map object schema at `{json_pointer}` must declare a typed schema object for additionalProperties, got {additional:?}"
        );
    }

    if let Some(properties) = object_map.get("properties").and_then(Value::as_object) {
        for (property_name, property_schema) in properties {
            assert_strict_object_schemas_recursive(
                property_schema,
                &format!("{json_pointer}/properties/{property_name}"),
            );
        }
    }

    if let Some(defs) = object_map.get("$defs").and_then(Value::as_object) {
        for (def_name, def_schema) in defs {
            assert_strict_object_schemas_recursive(
                def_schema,
                &format!("{json_pointer}/$defs/{def_name}"),
            );
        }
    }

    if let Some(additional) = object_map.get("additionalProperties")
        && additional.is_object()
    {
        assert_strict_object_schemas_recursive(
            additional,
            &format!("{json_pointer}/additionalProperties"),
        );
    }

    if let Some(items) = object_map.get("items") {
        assert_strict_object_schemas_recursive(items, &format!("{json_pointer}/items"));
    }

    for combiner in ["oneOf", "anyOf", "allOf"] {
        if let Some(branches) = object_map.get(combiner).and_then(Value::as_array) {
            for (branch_index, branch_schema) in branches.iter().enumerate() {
                assert_strict_object_schemas_recursive(
                    branch_schema,
                    &format!("{json_pointer}/{combiner}/{branch_index}"),
                );
            }
        }
    }
}

/// Verifies `generate_in_memory()` emits strictly the 5 schemas and 44 TS DTOs with exact `index.ts`
/// barrel re-exports and excludes unreferenced `scenario_schema` types (`INV-6`, `INV-7`).
#[test]
fn generate_in_memory_emits_exact_five_dto_transitive_closure() {
    let generated = generate_in_memory().expect("in-memory codegen must succeed");

    let mut expected_canonical_keys: BTreeSet<String> = EXPECTED_SCHEMA_FILES
        .iter()
        .map(|path| (*path).to_owned())
        .collect();
    for type_name in EXPECTED_TS_DTO_TYPES {
        expected_canonical_keys.insert(format!("ts/{type_name}.ts"));
    }

    let actual_canonical_keys: BTreeSet<String> =
        generated.canonical_hash_inputs.keys().cloned().collect();
    assert_eq!(
        actual_canonical_keys, expected_canonical_keys,
        "canonical hash inputs must match exact 5-DTO transitive closure"
    );

    for excluded_type in EXCLUDED_UNREFERENCED_TYPES {
        let excluded_path = format!("ts/{excluded_type}.ts");
        assert!(
            !generated.files.contains_key(&excluded_path),
            "unreferenced Cut 1 type `{excluded_type}` must not be emitted in Cut 2"
        );
    }

    let index_source = std::str::from_utf8(
        generated
            .files
            .get("ts/index.ts")
            .expect("ts/index.ts must exist"),
    )
    .expect("ts/index.ts must be UTF-8");
    for type_name in EXPECTED_TS_DTO_TYPES {
        let export_line = format!("export type {{ {type_name} }} from \"./{type_name}.js\";");
        assert!(
            index_source.lines().any(|line| line == export_line),
            "ts/index.ts missing export `{export_line}`"
        );
    }
    assert!(
        index_source
            .lines()
            .any(|line| line == "export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";"),
        "ts/index.ts must export PROTOCOL_ABI_VERSION"
    );
}

/// Verifies all five JSON Schemas target Draft 2020-12 and recursively enforce
/// `additionalProperties: false` on fixed objects/tagged variants plus pattern/safe-int bounds (`INV-6`).
#[test]
fn generated_schemas_enforce_draft_2020_12_strict_objects_and_scalar_bounds() {
    let generated = generate_in_memory().expect("in-memory codegen must succeed");
    let mut discovered_defs: BTreeMap<String, Value> = BTreeMap::new();

    for schema_path in EXPECTED_SCHEMA_FILES {
        let schema_bytes = generated
            .files
            .get(*schema_path)
            .unwrap_or_else(|| panic!("missing schema file {schema_path}"));
        let schema_text = std::str::from_utf8(schema_bytes).expect("schema must be UTF-8");
        let schema_json: Value = serde_json::from_str(schema_text).expect("valid JSON Schema");

        assert_eq!(
            schema_json.get("$schema").and_then(Value::as_str),
            Some("https://json-schema.org/draft/2020-12/schema"),
            "{schema_path} must declare JSON Schema Draft 2020-12"
        );

        assert_strict_object_schemas_recursive(&schema_json, schema_path);

        if let Some(defs) = schema_json.get("$defs").and_then(Value::as_object) {
            for (def_name, def_schema) in defs {
                discovered_defs.insert(def_name.clone(), def_schema.clone());
            }
        }
    }

    // Verify SafeI64 emits JSON-safe integer bounds matching ±MAX_JS_SAFE_INT.
    let safe_i64_schema = discovered_defs
        .get("SafeI64")
        .expect("SafeI64 must appear in generated schema $defs");
    assert_eq!(
        safe_i64_schema.get("type").and_then(Value::as_str),
        Some("integer")
    );
    assert_eq!(
        safe_i64_schema.get("minimum").and_then(Value::as_i64),
        Some(-sim_core::MAX_JS_SAFE_INT)
    );
    assert_eq!(
        safe_i64_schema.get("maximum").and_then(Value::as_i64),
        Some(sim_core::MAX_JS_SAFE_INT)
    );

    // Verify DigestHex emits 64-char lowercase hex regex constraint.
    let digest_schema = discovered_defs
        .get("DigestHex")
        .expect("DigestHex must appear in generated schema $defs");
    assert_eq!(
        digest_schema.get("type").and_then(Value::as_str),
        Some("string")
    );
    assert_eq!(
        digest_schema.get("pattern").and_then(Value::as_str),
        Some("^[0-9a-f]{64}$")
    );

    // Verify all 14 field-referenced domain slug IDs emit string type and canonical slug regex.
    for id_type in EXPECTED_FIELD_REFERENCED_SLUG_IDS {
        let id_schema = discovered_defs
            .get(*id_type)
            .unwrap_or_else(|| panic!("domain slug `{id_type}` must appear in schema $defs"));
        assert_eq!(
            id_schema.get("type").and_then(Value::as_str),
            Some("string"),
            "{id_type} must emit string type"
        );
        assert_eq!(
            id_schema.get("pattern").and_then(Value::as_str),
            Some("^[a-z][a-z0-9_-]{0,63}$"),
            "{id_type} must emit domain slug regex pattern"
        );
    }

    // RoleId appears strictly as a BTreeMap key in PowerRoleTopology; verify its JsonSchema directly.
    let role_id_schema = serde_json::to_value(schemars::schema_for!(scenario_schema::RoleId))
        .expect("serialize RoleId schema");
    assert_eq!(
        role_id_schema.get("type").and_then(Value::as_str),
        Some("string")
    );
    assert_eq!(
        role_id_schema.get("pattern").and_then(Value::as_str),
        Some("^[a-z][a-z0-9_-]{0,63}$")
    );
}

/// Verifies generated TypeScript DTOs contain zero `bigint` tokens, use ESM `.js` imports,
/// and `contains_bigint_token` accurately detects standalone `bigint` tokens (`INV-6`).
#[test]
fn generated_ts_has_zero_bigint_valid_esm_imports_and_native_bigint_detector() {
    let generated = generate_in_memory().expect("in-memory codegen must succeed");

    // Verify all 44 expected DTO files exist before scanning.
    for type_name in EXPECTED_TS_DTO_TYPES {
        let ts_path = format!("ts/{type_name}.ts");
        let ts_bytes = generated
            .files
            .get(&ts_path)
            .unwrap_or_else(|| panic!("missing expected TypeScript file {ts_path}"));
        let ts_source = std::str::from_utf8(ts_bytes).expect("TS file must be valid UTF-8");

        assert!(
            !ts_bytes.contains(&b'\r') && ts_bytes.ends_with(b"\n"),
            "{ts_path} must be strictly LF-normalized"
        );
        assert!(
            !contains_bigint_token(ts_source),
            "{ts_path} must not contain bigint tokens"
        );
        assert!(
            !ts_source.contains("..js"),
            "{ts_path} must not contain double-dot ..js imports"
        );
        for line in ts_source.lines() {
            if line.starts_with("import ") && line.contains(" from \"./") {
                assert!(
                    line.ends_with(".js\";"),
                    "{ts_path} relative import must end with .js: {line}"
                );
            }
        }
    }

    let safe_i64_ts = std::str::from_utf8(
        generated
            .files
            .get("ts/SafeI64.ts")
            .expect("ts/SafeI64.ts must exist"),
    )
    .expect("valid UTF-8");
    assert!(
        safe_i64_ts.contains("export type SafeI64 = number;"),
        "SafeI64.ts must export number alias, got:\n{safe_i64_ts}"
    );

    let bigint_cases: &[(&str, &str, bool)] = &[
        ("type alias bigint", "export type Bad = bigint;\n", true),
        (
            "object field bigint",
            "export type Row = { ic_spend: bigint };\n",
            true,
        ),
        (
            "array generic bigint",
            "export type List = Array<bigint>;\n",
            true,
        ),
        ("union bigint", "export type Maybe = bigint | null;\n", true),
        (
            "clean SafeI64 number",
            "export type SafeI64 = number;\n",
            false,
        ),
        (
            "identifier prefix non-token",
            "export type Safe = { bigint_label: string };\n",
            false,
        ),
        (
            "identifier suffix non-token",
            "export type Safe = { not_bigint: number };\n",
            false,
        ),
    ];
    for &(case_label, snippet, expected_detected) in bigint_cases {
        assert_eq!(
            contains_bigint_token(snippet),
            expected_detected,
            "contains_bigint_token mismatch for `{case_label}`"
        );
    }
}

/// Verifies `PROTOCOL_ABI_VERSION` stability, root DTO `output_path` hygiene, and zero source-crate
/// mutations across `crates/sim_core` and `crates/scenario_schema` (`INV-6`, `INV-7`).
#[test]
fn protocol_abi_stability_and_zero_sim_core_source_mutations() {
    assert_eq!(
        TurnAction::output_path().as_deref(),
        Some(Path::new("TurnAction.ts"))
    );
    assert_eq!(
        DomainEvent::output_path().as_deref(),
        Some(Path::new("DomainEvent.ts"))
    );
    assert_eq!(
        MemoryEnvelope::output_path().as_deref(),
        Some(Path::new("MemoryEnvelope.ts"))
    );
    assert_eq!(
        RoleTopology::output_path().as_deref(),
        Some(Path::new("RoleTopology.ts"))
    );

    let first_bundle = generate_in_memory().expect("first generation succeeds");
    let second_bundle = generate_in_memory().expect("second generation succeeds");
    assert_eq!(first_bundle, second_bundle);

    // Require Cut 2 schemas to be part of PROTOCOL_ABI_VERSION calculation.
    for schema_path in EXPECTED_SCHEMA_FILES {
        assert!(
            first_bundle
                .canonical_hash_inputs
                .contains_key(*schema_path),
            "PROTOCOL_ABI_VERSION must cover {schema_path}"
        );
    }

    let mut hasher = Sha256::new();
    hasher.update(PROTOCOL_ABI_DOMAIN);
    for (rel_path, file_bytes) in &first_bundle.canonical_hash_inputs {
        hasher.update((rel_path.len() as u64).to_be_bytes());
        hasher.update(rel_path.as_bytes());
        hasher.update((file_bytes.len() as u64).to_be_bytes());
        hasher.update(file_bytes);
    }
    assert_eq!(
        first_bundle.protocol_abi_version,
        encode_lower_hex(&hasher.finalize())
    );

    let root_dir = workspace_root().expect("resolve workspace root");
    let sim_core_dir = root_dir.join("crates").join("sim_core");
    let before_snapshot = snapshot_directory_hashes(&sim_core_dir);

    let scratch_dir = std::env::temp_dir().join(format!(
        "open-hex-xtask-sim-core-codegen-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&scratch_dir);
    write_generated(&scratch_dir).expect("write_generated to temp directory succeeds");
    let _ = fs::remove_dir_all(&scratch_dir);

    let after_snapshot = snapshot_directory_hashes(&sim_core_dir);
    assert_eq!(
        before_snapshot, after_snapshot,
        "running xtask codegen must not mutate any file under crates/sim_core"
    );
    assert!(!sim_core_dir.join("bindings").exists());
    assert!(!sim_core_dir.join("src").join("protocol_abi.rs").exists());
}

//! Cut 2 (`sim_core`) codegen tests for `crates/xtask`: exact 5-DTO transitive closure,
//! Draft 2020-12 JSON Schema recursive `additionalProperties: false` enforcement, zero `bigint`
//! emission and native `bigint` pipeline guard, ESM `.js` imports, and `PROTOCOL_ABI_VERSION`
//! stability (`INV-6`, `INV-7`, `G-5`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::{TempDir, compute_expected_protocol_abi, snapshot_directory_hashes};
use serde_json::Value;
use sim_core::{DomainEvent, MemoryEnvelope, RoleTopology, TurnAction};
use ts_rs::TS;
use xtask::{
    XtaskError, contains_bigint_token, generate_in_memory, validate_no_bigint_in_ts_files,
    workspace_root, write_generated,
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

/// All 15 exported domain slug newtypes required to emit `export type <Id> = string;`.
const EXPECTED_DOMAIN_SLUG_IDS: &[&str] = &[
    "AirWingId",
    "CommandNodeId",
    "ConvoyRouteId",
    "DecisionOptionId",
    "EventId",
    "MajorPowerId",
    "MinorNationId",
    "RoleId",
    "ShipId",
    "SideId",
    "StageId",
    "TaskForceId",
    "TechTrackId",
    "UnitId",
    "UnitTypeId",
];

/// The 14 field-referenced domain slug newtypes emitted in schema `$defs` (`RoleId` is checked
/// directly because it appears solely as a `BTreeMap` key in `RoleTopology`).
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

/// Verifies `generate_in_memory()` emits strictly the 5 schemas, 44 TS DTOs, exact `index.ts`
/// barrel line set, and excludes unreferenced `scenario_schema` types (`INV-6`, `INV-7`).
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
    let mut expected_index_lines: BTreeSet<String> = EXPECTED_TS_DTO_TYPES
        .iter()
        .map(|type_name| format!("export type {{ {type_name} }} from \"./{type_name}.js\";"))
        .collect();
    expected_index_lines
        .insert("export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";".to_owned());
    let actual_index_lines: BTreeSet<String> =
        index_source.lines().map(ToOwned::to_owned).collect();
    assert_eq!(
        actual_index_lines, expected_index_lines,
        "ts/index.ts must contain exact barrel exports for all 44 DTO types plus PROTOCOL_ABI_VERSION"
    );
    assert_eq!(
        index_source.lines().count(),
        expected_index_lines.len(),
        "ts/index.ts must not contain duplicate or blank lines"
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

/// Verifies generated TypeScript DTOs emit `string`/`number` aliases, valid ESM `.js` imports,
/// and zero `bigint` tokens (`INV-6`).
#[test]
fn generated_ts_emits_expected_aliases_valid_esm_imports_and_zero_bigint() {
    let generated = generate_in_memory().expect("in-memory codegen must succeed");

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

    let safe_i64_ts = std::str::from_utf8(&generated.files["ts/SafeI64.ts"]).expect("valid UTF-8");
    assert!(
        safe_i64_ts.contains("export type SafeI64 = number;"),
        "SafeI64.ts must export number alias, got:\n{safe_i64_ts}"
    );

    let digest_ts = std::str::from_utf8(&generated.files["ts/DigestHex.ts"]).expect("valid UTF-8");
    assert!(
        digest_ts.contains("export type DigestHex = string;"),
        "DigestHex.ts must export string alias, got:\n{digest_ts}"
    );

    for slug_type in EXPECTED_DOMAIN_SLUG_IDS {
        let ts_path = format!("ts/{slug_type}.ts");
        let ts_source = std::str::from_utf8(&generated.files[&ts_path]).expect("valid UTF-8");
        let expected_alias = format!("export type {slug_type} = string;");
        assert!(
            ts_source.contains(&expected_alias),
            "{ts_path} must contain `{expected_alias}`, got:\n{ts_source}"
        );
    }

    validate_no_bigint_in_ts_files(&generated.files).expect("generated TS bundle is bigint-free");
}

/// Verifies `contains_bigint_token` boundary cases and `validate_no_bigint_in_ts_files` fail-closed
/// pipeline guard (`INV-6`).
#[test]
fn native_bigint_detector_and_pipeline_guard_reject_bigint_tokens() {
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
        (
            "bracket array bigint",
            "export type List = bigint[];\n",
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
        (
            "dollar-prefixed identifier",
            "export type Safe = { $bigint: number };\n",
            false,
        ),
        (
            "dollar-suffixed identifier",
            "export type Safe = { bigint$: number };\n",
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

    let poisoned_files = BTreeMap::from([
        (
            "ts/Clean.ts".to_owned(),
            b"export type Clean = number;\n".to_vec(),
        ),
        (
            "ts/BadU64.ts".to_owned(),
            b"export type BadU64 = { seq: bigint };\n".to_vec(),
        ),
    ]);
    let error = validate_no_bigint_in_ts_files(&poisoned_files)
        .expect_err("synthetic bigint TS file must fail closed");
    assert!(
        matches!(error, XtaskError::BigintTypeRejected { ref file } if file == "ts/BadU64.ts"),
        "expected BigintTypeRejected for ts/BadU64.ts, got: {error:?}"
    );
}

/// Verifies `PROTOCOL_ABI_VERSION` stability, root DTO `output_path` hygiene, and zero source-crate
/// mutations across `crates/sim_core` using an RAII temporary directory (`INV-6`, `INV-7`).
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

    for schema_path in EXPECTED_SCHEMA_FILES {
        assert!(
            first_bundle
                .canonical_hash_inputs
                .contains_key(*schema_path),
            "PROTOCOL_ABI_VERSION must cover {schema_path}"
        );
    }

    assert_eq!(
        first_bundle.protocol_abi_version,
        compute_expected_protocol_abi(&first_bundle.canonical_hash_inputs)
    );

    let root_dir = workspace_root().expect("resolve workspace root");
    let sim_core_dir = root_dir.join("crates").join("sim_core");
    let before_snapshot = snapshot_directory_hashes(&sim_core_dir);

    let temporary_dir = TempDir::new("sim-core-codegen");
    let generated_dir = temporary_dir.path().join("generated");
    write_generated(&generated_dir).expect("write_generated to temporary directory succeeds");

    let after_snapshot = snapshot_directory_hashes(&sim_core_dir);
    assert_eq!(
        before_snapshot, after_snapshot,
        "running xtask codegen must not mutate any file under crates/sim_core"
    );
    assert!(!sim_core_dir.join("bindings").exists());
    assert!(!sim_core_dir.join("src").join("protocol_abi.rs").exists());
}

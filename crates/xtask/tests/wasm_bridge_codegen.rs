//! Generated types of the root DTOs of `wasm_bridge` (that crate's design §2.7.1; INV-13): each has
//! a strict JSON schema and a TypeScript type with the fields, the wire form and the error codes
//! that the design names. Whether the files on disk are current is the job of `xtask check`.

// This file writes nothing to disk, so it leaves the directory helpers of the module unused.
#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{assert_strict_object_schemas_recursive, assert_ts_bundle_hygiene, ts_type_closure};
use serde_json::{Value, json};
use xtask::generate_in_memory;

/// Generated files by their path under the output directory.
type GeneratedFiles = BTreeMap<String, Vec<u8>>;

/// The root DTOs that are one object, each with its fields.
const ROOT_OBJECTS: &[(&str, &[&str])] = &[
    (
        "ScenarioSummaryDto",
        &[
            "scenario_id",
            "display_name",
            "bundle_hash",
            "schema_version",
            "ruleset_version",
            "license",
            "attribution",
            "map_width",
            "map_height",
            "calendar",
            "sides",
            "major_powers",
            "has_assets",
            "warnings",
        ],
    ),
    (
        "ScenarioReferenceDto",
        &[
            "nations",
            "ground_unit_types",
            "naval_unit_types",
            "air_unit_types",
            "tech_tracks",
            "cities",
            "sea_zones",
            "weather_zones",
            "decisions",
        ],
    ),
    (
        "StartMatchRequestDto",
        &["match_seed", "local_sides", "match_id"],
    ),
    (
        "MatchStatusDto",
        &[
            "match_id",
            "match_seed",
            "local_sides",
            "turn_seq",
            "turn",
            "active_side_id",
            "active_power",
            "stage",
            "open_turn_steps",
            "sealed",
            "victor",
            "victory_points",
            "view_epoch",
        ],
    ),
    (
        "RenderDataRequestDto",
        &["source", "viewer", "viewport", "held_epoch", "held_chunks"],
    ),
    (
        "RenderDataDto",
        &[
            "view_epoch",
            "chunk_ids",
            "chunks",
            "viewing_side",
            "is_observer",
            "turn",
            "active_side",
            "active_power",
            "victor",
            "state_revision",
            "viewport",
            "weather_zones",
            "convoy_routes",
            "command_links",
        ],
    ),
    ("StandardAiTurnRequestDto", &["prior_standing_orders"]),
    (
        "StandardAiTurnDto",
        &[
            "side_id",
            "major_power_id",
            "turn",
            "turn_seq",
            "actions_applied",
            "dropped_candidates",
            "degraded_objectives",
            "theaters_executed",
            "units_without_orders",
            "land_contact",
            "standing_orders",
            "end_turn",
            "ai_error",
            "prior_standing_orders_used",
            "status",
        ],
    ),
    (
        "StrategicFallbackRequestDto",
        &["side_id", "major_power_id", "turn", "prior_standing_orders"],
    ),
    (
        "StrategicFallbackDto",
        &[
            "actions",
            "standing_orders",
            "planner_error",
            "prior_standing_orders_used",
        ],
    ),
    (
        "TheaterFallbackRequestDto",
        &[
            "side_id",
            "major_power_id",
            "turn",
            "prior_standing_orders",
            "theater_command_id",
        ],
    ),
    (
        "TheaterFallbackDto",
        &[
            "plan",
            "garrison_actions_applied",
            "garrison_actions_refused",
            "planner_error",
            "match_ended",
            "prior_standing_orders_used",
        ],
    ),
    ("LoadMatchRequestDto", &["local_sides", "discard_draft"]),
    (
        "LoadMatchReportDto",
        &[
            "draft_steps_applied",
            "draft_steps_dropped",
            "draft_records_dropped",
            "draft_discarded",
            "state_hash",
            "state_hash_matches",
            "status",
        ],
    ),
    (
        "SaveSummaryDto",
        &[
            "has_draft",
            "protocol_version",
            "ruleset_version",
            "scenario_bundle_hash",
            "match_id",
            "match_seed",
            "turn_seq",
            "victor",
        ],
    ),
    ("ImportTurnBundleReportDto", &["outcome", "status"]),
    (
        "ReplayStatusDto",
        &[
            "match_id",
            "turn_seq",
            "latest_turn_seq",
            "turn",
            "active_side",
            "active_power",
            "victor",
            "state_hash",
            "view_epoch",
        ],
    ),
    (
        "StaffDispatchDto",
        &[
            "sequence",
            "turn_seq",
            "campaign_turn",
            "side_id",
            "major_power_id",
            "role_id",
            "stage_id",
            "summary_text",
            "provenance",
        ],
    ),
    (
        "StaffDispatchRequestDto",
        &[
            "side_id",
            "major_power_id",
            "role_id",
            "stage_id",
            "summary_text",
            "provenance",
        ],
    ),
    ("StaffRecordsRequestDto", &["source", "side_id"]),
    ("StaffRecordsDto", &["dispatches", "memory_envelopes"]),
    ("MemoryStatisticsDto", &["linear_memory_pages"]),
    (
        "BridgeErrorDto",
        &[
            "code",
            "message",
            "scenario_error",
            "fow_error_code",
            "match_protocol_error_code",
            "standard_ai_error_code",
            "turn_discarded",
            "match_closed",
            "module_abi_version",
            "types_abi_version",
        ],
    ),
];

/// The one root DTO that is a choice of several objects.
const REPLAY_MOVE: &str = "ReplayMoveDto";

/// Every code that a `BridgeErrorDto` can have.
const BRIDGE_ERROR_CODES: &[&str] = &[
    "MODULE_LOAD_FAILED",
    "ABI_MISMATCH",
    "INSTANCE_DEAD",
    "INSTANCE_FREED",
    "INVALID_REQUEST",
    "SCENARIO_NOT_LOADED",
    "MATCH_NOT_OPEN",
    "REPLAY_NOT_OPEN",
    "SCENARIO_LOAD_FAILED",
    "ASSET_NOT_FOUND",
    "SIDE_NOT_LOCAL",
    "NOT_ACTIVE_TURN",
    "MATCH_ENDED",
    "REPLAY_NOT_FINISHED",
    "SAVE_FORMAT_INVALID",
    "SAVE_TOO_LARGE",
    "FOW_ERROR",
    "MATCH_PROTOCOL_ERROR",
    "STANDARD_AI_ERROR",
    "ENGINE_ERROR",
    "INTERNAL_ERROR",
];

/// Generates every file in memory.
fn generated_files() -> GeneratedFiles {
    generate_in_memory()
        .expect("in-memory codegen must succeed")
        .files
}

/// Lists the names of all root DTOs.
fn root_names() -> impl Iterator<Item = &'static str> {
    let objects = ROOT_OBJECTS.iter().map(|(root_name, _)| *root_name);
    objects.chain([REPLAY_MOVE])
}

/// Returns the path of the schema of a root DTO.
fn schema_path(root_name: &str) -> String {
    format!("schemas/{root_name}.schema.json")
}

/// Returns the text of a generated file, which must exist.
fn text_of<'files>(files: &'files GeneratedFiles, path: &str) -> &'files str {
    let bytes = files
        .get(path)
        .unwrap_or_else(|| panic!("{path} is not generated"));
    std::str::from_utf8(bytes).expect("a generated file is UTF-8")
}

/// Returns the JSON schema of a root DTO, which must exist.
fn schema_of(files: &GeneratedFiles, root_name: &str) -> Value {
    serde_json::from_str(text_of(files, &schema_path(root_name))).expect("a schema is JSON")
}

/// Returns the names of the TypeScript types that the root DTOs are made of, themselves included.
fn types_of_the_bridge(files: &GeneratedFiles) -> BTreeSet<String> {
    let schema_paths: Vec<String> = root_names().map(schema_path).collect();
    ts_type_closure(files, &schema_paths)
}

/// Returns the names of the properties of one object schema.
fn property_names(object_schema: &Value) -> BTreeSet<&str> {
    let properties = object_schema["properties"]
        .as_object()
        .expect("an object schema");
    properties.keys().map(String::as_str).collect()
}

/// Calls `visit` with `node` and every JSON value inside it.
fn visit_nodes<'schema>(node: &'schema Value, visit: &mut impl FnMut(&'schema Value)) {
    visit(node);
    match node {
        Value::Array(items) => items.iter().for_each(|item| visit_nodes(item, visit)),
        Value::Object(members) => members
            .values()
            .for_each(|member| visit_nodes(member, visit)),
        _ => {}
    }
}

/// Every root DTO has a schema, a TypeScript type and an export in the package's index.
#[test]
fn every_root_dto_is_generated_and_exported() {
    let files = generated_files();
    let index = text_of(&files, "ts/index.ts");
    for root_name in root_names() {
        assert_eq!(schema_of(&files, root_name)["title"], root_name);
        let type_source = text_of(&files, &format!("ts/{root_name}.ts"));
        assert!(
            type_source.contains(&format!("export type {root_name} = ")),
            "{type_source}"
        );
        let export = format!("export type {{ {root_name} }} from \"./{root_name}.js\";");
        assert!(index.lines().any(|line| line == export), "{root_name}");
    }
}

/// Every root DTO has exactly the fields of the design, by their wire names.
#[test]
fn root_dtos_have_the_fields_of_the_design() {
    let files = generated_files();
    for (root_name, fields) in ROOT_OBJECTS {
        let schema = schema_of(&files, root_name);
        let expected_fields: BTreeSet<&str> = fields.iter().copied().collect();
        assert_eq!(property_names(&schema), expected_fields, "{root_name}");
    }
}

/// A replay moves to a turn or one turn either way; only the first names a turn.
#[test]
fn replay_move_is_one_of_three_kinds() {
    let schema = schema_of(&generated_files(), REPLAY_MOVE);
    let variants = schema["oneOf"].as_array().expect("a choice of objects");
    let moves: BTreeMap<&str, BTreeSet<&str>> = variants
        .iter()
        .map(|variant| {
            let kind = variant["properties"]["kind"]["const"].as_str();
            (kind.expect("a fixed kind"), property_names(variant))
        })
        .collect();
    let expected_moves = BTreeMap::from([
        ("to_turn", BTreeSet::from(["kind", "turn_seq"])),
        ("step_forward", BTreeSet::from(["kind"])),
        ("step_backward", BTreeSet::from(["kind"])),
    ]);
    assert_eq!(moves, expected_moves);
}

/// No object of a root DTO, however deep, allows a field that it does not name.
#[test]
fn root_dto_schemas_refuse_unknown_fields() {
    let files = generated_files();
    for root_name in root_names() {
        assert_strict_object_schemas_recursive(&schema_of(&files, root_name), root_name);
    }
}

/// Fields inside the root DTOs keep the spelling of the Rust types too.
#[test]
fn nested_field_names_are_snake_case() {
    let files = generated_files();
    for root_name in root_names() {
        let schema = schema_of(&files, root_name);
        visit_nodes(&schema, &mut |node| {
            let properties = node.get("properties").and_then(Value::as_object);
            for field in properties
                .into_iter()
                .flat_map(|properties| properties.keys())
            {
                let is_snake_case = |byte: u8| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_');
                assert!(field.bytes().all(is_snake_case), "{root_name}: {field}");
            }
        });
    }
}

/// No number is wider than JavaScript can hold: a 64-bit value crosses as text or as `SafeI64`.
#[test]
fn no_number_has_64_bits() {
    let files = generated_files();
    for root_name in root_names() {
        let schema = schema_of(&files, root_name);
        visit_nodes(&schema, &mut |node| {
            let format = node.get("format").and_then(Value::as_str);
            assert!(
                !matches!(format, Some("int64" | "uint64")),
                "{root_name}: {node}"
            );
        });
    }
}

/// A match seed crosses as 16 hexadecimal digits wherever it appears.
#[test]
fn match_seed_crosses_as_hexadecimal_text() {
    let files = generated_files();
    for root_name in ["StartMatchRequestDto", "MatchStatusDto", "SaveSummaryDto"] {
        let schema = schema_of(&files, root_name);
        let reference = &schema["properties"]["match_seed"]["$ref"];
        assert_eq!(reference, "#/$defs/MatchSeedHex", "{root_name}");
        let pattern = &schema["$defs"]["MatchSeedHex"]["pattern"];
        assert_eq!(pattern, "^[0-9a-f]{16}$", "{root_name}");
    }
}

/// A caller may leave out the request fields that the design calls optional or gives a default.
#[test]
fn optional_request_fields_may_be_left_out() {
    let files = generated_files();
    let optional_fields = [
        ("StartMatchRequestDto", "match_id"),
        ("RenderDataRequestDto", "viewport"),
        ("RenderDataRequestDto", "held_epoch"),
        ("StandardAiTurnRequestDto", "prior_standing_orders"),
        ("StrategicFallbackRequestDto", "prior_standing_orders"),
        ("TheaterFallbackRequestDto", "prior_standing_orders"),
        ("LoadMatchRequestDto", "discard_draft"),
    ];
    for (root_name, field) in optional_fields {
        let type_source = text_of(&files, &format!("ts/{root_name}.ts"));
        assert!(
            type_source.contains(&format!("{field}?: ")),
            "{root_name}: {type_source}"
        );
        let required = schema_of(&files, root_name)["required"].clone();
        let required_fields = required.as_array().map_or(&[][..], Vec::as_slice);
        assert!(
            !required_fields.contains(&json!(field)),
            "{root_name}.{field}"
        );
    }
}

/// The list of bridge error codes is complete, with those that only the TypeScript wrapper uses.
#[test]
fn bridge_error_has_every_code_of_the_design() {
    let schema = schema_of(&generated_files(), "BridgeErrorDto");
    let reference = schema["properties"]["code"]["$ref"].as_str();
    let definition_path = reference
        .expect("the code is a named type")
        .trim_start_matches('#');
    let code_schema = schema
        .pointer(definition_path)
        .expect("the named type is defined");
    let mut codes = BTreeSet::new();
    visit_nodes(code_schema, &mut |node| {
        let listed_codes = node.get("enum").and_then(Value::as_array);
        codes.extend(listed_codes.into_iter().flatten().filter_map(Value::as_str));
        codes.extend(node.get("const").and_then(Value::as_str));
    });
    assert_eq!(codes, BRIDGE_ERROR_CODES.iter().copied().collect());
}

/// The standing orders of the AI types are a named type that a client can import.
#[test]
fn standing_orders_are_a_type_of_their_own() {
    let types = types_of_the_bridge(&generated_files());
    assert!(types.contains("StandingOrderSummaryDto"), "{types:?}");
}

/// Every TypeScript type behind the root DTOs exists, has no `bigint` and imports as an ES module.
#[test]
fn types_behind_the_root_dtos_are_clean_typescript() {
    let files = generated_files();
    let types = types_of_the_bridge(&files);
    let type_names: Vec<&str> = types.iter().map(String::as_str).collect();
    assert_ts_bundle_hygiene(&files, &type_names);
}

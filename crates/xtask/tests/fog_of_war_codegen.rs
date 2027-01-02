//! Cut 3 (`fog_of_war`) codegen tests for `crates/xtask`: Cut 3 12-root-DTO transitive closure
//! subset preservation, Draft 2020-12 JSON Schema recursive `additionalProperties: false`
//! (including `RenderSlice` sub-structs and all 3 `CommandNodeKind` variants), scalar/regex bounds
//! (`MaterialId`, `WeatherZoneId`, `SeaZoneId`, `AttachmentId`, `HexId`), zero `bigint` emission,
//! ESM `.js` imports, and zero mutations to `crates/fog_of_war` (`INV-5`, `INV-6`, `G-5`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::{
    TempDir, assert_strict_object_schemas_recursive, assert_ts_bundle_hygiene,
    compute_expected_protocol_abi, snapshot_directory_hashes, ts_type_closure,
};
use fog_of_war::{
    CombatReport, CombatReportLog, FowView, ObserverView, RenderSlice, TheaterFowSlice,
    TurnEventLog,
};
use serde_json::Value;
use ts_rs::TS;
use xtask::{
    check_generated, generate_in_memory, validate_no_bigint_in_ts_files, workspace_root,
    write_generated,
};

/// Exact 12 root JSON Schema files expected in Cut 3 (`INV-5`, `INV-6`).
const EXPECTED_CUT3_SCHEMA_FILES: &[&str] = &[
    "schemas/AssetManifest.schema.json",
    "schemas/CombatReport.schema.json",
    "schemas/CombatReportLog.schema.json",
    "schemas/DomainEvent.schema.json",
    "schemas/FowView.schema.json",
    "schemas/MemoryEnvelope.schema.json",
    "schemas/ObserverView.schema.json",
    "schemas/RenderSlice.schema.json",
    "schemas/RoleTopology.schema.json",
    "schemas/TheaterFowSlice.schema.json",
    "schemas/TurnAction.schema.json",
    "schemas/TurnEventLog.schema.json",
];

/// Exact 98-type TypeScript DTO transitive closure of the 12 Cut 3 root wire DTOs (`INV-5`).
const EXPECTED_CUT3_TS_DTO_TYPES: &[&str] = &[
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
    // Cut 3 promoted scenario_schema types (9)
    "AttachmentId",
    "CommandNodeKind",
    "HexId",
    "InitialAlignment",
    "MaterialId",
    "SeaZoneId",
    "TerrainType",
    "WeatherState",
    "WeatherZoneId",
    // Cut 3 promoted sim_core types (6)
    "ActiveAirDirectiveKind",
    "ActiveConvoyMissionKind",
    "CommandNodeState",
    "ConvoyMissionAssignment",
    "HexRect",
    "VeterancyTier",
    // Cut 3 fog_of_war DTO closure (39)
    "ActiveAirDirectiveView",
    "CombatDomain",
    "CombatParticipantRef",
    "CombatReport",
    "CombatReportLog",
    "CombatSupportView",
    "DetailedAirWingView",
    "DetailedGroundUnitView",
    "DetailedPortShipView",
    "DetailedShipView",
    "DetailedTaskForceView",
    "FieldHqView",
    "FilteredDomainEvent",
    "FixedAttachmentView",
    "FowDiplomacyView",
    "FowEconomyView",
    "FowHexView",
    "FowView",
    "GroundUnitLocationView",
    "HexVisibility",
    "MajorPowerPublicView",
    "MinorNationPublicView",
    "ObserverView",
    "PowerEconomyView",
    "ProductionQueueItemView",
    "RenderCommandLinkView",
    "RenderConvoyRouteView",
    "RenderHexTile",
    "RenderSlice",
    "RenderSliceChunk",
    "SpottedAirWingView",
    "SpottedFieldHqView",
    "SpottedGroundUnitView",
    "SpottedPortShipView",
    "SpottedShipSummaryView",
    "SpottedTaskForceView",
    "TheaterFowSlice",
    "TurnEventEntry",
    "TurnEventLog",
];

/// Verifies `generate_in_memory()` preserves the Cut 3 12-root JSON Schema and 98-type TS
/// transitive closure subset, `index.ts` exports without duplicates/blanks, and keeps
/// `NavalShipClass` excluded (`INV-5`).
#[test]
fn generate_in_memory_preserves_cut3_twelve_dto_transitive_closure() {
    let generated = generate_in_memory().expect("in-memory codegen must succeed");

    let mut expected_canonical_keys: BTreeSet<String> = EXPECTED_CUT3_SCHEMA_FILES
        .iter()
        .map(|path| (*path).to_owned())
        .collect();
    for type_name in EXPECTED_CUT3_TS_DTO_TYPES {
        expected_canonical_keys.insert(format!("ts/{type_name}.ts"));
    }

    let actual_canonical_keys: BTreeSet<String> =
        generated.canonical_hash_inputs.keys().cloned().collect();
    assert!(
        expected_canonical_keys.is_subset(&actual_canonical_keys),
        "canonical hash inputs must preserve all Cut 3 12-DTO transitive closure entries; missing: {:?}",
        expected_canonical_keys
            .difference(&actual_canonical_keys)
            .collect::<Vec<_>>()
    );

    assert!(
        !ts_type_closure(&generated.files, EXPECTED_CUT3_SCHEMA_FILES).contains("NavalShipClass"),
        "no Cut 3 root DTO may reach NavalShipClass"
    );

    let index_source = std::str::from_utf8(
        generated
            .files
            .get("ts/index.ts")
            .expect("ts/index.ts must exist"),
    )
    .expect("ts/index.ts must be UTF-8");
    let mut expected_index_lines: BTreeSet<String> = EXPECTED_CUT3_TS_DTO_TYPES
        .iter()
        .map(|type_name| format!("export type {{ {type_name} }} from \"./{type_name}.js\";"))
        .collect();
    expected_index_lines
        .insert("export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";".to_owned());
    let actual_index_lines: BTreeSet<String> =
        index_source.lines().map(ToOwned::to_owned).collect();
    assert!(
        expected_index_lines.is_subset(&actual_index_lines),
        "ts/index.ts must preserve all 98 Cut 3 DTO types plus PROTOCOL_ABI_VERSION; missing: {:?}",
        expected_index_lines
            .difference(&actual_index_lines)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        index_source.lines().count(),
        actual_index_lines.len(),
        "ts/index.ts must not contain duplicate lines"
    );
    assert!(
        !actual_index_lines.contains(""),
        "ts/index.ts must not contain blank lines"
    );
}

/// Verifies all 12 JSON Schemas declare Draft 2020-12, enforce recursive `additionalProperties: false`
/// across `RenderSlice` sub-structs and all 3 `CommandNodeKind` variants, and pin Cut 3 scalar/regex
/// bounds (`MaterialId`, `WeatherZoneId`, `SeaZoneId`, `AttachmentId`, `HexId`) (`INV-5`, `INV-6`).
#[test]
fn cut3_schemas_enforce_draft_2020_12_strict_objects_command_node_kind_and_scalars() {
    // Verify CommandNodeKind directly enforces additionalProperties: false across all 3 variants.
    let direct_kind_schema =
        serde_json::to_value(schemars::schema_for!(scenario_schema::CommandNodeKind))
            .expect("serialize CommandNodeKind schema");
    assert_strict_object_schemas_recursive(&direct_kind_schema, "CommandNodeKind");
    let direct_branches = direct_kind_schema
        .get("oneOf")
        .and_then(Value::as_array)
        .expect("CommandNodeKind must emit oneOf variants");
    assert_eq!(direct_branches.len(), 3);
    for branch in direct_branches {
        assert_eq!(
            branch.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "CommandNodeKind variant must set additionalProperties: false: {branch}"
        );
    }

    let generated = generate_in_memory().expect("in-memory codegen must succeed");
    let mut discovered_defs: BTreeMap<String, Value> = BTreeMap::new();

    for schema_path in EXPECTED_CUT3_SCHEMA_FILES {
        let schema_bytes = generated
            .files
            .get(*schema_path)
            .unwrap_or_else(|| panic!("missing expected Cut 3 schema {schema_path}"));
        let schema_text = std::str::from_utf8(schema_bytes).expect("schema must be UTF-8");
        let schema_json: Value = serde_json::from_str(schema_text).expect("valid JSON Schema");

        assert_eq!(
            schema_json.get("$schema").and_then(Value::as_str),
            Some("https://json-schema.org/draft/2020-12/schema"),
            "{schema_path} must declare Draft 2020-12"
        );
        assert_strict_object_schemas_recursive(&schema_json, schema_path);

        if let Some(defs) = schema_json.get("$defs").and_then(Value::as_object) {
            for (def_name, def_schema) in defs {
                discovered_defs.insert(def_name.clone(), def_schema.clone());
            }
        }
    }

    // Verify RenderSlice and all 4 sub-structs enforce additionalProperties: false.
    let render_slice_json: Value = serde_json::from_slice(
        generated
            .files
            .get("schemas/RenderSlice.schema.json")
            .expect("RenderSlice.schema.json must exist"),
    )
    .expect("valid RenderSlice JSON Schema");
    assert_eq!(
        render_slice_json.get("additionalProperties"),
        Some(&Value::Bool(false)),
        "Serialize-only RenderSlice root must enforce additionalProperties: false"
    );
    for sub_struct in [
        "RenderSliceChunk",
        "RenderHexTile",
        "RenderConvoyRouteView",
        "RenderCommandLinkView",
    ] {
        let sub_schema = discovered_defs
            .get(sub_struct)
            .unwrap_or_else(|| panic!("{sub_struct} must exist in generated $defs"));
        assert_eq!(
            sub_schema.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "RenderSlice sub-struct {sub_struct} must enforce additionalProperties: false"
        );
    }

    // Verify CommandNodeKind enforces additionalProperties: false across all 3 internally tagged variants.
    let command_node_kind = discovered_defs
        .get("CommandNodeKind")
        .expect("CommandNodeKind must exist in generated $defs");
    let kind_branches = command_node_kind
        .get("oneOf")
        .and_then(Value::as_array)
        .expect("CommandNodeKind must emit oneOf variants");
    assert_eq!(
        kind_branches.len(),
        3,
        "CommandNodeKind must have 3 variants"
    );
    let mut seen_tags = BTreeSet::new();
    for branch in kind_branches {
        assert_eq!(
            branch.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "every CommandNodeKind variant must enforce additionalProperties: false: {branch}"
        );
        if let Some(tag) = branch
            .pointer("/properties/kind/const")
            .and_then(Value::as_str)
        {
            seen_tags.insert(tag.to_owned());
        }
    }
    assert_eq!(
        seen_tags,
        BTreeSet::from([
            "field_hq".to_owned(),
            "national_high_command".to_owned(),
            "theater_branch_command".to_owned(),
        ])
    );

    // Verify HexId JSON Schema integer 0..=4294967295.
    let hex_id_schema = discovered_defs
        .get("HexId")
        .expect("HexId must appear in generated $defs");
    assert_eq!(
        hex_id_schema.get("type").and_then(Value::as_str),
        Some("integer")
    );
    assert_eq!(
        hex_id_schema.get("minimum").and_then(Value::as_u64),
        Some(0)
    );
    assert_eq!(
        hex_id_schema.get("maximum").and_then(Value::as_u64),
        Some(u64::from(u32::MAX))
    );

    // Verify MaterialId regex ^[a-z][a-z0-9_]{0,31}$ and domain slug IDs ^[a-z][a-z0-9_-]{0,63}$.
    let material_id_schema =
        serde_json::to_value(schemars::schema_for!(scenario_schema::MaterialId))
            .expect("serialize MaterialId schema");
    assert_eq!(
        material_id_schema.get("type").and_then(Value::as_str),
        Some("string")
    );
    assert_eq!(
        material_id_schema.get("pattern").and_then(Value::as_str),
        Some("^[a-z][a-z0-9_]{0,31}$")
    );
    let power_economy_schema = discovered_defs
        .get("PowerEconomyView")
        .expect("PowerEconomyView must appear in $defs");
    assert_eq!(
        power_economy_schema
            .pointer("/properties/materials/propertyNames/pattern")
            .and_then(Value::as_str),
        Some("^[a-z][a-z0-9_]{0,31}$")
    );

    for slug_type in ["WeatherZoneId", "SeaZoneId", "AttachmentId"] {
        let id_schema = discovered_defs
            .get(slug_type)
            .unwrap_or_else(|| panic!("{slug_type} must appear in $defs"));
        assert_eq!(
            id_schema.get("type").and_then(Value::as_str),
            Some("string")
        );
        assert_eq!(
            id_schema.get("pattern").and_then(Value::as_str),
            Some("^[a-z][a-z0-9_-]{0,63}$")
        );
    }
}

/// Verifies Cut 3 TS aliases (`HexId = number`, promoted slug IDs = `string`), zero `bigint`,
/// ESM `.js` imports, `PROTOCOL_ABI_VERSION` framing, and zero mutations to `crates/fog_of_war` (`INV-5`).
#[test]
fn cut3_ts_exports_aliases_zero_bigint_and_zero_fog_of_war_mutations() {
    assert_eq!(
        FowView::output_path().as_deref(),
        Some(Path::new("FowView.ts"))
    );
    assert_eq!(
        TheaterFowSlice::output_path().as_deref(),
        Some(Path::new("TheaterFowSlice.ts"))
    );
    assert_eq!(
        RenderSlice::output_path().as_deref(),
        Some(Path::new("RenderSlice.ts"))
    );
    assert_eq!(
        ObserverView::output_path().as_deref(),
        Some(Path::new("ObserverView.ts"))
    );
    assert_eq!(
        TurnEventLog::output_path().as_deref(),
        Some(Path::new("TurnEventLog.ts"))
    );
    assert_eq!(
        CombatReport::output_path().as_deref(),
        Some(Path::new("CombatReport.ts"))
    );
    assert_eq!(
        CombatReportLog::output_path().as_deref(),
        Some(Path::new("CombatReportLog.ts"))
    );

    let generated = generate_in_memory().expect("in-memory codegen must succeed");
    assert_eq!(
        generated.protocol_abi_version,
        compute_expected_protocol_abi(&generated.canonical_hash_inputs)
    );
    validate_no_bigint_in_ts_files(&generated.files).expect("Cut 3 TS bundle must be bigint-free");
    assert_ts_bundle_hygiene(&generated.files, EXPECTED_CUT3_TS_DTO_TYPES);

    let hex_id_ts = std::str::from_utf8(&generated.files["ts/HexId.ts"]).expect("UTF-8");
    assert!(
        hex_id_ts.contains("export type HexId = number;"),
        "HexId.ts must export number alias, got:\n{hex_id_ts}"
    );
    for id_type in ["MaterialId", "WeatherZoneId", "SeaZoneId", "AttachmentId"] {
        let ts_path = format!("ts/{id_type}.ts");
        let ts_source = std::str::from_utf8(&generated.files[&ts_path]).expect("UTF-8");
        assert!(
            ts_source.contains(&format!("export type {id_type} = string;")),
            "{ts_path} must export string alias, got:\n{ts_source}"
        );
    }

    let root_directory = workspace_root().expect("resolve workspace root");
    let fog_of_war_directory = root_directory.join("crates").join("fog_of_war");
    let before_snapshot = snapshot_directory_hashes(&fog_of_war_directory);

    let temporary_directory = TempDir::new("fog-of-war-codegen");
    let generated_directory = temporary_directory.path().join("generated");
    write_generated(&generated_directory).expect("write_generated to temporary directory succeeds");
    let drift_report =
        check_generated(&generated_directory).expect("check_generated after write succeeds");
    assert!(
        drift_report.is_clean(),
        "freshly written Cut 3 codegen output must pass drift check cleanly: {drift_report:?}"
    );

    let after_snapshot = snapshot_directory_hashes(&fog_of_war_directory);
    assert_eq!(
        before_snapshot, after_snapshot,
        "running xtask codegen must not mutate crates/fog_of_war"
    );
    assert!(!fog_of_war_directory.join("bindings").exists());
}

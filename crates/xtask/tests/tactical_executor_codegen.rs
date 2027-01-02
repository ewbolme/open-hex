//! Cut 5 (`tactical_executor`) codegen tests for `crates/xtask`: exact 21-root-DTO transitive
//! closure (128 TS DTOs), Draft 2020-12 strict objects (including all nine parameterless
//! `EngineTransportRequest`/`Response` variants), `MatchSeedHex` regex/TS alias, zero `bigint`,
//! ESM `.js` imports, dual Rust/TS `PROTOCOL_ABI_VERSION` sync, single-file sibling `.rs`
//! preservation, directory vs regular-file safety, dual-target pre-validation, hash exclusion,
//! symmetric 4-case `--out-dir`/`--rust-abi-file` CLI matrix, and Windows NTFS junction / Unix
//! symlink rejection (`G-1`, `INV-5`, `INV-6`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{
    TempDir, assert_strict_object_schemas_recursive, assert_ts_bundle_hygiene,
    compute_expected_protocol_abi, snapshot_directory_hashes, ts_type_closure,
};
use serde_json::Value;
use tactical_executor::{
    AirDirectivePlan, EngineTransportRequest, EngineTransportResponse, NavalMissionPlan,
    OperationalPlan, PROTOCOL_ABI_VERSION, Stage2aDeltaSummary, TacticalExecuteRequest,
    TacticalExecuteResponse, TheaterPlanBundle,
};
use ts_rs::TS;
use xtask::{
    DriftKind, XtaskError, check_generated, check_rust_protocol_abi, default_rust_abi_file,
    generate_in_memory, validate_no_bigint_in_ts_files, workspace_root, write_generated,
    write_rust_protocol_abi,
};

/// Resolves the compiled `xtask` CLI binary path.
fn xtask_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xtask"))
}

/// Exact 21 root JSON Schema files expected in Cut 5 (`G-1`, `INV-5`).
const EXPECTED_CUT5_SCHEMA_FILES: &[&str] = &[
    // Cut 1-3 root schemas (12)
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
    // Cut 5 net-new root schemas (9)
    "schemas/AirDirectivePlan.schema.json",
    "schemas/EngineTransportRequest.schema.json",
    "schemas/EngineTransportResponse.schema.json",
    "schemas/NavalMissionPlan.schema.json",
    "schemas/OperationalPlan.schema.json",
    "schemas/Stage2aDeltaSummary.schema.json",
    "schemas/TacticalExecuteRequest.schema.json",
    "schemas/TacticalExecuteResponse.schema.json",
    "schemas/TheaterPlanBundle.schema.json",
];

/// Exact 128-type TypeScript DTO transitive closure of the 21 Cut 5 root wire DTOs (`INV-5`).
const EXPECTED_CUT5_TS_DTO_TYPES: &[&str] = &[
    // Cut 1-3 closure (98)
    "ActiveAirDirectiveKind",
    "ActiveAirDirectiveView",
    "ActiveConvoyMissionKind",
    "AirDirectiveKind",
    "AirWingId",
    "AssetManifest",
    "AssetVersion",
    "AtlasDef",
    "AttachmentId",
    "CampaignAction",
    "CombatDomain",
    "CombatParticipantRef",
    "CombatReport",
    "CombatReportLog",
    "CombatSupportView",
    "CommandNodeId",
    "CommandNodeKind",
    "CommandNodeState",
    "CommandNodeSummary",
    "CommandableEntityRef",
    "ConvoyMissionAssignment",
    "ConvoyMissionKind",
    "ConvoyRouteId",
    "DecisionOptionId",
    "DetailedAirWingView",
    "DetailedGroundUnitView",
    "DetailedPortShipView",
    "DetailedShipView",
    "DetailedTaskForceView",
    "DigestHex",
    "DomainEvent",
    "EconomyAction",
    "EventId",
    "FieldHqView",
    "FilteredDomainEvent",
    "FixedAttachmentView",
    "FowDiplomacyView",
    "FowEconomyView",
    "FowHexView",
    "FowView",
    "GroundAction",
    "GroundUnitLocationView",
    "HexCoord",
    "HexId",
    "HexRect",
    "HexVisibility",
    "InitialAlignment",
    "MajorPowerId",
    "MajorPowerPublicView",
    "MaterialId",
    "MemoryBankKind",
    "MemoryEnvelope",
    "MinorNationId",
    "MinorNationPublicView",
    "NationId",
    "NavalAirAction",
    "ObserverView",
    "PlayableSide",
    "PowerEconomyView",
    "PowerRoleTopology",
    "ProductionQueueItemView",
    "RefitEntityRef",
    "RenderCommandLinkView",
    "RenderConvoyRouteView",
    "RenderHexTile",
    "RenderSlice",
    "RenderSliceChunk",
    "RoleArchetype",
    "RoleBindingDef",
    "RoleCommandNodeKind",
    "RoleId",
    "RoleTopology",
    "SafeI64",
    "SeaZoneId",
    "ShipId",
    "SideId",
    "SpottedAirWingView",
    "SpottedFieldHqView",
    "SpottedGroundUnitView",
    "SpottedPortShipView",
    "SpottedShipSummaryView",
    "SpottedTaskForceView",
    "SpriteRef",
    "StaffStageDef",
    "StaffStagePhase",
    "StageId",
    "TaskForceId",
    "TechTrackId",
    "TerrainType",
    "TheaterFowSlice",
    "TurnAction",
    "TurnEventEntry",
    "TurnEventLog",
    "UnitId",
    "UnitTypeId",
    "VeterancyTier",
    "WeatherState",
    "WeatherZoneId",
    // Cut 5 promoted fog_of_war types (4)
    "FowErrorCode",
    "TurnExecutionStage",
    "ValidationError",
    "ValidationErrorCode",
    // Cut 5 net-new tactical_executor DTOs (26)
    "AirDirectivePlan",
    "AirWingObjective",
    "ApplyActionWireResult",
    "DegradedObjectiveNote",
    "DegradedObjectiveReason",
    "EndTurnWireResult",
    "EngineStateSummary",
    "EngineTransportError",
    "EngineTransportErrorCode",
    "EngineTransportRequest",
    "EngineTransportResponse",
    "FallbackPolicyMode",
    "GroundObjective",
    "MatchSeedHex",
    "NavalMissionPlan",
    "NavalObjective",
    "OperationalPlan",
    "OperationalPosture",
    "ScenarioLoadSource",
    "Stage2aDeltaSummary",
    "TacticalDomain",
    "TacticalExecuteRequest",
    "TacticalExecuteResponse",
    "TacticalHaltCode",
    "TacticalHaltError",
    "TheaterPlanBundle",
];

/// RAII guard removing a temporary Windows NTFS junction on drop.
#[cfg(windows)]
struct JunctionGuard(PathBuf);

#[cfg(windows)]
impl Drop for JunctionGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

/// Creates a Windows NTFS directory junction with RAII cleanup on drop.
#[cfg(windows)]
fn create_windows_junction(link_path: &Path, target_directory: &Path) -> JunctionGuard {
    let status = Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &link_path.to_string_lossy(),
            &target_directory.to_string_lossy(),
        ])
        .status()
        .expect("spawn cmd mklink /J");
    assert!(
        status.success(),
        "mklink /J {} -> {} must succeed",
        link_path.display(),
        target_directory.display()
    );
    JunctionGuard(link_path.to_path_buf())
}

/// Verifies `generate_in_memory()` emits the 21 root JSON Schemas of Cut 5, whose TS transitive
/// closure is exactly 128 types, one `index.ts` export for every generated type and no other, and
/// excludes `protocol_abi.rs` from `canonical_hash_inputs` (`G-1`, `INV-5`).
#[test]
fn generate_in_memory_emits_exact_twenty_one_root_dto_closure_and_excludes_rust_abi() {
    let generated = generate_in_memory().expect("in-memory codegen must succeed");

    for schema_path in EXPECTED_CUT5_SCHEMA_FILES {
        assert!(
            generated.canonical_hash_inputs.contains_key(*schema_path),
            "missing Cut 5 schema {schema_path}"
        );
    }
    let expected_types: BTreeSet<String> = EXPECTED_CUT5_TS_DTO_TYPES
        .iter()
        .map(|type_name| (*type_name).to_owned())
        .collect();
    assert_eq!(
        ts_type_closure(&generated.files, EXPECTED_CUT5_SCHEMA_FILES),
        expected_types,
        "the 21 Cut 5 root DTOs must reach exactly their 128 TypeScript types"
    );
    assert!(
        !generated
            .canonical_hash_inputs
            .keys()
            .any(|key| key.contains("protocol_abi")),
        "protocol_abi.ts and protocol_abi.rs must stay excluded from canonical_hash_inputs"
    );

    assert_eq!(
        generated.protocol_abi_version,
        compute_expected_protocol_abi(&generated.canonical_hash_inputs)
    );

    let index_source =
        std::str::from_utf8(&generated.files["ts/index.ts"]).expect("index.ts UTF-8");
    let mut expected_index_lines: BTreeSet<String> = generated
        .canonical_hash_inputs
        .keys()
        .filter_map(|path| path.strip_prefix("ts/")?.strip_suffix(".ts"))
        .map(|type_name| format!("export type {{ {type_name} }} from \"./{type_name}.js\";"))
        .collect();
    expected_index_lines
        .insert("export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";".to_owned());
    let actual_index_lines: BTreeSet<String> =
        index_source.lines().map(ToOwned::to_owned).collect();
    assert_eq!(actual_index_lines, expected_index_lines);
    assert_eq!(index_source.lines().count(), expected_index_lines.len());
}

/// Verifies all 21 JSON Schemas enforce Draft 2020-12 strict objects (including all nine
/// parameterless `EngineTransportRequest`/`Response` variants), `MatchSeedHex` regex `^[0-9a-f]{16}$`,
/// zero `bigint`, ESM `.js` imports, and `ts-rs` output paths (`G-1`, `INV-5`).
#[test]
fn cut5_schemas_and_ts_enforce_strict_objects_empty_variants_match_seed_and_zero_bigint() {
    for (actual_path, expected_name) in [
        (OperationalPlan::output_path(), "OperationalPlan.ts"),
        (AirDirectivePlan::output_path(), "AirDirectivePlan.ts"),
        (NavalMissionPlan::output_path(), "NavalMissionPlan.ts"),
        (TheaterPlanBundle::output_path(), "TheaterPlanBundle.ts"),
        (Stage2aDeltaSummary::output_path(), "Stage2aDeltaSummary.ts"),
        (
            TacticalExecuteRequest::output_path(),
            "TacticalExecuteRequest.ts",
        ),
        (
            TacticalExecuteResponse::output_path(),
            "TacticalExecuteResponse.ts",
        ),
        (
            EngineTransportRequest::output_path(),
            "EngineTransportRequest.ts",
        ),
        (
            EngineTransportResponse::output_path(),
            "EngineTransportResponse.ts",
        ),
    ] {
        assert_eq!(actual_path.as_deref(), Some(Path::new(expected_name)));
    }

    let generated = generate_in_memory().expect("in-memory codegen must succeed");
    validate_no_bigint_in_ts_files(&generated.files).expect("Cut 5 TS bundle must be bigint-free");
    assert_ts_bundle_hygiene(&generated.files, EXPECTED_CUT5_TS_DTO_TYPES);

    let match_seed_ts = std::str::from_utf8(&generated.files["ts/MatchSeedHex.ts"]).expect("UTF-8");
    assert!(
        match_seed_ts.contains("export type MatchSeedHex = string;"),
        "MatchSeedHex.ts must export string alias, got:\n{match_seed_ts}"
    );

    let mut discovered_defs: BTreeMap<String, Value> = BTreeMap::new();
    for schema_path in EXPECTED_CUT5_SCHEMA_FILES {
        let schema_bytes = generated
            .files
            .get(*schema_path)
            .unwrap_or_else(|| panic!("missing Cut 5 schema {schema_path}"));
        let schema_json: Value =
            serde_json::from_slice(schema_bytes).expect("valid JSON Schema document");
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

    let match_seed_schema = discovered_defs
        .get("MatchSeedHex")
        .expect("MatchSeedHex must exist in generated $defs");
    assert_eq!(
        match_seed_schema.get("type").and_then(Value::as_str),
        Some("string")
    );
    assert_eq!(
        match_seed_schema.get("pattern").and_then(Value::as_str),
        Some("^[0-9a-f]{16}$")
    );

    // Verify all 7 parameterless EngineTransportRequest variants + 2 EngineTransportResponse variants
    // emit `additionalProperties: false`.
    let request_schema: Value =
        serde_json::from_slice(&generated.files["schemas/EngineTransportRequest.schema.json"])
            .expect("request schema");
    let request_branches = request_schema
        .get("oneOf")
        .and_then(Value::as_array)
        .expect("EngineTransportRequest must emit oneOf");
    assert_eq!(request_branches.len(), 14);
    for branch in request_branches {
        assert_eq!(
            branch.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "EngineTransportRequest variant must enforce additionalProperties: false: {branch}"
        );
    }

    let response_schema: Value =
        serde_json::from_slice(&generated.files["schemas/EngineTransportResponse.schema.json"])
            .expect("response schema");
    let response_branches = response_schema
        .get("oneOf")
        .and_then(Value::as_array)
        .expect("EngineTransportResponse must emit oneOf");
    assert_eq!(response_branches.len(), 14);
    for branch in response_branches {
        assert_eq!(
            branch.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "EngineTransportResponse variant must enforce additionalProperties: false: {branch}"
        );
    }
}

/// Verifies workspace `crates/tactical_executor/src/protocol_abi.rs` syncs with `xtask` and
/// writing both targets in isolation leaves upstream Cut 1–4 crates untouched (`G-1`, `INV-6`).
#[test]
fn workspace_rust_protocol_abi_matches_xtask_without_mutating_upstream_crates() {
    let generated = generate_in_memory().expect("in-memory codegen");
    let expected_abi = &generated.protocol_abi_version;

    let workspace_abi_file = default_rust_abi_file().expect("resolve default rust abi file");
    assert!(
        workspace_abi_file.ends_with(
            Path::new("crates")
                .join("tactical_executor")
                .join("src")
                .join("protocol_abi.rs")
        ),
        "unexpected default_rust_abi_file: {}",
        workspace_abi_file.display()
    );
    assert_eq!(
        PROTOCOL_ABI_VERSION,
        expected_abi.as_str(),
        "compiled tactical_executor::PROTOCOL_ABI_VERSION must match xtask PROTOCOL_ABI_VERSION"
    );
    let workspace_rust_drift =
        check_rust_protocol_abi(&workspace_abi_file).expect("check workspace protocol_abi.rs");
    assert!(
        workspace_rust_drift.is_clean(),
        "workspace crates/tactical_executor/src/protocol_abi.rs must be clean: {workspace_rust_drift:?}"
    );

    let root = workspace_root().expect("workspace root");
    let upstream_crates = [
        "scenario_schema",
        "sim_core",
        "fog_of_war",
        "ground_and_supply",
    ];
    let before_snapshots: Vec<_> = upstream_crates
        .iter()
        .map(|name| snapshot_directory_hashes(&root.join("crates").join(name)))
        .collect();
    let temporary_directory = TempDir::new("upstream-immutability");
    let output_directory = temporary_directory.path().join("generated");
    let custom_abi = temporary_directory.path().join("protocol_abi.rs");
    write_generated(&output_directory).expect("write_generated to temp");
    write_rust_protocol_abi(&custom_abi).expect("write_rust_protocol_abi to temp");
    for (name, before) in upstream_crates.iter().zip(before_snapshots) {
        let after = snapshot_directory_hashes(&root.join("crates").join(name));
        assert_eq!(before, after, "codegen must never mutate crates/{name}");
    }
}

/// Verifies `write_rust_protocol_abi` and `check_rust_protocol_abi` preserve sibling `.rs` files,
/// detect missing/CRLF/modified drift, and reject directory, regular-file parent, missing parent,
/// and trailing-`.` non-regular targets (`G-1`, `INV-5`).
#[test]
fn rust_protocol_abi_write_and_check_preserve_siblings_detect_drift_and_reject_invalid_paths() {
    let generated = generate_in_memory().expect("in-memory codegen");
    let expected_abi = &generated.protocol_abi_version;

    let temporary_directory = TempDir::new("rust-abi-sync");
    let sibling_rs = temporary_directory.path().join("sibling.rs");
    fs::write(&sibling_rs, b"pub const SIBLING: u32 = 42;\n").expect("write sibling.rs");
    let custom_abi = temporary_directory.path().join("protocol_abi.rs");

    let missing_report = check_rust_protocol_abi(&custom_abi).expect("check missing file");
    assert!(!missing_report.is_clean());
    assert!(
        missing_report
            .items
            .iter()
            .any(|item| item.kind == DriftKind::Missing)
    );

    let write_report = write_rust_protocol_abi(&custom_abi).expect("write custom protocol_abi.rs");
    assert_eq!(write_report.protocol_abi_version, *expected_abi);
    assert!(write_report.pruned_entries.is_empty());
    assert_eq!(
        fs::read(&sibling_rs).expect("sibling.rs untouched"),
        b"pub const SIBLING: u32 = 42;\n"
    );
    let written_bytes = fs::read(&custom_abi).expect("read written protocol_abi.rs");
    assert!(!written_bytes.contains(&b'\r') && written_bytes.ends_with(b"\n"));
    let written_text = std::str::from_utf8(&written_bytes).expect("UTF-8");
    assert!(written_text.contains(expected_abi));
    assert!(
        check_rust_protocol_abi(&custom_abi)
            .expect("check clean written file")
            .is_clean()
    );

    // CRLF and modified content drift detection.
    fs::write(&custom_abi, written_text.replace('\n', "\r\n")).expect("write CRLF drift");
    assert!(
        check_rust_protocol_abi(&custom_abi)
            .expect("check CRLF")
            .has_crlf_drift()
    );
    fs::write(
        &custom_abi,
        format!(
            "pub const PROTOCOL_ABI_VERSION: &str = \"{}\";\n",
            "0".repeat(64)
        ),
    )
    .expect("write modified drift");
    let modified_report = check_rust_protocol_abi(&custom_abi).expect("check modified");
    assert!(!modified_report.is_clean() && !modified_report.has_crlf_drift());

    // Directory at target path, trailing-`.` directory path, regular-file parent, and missing parent.
    let directory_as_file = temporary_directory.path().join("dir_target.rs");
    fs::create_dir_all(&directory_as_file).expect("create dir at target path");
    assert!(write_rust_protocol_abi(&directory_as_file).is_err());
    assert!(directory_as_file.is_dir());
    let directory_check_failed = match check_rust_protocol_abi(&directory_as_file) {
        Err(_) => true,
        Ok(report) => !report.is_clean(),
    };
    assert!(directory_check_failed);

    let trailing_dot_directory = directory_as_file.join(".");
    assert!(write_rust_protocol_abi(&trailing_dot_directory).is_err());
    assert!(match check_rust_protocol_abi(&trailing_dot_directory) {
        Err(_) => true,
        Ok(report) => !report.is_clean(),
    });

    let regular_file_as_parent = temporary_directory.path().join("not_a_dir");
    fs::write(&regular_file_as_parent, b"regular file\n").expect("write regular file");
    let child_under_file = regular_file_as_parent.join("protocol_abi.rs");
    assert!(write_rust_protocol_abi(&child_under_file).is_err());
    assert!(check_rust_protocol_abi(&child_under_file).is_err());

    let missing_parent_target = temporary_directory
        .path()
        .join("nonexistent_parent")
        .join("protocol_abi.rs");
    assert!(write_rust_protocol_abi(&missing_parent_target).is_err());
    assert!(check_rust_protocol_abi(&missing_parent_target).is_err());
}

/// Verifies the symmetric 4-case `--out-dir`/`--rust-abi-file` CLI matrix (including drifted
/// `--out-dir` paired with clean `--rust-abi-file`) and drift stderr diagnostics (`G-1`, `INV-5`).
#[test]
fn cli_enforces_symmetric_four_case_flag_matrix() {
    let temporary_directory = TempDir::new("cli-matrix");
    let output_directory = temporary_directory.path().join("generated");
    let custom_abi = temporary_directory.path().join("protocol_abi.rs");

    // Case 1 (`--out-dir` only): writes `output_directory`, skips Rust ABI file.
    let out_only_codegen = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&output_directory)
        .output()
        .expect("run codegen --out-dir");
    assert!(out_only_codegen.status.success());
    assert!(!custom_abi.exists());
    assert!(
        Command::new(xtask_bin())
            .args(["check", "--out-dir"])
            .arg(&output_directory)
            .output()
            .expect("run check --out-dir")
            .status
            .success()
    );

    // Case 2 (both flags): writes and checks both targets; drifted `--out-dir` + clean `--rust-abi-file` fails.
    assert!(
        Command::new(xtask_bin())
            .args(["codegen", "--out-dir"])
            .arg(&output_directory)
            .arg("--rust-abi-file")
            .arg(&custom_abi)
            .output()
            .expect("run codegen both flags")
            .status
            .success()
    );
    assert!(custom_abi.is_file());
    assert!(
        check_generated(&output_directory)
            .expect("check out")
            .is_clean()
    );
    assert!(
        Command::new(xtask_bin())
            .args(["check", "--out-dir"])
            .arg(&output_directory)
            .arg("--rust-abi-file")
            .arg(&custom_abi)
            .output()
            .expect("run clean check both flags")
            .status
            .success()
    );

    let ts_abi_path = output_directory.join("ts").join("protocol_abi.ts");
    let saved_ts_abi = fs::read(&ts_abi_path).expect("read clean protocol_abi.ts");
    fs::write(
        &ts_abi_path,
        b"export const PROTOCOL_ABI_VERSION = 'drifted';\n",
    )
    .expect("drift ts abi");
    let drifted_out_both_check = Command::new(xtask_bin())
        .args(["check", "--out-dir"])
        .arg(&output_directory)
        .arg("--rust-abi-file")
        .arg(&custom_abi)
        .output()
        .expect("run check with drifted out-dir and clean rust-abi-file");
    assert!(!drifted_out_both_check.status.success());
    fs::write(&ts_abi_path, &saved_ts_abi).expect("restore clean protocol_abi.ts");

    // Case 3 (`--rust-abi-file` only on `check`): clean passes; drifted fails with diagnostic stderr.
    assert!(
        Command::new(xtask_bin())
            .args(["check", "--rust-abi-file"])
            .arg(&custom_abi)
            .output()
            .expect("run clean check --rust-abi-file")
            .status
            .success()
    );
    let saved_abi_bytes = fs::read(&custom_abi).expect("read clean abi");
    fs::write(
        &custom_abi,
        b"pub const PROTOCOL_ABI_VERSION: &str = \"drifted\";\n",
    )
    .expect("drift custom abi");
    let rust_only_check_drifted = Command::new(xtask_bin())
        .args(["check", "--rust-abi-file"])
        .arg(&custom_abi)
        .output()
        .expect("run drifted check --rust-abi-file");
    assert!(!rust_only_check_drifted.status.success());
    let drift_stderr = String::from_utf8_lossy(&rust_only_check_drifted.stderr);
    assert!(drift_stderr.contains("protocol_abi.rs") && drift_stderr.contains("codegen"));
    fs::write(&custom_abi, &saved_abi_bytes).expect("restore clean abi");

    // Case 4 (neither flag on `check`): verifies both default workspace targets cleanly.
    let default_check = Command::new(xtask_bin())
        .arg("check")
        .output()
        .expect("run default xtask check");
    assert!(
        default_check.status.success(),
        "default xtask check failed: {}",
        String::from_utf8_lossy(&default_check.stderr)
    );
}

/// Verifies `xtask codegen` pre-validates BOTH `--out-dir` and `--rust-abi-file` before mutating
/// either target in both failure directions (preventing split-brain writes) (`G-1`, `INV-5`).
#[test]
fn cli_dual_target_pre_validation_aborts_before_mutating_either_target() {
    let temporary_directory = TempDir::new("cli-dual-prevalidate");

    // Direction 1: bad `--rust-abi-file` (directory) + valid non-existent `--out-dir` -> `out_dir` untouched.
    let fresh_output_directory = temporary_directory.path().join("must_not_be_created");
    let bad_abi_directory = temporary_directory.path().join("bad_abi_directory.rs");
    fs::create_dir_all(&bad_abi_directory).expect("create bad abi directory");
    let bad_rust_fail = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&fresh_output_directory)
        .arg("--rust-abi-file")
        .arg(&bad_abi_directory)
        .output()
        .expect("run dual-target pre-validation with bad rust-abi-file");
    assert!(!bad_rust_fail.status.success());
    assert!(!fresh_output_directory.exists());
    let bad_rust_stderr = String::from_utf8_lossy(&bad_rust_fail.stderr);
    assert!(
        bad_rust_stderr.contains("bad_abi_directory.rs") && !bad_rust_stderr.contains("Usage:"),
        "policy failure must report offending rust-abi-file path (not CLI usage), got:\n{bad_rust_stderr}"
    );

    // Direction 2a: bad `--out-dir` (regular file) + valid non-existent `--rust-abi-file` -> `rust_abi_file` not created.
    let bad_output_as_file = temporary_directory.path().join("out_is_regular_file");
    fs::write(&bad_output_as_file, b"not a directory\n").expect("write regular file at out_dir");
    let uncreated_abi = temporary_directory.path().join("must_not_create_abi.rs");
    let bad_out_new_fail = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&bad_output_as_file)
        .arg("--rust-abi-file")
        .arg(&uncreated_abi)
        .output()
        .expect("run reverse dual-target pre-validation (new abi)");
    assert!(!bad_out_new_fail.status.success());
    assert!(
        !uncreated_abi.exists(),
        "bad --out-dir must abort before creating --rust-abi-file"
    );
    let bad_out_stderr = String::from_utf8_lossy(&bad_out_new_fail.stderr);
    assert!(
        bad_out_stderr.contains("out_is_regular_file") && !bad_out_stderr.contains("Usage:"),
        "policy failure must report offending out-dir path (not CLI usage), got:\n{bad_out_stderr}"
    );

    // Direction 2b: bad `--out-dir` (regular file) + pre-existing sentinel `--rust-abi-file` -> sentinel untouched.
    let sentinel_abi = temporary_directory.path().join("sentinel_abi.rs");
    fs::write(&sentinel_abi, b"// preserve sentinel\n").expect("write sentinel abi");
    let bad_out_sentinel_fail = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&bad_output_as_file)
        .arg("--rust-abi-file")
        .arg(&sentinel_abi)
        .output()
        .expect("run reverse dual-target pre-validation (sentinel abi)");
    assert!(!bad_out_sentinel_fail.status.success());
    assert_eq!(
        fs::read(&sentinel_abi).expect("sentinel preserved"),
        b"// preserve sentinel\n",
        "bad --out-dir must abort before overwriting existing --rust-abi-file"
    );
}

/// Verifies Windows NTFS junctions on `rust_abi_file`, trailing-`.` junction paths, parent
/// directories, and `out_dir/ts` reverse dual-target pre-validation are rejected cleanly without
/// mutating external target files (`INV-5`).
#[cfg(windows)]
#[test]
fn windows_rust_protocol_abi_rejects_ntfs_junction_parent_and_target_without_mutating_targets() {
    let temporary_directory = TempDir::new("win-rust-abi-junction");
    let external_directory = temporary_directory.path().join("external_target");
    fs::create_dir_all(&external_directory).expect("create external target");
    let sentinel = external_directory.join("protocol_abi.rs");
    fs::write(&sentinel, b"// keep external file untouched\n").expect("write sentinel");

    let junction_parent = temporary_directory.path().join("linked_src");
    let _parent_guard = create_windows_junction(&junction_parent, &external_directory);
    let abi_under_junction = junction_parent.join("protocol_abi.rs");
    assert!(matches!(
        write_rust_protocol_abi(&abi_under_junction),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        check_rust_protocol_abi(&abi_under_junction),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert_eq!(
        fs::read(&sentinel).expect("sentinel preserved"),
        b"// keep external file untouched\n"
    );

    let abi_as_junction = temporary_directory.path().join("protocol_abi_junction.rs");
    let _target_guard = create_windows_junction(&abi_as_junction, &external_directory);
    assert!(matches!(
        write_rust_protocol_abi(&abi_as_junction),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        check_rust_protocol_abi(&abi_as_junction),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        write_rust_protocol_abi(&abi_as_junction.join(".")),
        Err(XtaskError::SymlinkRejected { .. })
    ));

    let untouched_output_directory = temporary_directory.path().join("untouched_out");
    let cli_fail = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&untouched_output_directory)
        .arg("--rust-abi-file")
        .arg(&abi_as_junction)
        .output()
        .expect("run CLI against junction rust-abi-file");
    assert!(!cli_fail.status.success());
    assert!(!untouched_output_directory.exists());

    // Reverse dual-target pre-validation: junction at `out_dir/ts` must abort before touching `--rust-abi-file`.
    let junctioned_output_directory = temporary_directory.path().join("junctioned_out");
    fs::create_dir_all(&junctioned_output_directory).expect("create out_dir");
    let _ts_junction_guard =
        create_windows_junction(&junctioned_output_directory.join("ts"), &external_directory);
    let untouched_abi = temporary_directory.path().join("reverse_untouched_abi.rs");
    let reverse_fail = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&junctioned_output_directory)
        .arg("--rust-abi-file")
        .arg(&untouched_abi)
        .output()
        .expect("run reverse CLI against junctioned out_dir/ts");
    assert!(!reverse_fail.status.success());
    assert!(!untouched_abi.exists());
}

/// Verifies Unix symbolic links on `rust_abi_file`, trailing-`.` symlinks, parent directories, and
/// `out_dir/ts` reverse dual-target pre-validation are rejected cleanly (`INV-5`).
#[cfg(unix)]
#[test]
fn unix_rust_protocol_abi_rejects_symlink_parent_and_target_without_mutating_targets() {
    let temporary_directory = TempDir::new("unix-rust-abi-symlink");
    let external_directory = temporary_directory.path().join("external_target");
    fs::create_dir_all(&external_directory).expect("create external target");
    let sentinel = external_directory.join("protocol_abi.rs");
    fs::write(&sentinel, b"// keep external file untouched\n").expect("write sentinel");

    let symlink_parent = temporary_directory.path().join("linked_src");
    std::os::unix::fs::symlink(&external_directory, &symlink_parent)
        .expect("create parent symlink");
    let abi_under_link = symlink_parent.join("protocol_abi.rs");
    assert!(matches!(
        write_rust_protocol_abi(&abi_under_link),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        check_rust_protocol_abi(&abi_under_link),
        Err(XtaskError::SymlinkRejected { .. })
    ));

    let file_symlink = temporary_directory.path().join("protocol_abi_link.rs");
    std::os::unix::fs::symlink(&sentinel, &file_symlink).expect("create file symlink");
    assert!(matches!(
        write_rust_protocol_abi(&file_symlink),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        check_rust_protocol_abi(&file_symlink),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert_eq!(
        fs::read(&sentinel).expect("sentinel preserved"),
        b"// keep external file untouched\n"
    );

    let symlinked_output_directory = temporary_directory.path().join("symlinked_out");
    fs::create_dir_all(&symlinked_output_directory).expect("create out_dir");
    std::os::unix::fs::symlink(&external_directory, symlinked_output_directory.join("ts"))
        .expect("create ts symlink");
    let untouched_abi = temporary_directory.path().join("reverse_untouched_abi.rs");
    let reverse_fail = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&symlinked_output_directory)
        .arg("--rust-abi-file")
        .arg(&untouched_abi)
        .output()
        .expect("run reverse CLI against symlinked out_dir/ts");
    assert!(!reverse_fail.status.success());
    assert!(!untouched_abi.exists());
}

/// Verifies `check_generated` and `check_all_targets` accept a regular `out_dir` and reject a linked `out_dir` (`INV-5`).
#[cfg(any(windows, unix))]
fn assert_check_rejects_linked_out_dir_and_accepts_regular(
    regular_output_directory: &Path,
    linked_output_directory: &Path,
    rust_abi_file: &Path,
) {
    let generated_report =
        check_generated(regular_output_directory).expect("regular out_dir check succeeds");
    assert!(generated_report.is_clean());
    let (all_output_report, all_rust_report) =
        xtask::check_all_targets(regular_output_directory, Some(rust_abi_file))
            .expect("regular out_dir check_all_targets succeeds");
    assert!(all_output_report.is_clean());
    assert!(all_rust_report.expect("rust ABI report present").is_clean());

    assert!(matches!(
        check_generated(linked_output_directory),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        check_generated(&linked_output_directory.join(".")),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        xtask::check_all_targets(linked_output_directory, None),
        Err(XtaskError::SymlinkRejected { .. })
    ));
    assert!(matches!(
        xtask::check_all_targets(linked_output_directory, Some(rust_abi_file)),
        Err(XtaskError::SymlinkRejected { .. })
    ));
}

/// Verifies `check_generated` and `check_all_targets` reject a Windows NTFS junction `out_dir` while accepting a regular directory (`G-1`, `INV-5`).
#[cfg(windows)]
#[test]
fn windows_check_generated_and_check_all_targets_reject_junction_out_dir() {
    let temporary_directory = TempDir::new("win-check-junction-out-dir");
    let regular_output_directory = temporary_directory.path().join("regular_generated");
    let rust_abi_file = temporary_directory.path().join("protocol_abi.rs");
    write_generated(&regular_output_directory).expect("write valid generated protocol types");
    write_rust_protocol_abi(&rust_abi_file).expect("write valid rust protocol abi");

    let junction_output_directory = temporary_directory.path().join("junction_generated");
    let _junction_guard =
        create_windows_junction(&junction_output_directory, &regular_output_directory);
    assert_check_rejects_linked_out_dir_and_accepts_regular(
        &regular_output_directory,
        &junction_output_directory,
        &rust_abi_file,
    );
}

/// Verifies `check_generated` and `check_all_targets` reject a Unix symlink `out_dir` while accepting a regular directory (`G-1`, `INV-5`).
#[cfg(unix)]
#[test]
fn unix_check_generated_and_check_all_targets_reject_symlink_out_dir() {
    let temporary_directory = TempDir::new("unix-check-symlink-out-dir");
    let regular_output_directory = temporary_directory.path().join("regular_generated");
    let rust_abi_file = temporary_directory.path().join("protocol_abi.rs");
    write_generated(&regular_output_directory).expect("write valid generated protocol types");
    write_rust_protocol_abi(&rust_abi_file).expect("write valid rust protocol abi");

    let symlink_output_directory = temporary_directory.path().join("symlink_generated");
    std::os::unix::fs::symlink(&regular_output_directory, &symlink_output_directory)
        .expect("create out_dir symlink");
    assert_check_rejects_linked_out_dir_and_accepts_regular(
        &regular_output_directory,
        &symlink_output_directory,
        &rust_abi_file,
    );
}

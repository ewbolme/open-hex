use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use scenario_schema::{AssetManifest, AssetVersion, AtlasDef, SpriteRef};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use xtask::{
    DriftKind, PROTOCOL_ABI_DOMAIN, XtaskError, check_generated, default_out_dir,
    generate_in_memory, normalize_lf, workspace_root, write_generated,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("open-hex-xtask-{label}-{pid}-{id}"));
        if path.exists() {
            fs::remove_dir_all(&path).expect("clean pre-existing test temp dir");
        }
        fs::create_dir_all(&path).expect("create test temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(windows)]
struct JunctionGuard(PathBuf);

#[cfg(windows)]
impl Drop for JunctionGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(windows)]
fn create_windows_junction(link_path: &Path, target_dir: &Path) -> JunctionGuard {
    let status = Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &link_path.to_string_lossy(),
            &target_dir.to_string_lossy(),
        ])
        .status()
        .expect("spawn cmd mklink /J");
    assert!(
        status.success(),
        "mklink /J {} -> {} must succeed",
        link_path.display(),
        target_dir.display()
    );
    JunctionGuard(link_path.to_path_buf())
}

fn xtask_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xtask"))
}

fn lower_hex(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut hex_output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        hex_output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        hex_output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    hex_output
}

/// Recursively snapshots every regular file under `root_dir` as `(forward_slash_rel_path -> sha256_hex)`.
fn snapshot_dir_tree_hashes(root_dir: &Path) -> BTreeMap<String, String> {
    let mut snapshot = BTreeMap::new();
    let mut stack = vec![(root_dir.to_path_buf(), String::new())];

    while let Some((current_dir, rel_prefix)) = stack.pop() {
        let dir_entries = fs::read_dir(&current_dir).expect("read directory for snapshot");
        for entry_result in dir_entries {
            let entry = entry_result.expect("directory entry");
            let entry_path = entry.path();
            let entry_name = entry
                .file_name()
                .into_string()
                .expect("UTF-8 filename in crate directory");
            let rel_path = if rel_prefix.is_empty() {
                entry_name
            } else {
                format!("{rel_prefix}/{entry_name}")
            };
            let metadata = fs::symlink_metadata(&entry_path).expect("inspect snapshot entry");
            if metadata.is_dir() {
                stack.push((entry_path, rel_path));
            } else if metadata.is_file() {
                let bytes = fs::read(&entry_path).expect("read file for snapshot");
                let digest = lower_hex(&Sha256::digest(&bytes));
                snapshot.insert(rel_path, digest);
            } else {
                snapshot.insert(rel_path, "<non-file>".to_string());
            }
        }
    }

    snapshot
}

#[test]
fn protocol_abi_version_matches_independent_length_framed_sha256() {
    let bundle_a = generate_in_memory().expect("first in-memory generation succeeds");
    let bundle_b = generate_in_memory().expect("second in-memory generation succeeds");
    assert_eq!(bundle_a, bundle_b, "generation must be deterministic");

    // Verify Cut 1 canonical hash inputs remain present and protocol_abi.ts/index.ts stay excluded.
    let expected_cut1_hash_keys = [
        "schemas/AssetManifest.schema.json",
        "ts/AssetManifest.ts",
        "ts/AssetVersion.ts",
        "ts/AtlasDef.ts",
        "ts/SpriteRef.ts",
    ];
    for expected_key in expected_cut1_hash_keys {
        assert!(
            bundle_a.canonical_hash_inputs.contains_key(expected_key),
            "missing Cut 1 canonical hash input {expected_key}"
        );
    }
    assert!(
        !bundle_a
            .canonical_hash_inputs
            .contains_key("ts/protocol_abi.ts")
    );
    assert!(!bundle_a.canonical_hash_inputs.contains_key("ts/index.ts"));

    // Verify full emitted file set equals canonical_hash_inputs plus ts/index.ts and ts/protocol_abi.ts.
    assert_eq!(
        bundle_a.files.len(),
        bundle_a.canonical_hash_inputs.len() + 2
    );
    assert!(bundle_a.files.contains_key("ts/index.ts"));
    assert!(bundle_a.files.contains_key("ts/protocol_abi.ts"));
    for key in bundle_a.canonical_hash_inputs.keys() {
        assert!(bundle_a.files.contains_key(key));
    }

    // Independent manual SHA-256 framing calculation:
    // domain = b"open-hex:protocol-abi:v1\0"
    // for each sorted (rel_path, lf_bytes):
    //   u64_be(path.len()) || path || u64_be(bytes.len()) || bytes
    let sorted: BTreeMap<&str, &[u8]> = bundle_a
        .canonical_hash_inputs
        .keys()
        .map(|key| (key.as_str(), bundle_a.files[key].as_slice()))
        .collect();

    let mut hasher = Sha256::new();
    hasher.update(b"open-hex:protocol-abi:v1\0");
    assert_eq!(PROTOCOL_ABI_DOMAIN, b"open-hex:protocol-abi:v1\0");
    for (rel_path, bytes) in &sorted {
        assert!(!bytes.contains(&b'\r'), "{rel_path} must be LF-normalized");
        assert!(bytes.ends_with(b"\n"), "{rel_path} must end with LF");
        hasher.update((rel_path.len() as u64).to_be_bytes());
        hasher.update(rel_path.as_bytes());
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    let expected_abi = lower_hex(&hasher.finalize());

    assert_eq!(expected_abi.len(), 64);
    assert!(
        expected_abi
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    );
    assert_eq!(bundle_a.protocol_abi_version, expected_abi);

    let protocol_abi_ts =
        std::str::from_utf8(&bundle_a.files["ts/protocol_abi.ts"]).expect("valid utf-8");
    assert_eq!(
        protocol_abi_ts,
        format!("export const PROTOCOL_ABI_VERSION = \"{expected_abi}\" as const;\n")
    );
}

#[test]
fn generated_schema_and_ts_exports_match_esm_and_draft_2020_12_contract() {
    let bundle = generate_in_memory().expect("in-memory generation succeeds");

    // All generated files must be strictly LF-normalized and end with '\n'.
    for (rel_path, bytes) in &bundle.files {
        assert!(
            !bytes.contains(&b'\r'),
            "generated file {rel_path} must not contain CR bytes"
        );
        assert!(
            bytes.ends_with(b"\n"),
            "generated file {rel_path} must end with trailing LF"
        );
    }

    // Validate JSON Schema Draft 2020-12.
    let schema_str =
        std::str::from_utf8(&bundle.files["schemas/AssetManifest.schema.json"]).expect("utf-8");
    let schema_val: serde_json::Value =
        serde_json::from_str(schema_str).expect("valid JSON schema");
    assert_eq!(
        schema_val
            .get("$schema")
            .and_then(serde_json::Value::as_str),
        Some("https://json-schema.org/draft/2020-12/schema")
    );
    assert_eq!(
        schema_val.get("title").and_then(serde_json::Value::as_str),
        Some("AssetManifest")
    );
    assert_eq!(
        schema_val
            .get("additionalProperties")
            .and_then(serde_json::Value::as_bool),
        Some(false)
    );

    // Validate AssetManifest.ts uses `.js` import extensions (never `..js` or extensionless).
    let asset_manifest_ts =
        std::str::from_utf8(&bundle.files["ts/AssetManifest.ts"]).expect("utf-8");
    assert!(
        asset_manifest_ts.contains("import type { AssetVersion } from \"./AssetVersion.js\";"),
        "missing ./AssetVersion.js import:\n{asset_manifest_ts}"
    );
    assert!(
        asset_manifest_ts.contains("import type { AtlasDef } from \"./AtlasDef.js\";"),
        "missing ./AtlasDef.js import:\n{asset_manifest_ts}"
    );
    assert!(
        asset_manifest_ts.contains("import type { SpriteRef } from \"./SpriteRef.js\";"),
        "missing ./SpriteRef.js import:\n{asset_manifest_ts}"
    );
    assert!(
        !asset_manifest_ts.contains("..js"),
        "unexpected double-dot ..js extension:\n{asset_manifest_ts}"
    );

    // Validate strict TS 6 / Node 22 ESM barrel preserves all Cut 1 exports (`REV-091`, `INV-7`).
    let index_ts = std::str::from_utf8(&bundle.files["ts/index.ts"]).expect("utf-8");
    let index_lines: Vec<&str> = index_ts.lines().collect();
    for required_export in [
        "export type { AssetManifest } from \"./AssetManifest.js\";",
        "export type { AssetVersion } from \"./AssetVersion.js\";",
        "export type { AtlasDef } from \"./AtlasDef.js\";",
        "export type { SpriteRef } from \"./SpriteRef.js\";",
        "export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";",
    ] {
        assert!(
            index_lines.contains(&required_export),
            "missing Cut 1 barrel export `{required_export}` in ts/index.ts:\n{index_ts}"
        );
    }
}

#[test]
fn cli_codegen_and_check_detect_modified_missing_stale_and_crlf_drift_in_temp_dir() {
    let tmp = TempDir::new("cli-drift");
    let out_dir = tmp.path().join("generated");

    // Place a sentinel file outside `schemas/` and `ts/` to verify scoped pruning never touches it.
    fs::create_dir_all(&out_dir).expect("create out_dir");
    let sentinel = out_dir.join("unmanaged.txt");
    fs::write(&sentinel, b"do not delete\n").expect("write sentinel");

    // 1. Run `xtask codegen --out-dir <tmp>` with TS_RS_IMPORT_EXTENSION explicitly cleared/poisoned
    //    to prove programmatic `ts_rs::Config` is authoritative (`REV-036`, `REV-058`).
    let codegen_out = Command::new(xtask_bin())
        .args(["codegen", "--out-dir"])
        .arg(&out_dir)
        .env("TS_RS_IMPORT_EXTENSION", "poisoned_env")
        .output()
        .expect("run xtask codegen");
    assert!(
        codegen_out.status.success(),
        "codegen failed: stderr={}",
        String::from_utf8_lossy(&codegen_out.stderr)
    );
    assert_eq!(
        fs::read(&sentinel).expect("sentinel preserved"),
        b"do not delete\n"
    );

    let manifest_ts =
        fs::read_to_string(out_dir.join("ts").join("AssetManifest.ts")).expect("read manifest ts");
    assert!(manifest_ts.contains("./AssetVersion.js"));
    assert!(!manifest_ts.contains("poisoned_env"));

    // 2. Clean `check` exits 0.
    let clean_check = Command::new(xtask_bin())
        .args(["check", "--out-dir"])
        .arg(&out_dir)
        .output()
        .expect("run xtask check");
    assert!(
        clean_check.status.success(),
        "clean check failed: stderr={}",
        String::from_utf8_lossy(&clean_check.stderr)
    );
    let clean_stdout = String::from_utf8_lossy(&clean_check.stdout);
    assert!(clean_stdout.contains("PROTOCOL_ABI_VERSION = "));

    // 3. Modified file -> `check` exits 1 listing path.
    let atlas_path = out_dir.join("ts").join("AtlasDef.ts");
    let orig_atlas = fs::read(&atlas_path).expect("read AtlasDef.ts");
    fs::write(&atlas_path, b"// drifted content\n").expect("mutate AtlasDef.ts");

    let mod_check = Command::new(xtask_bin())
        .args(["check", "--out-dir"])
        .arg(&out_dir)
        .output()
        .expect("run modified check");
    assert_eq!(mod_check.status.code(), Some(1));
    let mod_stderr = String::from_utf8_lossy(&mod_check.stderr);
    assert!(
        mod_stderr.contains("ts/AtlasDef.ts"),
        "expected modified path in stderr:\n{mod_stderr}"
    );
    assert!(
        mod_stderr.contains("modified"),
        "expected modified label in stderr:\n{mod_stderr}"
    );
    assert!(
        mod_stderr.contains("codegen"),
        "expected corrective codegen hint in stderr:\n{mod_stderr}"
    );
    fs::write(&atlas_path, &orig_atlas).expect("restore AtlasDef.ts");

    // 4. Missing file -> `check` exits 1 listing path.
    let sprite_path = out_dir.join("ts").join("SpriteRef.ts");
    let orig_sprite = fs::read(&sprite_path).expect("read SpriteRef.ts");
    fs::remove_file(&sprite_path).expect("delete SpriteRef.ts");

    let missing_check = Command::new(xtask_bin())
        .args(["check", "--out-dir"])
        .arg(&out_dir)
        .output()
        .expect("run missing check");
    assert_eq!(missing_check.status.code(), Some(1));
    let missing_stderr = String::from_utf8_lossy(&missing_check.stderr);
    assert!(
        missing_stderr.contains("ts/SpriteRef.ts"),
        "expected missing path in stderr:\n{missing_stderr}"
    );
    assert!(
        missing_stderr.contains("missing"),
        "expected missing label in stderr:\n{missing_stderr}"
    );
    fs::write(&sprite_path, &orig_sprite).expect("restore SpriteRef.ts");

    // 5. Stale extra files inside `ts/` and `schemas/` + nested dir -> `check` exits 1 listing paths.
    let stale_ts = out_dir.join("ts").join("StaleLegacy.ts");
    let stale_schema = out_dir.join("schemas").join("StaleOld.schema.json");
    let stale_nested_dir = out_dir.join("ts").join("nested");
    fs::write(&stale_ts, b"export type Legacy = never;\n").expect("write stale ts");
    fs::write(&stale_schema, b"{}\n").expect("write stale schema");
    fs::create_dir_all(&stale_nested_dir).expect("create stale nested dir");
    fs::write(stale_nested_dir.join("extra.ts"), b"export {};\n").expect("write nested extra");

    let extra_check = Command::new(xtask_bin())
        .args(["check", "--out-dir"])
        .arg(&out_dir)
        .output()
        .expect("run extra-file check");
    assert_eq!(extra_check.status.code(), Some(1));
    let extra_stderr = String::from_utf8_lossy(&extra_check.stderr);
    assert!(
        extra_stderr.contains("ts/StaleLegacy.ts"),
        "expected stale ts file in stderr:\n{extra_stderr}"
    );
    assert!(
        extra_stderr.contains("schemas/StaleOld.schema.json"),
        "expected stale schema file in stderr:\n{extra_stderr}"
    );
    assert!(
        extra_stderr.contains("ts/nested/extra.ts"),
        "expected nested stale file in stderr:\n{extra_stderr}"
    );

    // Re-running `codegen` prunes all stale entries inside `schemas/` and `ts/` while preserving sentinel.
    let report = write_generated(&out_dir).expect("codegen prunes stale files");
    assert!(
        report
            .pruned_entries
            .contains(&"ts/StaleLegacy.ts".to_string())
    );
    assert!(
        report
            .pruned_entries
            .contains(&"schemas/StaleOld.schema.json".to_string())
    );
    assert!(report.pruned_entries.contains(&"ts/nested".to_string()));
    assert!(!stale_ts.exists());
    assert!(!stale_schema.exists());
    assert!(!stale_nested_dir.exists());
    assert!(sentinel.exists(), "sentinel outside schemas/ts must remain");
    assert!(check_generated(&out_dir).expect("re-check").is_clean());

    // 6. CRLF (`\r\n`) drift -> `check` exits 1 with explicit CRLF hint (`REV-058`).
    let version_path = out_dir.join("ts").join("AssetVersion.ts");
    let orig_version = fs::read_to_string(&version_path).expect("read AssetVersion.ts");
    let crlf_version = orig_version.replace('\n', "\r\n");
    assert!(crlf_version.contains("\r\n"));
    fs::write(&version_path, crlf_version.as_bytes()).expect("write CRLF version");

    let crlf_report = check_generated(&out_dir).expect("check CRLF drift via lib");
    assert!(crlf_report.has_crlf_drift());
    assert!(crlf_report.items.iter().any(|item| {
        item.rel_path == "ts/AssetVersion.ts"
            && matches!(item.kind, DriftKind::Modified { has_crlf: true })
    }));

    let crlf_check = Command::new(xtask_bin())
        .args(["check", "--out-dir"])
        .arg(&out_dir)
        .output()
        .expect("run CRLF check");
    assert_eq!(crlf_check.status.code(), Some(1));
    let crlf_stderr = String::from_utf8_lossy(&crlf_check.stderr);
    assert!(
        crlf_stderr.contains("ts/AssetVersion.ts"),
        "expected CRLF path in stderr:\n{crlf_stderr}"
    );
    assert!(
        crlf_stderr.contains("CRLF"),
        "expected explicit CRLF hint in stderr:\n{crlf_stderr}"
    );
    assert!(
        crlf_stderr.contains(".gitattributes"),
        "expected .gitattributes guidance in CRLF hint:\n{crlf_stderr}"
    );
}

#[test]
fn codegen_creates_zero_stray_bindings_or_scenario_schema_mutations() {
    let root = workspace_root().expect("locate workspace root");
    let scenario_schema_dir = root.join("crates").join("scenario_schema");
    let xtask_dir = root.join("crates").join("xtask");

    // Verify at the type level (via `ts_rs::TS::output_path()`, NOT fragile raw text grep) that
    // each exported DTO resolves cleanly to its expected top-level `.ts` filename (`TEST-001`).
    assert_eq!(
        AssetManifest::output_path(),
        Some(PathBuf::from("AssetManifest.ts")),
        "AssetManifest must resolve to AssetManifest.ts"
    );
    assert_eq!(
        AssetVersion::output_path(),
        Some(PathBuf::from("AssetVersion.ts")),
        "AssetVersion must resolve to AssetVersion.ts"
    );
    assert_eq!(
        AtlasDef::output_path(),
        Some(PathBuf::from("AtlasDef.ts")),
        "AtlasDef must resolve to AtlasDef.ts"
    );
    assert_eq!(
        SpriteRef::output_path(),
        Some(PathBuf::from("SpriteRef.ts")),
        "SpriteRef must resolve to SpriteRef.ts"
    );

    // Snapshot every file path + SHA-256 content hash under `crates/scenario_schema` before
    // running BOTH library codegen and CLI codegen from an isolated working directory.
    let before_snapshot = snapshot_dir_tree_hashes(&scenario_schema_dir);

    let tmp = TempDir::new("no-stray-bindings");
    let tmp_out = tmp.path().join("generated");

    let _bundle = generate_in_memory().expect("generate_in_memory succeeds");
    write_generated(&tmp_out).expect("write_generated succeeds");

    let cli_codegen = Command::new(xtask_bin())
        .current_dir(tmp.path())
        .args(["codegen", "--out-dir"])
        .arg(&tmp_out)
        .output()
        .expect("run xtask codegen in temp cwd");
    assert!(
        cli_codegen.status.success(),
        "CLI codegen failed: stderr={}",
        String::from_utf8_lossy(&cli_codegen.stderr)
    );

    let after_snapshot = snapshot_dir_tree_hashes(&scenario_schema_dir);
    assert_eq!(
        before_snapshot, after_snapshot,
        "running codegen must not add, delete, or modify any file under crates/scenario_schema"
    );

    assert!(
        !tmp.path().join("bindings").exists(),
        "CLI codegen must not create stray bindings/ in current working directory"
    );
    assert!(
        !scenario_schema_dir.join("bindings").exists(),
        "stray crates/scenario_schema/bindings/ must not exist"
    );
    assert!(
        !xtask_dir.join("bindings").exists(),
        "stray crates/xtask/bindings/ must not exist"
    );
    assert!(
        !root.join("bindings").exists(),
        "stray workspace bindings/ must not exist"
    );
    assert!(
        !scenario_schema_dir
            .join("src")
            .join("protocol_abi.rs")
            .exists(),
        "crates/scenario_schema must never receive generated protocol_abi.rs (INV-6)"
    );
}

#[test]
fn default_out_dir_and_read_only_default_check_succeed() {
    let default_dir = default_out_dir().expect("resolve default_out_dir");
    assert!(
        default_dir.ends_with(
            Path::new("packages")
                .join("protocol-types")
                .join("generated")
        ),
        "default_out_dir must end with packages/protocol-types/generated, got: {}",
        default_dir.display()
    );

    let report = check_generated(&default_dir).expect("read-only check_generated on default dir");
    assert!(
        report.is_clean(),
        "committed packages/protocol-types/generated must match codegen:\n{}",
        report.format_human_report(&default_dir)
    );

    // Invoking `xtask check` with no `--out-dir` checks the default workspace directory.
    let cli_check = Command::new(xtask_bin())
        .arg("check")
        .output()
        .expect("run default xtask check");
    assert!(
        cli_check.status.success(),
        "default xtask check failed: stderr={}",
        String::from_utf8_lossy(&cli_check.stderr)
    );
    assert!(
        String::from_utf8_lossy(&cli_check.stdout).contains("PROTOCOL_ABI_VERSION = "),
        "default xtask check stdout should print PROTOCOL_ABI_VERSION"
    );
}

#[test]
fn normalize_lf_normalizes_crlf_lone_cr_and_missing_trailing_lf() {
    assert_eq!(normalize_lf("line1\r\nline2\r\n"), "line1\nline2\n");
    assert_eq!(normalize_lf("line1\rline2"), "line1\nline2\n");
    assert_eq!(normalize_lf("single line"), "single line\n");
    assert_eq!(normalize_lf("already\nlf\n"), "already\nlf\n");
    assert_eq!(normalize_lf(""), "\n");
}

#[test]
fn check_detects_stale_empty_subdirs_as_extra_and_codegen_prunes_them() {
    let tmp = TempDir::new("empty-subdirs");
    let out_dir = tmp.path().join("generated");
    write_generated(&out_dir).expect("initial codegen");

    let empty_ts_dir = out_dir.join("ts").join("empty_ts_sub");
    let empty_schema_dir = out_dir.join("schemas").join("empty_schema_sub");
    fs::create_dir_all(&empty_ts_dir).expect("create empty ts subdir");
    fs::create_dir_all(&empty_schema_dir).expect("create empty schema subdir");

    let drift = check_generated(&out_dir).expect("check with empty subdirs");
    assert!(!drift.is_clean());
    assert!(
        drift
            .items
            .iter()
            .any(|item| { item.rel_path == "ts/empty_ts_sub" && item.kind == DriftKind::Extra })
    );
    assert!(drift.items.iter().any(|item| {
        item.rel_path == "schemas/empty_schema_sub" && item.kind == DriftKind::Extra
    }));

    let report = write_generated(&out_dir).expect("codegen prunes empty subdirs");
    assert!(
        report
            .pruned_entries
            .contains(&"ts/empty_ts_sub".to_string())
    );
    assert!(
        report
            .pruned_entries
            .contains(&"schemas/empty_schema_sub".to_string())
    );
    assert!(!empty_ts_dir.exists());
    assert!(!empty_schema_dir.exists());
    assert!(
        check_generated(&out_dir)
            .expect("clean after prune")
            .is_clean()
    );
}

#[test]
fn cli_usage_help_equals_flag_and_parser_error_branches() {
    // `--help` exits 0 and warns that `codegen --out-dir <DIR>` exclusively owns and prunes
    // `<DIR>/schemas` and `<DIR>/ts` (Reviewer2 #1).
    let help = Command::new(xtask_bin())
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(help.status.success());
    let help_stdout = String::from_utf8_lossy(&help.stdout);
    assert!(help_stdout.contains("Usage:"));
    assert!(help_stdout.contains("exclusive ownership"));
    assert!(help_stdout.contains("<DIR>/schemas"));
    assert!(help_stdout.contains("<DIR>/ts"));
    assert!(help_stdout.contains("prunes"));

    // `--out-dir=<DIR>` equals syntax works for both `codegen` and `check`.
    let tmp = TempDir::new("cli-equals-flag");
    let eq_dir = tmp.path().join("eq_generated");
    let eq_flag = format!("--out-dir={}", eq_dir.display());

    let eq_codegen = Command::new(xtask_bin())
        .args(["codegen", &eq_flag])
        .output()
        .expect("run codegen --out-dir=...");
    assert!(
        eq_codegen.status.success(),
        "codegen --out-dir=<DIR> failed: stderr={}",
        String::from_utf8_lossy(&eq_codegen.stderr)
    );

    let eq_check = Command::new(xtask_bin())
        .args(["check", &eq_flag])
        .output()
        .expect("run check --out-dir=...");
    assert!(
        eq_check.status.success(),
        "check --out-dir=<DIR> failed: stderr={}",
        String::from_utf8_lossy(&eq_check.stderr)
    );

    // Unknown subcommand -> exit 1.
    let bad = Command::new(xtask_bin())
        .arg("unknown-subcommand")
        .output()
        .expect("run unknown subcommand");
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unrecognized argument"));

    // Missing subcommand -> exit 1.
    let missing_sub = Command::new(xtask_bin())
        .output()
        .expect("run with no args");
    assert_eq!(missing_sub.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing_sub.stderr).contains("missing subcommand"));

    // Duplicate `--out-dir` -> exit 1.
    let dup_flag = Command::new(xtask_bin())
        .args(["check", "--out-dir", "dir_a", "--out-dir=dir_b"])
        .output()
        .expect("run with duplicate --out-dir");
    assert_eq!(dup_flag.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&dup_flag.stderr).contains("duplicate `--out-dir`"));
}

#[cfg(windows)]
#[test]
fn windows_write_generated_rejects_junctioned_managed_dir_without_deleting_target() {
    let tmp = TempDir::new("win-junction-managed-dir");
    let target_dir = tmp.path().join("external_target");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&target_dir).expect("create target dir");
    fs::create_dir_all(&out_dir).expect("create out dir");

    let sentinel = target_dir.join("keep_me.txt");
    fs::write(&sentinel, b"precious external file\n").expect("write sentinel");

    let ts_junction = out_dir.join("ts");
    let _guard = create_windows_junction(&ts_junction, &target_dir);

    let err = write_generated(&out_dir).expect_err("junctioned ts/ must be rejected");
    assert!(
        matches!(err, XtaskError::SymlinkRejected { .. }),
        "expected SymlinkRejected, got: {err:?}"
    );
    assert_eq!(
        fs::read(&sentinel).expect("target sentinel must remain intact"),
        b"precious external file\n"
    );

    // `check_generated` must also refuse to descend into junctioned `ts/` and report it as Extra.
    let drift = check_generated(&out_dir).expect("check on junctioned ts/ terminates cleanly");
    assert!(
        drift
            .items
            .iter()
            .any(|item| item.rel_path == "ts" && item.kind == DriftKind::Extra),
        "expected ts junction to be reported as DriftKind::Extra, got: {:?}",
        drift.items
    );
    // Also reject a junctioned `schemas/` managed subdirectory without deleting target contents.
    let out_dir_schemas = tmp.path().join("out_schemas");
    fs::create_dir_all(&out_dir_schemas).expect("create out_schemas dir");
    let schemas_junction = out_dir_schemas.join("schemas");
    let _schemas_guard = create_windows_junction(&schemas_junction, &target_dir);
    let schemas_err =
        write_generated(&out_dir_schemas).expect_err("junctioned schemas/ must be rejected");
    assert!(
        matches!(schemas_err, XtaskError::SymlinkRejected { .. }),
        "expected SymlinkRejected for schemas/, got: {schemas_err:?}"
    );
    assert_eq!(
        fs::read(&sentinel).expect("target sentinel must remain intact after schemas/ rejection"),
        b"precious external file\n"
    );
}

#[cfg(windows)]
#[test]
fn windows_prune_removes_stale_junction_without_deleting_target_contents() {
    let tmp = TempDir::new("win-prune-junction");
    let target_dir = tmp.path().join("external_target");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&target_dir).expect("create target dir");

    let sentinel = target_dir.join("preserve.txt");
    fs::write(&sentinel, b"do not delete target\n").expect("write target sentinel");

    write_generated(&out_dir).expect("initial codegen");

    let stale_junction = out_dir.join("ts").join("stale_junction");
    let _guard = create_windows_junction(&stale_junction, &target_dir);

    let nested_dir = out_dir.join("ts").join("nested_unmanaged");
    fs::create_dir_all(&nested_dir).expect("create nested unmanaged dir");
    let nested_junction = nested_dir.join("deep_junction");
    let _nested_guard = create_windows_junction(&nested_junction, &target_dir);

    let report = write_generated(&out_dir).expect("codegen safely unlinks stale junctions");
    assert!(
        report
            .pruned_entries
            .contains(&"ts/stale_junction".to_string()),
        "expected ts/stale_junction in pruned_entries: {:?}",
        report.pruned_entries
    );
    assert!(
        report
            .pruned_entries
            .contains(&"ts/nested_unmanaged".to_string()),
        "expected ts/nested_unmanaged in pruned_entries: {:?}",
        report.pruned_entries
    );
    assert!(
        fs::symlink_metadata(&stale_junction).is_err(),
        "stale junction itself must be removed"
    );
    assert!(
        fs::symlink_metadata(&nested_dir).is_err(),
        "nested unmanaged dir with junction must be removed"
    );
    assert_eq!(
        fs::read(&sentinel).expect("target sentinel must survive junction prune"),
        b"do not delete target\n"
    );
    assert!(
        check_generated(&out_dir)
            .expect("clean after prune")
            .is_clean()
    );
}

#[cfg(windows)]
#[test]
fn windows_check_terminates_immediately_on_cyclic_junction_and_reports_extra() {
    let tmp = TempDir::new("win-cyclic-junction");
    let out_dir = tmp.path().join("out");
    write_generated(&out_dir).expect("initial codegen");

    let cyclic_junction = out_dir.join("ts").join("cycle_back");
    let _guard = create_windows_junction(&cyclic_junction, &out_dir);

    let drift =
        check_generated(&out_dir).expect("check_generated must terminate on cyclic junction");
    assert!(
        drift
            .items
            .iter()
            .any(|item| item.rel_path == "ts/cycle_back" && item.kind == DriftKind::Extra),
        "expected ts/cycle_back reported as Extra, got: {:?}",
        drift.items
    );
}

#[cfg(unix)]
#[test]
fn unix_symlink_managed_dir_prune_and_cyclic_check_safety() {
    let tmp = TempDir::new("unix-symlink-safety");
    let target_dir = tmp.path().join("external_target");
    fs::create_dir_all(&target_dir).expect("create target dir");
    let sentinel = target_dir.join("keep_me.txt");
    fs::write(&sentinel, b"precious external file\n").expect("write sentinel");

    // (a) Symlinked `ts/` managed directory is rejected by `write_generated` without touching target.
    let out_a = tmp.path().join("out_a");
    fs::create_dir_all(&out_a).expect("create out_a");
    std::os::unix::fs::symlink(&target_dir, out_a.join("ts")).expect("symlink ts/");
    let err = write_generated(&out_a).expect_err("symlinked ts/ must be rejected");
    assert!(matches!(err, XtaskError::SymlinkRejected { .. }));
    assert_eq!(
        fs::read(&sentinel).expect("target sentinel intact"),
        b"precious external file\n"
    );

    // (b) Stale symlink inside `ts/` is unlinked by `write_generated` without deleting target contents.
    let out_b = tmp.path().join("out_b");
    write_generated(&out_b).expect("initial codegen");
    let stale_link = out_b.join("ts").join("stale_link");
    std::os::unix::fs::symlink(&target_dir, &stale_link).expect("create stale symlink");
    let report = write_generated(&out_b).expect("prune stale symlink");
    assert!(report.pruned_entries.contains(&"ts/stale_link".to_string()));
    assert!(fs::symlink_metadata(&stale_link).is_err());
    assert_eq!(
        fs::read(&sentinel).expect("target sentinel intact after prune"),
        b"precious external file\n"
    );
    assert!(
        check_generated(&out_b)
            .expect("clean after prune")
            .is_clean()
    );

    // (c) Cyclic symlink inside `ts/` terminates immediately and is reported as `DriftKind::Extra`.
    let cyclic_link = out_b.join("ts").join("cycle_back");
    std::os::unix::fs::symlink(&out_b, &cyclic_link).expect("create cyclic symlink");
    let drift = check_generated(&out_b).expect("check terminates on cyclic symlink");
    assert!(
        drift
            .items
            .iter()
            .any(|item| item.rel_path == "ts/cycle_back" && item.kind == DriftKind::Extra)
    );
}

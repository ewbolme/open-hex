use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use xtask::{
    DriftKind, PROTOCOL_ABI_DOMAIN, check_generated, generate_in_memory, workspace_root,
    write_generated,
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

fn xtask_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xtask"))
}

fn lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

#[test]
fn protocol_abi_version_matches_independent_length_framed_sha256() {
    let bundle_a = generate_in_memory().expect("first in-memory generation succeeds");
    let bundle_b = generate_in_memory().expect("second in-memory generation succeeds");
    assert_eq!(bundle_a, bundle_b, "generation must be deterministic");

    // Verify exact canonical input set (explicitly excluding protocol_abi.ts and index.ts).
    let expected_hash_keys = [
        "schemas/AssetManifest.schema.json",
        "ts/AssetManifest.ts",
        "ts/AssetVersion.ts",
        "ts/AtlasDef.ts",
        "ts/SpriteRef.ts",
    ];
    let actual_hash_keys: Vec<&str> = bundle_a
        .canonical_hash_inputs
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(actual_hash_keys, expected_hash_keys);
    assert!(
        !bundle_a
            .canonical_hash_inputs
            .contains_key("ts/protocol_abi.ts")
    );
    assert!(!bundle_a.canonical_hash_inputs.contains_key("ts/index.ts"));

    // Verify full emitted file set (all 7 files).
    let expected_all_keys = [
        "schemas/AssetManifest.schema.json",
        "ts/AssetManifest.ts",
        "ts/AssetVersion.ts",
        "ts/AtlasDef.ts",
        "ts/SpriteRef.ts",
        "ts/index.ts",
        "ts/protocol_abi.ts",
    ];
    let actual_all_keys: Vec<&str> = bundle_a.files.keys().map(String::as_str).collect();
    assert_eq!(actual_all_keys, expected_all_keys);

    // Independent manual SHA-256 framing calculation:
    // domain = b"open-hex:protocol-abi:v1\0"
    // for each sorted (rel_path, lf_bytes):
    //   u64_be(path.len()) || path || u64_be(bytes.len()) || bytes
    let sorted: BTreeMap<&str, &[u8]> = expected_hash_keys
        .iter()
        .map(|&k| (k, bundle_a.files[k].as_slice()))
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

    // Validate strict TS 6 / Node 22 ESM barrel (`REV-091`).
    let index_ts = std::str::from_utf8(&bundle.files["ts/index.ts"]).expect("utf-8");
    let expected_index = "\
export type { AssetManifest } from \"./AssetManifest.js\";
export type { AssetVersion } from \"./AssetVersion.js\";
export type { AtlasDef } from \"./AtlasDef.js\";
export type { SpriteRef } from \"./SpriteRef.js\";
export { PROTOCOL_ABI_VERSION } from \"./protocol_abi.js\";
";
    assert_eq!(index_ts, expected_index);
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

    // Verify `assets.rs` does not attach `#[ts(export)]` (which would emit stray bindings/).
    let assets_rs = fs::read_to_string(
        scenario_schema_dir
            .join("src")
            .join("types")
            .join("assets.rs"),
    )
    .expect("read assets.rs");
    assert!(
        !assets_rs.contains("#[ts(export)]"),
        "assets.rs must not use #[ts(export)] (REV-036)"
    );

    // Run codegen into an isolated temp directory and verify zero stray bindings/ or protocol_abi.rs appear.
    let tmp = TempDir::new("no-stray-bindings");
    write_generated(tmp.path()).expect("write_generated succeeds");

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
fn cli_usage_and_help_exit_codes() {
    let help = Command::new(xtask_bin())
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage:"));

    let bad = Command::new(xtask_bin())
        .arg("unknown-subcommand")
        .output()
        .expect("run unknown subcommand");
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unrecognized argument"));
}

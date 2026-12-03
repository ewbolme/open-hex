#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::io::Cursor;
use std::process::{Command, Output};

use common::{
    Format, PackFixture, TempDir, ZipEntrySpec, assert_no_canary_in_str, build_zip_from_entries,
};
use scenario_schema::{
    ErrorCode, SpriteRef, load_from_dir, load_from_zip_bytes, pack_dir_to_openhex,
};
use zip::{CompressionMethod, System, ZipArchive};

const BIN: &str = env!("CARGO_BIN_EXE_open-hex-scenario");
const CANARY_SLUG: &str = "sk_live_canary999";
const CANARY_TOKEN: &str = "ghp_secretcanary42";
const CANARY_URL: &str = "https://user:canarytok@host/v1";
const ALL_CANARIES: &[&str] = &[CANARY_SLUG, CANARY_TOKEN, CANARY_URL];

fn run_cli(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("execute open-hex-scenario binary")
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout utf-8")
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("stderr utf-8")
}

#[test]
fn validate_dir_and_openhex_exit_0_text_and_json_matching_bundle_hash() {
    let fixture = PackFixture::minimal(Format::Json);
    let dir = fixture.to_temp_dir("cli_validate_dir");
    let zip_dir = TempDir::new("cli_validate_zip");
    let zip_path = zip_dir.path().join("mini.openhex");
    std::fs::write(&zip_path, fixture.to_zip_bytes()).expect("write mini.openhex");

    let expected = load_from_dir(dir.path()).expect("library load_from_dir");
    let expected_hex = expected.bundle_hash.to_hex();

    // 1. validate <dir> (default --format text)
    let dir_str = dir.path().to_str().expect("utf8 path");
    let out_dir_text = run_cli(&["validate", dir_str]);
    assert_eq!(out_dir_text.status.code(), Some(0));
    let dir_text_stdout = stdout_str(&out_dir_text);
    assert!(
        dir_text_stdout.contains("Europe Mini Test"),
        "text output should include display_name, got: {dir_text_stdout}"
    );
    assert!(
        dir_text_stdout.contains(&expected_hex),
        "text output should include bundle_hash, got: {dir_text_stdout}"
    );
    assert!(stderr_str(&out_dir_text).is_empty());

    // 2. validate <dir> --format json
    let out_dir_json = run_cli(&["validate", dir_str, "--format", "json"]);
    assert_eq!(out_dir_json.status.code(), Some(0));
    assert!(stderr_str(&out_dir_json).is_empty());
    let val_dir: serde_json::Value =
        serde_json::from_str(&stdout_str(&out_dir_json)).expect("parse validate dir JSON");
    assert_eq!(val_dir["ok"], serde_json::Value::Bool(true));
    assert_eq!(val_dir["scenario_id"], "europe_mini");
    assert_eq!(val_dir["display_name"], "Europe Mini Test");
    assert_eq!(val_dir["schema_version"], "1.0");
    assert_eq!(val_dir["ruleset_version"], "1.0");
    assert_eq!(val_dir["canonical_hash_version"], "1.0");
    assert_eq!(val_dir["bundle_hash"], expected_hex);
    assert_eq!(val_dir["warnings"], serde_json::json!([]));

    // 3. validate <pack.openhex> --format text and --format json
    let zip_str = zip_path.to_str().expect("utf8 path");
    let out_zip_text = run_cli(&["validate", zip_str, "--format", "text"]);
    assert_eq!(out_zip_text.status.code(), Some(0));
    assert!(stdout_str(&out_zip_text).contains(&expected_hex));
    assert!(stderr_str(&out_zip_text).is_empty());

    let out_zip_json = run_cli(&["validate", zip_str, "--format", "json"]);
    assert_eq!(out_zip_json.status.code(), Some(0));
    assert!(stderr_str(&out_zip_json).is_empty());
    let val_zip: serde_json::Value =
        serde_json::from_str(&stdout_str(&out_zip_json)).expect("parse validate zip JSON");
    assert_eq!(val_zip, val_dir);
}

#[test]
fn validate_unknown_sprite_key_exit_0_with_warning_and_nato_fallback_text() {
    let mut fixture = PackFixture::minimal(Format::Json).with_valid_assets();
    fixture
        .assets
        .as_mut()
        .expect("assets")
        .terrain_overrides
        .insert(
            CANARY_SLUG.to_owned(),
            SpriteRef {
                atlas: "main".to_owned(),
                x: 0,
                y: 0,
                w: 16,
                h: 16,
            },
        );
    let dir = fixture.to_temp_dir("cli_unknown_sprite");
    let dir_str = dir.path().to_str().expect("utf8 path");

    // --format text: Exit 0, mentions NATO fallback, never echoes canary key.
    let out_text = run_cli(&["validate", dir_str, "--format", "text"]);
    assert_eq!(out_text.status.code(), Some(0));
    let text_stdout = stdout_str(&out_text);
    let text_stderr = stderr_str(&out_text);
    assert!(
        text_stdout.to_ascii_lowercase().contains("nato"),
        "text warning prose should explain NATO fallback, got: {text_stdout}"
    );
    assert_no_canary_in_str("cli validate text stdout", &text_stdout, ALL_CANARIES);
    assert_no_canary_in_str("cli validate text stderr", &text_stderr, ALL_CANARIES);

    // --format json: Exit 0, ok: true, warning present, never echoes canary key.
    let out_json = run_cli(&["validate", dir_str, "--format", "json"]);
    assert_eq!(out_json.status.code(), Some(0));
    let json_stdout = stdout_str(&out_json);
    let json_stderr = stderr_str(&out_json);
    assert!(json_stderr.is_empty());
    assert_no_canary_in_str("cli validate json stdout", &json_stdout, ALL_CANARIES);

    let parsed: serde_json::Value =
        serde_json::from_str(&json_stdout).expect("parse validate warning JSON");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(true));
    let warnings = parsed["warnings"].as_array().expect("warnings array");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["kind"], "unknown_sprite_key");
    assert_eq!(warnings[0]["section"], "terrain_overrides");
}

#[test]
fn validate_invalid_pack_exit_2_json_stdout_text_stderr() {
    let mut bad = PackFixture::minimal(Format::Json);
    bad.manifest.schema_version = "9.9".to_owned();
    let dir = bad.to_temp_dir("cli_invalid_pack");
    let dir_str = dir.path().to_str().expect("utf8 path");

    // --format json: Exit 2, structured error envelope on stdout, stderr empty.
    let out_json = run_cli(&["validate", dir_str, "--format", "json"]);
    assert_eq!(out_json.status.code(), Some(2));
    assert!(
        stderr_str(&out_json).is_empty(),
        "JSON validation errors must route to stdout, not stderr"
    );
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&out_json)).expect("parse failure JSON envelope");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed["error"]["code"], "VERSION_MISMATCH");
    assert!(parsed["error"]["message"].is_string());

    // --format text: Exit 2, error prose on stderr, stdout empty.
    let out_text = run_cli(&["validate", dir_str, "--format", "text"]);
    assert_eq!(out_text.status.code(), Some(2));
    assert!(stdout_str(&out_text).is_empty());
    assert!(!stderr_str(&out_text).is_empty());

    // validate <bad.openhex> (invalid manifest & corrupt archive) -> Exit 2 under both text & json (TEST-009).
    let archive_holder = TempDir::new("cli_invalid_openhex");
    let bad_zip_path = archive_holder.path().join("bad_version.openhex");
    std::fs::write(&bad_zip_path, bad.to_zip_bytes()).expect("write bad_version.openhex");
    let bad_zip_str = bad_zip_path.to_str().expect("utf8");

    let zip_text = run_cli(&["validate", bad_zip_str, "--format", "text"]);
    assert_eq!(zip_text.status.code(), Some(2));
    assert!(stdout_str(&zip_text).is_empty());
    assert!(!stderr_str(&zip_text).is_empty());

    let zip_json = run_cli(&["validate", bad_zip_str, "--format", "json"]);
    assert_eq!(zip_json.status.code(), Some(2));
    assert!(stderr_str(&zip_json).is_empty());
    let zip_parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&zip_json)).expect("parse bad.openhex JSON envelope");
    assert_eq!(zip_parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(zip_parsed["error"]["code"], "VERSION_MISMATCH");

    let corrupt_zip_path = archive_holder.path().join("corrupt.openhex");
    std::fs::write(&corrupt_zip_path, b"not a valid openhex zip").expect("write corrupt.openhex");
    let corrupt_zip_str = corrupt_zip_path.to_str().expect("utf8");

    let corrupt_text = run_cli(&["validate", corrupt_zip_str, "--format", "text"]);
    assert_eq!(corrupt_text.status.code(), Some(2));
    assert!(stdout_str(&corrupt_text).is_empty());
    assert!(!stderr_str(&corrupt_text).is_empty());

    let corrupt_json = run_cli(&["validate", corrupt_zip_str, "--format", "json"]);
    assert_eq!(corrupt_json.status.code(), Some(2));
    assert!(stderr_str(&corrupt_json).is_empty());
    let corrupt_parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&corrupt_json)).expect("parse corrupt.openhex JSON");
    assert_eq!(corrupt_parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(corrupt_parsed["error"]["code"], "PARSE_ERROR");
}

#[test]
fn cli_bad_flag_exit_3_stderr_help_exit_0_and_missing_path_exit_3() {
    // --help and --version exit 0.
    let help = run_cli(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let version = run_cli(&["--version"]);
    assert_eq!(version.status.code(), Some(0));

    // Pre-parse clap bad flag -> Exit 3 (NEVER Exit 2!) on stderr.
    let bad_flag = run_cli(&["validate", "--definitely-not-a-real-flag", "foo"]);
    assert_eq!(
        bad_flag.status.code(),
        Some(3),
        "bad CLI flag must exit 3, never clap default 2"
    );
    assert!(!stderr_str(&bad_flag).is_empty());

    let bad_subcmd = run_cli(&["--unknown-global-flag"]);
    assert_eq!(bad_subcmd.status.code(), Some(3));
    assert!(!stderr_str(&bad_subcmd).is_empty());

    // Missing path -> Exit 3 (text on stderr, json on stdout). Bind TempDir so parent stays alive (TEST-015).
    let missing_parent = TempDir::new("cli_missing_parent");
    let missing = missing_parent.path().join("does_not_exist_pack");
    let missing_str = missing.to_str().expect("utf8 path");

    let out_text = run_cli(&["validate", missing_str, "--format", "text"]);
    assert_eq!(out_text.status.code(), Some(3));
    assert!(!stderr_str(&out_text).is_empty());

    let out_json = run_cli(&["validate", missing_str, "--format", "json"]);
    assert_eq!(out_json.status.code(), Some(3));
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&out_json)).expect("parse missing-path JSON");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed["error"]["code"], "IO_ERROR");
}

#[test]
fn pack_dir_to_openhex_exit_0_text_and_json_reproducible_archive() {
    let fixture = PackFixture::minimal(Format::Toml).with_valid_assets();
    let src_dir = fixture.to_temp_dir("cli_pack_src");
    let out_dir = TempDir::new("cli_pack_out");
    let out_a = out_dir.path().join("first.openhex");
    let out_b = out_dir.path().join("second.openhex");

    let src_str = src_dir.path().to_str().expect("utf8");
    let out_a_str = out_a.to_str().expect("utf8");
    let out_b_str = out_b.to_str().expect("utf8");

    // 1. pack --format text
    let res_text = run_cli(&["pack", src_str, "--out", out_a_str, "--format", "text"]);
    assert_eq!(res_text.status.code(), Some(0));
    assert!(stderr_str(&res_text).is_empty());
    assert!(!stdout_str(&res_text).is_empty());

    // 2. pack --format json
    let res_json = run_cli(&["pack", src_str, "--out", out_b_str, "--format", "json"]);
    assert_eq!(res_json.status.code(), Some(0));
    assert!(stderr_str(&res_json).is_empty());

    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_json)).expect("parse pack JSON");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(true));
    assert!(parsed["out_path"].is_string());
    assert!(parsed["entry_count"].as_u64().expect("entry_count") >= 12);
    let archive_bytes = parsed["archive_bytes"].as_u64().expect("archive_bytes");
    let bundle_hash = parsed["bundle_hash"].as_str().expect("bundle_hash");
    assert_eq!(bundle_hash.len(), 64);
    assert_eq!(parsed["warnings"], serde_json::json!([]));

    // 3. Repeated runs produce byte-identical archives.
    let bytes_a = std::fs::read(&out_a).expect("read first.openhex");
    let bytes_b = std::fs::read(&out_b).expect("read second.openhex");
    assert_eq!(
        bytes_a, bytes_b,
        "pack must produce byte-identical archives"
    );
    assert_eq!(bytes_a.len() as u64, archive_bytes);

    // 4. Inspect deterministic ZIP metadata (file-only, sorted paths, System::Unix, Deflated,
    //    empty extra_data, 1980-01-01 00:00:00, 0644) (TEST-014).
    let mut archive = ZipArchive::new(Cursor::new(&bytes_a)).expect("open packed zip");
    let mut names = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index(i).expect("zip entry");
        assert!(!entry.is_dir(), "packed archive must be file-only");
        assert_eq!(
            entry.system(),
            System::Unix,
            "packed entry system must be System::Unix"
        );
        assert_eq!(
            entry.compression(),
            CompressionMethod::Deflated,
            "packed entry compression must be CompressionMethod::Deflated"
        );
        assert!(
            entry.extra_data().is_none_or(|data| data.is_empty()),
            "packed entry extra_data must be empty"
        );
        assert_eq!(
            entry.extra_data_fields().count(),
            0,
            "packed entry must emit zero extra data fields"
        );
        let name = entry
            .name()
            .expect("valid UTF-8 packed zip entry name")
            .into_owned();
        assert!(!name.contains('\\'));
        let dt = entry
            .last_modified()
            .expect("packed entry must record fixed DOS timestamp");
        assert_eq!(
            (
                dt.year(),
                dt.month(),
                dt.day(),
                dt.hour(),
                dt.minute(),
                dt.second()
            ),
            (1980, 1, 1, 0, 0, 0),
            "packed entry timestamp must be fixed 1980-01-01 00:00:00"
        );
        let mode = entry
            .unix_mode()
            .expect("packed entry must record Unix 0644 permissions");
        assert_eq!(mode & 0o777, 0o644, "packed entry unix mode must be 0644");
        names.push(name);
    }
    let mut sorted_names = names.clone();
    sorted_names.sort();
    assert_eq!(
        names, sorted_names,
        "packed entries must be lexicographically sorted"
    );

    // 5. CLI validate on the packed archive succeeds with identical bundle_hash.
    let val_out = run_cli(&["validate", out_a_str, "--format", "json"]);
    assert_eq!(val_out.status.code(), Some(0));
    let val_parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&val_out)).expect("parse validate json");
    assert_eq!(val_parsed["bundle_hash"], bundle_hash);

    // 6. Programmatic pack_dir_to_openhex matches CLI archive byte-for-byte,
    //    and overwriting an existing regular output file succeeds atomically (REV-054, REV-090).
    let out_prog = out_dir.path().join("prog.openhex");
    std::fs::write(&out_prog, b"OLD_STALE_ARCHIVE_BYTES").expect("seed existing target");
    let summary = pack_dir_to_openhex(src_dir.path(), &out_prog).expect("pack_dir_to_openhex");
    assert_eq!(summary.bundle_hash.to_hex(), bundle_hash);
    assert_eq!(summary.archive_bytes, archive_bytes);
    assert_eq!(std::fs::read(&out_prog).expect("read prog"), bytes_a);
    let loaded = load_from_zip_bytes(&bytes_a).expect("load_from_zip_bytes");
    assert_eq!(loaded.bundle_hash.to_hex(), bundle_hash);
}

#[test]
fn pack_bare_out_filename_via_current_dir() {
    let fixture = PackFixture::minimal(Format::Json);
    let src_dir = fixture.to_temp_dir("cli_pack_bare_src");
    let work_dir = TempDir::new("cli_pack_bare_cwd");

    let out = Command::new(BIN)
        .current_dir(work_dir.path())
        .args([
            "pack",
            src_dir.path().to_str().expect("utf8"),
            "--out",
            "mod.openhex",
            "--format",
            "json",
        ])
        .output()
        .expect("run pack with bare --out");
    assert_eq!(out.status.code(), Some(0));
    let produced = work_dir.path().join("mod.openhex");
    assert!(
        produced.is_file(),
        "bare --out mod.openhex must be created in cwd"
    );
    let bytes = std::fs::read(&produced).expect("read mod.openhex");
    load_from_zip_bytes(&bytes).expect("mod.openhex must load cleanly");
}

#[test]
fn pack_leaves_existing_output_untouched_on_exit_2_and_exit_3() {
    let sentinel = b"EXISTING_ARCHIVE_SENTINEL_DO_NOT_OVERWRITE";
    let out_dir = TempDir::new("cli_pack_untouched_out");
    let out_path = out_dir.path().join("existing.openhex");
    std::fs::write(&out_path, sentinel).expect("write sentinel");
    let out_str = out_path.to_str().expect("utf8");

    // 1. Validation failure (Exit 2) leaves existing output untouched.
    let mut invalid = PackFixture::minimal(Format::Json);
    invalid.manifest.ruleset_version = "9.9".to_owned();
    let bad_dir = invalid.to_temp_dir("cli_pack_invalid_src");
    let bad_str = bad_dir.path().to_str().expect("utf8");

    let res_text = run_cli(&["pack", bad_str, "--out", out_str, "--format", "text"]);
    assert_eq!(res_text.status.code(), Some(2));
    assert_eq!(
        std::fs::read(&out_path).expect("read sentinel"),
        sentinel,
        "pack Exit 2 must leave existing output file untouched"
    );
    let err_prose = stderr_str(&res_text).to_ascii_lowercase();
    assert!(
        err_prose.contains("untouched")
            || err_prose.contains("unchanged")
            || err_prose.contains("not modified")
            || err_prose.contains("not been modified")
            || err_prose.contains("not written")
            || err_prose.contains("not created"),
        "pack Exit 2 text error should reassure user output was untouched, got: {err_prose}"
    );

    let res_json = run_cli(&["pack", bad_str, "--out", out_str, "--format", "json"]);
    assert_eq!(res_json.status.code(), Some(2));
    assert_eq!(std::fs::read(&out_path).expect("read sentinel"), sentinel);
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_json)).expect("parse pack Exit 2 JSON");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed["error"]["code"], "VERSION_MISMATCH");

    // 2. Missing source directory (Exit 3) leaves existing output untouched.
    let missing_src = out_dir.path().join("no_such_src_dir");
    let res_io = run_cli(&[
        "pack",
        missing_src.to_str().expect("utf8"),
        "--out",
        out_str,
        "--format",
        "json",
    ]);
    assert_eq!(res_io.status.code(), Some(3));
    assert_eq!(
        std::fs::read(&out_path).expect("read sentinel"),
        sentinel,
        "pack Exit 3 must leave existing output file untouched"
    );
}

#[test]
fn pack_rejects_nested_out_inside_dir_fresh_and_existing_exit_3() {
    let fixture = PackFixture::minimal(Format::Json);
    let src_dir = fixture.to_temp_dir("cli_pack_nested");
    let src_str = src_dir.path().to_str().expect("utf8");

    // 1. Fresh nested path directly inside <dir> -> Exit 3 (NOT Exit 2!).
    let nested_fresh = src_dir.path().join("out.openhex");
    let res_fresh = run_cli(&[
        "pack",
        src_str,
        "--out",
        nested_fresh.to_str().expect("utf8"),
        "--format",
        "json",
    ]);
    assert_eq!(
        res_fresh.status.code(),
        Some(3),
        "fresh nested --out inside <dir> must exit 3"
    );
    assert!(!nested_fresh.exists());
    let parsed_fresh: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_fresh)).expect("parse nested fresh JSON");
    assert_eq!(parsed_fresh["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed_fresh["error"]["code"], "USAGE_ERROR");

    // 2. Fresh nested path inside a subdirectory of <dir> -> Exit 3.
    let nested_sub = src_dir.path().join("data").join("out.openhex");
    let res_sub = run_cli(&[
        "pack",
        src_str,
        "--out",
        nested_sub.to_str().expect("utf8"),
        "--format",
        "text",
    ]);
    assert_eq!(res_sub.status.code(), Some(3));
    assert!(!nested_sub.exists());
    assert!(!stderr_str(&res_sub).is_empty());

    // 3. Existing nested path inside <dir> -> Exit 3 (must NOT be misclassified as Exit 2 StrayFile!),
    //    and existing file stays untouched.
    let nested_existing = src_dir.path().join("existing_nested.openhex");
    let sentinel = b"NESTED_EXISTING_SENTINEL";
    std::fs::write(&nested_existing, sentinel).expect("write existing nested file");
    let res_existing = run_cli(&[
        "pack",
        src_str,
        "--out",
        nested_existing.to_str().expect("utf8"),
        "--format",
        "json",
    ]);
    assert_eq!(
        res_existing.status.code(),
        Some(3),
        "existing nested --out inside <dir> must exit 3, not Exit 2 StrayFile"
    );
    let parsed_existing: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_existing)).expect("parse nested existing JSON");
    assert_eq!(parsed_existing["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed_existing["error"]["code"], "USAGE_ERROR");
    assert_eq!(
        std::fs::read(&nested_existing).expect("read existing nested"),
        sentinel
    );

    // 4. Non-existent nested parent directory inside <dir> -> Exit 3 USAGE_ERROR
    //    (exercises `is_missing_parent_inside_root` instead of falling through to IO_ERROR).
    let nested_missing_parent = src_dir
        .path()
        .join("nonexistent_sub")
        .join("deeper")
        .join("out.openhex");
    let res_nested_missing = run_cli(&[
        "pack",
        src_str,
        "--out",
        nested_missing_parent.to_str().expect("utf8"),
        "--format",
        "json",
    ]);
    assert_eq!(res_nested_missing.status.code(), Some(3));
    assert!(!nested_missing_parent.exists());
    let parsed_nested_missing: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_nested_missing))
            .expect("parse nested missing-parent JSON");
    assert_eq!(parsed_nested_missing["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed_nested_missing["error"]["code"], "USAGE_ERROR");

    // 5. Non-existent parent directory OUTSIDE <dir> -> Exit 3 IO_ERROR.
    let outside_dir = TempDir::new("cli_pack_outside_missing");
    let outside_missing_parent = outside_dir
        .path()
        .join("missing_parent")
        .join("out.openhex");
    let res_outside_missing = run_cli(&[
        "pack",
        src_str,
        "--out",
        outside_missing_parent.to_str().expect("utf8"),
        "--format",
        "json",
    ]);
    assert_eq!(res_outside_missing.status.code(), Some(3));
    assert!(!outside_missing_parent.exists());
    let parsed_outside_missing: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_outside_missing))
            .expect("parse outside missing-parent JSON");
    assert_eq!(parsed_outside_missing["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed_outside_missing["error"]["code"], "IO_ERROR");
}

#[test]
fn validate_windows_backslash_and_dot_prefix_archives_emit_actionable_non_reflecting_hints() {
    let fixture = PackFixture::minimal(Format::Json);
    let base_files = fixture.render_files();
    let scratch = TempDir::new("cli_path_hints");

    // 1. Archive with Windows backslash separator (e.g., PowerShell Compress-Archive / .NET ZipFile).
    let backslash_entries: Vec<ZipEntrySpec> = base_files
        .iter()
        .map(|(path, bytes)| ZipEntrySpec::File {
            name: path.replace('/', "\\"),
            data: bytes.clone(),
            unix_mode: None,
        })
        .collect();
    let backslash_zip = scratch.path().join("backslash.openhex");
    std::fs::write(&backslash_zip, build_zip_from_entries(&backslash_entries))
        .expect("write backslash archive");

    let res_bs = run_cli(&[
        "validate",
        backslash_zip.to_str().expect("utf8"),
        "--format",
        "json",
    ]);
    assert_eq!(res_bs.status.code(), Some(2));
    let parsed_bs: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_bs)).expect("parse backslash JSON");
    assert_eq!(parsed_bs["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed_bs["error"]["code"], "PATH_INVALID");
    let msg_bs = parsed_bs["error"]["message"].as_str().expect("message str");
    assert!(
        msg_bs.contains("backslash"),
        "expected backslash hint: {msg_bs}"
    );
    assert!(
        msg_bs.contains("open-hex-scenario pack"),
        "expected pack hint: {msg_bs}"
    );
    assert!(parsed_bs["error"].get("file").is_none());

    // 2. Archive with `./` prefix (e.g., `tar -a -cf x.zip .`).
    let dot_entries: Vec<ZipEntrySpec> = base_files
        .iter()
        .map(|(path, bytes)| ZipEntrySpec::File {
            name: format!("./{path}"),
            data: bytes.clone(),
            unix_mode: None,
        })
        .collect();
    let dot_zip = scratch.path().join("dot_prefix.openhex");
    std::fs::write(&dot_zip, build_zip_from_entries(&dot_entries)).expect("write dot archive");

    let res_dot = run_cli(&[
        "validate",
        dot_zip.to_str().expect("utf8"),
        "--format",
        "json",
    ]);
    assert_eq!(res_dot.status.code(), Some(2));
    let parsed_dot: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_dot)).expect("parse dot JSON");
    assert_eq!(parsed_dot["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed_dot["error"]["code"], "PATH_INVALID");
    let msg_dot = parsed_dot["error"]["message"]
        .as_str()
        .expect("message str");
    assert!(
        msg_dot.contains("'.'"),
        "expected dot-segment hint: {msg_dot}"
    );
    assert!(
        msg_dot.contains("open-hex-scenario pack"),
        "expected pack hint: {msg_dot}"
    );
    assert!(parsed_dot["error"].get("file").is_none());
}

#[test]
fn cli_json_canary_secret_non_reflection() {
    // 1. Slug-shaped unknown field in manifest (JSON).
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let mut val = serde_json::to_value(&fix.manifest).expect("to_value");
        val.as_object_mut().expect("obj").insert(
            CANARY_SLUG.to_owned(),
            serde_json::Value::String(CANARY_TOKEN.to_owned()),
        );
        fix.raw_overrides.insert(
            "scenario.json".to_owned(),
            serde_json::to_vec(&val).expect("vec"),
        );
        let dir = fix.to_temp_dir("cli_canary_unknown_field");
        let out = run_cli(&[
            "validate",
            dir.path().to_str().expect("utf8"),
            "--format",
            "json",
        ]);
        assert_eq!(out.status.code(), Some(2));
        let so = stdout_str(&out);
        let se = stderr_str(&out);
        assert_no_canary_in_str("cli json stdout (unknown field)", &so, ALL_CANARIES);
        assert_no_canary_in_str("cli json stderr (unknown field)", &se, ALL_CANARIES);
        let parsed: serde_json::Value = serde_json::from_str(&so).expect("valid json");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
        assert_eq!(parsed["error"]["code"], "UNKNOWN_FIELD");
    }

    // 2. Rejected credential-bearing URL in PackFiles::map.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let mut bad_manifest = fix.manifest.clone();
        bad_manifest.files.map = format!("{CANARY_URL}/map.json");
        fix.raw_overrides.insert(
            "scenario.json".to_owned(),
            serde_json::to_vec(&bad_manifest).expect("vec"),
        );
        let dir = fix.to_temp_dir("cli_canary_bad_path");
        let out = run_cli(&[
            "validate",
            dir.path().to_str().expect("utf8"),
            "--format",
            "json",
        ]);
        assert_eq!(out.status.code(), Some(2));
        let so = stdout_str(&out);
        let se = stderr_str(&out);
        assert_no_canary_in_str("cli json stdout (bad path)", &so, ALL_CANARIES);
        assert_no_canary_in_str("cli json stderr (bad path)", &se, ALL_CANARIES);
        let parsed: serde_json::Value = serde_json::from_str(&so).expect("valid json");
        assert_eq!(parsed["error"]["code"], "PATH_INVALID");
    }

    // 3. TOML syntax error containing canary secrets.
    {
        let mut fix = PackFixture::minimal(Format::Toml);
        fix.raw_overrides.insert(
            "data/weather.toml".to_owned(),
            format!("broken = \"{CANARY_URL}\n{CANARY_SLUG} = \"{CANARY_TOKEN}\"").into_bytes(),
        );
        let dir = fix.to_temp_dir("cli_canary_toml_syntax");
        let out = run_cli(&[
            "validate",
            dir.path().to_str().expect("utf8"),
            "--format",
            "json",
        ]);
        assert_eq!(out.status.code(), Some(2));
        let so = stdout_str(&out);
        let se = stderr_str(&out);
        assert_no_canary_in_str("cli json stdout (toml syntax)", &so, ALL_CANARIES);
        assert_no_canary_in_str("cli json stderr (toml syntax)", &se, ALL_CANARIES);
        let parsed: serde_json::Value = serde_json::from_str(&so).expect("valid json");
        assert_eq!(parsed["error"]["code"], "PARSE_ERROR");
    }

    // 4. Pre-parse clap usage errors under `--format json` / `--format=json` with canary flags:
    //    Exit 3 on stderr (JSON envelope), empty stdout, zero canary reflection (ADVISORY-1).
    for args in [
        vec!["validate", "--format", "json", "--sk_live_canary999", "foo"],
        vec!["validate", "--format=json", "--ghp_secretcanary42"],
    ] {
        let out = run_cli(&args);
        assert_eq!(out.status.code(), Some(3));
        let so = stdout_str(&out);
        let se = stderr_str(&out);
        assert!(
            so.is_empty(),
            "pre-parse clap error under --format json must leave stdout empty, got: {so}"
        );
        assert_no_canary_in_str("cli clap json stdout", &so, ALL_CANARIES);
        assert_no_canary_in_str("cli clap json stderr", &se, ALL_CANARIES);
        let parsed: serde_json::Value =
            serde_json::from_str(&se).expect("pre-parse clap --format json stderr must be JSON");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
        assert_eq!(parsed["error"]["code"], "USAGE_ERROR");
    }

    // 4b. Pre-parse clap usage errors under default `--format text` and explicit `--format text`
    //     with canary flags: Exit 3, empty stdout, zero canary reflection in stderr (TEST-009).
    for args in [
        vec!["validate", "--sk_live_canary999", "foo"],
        vec!["validate", "--format", "text", "--ghp_secretcanary42"],
        vec!["pack", "--https://user:canarytok@host/v1"],
    ] {
        let out = run_cli(&args);
        assert_eq!(out.status.code(), Some(3));
        let so = stdout_str(&out);
        let se = stderr_str(&out);
        assert!(
            so.is_empty(),
            "pre-parse clap error under text format must leave stdout empty, got: {so}"
        );
        assert!(
            !se.is_empty(),
            "pre-parse clap error under text format must emit diagnostic on stderr"
        );
        assert_no_canary_in_str("cli clap text stdout", &so, ALL_CANARIES);
        assert_no_canary_in_str("cli clap text stderr", &se, ALL_CANARIES);
    }

    // 5. Missing-path `validate <CANARY_PATH>` and `pack <CANARY_DIR> --out <CANARY_OUT>`
    //    must exit 3 without reflecting canary path names in stdout or stderr (ADVISORY-1).
    {
        let scratch = TempDir::new("cli_canary_missing_paths");
        let missing_dir = scratch.path().join(format!("missing_{CANARY_SLUG}"));
        let missing_out = scratch.path().join(format!("out_{CANARY_TOKEN}.openhex"));
        let dir_str = missing_dir.to_str().expect("utf8");
        let out_str = missing_out.to_str().expect("utf8");

        for fmt in ["text", "json"] {
            let val_out = run_cli(&["validate", dir_str, "--format", fmt]);
            assert_eq!(val_out.status.code(), Some(3));
            let so = stdout_str(&val_out);
            let se = stderr_str(&val_out);
            assert_no_canary_in_str("cli validate missing path stdout", &so, ALL_CANARIES);
            assert_no_canary_in_str("cli validate missing path stderr", &se, ALL_CANARIES);
            if fmt == "json" {
                let parsed: serde_json::Value =
                    serde_json::from_str(&so).expect("validate missing path JSON");
                assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
                assert_eq!(parsed["error"]["code"], "IO_ERROR");
            }

            let pack_out = run_cli(&["pack", dir_str, "--out", out_str, "--format", fmt]);
            assert_eq!(pack_out.status.code(), Some(3));
            let so = stdout_str(&pack_out);
            let se = stderr_str(&pack_out);
            assert_no_canary_in_str("cli pack missing path stdout", &so, ALL_CANARIES);
            assert_no_canary_in_str("cli pack missing path stderr", &se, ALL_CANARIES);
            if fmt == "json" {
                let parsed: serde_json::Value =
                    serde_json::from_str(&so).expect("pack missing path JSON");
                assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
                assert_eq!(parsed["error"]["code"], "IO_ERROR");
            }
        }
    }
}

#[test]
fn validate_regular_file_with_trailing_separator_rejected_exit_3() {
    let fixture = PackFixture::minimal(Format::Json);
    let holder = TempDir::new("cli_file_trailing_sep");
    let archive_path = holder.path().join("mini.openhex");
    std::fs::write(&archive_path, fixture.to_zip_bytes()).expect("write mini.openhex");

    let base = archive_path.to_str().expect("utf8");
    let mut bad_args = vec![format!("{base}/")];
    if cfg!(windows) {
        bad_args.push(format!("{base}\\"));
    }

    for path_arg in &bad_args {
        let out_json = run_cli(&["validate", path_arg, "--format", "json"]);
        assert_eq!(
            out_json.status.code(),
            Some(3),
            "regular file with trailing separator `{path_arg}` must exit 3"
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout_str(&out_json)).expect("parse IO_ERROR json");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
        assert_eq!(parsed["error"]["code"], "IO_ERROR");

        let out_text = run_cli(&["validate", path_arg, "--format", "text"]);
        assert_eq!(out_text.status.code(), Some(3));
        assert!(!stderr_str(&out_text).is_empty());
    }
}

#[cfg(windows)]
#[test]
fn windows_cli_root_junction_trailing_sep_rejected() {
    let pack_dir = PackFixture::minimal(Format::Json).to_temp_dir("cli_win_junc_target");
    let holder = TempDir::new("cli_win_junc_holder");
    let root_junction = holder.path().join("root_junc");
    let status = Command::new("cmd")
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

    let out_dir = TempDir::new("cli_win_junc_out");
    let out_file = out_dir.path().join("blocked.openhex");
    let out_str = out_file.to_str().expect("utf8");
    let base = root_junction.to_str().expect("utf8").to_owned();
    let variants = [
        base.clone(),
        format!("{base}\\"),
        format!("{base}/"),
        format!("{base}\\."),
    ];

    let mut runs = Vec::new();
    for arg in &variants {
        runs.push((
            "validate",
            arg.clone(),
            run_cli(&["validate", arg, "--format", "json"]),
        ));
        runs.push((
            "pack",
            arg.clone(),
            run_cli(&["pack", arg, "--out", out_str, "--format", "json"]),
        ));
    }
    let _ = std::fs::remove_dir(&root_junction);

    for (cmd, arg, output) in runs {
        assert_eq!(
            output.status.code(),
            Some(2),
            "CLI {cmd} on root NTFS junction `{arg}` must exit 2"
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout_str(&output)).expect("parse SYMLINK_REJECTED json");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
        assert_eq!(parsed["error"]["code"], "SYMLINK_REJECTED");
    }
    assert!(!out_file.exists());
}

#[test]
fn pack_rejects_regular_file_input_and_existing_directory_out_exit_3() {
    let fixture = PackFixture::minimal(Format::Json);
    let src_dir = fixture.to_temp_dir("cli_pack_edge_src");
    let scratch = TempDir::new("cli_pack_edge_scratch");

    // 1. `pack <regular_file>` -> Exit 3 under both text and json, output not created (TEST-009).
    let regular_file = scratch.path().join("not_a_dir.openhex");
    std::fs::write(&regular_file, fixture.to_zip_bytes()).expect("write regular file");
    let blocked_out = scratch.path().join("from_regular_file.openhex");
    let reg_str = regular_file.to_str().expect("utf8");
    let blocked_str = blocked_out.to_str().expect("utf8");

    let reg_text = run_cli(&["pack", reg_str, "--out", blocked_str, "--format", "text"]);
    assert_eq!(reg_text.status.code(), Some(3));
    assert!(stdout_str(&reg_text).is_empty());
    assert!(!stderr_str(&reg_text).is_empty());
    assert!(!blocked_out.exists());

    let reg_json = run_cli(&["pack", reg_str, "--out", blocked_str, "--format", "json"]);
    assert_eq!(reg_json.status.code(), Some(3));
    assert!(stderr_str(&reg_json).is_empty());
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&reg_json)).expect("parse USAGE_ERROR json");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed["error"]["code"], "USAGE_ERROR");
    assert!(!blocked_out.exists());

    // 2. Existing directory as `--out` -> Exit 3, directory contents untouched (TEST-009).
    let existing_out_dir = scratch.path().join("out_is_existing_dir");
    std::fs::create_dir_all(&existing_out_dir).expect("mkdir out_is_existing_dir");
    let dir_sentinel = existing_out_dir.join("keep.txt");
    std::fs::write(&dir_sentinel, b"DIR_SENTINEL").expect("write dir sentinel");
    let src_str = src_dir.path().to_str().expect("utf8");
    let out_dir_str = existing_out_dir.to_str().expect("utf8");

    let dir_text = run_cli(&["pack", src_str, "--out", out_dir_str, "--format", "text"]);
    assert_eq!(dir_text.status.code(), Some(3));
    assert!(stdout_str(&dir_text).is_empty());
    assert!(!stderr_str(&dir_text).is_empty());
    assert_eq!(
        std::fs::read(&dir_sentinel).expect("read dir sentinel"),
        b"DIR_SENTINEL"
    );

    let dir_json = run_cli(&["pack", src_str, "--out", out_dir_str, "--format", "json"]);
    assert_eq!(dir_json.status.code(), Some(3));
    assert!(stderr_str(&dir_json).is_empty());
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&dir_json)).expect("parse dir out USAGE_ERROR json");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed["error"]["code"], "USAGE_ERROR");
    assert_eq!(
        std::fs::read(&dir_sentinel).expect("read dir sentinel"),
        b"DIR_SENTINEL"
    );
}

#[cfg(windows)]
#[test]
fn windows_cli_pack_rejects_junction_out_exit_3() {
    let fixture = PackFixture::minimal(Format::Json);
    let src_dir = fixture.to_temp_dir("cli_pack_junc_out_src");
    let scratch = TempDir::new("cli_pack_junc_out_scratch");
    let src_str = src_dir.path().to_str().expect("utf8");

    let junc_target = scratch.path().join("out_junc_target");
    std::fs::create_dir_all(&junc_target).expect("mkdir junc target");
    let target_sentinel = junc_target.join("sentinel.txt");
    std::fs::write(&target_sentinel, b"JUNCTION_TARGET_SENTINEL").expect("write sentinel");
    let out_junction = scratch.path().join("out_junction.openhex");
    let status = Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &out_junction.to_string_lossy(),
            &junc_target.to_string_lossy(),
        ])
        .status()
        .expect("spawn cmd mklink /J for --out junction");
    assert!(status.success(), "mklink /J for --out must succeed");

    let out_junc_str = out_junction.to_str().expect("utf8");
    let res_text = run_cli(&["pack", src_str, "--out", out_junc_str, "--format", "text"]);
    let res_json = run_cli(&["pack", src_str, "--out", out_junc_str, "--format", "json"]);
    let _ = std::fs::remove_dir(&out_junction);

    assert_eq!(res_text.status.code(), Some(3));
    assert!(stdout_str(&res_text).is_empty());
    assert!(!stderr_str(&res_text).is_empty());

    assert_eq!(res_json.status.code(), Some(3));
    assert!(stderr_str(&res_json).is_empty());
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_json)).expect("parse junction --out json");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed["error"]["code"], "USAGE_ERROR");
    assert_eq!(
        std::fs::read(&target_sentinel).expect("read junction target sentinel"),
        b"JUNCTION_TARGET_SENTINEL"
    );
}

#[cfg(unix)]
#[test]
fn unix_cli_pack_rejects_symlink_out_exit_3() {
    let fixture = PackFixture::minimal(Format::Json);
    let src_dir = fixture.to_temp_dir("cli_pack_sym_out_src");
    let scratch = TempDir::new("cli_pack_sym_out_scratch");
    let src_str = src_dir.path().to_str().expect("utf8");

    let target_file = scratch.path().join("symlink_target.openhex");
    std::fs::write(&target_file, b"SYMLINK_TARGET_SENTINEL").expect("write target file");
    let out_link = scratch.path().join("out_symlink.openhex");
    std::os::unix::fs::symlink(&target_file, &out_link).expect("create --out symlink");

    let out_link_str = out_link.to_str().expect("utf8");
    let res_text = run_cli(&["pack", src_str, "--out", out_link_str, "--format", "text"]);
    assert_eq!(res_text.status.code(), Some(3));
    assert!(stdout_str(&res_text).is_empty());
    assert!(!stderr_str(&res_text).is_empty());

    let res_json = run_cli(&["pack", src_str, "--out", out_link_str, "--format", "json"]);
    assert_eq!(res_json.status.code(), Some(3));
    assert!(stderr_str(&res_json).is_empty());
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&res_json)).expect("parse symlink --out json");
    assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
    assert_eq!(parsed["error"]["code"], "USAGE_ERROR");
    assert_eq!(
        std::fs::read(&target_file).expect("read symlink target sentinel"),
        b"SYMLINK_TARGET_SENTINEL"
    );
}

#[cfg(windows)]
#[test]
fn windows_cli_verbatim_dot_valid_pack_and_root_junction() {
    let pack_dir = PackFixture::minimal(Format::Json).to_temp_dir("cli_win_verbatim_valid");
    let expected = load_from_dir(pack_dir.path()).expect("baseline load_from_dir");
    let expected_hex = expected.bundle_hash.to_hex();

    let canon_pack = std::fs::canonicalize(pack_dir.path()).expect("canonicalize valid pack");
    let canon_pack_str = canon_pack.to_string_lossy().into_owned();
    assert!(
        canon_pack_str.starts_with(r"\\?\"),
        "expected Windows verbatim prefix, got `{canon_pack_str}`"
    );
    let verbatim_valid_dot = format!(r"{canon_pack_str}\.");

    // 1. CLI validate & pack on verbatim `\\?\...\valid_pack\.` succeed with Exit 0 (CODE-004).
    let out_dir = TempDir::new("cli_win_verbatim_out");
    let out_ok = out_dir.path().join("verbatim_ok.openhex");
    let out_ok_str = out_ok.to_str().expect("utf8");

    let val_ok = run_cli(&["validate", &verbatim_valid_dot, "--format", "json"]);
    assert_eq!(val_ok.status.code(), Some(0));
    let val_parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&val_ok)).expect("parse verbatim validate json");
    assert_eq!(val_parsed["ok"], serde_json::Value::Bool(true));
    assert_eq!(val_parsed["bundle_hash"], expected_hex);

    let pack_ok = run_cli(&[
        "pack",
        &verbatim_valid_dot,
        "--out",
        out_ok_str,
        "--format",
        "json",
    ]);
    assert_eq!(pack_ok.status.code(), Some(0));
    let pack_parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&pack_ok)).expect("parse verbatim pack json");
    assert_eq!(pack_parsed["ok"], serde_json::Value::Bool(true));
    assert_eq!(pack_parsed["bundle_hash"], expected_hex);
    assert!(out_ok.is_file());

    // 2. CLI validate & pack on verbatim `\\?\...\root_junction\.` fail with Exit 2 SYMLINK_REJECTED (CODE-004).
    let holder = TempDir::new("cli_win_verbatim_junc_holder");
    let root_junction = holder.path().join("root_junction");
    let status = Command::new("cmd")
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

    let canon_holder = std::fs::canonicalize(holder.path()).expect("canonicalize holder");
    let canon_holder_str = canon_holder.to_string_lossy().into_owned();
    let verbatim_junc_dot = format!(r"{canon_holder_str}\root_junction\.");
    let out_blocked = out_dir.path().join("verbatim_blocked.openhex");
    let out_blocked_str = out_blocked.to_str().expect("utf8");

    let val_junc = run_cli(&["validate", &verbatim_junc_dot, "--format", "json"]);
    let pack_junc = run_cli(&[
        "pack",
        &verbatim_junc_dot,
        "--out",
        out_blocked_str,
        "--format",
        "json",
    ]);
    let _ = std::fs::remove_dir(&root_junction);

    for (cmd, output) in [("validate", val_junc), ("pack", pack_junc)] {
        assert_eq!(
            output.status.code(),
            Some(2),
            "CLI {cmd} on verbatim junction `{verbatim_junc_dot}` must exit 2"
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout_str(&output)).expect("parse SYMLINK_REJECTED json");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
        assert_eq!(parsed["error"]["code"], "SYMLINK_REJECTED");
    }
    assert!(!out_blocked.exists());
}

#[cfg(unix)]
#[test]
fn unix_cli_root_symlink_trailing_sep_rejected() {
    let pack_dir = PackFixture::minimal(Format::Json).to_temp_dir("cli_unix_sym_target");
    let holder = TempDir::new("cli_unix_sym_holder");
    let root_link = holder.path().join("root_sym");
    std::os::unix::fs::symlink(pack_dir.path(), &root_link).expect("create symlink");

    let out_dir = TempDir::new("cli_unix_sym_out");
    let out_file = out_dir.path().join("blocked.openhex");
    let out_str = out_file.to_str().expect("utf8");
    let base = root_link.to_str().expect("utf8").to_owned();
    for arg in [base.clone(), format!("{base}/"), format!("{base}/.")] {
        let val_out = run_cli(&["validate", &arg, "--format", "json"]);
        assert_eq!(val_out.status.code(), Some(2));
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout_str(&val_out)).expect("parse SYMLINK_REJECTED json");
        assert_eq!(parsed["error"]["code"], "SYMLINK_REJECTED");

        let pack_out = run_cli(&["pack", &arg, "--out", out_str, "--format", "json"]);
        assert_eq!(pack_out.status.code(), Some(2));
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout_str(&pack_out)).expect("parse SYMLINK_REJECTED json");
        assert_eq!(parsed["error"]["code"], "SYMLINK_REJECTED");
    }
    assert!(!out_file.exists());
}

#[test]
fn all_error_codes_map_to_expected_cli_exit_code() {
    const ALL_CODES: [ErrorCode; 18] = [
        ErrorCode::MissingManifest,
        ErrorCode::AmbiguousManifest,
        ErrorCode::VersionMismatch,
        ErrorCode::UnsupportedFormat,
        ErrorCode::PathInvalid,
        ErrorCode::SymlinkRejected,
        ErrorCode::CaseCollision,
        ErrorCode::DuplicateEntry,
        ErrorCode::StrayFile,
        ErrorCode::SizeLimitExceeded,
        ErrorCode::EntryLimitExceeded,
        ErrorCode::DuplicateKey,
        ErrorCode::UnknownField,
        ErrorCode::ParseError,
        ErrorCode::InvalidAsset,
        ErrorCode::ValidationFailed,
        ErrorCode::IoError,
        ErrorCode::UsageError,
    ];

    let unique: std::collections::BTreeSet<ErrorCode> = ALL_CODES.into_iter().collect();
    assert_eq!(unique.len(), ALL_CODES.len());

    for code in ALL_CODES {
        let expected = match code {
            ErrorCode::IoError | ErrorCode::UsageError => 3,
            ErrorCode::MissingManifest
            | ErrorCode::AmbiguousManifest
            | ErrorCode::VersionMismatch
            | ErrorCode::UnsupportedFormat
            | ErrorCode::PathInvalid
            | ErrorCode::SymlinkRejected
            | ErrorCode::CaseCollision
            | ErrorCode::DuplicateEntry
            | ErrorCode::StrayFile
            | ErrorCode::SizeLimitExceeded
            | ErrorCode::EntryLimitExceeded
            | ErrorCode::DuplicateKey
            | ErrorCode::UnknownField
            | ErrorCode::ParseError
            | ErrorCode::InvalidAsset
            | ErrorCode::ValidationFailed => 2,
        };
        assert_eq!(
            code.cli_exit_code(),
            expected,
            "unexpected CLI exit code for {code:?}"
        );
    }
}

#[test]
fn cli_parse_error_json_envelope_reports_one_based_line_and_column() {
    // 1. Multi-line JSON syntax error reports numeric 1-based line & column in --format json.
    {
        let mut fix = PackFixture::minimal(Format::Json);
        let raw_json = "{\n  \"zones\": {\n    \"t\": { \"name\": \"Café—\", \"initial_weather\": ! }\n  }\n}\n";
        fix.raw_overrides
            .insert("data/weather.json".to_owned(), raw_json.as_bytes().to_vec());
        let dir = fix.to_temp_dir("cli_parse_err_json");
        let out = run_cli(&[
            "validate",
            dir.path().to_str().expect("utf8"),
            "--format",
            "json",
        ]);
        assert_eq!(out.status.code(), Some(2));
        assert!(stderr_str(&out).is_empty());
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout_str(&out)).expect("parse JSON error envelope");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
        assert_eq!(parsed["error"]["code"], "PARSE_ERROR");
        assert_eq!(parsed["error"]["file"], "data/weather.json");
        assert!(
            parsed["error"]["line"].as_u64().is_some_and(|n| n >= 1),
            "expected numeric line >= 1 in JSON envelope: {parsed}"
        );
        assert!(
            parsed["error"]["column"].as_u64().is_some_and(|n| n >= 1),
            "expected numeric column >= 1 in JSON envelope: {parsed}"
        );
    }

    // 2. Multi-line TOML syntax error reports numeric 1-based line & column in --format json.
    {
        let mut fix = PackFixture::minimal(Format::Toml);
        let raw_toml = "[zones.temperate]\nname = \"Café—\" bad_token\n";
        fix.raw_overrides
            .insert("data/weather.toml".to_owned(), raw_toml.as_bytes().to_vec());
        let dir = fix.to_temp_dir("cli_parse_err_toml");
        let out = run_cli(&[
            "validate",
            dir.path().to_str().expect("utf8"),
            "--format",
            "json",
        ]);
        assert_eq!(out.status.code(), Some(2));
        assert!(stderr_str(&out).is_empty());
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout_str(&out)).expect("parse TOML error envelope");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(false));
        assert_eq!(parsed["error"]["code"], "PARSE_ERROR");
        assert_eq!(parsed["error"]["file"], "data/weather.toml");
        assert!(
            parsed["error"]["line"].as_u64().is_some_and(|n| n >= 1),
            "expected numeric line >= 1 in TOML error JSON envelope: {parsed}"
        );
        assert!(
            parsed["error"]["column"].as_u64().is_some_and(|n| n >= 1),
            "expected numeric column >= 1 in TOML error JSON envelope: {parsed}"
        );
    }
}

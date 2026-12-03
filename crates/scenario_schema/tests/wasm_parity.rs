#![cfg(target_arch = "wasm32")]

mod common;

use std::collections::BTreeSet;

use common::{
    Format, PackFixture, ZipEntrySpec, assert_minimal_loaded_parity, assert_no_canary_in_error,
    build_single_stored_zip_raw, build_zip_from_entries, gameplay_mutation_variants,
    make_deep_slash_path, make_valid_png, manual_canonical_bundle_hash, minimal_valid_zip_bytes,
};
use scenario_schema::{
    ErrorCode, MAX_REL_PATH_BYTES, MAX_REL_PATH_SEGMENTS, compute_bundle_hash, load_from_zip_bytes,
};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn wasm_json_and_toml_yield_identical_bundle_and_canonical_hash() {
    let json_bytes = minimal_valid_zip_bytes(Format::Json);
    let toml_bytes = minimal_valid_zip_bytes(Format::Toml);

    let json_loaded = load_from_zip_bytes(&json_bytes).expect("wasm load JSON zip");
    let toml_loaded = load_from_zip_bytes(&toml_bytes).expect("wasm load TOML zip");

    assert_eq!(json_loaded.bundle, toml_loaded.bundle);
    assert_eq!(json_loaded.bundle_hash, toml_loaded.bundle_hash);
    assert!(json_loaded.warnings.is_empty());
    assert!(toml_loaded.warnings.is_empty());

    assert_minimal_loaded_parity(&json_loaded);
    assert_minimal_loaded_parity(&toml_loaded);

    let computed = compute_bundle_hash(&json_loaded.bundle).expect("wasm compute_bundle_hash");
    let manual = manual_canonical_bundle_hash(&json_loaded.bundle);
    assert_eq!(json_loaded.bundle_hash, computed);
    assert_eq!(json_loaded.bundle_hash, manual);
}

#[wasm_bindgen_test]
fn wasm_hash_invariant_across_metadata_and_assets() {
    let base = load_from_zip_bytes(&minimal_valid_zip_bytes(Format::Json)).expect("base load");

    let mut variant = PackFixture::minimal(Format::Toml).with_valid_assets();
    variant.manifest.display_name = "WASM Cosmetic Variant".to_owned();
    variant.manifest.license = Some("CC-BY-4.0".to_owned());
    variant.manifest.attribution = None;
    variant
        .extra_files
        .insert("LICENSE".to_owned(), b"CC-BY-4.0".to_vec());
    variant
        .extra_files
        .insert("README.md".to_owned(), b"# WASM variant\n".to_vec());

    let loaded = load_from_zip_bytes(&variant.to_zip_bytes()).expect("wasm variant load");
    assert_eq!(loaded.bundle, base.bundle);
    assert_eq!(loaded.bundle_hash, base.bundle_hash);
    assert!(loaded.assets.is_some());
}

#[wasm_bindgen_test]
fn wasm_bundle_hash_changes_on_canonical_gameplay_mutations() {
    let base = load_from_zip_bytes(&minimal_valid_zip_bytes(Format::Json)).expect("base load");
    let variants = gameplay_mutation_variants();
    let mut distinct_hashes = BTreeSet::new();

    for (label, variant) in &variants {
        let mutated = load_from_zip_bytes(&variant.to_zip_bytes())
            .unwrap_or_else(|err| panic!("wasm load gameplay mutation `{label}`: {err}"));
        assert_ne!(
            mutated.bundle_hash, base.bundle_hash,
            "wasm mutation `{label}` must alter ScenarioBundleHash"
        );
        let recomputed = compute_bundle_hash(&mutated.bundle)
            .unwrap_or_else(|err| panic!("wasm compute_bundle_hash for `{label}`: {err}"));
        let manual = manual_canonical_bundle_hash(&mutated.bundle);
        assert_eq!(mutated.bundle_hash, recomputed);
        assert_eq!(mutated.bundle_hash, manual);
        distinct_hashes.insert(mutated.bundle_hash);
    }

    assert_eq!(distinct_hashes.len(), variants.len());
}

#[wasm_bindgen_test]
fn wasm_panic_free_rejections() {
    // 1. Malformed / empty / truncated ZIP buffers return ParseError without panicking (TEST-014).
    let empty_err = load_from_zip_bytes(b"").expect_err("empty zip must fail");
    assert_eq!(empty_err.code, ErrorCode::ParseError);

    let garbage_err =
        load_from_zip_bytes(b"not a zip archive at all").expect_err("garbage zip must fail");
    assert_eq!(garbage_err.code, ErrorCode::ParseError);

    let valid_zip = minimal_valid_zip_bytes(Format::Json);
    let truncated_err = load_from_zip_bytes(&valid_zip[..valid_zip.len() / 2])
        .expect_err("truncated zip must fail");
    assert_eq!(truncated_err.code, ErrorCode::ParseError);

    // 2. Path traversal entry returns PathInvalid without panicking.
    let traversal_zip = build_zip_from_entries(&[ZipEntrySpec::File {
        name: "../escape.json".to_owned(),
        data: b"{}".to_vec(),
        unix_mode: None,
    }]);
    let err = load_from_zip_bytes(&traversal_zip).expect_err("path traversal must fail");
    assert_eq!(err.code, ErrorCode::PathInvalid);

    // 3. Unknown field with canary secret returns UnknownField and does not reflect canary.
    let canary = "sk_live_wasmcanary999";
    let mut unknown_fix = PackFixture::minimal(Format::Json);
    let mut val = serde_json::to_value(&unknown_fix.manifest).expect("manifest value");
    val.as_object_mut().expect("obj").insert(
        canary.to_owned(),
        serde_json::Value::String("secret".to_owned()),
    );
    unknown_fix.raw_overrides.insert(
        "scenario.json".to_owned(),
        serde_json::to_vec(&val).expect("vec"),
    );
    let err = load_from_zip_bytes(&unknown_fix.to_zip_bytes()).expect_err("unknown field");
    assert_eq!(err.code, ErrorCode::UnknownField);
    assert_no_canary_in_error(&err, &[canary]);

    // 4. Duplicate JSON keys (nested GrantResources::materials) returns DuplicateKey.
    let mut dup_fix = PackFixture::minimal(Format::Json);
    let ev_json = serde_json::to_string(&dup_fix.events).expect("events json");
    let dup_ev = ev_json.replacen("\"steel\":50", "\"steel\":50,\"steel\":60", 1);
    assert_ne!(dup_ev, ev_json);
    dup_fix
        .raw_overrides
        .insert("data/events.json".to_owned(), dup_ev.into_bytes());
    let err = load_from_zip_bytes(&dup_fix.to_zip_bytes()).expect_err("duplicate JSON key");
    assert_eq!(err.code, ErrorCode::DuplicateKey);

    // 5. Oversized 4097x4096 PNG returns InvalidAsset.
    let mut big_png_fix = PackFixture::minimal(Format::Json).with_valid_assets();
    let atlas = big_png_fix
        .assets
        .as_mut()
        .expect("assets")
        .atlases
        .get_mut("main")
        .expect("main");
    atlas.width = 4_097;
    atlas.height = 4_096;
    big_png_fix
        .png_files
        .insert("assets/main.png".to_owned(), make_valid_png(4_097, 4_096));
    let err = load_from_zip_bytes(&big_png_fix.to_zip_bytes()).expect_err("4097x4096 PNG");
    assert_eq!(err.code, ErrorCode::InvalidAsset);

    // 6. VersionMismatch on bad schema_version.
    let mut bad_ver = PackFixture::minimal(Format::Json);
    bad_ver.manifest.schema_version = "9.9".to_owned();
    let err = load_from_zip_bytes(&bad_ver.to_zip_bytes()).expect_err("VersionMismatch");
    assert_eq!(err.code, ErrorCode::VersionMismatch);
}

#[wasm_bindgen_test]
fn wasm_path_byte_and_segment_caps_fail_fast_with_zero_reflection() {
    let canary = "sk_live_wasmcanary999";

    // 1. 65,535-byte slash-heavy "a/a/.../a/<canary>" entry fails fast with PathInvalid (CODE-001).
    let deep_65k = make_deep_slash_path(65_535, canary);
    let zip_65k = build_single_stored_zip_raw(deep_65k.as_bytes(), b"{}");
    let err = load_from_zip_bytes(&zip_65k).expect_err("65,535-byte path must fail");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_eq!(err.file, None);
    assert_no_canary_in_error(&err, &[canary]);

    // 2. Path exceeding MAX_REL_PATH_BYTES (1,025 bytes) fails with PathInvalid & zero reflection.
    let suffix = format!("_{canary}.json");
    let over_bytes_path = format!(
        "{}{suffix}",
        "p".repeat(MAX_REL_PATH_BYTES + 1 - suffix.len())
    );
    assert_eq!(over_bytes_path.len(), MAX_REL_PATH_BYTES + 1);
    let zip_over_bytes = build_zip_from_entries(&[ZipEntrySpec::File {
        name: over_bytes_path,
        data: b"{}".to_vec(),
        unix_mode: None,
    }]);
    let err = load_from_zip_bytes(&zip_over_bytes).expect_err("1,025-byte path must fail");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_eq!(err.file, None);
    assert_no_canary_in_error(&err, &[canary]);

    // 3. Path exceeding MAX_REL_PATH_SEGMENTS (33 segments) fails with PathInvalid & zero reflection.
    let over_segments_path = format!("{}{canary}.json", "d/".repeat(MAX_REL_PATH_SEGMENTS));
    assert_eq!(
        over_segments_path.split('/').count(),
        MAX_REL_PATH_SEGMENTS + 1
    );
    let zip_over_segments = build_zip_from_entries(&[ZipEntrySpec::File {
        name: over_segments_path,
        data: b"{}".to_vec(),
        unix_mode: None,
    }]);
    let err = load_from_zip_bytes(&zip_over_segments).expect_err("33-segment path must fail");
    assert_eq!(err.code, ErrorCode::PathInvalid);
    assert_eq!(err.file, None);
    assert_no_canary_in_error(&err, &[canary]);
}

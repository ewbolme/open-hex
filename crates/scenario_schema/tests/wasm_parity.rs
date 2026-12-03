#![cfg(target_arch = "wasm32")]

mod common;

use common::{
    Format, PackFixture, ZipEntrySpec, assert_minimal_loaded_parity, assert_no_canary_in_error,
    build_zip_from_entries, make_valid_png, manual_canonical_bundle_hash, minimal_valid_zip_bytes,
};
use scenario_schema::{ErrorCode, compute_bundle_hash, load_from_zip_bytes};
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
fn wasm_panic_free_rejections() {
    // 1. Malformed / empty / truncated ZIP buffers return Err without panicking.
    assert!(load_from_zip_bytes(b"").is_err());
    assert!(load_from_zip_bytes(b"not a zip archive at all").is_err());
    let valid_zip = minimal_valid_zip_bytes(Format::Json);
    assert!(load_from_zip_bytes(&valid_zip[..valid_zip.len() / 2]).is_err());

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

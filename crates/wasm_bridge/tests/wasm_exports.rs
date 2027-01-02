//! The exports of the module on `wasm32` under Node (INV-6, INV-7): results and failures come back
//! as values, and bytes are copies that outlive every change of the linear memory.

#![cfg(target_arch = "wasm32")]

mod common;

use common::bridge::{BOTH_SIDES, archive_of, start_request};
use common::protocol_fixtures::sandbox_bundle;
use js_sys::{Object, Reflect, Uint8Array, WebAssembly};
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::wasm_bindgen_test;
use wasm_bridge::{CallOutcome, WasmBridgeExports};

/// Bytes of one page of linear memory.
const PAGE_BYTES: u32 = 65_536;

/// Parses the text of a call that gives text, and checks that it gives nothing else.
fn text_of(outcome: &CallOutcome) -> Value {
    assert_eq!(outcome.error_json(), None);
    assert_eq!(outcome.bytes(), None);
    let text = outcome.text().expect("the call gives text");
    serde_json::from_str(&text).expect("the text is JSON")
}

/// Creates the exported bridge with a match on the sandbox.
fn exports_with_match() -> WasmBridgeExports {
    let mut exports = WasmBridgeExports::new();
    text_of(&exports.load_scenario(&archive_of(&sandbox_bundle())));
    text_of(&exports.start_match(&start_request(BOTH_SIDES).to_string()));
    exports
}

/// Returns the linear memory of the module.
fn linear_memory() -> WebAssembly::Memory {
    wasm_bindgen::memory().unchecked_into()
}

/// A result comes back as text and can be read again.
#[wasm_bindgen_test]
fn result_comes_back_as_text() {
    let status = text_of(&exports_with_match().get_match_status());
    assert_eq!(status["active_power"], "uk");
}

/// An envelope request is answered as text, its own error included.
#[wasm_bindgen_test]
fn envelope_answers_come_back_as_text() {
    let mut exports = exports_with_match();
    let response = text_of(&exports.handle_request(r#"{"op":"begin_stage2"}"#));
    assert_eq!(response["kind"], "stage2_started");
    let response = text_of(&exports.handle_transport_request("no request"));
    assert_eq!(response["kind"], "error");
}

/// A failure is a value with the error in it. The test reads it, so the call has not thrown.
#[wasm_bindgen_test]
fn failure_comes_back_as_a_value() {
    let outcome = WasmBridgeExports::new().get_match_status();
    let error_json = outcome.error_json().expect("the call is refused");
    let error: Value = serde_json::from_str(&error_json).expect("the error is JSON");
    assert_eq!(error["code"], "MATCH_NOT_OPEN");
    assert_eq!((outcome.text(), outcome.bytes()), (None, None));
}

/// A call that gives nothing has neither a result nor an error.
#[wasm_bindgen_test]
fn call_without_a_result_gives_nothing() {
    let outcome = exports_with_match().close_match();
    assert_eq!(
        (outcome.error_json(), outcome.text(), outcome.bytes()),
        (None, None, None)
    );
}

/// The bytes that JavaScript gets stay as they are when the linear memory grows and the match they
/// came from is gone.
#[wasm_bindgen_test]
fn bytes_are_a_copy_outside_the_linear_memory() {
    let mut exports = exports_with_match();
    let outcome = JsValue::from(exports.save_match());
    let save: Uint8Array = Reflect::get(&outcome, &JsValue::from_str("bytes"))
        .expect("the outcome has a property for bytes")
        .unchecked_into();
    let before = save.to_vec();
    assert!(before.starts_with(b"OHSV"));
    assert!(!Object::is(&save.buffer(), &linear_memory().buffer()));

    drop(exports);
    assert_ne!(linear_memory().grow(1), u32::MAX);
    assert_eq!(save.to_vec(), before);
}

/// The memory figure is the size of the linear memory.
#[wasm_bindgen_test]
fn memory_statistics_give_the_size_of_the_linear_memory() {
    let mut exports = exports_with_match();
    let statistics = text_of(&exports.get_memory_statistics());
    let buffer: js_sys::ArrayBuffer = linear_memory().buffer().unchecked_into();
    let pages = buffer.byte_length() / PAGE_BYTES;
    assert_eq!(statistics, json!({ "linear_memory_pages": pages }));
}

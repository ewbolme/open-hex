//! Contract tests for the free function `scan_text_for_credentials`: it takes a text of any length,
//! also one over the limit of a dispatch, and runs the `CINV-3` scan over all of it (`INV-3`).

use match_protocol::{MAX_DISPATCH_TEXT_BYTES, MatchProtocolErrorCode, scan_text_for_credentials};

/// Ordinary staff prose that is longer than the text of a dispatch may be.
fn overlong_staff_report() -> String {
    let sentence = "The 2nd Army holds the river line @ dawn and asks for fuel. ";
    sentence.repeat(MAX_DISPATCH_TEXT_BYTES / sentence.len() + 1)
}

/// A credential is refused even where it stands behind the length limit of a dispatch.
#[test]
fn credential_at_the_end_of_an_overlong_text_is_rejected() {
    let text = overlong_staff_report() + "//staff:password@host";
    let error = scan_text_for_credentials(&text).expect_err("the text holds a credential");
    assert_eq!(error.code, MatchProtocolErrorCode::CredentialRejected);
}

/// The scan has no length limit of its own: an overlong text without a credential passes.
#[test]
fn ordinary_overlong_text_is_accepted() {
    let text = overlong_staff_report();
    assert!(text.len() > MAX_DISPATCH_TEXT_BYTES);
    assert_eq!(scan_text_for_credentials(&text), Ok(()));
}

//! Every authoring check on the released pack, which must be sound (goal G-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::{released_pack, run_release_check};
use europe_atlantic_harness::AuthoringCheck;

/// Checks that none of the eleven authoring checks finds a fault in the released pack.
#[test]
fn released_pack_passes_every_authoring_check() {
    let pack = released_pack();
    for check in AuthoringCheck::ALL {
        let failures = run_release_check(check, &pack);
        assert!(failures.is_empty(), "{check:?}: {failures:#?}");
    }
}

//! Seats in another process that the system cannot start (design §2.5; G-2).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::time::Duration;

use ai_gym::{GymErrorCode, ProcessSeat};
use common::games::ALLIED_ENTRY;
use common::scenario::MATCH_SEED;
use common::scratch::ScratchDirectory;

/// A program that does not exist cannot be started.
#[test]
fn missing_program_cannot_be_started() {
    let directory = ScratchDirectory::new();
    let seat = ProcessSeat::spawn(
        ALLIED_ENTRY,
        &directory.path().join("nothing"),
        None,
        directory.path(),
        MATCH_SEED,
        Duration::from_secs(60),
    );
    let error = seat.err().map(|error| error.code);
    assert_eq!(error, Some(GymErrorCode::SeatStart));
}

//! Recorded hashes of the pack and of an AI game on it, and the embedded archive that the hash tests
//! load on every target.
//!
//! Update rule: the bundle hash and the initial world hash change only when the gameplay content of
//! the pack changes. After such a change, run
//! `cargo test -p europe_atlantic_harness --test hash_parity`, copy the two values the failing tests
//! print into this file, and run the same tests for `wasm32` to confirm that both targets agree.
//! Never change a hash to make a test pass without a pack change that explains it.
//!
//! The hash of the 3-round AI game also changes with the rules of the engine and of the Standard
//! AI. Record it again only after a change that explains it, with both targets in agreement.

/// Canonical bundle hash of the released pack, as 64 lower-case hexadecimal digits.
pub const RECORDED_BUNDLE_HASH: &str =
    "bda30f9503ce04afaf9e2162c58c70f0762b62b1ba5b7f166878e8baf0e96052";

/// Hash of the initial world state built from the released pack with [`RECORDED_MATCH_SEED`], as
/// 64 lower-case hexadecimal digits.
pub const RECORDED_INITIAL_WORLD_HASH: &str =
    "8069c4ba9530655c3196209ab621930f5b7453a471a13b108422713305b85a99";

/// Match seed of the world whose hash is [`RECORDED_INITIAL_WORLD_HASH`] and of the game whose hash
/// is [`AI_THREE_ROUND_STATE_HASH`].
pub const RECORDED_MATCH_SEED: u64 = 1939;

/// Final state hash of the game that the Standard AI plays on the released pack for 3 rounds with
/// [`RECORDED_MATCH_SEED`], as 64 lower-case hexadecimal digits.
///
/// Empty until the build of `standard_ai` records the hash of its first finished AI.
pub const AI_THREE_ROUND_STATE_HASH: &str = "";

/// The pack's files as one `.openhex` archive, embedded at compile time.
///
/// The build script packs `scenarios/europe_atlantic` on every build in which the pack changed,
/// so the archive is never older than the pack on disk.
///
/// An empty archive means that the pack did not validate when the crate was built. Run
/// `cargo run -p europe_atlantic_harness --bin regenerate-map` when `data/map.json` is at fault;
/// otherwise run `open-hex-scenario validate` on the pack, correct what it names and build again.
pub const PACK_ARCHIVE: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/europe_atlantic.openhex"));

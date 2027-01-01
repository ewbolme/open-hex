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
    "09df1d5cf450e41e58506374cb3d68145253da9bd025670077b7466efbc31bdd";

/// Hash of the initial world state built from the released pack with [`RECORDED_MATCH_SEED`], as
/// 64 lower-case hexadecimal digits.
pub const RECORDED_INITIAL_WORLD_HASH: &str =
    "7236de931429b8bfed16433136a08065714dae9225ae3c4966374acd6fdaa523";

/// Match seed of the world whose hash is [`RECORDED_INITIAL_WORLD_HASH`] and of the game whose hash
/// is [`AI_THREE_ROUND_STATE_HASH`].
pub const RECORDED_MATCH_SEED: u64 = 1939;

/// Final state hash of the game that the Standard AI plays on the released pack for 3 rounds with
/// [`RECORDED_MATCH_SEED`], as 64 lower-case hexadecimal digits.
///
/// The hash belongs to the AI version of [`AI_VERSION_OF_THREE_ROUND_GAME`] on the pack of
/// [`RECORDED_BUNDLE_HASH`]. A change to the pack, to a rule crate or to how the AI decides changes
/// it; record it again with
/// `standard-ai-batch --scenario scenarios/europe_atlantic --seeds 1939 --round-limit 3 --format json`.
pub const AI_THREE_ROUND_STATE_HASH: &str =
    "f0f0e5e0ea01561698dff4d9c6f06d4fc113c8dcf0e530ecc8f64632c9828482";

/// Number of the AI version (`standard_ai::AI_VERSION`) that played the game whose hash is
/// [`AI_THREE_ROUND_STATE_HASH`]. Record it again together with that hash.
pub const AI_VERSION_OF_THREE_ROUND_GAME: u32 = 1;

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

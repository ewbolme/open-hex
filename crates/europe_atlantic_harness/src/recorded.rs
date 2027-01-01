//! Recorded hashes of the pack and the embedded archive that the hash tests load on every target.
//!
//! Update rule: the two hashes change only when the gameplay content of the pack changes. After
//! such a change, run `cargo test -p europe_atlantic_harness --test hash_parity`, copy the two
//! values the failing tests print into this file, and run the same tests for `wasm32` to confirm
//! that both targets agree. Never change a hash to make a test pass without a pack change that
//! explains it.

/// Canonical bundle hash of the released pack, as 64 lower-case hexadecimal digits.
pub const RECORDED_BUNDLE_HASH: &str =
    "4c4870a3d9aa56f46a573d9dcb7b8eadbb3d8b257fef5efc6201117e81685d02";

/// Hash of the initial world state built from the released pack with [`RECORDED_MATCH_SEED`], as
/// 64 lower-case hexadecimal digits.
pub const RECORDED_INITIAL_WORLD_HASH: &str =
    "5d39bdf123ecb6092c7a96e94cc4e884ad606848f0ecd940e0810f7087005097";

/// Match seed of the world whose hash is [`RECORDED_INITIAL_WORLD_HASH`].
pub const RECORDED_MATCH_SEED: u64 = 1939;

/// The pack's files as one `.openhex` archive, embedded at compile time.
///
/// The build script packs `scenarios/europe_atlantic` on every build in which the pack changed,
/// so the archive is never older than the pack on disk.
pub const PACK_ARCHIVE: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/europe_atlantic.openhex"));

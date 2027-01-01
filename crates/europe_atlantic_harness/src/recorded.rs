//! Recorded hashes of the pack and the embedded archive that the hash tests load on every target.

/// Canonical bundle hash of the released pack, as 64 lower-case hexadecimal digits.
pub const RECORDED_BUNDLE_HASH: &str = "";

/// Hash of the initial world state built from the released pack with [`RECORDED_MATCH_SEED`], as
/// 64 lower-case hexadecimal digits.
pub const RECORDED_INITIAL_WORLD_HASH: &str = "";

/// Match seed of the world whose hash is [`RECORDED_INITIAL_WORLD_HASH`].
pub const RECORDED_MATCH_SEED: u64 = 1939;

/// The pack's files as one `.openhex` archive, embedded at compile time.
pub const PACK_ARCHIVE: &[u8] = &[];

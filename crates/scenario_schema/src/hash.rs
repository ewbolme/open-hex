//! Domain-separated streaming SHA-256 canonical bundle hasher (`REV-090`).

use std::io;

use sha2::{Digest, Sha256};

use crate::error::{ErrorCode, ScenarioError};
use crate::types::{ScenarioBundle, ScenarioBundleHash};

/// Fixed domain separator prepended before canonical compact JSON bytes.
pub(crate) const SCENARIO_BUNDLE_HASH_DOMAIN: &[u8] = b"open-hex:scenario-bundle:v1\0";

/// Local zero-dependency `std::io::Write` adapter for `sha2 0.11` (`REV-090`).
///
/// Streams serialized JSON bytes directly into the running `Sha256` state so hashing does not
/// allocate a full intermediate JSON byte buffer.
struct Sha256Writer<'a>(&'a mut Sha256);

impl io::Write for Sha256Writer<'_> {
    fn write(&mut self, chunk: &[u8]) -> io::Result<usize> {
        self.0.update(chunk);
        Ok(chunk.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Computes the deterministic SHA-256 digest over a canonically normalized [`ScenarioBundle`].
///
/// Prepends [`SCENARIO_BUNDLE_HASH_DOMAIN`] before streaming compact JSON (`serde_json::to_writer`)
/// over gameplay structures only, mapping any serialization failure to a non-reflecting
/// [`ErrorCode::ParseError`].
pub(crate) fn compute_bundle_hash(
    bundle: &ScenarioBundle,
) -> Result<ScenarioBundleHash, ScenarioError> {
    let mut hasher = Sha256::new();
    hasher.update(SCENARIO_BUNDLE_HASH_DOMAIN);
    serde_json::to_writer(Sha256Writer(&mut hasher), bundle).map_err(|_| {
        ScenarioError::new(
            ErrorCode::ParseError,
            "failed to serialize canonical scenario bundle for hashing",
        )
    })?;
    let digest: [u8; 32] = hasher.finalize().into();
    Ok(ScenarioBundleHash(digest))
}

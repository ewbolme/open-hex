//! Keeps a panic inside one game of a run (design §2.2.2, §2.2.4).

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::record::GameOutcome;

/// Does a part of a game and returns its result, or the outcome of the game when the part
/// panicked. The panic itself is told on standard error.
///
/// What the part was changing may be left half done, so the caller only closes the game after that.
pub(crate) fn guarded<Value>(part: impl FnOnce() -> Value) -> Result<Value, GameOutcome> {
    catch_unwind(AssertUnwindSafe(part)).map_err(|_| GameOutcome::EngineFailure {
        message: "the game stopped with a panic".to_owned(),
    })
}

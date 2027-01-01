//! Crate-internal white-box unit tests covering unreachable-via-public-API boundaries,
//! internal wire structs (`SaveBody`, `RetainedCheckpoint`, `UnverifiedMemoryEnvelope`),
//! checked `u32` overflow guards, and private error mappers.

mod fixtures;
mod internal_contracts;

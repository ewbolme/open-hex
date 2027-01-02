//! The wire types of this crate: the root DTOs of design §2.7.1 and the types they contain.
//!
//! Each root DTO is exported by `xtask` as a TypeScript type and a JSON schema under the feature
//! `codegen`. Types of crates that have no generated form are mirrored here field by field.

pub mod error;
pub mod live_match;
pub mod render;
pub mod replay;
pub mod scenario;
pub mod scenario_reference;
pub mod staff;
pub mod standard_ai;

//! The identity file beside a seat program that was built from a revision (design §2.6).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What is appended to the program's file name.
const IDENTITY_SUFFIX: &str = ".identity.json";

/// From which commits a seat program was built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeatIdentity {
    /// Commit of the rule crates and the tooling.
    pub(crate) baseline_commit: String,
    /// Commit of the AI's sources.
    pub(crate) entry_commit: String,
    /// Files of the AI's crate outside its sources that differ from the baseline and are not in
    /// the seat.
    pub(crate) paths_not_applied: Vec<String>,
}

/// Returns where the identity file of `program` lies, whether or not it exists.
pub(crate) fn identity_path(program: &Path) -> PathBuf {
    let mut file_name = program
        .file_name()
        .map_or_else(OsString::new, OsString::from);
    file_name.push(IDENTITY_SUFFIX);
    program.with_file_name(file_name)
}

impl SeatIdentity {
    /// Reads the identity file at `path`. The error names the file.
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let describe = |problem: String| format!("identity file {}: {problem}", path.display());
        let text = fs::read_to_string(path).map_err(|error| describe(error.to_string()))?;
        serde_json::from_str(&text).map_err(|error| describe(error.to_string()))
    }
}

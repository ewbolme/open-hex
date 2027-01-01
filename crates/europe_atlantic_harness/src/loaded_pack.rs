//! The pack as a plain value that the checks read and a test can break in one respect.

use std::path::{Path, PathBuf};

use scenario_schema::{PackMetadata, ScenarioBundle, ScenarioError};

/// Why a pack directory could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum PackLoadError {
    /// `scenario_schema` rejected the pack.
    #[error(transparent)]
    Scenario(#[from] ScenarioError),
    /// A file of the pack could not be read.
    #[error("cannot read the pack directory: {0}")]
    Read(#[from] std::io::Error),
}

/// Everything the checks need to know about a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedPack {
    /// Canonical gameplay content, as `scenario_schema` loads it.
    pub bundle: ScenarioBundle,
    /// Display name, licence and attribution of the manifest.
    pub metadata: PackMetadata,
    /// Text of the `LICENSE` file, or `None` when the pack has none.
    pub license_text: Option<String>,
    /// Path of every file of the pack relative to its root, with `/` separators, sorted.
    pub files: Vec<String>,
}

impl LoadedPack {
    /// Loads the pack in `directory` through `scenario_schema`.
    ///
    /// # Errors
    ///
    /// Returns [`PackLoadError`] when the pack is invalid or a file cannot be read.
    pub fn load(directory: &Path) -> Result<Self, PackLoadError> {
        let scenario = scenario_schema::load_from_dir(directory)?;
        Ok(Self {
            bundle: scenario.bundle,
            metadata: scenario.metadata,
            license_text: None,
            files: Vec::new(),
        })
    }
}

/// Returns the directory of the released pack, `scenarios/europe_atlantic` in this repository.
pub fn pack_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios")
        .join("europe_atlantic")
}

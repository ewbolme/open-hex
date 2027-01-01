//! The pack as a plain value that the checks read and a test can break in one respect.

use std::fs;
use std::io;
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
    Read(#[from] io::Error),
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
        let mut files = Vec::new();
        collect_files(directory, "", &mut files)?;
        files.sort();
        let license_path = directory.join("LICENSE");
        let license_text = if license_path.is_file() {
            Some(fs::read_to_string(license_path)?)
        } else {
            None
        };
        Ok(Self {
            bundle: scenario.bundle,
            metadata: scenario.metadata,
            license_text,
            files,
        })
    }
}

/// Adds the path of every file below `directory` to `files`, each prefixed with `prefix`.
fn collect_files(directory: &Path, prefix: &str, files: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
        // A linked directory is listed as one entry and never entered.
        if entry.file_type()?.is_dir() {
            collect_files(&entry.path(), &format!("{path}/"), files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

/// Returns the directory of the released pack, `scenarios/europe_atlantic` in this repository.
pub fn pack_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios")
        .join("europe_atlantic")
}

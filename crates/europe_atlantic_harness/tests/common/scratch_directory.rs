//! A directory outside the repository that is removed after the test.

use std::path::{Path, PathBuf};

/// Temporary directory, deleted when the value is dropped.
pub struct ScratchDirectory {
    path: PathBuf,
}

impl ScratchDirectory {
    /// Creates an empty directory; `label` must be unique among the tests of one binary.
    pub fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "europe_atlantic_harness_{}_{label}",
            std::process::id()
        ));
        // A killed run with the same process id may have left its directory behind.
        if path.exists() {
            std::fs::remove_dir_all(&path).expect("remove the old scratch directory");
        }
        std::fs::create_dir(&path).expect("create the scratch directory");
        Self { path }
    }

    /// Returns the directory's path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        // A directory that cannot be removed must not hide the result of the test.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

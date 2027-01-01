//! Scratch directories outside any repository, removed when a test ends.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};

/// Number of scratch directories this test binary has made.
static DIRECTORIES_MADE: AtomicU32 = AtomicU32::new(0);

/// Directory that is removed with its content when it is dropped.
///
/// It lies in the system's directory for temporary files, because Cargo's own one lies inside this
/// repository, where a search for the surrounding repository would find it. Its path is absolute
/// but not canonical, because git does not take the canonical form of Windows, `\\?\C:\...`.
pub struct ScratchDirectory {
    path: PathBuf,
}

impl ScratchDirectory {
    /// Makes an empty directory.
    pub fn new() -> Self {
        loop {
            let number = DIRECTORIES_MADE.fetch_add(1, Ordering::Relaxed);
            let name = format!("ai-gym-test-{}-{number}", process::id());
            let path = std::path::absolute(std::env::temp_dir().join(name))
                .expect("fixture: a directory for temporary files");
            match fs::create_dir(&path) {
                Ok(()) => return Self { path },
                // A killed run with the same process number left it behind.
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => panic!("fixture: a scratch directory: {error}"),
            }
        }
    }

    /// Returns the directory.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a text file, with the directories above it, and returns its path.
    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path.join(name);
        let parent = path.parent().expect("fixture: a path below the directory");
        fs::create_dir_all(parent).expect("fixture: the directories above the file");
        fs::write(&path, text).expect("fixture: a scratch file");
        path
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        // A directory that is left behind must not hide the result of the test.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Returns `path` as text for a command line.
pub fn path_text(path: &Path) -> &str {
    path.to_str().expect("fixture: a readable path")
}

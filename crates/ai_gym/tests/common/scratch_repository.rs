//! A miniature repository with the crates that the seat builder touches.
//!
//! Its `ai-gym` only answers the `hello` exchange: it reports the `AI_VERSION` of its
//! `standard_ai`, and the version of its rule crate as the state hash.

use std::fs;
use std::path::Path;
use std::process::Command;

use super::scratch::ScratchDirectory;

/// Sources of the AI in the repository.
pub const AI_SOURCE: &str = "crates/standard_ai/src/lib.rs";
/// Manifest of the AI, which a seat takes from the baseline.
pub const AI_MANIFEST: &str = "crates/standard_ai/Cargo.toml";
/// Source of the rule crate.
pub const RULES_SOURCE: &str = "crates/rules/src/lib.rs";

/// Root manifest of the repository.
const ROOT_MANIFEST: &str = r#"[workspace]
resolver = "2"
members = ["crates/rules", "crates/standard_ai", "crates/ai_gym"]
"#;
/// Manifest of the gym.
const GYM_MANIFEST: &str = r#"[package]
name = "ai_gym"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "ai-gym"
path = "src/main.rs"

[dependencies]
rules = { path = "../rules" }
standard_ai = { path = "../standard_ai" }
"#;
/// Source of the gym.
const GYM_SOURCE: &str = r#"fn main() {
    for request in std::io::stdin().lines().map_while(Result::ok) {
        if request.contains("hello") {
            println!(
                "{{\"type\":\"ready\",\"protocol\":1,\"ai_version\":{},\"scenario_bundle_hash\":\"{:064x}\",\"state_hash\":\"{:064x}\"}}",
                standard_ai::AI_VERSION, 0, rules::RULES_VERSION
            );
        } else {
            return;
        }
    }
}
"#;

/// What a build must leave as it is.
#[derive(Debug, PartialEq, Eq)]
pub struct RepositoryState {
    /// Bytes of the index file.
    index: Vec<u8>,
    /// Every ref with its commit, `HEAD` included.
    refs: String,
    /// Every worktree.
    worktrees: String,
    /// Every stash.
    stashes: String,
    /// Uncommitted changes and untracked files.
    changes: String,
}

/// The repository. Its first commit holds version 1 of the AI and of the rules.
pub struct ScratchRepository {
    directory: ScratchDirectory,
}

impl ScratchRepository {
    /// Makes the repository with its first commit.
    pub fn new() -> Self {
        let repository = Self {
            directory: ScratchDirectory::new(),
        };
        repository.git(&["init", "--quiet", "--initial-branch", "main"]);
        repository.write("Cargo.toml", ROOT_MANIFEST);
        repository.write(".gitignore", "/target/\n");
        repository.write("README.md", "A miniature.\n");
        repository.write("crates/rules/Cargo.toml", &library_manifest("rules"));
        repository.write(RULES_SOURCE, &rules_source(1));
        repository.write(AI_MANIFEST, &library_manifest("standard_ai"));
        repository.write(AI_SOURCE, &ai_source(1));
        repository.write("crates/ai_gym/Cargo.toml", GYM_MANIFEST);
        repository.write("crates/ai_gym/src/main.rs", GYM_SOURCE);
        repository.lock_dependencies();
        repository.commit("version 1");
        repository
    }

    /// Returns the repository's directory.
    pub fn path(&self) -> &Path {
        self.directory.path()
    }

    /// Writes a file of the working tree.
    pub fn write(&self, name: &str, text: &str) {
        self.directory.write(name, text);
    }

    /// Commits the whole working tree and returns the commit.
    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message", message]);
        self.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }

    /// Commits version `version` of the AI and returns the commit.
    pub fn commit_ai_version(&self, version: u32) -> String {
        self.write(AI_SOURCE, &ai_source(version));
        self.commit(&format!("version {version}"))
    }

    /// Runs `git` in the repository, without the user's own settings, and returns its output.
    pub fn git(&self, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(self.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
            .args(arguments)
            .output()
            .expect("fixture: the git program");
        assert!(output.status.success(), "fixture: {arguments:?} {output:?}");
        String::from_utf8(output.stdout).expect("fixture: git prints text")
    }

    /// Reads everything that a build must leave as it is.
    pub fn state(&self) -> RepositoryState {
        RepositoryState {
            index: fs::read(self.path().join(".git/index")).expect("fixture: an index"),
            refs: self.git(&["show-ref", "--head"]),
            worktrees: self.git(&["worktree", "list", "--porcelain"]),
            stashes: self.git(&["stash", "list"]),
            // Without optional locks `git status` leaves the index file alone.
            changes: self.git(&["--no-optional-locks", "status", "--porcelain"]),
        }
    }

    /// Writes the lock file that a build with `--locked` needs.
    fn lock_dependencies(&self) {
        let status = Command::new(env!("CARGO"))
            .current_dir(self.path())
            .args(["generate-lockfile", "--offline", "--quiet"])
            .status()
            .expect("fixture: the cargo program");
        assert!(status.success(), "fixture: a lock file");
    }
}

/// Builds the source of the AI at `version`.
pub fn ai_source(version: u32) -> String {
    format!("pub const AI_VERSION: u32 = {version};\n")
}

/// Builds the source of the rule crate at `version`.
pub fn rules_source(version: u32) -> String {
    format!("pub const RULES_VERSION: u32 = {version};\n")
}

/// Builds the manifest of a library without dependencies.
pub fn library_manifest(name: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
}

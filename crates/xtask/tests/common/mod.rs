//! Shared filesystem, SHA-256 snapshot, `PROTOCOL_ABI_VERSION` reference hashing, and RAII
//! temporary directory helpers for `xtask` integration tests.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use xtask::PROTOCOL_ABI_DOMAIN;

static TEMP_DIR_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// RAII temporary test directory automatically cleaned up on drop even after panics.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Creates a unique empty temporary directory under the system temp root.
    pub fn new(label: &str) -> Self {
        let sequence = TEMP_DIR_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let process_id = std::process::id();
        let path =
            std::env::temp_dir().join(format!("open-hex-xtask-{label}-{process_id}-{sequence}"));
        if path.exists() {
            fs::remove_dir_all(&path).expect("clean pre-existing test temp dir");
        }
        fs::create_dir_all(&path).expect("create test temp dir");
        Self { path }
    }

    /// Returns the filesystem path of this temporary directory.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Encodes a byte slice as a lowercase hexadecimal string.
pub fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    output
}

/// Recursively snapshots every entry under `root_dir` as `(forward_slash_rel_path -> sha256_hex)`.
pub fn snapshot_directory_hashes(root_dir: &Path) -> BTreeMap<String, String> {
    let mut snapshot = BTreeMap::new();
    let mut pending_dirs = vec![(root_dir.to_path_buf(), String::new())];

    while let Some((current_dir, rel_prefix)) = pending_dirs.pop() {
        let dir_entries = fs::read_dir(&current_dir).expect("read directory for snapshot");
        for entry_result in dir_entries {
            let entry = entry_result.expect("directory entry");
            let entry_path = entry.path();
            let entry_name = entry
                .file_name()
                .into_string()
                .expect("UTF-8 filename in crate directory");
            let rel_path = if rel_prefix.is_empty() {
                entry_name
            } else {
                format!("{rel_prefix}/{entry_name}")
            };
            let metadata = fs::symlink_metadata(&entry_path).expect("inspect snapshot entry");
            if metadata.is_dir() {
                pending_dirs.push((entry_path, rel_path));
            } else if metadata.is_file() {
                let file_bytes = fs::read(&entry_path).expect("read file for snapshot");
                snapshot.insert(rel_path, encode_lower_hex(&Sha256::digest(&file_bytes)));
            } else {
                snapshot.insert(rel_path, "<non-file>".to_owned());
            }
        }
    }

    snapshot
}

/// Computes an independent length-framed SHA-256 `PROTOCOL_ABI_VERSION` digest over sorted
/// `(relative_path, file_bytes)` pairs.
pub fn compute_expected_protocol_abi(canonical_inputs: &BTreeMap<String, Vec<u8>>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(PROTOCOL_ABI_DOMAIN);
    for (rel_path, file_bytes) in canonical_inputs {
        hasher.update((rel_path.len() as u64).to_be_bytes());
        hasher.update(rel_path.as_bytes());
        hasher.update((file_bytes.len() as u64).to_be_bytes());
        hasher.update(file_bytes);
    }
    encode_lower_hex(&hasher.finalize())
}

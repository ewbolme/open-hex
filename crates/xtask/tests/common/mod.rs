//! Shared filesystem, SHA-256 snapshot, `PROTOCOL_ABI_VERSION` reference hashing, and RAII
//! temporary directory helpers for `xtask` integration tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use sha2::{Digest, Sha256};
use xtask::{PROTOCOL_ABI_DOMAIN, contains_bigint_token};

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

/// Recursively verifies fixed-property objects and tagged variants enforce
/// `additionalProperties: false` while dictionary map objects declare typed
/// `additionalProperties` schemas.
#[allow(dead_code)]
pub fn assert_strict_object_schemas_recursive(node: &Value, json_pointer: &str) {
    let Some(object_map) = node.as_object() else {
        return;
    };

    let declares_object_type = match object_map.get("type") {
        Some(Value::String(kind)) => kind == "object",
        Some(Value::Array(kinds)) => kinds.iter().any(|item| item.as_str() == Some("object")),
        _ => false,
    };
    let has_fixed_properties = object_map.contains_key("properties");

    if has_fixed_properties {
        assert_eq!(
            object_map.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "fixed-property object schema at `{json_pointer}` must set additionalProperties: false"
        );
    } else if declares_object_type {
        let additional = object_map.get("additionalProperties").unwrap_or_else(|| {
            panic!("map object schema at `{json_pointer}` must declare typed additionalProperties")
        });
        assert!(
            additional.is_object(),
            "map object schema at `{json_pointer}` must declare a schema object for additionalProperties, got {additional:?}"
        );
    }

    if let Some(properties) = object_map.get("properties").and_then(Value::as_object) {
        for (property_name, property_schema) in properties {
            assert_strict_object_schemas_recursive(
                property_schema,
                &format!("{json_pointer}/properties/{property_name}"),
            );
        }
    }
    if let Some(defs) = object_map.get("$defs").and_then(Value::as_object) {
        for (def_name, def_schema) in defs {
            assert_strict_object_schemas_recursive(
                def_schema,
                &format!("{json_pointer}/$defs/{def_name}"),
            );
        }
    }
    if let Some(additional) = object_map.get("additionalProperties")
        && additional.is_object()
    {
        assert_strict_object_schemas_recursive(
            additional,
            &format!("{json_pointer}/additionalProperties"),
        );
    }
    if let Some(items) = object_map.get("items") {
        assert_strict_object_schemas_recursive(items, &format!("{json_pointer}/items"));
    }
    for combiner in ["oneOf", "anyOf", "allOf"] {
        if let Some(branches) = object_map.get(combiner).and_then(Value::as_array) {
            for (branch_index, branch_schema) in branches.iter().enumerate() {
                assert_strict_object_schemas_recursive(
                    branch_schema,
                    &format!("{json_pointer}/{combiner}/{branch_index}"),
                );
            }
        }
    }
}

/// Verifies every TypeScript DTO in `expected_types` exists under `ts/<Type>.ts`, is LF-normalized
/// UTF-8, contains zero `bigint` tokens, and uses valid `.js`-suffixed relative ESM imports.
#[allow(dead_code)]
pub fn assert_ts_bundle_hygiene(files: &BTreeMap<String, Vec<u8>>, expected_types: &[&str]) {
    for type_name in expected_types {
        let ts_path = format!("ts/{type_name}.ts");
        let ts_bytes = files
            .get(&ts_path)
            .unwrap_or_else(|| panic!("missing expected TypeScript file {ts_path}"));
        let ts_source = std::str::from_utf8(ts_bytes).expect("TS file must be valid UTF-8");
        assert!(
            !ts_bytes.contains(&b'\r') && ts_bytes.ends_with(b"\n"),
            "{ts_path} must be strictly LF-normalized"
        );
        assert!(
            !contains_bigint_token(ts_source),
            "{ts_path} must not contain bigint tokens"
        );
        assert!(
            !ts_source.contains("..js"),
            "{ts_path} must not contain double-dot ..js imports"
        );
        for line in ts_source.lines() {
            if line.starts_with("import ") && line.contains(" from \"./") {
                assert!(
                    line.ends_with(".js\";"),
                    "{ts_path} relative import must end with .js: {line}"
                );
            }
        }
    }
}

/// Returns the names of the TypeScript types that the root DTOs behind `root_schema_paths` are made
/// of, themselves included, by following the imports of the generated files. So a test can stay
/// exact for the root DTOs of one cut when a later cut registers more.
#[allow(dead_code)]
pub fn ts_type_closure<P: AsRef<str>>(
    files: &BTreeMap<String, Vec<u8>>,
    root_schema_paths: &[P],
) -> BTreeSet<String> {
    let mut pending_types: Vec<String> = root_schema_paths
        .iter()
        .map(|path| {
            let file_name = path.as_ref().trim_start_matches("schemas/");
            file_name.trim_end_matches(".schema.json").to_owned()
        })
        .collect();
    let mut reached_types = BTreeSet::new();
    while let Some(type_name) = pending_types.pop() {
        let ts_bytes = files
            .get(&format!("ts/{type_name}.ts"))
            .unwrap_or_else(|| panic!("ts/{type_name}.ts is not generated"));
        let ts_source = std::str::from_utf8(ts_bytes).expect("TS file must be valid UTF-8");
        if reached_types.insert(type_name) {
            let imported_types = ts_source.lines().filter_map(|line| {
                let (imported_type, _) = line.strip_prefix("import type { ")?.split_once(" }")?;
                Some(imported_type.to_owned())
            });
            pending_types.extend(imported_types);
        }
    }
    reached_types
}

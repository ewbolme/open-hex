//! The text form of `data/map.json`: sorted keys, one line per hex record, no default values.

use scenario_schema::RawMapSpec;
use serde_json::{Map, Value};

use super::MapDerivationError;

/// Key of the hex records in the map file.
const HEX_RECORDS_KEY: &str = "hex_overrides";
/// Key of a hex record's position, which is written even when it is the record's only field.
const COORDINATE_KEY: &str = "coord";

/// Writes the map file; a hex record that states nothing beyond its position is left out.
pub(super) fn write_map(map: &RawMapSpec) -> Result<Vec<u8>, MapDerivationError> {
    let mut map_value =
        serde_json::to_value(map).map_err(|error| MapDerivationError::NotSerializable {
            reason: error.to_string(),
        })?;
    // Keeps the order of keys also when another crate of the build turns on `preserve_order`.
    map_value.sort_all_objects();
    let entries: Vec<String> = map_value
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| format!("\"{key}\":{}", entry_text(key, value)))
        .collect();
    Ok(format!("{{\n{}\n}}\n", entries.join(",\n")).into_bytes())
}

/// Writes the value of one top-level key: hex records on a line each, all else on one line.
fn entry_text(key: &str, value: &Value) -> String {
    match value {
        Value::Array(records) if key == HEX_RECORDS_KEY => {
            let lines: Vec<String> = records
                .iter()
                .filter_map(Value::as_object)
                .filter_map(record_text)
                .collect();
            format!("[\n{}\n]", lines.join(",\n"))
        }
        _ => value.to_string(),
    }
}

/// Writes a hex record without its default values, or returns `None` when nothing else is left.
fn record_text(record: &Map<String, Value>) -> Option<String> {
    let stated_fields: Map<String, Value> = record
        .iter()
        .filter(|(key, value)| *key == COORDINATE_KEY || !is_default_value(value))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    (stated_fields.len() > 1).then(|| Value::Object(stated_fields).to_string())
}

/// Returns whether the schema assumes this value for a field that a hex record leaves out.
fn is_default_value(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::Number(number) => number.as_u64() == Some(0),
        Value::Array(elements) => elements.is_empty(),
        Value::String(_) | Value::Object(_) => false,
    }
}

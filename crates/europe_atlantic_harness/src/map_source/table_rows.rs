//! Rows of the `|`-separated tables of the map source, and the reading of their fields.

use std::str::FromStr;

use scenario_schema::HexCoord;

use super::grids::HexGrid;
use super::legend::MapSize;
use super::{MalformedSource, SourceTable};
use crate::hex_label::hex_label;

/// Text of a field that stands for "none".
pub(super) const NONE: &str = "-";

/// One row of a table, with what is needed to report a fault in it.
#[derive(Debug)]
pub(super) struct TableRow<'text> {
    /// Table that holds the row.
    table: SourceTable,
    /// Line of the row, counted from 1.
    line: usize,
    /// Fields of the row without the blanks around them; there is always at least one.
    pub(super) fields: Vec<&'text str>,
}

/// Splits a table into its rows and skips empty lines and comments.
pub(super) fn table_rows(table: SourceTable, text: &str) -> impl Iterator<Item = TableRow<'_>> {
    text.lines()
        .enumerate()
        .filter(|(_, row_text)| !row_text.trim().is_empty() && !row_text.starts_with('#'))
        .map(move |(index, row_text)| TableRow {
            table,
            line: index + 1,
            fields: row_text.split('|').map(str::trim).collect(),
        })
}

impl<'text> TableRow<'text> {
    /// Reports a fault in this row.
    pub(super) fn malformed(&self, reason: impl Into<String>) -> MalformedSource {
        MalformedSource {
            table: self.table,
            line: self.line,
            reason: reason.into(),
        }
    }

    /// Returns the row's fields, which must be as many as `columns` names, separated by `|`.
    pub(super) fn exact_fields<const COUNT: usize>(
        &self,
        columns: &str,
    ) -> Result<[&'text str; COUNT], MalformedSource> {
        <[&str; COUNT]>::try_from(self.fields.as_slice()).map_err(|_| {
            self.malformed(format!(
                "expected the {COUNT} fields \"{columns}\", found {}",
                self.fields.len()
            ))
        })
    }

    /// Reads a field as a value of any type with a text form, such as a number or identifier.
    pub(super) fn parse_field<Value: FromStr>(
        &self,
        column: &str,
        field: &str,
    ) -> Result<Value, MalformedSource> {
        field
            .parse()
            .map_err(|_| self.malformed(format!("{field:?} is not a valid {column}")))
    }

    /// Returns a field that must hold some text.
    pub(super) fn text_field(&self, column: &str, field: &str) -> Result<String, MalformedSource> {
        if field.is_empty() {
            return Err(self.malformed(format!("the {column} is empty")));
        }
        Ok(field.to_owned())
    }

    /// Reads two fields as the coordinate of a hex on the map.
    pub(super) fn coordinate(
        &self,
        size: MapSize,
        column_field: &str,
        row_field: &str,
    ) -> Result<HexCoord, MalformedSource> {
        let coord = HexCoord::new(
            self.parse_field("column x", column_field)?,
            self.parse_field("row y", row_field)?,
        );
        if coord.checked_to_hex_id(size.width, size.height).is_none() {
            return Err(self.malformed(format!(
                "hex {} is off the map of {} columns and {} rows",
                hex_label(coord),
                size.width,
                size.height
            )));
        }
        Ok(coord)
    }

    /// Refuses a hex that is not land; `content` names what the row places on it.
    pub(super) fn require_land(
        &self,
        grid: HexGrid<'_>,
        coord: HexCoord,
        content: &str,
    ) -> Result<(), MalformedSource> {
        if grid.is_land(coord) {
            return Ok(());
        }
        Err(self.malformed(format!(
            "{content} needs land, but hex {} is sea; \
             move the row onto land or correct the terrain grid",
            hex_label(coord)
        )))
    }
}

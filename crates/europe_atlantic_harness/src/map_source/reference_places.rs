//! The reference table: the real position of each named place.

use scenario_schema::NationId;

use super::legend::Legend;
use super::table_rows::{NONE, TableRow, table_rows};
use super::{MalformedSource, ReferencePlace, SourceTable};

/// Parses the reference table; every owner must be a nation of the legend.
pub(super) fn parse_reference_places(
    text: &str,
    legend: &Legend,
) -> Result<Vec<ReferencePlace>, MalformedSource> {
    table_rows(SourceTable::ReferencePlaces, text)
        .map(|row| parse_reference_place(&row, legend))
        .collect()
}

/// Parses one row of the reference table.
fn parse_reference_place(
    row: &TableRow<'_>,
    legend: &Legend,
) -> Result<ReferencePlace, MalformedSource> {
    let [name, latitude, longitude, owner, capital] =
        row.exact_fields("name | latitude | longitude | owner | capital")?;
    Ok(ReferencePlace {
        name: row.text_field("name", name)?,
        latitude: parse_degrees(row, "latitude", latitude, 90.0)?,
        longitude: parse_degrees(row, "longitude", longitude, 180.0)?,
        owner: find_nation(legend, owner).ok_or_else(|| {
            row.malformed(format!("owner {owner:?} is not a nation of the legend"))
        })?,
        capital: match capital {
            "capital" => true,
            NONE => false,
            unknown => {
                return Err(row.malformed(format!("{unknown:?} is neither \"capital\" nor -")));
            }
        },
    })
}

/// Reads an angle of at most `largest_angle` degrees to either side of zero.
fn parse_degrees(
    row: &TableRow<'_>,
    column: &str,
    field: &str,
    largest_angle: f64,
) -> Result<f64, MalformedSource> {
    let degrees: f64 = row.parse_field(column, field)?;
    if (-largest_angle..=largest_angle).contains(&degrees) {
        Ok(degrees)
    } else {
        Err(row.malformed(format!(
            "{column} {field} is not between -{largest_angle} and {largest_angle} degrees"
        )))
    }
}

/// Finds the legend's nation with the given identifier.
fn find_nation(legend: &Legend, identifier: &str) -> Option<NationId> {
    legend
        .owners
        .values()
        .flatten()
        .find(|nation| match nation {
            NationId::Major { id } => id.as_str() == identifier,
            NationId::Minor { id } => id.as_str() == identifier,
        })
        .cloned()
}

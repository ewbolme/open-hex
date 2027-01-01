//! The lines table: rail and road lines with their waypoints.

use std::num::{NonZeroU8, NonZeroUsize};

use scenario_schema::HexCoord;

use super::legend::MapSize;
use super::sites::Site;
use super::table_rows::{NONE, TableRow, table_rows};
use super::{MalformedSource, SourceTable};

/// Columns of the lines table.
const COLUMNS: &str =
    "rail or road | line name | depot spacing | depot level | waypoint ; waypoint ; ...";

/// Depots that a rail line places along itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LineDepots {
    /// Number of hexes from one depot to the next.
    pub(crate) spacing: NonZeroUsize,
    /// Level of each depot.
    pub(crate) level: NonZeroU8,
}

/// What a line builds on its hexes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LineKind {
    /// A railway, with depots where the line states a spacing.
    Rail(Option<LineDepots>),
    /// A road.
    Road,
}

/// One row of the lines table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TransportLine {
    /// What the line builds.
    pub(crate) kind: LineKind,
    /// Name of the line, used in messages.
    pub(crate) name: String,
    /// Hexes that the line passes in this order; there are at least two.
    pub(crate) waypoints: Vec<HexCoord>,
}

/// Parses the lines table; a waypoint may be the name of one of `sites`.
pub(super) fn parse_lines(
    text: &str,
    size: MapSize,
    sites: &[Site],
) -> Result<Vec<TransportLine>, MalformedSource> {
    table_rows(SourceTable::Lines, text)
        .map(|row| parse_line(&row, size, sites))
        .collect()
}

/// Parses one row of the lines table.
fn parse_line(
    row: &TableRow<'_>,
    size: MapSize,
    sites: &[Site],
) -> Result<TransportLine, MalformedSource> {
    let [kind, name, spacing, level, waypoints] = row.exact_fields(COLUMNS)?;
    let depots = parse_depots(row, spacing, level)?;
    let kind = match (kind, depots) {
        ("rail", depots) => LineKind::Rail(depots),
        ("road", None) => LineKind::Road,
        ("road", Some(_)) => {
            return Err(row.malformed("a road has no depots; write - for spacing and level"));
        }
        (unknown, _) => {
            return Err(row.malformed(format!(
                "unknown kind of line {unknown:?}; use rail or road"
            )));
        }
    };
    let waypoints = waypoints
        .split(';')
        .map(|waypoint| parse_waypoint(row, waypoint.trim(), size, sites))
        .collect::<Result<Vec<_>, _>>()?;
    if waypoints.len() < 2 {
        return Err(row.malformed("a line needs at least two waypoints, separated by ;"));
    }
    Ok(TransportLine {
        kind,
        name: row.text_field("line name", name)?,
        waypoints,
    })
}

/// Reads depot spacing and level, which are either both numbers or both absent.
fn parse_depots(
    row: &TableRow<'_>,
    spacing: &str,
    level: &str,
) -> Result<Option<LineDepots>, MalformedSource> {
    match (spacing, level) {
        (NONE, NONE) => Ok(None),
        (NONE, _) | (_, NONE) => {
            Err(row.malformed("state both depot spacing and depot level, or - for both"))
        }
        (spacing, level) => Ok(Some(LineDepots {
            spacing: row.parse_field("depot spacing", spacing)?,
            level: row.parse_field("depot level", level)?,
        })),
    }
}

/// Finds the hex of a waypoint written as a named place or as `x,y`.
fn parse_waypoint(
    row: &TableRow<'_>,
    waypoint: &str,
    size: MapSize,
    sites: &[Site],
) -> Result<HexCoord, MalformedSource> {
    if let Some(site) = sites
        .iter()
        .find(|site| site.name.as_deref() == Some(waypoint))
    {
        return Ok(site.coord);
    }
    let (x, y) = waypoint.split_once(',').ok_or_else(|| {
        row.malformed(format!(
            "waypoint {waypoint:?} is neither a named place of the sites table nor x,y"
        ))
    })?;
    row.coordinate(size, x.trim(), y.trim())
}

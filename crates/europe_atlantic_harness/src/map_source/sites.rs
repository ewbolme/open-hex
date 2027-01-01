//! The sites table: named places and unnamed facility hexes.

use std::collections::BTreeSet;

use scenario_schema::HexCoord;

use super::grids::HexGrid;
use super::table_rows::{NONE, TableRow, table_rows};
use super::{MalformedSource, SourceTable};
use crate::hex_label::hex_label;

/// Columns of the sites table.
const COLUMNS: &str = "name | x | y | victory points | civilian factories | \
                       military factories | port | airfield | depot | fort";

/// One row of the sites table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Site {
    /// Name of the place, or `None` for a hex that only has facilities.
    pub(crate) name: Option<String>,
    /// Hex of the site.
    pub(crate) coord: HexCoord,
    /// Victory points for holding the site.
    pub(crate) victory_points: u16,
    /// Number of civilian factories.
    pub(crate) civilian_factories: u16,
    /// Number of military factories.
    pub(crate) military_factories: u16,
    /// Port level.
    pub(crate) port_level: u8,
    /// Airfield level.
    pub(crate) airfield_level: u8,
    /// Supply depot level.
    pub(crate) depot_level: u8,
    /// Fort level.
    pub(crate) fort_level: u8,
}

/// Parses the sites table and refuses a site at sea and a second site with the same hex or name.
pub(super) fn parse_sites(text: &str, grid: HexGrid<'_>) -> Result<Vec<Site>, MalformedSource> {
    let mut sites = Vec::new();
    let mut occupied_hexes = BTreeSet::new();
    let mut names = BTreeSet::new();
    for row in table_rows(SourceTable::Sites, text) {
        let site = parse_site(&row, grid)?;
        if !occupied_hexes.insert(site.coord) {
            return Err(row.malformed(format!(
                "hex {} already has a site; merge the two rows",
                hex_label(site.coord)
            )));
        }
        if let Some(name) = &site.name
            && !names.insert(name.clone())
        {
            return Err(row.malformed(format!("there is already a site named {name}")));
        }
        sites.push(site);
    }
    Ok(sites)
}

/// Parses one row of the sites table.
fn parse_site(row: &TableRow<'_>, grid: HexGrid<'_>) -> Result<Site, MalformedSource> {
    let [
        name,
        x,
        y,
        victory_points,
        civilian_factories,
        military_factories,
        port_level,
        airfield_level,
        depot_level,
        fort_level,
    ] = row.exact_fields(COLUMNS)?;
    let site = Site {
        name: match name {
            NONE => None,
            name => Some(row.text_field("name", name)?),
        },
        coord: row.coordinate(grid.size, x, y)?,
        victory_points: row.parse_field("number of victory points", victory_points)?,
        civilian_factories: row.parse_field("number of civilian factories", civilian_factories)?,
        military_factories: row.parse_field("number of military factories", military_factories)?,
        port_level: row.parse_field("port level", port_level)?,
        airfield_level: row.parse_field("airfield level", airfield_level)?,
        depot_level: row.parse_field("depot level", depot_level)?,
        fort_level: row.parse_field("fort level", fort_level)?,
    };
    row.require_land(grid, site.coord, "a site")?;
    if site.name.is_none() && site.victory_points > 0 {
        return Err(row.malformed("an unnamed site cannot have victory points; name it"));
    }
    Ok(site)
}

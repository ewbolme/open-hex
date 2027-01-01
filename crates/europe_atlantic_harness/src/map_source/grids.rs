//! The four character grids: terrain, owner, sea zone and weather zone of every hex.

use std::collections::BTreeMap;

use scenario_schema::{HexCoord, NationId, SeaZoneId, TerrainType, WeatherZoneId};

use super::legend::{Legend, MapSize};
use super::{MalformedSource, MapSourceText, SourceTable};
use crate::hex_label::hex_label;

/// What the four grids say about one hex.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HexLayers {
    /// Position of the hex.
    pub(crate) coord: HexCoord,
    /// Terrain of the hex.
    pub(crate) terrain: TerrainType,
    /// Owner at the start; `None` for sea and for land without an owner.
    pub(crate) owner: Option<NationId>,
    /// Sea zone; present exactly on sea hexes.
    pub(crate) sea_zone: Option<SeaZoneId>,
    /// Weather zone of the hex.
    pub(crate) weather_zone: WeatherZoneId,
}

/// The parsed grids as a map that can be asked about a coordinate.
#[derive(Debug, Clone, Copy)]
pub(super) struct HexGrid<'layers> {
    /// Size of the map.
    pub(super) size: MapSize,
    /// One record per hex in row-major order.
    pub(super) hexes: &'layers [HexLayers],
}

impl<'layers> HexGrid<'layers> {
    /// Returns what the grids say about a hex, or `None` when it is off the map.
    pub(super) fn hex_at(self, coord: HexCoord) -> Option<&'layers HexLayers> {
        let hex_id = coord.checked_to_hex_id(self.size.width, self.size.height)?;
        self.hexes.get(usize::try_from(hex_id.0).ok()?)
    }

    /// Returns whether a hex is land of the map.
    pub(super) fn is_land(self, coord: HexCoord) -> bool {
        self.hex_at(coord).is_some_and(|hex| hex.terrain.is_land())
    }
}

/// Parses the four grids into one record per hex, row by row from the north-west corner.
pub(super) fn parse_hex_layers(
    text: &MapSourceText,
    legend: &Legend,
) -> Result<Vec<HexLayers>, MalformedSource> {
    let size = legend.size;
    let terrain = parse_grid(SourceTable::Terrain, &text.terrain, size, &legend.terrain)?;
    let owners = parse_grid(SourceTable::Owners, &text.owners, size, &legend.owners)?;
    let sea_zones = parse_grid(
        SourceTable::SeaZones,
        &text.sea_zones,
        size,
        &legend.sea_zones,
    )?;
    let weather_zones = parse_grid(
        SourceTable::WeatherZones,
        &text.weather_zones,
        size,
        &legend.weather_zones,
    )?;
    let coords = (0..size.height).flat_map(|row| (0..size.width).map(move |column| (column, row)));
    coords
        .zip(terrain)
        .zip(owners)
        .zip(sea_zones)
        .zip(weather_zones)
        .map(|(((((x, y), terrain), owner), sea_zone), weather_zone)| {
            let hex = HexLayers {
                coord: HexCoord::new(x, y),
                terrain,
                owner,
                sea_zone,
                weather_zone,
            };
            check_layers_agree(&hex)?;
            Ok(hex)
        })
        .collect()
}

/// Parses one grid into the meaning of each of its characters, row by row.
fn parse_grid<Meaning: Clone>(
    table: SourceTable,
    text: &str,
    size: MapSize,
    meanings: &BTreeMap<char, Meaning>,
) -> Result<Vec<Meaning>, MalformedSource> {
    let height = usize::from(size.height);
    let malformed = |line: usize, reason: String| MalformedSource {
        table,
        line,
        reason,
    };
    let mut grid = Vec::new();
    for (row, row_text) in text.lines().enumerate() {
        let line = row + 1;
        if line > height {
            let reason = format!("the grid has more than the legend's {height} rows");
            return Err(malformed(line, reason));
        }
        let length = row_text.chars().count();
        if length != usize::from(size.width) {
            let reason = format!("the row has {length} characters instead of {}", size.width);
            return Err(malformed(line, reason));
        }
        for (column, character) in row_text.chars().enumerate() {
            let meaning = meanings.get(&character).ok_or_else(|| {
                let reason =
                    format!("character {character:?} in column {column} is not in the legend");
                malformed(line, reason)
            })?;
            grid.push(meaning.clone());
        }
    }
    let row_count = text.lines().count();
    if row_count < height {
        let reason = format!("the grid ends after {row_count} of the legend's {height} rows");
        return Err(malformed(row_count + 1, reason));
    }
    Ok(grid)
}

/// Refuses a hex whose sea zone or owner contradicts its terrain.
fn check_layers_agree(hex: &HexLayers) -> Result<(), MalformedSource> {
    let (table, fault) = if hex.terrain.is_sea() && hex.sea_zone.is_none() {
        (SourceTable::SeaZones, "is sea and needs a sea zone")
    } else if hex.terrain.is_land() && hex.sea_zone.is_some() {
        (SourceTable::SeaZones, "is land and cannot have a sea zone")
    } else if hex.terrain.is_sea() && hex.owner.is_some() {
        (SourceTable::Owners, "is sea and cannot have an owner")
    } else {
        return Ok(());
    };
    Err(MalformedSource {
        table,
        line: usize::from(hex.coord.y) + 1,
        reason: format!("hex {} {fault}", hex_label(hex.coord)),
    })
}

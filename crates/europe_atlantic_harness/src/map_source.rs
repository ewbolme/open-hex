//! The readable map source: its text form, its parsed form, and the errors of a malformed source.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use scenario_schema::{NationId, SeaZoneId, WeatherZoneId};

/// One text of the map source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceTable {
    /// Meaning of each grid character, and the map size.
    Legend,
    /// Terrain grid.
    Terrain,
    /// Owner grid.
    Owners,
    /// Sea-zone grid.
    SeaZones,
    /// Weather-zone grid.
    WeatherZones,
    /// Named places and unnamed facility hexes.
    Sites,
    /// Rail and road lines.
    Lines,
    /// River edges.
    Rivers,
    /// Latitude and longitude of each named place.
    ReferencePlaces,
}

impl fmt::Display for SourceTable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Legend => "legend",
            Self::Terrain => "terrain",
            Self::Owners => "owners",
            Self::SeaZones => "sea zones",
            Self::WeatherZones => "weather zones",
            Self::Sites => "sites",
            Self::Lines => "lines",
            Self::Rivers => "rivers",
            Self::ReferencePlaces => "reference places",
        })
    }
}

/// The map source as plain text, one field per table.
///
/// The four grids hold one line per row and one character per hex, with no comments. In every
/// other table a row is one line of fields separated by `|`, with blanks around a field ignored;
/// an empty line and a line that starts with `#` are skipped but still counted. `-` stands for
/// "none".
///
/// | Table | Rows |
/// | :--- | :--- |
/// | `legend` | `size \| width \| height` |
/// | | `terrain \| character \| terrain type`, as `map.json` spells it |
/// | | `owner \| character \| major \| nation`, `owner \| character \| minor \| nation`, or `owner \| character \| none` |
/// | | `sea_zone \| character \| identifier \| name \| open` (or `closed`), or `sea_zone \| character \| none` |
/// | | `weather_zone \| character \| identifier \| name` |
/// | `sites` | `name \| x \| y \| victory points \| civilian factories \| military factories \| port \| airfield \| depot \| fort` |
/// | `lines` | `rail \| line name \| depot spacing \| depot level \| waypoint ; waypoint ; ...`, where a waypoint is a named place or `x,y`; a `road` row has the same fields and `-` for spacing and level |
/// | `rivers` | `x \| y \| direction`, with `n`, `ne`, `se`, `s`, `sw` or `nw`; one row per edge |
/// | `reference_places` | `name \| latitude \| longitude \| owner \| capital` (or `-`), in degrees |
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MapSourceText {
    /// Legend table.
    pub legend: String,
    /// Terrain grid.
    pub terrain: String,
    /// Owner grid.
    pub owners: String,
    /// Sea-zone grid.
    pub sea_zones: String,
    /// Weather-zone grid.
    pub weather_zones: String,
    /// Sites table.
    pub sites: String,
    /// Lines table.
    pub lines: String,
    /// River-edge table.
    pub rivers: String,
    /// Reference table.
    pub reference_places: String,
}

impl MapSourceText {
    /// Returns the map source of the pack, which the crate embeds at compile time.
    pub fn embedded() -> Self {
        Self::default()
    }
}

/// The map source is malformed at one line of one table.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("malformed map source: {table}, line {line}: {reason}")]
pub struct MalformedSource {
    /// Table that holds the fault.
    pub table: SourceTable,
    /// Line of the fault, counted from 1 in the table's text.
    pub line: usize,
    /// What is wrong with the line.
    pub reason: String,
}

/// A named place with its real position, kept apart from the grid positions of the sites table.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferencePlace {
    /// Name, equal to the city name on the map.
    pub name: String,
    /// Degrees north.
    pub latitude: f64,
    /// Degrees east.
    pub longitude: f64,
    /// Nation that owns the place at the start.
    pub owner: NationId,
    /// Whether the place is its owner's capital.
    pub capital: bool,
}

/// A parsed map source.
#[derive(Debug, Clone, PartialEq)]
pub struct MapSource {
    /// Map width in columns.
    pub width: u16,
    /// Map height in rows.
    pub height: u16,
    /// Name of each weather zone of the legend.
    pub weather_zone_names: BTreeMap<WeatherZoneId, String>,
    /// Sea zones that the legend marks as closed waters.
    pub closed_waters: BTreeSet<SeaZoneId>,
    /// Rows of the reference table, in source order.
    pub reference_places: Vec<ReferencePlace>,
}

impl MapSource {
    /// Parses a map source.
    ///
    /// # Errors
    ///
    /// Returns [`MalformedSource`] for the first fault: a grid of the wrong size, an unknown
    /// character or word, a missing or unreadable field, a coordinate off the map, an unnamed
    /// site with victory points, or a waypoint that names no site. A grid with too few rows is
    /// reported at the line of its first missing row, one with too many at its first extra row.
    pub fn parse(_text: &MapSourceText) -> Result<Self, MalformedSource> {
        Err(MalformedSource {
            table: SourceTable::Legend,
            line: 0,
            reason: "the map source parser is not built yet".to_owned(),
        })
    }
}

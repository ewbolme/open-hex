//! The readable map source: its text form, its parsed form, and the errors of a malformed source.

mod grids;
mod legend;
mod lines;
mod reference_places;
mod rivers;
mod sites;
mod table_rows;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use scenario_schema::{HexCoord, NationId, SeaZoneId, WeatherZoneId};

use self::grids::HexGrid;
pub(crate) use self::grids::HexLayers;
use self::legend::{Legend, MapSize};
pub(crate) use self::lines::{LineDepots, LineKind, TransportLine};
pub(crate) use self::rivers::RiverEdge;
pub(crate) use self::sites::Site;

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
        Self {
            legend: include_str!("../map_source/legend.txt").to_owned(),
            terrain: include_str!("../map_source/terrain.txt").to_owned(),
            owners: include_str!("../map_source/owners.txt").to_owned(),
            sea_zones: include_str!("../map_source/sea_zones.txt").to_owned(),
            weather_zones: include_str!("../map_source/weather_zones.txt").to_owned(),
            sites: include_str!("../map_source/sites.txt").to_owned(),
            lines: include_str!("../map_source/lines.txt").to_owned(),
            rivers: include_str!("../map_source/rivers.txt").to_owned(),
            reference_places: include_str!("../map_source/reference_places.txt").to_owned(),
        }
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
    /// Name of each sea zone of the legend.
    pub(crate) sea_zone_names: BTreeMap<SeaZoneId, String>,
    /// Content of the four grids, one record per hex in row-major order.
    pub(crate) hexes: Vec<HexLayers>,
    /// Rows of the sites table, in source order.
    pub(crate) sites: Vec<Site>,
    /// Rows of the lines table, in source order.
    pub(crate) lines: Vec<TransportLine>,
    /// Rows of the river table, in source order.
    pub(crate) river_edges: Vec<RiverEdge>,
}

impl MapSource {
    /// Parses a map source.
    ///
    /// # Errors
    ///
    /// Returns [`MalformedSource`] for the first of these faults:
    ///
    /// - **Any table:** a missing or surplus field, an empty name, an unreadable number or
    ///   identifier, or a coordinate off the map.
    /// - **Legend:** a size that is missing, stated twice or zero; an unknown kind of row, terrain
    ///   type or kind of owner; a sea zone that is neither open nor closed; or a character or zone
    ///   that is defined twice.
    /// - **Grids:** a grid of the wrong size, a character that the legend lacks, a sea hex without
    ///   a sea zone or with an owner, or a land hex with a sea zone. A grid with too few rows is
    ///   reported at the line of its first missing row, one with too many at its first extra row.
    /// - **Sites:** a site on a hex that is not land, a second site with the same hex or name, or
    ///   an unnamed site with victory points.
    /// - **Lines:** a line that is neither rail nor road, a road with depots, a depot spacing
    ///   without a depot level or the reverse, a single waypoint, or a waypoint that is neither a
    ///   named site nor a coordinate.
    /// - **Rivers:** an unknown direction, an edge on the border of the map, or an edge with a hex
    ///   on either side that is not land.
    /// - **Reference places:** an owner that the legend lacks, a capital field that is neither
    ///   `capital` nor `-`, a latitude outside -90 to 90 degrees, or a longitude outside -180 to
    ///   180 degrees.
    pub fn parse(text: &MapSourceText) -> Result<Self, MalformedSource> {
        let legend = Legend::parse(&text.legend)?;
        let hexes = grids::parse_hex_layers(text, &legend)?;
        let grid = HexGrid {
            size: legend.size,
            hexes: &hexes,
        };
        let sites = sites::parse_sites(&text.sites, grid)?;
        let lines = lines::parse_lines(&text.lines, legend.size, &sites)?;
        let river_edges = rivers::parse_rivers(&text.rivers, grid)?;
        let reference_places =
            reference_places::parse_reference_places(&text.reference_places, &legend)?;
        Ok(Self {
            width: legend.size.width,
            height: legend.size.height,
            weather_zone_names: legend.weather_zone_names,
            closed_waters: legend.closed_waters,
            reference_places,
            sea_zone_names: legend.sea_zone_names,
            hexes,
            sites,
            lines,
            river_edges,
        })
    }

    /// Returns what the grids say about a hex, or `None` when it is off the map.
    pub(crate) fn hex_at(&self, coord: HexCoord) -> Option<&HexLayers> {
        self.grid().hex_at(coord)
    }

    /// Returns whether a hex is land of the map.
    pub(crate) fn is_land(&self, coord: HexCoord) -> bool {
        self.grid().is_land(coord)
    }

    /// Returns the grids for a search by coordinate.
    fn grid(&self) -> HexGrid<'_> {
        HexGrid {
            size: MapSize {
                width: self.width,
                height: self.height,
            },
            hexes: &self.hexes,
        }
    }
}

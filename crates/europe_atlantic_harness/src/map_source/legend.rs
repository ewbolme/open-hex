//! The legend table: the map size and the meaning of each grid character.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{NationId, SeaZoneId, TerrainType, WeatherZoneId};

use super::table_rows::{TableRow, table_rows};
use super::{MalformedSource, SourceTable};

/// Width and height of the map in hexes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct MapSize {
    /// Number of columns.
    pub(super) width: u16,
    /// Number of rows.
    pub(super) height: u16,
}

/// The parsed legend.
#[derive(Debug, Default)]
pub(super) struct Legend {
    /// Size of every grid.
    pub(super) size: MapSize,
    /// Terrain of each character of the terrain grid.
    pub(super) terrain: BTreeMap<char, TerrainType>,
    /// Owner of each character of the owner grid; `None` is sea or land without an owner.
    pub(super) owners: BTreeMap<char, Option<NationId>>,
    /// Sea zone of each character of the sea-zone grid; `None` is land.
    pub(super) sea_zones: BTreeMap<char, Option<SeaZoneId>>,
    /// Weather zone of each character of the weather-zone grid.
    pub(super) weather_zones: BTreeMap<char, WeatherZoneId>,
    /// Name of each sea zone.
    pub(super) sea_zone_names: BTreeMap<SeaZoneId, String>,
    /// Sea zones without a passage to another sea.
    pub(super) closed_waters: BTreeSet<SeaZoneId>,
    /// Name of each weather zone.
    pub(super) weather_zone_names: BTreeMap<WeatherZoneId, String>,
}

impl Legend {
    /// Parses the legend table.
    pub(super) fn parse(text: &str) -> Result<Self, MalformedSource> {
        let mut legend = Self::default();
        for row in table_rows(SourceTable::Legend, text) {
            legend.read_row(&row)?;
        }
        if legend.size == MapSize::default() {
            return Err(MalformedSource {
                table: SourceTable::Legend,
                line: text.lines().count() + 1,
                reason: "the row \"size | width | height\" is missing".to_owned(),
            });
        }
        Ok(legend)
    }

    /// Adds one row, whose first field says what it describes.
    fn read_row(&mut self, row: &TableRow<'_>) -> Result<(), MalformedSource> {
        match row.fields.first().copied().unwrap_or_default() {
            "size" => self.read_size(row),
            "terrain" => self.read_terrain(row),
            "owner" => self.read_owner(row),
            "sea_zone" => self.read_sea_zone(row),
            "weather_zone" => self.read_weather_zone(row),
            unknown => Err(row.malformed(format!(
                "unknown kind of row {unknown:?}; \
                 use size, terrain, owner, sea_zone or weather_zone"
            ))),
        }
    }

    /// Reads the map size.
    fn read_size(&mut self, row: &TableRow<'_>) -> Result<(), MalformedSource> {
        let [_, width, height] = row.exact_fields("size | width | height")?;
        if self.size != MapSize::default() {
            return Err(row.malformed("the map size is stated twice"));
        }
        self.size = MapSize {
            width: row.parse_field("width", width)?,
            height: row.parse_field("height", height)?,
        };
        if self.size.width == 0 || self.size.height == 0 {
            return Err(row.malformed("the map must have at least one column and one row"));
        }
        Ok(())
    }

    /// Reads the meaning of a terrain character.
    fn read_terrain(&mut self, row: &TableRow<'_>) -> Result<(), MalformedSource> {
        let [_, character, terrain_name] =
            row.exact_fields("terrain | character | terrain type")?;
        let terrain = TerrainType::ALL
            .into_iter()
            .find(|terrain| terrain.as_str() == terrain_name)
            .ok_or_else(|| row.malformed(format!("unknown terrain type {terrain_name:?}")))?;
        define_character(&mut self.terrain, row, character, terrain)
    }

    /// Reads the meaning of an owner character.
    fn read_owner(&mut self, row: &TableRow<'_>) -> Result<(), MalformedSource> {
        let (character, owner) = match *row.fields.as_slice() {
            [_, character, "none"] => (character, None),
            [_, character, "major", nation] => {
                let id = row.parse_field("nation identifier", nation)?;
                (character, Some(NationId::Major { id }))
            }
            [_, character, "minor", nation] => {
                let id = row.parse_field("nation identifier", nation)?;
                (character, Some(NationId::Minor { id }))
            }
            _ => {
                return Err(row.malformed(
                    "expected \"owner | character | major | nation\", \
                     \"owner | character | minor | nation\" or \"owner | character | none\"",
                ));
            }
        };
        define_character(&mut self.owners, row, character, owner)
    }

    /// Reads the meaning of a sea-zone character.
    fn read_sea_zone(&mut self, row: &TableRow<'_>) -> Result<(), MalformedSource> {
        if let [_, character, "none"] = *row.fields.as_slice() {
            return define_character(&mut self.sea_zones, row, character, None);
        }
        let [_, character, identifier, name, passage] =
            row.exact_fields("sea_zone | character | identifier | name | open or closed")?;
        let zone: SeaZoneId = row.parse_field("sea-zone identifier", identifier)?;
        match passage {
            "open" => {}
            "closed" => {
                self.closed_waters.insert(zone.clone());
            }
            unknown => {
                return Err(row.malformed(format!("{unknown:?} is neither open nor closed")));
            }
        }
        define_zone_name(&mut self.sea_zone_names, row, zone.clone(), name)?;
        define_character(&mut self.sea_zones, row, character, Some(zone))
    }

    /// Reads the meaning of a weather-zone character.
    fn read_weather_zone(&mut self, row: &TableRow<'_>) -> Result<(), MalformedSource> {
        let [_, character, identifier, name] =
            row.exact_fields("weather_zone | character | identifier | name")?;
        let zone: WeatherZoneId = row.parse_field("weather-zone identifier", identifier)?;
        define_zone_name(&mut self.weather_zone_names, row, zone.clone(), name)?;
        define_character(&mut self.weather_zones, row, character, zone)
    }
}

/// Records what a grid character means and refuses a second meaning for it.
fn define_character<Meaning>(
    meanings: &mut BTreeMap<char, Meaning>,
    row: &TableRow<'_>,
    character_field: &str,
    meaning: Meaning,
) -> Result<(), MalformedSource> {
    let character = row.parse_field("grid character", character_field)?;
    if meanings.insert(character, meaning).is_some() {
        return Err(row.malformed(format!("character {character:?} has two meanings")));
    }
    Ok(())
}

/// Records the name of a zone and refuses a second row for it.
fn define_zone_name<Zone: Ord>(
    zone_names: &mut BTreeMap<Zone, String>,
    row: &TableRow<'_>,
    zone: Zone,
    name: &str,
) -> Result<(), MalformedSource> {
    let name = row.text_field("zone name", name)?;
    if zone_names.insert(zone, name).is_some() {
        return Err(row.malformed("the zone is defined twice"));
    }
    Ok(())
}

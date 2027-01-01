//! One record per hex, filled from the grids, the sites, the lines and the rivers.

use std::collections::BTreeSet;

use scenario_schema::{HexCoord, HexDir, HexOverride};

use super::map_defaults::MapDefaults;
use crate::map_source::{HexLayers, LineDepots, LineKind, MapSource, RiverEdge, Site};

/// The records of all hexes of a map, in row-major order.
///
/// Every coordinate given to its methods comes from a parsed source and so lies on the map.
pub(super) struct HexRecords {
    /// Map width in columns.
    width: u16,
    /// Map height in rows.
    height: u16,
    /// One record per hex, also where it only repeats the defaults.
    records: Vec<HexOverride>,
}

impl HexRecords {
    /// Creates the records with what the grids say beyond the defaults.
    pub(super) fn from_layers(source: &MapSource, defaults: &MapDefaults) -> Self {
        Self {
            width: source.width,
            height: source.height,
            records: source
                .hexes
                .iter()
                .map(|hex| layer_record(hex, defaults))
                .collect(),
        }
    }

    /// Adds the city names and facilities of the sites.
    pub(super) fn add_sites(&mut self, sites: &[Site]) {
        for site in sites {
            self.edit(site.coord, |record| {
                record.city_name = site.name.clone();
                record.victory_points = site.victory_points;
                record.civilian_factories = site.civilian_factories;
                record.military_factories = site.military_factories;
                record.port_level = site.port_level;
                record.airfield_level = site.airfield_level;
                record.depot_level = site.depot_level;
                record.fort_level = site.fort_level;
            });
        }
    }

    /// Marks the hexes of a line and places its depots.
    ///
    /// The sites must have been added before: where a site has a depot too, the higher level wins.
    pub(super) fn add_line(&mut self, kind: LineKind, line_hexes: &[HexCoord]) {
        for coord in line_hexes {
            self.edit(*coord, |record| match kind {
                LineKind::Rail(_) => record.rail = true,
                LineKind::Road => record.road = true,
            });
        }
        if let LineKind::Rail(Some(LineDepots { spacing, level })) = kind {
            for coord in line_hexes.iter().step_by(spacing.get()) {
                self.edit(*coord, |record| {
                    record.depot_level = record.depot_level.max(level.get());
                });
            }
        }
    }

    /// Marks each river edge on both of its hexes.
    pub(super) fn add_rivers(&mut self, river_edges: &[RiverEdge]) {
        for edge in river_edges {
            self.add_river_side(edge.hex, edge.direction);
            self.add_river_side(edge.opposite_hex, edge.direction.opposite());
        }
    }

    /// Returns the finished records.
    pub(super) fn into_overrides(self) -> Vec<HexOverride> {
        self.records
    }

    /// Marks a river on one side of a hex.
    fn add_river_side(&mut self, coord: HexCoord, direction: HexDir) {
        self.edit(coord, |record| {
            record.river_edges.insert(direction);
        });
    }

    /// Applies an edit to the record of a hex.
    fn edit(&mut self, coord: HexCoord, edit: impl FnOnce(&mut HexOverride)) {
        let record = coord
            .checked_to_hex_id(self.width, self.height)
            .and_then(|hex_id| usize::try_from(hex_id.0).ok())
            .and_then(|index| self.records.get_mut(index));
        if let Some(record) = record {
            edit(record);
        }
    }
}

/// Creates the record of a hex with the layers that differ from the defaults.
fn layer_record(hex: &HexLayers, defaults: &MapDefaults) -> HexOverride {
    HexOverride {
        coord: hex.coord,
        terrain: Some(hex.terrain).filter(|terrain| *terrain != defaults.terrain),
        weather_zone_id: Some(&hex.weather_zone)
            .filter(|zone| **zone != defaults.weather_zone)
            .cloned(),
        sea_zone_id: hex
            .sea_zone
            .clone()
            .filter(|zone| Some(zone) != defaults.sea_zone.as_ref()),
        initial_owner: hex.owner.clone(),
        city_name: None,
        victory_points: 0,
        civilian_factories: 0,
        military_factories: 0,
        port_level: 0,
        airfield_level: 0,
        depot_level: 0,
        fort_level: 0,
        rail: false,
        road: false,
        river_edges: BTreeSet::new(),
        strait_edges: BTreeSet::new(),
    }
}

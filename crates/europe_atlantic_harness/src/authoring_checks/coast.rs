//! The Coast check: every port reaches the open sea, and every sea zone is reached by a port.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use scenario_schema::{HexCoord, HexDef, SeaZoneId};

use super::Fault;
use super::embedded_source::embedded_source;
use super::map_grid::{MapGrid, city_suffix, hex_label};
use crate::loaded_pack::LoadedPack;

/// Ocean columns between the American coast block and the Europe window.
const OCEAN_COLUMNS: RangeInclusive<u16> = 36..=39;

/// The map with the waters that decide which ports are open-sea ports.
struct Waters<'pack> {
    /// Every hex of the map.
    grid: &'pack MapGrid,
    /// Sea hexes joined to the ocean columns.
    open_sea: BTreeSet<HexCoord>,
    /// Zones that need no way to the open sea.
    closed_waters: &'pack BTreeSet<SeaZoneId>,
}

/// Finds ports without a way to the open sea and zones that no open-sea port reaches.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let source = match embedded_source() {
        Ok(source) => source,
        Err(fault) => return vec![fault],
    };
    let grid = MapGrid::new(&pack.bundle.map);
    let waters = Waters {
        open_sea: find_open_sea(&grid),
        closed_waters: &source.closed_waters,
        grid: &grid,
    };
    let mut faults = find_cut_off_ports(&waters);
    faults.extend(find_unreached_zones(&waters));
    faults
}

/// Returns the sea hexes that are connected by sea to the ocean columns.
fn find_open_sea(grid: &MapGrid) -> BTreeSet<HexCoord> {
    let ocean = grid
        .hexes()
        .map(|(coord, _)| coord)
        .filter(|coord| OCEAN_COLUMNS.contains(&coord.x));
    grid.connected_from(ocean, |_, hex| hex.terrain.is_sea())
}

impl Waters<'_> {
    /// Tells whether a hex belongs to a closed water.
    fn is_closed(&self, hex: &HexDef) -> bool {
        let zone = hex.sea_zone_id.as_ref();
        zone.is_some_and(|zone| self.closed_waters.contains(zone))
    }

    /// Lists the ports of the map.
    fn ports(&self) -> impl Iterator<Item = (HexCoord, &HexDef)> {
        self.grid.hexes().filter(|(_, hex)| hex.port_level > 0)
    }

    /// Lists the hexes of the open sea beside a port, without those of closed waters.
    fn open_sea_beside(&self, port: HexCoord) -> impl Iterator<Item = HexCoord> {
        self.grid
            .neighbours(port)
            .filter(|(coord, hex)| self.open_sea.contains(coord) && !self.is_closed(hex))
            .map(|(coord, _)| coord)
    }

    /// Tells whether a port touches a closed water.
    fn is_on_closed_water(&self, port: HexCoord) -> bool {
        self.grid
            .neighbours(port)
            .any(|(_, hex)| self.is_closed(hex))
    }
}

/// Finds the ports that touch neither the open sea nor a closed water.
fn find_cut_off_ports(waters: &Waters<'_>) -> Vec<Fault> {
    waters
        .ports()
        .filter(|(port, _)| {
            waters.open_sea_beside(*port).next().is_none() && !waters.is_on_closed_water(*port)
        })
        .map(|(port, hex)| {
            Fault::new(
                hex_label(port),
                format!(
                    "the port{} has no way by sea to the ocean columns {} to {}; \
                     open a channel on the terrain grid or remove the port",
                    city_suffix(hex),
                    OCEAN_COLUMNS.start(),
                    OCEAN_COLUMNS.end()
                ),
            )
        })
        .collect()
}

/// Finds the zones, other than closed waters, of which no open-sea port reaches a hex.
fn find_unreached_zones(waters: &Waters<'_>) -> Vec<Fault> {
    let port_waters: Vec<HexCoord> = waters
        .ports()
        .flat_map(|(port, _)| waters.open_sea_beside(port))
        .collect();
    let reached = waters
        .grid
        .connected_from(port_waters, |_, hex| hex.terrain.is_sea());
    let mut reached_zones = BTreeSet::new();
    let mut open_zones = BTreeSet::new();
    for (coord, hex) in waters.grid.hexes() {
        let Some(zone) = hex.sea_zone_id.as_ref().filter(|_| !waters.is_closed(hex)) else {
            continue;
        };
        open_zones.insert(zone);
        if reached.contains(&coord) {
            reached_zones.insert(zone);
        }
    }
    open_zones
        .difference(&reached_zones)
        .map(|zone| {
            Fault::new(
                zone.as_str(),
                "no open-sea port reaches this sea zone; join it to the open sea, \
                 or mark it as closed in the legend if it is a closed water",
            )
        })
        .collect()
}

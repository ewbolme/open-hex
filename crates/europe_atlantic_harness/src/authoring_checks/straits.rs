//! The six straits that must stay open, and the search for a sea path through each.
//!
//! The path must stay near the strait, because most of these waters are also joined by a long way
//! round that must not count as a passage.

use scenario_schema::HexCoord;
use sim_core::hex_distance;

use super::Fault;
use super::map_grid::MapGrid;
use crate::projection::project;

/// A position in degrees north and degrees east.
type Position = (f64, f64);

/// A strait and the waters that it joins.
struct Strait {
    /// Name under which a closed strait is reported.
    name: &'static str,
    /// Middle of the strait.
    center: Position,
    /// Largest distance in hexes from the middle that a path through the strait may have.
    radius: u32,
    /// Places in the open water at both ends, within the radius.
    ends: [Position; 2],
}

/// Every strait that the design names (§2.3.1). Each radius reaches the water at both ends, and
/// inside it the strait is the only way from one end to the other.
const STRAITS: [Strait; 6] = [
    Strait {
        name: "Gibraltar",
        center: (35.95, -5.60),
        radius: 6,
        ends: [(36.2, -7.5), (36.0, -3.0)],
    },
    Strait {
        name: "Dover",
        center: (51.00, 1.45),
        radius: 6,
        ends: [(50.2, -0.8), (52.5, 3.0)],
    },
    Strait {
        name: "Danish straits",
        center: (55.50, 11.50),
        radius: 8,
        ends: [(57.3, 11.3), (54.8, 14.0)],
    },
    Strait {
        name: "Messina",
        center: (38.20, 15.60),
        radius: 5,
        ends: [(39.0, 14.8), (37.5, 16.3)],
    },
    Strait {
        name: "Dardanelles",
        center: (40.20, 26.40),
        radius: 5,
        ends: [(39.8, 25.2), (40.7, 28.0)],
    },
    Strait {
        name: "Bosporus",
        center: (41.10, 29.05),
        radius: 5,
        ends: [(40.7, 28.0), (42.0, 29.5)],
    },
];

/// Reports each strait that no sea path passes.
pub(super) fn find_closed_straits(grid: &MapGrid) -> Vec<Fault> {
    STRAITS
        .iter()
        .filter(|strait| !is_open(grid, strait))
        .map(|strait| {
            Fault::new(
                strait.name,
                format!(
                    "no sea path within {} hexes of the strait passes through it; \
                     draw a channel of sea hexes on the terrain grid",
                    strait.radius
                ),
            )
        })
        .collect()
}

/// Tells whether a sea path near the strait joins the waters at its two ends.
fn is_open(grid: &MapGrid, strait: &Strait) -> bool {
    let [start, end] = strait.ends.map(hex_of);
    let (Some(center), Some(start), Some(end)) = (hex_of(strait.center), start, end) else {
        return false;
    };
    let reached = grid.connected_from(hexes_at_end(grid, start), |coord, hex| {
        hex.terrain.is_sea() && hex_distance(coord, center) <= strait.radius
    });
    hexes_at_end(grid, end).any(|coord| reached.contains(&coord))
}

/// Lists the hex at one end of a strait and its neighbours, so that a coast drawn one hex off
/// does not matter.
fn hexes_at_end(grid: &MapGrid, end: HexCoord) -> impl Iterator<Item = HexCoord> {
    let neighbours = grid.neighbours(end).map(|(neighbour, _)| neighbour);
    std::iter::once(end).chain(neighbours)
}

/// Projects a position to its hex, or returns `None` when it lies north or west of the grid.
fn hex_of((latitude, longitude): Position) -> Option<HexCoord> {
    let position = project(latitude, longitude);
    Some(HexCoord::new(
        u16::try_from(position.column).ok()?,
        u16::try_from(position.row).ok()?,
    ))
}

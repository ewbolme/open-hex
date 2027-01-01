//! The Sea zones check: zones in one piece, adjacency as the grid has it, and open straits.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{HexCoord, SeaZoneDef, SeaZoneId};

use super::Fault;
use super::map_grid::MapGrid;
use super::straits::find_closed_straits;
use crate::hex_label::hex_label;
use crate::loaded_pack::LoadedPack;

/// Finds empty and divided zones, wrong adjacencies and closed straits.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let grid = MapGrid::new(&pack.bundle.map);
    let sea_zones = &pack.bundle.map.sea_zones;
    let mut faults = find_empty_or_divided_zones(&grid, sea_zones);
    faults.extend(find_wrong_adjacencies(&grid, sea_zones));
    faults.extend(find_closed_straits(&grid));
    faults
}

/// Finds the declared zones that have no hex or more than one connected group of hexes.
fn find_empty_or_divided_zones(
    grid: &MapGrid,
    sea_zones: &BTreeMap<SeaZoneId, SeaZoneDef>,
) -> Vec<Fault> {
    let mut hexes_by_zone: BTreeMap<&SeaZoneId, Vec<HexCoord>> = BTreeMap::new();
    for (coord, hex) in grid.hexes() {
        if let Some(zone) = &hex.sea_zone_id {
            hexes_by_zone.entry(zone).or_default().push(coord);
        }
    }
    let describe_zone = |zone: &SeaZoneId| {
        let zone_hexes = hexes_by_zone.get(zone).map_or(&[][..], Vec::as_slice);
        describe_zone_shape(grid, zone, zone_hexes).map(|reason| Fault::new(zone.as_str(), reason))
    };
    sea_zones.keys().filter_map(describe_zone).collect()
}

/// Says what is wrong with the shape of a zone, or returns `None` when it is in one piece.
fn describe_zone_shape(grid: &MapGrid, zone: &SeaZoneId, hexes: &[HexCoord]) -> Option<String> {
    let Some(&first_hex) = hexes.first() else {
        return Some(
            "the sea zone has no hex; draw it on the sea-zone grid or remove it".to_owned(),
        );
    };
    let first_piece =
        grid.connected_from([first_hex], |_, hex| hex.sea_zone_id.as_ref() == Some(zone));
    let separate_hex = hexes.iter().find(|coord| !first_piece.contains(coord))?;
    Some(format!(
        "the sea zone is in pieces: no path inside it joins {} to {}; \
         join the pieces or give one of them to another zone",
        hex_label(first_hex),
        hex_label(*separate_hex)
    ))
}

/// Finds the pairs of zones that are declared adjacent and do not touch, or the reverse, and
/// reports each pair under both of its zones.
fn find_wrong_adjacencies(
    grid: &MapGrid,
    sea_zones: &BTreeMap<SeaZoneId, SeaZoneDef>,
) -> Vec<Fault> {
    let touching_pairs: BTreeSet<(&SeaZoneId, &SeaZoneId)> = grid
        .touching_sea_zones()
        .into_iter()
        .flat_map(|(zone, others)| others.into_iter().map(move |other| (zone, other)))
        .collect();
    let declared_pairs: BTreeSet<(&SeaZoneId, &SeaZoneId)> = sea_zones
        .iter()
        .flat_map(|(zone, definition)| {
            let others = definition.adjacent_sea_zones.iter();
            others.map(move |other| (zone, other))
        })
        .collect();
    // A pair that is declared on one side only is wrong too, and is reported once per zone.
    let wrong_pairs: BTreeSet<(&SeaZoneId, &SeaZoneId)> = touching_pairs
        .symmetric_difference(&declared_pairs)
        .flat_map(|&(zone, other)| [(zone, other), (other, zone)])
        .collect();
    wrong_pairs
        .into_iter()
        .map(|(zone, other)| {
            let is_touching = touching_pairs.contains(&(zone, other));
            Fault::new(zone.as_str(), describe_wrong_adjacency(other, is_touching))
        })
        .collect()
}

/// Says how the declared adjacency with `other` differs from the grid.
fn describe_wrong_adjacency(other: &SeaZoneId, is_touching: bool) -> String {
    let contradiction = if is_touching {
        "touches it on the grid, but the two are not declared adjacent to each other"
    } else {
        "is declared adjacent, but no hex of one touches a hex of the other"
    };
    format!("{other} {contradiction}; run regenerate-map")
}

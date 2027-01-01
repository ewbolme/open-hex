//! The Rail check: no rail hex stands alone, and every capital of a major power lies on rail.

use super::Fault;
use super::map_grid::{MapGrid, city_suffix};
use crate::hex_label::hex_label;
use crate::loaded_pack::LoadedPack;

/// Finds lonely rail hexes and capitals of major powers away from the rail.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let grid = MapGrid::new(&pack.bundle.map);
    let mut faults = find_lonely_rail_hexes(&grid);
    faults.extend(find_capitals_without_rail(pack, &grid));
    faults
}

/// Finds the rail hexes without a rail neighbour.
fn find_lonely_rail_hexes(grid: &MapGrid) -> Vec<Fault> {
    grid.hexes()
        .filter(|(_, hex)| hex.rail)
        .filter(|(coord, _)| !grid.neighbours(*coord).any(|(_, neighbour)| neighbour.rail))
        .map(|(coord, hex)| {
            Fault::new(
                hex_label(coord),
                format!(
                    "the rail hex{} has no rail neighbour; extend its line in the line table",
                    city_suffix(hex)
                ),
            )
        })
        .collect()
}

/// Finds the capitals of major powers that are not on a rail hex.
fn find_capitals_without_rail(pack: &LoadedPack, grid: &MapGrid) -> Vec<Fault> {
    let major_powers = &pack.bundle.factions.major_powers;
    major_powers
        .iter()
        .filter(|(_, power)| !grid.hex(power.capital_hex).is_some_and(|hex| hex.rail))
        .map(|(power_id, power)| {
            Fault::new(
                hex_label(power.capital_hex),
                format!(
                    "the capital of {power_id} has no rail; lead a rail line of the line table through it"
                ),
            )
        })
        .collect()
}

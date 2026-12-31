//! Hex geometry shared by missions and support: the sector of a mission and the hexes within
//! reach of a hex.

use sim_core::{HexCoord, HexId, StaticScenario, hex_distance};

/// Returns `true` when `hex` lies within `radius_hexes` of `center`.
pub(crate) fn sector_covers(center: HexCoord, radius_hexes: u8, hex: HexCoord) -> bool {
    hex_distance(center, hex) <= u32::from(radius_hexes)
}

/// Returns every on-map hex within `radius_hexes` of `center`, in ascending `HexId` order.
pub(crate) fn sector_hexes(
    scenario: &StaticScenario,
    center: HexCoord,
    radius_hexes: u8,
) -> Vec<HexId> {
    hexes_within(scenario, center, u16::from(radius_hexes))
}

/// Returns every on-map hex within `reach` hexes of `center`, in ascending `HexId` order.
pub(crate) fn hexes_within(scenario: &StaticScenario, center: HexCoord, reach: u16) -> Vec<HexId> {
    let last_column = center
        .x
        .saturating_add(reach)
        .min(scenario.map_width().saturating_sub(1));
    let last_row = center
        .y
        .saturating_add(reach)
        .min(scenario.map_height().saturating_sub(1));
    let mut hexes = Vec::new();
    for y in center.y.saturating_sub(reach)..=last_row {
        for x in center.x.saturating_sub(reach)..=last_column {
            let coordinate = HexCoord { x, y };
            if hex_distance(center, coordinate) > u32::from(reach) {
                continue;
            }
            if let Ok(hex) = scenario.hex_id(coordinate) {
                hexes.push(hex);
            }
        }
    }
    hexes
}

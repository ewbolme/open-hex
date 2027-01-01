//! Map snapshots for the record (design §2.3.1, "Snapshots").

use sim_core::{GroundUnitLocation, HexId, NationId, WorldState};

use super::allegiance::{Allegiances, nation_index, owner_index};
use crate::record::{MapSnapshot, SnapshotGroundUnit};

/// Index that stands for no nation.
const NO_NATION: i32 = -1;

/// Converts a position in the nation table to the index that a snapshot holds.
fn snapshot_index(index: Option<usize>) -> i32 {
    index
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(NO_NATION)
}

/// Draws the map of `world` at the end of `round`.
pub(super) fn take_snapshot(world: &WorldState, round: u32) -> MapSnapshot {
    let allegiances = Allegiances::read(world);
    let hexes = || (0..).map(HexId).take(world.hexes().len());
    let index_of = |nation: &NationId| nation_index(world.static_scenario(), nation);
    let ground_units = world.entities().ground_units.values().filter_map(|unit| {
        let GroundUnitLocation::LandHex { hex } = &unit.location else {
            return None;
        };
        Some(SnapshotGroundUnit {
            hex: world.hex_coord(*hex).ok()?,
            nation: snapshot_index(index_of(&unit.owner_nation)),
        })
    });
    MapSnapshot {
        round,
        owners: hexes()
            .map(|hex| snapshot_index(owner_index(world, hex)))
            .collect(),
        controllers: hexes()
            .map(|hex| allegiances.hex_controller(hex).cloned())
            .collect(),
        ground_units: ground_units.collect(),
    }
}

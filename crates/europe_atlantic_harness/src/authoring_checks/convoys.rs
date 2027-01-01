//! The Convoys check: the ports of a route belong to its powers, and its path exists on the map.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{ConvoyRouteDef, HexCoord, MajorPowerId, NationId, SeaZoneId};

use super::Fault;
use super::map_grid::MapGrid;
use crate::hex_label::hex_label;
use crate::loaded_pack::LoadedPack;
use crate::nation_identifier::nation_identifier;

/// Finds the routes with a port of another nation or a step between zones that do not touch.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let grid = MapGrid::new(&pack.bundle.map);
    let touching_zones = grid.touching_sea_zones();
    let mut faults = Vec::new();
    for (route_id, route) in &pack.bundle.economy.convoy_routes {
        let reasons = [
            describe_foreign_port(&grid, "origin", route.origin_port, &route.sender),
            describe_foreign_port(&grid, "destination", route.dest_port, &route.receiver),
            describe_false_step(&touching_zones, route),
        ];
        let route_faults = reasons.into_iter().flatten();
        faults.extend(route_faults.map(|reason| Fault::new(route_id.as_str(), reason)));
    }
    faults
}

/// Says who owns a port that should belong to `power`, or returns `None` when it does.
fn describe_foreign_port(
    grid: &MapGrid,
    end: &str,
    port: HexCoord,
    power: &MajorPowerId,
) -> Option<String> {
    let owner = grid.hex(port).and_then(|hex| hex.initial_owner.as_ref());
    if matches!(owner, Some(NationId::Major { id }) if id == power) {
        return None;
    }
    let owner_text = owner.map_or("no nation", nation_identifier);
    Some(format!(
        "the {end} port {} belongs to {owner_text} and must belong to {power}; \
         choose a port of {power}",
        hex_label(port)
    ))
}

/// Names the first two consecutive zones of a route that do not touch on the map.
fn describe_false_step(
    touching_zones: &BTreeMap<&SeaZoneId, BTreeSet<&SeaZoneId>>,
    route: &ConvoyRouteDef,
) -> Option<String> {
    let following_zones = route.sea_zone_path.iter().skip(1);
    let mut steps = route.sea_zone_path.iter().zip(following_zones);
    let (zone, next_zone) = steps.find(|(zone, next_zone)| {
        !touching_zones
            .get(zone)
            .is_some_and(|neighbours| neighbours.contains(next_zone))
    })?;
    Some(format!(
        "no hex of {zone} touches a hex of {next_zone}; lead the path through the zones between them"
    ))
}

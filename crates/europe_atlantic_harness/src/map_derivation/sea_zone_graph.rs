//! The sea zones with the neighbours that the grid gives them.

use std::collections::BTreeMap;

use scenario_schema::{SeaZoneDef, SeaZoneId, odd_q_neighbors};

use crate::map_source::MapSource;

/// Defines every sea zone of the legend; two zones are adjacent where a hex of one touches a hex
/// of the other.
pub(super) fn sea_zone_definitions(source: &MapSource) -> BTreeMap<SeaZoneId, SeaZoneDef> {
    let mut definitions: BTreeMap<SeaZoneId, SeaZoneDef> = source
        .sea_zone_names
        .iter()
        .map(|(zone, name)| {
            let definition = SeaZoneDef {
                name: name.clone(),
                adjacent_sea_zones: Default::default(),
            };
            (zone.clone(), definition)
        })
        .collect();
    for (zone, neighbouring_zone) in touching_zones(source) {
        if let Some(definition) = definitions.get_mut(zone) {
            definition
                .adjacent_sea_zones
                .insert(neighbouring_zone.clone());
        }
    }
    definitions
}

/// Lists the zones on both sides of every edge between two zones, once from each side.
fn touching_zones(source: &MapSource) -> impl Iterator<Item = (&SeaZoneId, &SeaZoneId)> {
    source
        .hexes
        .iter()
        .filter_map(|hex| Some((hex.coord, hex.sea_zone.as_ref()?)))
        .flat_map(|(coord, zone)| {
            odd_q_neighbors(coord, source.width, source.height)
                .filter_map(|(_, neighbour)| source.hex_at(neighbour)?.sea_zone.as_ref())
                .filter(move |neighbouring_zone| *neighbouring_zone != zone)
                .map(move |neighbouring_zone| (zone, neighbouring_zone))
        })
}

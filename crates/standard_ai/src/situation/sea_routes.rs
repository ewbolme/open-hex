//! Sea hexes of the zones and sea routes to the convoy routes.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use sim_core::{ConvoyRouteId, HexId, SeaZoneId, StaticScenario};

use super::hex_grid::HexGrid;
use super::hex_map::HexMap;
use super::routes::{ANY_LENGTH, RouteField};

/// Sea routes of any length from everywhere to each convoy route, searched when first asked for.
#[derive(Debug)]
pub(crate) struct ConvoySeaRoutes<'a> {
    /// Sea hexes of each zone in ascending order.
    hexes_by_zone: BTreeMap<&'a SeaZoneId, Vec<HexId>>,
    /// Zones of each convoy route and the routes to them.
    approaches: BTreeMap<&'a ConvoyRouteId, ConvoyApproach<'a>>,
}

/// One convoy route and the ways to it.
#[derive(Debug)]
struct ConvoyApproach<'a> {
    /// Sea zones that the convoys pass.
    sea_zones: &'a [SeaZoneId],
    /// Sea routes to the hexes of these zones.
    routes: OnceCell<RouteField>,
}

impl<'a> ConvoySeaRoutes<'a> {
    /// Sorts the sea hexes of `scenario` by zone; no route is searched yet.
    pub(crate) fn prepare(scenario: &'a StaticScenario) -> Self {
        let mut hexes_by_zone: BTreeMap<&SeaZoneId, Vec<HexId>> = BTreeMap::new();
        for hex in HexGrid::new(scenario).hexes() {
            if let Some(zone) = sea_zone_of(scenario, hex) {
                hexes_by_zone.entry(zone).or_default().push(hex);
            }
        }
        let convoy_routes = scenario.convoy_routes().iter();
        let approaches = convoy_routes.map(|(route_id, route)| {
            let approach = ConvoyApproach {
                sea_zones: &route.sea_zone_path,
                routes: OnceCell::new(),
            };
            (route_id, approach)
        });
        Self {
            hexes_by_zone,
            approaches: approaches.collect(),
        }
    }

    /// Sea hexes of `zone` in ascending order.
    pub(crate) fn hexes_of_zone(&self, zone: &SeaZoneId) -> &[HexId] {
        self.hexes_by_zone.get(zone).map_or(&[], Vec::as_slice)
    }

    /// Sea routes from everywhere to the nearest hex in a zone of the convoy route `route_id`, or
    /// `None` when the scenario has no such route. A port may be the start of a route.
    pub(crate) fn routes_to(
        &self,
        map: &HexMap<'_>,
        route_id: &ConvoyRouteId,
    ) -> Option<&RouteField> {
        let approach = self.approaches.get(route_id)?;
        Some(approach.routes.get_or_init(|| {
            let zones = approach.sea_zones.iter();
            let route_hexes = zones.flat_map(|zone| self.hexes_of_zone(zone)).copied();
            RouteField::search(map.grid(), route_hexes, ANY_LENGTH, |hex| map.is_sea(hex))
        }))
    }
}

/// Sea zone of `hex`, or `None` on land and outside the map.
pub(crate) fn sea_zone_of(scenario: &StaticScenario, hex: HexId) -> Option<&SeaZoneId> {
    let slot = scenario.static_hex(hex).ok()?.sea_zone?;
    scenario.sea_zone_for_slot(slot).ok()
}

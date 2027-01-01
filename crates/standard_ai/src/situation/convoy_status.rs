//! Which convoy routes ship goods, as far as the view shows it.

use fog_of_war::FowView;
use sim_core::{ConvoyRouteDef, HexCoord, MajorPowerId};

use super::hex_map::HexMap;
use super::war_status::{is_friendly, major_nation};

/// Tells whether `route` ships goods: its ends are two powers friendly to each other, which takes
/// both to be at war, and each port is in hands friendly to its end. The engine refuses a mission on
/// any other route.
///
/// Mirrors `rules::convoy::route_state` of `naval_and_air_ops`, which that crate does not export.
pub(crate) fn is_active(view: &FowView, map: &HexMap<'_>, route: &ConvoyRouteDef) -> bool {
    route.sender != route.receiver
        && is_friendly(view, &route.sender, &major_nation(&route.receiver))
        && is_port_held(view, map, route.origin_port, &route.sender)
        && is_port_held(view, map, route.dest_port, &route.receiver)
}

/// Tells whether the nation that holds `port` lets `power` use it.
fn is_port_held(view: &FowView, map: &HexMap<'_>, port: HexCoord, power: &MajorPowerId) -> bool {
    let port = map.grid().id(port);
    let owner = port
        .and_then(|port| view.hex_view(port))
        .and_then(|seen| seen.owner.as_ref());
    owner.is_some_and(|owner| is_friendly(view, power, owner))
}

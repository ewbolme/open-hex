//! Whether an air wing could support a ground attack (design §2.3.1, "Attacks and wings").

use sim_core::{
    ActiveAirDirectiveKind, AirWingState, HexCoord, HexId, MajorPowerId, NationId, WeatherState,
    WorldState, hex_distance,
};

/// Tells whether a wing friendly to `attacker` could support an attack on `target` in `world`.
///
/// These are the conditions under which the engine lets a wing support. The engine keeps its own
/// check private, so it is stated here again from the design.
pub(super) fn is_attack_supported(
    world: &WorldState,
    attacker: &MajorPowerId,
    target: HexCoord,
) -> bool {
    let is_storm_at_target = world
        .hex_id(target)
        .map_or(true, |target_hex| is_storm_at(world, target_hex));
    if is_storm_at_target {
        return false;
    }
    world.entities().air_wings.values().any(|wing| {
        covers(world, wing, target)
            && is_active(world, &wing.owner_nation)
            && world
                .can_share_friendly_access(attacker, &wing.owner_nation)
                .unwrap_or(false)
            && !is_storm_at(world, wing.airfield_hex)
    })
}

/// Tells whether `wing` is on close air support over a sector that holds `target`.
fn covers(world: &WorldState, wing: &AirWingState, target: HexCoord) -> bool {
    let Some(directive) = &wing.directive else {
        return false;
    };
    directive.directive == ActiveAirDirectiveKind::CloseAirSupport
        && world
            .hex_coord(directive.target_hex)
            .is_ok_and(|center| hex_distance(center, target) <= u32::from(directive.radius_hexes))
}

/// Tells whether `nation` is on the map and has not fallen.
fn is_active(world: &WorldState, nation: &NationId) -> bool {
    let states = world.diplomacy_weather();
    match nation {
        NationId::Major { id } => states
            .major_powers
            .get(id)
            .is_some_and(|power| !power.capitulated),
        NationId::Minor { id } => states
            .minor_nations
            .get(id)
            .is_some_and(|minor| minor.spawned && !minor.capitulated),
    }
}

/// Tells whether the weather at `hex` keeps aircraft on the ground.
fn is_storm_at(world: &WorldState, hex: HexId) -> bool {
    let scenario = world.static_scenario();
    let weather = scenario
        .static_hex(hex)
        .and_then(|static_hex| scenario.weather_zone_for_slot(static_hex.weather_zone))
        .ok()
        .and_then(|zone| world.diplomacy_weather().weather_zones.get(zone));
    matches!(
        weather,
        Some(WeatherState::RoughSeasStorm | WeatherState::SnowBlizzard)
    )
}

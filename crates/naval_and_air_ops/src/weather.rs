//! Weather effects on ships and aircraft (design sections 2.1 and 2.7.2).

use sim_core::{HexId, WeatherState, WorldState};

use crate::MUD_RAIN_SORTIE_BPS;
use crate::facts::RuleFacts;
use crate::facts_world::WorldFacts;

/// Returns `true` when the weather is a storm, which grounds aircraft and stops landings.
pub(crate) const fn is_storm(weather: Option<WeatherState>) -> bool {
    matches!(
        weather,
        Some(WeatherState::RoughSeasStorm | WeatherState::SnowBlizzard)
    )
}

/// Returns `true` when the live weather at `hex` is a storm.
pub(crate) fn is_storm_at(world: &WorldState, hex: HexId) -> bool {
    is_storm(WorldFacts::new(world).weather_at(hex))
}

/// Returns the yield multiplier of a sortie between `airfield` and `target`: the worse of the
/// two, where mud and rain cost part of the effect.
pub(crate) fn sortie_yield_bps(world: &WorldState, airfield: HexId, target: HexId) -> u16 {
    let facts = WorldFacts::new(world);
    let is_muddy = |hex| facts.weather_at(hex) == Some(WeatherState::MudRain);
    if is_muddy(airfield) || is_muddy(target) {
        MUD_RAIN_SORTIE_BPS
    } else {
        10_000
    }
}

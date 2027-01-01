//! The terrain and zones that the map file states once instead of on every hex.

use std::collections::BTreeMap;

use scenario_schema::{SeaZoneId, TerrainType, WeatherZoneId};

use super::MapDerivationError;
use crate::map_source::MapSource;

/// Values that a hex has when its record does not state them.
#[derive(Debug)]
pub(super) struct MapDefaults {
    /// Default terrain.
    pub(super) terrain: TerrainType,
    /// Default weather zone.
    pub(super) weather_zone: WeatherZoneId,
    /// Default sea zone; the schema allows one only when the default terrain is sea.
    pub(super) sea_zone: Option<SeaZoneId>,
}

impl MapDefaults {
    /// Chooses the most frequent terrain and zones, which keeps the file small.
    pub(super) fn most_frequent(source: &MapSource) -> Result<Self, MapDerivationError> {
        let hexes = &source.hexes;
        let terrain = most_frequent(hexes.iter().map(|hex| hex.terrain))
            .ok_or(MapDerivationError::EmptyMap)?;
        let weather_zone = most_frequent(hexes.iter().map(|hex| &hex.weather_zone))
            .ok_or(MapDerivationError::EmptyMap)?;
        let sea_zone = most_frequent(hexes.iter().filter_map(|hex| hex.sea_zone.as_ref()));
        Ok(Self {
            terrain,
            weather_zone: weather_zone.clone(),
            sea_zone: sea_zone.filter(|_| terrain.is_sea()).cloned(),
        })
    }
}

/// Returns the value that occurs most often, and of equally frequent values the smallest.
fn most_frequent<Layer: Ord>(layers: impl Iterator<Item = Layer>) -> Option<Layer> {
    let mut counts: BTreeMap<Layer, usize> = BTreeMap::new();
    for layer in layers {
        *counts.entry(layer).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|(layer, count), (other_layer, other_count)| {
            count.cmp(other_count).then_with(|| other_layer.cmp(layer))
        })
        .map(|(layer, _)| layer)
}

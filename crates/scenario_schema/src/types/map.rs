//! Map geometry (`odd-q`), sparse `MapBundle`, `HexDef`, and seasonal `WeatherSpec` types.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{HexCoord, HexId, NationId, SeaZoneId, WeatherZoneId};

/// Flat-top `odd-q` hex edge directions (`y = 0` North, odd `x` shifted south by `+0.5` row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HexDir {
    N,
    NE,
    SE,
    S,
    SW,
    NW,
}

impl HexDir {
    /// All six hex edge directions in clockwise order starting at North.
    pub const ALL: [Self; 6] = [Self::N, Self::NE, Self::SE, Self::S, Self::SW, Self::NW];

    /// Returns the opposite hex edge direction across a shared edge.
    pub const fn opposite(self) -> Self {
        match self {
            Self::N => Self::S,
            Self::NE => Self::SW,
            Self::SE => Self::NW,
            Self::S => Self::N,
            Self::SW => Self::NE,
            Self::NW => Self::SE,
        }
    }

    /// Returns the signed `(dx, dy)` offset for `odd-q` flat-top geometry from column `x`.
    pub const fn neighbor_offset(self, x: u16) -> (i32, i32) {
        if x.is_multiple_of(2) {
            match self {
                Self::N => (0, -1),
                Self::NE => (1, -1),
                Self::SE => (1, 0),
                Self::S => (0, 1),
                Self::SW => (-1, 0),
                Self::NW => (-1, -1),
            }
        } else {
            match self {
                Self::N => (0, -1),
                Self::NE => (1, 0),
                Self::SE => (1, 1),
                Self::S => (0, 1),
                Self::SW => (-1, 1),
                Self::NW => (-1, 0),
            }
        }
    }

    /// Computes the in-bounds `odd-q` neighbor using checked arithmetic (`REV-073`).
    pub fn neighbor(self, coord: HexCoord, width: u16, height: u16) -> Option<HexCoord> {
        if coord.x >= width || coord.y >= height {
            return None;
        }
        let (dx, dy) = self.neighbor_offset(coord.x);
        let nx = i32::from(coord.x).checked_add(dx)?;
        let ny = i32::from(coord.y).checked_add(dy)?;
        let nx = u16::try_from(nx).ok()?;
        let ny = u16::try_from(ny).ok()?;
        if nx < width && ny < height {
            Some(HexCoord { x: nx, y: ny })
        } else {
            None
        }
    }
}

/// Iterates over all in-bounds `(HexDir, HexCoord)` `odd-q` neighbors of `coord`.
pub fn odd_q_neighbors(
    coord: HexCoord,
    width: u16,
    height: u16,
) -> impl Iterator<Item = (HexDir, HexCoord)> {
    HexDir::ALL
        .into_iter()
        .filter_map(move |dir| dir.neighbor(coord, width, height).map(|n| (dir, n)))
}

/// Closed v1 hex terrain vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainType {
    Ocean,
    Coastal,
    Plains,
    Forest,
    Hills,
    Mountain,
    Desert,
    Marsh,
    Urban,
    Tundra,
}

impl TerrainType {
    /// All closed v1 terrain types.
    pub const ALL: [Self; 10] = [
        Self::Ocean,
        Self::Coastal,
        Self::Plains,
        Self::Forest,
        Self::Hills,
        Self::Mountain,
        Self::Desert,
        Self::Marsh,
        Self::Urban,
        Self::Tundra,
    ];

    /// Returns `true` for sea hexes (`Ocean` or `Coastal`).
    pub const fn is_sea(self) -> bool {
        matches!(self, Self::Ocean | Self::Coastal)
    }

    /// Returns `true` for land hexes.
    pub const fn is_land(self) -> bool {
        !self.is_sea()
    }

    /// Returns the canonical snake_case terrain key used in JSON/TOML and `AssetManifest`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ocean => "ocean",
            Self::Coastal => "coastal",
            Self::Plains => "plains",
            Self::Forest => "forest",
            Self::Hills => "hills",
            Self::Mountain => "mountain",
            Self::Desert => "desert",
            Self::Marsh => "marsh",
            Self::Urban => "urban",
            Self::Tundra => "tundra",
        }
    }
}

/// Sea zone definition with symmetric adjacency graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeaZoneDef {
    pub name: String,
    #[serde(default)]
    pub adjacent_sea_zones: BTreeSet<SeaZoneId>,
}

/// Raw authored map specification prior to sparse canonical normalization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawMapSpec {
    pub width: u16,
    pub height: u16,
    pub default_terrain: TerrainType,
    pub default_weather_zone: WeatherZoneId,
    #[serde(default)]
    pub default_sea_zone_id: Option<SeaZoneId>,
    #[serde(default)]
    pub sea_zones: BTreeMap<SeaZoneId, SeaZoneDef>,
    #[serde(default)]
    pub hex_overrides: Vec<HexOverride>,
}

/// Authored per-hex override in `RawMapSpec::hex_overrides` (`REV-051`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HexOverride {
    pub coord: HexCoord,
    #[serde(default)]
    pub terrain: Option<TerrainType>,
    #[serde(default)]
    pub weather_zone_id: Option<WeatherZoneId>,
    #[serde(default)]
    pub sea_zone_id: Option<SeaZoneId>,
    #[serde(default)]
    pub initial_owner: Option<NationId>,
    #[serde(default)]
    pub city_name: Option<String>,
    #[serde(default)]
    pub victory_points: u16,
    #[serde(default)]
    pub civilian_factories: u16,
    #[serde(default)]
    pub military_factories: u16,
    #[serde(default)]
    pub port_level: u8,
    #[serde(default)]
    pub airfield_level: u8,
    #[serde(default)]
    pub depot_level: u8,
    #[serde(default)]
    pub fort_level: u8,
    #[serde(default)]
    pub rail: bool,
    #[serde(default)]
    pub road: bool,
    #[serde(default)]
    pub river_edges: BTreeSet<HexDir>,
    #[serde(default)]
    pub strait_edges: BTreeSet<HexDir>,
}

/// Canonical per-hex override stored in `MapBundle::hex_overrides` without redundant `coord` (`REV-051`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalHexOverride {
    #[serde(default)]
    pub terrain: Option<TerrainType>,
    #[serde(default)]
    pub weather_zone_id: Option<WeatherZoneId>,
    #[serde(default)]
    pub sea_zone_id: Option<SeaZoneId>,
    #[serde(default)]
    pub initial_owner: Option<NationId>,
    #[serde(default)]
    pub city_name: Option<String>,
    #[serde(default)]
    pub victory_points: u16,
    #[serde(default)]
    pub civilian_factories: u16,
    #[serde(default)]
    pub military_factories: u16,
    #[serde(default)]
    pub port_level: u8,
    #[serde(default)]
    pub airfield_level: u8,
    #[serde(default)]
    pub depot_level: u8,
    #[serde(default)]
    pub fort_level: u8,
    #[serde(default)]
    pub rail: bool,
    #[serde(default)]
    pub road: bool,
    #[serde(default)]
    pub river_edges: BTreeSet<HexDir>,
    #[serde(default)]
    pub strait_edges: BTreeSet<HexDir>,
}

impl CanonicalHexOverride {
    /// Returns `true` when every field equals the canonical empty/default state.
    pub fn is_noop(&self) -> bool {
        *self == Self::default()
    }
}

/// Fully resolved hex properties returned by [`MapBundle::hex_at`] (`REV-051`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HexDef {
    pub terrain: TerrainType,
    pub weather_zone_id: WeatherZoneId,
    #[serde(default)]
    pub sea_zone_id: Option<SeaZoneId>,
    #[serde(default)]
    pub initial_owner: Option<NationId>,
    #[serde(default)]
    pub city_name: Option<String>,
    pub victory_points: u16,
    pub civilian_factories: u16,
    pub military_factories: u16,
    pub port_level: u8,
    pub airfield_level: u8,
    pub depot_level: u8,
    pub fort_level: u8,
    pub rail: bool,
    pub road: bool,
    pub river_edges: BTreeSet<HexDir>,
    pub strait_edges: BTreeSet<HexDir>,
}

/// Canonical sparse map representation inside [`crate::ScenarioBundle`] (`REV-051`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapBundle {
    pub width: u16,
    pub height: u16,
    pub default_terrain: TerrainType,
    pub default_weather_zone: WeatherZoneId,
    #[serde(default)]
    pub default_sea_zone_id: Option<SeaZoneId>,
    pub sea_zones: BTreeMap<SeaZoneId, SeaZoneDef>,
    pub hex_overrides: BTreeMap<HexId, CanonicalHexOverride>,
}

impl MapBundle {
    /// Returns total map hex count widened to `u32` (`REV-003`).
    pub const fn hex_count(&self) -> u32 {
        (self.width as u32) * (self.height as u32)
    }

    /// Resolves the complete [`HexDef`] at `coord`, returning `None` strictly when
    /// `coord.x >= self.width || coord.y >= self.height` (`REV-051`).
    ///
    /// `default_sea_zone_id` is inherited strictly when the resolved terrain is `Ocean | Coastal`.
    pub fn hex_at(&self, coord: HexCoord) -> Option<HexDef> {
        let hex_id = coord.checked_to_hex_id(self.width, self.height)?;
        if let Some(ov) = self.hex_overrides.get(&hex_id) {
            let terrain = ov.terrain.unwrap_or(self.default_terrain);
            let weather_zone_id = ov
                .weather_zone_id
                .clone()
                .unwrap_or_else(|| self.default_weather_zone.clone());
            let sea_zone_id = if terrain.is_sea() {
                ov.sea_zone_id
                    .clone()
                    .or_else(|| self.default_sea_zone_id.clone())
            } else {
                ov.sea_zone_id.clone()
            };
            Some(HexDef {
                terrain,
                weather_zone_id,
                sea_zone_id,
                initial_owner: ov.initial_owner.clone(),
                city_name: ov.city_name.clone(),
                victory_points: ov.victory_points,
                civilian_factories: ov.civilian_factories,
                military_factories: ov.military_factories,
                port_level: ov.port_level,
                airfield_level: ov.airfield_level,
                depot_level: ov.depot_level,
                fort_level: ov.fort_level,
                rail: ov.rail,
                road: ov.road,
                river_edges: ov.river_edges.clone(),
                strait_edges: ov.strait_edges.clone(),
            })
        } else {
            let terrain = self.default_terrain;
            let sea_zone_id = if terrain.is_sea() {
                self.default_sea_zone_id.clone()
            } else {
                None
            };
            Some(HexDef {
                terrain,
                weather_zone_id: self.default_weather_zone.clone(),
                sea_zone_id,
                initial_owner: None,
                city_name: None,
                victory_points: 0,
                civilian_factories: 0,
                military_factories: 0,
                port_level: 0,
                airfield_level: 0,
                depot_level: 0,
                fort_level: 0,
                rail: false,
                road: false,
                river_edges: BTreeSet::new(),
                strait_edges: BTreeSet::new(),
            })
        }
    }
}

/// Seasonal weather buckets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    /// All four required seasons for every `WeatherZoneDef`.
    pub const ALL: [Self; 4] = [Self::Spring, Self::Summer, Self::Autumn, Self::Winter];
}

/// Discrete seasonal weather states.
///
/// Transition array `[u16; 4]` order is `[0: Clear, 1: MudRain, 2: SnowBlizzard, 3: RoughSeasStorm]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherState {
    Clear,
    MudRain,
    SnowBlizzard,
    RoughSeasStorm,
}

/// Weather zone transition table (`[u16; 4]` basis-point weights summing to `10_000` per season).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherZoneDef {
    pub name: String,
    pub initial_weather: WeatherState,
    pub transitions: BTreeMap<Season, [u16; 4]>,
}

/// Complete seasonal weather specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherSpec {
    pub zones: BTreeMap<WeatherZoneId, WeatherZoneDef>,
}

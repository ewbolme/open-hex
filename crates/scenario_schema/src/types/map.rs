//! Map geometry (`odd-q`), sparse `MapBundle`, `HexDef`, and seasonal `WeatherSpec` types.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{HexCoord, HexId, NationId, SeaZoneId, WeatherZoneId};

/// Flat-top `odd-q` hex edge directions (`y = 0` North, odd `x` shifted south by `+0.5` row).
///
/// Serializes using `#[serde(rename_all = "lowercase")]` as `"n"`, `"ne"`, `"se"`, `"s"`,
/// `"sw"`, and `"nw"` (`CODE-011`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HexDir {
    /// North edge (`"n"`).
    N,
    /// Northeast edge (`"ne"`).
    NE,
    /// Southeast edge (`"se"`).
    SE,
    /// South edge (`"s"`).
    S,
    /// Southwest edge (`"sw"`).
    SW,
    /// Northwest edge (`"nw"`).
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

    /// Returns the signed `(delta_x, delta_y)` offset for `odd-q` flat-top geometry from `column_x`.
    pub const fn neighbor_offset(self, column_x: u16) -> (i32, i32) {
        if column_x.is_multiple_of(2) {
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
    ///
    /// Returns `None` when `coord` is out of bounds or the adjacent cell lies outside
    /// `[0, width) x [0, height)`.
    pub fn neighbor(self, coord: HexCoord, width: u16, height: u16) -> Option<HexCoord> {
        if coord.x >= width || coord.y >= height {
            return None;
        }
        let (delta_x, delta_y) = self.neighbor_offset(coord.x);
        let neighbor_x = i32::from(coord.x).checked_add(delta_x)?;
        let neighbor_y = i32::from(coord.y).checked_add(delta_y)?;
        let neighbor_x = u16::try_from(neighbor_x).ok()?;
        let neighbor_y = u16::try_from(neighbor_y).ok()?;
        if neighbor_x < width && neighbor_y < height {
            Some(HexCoord {
                x: neighbor_x,
                y: neighbor_y,
            })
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
    HexDir::ALL.into_iter().filter_map(move |direction| {
        direction
            .neighbor(coord, width, height)
            .map(|neighbor_coord| (direction, neighbor_coord))
    })
}

/// Closed v1 hex terrain vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TerrainType {
    /// Deep water hex (requires `sea_zone_id`, forbids land infrastructure/ownership).
    Ocean,
    /// Coastal water hex (treated uniformly with `Ocean` as a sea hex in v1).
    Coastal,
    /// Open flat land terrain.
    Plains,
    /// Wooded land terrain.
    Forest,
    /// Elevated hilly land terrain.
    Hills,
    /// Mountainous land terrain.
    Mountain,
    /// Arid desert land terrain.
    Desert,
    /// Wetland / swamp land terrain.
    Marsh,
    /// Dense built-up urban land terrain.
    Urban,
    /// Sub-arctic / frozen tundra land terrain.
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
    /// Human-readable sea zone name (non-empty, control/Bidi-checked).
    pub name: String,
    /// Adjacent sea zones (validated to be symmetric, non-self-referential, and closed).
    #[serde(default)]
    pub adjacent_sea_zones: BTreeSet<SeaZoneId>,
}

/// Raw authored map specification prior to sparse canonical normalization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawMapSpec {
    /// Map width in hex columns (`>= 1`, `width * height <= MAX_HEX_COUNT`).
    pub width: u16,
    /// Map height in hex rows (`>= 1`, `width * height <= MAX_HEX_COUNT`).
    pub height: u16,
    /// Fallback terrain for hexes without an explicit terrain override.
    pub default_terrain: TerrainType,
    /// Fallback weather zone for hexes without an explicit weather zone override.
    pub default_weather_zone: WeatherZoneId,
    /// Fallback sea zone (required `Some` when `default_terrain.is_sea()`, `None` otherwise).
    #[serde(default)]
    pub default_sea_zone_id: Option<SeaZoneId>,
    /// Named sea zones and their adjacency graph.
    #[serde(default)]
    pub sea_zones: BTreeMap<SeaZoneId, SeaZoneDef>,
    /// Authored per-hex overrides (unique coordinates, normalized into `MapBundle::hex_overrides`).
    #[serde(default)]
    pub hex_overrides: Vec<HexOverride>,
}

/// Authored per-hex override in `RawMapSpec::hex_overrides` (`REV-051`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HexOverride {
    /// Coordinate of the hex being overridden (`x < width && y < height`).
    pub coord: HexCoord,
    /// Optional terrain override (defaults to `RawMapSpec::default_terrain`).
    #[serde(default)]
    pub terrain: Option<TerrainType>,
    /// Optional weather zone override (defaults to `RawMapSpec::default_weather_zone`).
    #[serde(default)]
    pub weather_zone_id: Option<WeatherZoneId>,
    /// Optional sea zone override (inherited from `default_sea_zone_id` only for sea hexes).
    #[serde(default)]
    pub sea_zone_id: Option<SeaZoneId>,
    /// Initial owning nation (land hexes only).
    #[serde(default)]
    pub initial_owner: Option<NationId>,
    /// Optional city display name (land hexes only; non-empty when `Some`).
    #[serde(default)]
    pub city_name: Option<String>,
    /// Victory points awarded for controlling this hex (land hexes only).
    #[serde(default)]
    pub victory_points: u16,
    /// Starting civilian factory count (land hexes with `initial_owner` only).
    #[serde(default)]
    pub civilian_factories: u16,
    /// Starting military factory count (land hexes with `initial_owner` only).
    #[serde(default)]
    pub military_factories: u16,
    /// Naval port level (`> 0` requires a land hex adjacent to at least one sea hex).
    #[serde(default)]
    pub port_level: u8,
    /// Airfield capacity level (land hexes only).
    #[serde(default)]
    pub airfield_level: u8,
    /// Supply depot level (land hexes only).
    #[serde(default)]
    pub depot_level: u8,
    /// Static fortification level (land hexes only).
    #[serde(default)]
    pub fort_level: u8,
    /// Whether this land hex contains a railway line.
    #[serde(default)]
    pub rail: bool,
    /// Whether this land hex contains a road network.
    #[serde(default)]
    pub road: bool,
    /// River edges along `odd-q` hex borders (land hexes only; symmetric across neighbors).
    #[serde(default)]
    pub river_edges: BTreeSet<HexDir>,
    /// Strait edges along `odd-q` hex borders (land hexes only; symmetric, disjoint from `river_edges`).
    #[serde(default)]
    pub strait_edges: BTreeSet<HexDir>,
}

/// Canonical per-hex override stored in `MapBundle::hex_overrides` without redundant `coord` (`REV-051`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonicalHexOverride {
    /// Non-default terrain override, or `None` when matching `MapBundle::default_terrain`.
    #[serde(default)]
    pub terrain: Option<TerrainType>,
    /// Non-default weather zone override, or `None` when matching `MapBundle::default_weather_zone`.
    #[serde(default)]
    pub weather_zone_id: Option<WeatherZoneId>,
    /// Non-default sea zone override (sea hexes only; `None` when matching `default_sea_zone_id`).
    #[serde(default)]
    pub sea_zone_id: Option<SeaZoneId>,
    /// Initial owning nation (land hexes only).
    #[serde(default)]
    pub initial_owner: Option<NationId>,
    /// Optional city display name (land hexes only).
    #[serde(default)]
    pub city_name: Option<String>,
    /// Victory point value (land hexes only).
    #[serde(default)]
    pub victory_points: u16,
    /// Starting civilian factory count (owned land hexes only).
    #[serde(default)]
    pub civilian_factories: u16,
    /// Starting military factory count (owned land hexes only).
    #[serde(default)]
    pub military_factories: u16,
    /// Naval port level (coastal land hexes only).
    #[serde(default)]
    pub port_level: u8,
    /// Airfield level (land hexes only).
    #[serde(default)]
    pub airfield_level: u8,
    /// Supply depot level (land hexes only).
    #[serde(default)]
    pub depot_level: u8,
    /// Static fortification level (land hexes only).
    #[serde(default)]
    pub fort_level: u8,
    /// Whether this land hex contains a railway line.
    #[serde(default)]
    pub rail: bool,
    /// Whether this land hex contains a road network.
    #[serde(default)]
    pub road: bool,
    /// Symmetric river borders on land hexes.
    #[serde(default)]
    pub river_edges: BTreeSet<HexDir>,
    /// Symmetric strait borders on land hexes (disjoint from `river_edges`).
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
    /// Resolved terrain for this hex.
    pub terrain: TerrainType,
    /// Resolved weather zone identifier for this hex.
    pub weather_zone_id: WeatherZoneId,
    /// Resolved sea zone identifier (`Some` for sea hexes, `None` for land hexes).
    #[serde(default)]
    pub sea_zone_id: Option<SeaZoneId>,
    /// Initial owning nation (`None` for sea or unowned land hexes).
    #[serde(default)]
    pub initial_owner: Option<NationId>,
    /// Optional city display name (land hexes only).
    #[serde(default)]
    pub city_name: Option<String>,
    /// Victory point value.
    pub victory_points: u16,
    /// Starting civilian factory count.
    pub civilian_factories: u16,
    /// Starting military factory count.
    pub military_factories: u16,
    /// Naval port level (`0` if no port).
    pub port_level: u8,
    /// Airfield level (`0` if no airfield).
    pub airfield_level: u8,
    /// Supply depot level (`0` if no depot).
    pub depot_level: u8,
    /// Static fortification level (`0` if unfortified).
    pub fort_level: u8,
    /// Whether this hex contains a railway line.
    pub rail: bool,
    /// Whether this hex contains a road network.
    pub road: bool,
    /// River edges along `odd-q` hex borders.
    pub river_edges: BTreeSet<HexDir>,
    /// Strait edges along `odd-q` hex borders.
    pub strait_edges: BTreeSet<HexDir>,
}

/// Canonical sparse map representation inside [`crate::ScenarioBundle`] (`REV-051`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapBundle {
    /// Map width in hex columns (`>= 1`).
    pub width: u16,
    /// Map height in hex rows (`>= 1`).
    pub height: u16,
    /// Fallback terrain for hexes absent from `hex_overrides`.
    pub default_terrain: TerrainType,
    /// Fallback weather zone for hexes absent from `hex_overrides`.
    pub default_weather_zone: WeatherZoneId,
    /// Fallback sea zone inherited strictly by sea hexes (`Ocean | Coastal`).
    #[serde(default)]
    pub default_sea_zone_id: Option<SeaZoneId>,
    /// Validated symmetric sea-zone adjacency graph.
    pub sea_zones: BTreeMap<SeaZoneId, SeaZoneDef>,
    /// Sparse map from row-major [`HexId`] to non-default [`CanonicalHexOverride`] entries.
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
        if let Some(hex_override) = self.hex_overrides.get(&hex_id) {
            let terrain = hex_override.terrain.unwrap_or(self.default_terrain);
            let weather_zone_id = hex_override
                .weather_zone_id
                .clone()
                .unwrap_or_else(|| self.default_weather_zone.clone());
            // Inherit `default_sea_zone_id` only for sea hexes so land overrides
            // on an ocean-default map keep `sea_zone_id == None` (`REV-051`).
            let sea_zone_id = if terrain.is_sea() {
                hex_override
                    .sea_zone_id
                    .clone()
                    .or_else(|| self.default_sea_zone_id.clone())
            } else {
                hex_override.sea_zone_id.clone()
            };
            Some(HexDef {
                terrain,
                weather_zone_id,
                sea_zone_id,
                initial_owner: hex_override.initial_owner.clone(),
                city_name: hex_override.city_name.clone(),
                victory_points: hex_override.victory_points,
                civilian_factories: hex_override.civilian_factories,
                military_factories: hex_override.military_factories,
                port_level: hex_override.port_level,
                airfield_level: hex_override.airfield_level,
                depot_level: hex_override.depot_level,
                fort_level: hex_override.fort_level,
                rail: hex_override.rail,
                road: hex_override.road,
                river_edges: hex_override.river_edges.clone(),
                strait_edges: hex_override.strait_edges.clone(),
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
    /// Spring weather bucket.
    Spring,
    /// Summer weather bucket.
    Summer,
    /// Autumn weather bucket.
    Autumn,
    /// Winter weather bucket.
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
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum WeatherState {
    /// Clear skies and dry ground (transition index `0`).
    Clear,
    /// Heavy rain and muddy ground (transition index `1`).
    MudRain,
    /// Snow and blizzard conditions (transition index `2`).
    SnowBlizzard,
    /// Rough seas and maritime storms (transition index `3`).
    RoughSeasStorm,
}

/// Weather zone transition table (`[u16; 4]` basis-point weights summing to `10_000` per season).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherZoneDef {
    /// Human-readable weather zone display name.
    pub name: String,
    /// Weather state active on turn 0.
    pub initial_weather: WeatherState,
    /// Per-season `[Clear, MudRain, SnowBlizzard, RoughSeasStorm]` weights summing to `10_000` bps.
    pub transitions: BTreeMap<Season, [u16; 4]>,
}

/// Complete seasonal weather specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherSpec {
    /// Named seasonal weather zones referenced by the scenario map.
    pub zones: BTreeMap<WeatherZoneId, WeatherZoneDef>,
}

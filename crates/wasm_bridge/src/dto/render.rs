//! Request and reply of the revision-cached render data (design §2.4).

use std::collections::BTreeMap;

use fog_of_war::{RenderCommandLinkView, RenderConvoyRouteView, RenderSliceChunk};
use scenario_schema::{
    ConvoyRouteId, MajorPowerId, PlayableSide, SideId, WeatherState, WeatherZoneId,
};
use serde::{Deserialize, Serialize};
use sim_core::HexRect;

/// Which slot a read is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ViewSourceDto {
    /// The live match.
    Live,
    /// The open replay.
    Replay,
}

/// Whose eyes a read uses.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ViewerDto {
    /// One side, with its fog of war.
    Side {
        /// The side.
        side_id: SideId,
    },
    /// The observer, who sees everything.
    Observer {},
}

/// A chunk the caller holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct HeldChunkDto {
    /// Identifier of the chunk.
    pub chunk_id: u32,
    /// The revision the caller holds.
    pub chunk_revision: u32,
}

/// `RenderDataRequestDto` of design §2.4.2.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct RenderDataRequestDto {
    /// Which slot to read.
    pub source: ViewSourceDto,
    /// Whose eyes to use.
    pub viewer: ViewerDto,
    /// The hexes asked for, cut to the map; absent for the whole map.
    #[serde(default)]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub viewport: Option<HexRect>,
    /// The view epoch of the held chunks.
    #[serde(default)]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub held_epoch: Option<u32>,
    /// The chunks the caller holds for this source and viewer, at most one entry per chunk.
    pub held_chunks: Vec<HeldChunkDto>,
}

/// `RenderDataDto` of design §2.4.2. It borrows from the `RenderSlice` it was made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct RenderDataDto<'slice> {
    /// The view epoch of the source.
    pub view_epoch: u32,
    /// Every chunk of the viewport, ascending.
    pub chunk_ids: Vec<u32>,
    /// The chunks of the viewport that the caller lacks, ascending by identifier.
    pub chunks: Vec<&'slice RenderSliceChunk>,
    /// The side whose view this is; `null` for the observer.
    pub viewing_side: Option<&'slice SideId>,
    /// Whether this is the observer's view.
    pub is_observer: bool,
    /// The round being played.
    pub turn: u32,
    /// The playable side whose power is active.
    pub active_side: PlayableSide,
    /// The power whose turn it is.
    pub active_power: &'slice MajorPowerId,
    /// The side that won, when the match has ended.
    pub victor: Option<PlayableSide>,
    /// Counter of the viewer's state, as in `RenderSlice`.
    pub state_revision: u32,
    /// The viewport after cutting it to the map.
    pub viewport: HexRect,
    /// Weather of every zone.
    pub weather_zones: &'slice BTreeMap<WeatherZoneId, WeatherState>,
    /// Convoy routes the viewer knows.
    pub convoy_routes: &'slice BTreeMap<ConvoyRouteId, RenderConvoyRouteView>,
    /// Command links in the viewport.
    pub command_links: &'slice [RenderCommandLinkView],
}

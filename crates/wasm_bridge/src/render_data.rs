//! Revision-cached render data and the views of the match and the replay (design §2.2.6, §2.4).

use std::collections::BTreeSet;

use fog_of_war::{FowError, RenderSlice};
use sim_core::HexRect;

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::render::{
    HeldChunkDto, RenderDataDto, RenderDataRequestDto, ViewSourceDto, ViewerDto,
};
use crate::request_json::{parse_request, parse_side_id, to_json};

impl BridgeCore {
    /// Answers a `RenderDataRequestDto` with the `RenderDataDto`: every chunk of the viewport is
    /// named, and only those the caller does not hold at the current revision are sent.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request or a chunk held twice; `MATCH_NOT_OPEN`,
    /// `REPLAY_NOT_OPEN`; `SIDE_NOT_LOCAL` for a side of the live match that is not local while
    /// the match is not sealed; `FOW_ERROR` when the view is refused.
    pub fn get_render_data(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let request: RenderDataRequestDto = parse_request(request_json)?;
        let held_chunk_ids: BTreeSet<u32> = request
            .held_chunks
            .iter()
            .map(|held| held.chunk_id)
            .collect();
        if held_chunk_ids.len() != request.held_chunks.len() {
            return Err(BridgeError::invalid_request(
                "held_chunks names a chunk twice",
            ));
        }
        let (render_slice, view_epoch) = self.read_render_slice(&request)?;
        let held_chunks: &[HeldChunkDto] = if request.held_epoch == Some(view_epoch) {
            &request.held_chunks
        } else {
            // Revisions start again with every epoch, so chunks of another epoch say nothing.
            &[]
        };
        to_json(&render_data(&render_slice, view_epoch, held_chunks))
    }

    /// Reads the render slice that a request asks for, with the view epoch of its source.
    fn read_render_slice(
        &self,
        request: &RenderDataRequestDto,
    ) -> Result<(RenderSlice, u32), BridgeError> {
        let refused = |error: FowError| BridgeError::fow(&error);
        match request.source {
            ViewSourceDto::Live => {
                let live_match = self.live_match()?;
                let viewport = self.viewport_on_the_map(request.viewport)?;
                let session = &live_match.session;
                let render_slice = match &request.viewer {
                    ViewerDto::Side { side_id } => {
                        if !live_match.is_sealed() && !live_match.is_local(side_id) {
                            return Err(BridgeError::new(BridgeErrorCode::SideNotLocal));
                        }
                        session.render_slice(side_id, viewport)
                    }
                    ViewerDto::Observer {} => session.observer_render_slice(viewport),
                };
                Ok((render_slice.map_err(refused)?, live_match.view_epoch()))
            }
            ViewSourceDto::Replay => {
                let replay = self.open_replay()?;
                let viewport = self.viewport_on_the_map(request.viewport)?;
                let render_slice = match &request.viewer {
                    ViewerDto::Side { side_id } => replay.session.render_slice(side_id, viewport),
                    ViewerDto::Observer {} => replay.session.observer_render_slice(viewport),
                };
                Ok((render_slice.map_err(refused)?, replay.view_epoch))
            }
        }
    }

    /// Cuts a requested viewport to the map; without a request it is the whole map.
    fn viewport_on_the_map(&self, requested: Option<HexRect>) -> Result<HexRect, BridgeError> {
        let static_scenario = self.scenario()?.static_scenario();
        let last_column = static_scenario.map_width().saturating_sub(1);
        let last_row = static_scenario.map_height().saturating_sub(1);
        let whole_map = HexRect {
            min_x: 0,
            min_y: 0,
            max_x: last_column,
            max_y: last_row,
        };
        Ok(requested.map_or(whole_map, |viewport| HexRect {
            max_x: viewport.max_x.min(last_column),
            max_y: viewport.max_y.min(last_row),
            ..viewport
        }))
    }

    /// Returns the `ObserverView` of the slot `live` or `replay`: the whole map without fog.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for another source; `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`; `FOW_ERROR`
    /// with `OBSERVER_NOT_ALLOWED` for a live match that has not ended or is not sealed.
    pub fn get_observer_view(&mut self, source: &str) -> Result<String, BridgeError> {
        let observer_view = match source {
            "live" => self.live_match()?.session.observer_view(),
            "replay" => self.open_replay()?.session.observer_view(),
            _ => {
                return Err(BridgeError::invalid_request(
                    "the source must be live or replay",
                ));
            }
        };
        to_json(&observer_view.map_err(|error| BridgeError::fow(&error))?)
    }

    /// Returns one side's `FowView` at the replay's position.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed side identifier; `REPLAY_NOT_OPEN`; `FOW_ERROR` when
    /// the view is refused.
    pub fn get_replay_fow_view(&mut self, side_id: &str) -> Result<String, BridgeError> {
        let side_id = parse_side_id(side_id)?;
        let fow_view = self.open_replay()?.session.fow_view(&side_id);
        to_json(&fow_view.map_err(|error| BridgeError::fow(&error))?)
    }
}

/// Builds the reply from a render slice, leaving out the chunks the caller holds.
fn render_data<'slice>(
    render_slice: &'slice RenderSlice,
    view_epoch: u32,
    held_chunks: &[HeldChunkDto],
) -> RenderDataDto<'slice> {
    let all_chunks = render_slice.chunks();
    let is_held = |chunk_id: u32, chunk_revision: u32| {
        held_chunks
            .iter()
            .any(|held| held.chunk_id == chunk_id && held.chunk_revision == chunk_revision)
    };
    RenderDataDto {
        view_epoch,
        chunk_ids: all_chunks.iter().map(|chunk| chunk.chunk_id).collect(),
        chunks: all_chunks
            .iter()
            .filter(|chunk| !is_held(chunk.chunk_id, chunk.chunk_revision))
            .collect(),
        viewing_side: render_slice.viewing_side(),
        is_observer: render_slice.is_observer(),
        turn: render_slice.turn(),
        active_side: render_slice.active_side(),
        active_power: render_slice.active_power(),
        victor: render_slice.victor(),
        state_revision: render_slice.state_revision(),
        viewport: render_slice.viewport(),
        weather_zones: render_slice.weather_zones(),
        convoy_routes: render_slice.convoy_routes(),
        command_links: render_slice.command_links(),
    }
}

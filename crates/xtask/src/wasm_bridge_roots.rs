//! The root wire DTOs of `wasm_bridge`: the requests and results of the package's typed methods
//! (`wasm_bridge` design §2.7.1).

use std::collections::BTreeMap;

use wasm_bridge::dto::error::BridgeErrorDto;
use wasm_bridge::dto::live_match::{
    ImportTurnBundleReportDto, LoadMatchReportDto, LoadMatchRequestDto, MatchStatusDto,
    MemoryStatisticsDto, SaveSummaryDto, StartMatchRequestDto,
};
use wasm_bridge::dto::render::{RenderDataDto, RenderDataRequestDto};
use wasm_bridge::dto::replay::{ReplayMoveDto, ReplayStatusDto};
use wasm_bridge::dto::scenario::ScenarioSummaryDto;
use wasm_bridge::dto::scenario_reference::ScenarioReferenceDto;
use wasm_bridge::dto::staff::{
    StaffDispatchDto, StaffDispatchRequestDto, StaffRecordsDto, StaffRecordsRequestDto,
};
use wasm_bridge::dto::standard_ai::{
    StandardAiTurnDto, StandardAiTurnRequestDto, StrategicFallbackDto, StrategicFallbackRequestDto,
    TheaterFallbackDto, TheaterFallbackRequestDto,
};

use super::{TsDtoCollector, XtaskError, register_root_wire_dto};

/// Registers each listed type as a root wire DTO under its own name.
macro_rules! register_roots_by_name {
    ($canonical_hash_inputs:expr, $collector:expr, [$($root:ident),+ $(,)?]) => {
        $(
            register_root_wire_dto::<$root>(stringify!($root), $canonical_hash_inputs, $collector)?;
        )+
    };
}

/// Registers the twenty-four root wire DTOs of `wasm_bridge`.
///
/// # Errors
///
/// Returns [`XtaskError::SchemaSerialize`] when a JSON Schema cannot be serialized.
pub(super) fn register_wasm_bridge_roots(
    canonical_hash_inputs: &mut BTreeMap<String, Vec<u8>>,
    collector: &mut TsDtoCollector<'_>,
) -> Result<(), XtaskError> {
    register_roots_by_name!(
        canonical_hash_inputs,
        collector,
        [
            BridgeErrorDto,
            ImportTurnBundleReportDto,
            LoadMatchReportDto,
            LoadMatchRequestDto,
            MatchStatusDto,
            MemoryStatisticsDto,
            RenderDataRequestDto,
            ReplayMoveDto,
            ReplayStatusDto,
            SaveSummaryDto,
            ScenarioReferenceDto,
            ScenarioSummaryDto,
            StaffDispatchDto,
            StaffDispatchRequestDto,
            StaffRecordsDto,
            StaffRecordsRequestDto,
            StandardAiTurnDto,
            StandardAiTurnRequestDto,
            StartMatchRequestDto,
            StrategicFallbackDto,
            StrategicFallbackRequestDto,
            TheaterFallbackDto,
            TheaterFallbackRequestDto,
        ]
    );
    // The reply borrows from the render slice it is written from; its wire form has no lifetime.
    register_root_wire_dto::<RenderDataDto<'static>>(
        "RenderDataDto",
        canonical_hash_inputs,
        collector,
    )
}

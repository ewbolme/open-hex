//! Generic [`EngineTransportHost`], [`EngineFactory`] implementations, and feature-gated
//! JSON-lines [`run_stdio_host`] loop (`design.md` §2.2.3, §2.3.4).

#[cfg(feature = "stdio-host")]
mod program_arguments;
#[cfg(feature = "stdio-host")]
mod stdio;

#[cfg(feature = "stdio-host")]
pub use program_arguments::{HostProgramMode, host_program_mode, write_abi_version};
#[cfg(feature = "stdio-host")]
pub use stdio::{JsonLineAnswer, run_json_lines_loop, run_stdio_host};

use fog_of_war::{
    ApplyActionError, FowError, FowErrorCode, SimulationEngine, TurnExecutionStage, ValidationError,
};
use ground_and_supply::GroundSliceEngine;
use sim_core::{CommandNodeId, DigestHex, MajorPowerId, ScenarioBundle, SideId, TurnAction};

use crate::PROTOCOL_ABI_VERSION;
use crate::base64::decode_openhex_base64;
use crate::dto::{
    ApplyActionWireResult, EndTurnWireResult, EngineStateSummary, EngineTransportError,
    EngineTransportErrorCode, EngineTransportRequest, EngineTransportResponse, MatchSeedHex,
    ScenarioLoadSource, Stage2aDeltaSummary, TacticalExecuteRequest,
};
use crate::error::{TacticalError, TacticalErrorCode};
use crate::executor::{DeterministicTacticalExecutor, TacticalExecutor};
use crate::stage2::compute_stage2a_delta_summary;

/// Factory constructing a [`SimulationEngine`] from a validated [`ScenarioBundle`] and 64-bit seed.
pub trait EngineFactory<E: SimulationEngine> {
    /// Instantiates a fresh simulation engine for `bundle` and `match_seed`.
    ///
    /// # Errors
    ///
    /// Returns [`TacticalError`] when engine construction fails or is unsupported.
    fn create_engine(
        &mut self,
        bundle: ScenarioBundle,
        match_seed: u64,
    ) -> Result<E, TacticalError>;

    /// Returns `true` iff this factory supports `EngineTransportRequest::InitMatch`.
    fn supports_init_match(&self) -> bool {
        true
    }
}

/// Default [`EngineFactory`] constructing Cut 4 [`GroundSliceEngine`] sessions.
#[derive(Debug, Clone, Copy, Default)]
pub struct GroundSliceEngineFactory;

impl EngineFactory<GroundSliceEngine> for GroundSliceEngineFactory {
    fn create_engine(
        &mut self,
        bundle: ScenarioBundle,
        match_seed: u64,
    ) -> Result<GroundSliceEngine, TacticalError> {
        GroundSliceEngine::from_scenario(bundle, match_seed).map_err(|_| {
            TacticalError::new(
                TacticalErrorCode::InvalidScope,
                "failed to initialize ground slice engine from scenario bundle",
            )
        })
    }
}

/// Marker [`EngineFactory`] used by [`EngineTransportHost::from_engine`] that rejects `InitMatch`
/// with `EngineTransportErrorCode::UnsupportedOperation`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoEngineFactory;

impl<E: SimulationEngine> EngineFactory<E> for NoEngineFactory {
    fn create_engine(
        &mut self,
        _bundle: ScenarioBundle,
        _match_seed: u64,
    ) -> Result<E, TacticalError> {
        Err(TacticalError::new(
            TacticalErrorCode::InvalidScope,
            "NoEngineFactory does not support InitMatch",
        ))
    }

    fn supports_init_match(&self) -> bool {
        false
    }
}

/// Constructs a static non-reflecting [`EngineTransportError`] with no validation or FoW sub-code.
fn error_payload(code: EngineTransportErrorCode, message: &'static str) -> EngineTransportError {
    EngineTransportError {
        code,
        validation_error: None,
        fow_error_code: None,
        message: message.to_owned(),
    }
}

/// Constructs a static non-reflecting error response with no attached validation or FoW sub-code.
pub(super) fn error_response(
    code: EngineTransportErrorCode,
    message: &'static str,
) -> EngineTransportResponse {
    EngineTransportResponse::Error {
        error: error_payload(code, message),
    }
}

/// Constructs the standard `MatchNotInitialized` error response for pre-init requests.
fn match_not_initialized_response() -> EngineTransportResponse {
    error_response(
        EngineTransportErrorCode::MatchNotInitialized,
        "match session has not been initialized",
    )
}

/// Maps a [`FowError`] into an `EngineTransportErrorCode::EngineError` payload without reflection.
fn fow_error_payload(error: FowError) -> EngineTransportError {
    EngineTransportError {
        code: EngineTransportErrorCode::EngineError,
        validation_error: None,
        fow_error_code: Some(error.code),
        message: error.message.to_owned(),
    }
}

/// Maps a [`FowError`] into `EngineTransportErrorCode::EngineError` without untrusted reflection.
fn fow_error_response(error: FowError) -> EngineTransportResponse {
    EngineTransportResponse::Error {
        error: fow_error_payload(error),
    }
}

/// Maps a [`ValidationError`] into `EngineTransportErrorCode::ValidationFailed`.
fn validation_error_response(error: ValidationError) -> EngineTransportResponse {
    EngineTransportResponse::Error {
        error: EngineTransportError {
            code: EngineTransportErrorCode::ValidationFailed,
            validation_error: Some(error),
            fow_error_code: None,
            message: "turn action failed read-only validation".to_owned(),
        },
    }
}

/// Maps a [`TacticalError`] into its canonical non-reflecting [`EngineTransportError`] payload.
fn tactical_error_payload(error: TacticalError) -> EngineTransportError {
    let (code, fow_error_code) = match error.code {
        TacticalErrorCode::FramingLimitExceeded => {
            (EngineTransportErrorCode::FramingLimitExceeded, None)
        }
        TacticalErrorCode::InvalidBase64 => (EngineTransportErrorCode::ScenarioLoadFailed, None),
        TacticalErrorCode::Fow(fow_code) => {
            (EngineTransportErrorCode::TacticalError, Some(fow_code))
        }
        // A victory inside the turn is named, so that a client can tell it from a fault.
        TacticalErrorCode::MatchEnded => (
            EngineTransportErrorCode::TacticalError,
            Some(FowErrorCode::MatchEnded),
        ),
        TacticalErrorCode::InvalidScope
        | TacticalErrorCode::StageViolation
        | TacticalErrorCode::IntegerOverflow => (EngineTransportErrorCode::TacticalError, None),
    };
    EngineTransportError {
        code,
        validation_error: None,
        fow_error_code,
        message: error.message.to_owned(),
    }
}

/// Maps a [`TacticalError`] into its canonical non-reflecting [`EngineTransportResponse::Error`].
fn tactical_error_response(error: TacticalError) -> EngineTransportResponse {
    EngineTransportResponse::Error {
        error: tactical_error_payload(error),
    }
}

/// Projects an [`EngineStateSummary`] from an active [`SimulationEngine`].
fn build_state_summary<E: SimulationEngine>(engine: &E) -> EngineStateSummary {
    EngineStateSummary {
        turn: engine.turn(),
        active_side: engine.active_side(),
        active_side_id: engine.active_side_id().clone(),
        active_power: engine.active_power().clone(),
        victor: engine.victor(),
        stage: engine.stage(),
        scenario_bundle_hash: DigestHex(engine.static_scenario().bundle_hash().0),
        state_hash: DigestHex(engine.state_hash().0),
        role_topology: engine.role_topology().clone(),
    }
}

/// Compact non-reflecting scenario loading error mapped into [`EngineTransportResponse::Error`].
struct ScenarioLoadFailure {
    /// Wire error code to emit.
    code: EngineTransportErrorCode,
    /// Optional Fog-of-War sub-code.
    fow_error_code: Option<FowErrorCode>,
    /// Static non-reflecting diagnostic text.
    message: &'static str,
}

impl ScenarioLoadFailure {
    /// Converts this compact failure into a wire [`EngineTransportResponse::Error`].
    fn into_response(self) -> EngineTransportResponse {
        EngineTransportResponse::Error {
            error: EngineTransportError {
                code: self.code,
                validation_error: None,
                fow_error_code: self.fow_error_code,
                message: self.message.to_owned(),
            },
        }
    }
}

/// Loads a [`ScenarioBundle`] from `source` with target-gated native directory support.
fn load_scenario_bundle(source: ScenarioLoadSource) -> Result<ScenarioBundle, ScenarioLoadFailure> {
    match source {
        ScenarioLoadSource::DirectoryPath { path } => load_directory_bundle(&path),
        ScenarioLoadSource::OpenHexArchiveBase64 { openhex_base64 } => {
            let archive_bytes = decode_openhex_base64(&openhex_base64).map_err(|error| {
                let code = match error.code {
                    TacticalErrorCode::FramingLimitExceeded => {
                        EngineTransportErrorCode::FramingLimitExceeded
                    }
                    _ => EngineTransportErrorCode::ScenarioLoadFailed,
                };
                ScenarioLoadFailure {
                    code,
                    fow_error_code: None,
                    message: error.message,
                }
            })?;
            let loaded = scenario_schema::load_from_zip_bytes(&archive_bytes).map_err(|_| {
                ScenarioLoadFailure {
                    code: EngineTransportErrorCode::ScenarioLoadFailed,
                    fow_error_code: None,
                    message: "failed to load .openhex archive scenario bundle",
                }
            })?;
            Ok(loaded.bundle)
        }
    }
}

/// Native `DirectoryPath` loader rejecting empty or NUL-containing paths without reflecting input.
#[cfg(not(target_arch = "wasm32"))]
fn load_directory_bundle(path: &str) -> Result<ScenarioBundle, ScenarioLoadFailure> {
    if path.is_empty() || path.contains('\0') {
        return Err(ScenarioLoadFailure {
            code: EngineTransportErrorCode::InvalidRequest,
            fow_error_code: None,
            message: "scenario directory path must be non-empty and free of NUL bytes",
        });
    }
    let loaded = scenario_schema::load_from_dir(std::path::Path::new(path)).map_err(|_| {
        ScenarioLoadFailure {
            code: EngineTransportErrorCode::ScenarioLoadFailed,
            fow_error_code: None,
            message: "failed to load scenario bundle from directory",
        }
    })?;
    Ok(loaded.bundle)
}

/// `wasm32` `DirectoryPath` stub returning non-reflecting `UnsupportedOperation`.
#[cfg(target_arch = "wasm32")]
fn load_directory_bundle(_path: &str) -> Result<ScenarioBundle, ScenarioLoadFailure> {
    Err(ScenarioLoadFailure {
        code: EngineTransportErrorCode::UnsupportedOperation,
        fow_error_code: None,
        message: "DirectoryPath scenario loading is not supported on wasm32 targets",
    })
}

/// Stateful `EngineTransport` request dispatcher shared by `open-hex-stdio-host` and Cut 14
/// `wasm_bridge`.
#[derive(Debug)]
pub struct EngineTransportHost<
    E: SimulationEngine,
    F = GroundSliceEngineFactory,
    X: TacticalExecutor = DeterministicTacticalExecutor,
> {
    /// Active simulation engine session once initialized.
    engine: Option<E>,
    /// Scenario engine factory invoked on `InitMatch`.
    factory: F,
    /// Swappable Stage 3 tactical executor.
    executor: X,
    /// Match seed bound to the active engine session for `ExecuteTheaterPlan` parity.
    session_match_seed: Option<MatchSeedHex>,
    /// Count of committed Stage 2 actions since entering `Stage2Strategic`.
    stage2_committed_actions: u32,
}

impl<E: SimulationEngine, F: EngineFactory<E>>
    EngineTransportHost<E, F, DeterministicTacticalExecutor>
{
    /// Creates an uninitialized transport host using `factory` and [`DeterministicTacticalExecutor`].
    pub fn new(factory: F) -> Self {
        Self {
            engine: None,
            factory,
            executor: DeterministicTacticalExecutor,
            session_match_seed: None,
            stage2_committed_actions: 0,
        }
    }
}

impl
    EngineTransportHost<GroundSliceEngine, GroundSliceEngineFactory, DeterministicTacticalExecutor>
{
    /// Creates an uninitialized transport host backed by [`GroundSliceEngineFactory`].
    pub fn for_ground_slice() -> Self {
        Self::new(GroundSliceEngineFactory)
    }
}

impl<E: SimulationEngine> EngineTransportHost<E, NoEngineFactory, DeterministicTacticalExecutor> {
    /// Wraps an already-initialized `engine` and `match_seed` without supporting `InitMatch`.
    pub fn from_engine(engine: E, match_seed: MatchSeedHex) -> Self {
        Self::from_engine_with_stage2_actions(engine, match_seed, 0)
    }

    /// Wraps an already-initialized `engine` as [`Self::from_engine`] does, for a caller that
    /// makes a host anew for each request and so keeps the count itself.
    ///
    /// `stage2_committed_actions` is the number of actions applied since the engine entered
    /// `Stage2Strategic`, `0` outside that stage; `get_stage2_delta_summary` reports it.
    pub fn from_engine_with_stage2_actions(
        engine: E,
        match_seed: MatchSeedHex,
        stage2_committed_actions: u32,
    ) -> Self {
        Self {
            engine: Some(engine),
            factory: NoEngineFactory,
            executor: DeterministicTacticalExecutor,
            session_match_seed: Some(match_seed),
            stage2_committed_actions,
        }
    }
}

impl<E: SimulationEngine, F, X: TacticalExecutor> EngineTransportHost<E, F, X> {
    /// Replaces the host's [`TacticalExecutor`] implementation while preserving session state.
    pub fn with_executor<X2: TacticalExecutor>(
        self,
        executor: X2,
    ) -> EngineTransportHost<E, F, X2> {
        EngineTransportHost {
            engine: self.engine,
            factory: self.factory,
            executor,
            session_match_seed: self.session_match_seed,
            stage2_committed_actions: self.stage2_committed_actions,
        }
    }

    /// Borrows the currently active simulation engine read-only, if initialized.
    pub fn engine(&self) -> Option<&E> {
        self.engine.as_ref()
    }
}

impl<E: SimulationEngine, F: EngineFactory<E>, X: TacticalExecutor> EngineTransportHost<E, F, X> {
    /// Handles `InitMatch` atomically so prior engine state and `session_match_seed` remain
    /// untouched on any validation, decoding, loading, or factory error.
    fn handle_init_match(
        &mut self,
        abi_version: &str,
        source: ScenarioLoadSource,
        match_seed: MatchSeedHex,
    ) -> EngineTransportResponse {
        if !self.factory.supports_init_match() {
            return error_response(
                EngineTransportErrorCode::UnsupportedOperation,
                "InitMatch is not supported by this transport host factory",
            );
        }
        if abi_version != PROTOCOL_ABI_VERSION {
            return error_response(
                EngineTransportErrorCode::AbiMismatch,
                "client protocol ABI version does not match host PROTOCOL_ABI_VERSION",
            );
        }

        let bundle = match load_scenario_bundle(source) {
            Ok(loaded_bundle) => loaded_bundle,
            Err(failure) => return failure.into_response(),
        };
        let new_engine = match self.factory.create_engine(bundle, match_seed.to_u64()) {
            Ok(engine) => engine,
            Err(error) => return tactical_error_response(error),
        };

        let summary = build_state_summary(&new_engine);
        self.engine = Some(new_engine);
        self.session_match_seed = Some(match_seed);
        self.stage2_committed_actions = 0;
        EngineTransportResponse::StateSummary { summary }
    }

    /// Computes the live own-side Stage 2a delta summary from the initialized engine session.
    fn compute_current_stage2a_delta(&self) -> Result<Stage2aDeltaSummary, EngineTransportError> {
        let Some(engine) = self.engine.as_ref() else {
            return Err(error_payload(
                EngineTransportErrorCode::MatchNotInitialized,
                "match session has not been initialized",
            ));
        };
        let after = engine.stage2_validation_view().map_err(fow_error_payload)?;
        let before = engine.active_fow_view().map_err(fow_error_payload)?;
        compute_stage2a_delta_summary(
            before,
            after,
            engine.active_power(),
            self.stage2_committed_actions,
        )
        .map_err(tactical_error_payload)
    }

    /// Handles `GetStateSummary` for an initialized session.
    fn handle_get_state_summary(&self) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_ref() else {
            return match_not_initialized_response();
        };
        EngineTransportResponse::StateSummary {
            summary: build_state_summary(engine),
        }
    }

    /// Handles `GetFowView`, defaulting `side_id: None` to the active playable side.
    fn handle_get_fow_view(&self, side_id: Option<SideId>) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_ref() else {
            return match_not_initialized_response();
        };
        let resolved_side = side_id.unwrap_or_else(|| engine.active_side_id().clone());
        match engine.fow_view(&resolved_side) {
            Ok(view) => EngineTransportResponse::FowView { view },
            Err(error) => fow_error_response(error),
        }
    }

    /// Handles `GetTheaterFowSlice` for the requested side, major power, and theater command.
    fn handle_get_theater_fow_slice(
        &self,
        side_id: Option<SideId>,
        major_power_id: &MajorPowerId,
        theater_command_id: &CommandNodeId,
        ao_margin_hexes: Option<u8>,
    ) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_ref() else {
            return match_not_initialized_response();
        };
        let resolved_side = side_id.unwrap_or_else(|| engine.active_side_id().clone());
        match engine.theater_fow_slice(
            &resolved_side,
            major_power_id,
            theater_command_id,
            ao_margin_hexes,
        ) {
            Ok(slice) => EngineTransportResponse::TheaterFowSlice { slice },
            Err(error) => fow_error_response(error),
        }
    }

    /// Handles `GetTurnLogs` by fetching both filtered event and combat report logs.
    fn handle_get_turn_logs(&self, side_id: Option<SideId>) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_ref() else {
            return match_not_initialized_response();
        };
        let resolved_side = side_id.unwrap_or_else(|| engine.active_side_id().clone());
        let turn_event_log = match engine.turn_event_log(&resolved_side) {
            Ok(log) => log,
            Err(error) => return fow_error_response(error),
        };
        let combat_reports = match engine.combat_reports(&resolved_side) {
            Ok(reports) => reports,
            Err(error) => return fow_error_response(error),
        };
        EngineTransportResponse::TurnLogs {
            turn_event_log,
            combat_reports,
        }
    }

    /// Handles `BeginStage2`, resetting the Stage 2 committed action counter only on success.
    fn handle_begin_stage2(&mut self) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_mut() else {
            return match_not_initialized_response();
        };
        match engine.begin_stage2() {
            Ok(()) => {
                let summary = build_state_summary(engine);
                self.stage2_committed_actions = 0;
                EngineTransportResponse::Stage2Started { summary }
            }
            Err(error) => fow_error_response(error),
        }
    }

    /// Handles `GetStage2DeltaSummary` using [`Self::compute_current_stage2a_delta`].
    fn handle_get_stage2_delta_summary(&self) -> EngineTransportResponse {
        match self.compute_current_stage2a_delta() {
            Ok(delta) => EngineTransportResponse::Stage2Delta { delta },
            Err(error) => EngineTransportResponse::Error { error },
        }
    }

    /// Handles `FinishStage2`, computing the final Stage 2a delta before exiting Stage 2.
    fn handle_finish_stage2(&mut self) -> EngineTransportResponse {
        let delta = match self.compute_current_stage2a_delta() {
            Ok(summary) => summary,
            Err(error) => return EngineTransportResponse::Error { error },
        };
        let Some(engine) = self.engine.as_mut() else {
            return match_not_initialized_response();
        };
        match engine.finish_stage2() {
            Ok(view) => {
                self.stage2_committed_actions = 0;
                EngineTransportResponse::Stage2Finished { view, delta }
            }
            Err(error) => fow_error_response(error),
        }
    }

    /// Handles read-only `ValidateAction` without mutating simulation state.
    fn handle_validate_action(&self, action: &TurnAction) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_ref() else {
            return match_not_initialized_response();
        };
        match engine.validate_action(action) {
            Ok(()) => EngineTransportResponse::ValidationOk,
            Err(error) => validation_error_response(error),
        }
    }

    /// Handles `ApplyAction` and tracks `stage2_committed_actions` across Stage 2 transitions.
    fn handle_apply_action(&mut self, action: &TurnAction) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_mut() else {
            return match_not_initialized_response();
        };
        let was_stage2 = engine.stage() == TurnExecutionStage::Stage2Strategic;
        match engine.apply_action(action) {
            Ok(outcome) => {
                let next_stage = engine.stage();
                let state_hash = DigestHex(engine.state_hash().0);
                if was_stage2 {
                    if next_stage == TurnExecutionStage::Stage2Strategic {
                        self.stage2_committed_actions =
                            self.stage2_committed_actions.saturating_add(1);
                    } else {
                        self.stage2_committed_actions = 0;
                    }
                }
                EngineTransportResponse::ActionApplied {
                    result: ApplyActionWireResult {
                        events: outcome.events,
                        combat_reports: outcome.combat_reports,
                        visibility_expanded: outcome.visibility_expanded,
                        state_hash,
                    },
                }
            }
            Err(ApplyActionError::Validation(error)) => validation_error_response(error),
            Err(ApplyActionError::Engine(error)) => fow_error_response(error),
        }
    }

    /// Handles `ExecuteTheaterPlan`, verifying active-session `match_seed` parity first.
    fn handle_execute_theater_plan(
        &mut self,
        request: &TacticalExecuteRequest,
    ) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_mut() else {
            return match_not_initialized_response();
        };
        if self.session_match_seed.as_ref() != Some(&request.match_seed) {
            return error_response(
                EngineTransportErrorCode::InvalidRequest,
                "ExecuteTheaterPlan match_seed does not match active session match_seed",
            );
        }
        match self.executor.execute_theater_plan(engine, request) {
            Ok(result) => EngineTransportResponse::TheaterPlanExecuted { result },
            Err(error) => tactical_error_response(error),
        }
    }

    /// Handles `EndTurn`, clearing `stage2_committed_actions` and projecting wire results.
    fn handle_end_turn(&mut self) -> EngineTransportResponse {
        let Some(engine) = self.engine.as_mut() else {
            return match_not_initialized_response();
        };
        match engine.end_turn() {
            Ok(outcome) => {
                let state_hash = DigestHex(engine.state_hash().0);
                self.stage2_committed_actions = 0;
                EngineTransportResponse::TurnEnded {
                    result: EndTurnWireResult {
                        completed_turn: outcome.completed_turn,
                        completed_power: outcome.completed_power,
                        completed_side_id: outcome.completed_side_id,
                        transient_reveals_cleared: outcome.transient_reveals_cleared,
                        turn_event_log: outcome.turn_event_log,
                        combat_reports: outcome.combat_reports,
                        next_turn: outcome.next_turn,
                        next_active_side: outcome.next_active_side,
                        next_active_power: outcome.next_active_power,
                        state_hash,
                    },
                }
            }
            Err(error) => fow_error_response(error),
        }
    }

    /// Dispatches one [`EngineTransportRequest`] and returns a non-reflecting
    /// [`EngineTransportResponse`].
    pub fn handle_request(&mut self, request: EngineTransportRequest) -> EngineTransportResponse {
        match request {
            EngineTransportRequest::AbiVersion => EngineTransportResponse::AbiVersion {
                abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            },
            EngineTransportRequest::Shutdown => EngineTransportResponse::ShutdownAck,
            EngineTransportRequest::InitMatch {
                abi_version,
                source,
                match_seed,
            } => self.handle_init_match(&abi_version, source, match_seed),
            EngineTransportRequest::GetStateSummary => self.handle_get_state_summary(),
            EngineTransportRequest::GetFowView { side_id } => self.handle_get_fow_view(side_id),
            EngineTransportRequest::GetTheaterFowSlice {
                side_id,
                major_power_id,
                theater_command_id,
                ao_margin_hexes,
            } => self.handle_get_theater_fow_slice(
                side_id,
                &major_power_id,
                &theater_command_id,
                ao_margin_hexes,
            ),
            EngineTransportRequest::GetTurnLogs { side_id } => self.handle_get_turn_logs(side_id),
            EngineTransportRequest::BeginStage2 => self.handle_begin_stage2(),
            EngineTransportRequest::GetStage2DeltaSummary => self.handle_get_stage2_delta_summary(),
            EngineTransportRequest::FinishStage2 => self.handle_finish_stage2(),
            EngineTransportRequest::ValidateAction { action } => {
                self.handle_validate_action(&action)
            }
            EngineTransportRequest::ApplyAction { action } => self.handle_apply_action(&action),
            EngineTransportRequest::ExecuteTheaterPlan { request } => {
                self.handle_execute_theater_plan(&request)
            }
            EngineTransportRequest::EndTurn => self.handle_end_turn(),
        }
    }
}

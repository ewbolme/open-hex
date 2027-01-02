//! The envelope of `tactical_executor` over the recorded live match (design §2.3).

use fog_of_war::{FowErrorCode, TurnExecutionStage, ValidationError, ValidationErrorCode};
use match_protocol::MatchSession;
use tactical_executor::{
    EngineTransportError, EngineTransportErrorCode, EngineTransportHost, EngineTransportRequest,
    EngineTransportResponse, MAX_STDIO_LINE_BYTES, MatchSeedHex, PROTOCOL_ABI_VERSION,
    ScenarioLoadSource, TacticalErrorCode, decode_openhex_base64,
};

use crate::BridgeCore;
use crate::bridge_core::Recovery;
use crate::bridge_error::{MATCH_CLOSED_MESSAGE, TURN_DISCARDED_MESSAGE};
use crate::match_methods::default_match_id;
use crate::match_slot::LiveMatch;
use crate::scenario_slot::ScenarioSlot;
use crate::standard_ai_turn::end_turn_wire_result;

/// The answer when even an error cannot be written as JSON, which no value of the wire types does.
const UNWRITABLE_ANSWER: &str = r#"{"kind":"error","error":{"code":"ENGINE_ERROR","validation_error":null,"fow_error_code":null,"message":"the answer could not be written as JSON"}}"#;

/// Why the source of an `init_match` request gave no scenario.
#[derive(Debug, Clone, Copy)]
struct SourceRefusal {
    /// The envelope code of the answer.
    code: EngineTransportErrorCode,
    /// The fixed text of the answer.
    message: &'static str,
}

/// What `shutdown` does to the slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShutdownEffect {
    /// The live match and the replay are closed.
    ClosesSlots,
    /// Nothing is closed; a borrowed transport must not end its owner's match.
    ClosesNothing,
}

impl BridgeCore {
    /// Answers one envelope request. A failure is an answer of the kind `error`, never a panic.
    pub fn handle_request(&mut self, request_json: &str) -> String {
        self.answer_envelope(request_json, ShutdownEffect::ClosesSlots)
    }

    /// Answers one envelope request of a borrowed transport, for which `shutdown` closes nothing.
    pub fn handle_transport_request(&mut self, request_json: &str) -> String {
        self.answer_envelope(request_json, ShutdownEffect::ClosesNothing)
    }

    /// Answers one request line of the native program and tells whether it ended the session,
    /// which only an acknowledged `shutdown` does (design §2.3.5).
    #[cfg(feature = "match-host")]
    pub(crate) fn answer_host_line(&mut self, request_json: &str) -> (String, bool) {
        let response = self.envelope_response(request_json, ShutdownEffect::ClosesSlots);
        let ends_session = matches!(response, EngineTransportResponse::ShutdownAck);
        (write_envelope_response(&response), ends_session)
    }

    /// Reads one request text, answers it and writes the answer as JSON.
    fn answer_envelope(&mut self, request_json: &str, shutdown_effect: ShutdownEffect) -> String {
        write_envelope_response(&self.envelope_response(request_json, shutdown_effect))
    }

    /// Reads one request text and answers it.
    fn envelope_response(
        &mut self,
        request_json: &str,
        shutdown_effect: ShutdownEffect,
    ) -> EngineTransportResponse {
        if request_json.len() > MAX_STDIO_LINE_BYTES {
            return envelope_error(
                EngineTransportErrorCode::FramingLimitExceeded,
                None,
                "the request text is over 32 MiB",
            );
        }
        match serde_json::from_str::<EngineTransportRequest>(request_json) {
            Ok(request) => self.answer_request(request, shutdown_effect),
            Err(_) => envelope_error(
                EngineTransportErrorCode::InvalidRequest,
                None,
                "the text is not one of the envelope requests",
            ),
        }
    }

    /// Answers one parsed request: those about the whole bridge here, the others on the match.
    fn answer_request(
        &mut self,
        request: EngineTransportRequest,
        shutdown_effect: ShutdownEffect,
    ) -> EngineTransportResponse {
        match request {
            EngineTransportRequest::AbiVersion => EngineTransportResponse::AbiVersion {
                abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            },
            EngineTransportRequest::Shutdown => {
                if shutdown_effect == ShutdownEffect::ClosesSlots {
                    self.live_match = None;
                    self.replay = None;
                }
                EngineTransportResponse::ShutdownAck
            }
            EngineTransportRequest::InitMatch {
                abi_version,
                source,
                match_seed,
            } => self.init_match(&abi_version, source, &match_seed),
            match_request => self.answer_match_request(match_request),
        }
    }

    /// Loads a scenario and starts a match on it with every playable side local, as one step
    /// that either succeeds or changes nothing.
    fn init_match(
        &mut self,
        abi_version: &str,
        source: ScenarioLoadSource,
        match_seed: &MatchSeedHex,
    ) -> EngineTransportResponse {
        if abi_version != PROTOCOL_ABI_VERSION {
            return envelope_error(
                EngineTransportErrorCode::AbiMismatch,
                None,
                "the request was made for another protocol version; rebuild host and client together",
            );
        }
        let scenario = match self.load_scenario_source(source) {
            Ok(scenario) => scenario,
            Err(refusal) => return envelope_error(refusal.code, None, refusal.message),
        };
        let seed = match_seed.to_u64();
        let static_scenario = scenario.static_scenario().clone();
        let Ok(session) = MatchSession::new(static_scenario, default_match_id(seed), seed) else {
            return envelope_error(
                EngineTransportErrorCode::EngineError,
                None,
                "a match cannot be started on this scenario",
            );
        };
        let local_sides = scenario.playable_sides();
        self.replace_scenario(scenario);
        self.open_live_match(session, local_sides);
        self.answer_match_request(EngineTransportRequest::GetStateSummary)
    }

    /// Loads the scenario that an `init_match` request names.
    fn load_scenario_source(
        &self,
        source: ScenarioLoadSource,
    ) -> Result<ScenarioSlot, SourceRefusal> {
        const REFUSED_SCENARIO: SourceRefusal = SourceRefusal {
            code: EngineTransportErrorCode::ScenarioLoadFailed,
            message: "the scenario was refused",
        };
        match source {
            ScenarioLoadSource::DirectoryPath { path } => {
                if !self.accepts_directory_sources {
                    return Err(SourceRefusal {
                        code: EngineTransportErrorCode::UnsupportedOperation,
                        message: "this host reads no directories; send the archive as base64",
                    });
                }
                load_scenario_directory(&path).ok_or(REFUSED_SCENARIO)
            }
            ScenarioLoadSource::OpenHexArchiveBase64 { openhex_base64 } => {
                let archive = decode_openhex_base64(&openhex_base64).map_err(|error| {
                    if error.code == TacticalErrorCode::FramingLimitExceeded {
                        SourceRefusal {
                            code: EngineTransportErrorCode::FramingLimitExceeded,
                            message: "the decoded archive is over the limit of 23 MiB",
                        }
                    } else {
                        REFUSED_SCENARIO
                    }
                })?;
                ScenarioSlot::from_archive(&archive).map_err(|_| REFUSED_SCENARIO)
            }
        }
    }

    /// Answers a request about the live match, with the bridge's rules before and after it.
    fn answer_match_request(&mut self, request: EngineTransportRequest) -> EngineTransportResponse {
        let Some(live_match) = self.live_match.as_mut() else {
            return envelope_error(
                EngineTransportErrorCode::MatchNotInitialized,
                None,
                "no match is open; send init_match first",
            );
        };
        if let Some(refusal) = local_side_refusal(live_match, &request) {
            return refusal;
        }
        let response = match request {
            EngineTransportRequest::EndTurn => end_turn(live_match),
            EngineTransportRequest::ApplyAction { .. } if live_match.has_ended() => {
                action_after_the_end()
            }
            other_request => answer_through_shared_host(live_match, other_request),
        };
        match self.recover_if_poisoned() {
            Recovery::Sound => response,
            Recovery::TurnDiscarded => lost_turn_answer(response, TURN_DISCARDED_MESSAGE),
            Recovery::MatchClosed => lost_turn_answer(response, MATCH_CLOSED_MESSAGE),
        }
    }
}

/// Writes an envelope answer as JSON text.
fn write_envelope_response(response: &EngineTransportResponse) -> String {
    serde_json::to_string(response).unwrap_or_else(|_| UNWRITABLE_ANSWER.to_owned())
}

/// Loads a scenario from a directory of the host's file system.
#[cfg(not(target_arch = "wasm32"))]
fn load_scenario_directory(path: &str) -> Option<ScenarioSlot> {
    let loaded = scenario_schema::load_from_dir(std::path::Path::new(path)).ok()?;
    ScenarioSlot::from_loaded(loaded).ok()
}

/// The module has no file system, and no caller inside it enables directory sources.
#[cfg(target_arch = "wasm32")]
fn load_scenario_directory(_path: &str) -> Option<ScenarioSlot> {
    None
}

/// Builds an answer of the kind `error`.
fn envelope_error(
    code: EngineTransportErrorCode,
    fow_error_code: Option<FowErrorCode>,
    message: &str,
) -> EngineTransportResponse {
    EngineTransportResponse::Error {
        error: EngineTransportError {
            code,
            validation_error: None,
            fow_error_code,
            message: message.to_owned(),
        },
    }
}

/// Refuses a request that reads the private data of a side that is not local, or that would
/// change the match while the active side is not local (design §2.3.1).
fn local_side_refusal(
    live_match: &LiveMatch,
    request: &EngineTransportRequest,
) -> Option<EngineTransportResponse> {
    use EngineTransportRequest as Request;
    let refusal = || {
        Some(envelope_error(
            EngineTransportErrorCode::InvalidRequest,
            None,
            "that side is not played on this host",
        ))
    };
    match request {
        Request::GetFowView { side_id }
        | Request::GetTurnLogs { side_id }
        | Request::GetTheaterFowSlice { side_id, .. } => {
            let read_side = side_id
                .as_ref()
                .unwrap_or_else(|| live_match.session.active_side_id());
            if live_match.is_local(read_side) {
                None
            } else {
                refusal()
            }
        }
        Request::GetStage2DeltaSummary | Request::ValidateAction { .. }
            if !live_match.active_side_is_local() =>
        {
            refusal()
        }
        // After the end nothing can change any more, so the answers of the ended match come
        // before this rule.
        Request::BeginStage2
        | Request::FinishStage2
        | Request::ApplyAction { .. }
        | Request::ExecuteTheaterPlan { .. }
        | Request::EndTurn
            if !live_match.has_ended() && !live_match.active_side_is_local() =>
        {
            refusal()
        }
        _ => None,
    }
}

/// Closes the open turn with the bridge's key. The bridge answers the two refusals that need a
/// fog-of-war code itself, because the errors of `MatchSession::end_turn` carry none.
fn end_turn(live_match: &mut LiveMatch) -> EngineTransportResponse {
    if live_match.has_ended() {
        return envelope_error(
            EngineTransportErrorCode::EngineError,
            Some(FowErrorCode::MatchEnded),
            "the match has ended",
        );
    }
    if live_match.session.stage() == TurnExecutionStage::Stage2Strategic {
        return envelope_error(
            EngineTransportErrorCode::EngineError,
            Some(FowErrorCode::StageViolation),
            "the turn is in the strategic stage; send finish_stage2 first",
        );
    }
    let turn_key = live_match.turn_key();
    match live_match.session.end_turn(turn_key) {
        Ok((result, _turn_bundle)) => {
            live_match.fallback_plans = None;
            EngineTransportResponse::TurnEnded {
                result: end_turn_wire_result(live_match, result),
            }
        }
        Err(_) => envelope_error(
            EngineTransportErrorCode::EngineError,
            None,
            "the turn could not be closed; it stays open and unchanged",
        ),
    }
}

/// Answers `apply_action` on an ended match as the shared host does over a plain engine; the
/// recording engine of the session would give another code.
fn action_after_the_end() -> EngineTransportResponse {
    const MESSAGE: &str = "the match has ended";
    EngineTransportResponse::Error {
        error: EngineTransportError {
            code: EngineTransportErrorCode::ValidationFailed,
            validation_error: Some(ValidationError::new(
                ValidationErrorCode::MatchEnded,
                MESSAGE,
            )),
            fow_error_code: None,
            message: MESSAGE.to_owned(),
        },
    }
}

/// Answers a request with the shared host of `tactical_executor` over the session's recording
/// engine, and closes a turn that the request won (design §2.3.2).
fn answer_through_shared_host(
    live_match: &mut LiveMatch,
    request: EngineTransportRequest,
) -> EngineTransportResponse {
    let match_seed = MatchSeedHex::from_u64(live_match.session.match_seed());
    let strategic_actions = live_match.strategic_stage_action_count();
    let response = EngineTransportHost::from_engine_with_stage2_actions(
        live_match.session.recording_engine_mut(),
        match_seed,
        strategic_actions,
    )
    .handle_request(request);
    // A failed seal leaves the match "ended, not sealed"; the winning request keeps its answer.
    let _seal_result = live_match.seal_if_won();
    response
}

/// Replaces the answer of a request during which the open turn was lost: the actions a success
/// would list are gone, so the answer is always an error (design §2.3.4).
fn lost_turn_answer(response: EngineTransportResponse, message: &str) -> EngineTransportResponse {
    let fow_error_code = match response {
        EngineTransportResponse::Error { error } => error.fow_error_code,
        _ => None,
    };
    envelope_error(
        EngineTransportErrorCode::EngineError,
        fow_error_code,
        message,
    )
}

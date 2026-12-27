//! Canonical `bigint`-free cross-language wire DTOs for Stage 3 plans, Stage 2a own-side deltas,
//! `TacticalExecutor` requests/responses, and `EngineTransport` envelopes (`design.md` §2.2.2).

mod execution;
mod plans;
mod seed;
mod transport;

pub use execution::{
    DegradedObjectiveNote, DegradedObjectiveReason, FallbackPolicyMode, Stage2aDeltaSummary,
    TacticalDomain, TacticalExecuteRequest, TacticalExecuteResponse, TacticalHaltCode,
    TacticalHaltError,
};
pub use plans::{
    AirDirectivePlan, AirWingObjective, GroundObjective, NavalMissionPlan, NavalObjective,
    OperationalPlan, OperationalPosture, TheaterPlanBundle,
};
pub use seed::MatchSeedHex;
pub use transport::{
    ApplyActionWireResult, EndTurnWireResult, EngineStateSummary, EngineTransportError,
    EngineTransportErrorCode, EngineTransportRequest, EngineTransportResponse, ScenarioLoadSource,
};

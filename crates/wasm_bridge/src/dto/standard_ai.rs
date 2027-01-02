//! Requests and reports of the Standard AI: a whole power turn and the two fallback planners.

use scenario_schema::{CommandNodeId, MajorPowerId, SideId};
use serde::{Deserialize, Deserializer, Serialize};
use sim_core::TurnAction;
use standard_ai::{StandardAiError, StandingOrderEntry, StandingOrderSource, StandingOrderSummary};
use tactical_executor::{EndTurnWireResult, OperationalPosture, TheaterPlanBundle};

use super::error::StandardAiCode;
use super::live_match::MatchStatusDto;

/// Where standing orders came from, as in `standard_ai::StandingOrderSource`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StandingOrderSourceDto {
    /// A High Command wrote them in this turn.
    HighCommand,
    /// They are still in force from an earlier turn.
    CarriedForward,
    /// A fallback wrote them.
    FallbackSynthesized,
}

/// The standing order of one theater, as in `standard_ai::StandingOrderEntry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StandingOrderEntryDto {
    /// The theater command the order is for.
    pub theater_command_id: CommandNodeId,
    /// The posture it asks for.
    pub posture_guidance: OperationalPosture,
    /// Its priority among the theaters.
    pub priority: u8,
    /// What the theater is to achieve.
    pub objectives_summary: String,
    /// Limits the theater must keep.
    pub constraints: Vec<String>,
}

/// `StandingOrderSummaryDto` of design §2.7.1: the fields of `standard_ai::StandingOrderSummary`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StandingOrderSummaryDto {
    /// The side of the power.
    pub side_id: SideId,
    /// The power the orders are for.
    pub major_power_id: MajorPowerId,
    /// The round in which they were written.
    pub turn: u32,
    /// Where they came from.
    pub source: StandingOrderSourceDto,
    /// Why a fallback wrote them, when one did.
    pub fallback_reason: Option<String>,
    /// What the power wants to achieve.
    pub national_intent: String,
    /// One order per theater.
    pub theater_directives: Vec<StandingOrderEntryDto>,
}

impl From<StandingOrderSummaryDto> for StandingOrderSummary {
    fn from(summary: StandingOrderSummaryDto) -> Self {
        Self {
            side_id: summary.side_id,
            major_power_id: summary.major_power_id,
            turn: summary.turn,
            source: match summary.source {
                StandingOrderSourceDto::HighCommand => StandingOrderSource::HighCommand,
                StandingOrderSourceDto::CarriedForward => StandingOrderSource::CarriedForward,
                StandingOrderSourceDto::FallbackSynthesized => {
                    StandingOrderSource::FallbackSynthesized
                }
            },
            fallback_reason: summary.fallback_reason,
            national_intent: summary.national_intent,
            theater_directives: summary
                .theater_directives
                .into_iter()
                .map(|entry| StandingOrderEntry {
                    theater_command_id: entry.theater_command_id,
                    posture_guidance: entry.posture_guidance,
                    priority: entry.priority,
                    objectives_summary: entry.objectives_summary,
                    constraints: entry.constraints,
                })
                .collect(),
        }
    }
}

impl From<StandingOrderSummary> for StandingOrderSummaryDto {
    fn from(summary: StandingOrderSummary) -> Self {
        Self {
            side_id: summary.side_id,
            major_power_id: summary.major_power_id,
            turn: summary.turn,
            source: match summary.source {
                StandingOrderSource::HighCommand => StandingOrderSourceDto::HighCommand,
                StandingOrderSource::CarriedForward => StandingOrderSourceDto::CarriedForward,
                StandingOrderSource::FallbackSynthesized => {
                    StandingOrderSourceDto::FallbackSynthesized
                }
            },
            fallback_reason: summary.fallback_reason,
            national_intent: summary.national_intent,
            theater_directives: summary
                .theater_directives
                .into_iter()
                .map(|entry| StandingOrderEntryDto {
                    theater_command_id: entry.theater_command_id,
                    posture_guidance: entry.posture_guidance,
                    priority: entry.priority,
                    objectives_summary: entry.objectives_summary,
                    constraints: entry.constraints,
                })
                .collect(),
        }
    }
}

/// Reads prior standing orders; a value that does not fit the type counts as none (design §2.5).
fn lenient_standing_orders<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<StandingOrderSummaryDto>, D::Error> {
    let raw_value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(raw_value).ok())
}

/// `StandardAiTurnRequestDto` of design §2.5.1.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StandardAiTurnRequestDto {
    /// Standing orders of an earlier turn that are still in force.
    #[serde(default, deserialize_with = "lenient_standing_orders")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub prior_standing_orders: Option<StandingOrderSummaryDto>,
}

/// An error of the Standard AI that is part of a result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct AiErrorDto {
    /// The AI's code.
    pub code: StandardAiCode,
    /// The AI's text for a developer's log.
    pub message: String,
}

impl From<&StandardAiError> for AiErrorDto {
    fn from(error: &StandardAiError) -> Self {
        Self {
            code: error.code.into(),
            message: error.message.clone(),
        }
    }
}

/// `StandardAiTurnDto` of design §2.5.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct StandardAiTurnDto {
    /// The side that played.
    pub side_id: SideId,
    /// The power that played.
    pub major_power_id: MajorPowerId,
    /// The round that was played.
    pub turn: u32,
    /// Number of the turn that was played.
    pub turn_seq: u32,
    /// Actions that took effect, stage changes not counted.
    pub actions_applied: u32,
    /// Strategic candidates the engine refused; `null` after an AI error.
    pub dropped_candidates: Option<u32>,
    /// Objectives the AI had to weaken; `null` after an AI error.
    pub degraded_objectives: Option<u32>,
    /// Theaters whose plan was executed; `null` after an AI error.
    pub theaters_executed: Option<u32>,
    /// Units that got no order; `null` after an AI error.
    pub units_without_orders: Option<u32>,
    /// The power was at war and had an enemy hex in reach; `null` after an AI error.
    pub land_contact: Option<bool>,
    /// What the AI ordered its theaters to do.
    pub standing_orders: Option<StandingOrderSummaryDto>,
    /// The result of ending the turn; `null` when the match was won inside the turn.
    pub end_turn: Option<EndTurnWireResult>,
    /// The AI's error, when it failed and the turn was closed all the same.
    pub ai_error: Option<AiErrorDto>,
    /// Whether the request's prior orders reached the AI.
    pub prior_standing_orders_used: bool,
    /// The match afterward.
    pub status: MatchStatusDto,
}

/// `StrategicFallbackRequestDto` of design §2.5.2.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StrategicFallbackRequestDto {
    /// The side the caller plans for.
    pub side_id: SideId,
    /// The power the caller plans for.
    pub major_power_id: MajorPowerId,
    /// The round the caller plans for.
    pub turn: u32,
    /// Standing orders of an earlier turn that are still in force.
    #[serde(default, deserialize_with = "lenient_standing_orders")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub prior_standing_orders: Option<StandingOrderSummaryDto>,
}

/// `StrategicFallbackDto` of design §2.5.2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct StrategicFallbackDto {
    /// Strategic actions to apply; empty outside the strategic stage.
    pub actions: Vec<TurnAction>,
    /// Orders for the theaters; `null` when the directive planner failed.
    pub standing_orders: Option<StandingOrderSummaryDto>,
    /// The planner's error, when one failed.
    pub planner_error: Option<AiErrorDto>,
    /// Whether the request's prior orders reached the planner.
    pub prior_standing_orders_used: bool,
}

/// `TheaterFallbackRequestDto` of design §2.5.2.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TheaterFallbackRequestDto {
    /// The side the caller plans for.
    pub side_id: SideId,
    /// The power the caller plans for.
    pub major_power_id: MajorPowerId,
    /// The round the caller plans for.
    pub turn: u32,
    /// Standing orders of an earlier turn that are still in force.
    #[serde(default, deserialize_with = "lenient_standing_orders")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub prior_standing_orders: Option<StandingOrderSummaryDto>,
    /// The theater to plan.
    pub theater_command_id: CommandNodeId,
}

/// `TheaterFallbackDto` of design §2.5.2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct TheaterFallbackDto {
    /// The plan for the executor; `null` when a planner failed.
    pub plan: Option<TheaterPlanBundle>,
    /// Garrison actions that were applied as steps of the match.
    pub garrison_actions_applied: u32,
    /// Garrison actions the engine refused.
    pub garrison_actions_refused: u32,
    /// The planner's error, when one failed.
    pub planner_error: Option<AiErrorDto>,
    /// Whether a garrison action ended the match; always `false` in this release.
    pub match_ended: bool,
    /// Whether the directive plan of this turn was made with prior orders.
    pub prior_standing_orders_used: bool,
}

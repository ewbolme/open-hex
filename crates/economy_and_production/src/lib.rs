#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Pure-Rust deterministic industrial economy, factory scaling, developed deposit extraction,
//! infrastructure repair, Hardware Tech R&D, unified FIFO production queues, maintenance/refit
//! actions, and sea convoy route resolution for `open-hex` (`CINV-1`, `CINV-2`, `CINV-4`,
//! `CINV-6`).

mod actions;
mod convoys;
mod diplomacy;
mod error;
mod extraction;
mod production_queue;
mod queue_sanitization;
mod quotes;
mod research;
mod templates;
mod types;
mod validation;

use sim_core::SimPhaseId;

pub use actions::execute_economy_action;
pub use convoys::resolve_convoy_routes;
pub use error::{EconomyError, EconomyErrorCode};
pub use production_queue::advance_power_production_queue;
pub use queue_sanitization::prune_capitulated_production_orders;
pub use quotes::{compute_infra_repair_points, compute_reinforce_cost};
pub use research::start_power_economy_turn;
pub use types::{
    ConvoyPhaseReport, ConvoyRouteOutcome, DeployedEntityRef, EconomyActionOutcome,
    InfraRepairQuoteInput, PowerEconomyTickReport, ProductionQueueTickReport, ReinforceBaseCosts,
    ReinforceCostQuote, TechBreakthrough,
};
pub use validation::EconomyActionValidator;

/// Reserved phase identifier for sea convoy route transfers (`200..300` range).
pub const PHASE_CONVOY_TRANSFERS: SimPhaseId = SimPhaseId(200);
/// Reserved phase identifier for start-of-power-turn extraction, manpower, and factory scaling.
pub const PHASE_POWER_ECONOMY_START: SimPhaseId = SimPhaseId(210);
/// Reserved phase identifier for Hardware Tech R&D passive progress and breakthrough rolls.
pub const PHASE_RESEARCH_TICK: SimPhaseId = SimPhaseId(230);
/// Reserved phase identifier for end-of-power-turn FIFO production queue funding and deployment.
pub const PHASE_PRODUCTION_QUEUE_TICK: SimPhaseId = SimPhaseId(240);

/// Saturation ceiling for `hex.infra_damage` efficiency scaling (`0` = 100%, `100` = 0%).
pub const MAX_INFRA_DAMAGE: u16 = 100;
/// Infrastructure damage points repaired per `factory_rules.infra_repair_ic_cost` IC spent.
pub const INFRA_REPAIR_STEP_POINTS: u16 = 10;
/// Per-turn manpower gained per controlled land-hex victory point at full mobilization.
pub const MANPOWER_PER_VP_FULL_MOBILIZATION: i64 = 100;
/// Baseline passive R&D progress per turn (`5%` of next tier IC cost at `10_000` bps affinity).
pub const BASE_PASSIVE_TECH_PROGRESS_BPS: u16 = 500;
/// Symmetric seeded R&D breakthrough threshold variance bound (`±10%`).
pub const TECH_VARIANCE_MAX_BPS: i32 = 1_000;
/// Maximum concurrent queued production orders per `MajorPower`.
pub const MAX_PRODUCTION_QUEUE_LEN: usize = 64;
/// Maximum IC applied to a single queued production item per power turn.
pub const MAX_PRODUCTION_IC_PER_ITEM_PER_TURN: i64 = 50;
/// Maximum strength/HP basis points (`25%`) restored per reinforcement or port repair action.
pub const REINFORCE_STEP_BPS: u16 = 2_500;
/// Fixed Military IC cost per `RefitEntity` hardware upgrade alongside `refit_material_costs`.
pub const REFIT_IC_COST: i64 = 20;
/// Minimum `hex.supply_level` on the `0..=100` scale required for paid reinforcement or refit.
pub const MIN_SUPPLY_LEVEL_FOR_REFIT: u16 = 50;
/// Convoy throughput weather factor for `WeatherState::Clear` (`100%`).
pub const CONVOY_WEATHER_CLEAR_BPS: u16 = 10_000;
/// Convoy throughput weather factor for `WeatherState::MudRain` (`90%`).
pub const CONVOY_WEATHER_MUD_RAIN_BPS: u16 = 9_000;
/// Convoy throughput weather factor for `WeatherState::SnowBlizzard` (`75%`).
pub const CONVOY_WEATHER_SNOW_BLIZZARD_BPS: u16 = 7_500;
/// Convoy throughput weather factor for `WeatherState::RoughSeasStorm` (`50%`).
pub const CONVOY_WEATHER_STORM_BPS: u16 = 5_000;

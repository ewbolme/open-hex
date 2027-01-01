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

//! Rules for everything that sails or flies in `open-hex`: validation and execution of the ten
//! `NavalAirAction` variants, air and naval support for ground attacks, and the between-turn
//! functions that `turn_engine` calls.
//!
//! The validator and a direct engine call share one rule set (`rules`), fed by what the active
//! side may know (`facts`). Every engagement uses one loss formula (`exchange`), and every entry
//! point draws and checks everything before its first write.
//!
//! # Turn-boundary call order
//!
//! Besides [`execute_naval_air_action`], the caller owes these calls (design section 2.2.3).
//!
//! Between turns, in this order:
//!
//! 1. [`resolve_convoy_operations`]: once per round, after the last power's turn and before
//!    `economy_and_production` resolves the convoy routes.
//! 2. [`expire_air_interdiction`]: at the start of each side's half, before
//!    `ground_and_supply::run_land_turn_transition` recomputes supply.
//! 3. [`expire_power_missions`]: at the start of each power's turn, after that transition.
//!
//! Within a turn, inside the session closure of the step that causes them:
//!
//! * [`expire_power_missions`]: also right after a major power's `NationCapitulated` event.
//! * [`resolve_ground_attack_support`]: before every `GroundAction::AttackHex`, once the attack has
//!   validated, and [`clear_ground_attack_support`] after it, whether it succeeded or failed.
//!   `AmphibiousAssault` sets up and clears its own support, and a surprise encounter gets none.
//! * [`reconcile_captured_facility`]: for every `HexCaptured` event, including one from an
//!   `AmphibiousAssault`, after all ownership changes of that step.

mod air_actions;
mod air_wings;
mod amphibious;
mod convoy;
mod convoy_mission;
mod diplomacy;
mod entry_points;
mod error;
mod evacuation;
mod exchange;
mod facts;
mod facts_view;
mod facts_world;
mod fleet;
mod fleet_losses;
mod fuel;
mod geometry;
mod reconcile;
mod reports;
mod resets;
mod rules;
mod sea;
mod sea_battle;
mod sides;
mod sortie;
mod support;
mod task_force_actions;
mod types;
mod validator;
mod weather;

use sim_core::SimPhaseId;

pub use entry_points::{
    clear_ground_attack_support, execute_naval_air_action, expire_air_interdiction,
    expire_power_missions, reconcile_captured_facility, resolve_convoy_operations,
    resolve_ground_attack_support,
};
pub use error::{NavalAirError, NavalAirErrorCode};
pub use types::NavalAirOutcome;
pub use validator::NavalAirActionValidator;

/// Phase of naval attacks and meeting engagements.
pub const PHASE_NAVAL_COMBAT: SimPhaseId = SimPhaseId(400);
/// Phase of raider and escort engagements.
pub const PHASE_CONVOY_OPERATIONS: SimPhaseId = SimPhaseId(410);
/// Phase of air interception.
pub const PHASE_AIR_COMBAT: SimPhaseId = SimPhaseId(420);
/// Phase of ground and ship anti-aircraft fire.
pub const PHASE_AIR_DEFENSE_FIRE: SimPhaseId = SimPhaseId(430);
/// Phase of patrol strikes on ships.
pub const PHASE_ANTI_SHIP_STRIKE: SimPhaseId = SimPhaseId(440);
/// Phase passed to `ground_and_supply::resolve_ground_combat` for landings.
pub const PHASE_AMPHIBIOUS_COMBAT: SimPhaseId = SimPhaseId(450);
/// Loss when attack equals durability.
pub const BASE_ENGAGEMENT_LOSS_BPS: u16 = 2_000;
/// Smallest loss when the attacker has any attack value.
pub const MIN_EXCHANGE_LOSS_BPS: u16 = 100;
/// Largest loss of one target in one exchange.
pub const MAX_EXCHANGE_LOSS_BPS: u16 = 8_000;
/// `max_hp` or `max_strength` at which armor or defense counts at face value.
pub const REFERENCE_DURABILITY: u16 = 100;
/// Experience for each survivor of a two-sided engagement.
pub const ENGAGEMENT_XP_GAIN: u32 = 250;
/// Furthest target of a carrier strike.
pub const CARRIER_STRIKE_RANGE_HEXES: u32 = 3;
/// Largest accepted air mission radius.
pub const MAX_AIR_DIRECTIVE_RADIUS_HEXES: u8 = 5;
/// Rebase distance limit as a multiple of `range_hexes`.
pub const FERRY_RANGE_MULTIPLIER: u32 = 3;
/// Mission yield in `MudRain`.
pub const MUD_RAIN_SORTIE_BPS: u16 = 6_000;
/// CAS attack bonus per point of yield.
pub const CAS_ATTACK_BPS_PER_POINT: i32 = 100;
/// Largest CAS attack bonus.
pub const MAX_CAS_ATTACK_BPS: i32 = 5_000;
/// Shore bombardment attack bonus per point.
pub const BOMBARDMENT_ATTACK_BPS_PER_POINT: i32 = 50;
/// Largest shore bombardment attack bonus.
pub const MAX_BOMBARDMENT_ATTACK_BPS: i32 = 4_000;
/// Infrastructure damage per point of `strategic_bombing`.
pub const STRATEGIC_BOMBING_YIELD_BPS: u16 = 5_000;
/// Route interdiction per point of raider strength.
pub const CONVOY_INTERDICTION_BPS_PER_POINT: u16 = 100;
/// Largest route interdiction.
pub const MAX_CONVOY_INTERDICTION_BPS: u16 = 8_000;
/// Attacker modifier for a contested landing.
pub const AMPHIBIOUS_ASSAULT_PENALTY_BPS: i32 = -3_000;
/// Defender modifier per point of coastal battery.
pub const COASTAL_DEFENSE_BPS_PER_POINT: i32 = 100;
/// Largest defender modifier from coastal batteries.
pub const MAX_COASTAL_DEFENSE_BPS: i32 = 4_000;
/// Damage taken when fleeing a captured base.
pub const FACILITY_EVACUATION_LOSS_BPS: u16 = 2_000;
/// Longest escape by sea.
pub const MAX_SHIP_EVACUATION_SEA_HEXES: u32 = 24;

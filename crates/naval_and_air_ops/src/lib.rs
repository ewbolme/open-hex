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
//! Red-phase stub: the public API compiles but holds no rule logic. Constants are zero and every
//! function panics until the Green phase implements `design.md`.

mod entry_points;
mod error;
mod types;
mod validator;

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
pub const PHASE_NAVAL_COMBAT: SimPhaseId = SimPhaseId(0);
/// Phase of raider and escort engagements.
pub const PHASE_CONVOY_OPERATIONS: SimPhaseId = SimPhaseId(0);
/// Phase of air interception.
pub const PHASE_AIR_COMBAT: SimPhaseId = SimPhaseId(0);
/// Phase of ground and ship anti-aircraft fire.
pub const PHASE_AIR_DEFENSE_FIRE: SimPhaseId = SimPhaseId(0);
/// Phase of patrol strikes on ships.
pub const PHASE_ANTI_SHIP_STRIKE: SimPhaseId = SimPhaseId(0);
/// Phase passed to `ground_and_supply::resolve_ground_combat` for landings.
pub const PHASE_AMPHIBIOUS_COMBAT: SimPhaseId = SimPhaseId(0);
/// Loss when attack equals durability.
pub const BASE_ENGAGEMENT_LOSS_BPS: u16 = 0;
/// Smallest loss when the attacker has any attack value.
pub const MIN_EXCHANGE_LOSS_BPS: u16 = 0;
/// Largest loss of one target in one exchange.
pub const MAX_EXCHANGE_LOSS_BPS: u16 = 0;
/// `max_hp` or `max_strength` at which armor or defense counts at face value.
pub const REFERENCE_DURABILITY: u16 = 0;
/// Experience for each survivor of a two-sided engagement.
pub const ENGAGEMENT_XP_GAIN: u32 = 0;
/// Furthest target of a carrier strike.
pub const CARRIER_STRIKE_RANGE_HEXES: u32 = 0;
/// Largest accepted air mission radius.
pub const MAX_AIR_DIRECTIVE_RADIUS_HEXES: u8 = 0;
/// Rebase distance limit as a multiple of `range_hexes`.
pub const FERRY_RANGE_MULTIPLIER: u32 = 0;
/// Mission yield in `MudRain`.
pub const MUD_RAIN_SORTIE_BPS: u16 = 0;
/// CAS attack bonus per point of yield.
pub const CAS_ATTACK_BPS_PER_POINT: i32 = 0;
/// Largest CAS attack bonus.
pub const MAX_CAS_ATTACK_BPS: i32 = 0;
/// Shore bombardment attack bonus per point.
pub const BOMBARDMENT_ATTACK_BPS_PER_POINT: i32 = 0;
/// Largest shore bombardment attack bonus.
pub const MAX_BOMBARDMENT_ATTACK_BPS: i32 = 0;
/// Infrastructure damage per point of `strategic_bombing`.
pub const STRATEGIC_BOMBING_YIELD_BPS: u16 = 0;
/// Route interdiction per point of raider strength.
pub const CONVOY_INTERDICTION_BPS_PER_POINT: u16 = 0;
/// Largest route interdiction.
pub const MAX_CONVOY_INTERDICTION_BPS: u16 = 0;
/// Attacker modifier for a contested landing.
pub const AMPHIBIOUS_ASSAULT_PENALTY_BPS: i32 = 0;
/// Defender modifier per point of coastal battery.
pub const COASTAL_DEFENSE_BPS_PER_POINT: i32 = 0;
/// Largest defender modifier from coastal batteries.
pub const MAX_COASTAL_DEFENSE_BPS: i32 = 0;
/// Damage taken when fleeing a captured base.
pub const FACILITY_EVACUATION_LOSS_BPS: u16 = 0;
/// Longest escape by sea.
pub const MAX_SHIP_EVACUATION_SEA_HEXES: u32 = 0;

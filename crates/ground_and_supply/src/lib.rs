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

//! Pure-Rust land warfare, proleptic Gregorian calendar and seasonal weather progression,
//! two-pass non-chaining Dijkstra supply propagation, Fog-of-War-safe ground action validation,
//! forward-only ground action execution, seeded ground combat resolution, and `GroundSliceEngine`
//! for `open-hex` (`CINV-1`, `CINV-2`, `CINV-4`, `CINV-6`).

mod calendar;
mod capture;
mod combat;
mod diplomacy;
mod engine;
mod error;
mod executor;
mod movement;
mod supply;
mod turn_lifecycle;
mod types;
mod validator;

use sim_core::SimPhaseId;

pub use calendar::{calendar_date_for_turn, roll_round_weather, season_for_turn};
pub use capture::capture_land_hex;
pub use combat::resolve_ground_combat;
pub use engine::GroundSliceEngine;
pub use error::{GroundError, GroundErrorCode};
pub use executor::execute_ground_action;
pub use movement::{attack_fuel_cost, move_fuel_cost, step_movement_cost_visible};
pub use supply::recompute_supply;
pub use turn_lifecycle::{
    compute_next_turn_cursor, initialize_land_state, run_land_turn_transition,
};
pub use types::{
    CalendarDate, GroundActionOutcome, GroundCombatRequest, HexCaptureOutcome, TurnCursor,
};
pub use validator::GroundActionValidator;

/// Reserved phase identifier for round-start (`next_turn >= 2`) seasonal weather rolls (`RSK-067`).
pub const PHASE_WEATHER_ROLL: SimPhaseId = SimPhaseId(100);
/// Reserved phase identifier for full-map two-pass non-chaining Dijkstra supply recomputation.
pub const PHASE_SUPPLY_RECOMPUTE: SimPhaseId = SimPhaseId(110);
/// Reserved phase identifier for seeded deliberate `GroundAction::AttackHex` combat resolution.
pub const PHASE_GROUND_COMBAT: SimPhaseId = SimPhaseId(120);
/// Reserved phase identifier for seeded FoW-blind `SurpriseEncounter` ambush combat.
pub const PHASE_SURPRISE_AMBUSH: SimPhaseId = SimPhaseId(130);
/// Reserved phase identifier for end-of-side-half `fog_of_war` transient reveal clearing.
pub const PHASE_SIDE_HALF_TRANSIENT_CLEAR: SimPhaseId = SimPhaseId(190);

/// Maximum `hex.supply_level` capacity scale (`0..=100`).
pub const MAX_SUPPLY_CAP: u16 = 100;
/// Saturation ceiling for `hex.infra_damage` capture writes and effective supply/movement reads.
pub const MAX_INFRA_DAMAGE: u16 = 100;
/// Saturation ceiling for effective `hex.air_interdiction` supply/movement reads.
pub const MAX_AIR_INTERDICTION: u16 = 100;
/// Maximum ground unit entrenchment level.
pub const MAX_ENTRENCHMENT: u8 = 4;
/// Maximum hex distance from an on-map `FieldHq` granting [`FIELD_HQ_COMBAT_BONUS_BPS`].
pub const FIELD_HQ_COMMAND_RANGE_HEXES: u8 = 5;
/// Fixed `ruleset_version` combat modifier (+15%) for units commanded by an in-range `FieldHq`.
pub const FIELD_HQ_COMBAT_BONUS_BPS: i32 = 1_500;
/// Maximum hex distance for Pass 2 non-chaining `FieldHq` supply re-projection.
pub const FIELD_HQ_SUPPLY_RANGE_HEXES: u8 = 5;
/// Fixed `ruleset_version` Pass 2 supply boost added to a `FieldHq`'s Pass 1 received supply.
pub const FIELD_HQ_SUPPLY_BONUS: u16 = 20;
/// Maximum per-action hex distance for `GroundAction::MoveFieldHq`.
pub const FIELD_HQ_MOVE_RANGE_HEXES: u8 = 6;
/// Infrastructure damage written to a hostile infrastructure-bearing hex upon capture.
pub const CAPTURE_INFRA_DAMAGE_DELTA: u16 = 20;
/// Base combat loss exchange scale in basis points (`20%`).
pub const BASE_EXCHANGE_LOSS_BPS: u16 = 2_000;
/// Minimum per-battle combat strength loss floor (`2%`, before strength clamp).
pub const MIN_COMBAT_LOSS_BPS: u16 = 200;
/// Maximum per-battle base combat strength loss ceiling (`80%`, before encirclement).
pub const MAX_COMBAT_LOSS_BPS: u16 = 8_000;
/// Additional loss applied to a retreating defender with no valid retreat hex (`+15%`).
pub const ENCIRCLED_EXTRA_LOSS_BPS: u16 = 1_500;
/// Defender loss threshold (`15%`) that can trigger retreat.
pub const RETREAT_TRIGGER_LOSS_BPS: u16 = 1_500;
/// Post-combat defender strength threshold (`< 50%`) that can trigger retreat.
pub const RETREAT_LOW_STRENGTH_BPS: u16 = 5_000;
/// Attacker modifier (`-30%`) on adjacent `SurpriseEncounter` ambush combat.
pub const SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS: i32 = -3_000;
/// Defender modifier (`+25%`) on adjacent `SurpriseEncounter` ambush combat.
pub const SURPRISE_AMBUSH_DEFENDER_BONUS_BPS: i32 = 2_500;

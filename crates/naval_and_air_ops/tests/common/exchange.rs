//! Independent calculator for the exchange formula of design section 2.3.3.
//!
//! Attack and durability are passed in the same scale, so full-strength Green forces can use
//! their plain stat points and the shared `bps` factors cancel.

use sim_core::{EntityRngKey, SimDomainId, SimPhaseId, SimRngKey, WorldState};

use super::scenario::slug;

/// Phase of naval attacks and meeting engagements.
pub const NAVAL_COMBAT: u16 = 400;
/// Phase of raider and escort engagements.
pub const CONVOY_OPERATIONS: u16 = 410;
/// Phase of air interception.
pub const AIR_COMBAT: u16 = 420;
/// Phase of anti-aircraft fire.
pub const AIR_DEFENSE_FIRE: u16 = 430;
/// Phase of patrol strikes on ships.
pub const ANTI_SHIP_STRIKE: u16 = 440;

/// Attack total of a firing group and durability total of its target group.
#[derive(Clone, Copy)]
pub struct Exchange {
    /// Sum of the firing group's attack values.
    pub attack: u128,
    /// Sum of the target group's durability values, in the same scale as `attack`.
    pub durability: u128,
}

/// Pairs an attack total with a durability total.
pub const fn exchange(attack: u128, durability: u128) -> Exchange {
    Exchange { attack, durability }
}

/// Loss of `ship` in an exchange drawn at the world's current turn and `action_seq`.
pub fn ship_loss(world: &WorldState, phase: u16, ship: &str, totals: Exchange) -> u16 {
    loss(world, phase, EntityRngKey::Ship(slug(ship)), totals)
}

/// Loss of `wing` in an exchange drawn at the world's current turn and `action_seq`.
pub fn wing_loss(world: &WorldState, phase: u16, wing: &str, totals: Exchange) -> u16 {
    loss(world, phase, EntityRngKey::AirWing(slug(wing)), totals)
}

/// Draws the target's variance and applies the loss formula with its limits.
fn loss(world: &WorldState, phase: u16, entity_key: EntityRngKey, totals: Exchange) -> u16 {
    let stream = SimRngKey {
        match_seed: world.turn_meta().match_seed,
        turn: world.turn_meta().turn,
        phase_id: SimPhaseId(phase),
        domain_id: SimDomainId::NavalAir,
        entity_key,
        action_seq: world.turn_meta().action_seq,
    };
    let draw_bps = stream.draw_bps(&mut 0).expect("first draw of the stream");
    let variance = 8_500 + u128::from(draw_bps) * 3_000 / 10_000;
    let unlimited = 2_000 * totals.attack * variance / (totals.durability * 10_000);
    u16::try_from(unlimited.clamp(100, 8_000)).expect("a limited loss fits u16")
}

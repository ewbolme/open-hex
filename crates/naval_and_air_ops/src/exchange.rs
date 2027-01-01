//! The exchange kernel of design section 2.3.3: one loss formula for every engagement.

use sim_core::{
    EntityRngKey, SimDomainId, SimPhaseId, SimRngKey, VeterancyTier, VeterancyXp, WorldState,
};

use crate::error::{NavalAirError, map_sim_error};
use crate::{
    BASE_ENGAGEMENT_LOSS_BPS, MAX_EXCHANGE_LOSS_BPS, MIN_EXCHANGE_LOSS_BPS, REFERENCE_DURABILITY,
};

/// Basis points that stand for the whole: full strength, or a factor of one.
pub(crate) const FULL_BPS: u128 = 10_000;

/// Seed, turn and action sequence that every random stream of one call shares.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DrawContext {
    /// Seed of the match.
    match_seed: u64,
    /// Turn of the call.
    turn: u32,
    /// Sequence number that separates the streams of successive actions.
    action_seq: u64,
}

impl DrawContext {
    /// Returns the context of a player action, which uses the world's current `action_seq`.
    pub(crate) fn of_action(world: &WorldState) -> Self {
        let turn_meta = world.turn_meta();
        Self {
            match_seed: turn_meta.match_seed,
            turn: turn_meta.turn,
            action_seq: turn_meta.action_seq,
        }
    }

    /// Returns the context of the between-turn convoy step, which always uses `action_seq` zero.
    pub(crate) fn of_convoy_operations(world: &WorldState) -> Self {
        Self {
            action_seq: 0,
            ..Self::of_action(world)
        }
    }

    /// Draws the variance of one target in one phase, from `8_500` to `11_499` basis points.
    fn variance_bps(
        &self,
        phase_id: SimPhaseId,
        entity_key: EntityRngKey,
    ) -> Result<u128, NavalAirError> {
        let stream = SimRngKey {
            match_seed: self.match_seed,
            turn: self.turn,
            phase_id,
            domain_id: SimDomainId::NavalAir,
            entity_key,
            action_seq: self.action_seq,
        };
        let draw_bps = stream.draw_bps(&mut 0).map_err(map_sim_error)?;
        Ok(8_500 + u128::from(draw_bps) * 3_000 / FULL_BPS)
    }
}

/// Returns the experience multiplier of a veterancy tier in basis points.
const fn experience_multiplier_bps(veterancy: VeterancyXp) -> u128 {
    match veterancy.tier() {
        VeterancyTier::Green => 10_000,
        VeterancyTier::Regular => 10_500,
        VeterancyTier::Seasoned => 11_000,
        VeterancyTier::Veteran => 11_500,
        VeterancyTier::Elite => 12_000,
    }
}

/// Returns the attack that one force adds to its group: `stat x current bps x experience`.
pub(crate) fn attack_weight(stat: u16, current_bps: u16, veterancy: VeterancyXp) -> u128 {
    u128::from(stat) * u128::from(current_bps) * experience_multiplier_bps(veterancy)
}

/// Returns the attack of a fixed attachment, which fires at full strength without experience.
pub(crate) fn attachment_attack_weight(rating: u16) -> u128 {
    u128::from(rating) * FULL_BPS * FULL_BPS
}

/// Returns the durability that one force adds to its group, before the division by
/// `REFERENCE_DURABILITY` that [`exchange_loss_bps`] applies once for the whole group.
pub(crate) fn durability_weight(
    protection: u16,
    full_size: u16,
    current_bps: u16,
    veterancy: VeterancyXp,
) -> u128 {
    u128::from(protection.max(1))
        * u128::from(full_size)
        * u128::from(current_bps)
        * experience_multiplier_bps(veterancy)
}

/// Totals of one firing group against one target group, as an undivided fraction.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fire {
    /// Sum of the firing group's attack weights, times any yield factor.
    pub attack: u128,
    /// Sum of the target group's durability weights.
    pub durability: u128,
    /// Divisor of a yield factor applied to `attack`; `1` when there is none.
    pub attack_divisor: u128,
}

/// Returns the loss of one target under `fire`, drawn from the target's own stream.
///
/// A firing group without attack causes no loss. Otherwise the loss is floored once and limited
/// to `MIN_EXCHANGE_LOSS_BPS..=MAX_EXCHANGE_LOSS_BPS`.
///
/// # Errors
///
/// Returns `IntegerOverflow` when a product leaves `u128`.
pub(crate) fn exchange_loss_bps(
    context: &DrawContext,
    phase_id: SimPhaseId,
    entity_key: EntityRngKey,
    fire: Fire,
) -> Result<u16, NavalAirError> {
    if fire.attack == 0 {
        return Ok(0);
    }
    let overflow = NavalAirError::overflow("an exchange total left its integer range");
    let variance_bps = context.variance_bps(phase_id, entity_key)?;
    let numerator = u128::from(BASE_ENGAGEMENT_LOSS_BPS)
        .checked_mul(fire.attack)
        .and_then(|product| product.checked_mul(variance_bps))
        .and_then(|product| product.checked_mul(u128::from(REFERENCE_DURABILITY)))
        .ok_or(overflow.clone())?;
    let denominator = fire
        .durability
        .checked_mul(FULL_BPS)
        .and_then(|product| product.checked_mul(fire.attack_divisor))
        .ok_or(overflow)?;
    let unlimited_loss = numerator
        .checked_div(denominator)
        .unwrap_or(u128::from(MAX_EXCHANGE_LOSS_BPS));
    let limited_loss = unlimited_loss.clamp(
        u128::from(MIN_EXCHANGE_LOSS_BPS),
        u128::from(MAX_EXCHANGE_LOSS_BPS),
    );
    Ok(u16::try_from(limited_loss).unwrap_or(MAX_EXCHANGE_LOSS_BPS))
}

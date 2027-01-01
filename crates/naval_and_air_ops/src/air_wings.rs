//! Air wings in a sortie: a working copy of their strength, the standing cover over a target,
//! and the commit of their losses.

use fog_of_war::CombatParticipantRef;
use sim_core::{
    ActiveAirDirectiveKind, AirWingId, EffectiveAirStats, EntityRngKey, HexId, MajorPowerId,
    NationId, SimPhaseId, VeterancyXp, WorldState,
};

use crate::ENGAGEMENT_XP_GAIN;
use crate::diplomacy::{Stance, is_active_nation, stance};
use crate::error::{NavalAirError, map_sim_error};
use crate::exchange::{DrawContext, Fire, attack_weight, durability_weight, exchange_loss_bps};
use crate::geometry::sector_covers;
use crate::reports::{GroupResult, participant};
use crate::weather::is_storm_at;

/// One air wing with its strength before the sortie and the loss planned for it.
#[derive(Debug, Clone)]
pub(crate) struct WingInBattle {
    /// Identifier of the wing, which also keys its random stream.
    pub air_wing_id: AirWingId,
    /// Nation that owns the wing.
    owner_nation: NationId,
    /// Airfield the wing flies from.
    pub airfield_hex: HexId,
    /// Effective stats at the wing's refit tier.
    pub stats: EffectiveAirStats,
    /// Strength before the sortie.
    strength_bps: u16,
    /// Experience before the sortie.
    veterancy: VeterancyXp,
    /// Loss planned so far, which may exceed `strength_bps`.
    loss_bps: u16,
    /// Whether the wing took part in an exchange.
    has_fought: bool,
}

impl WingInBattle {
    /// Copies a wing as it stands in the world.
    ///
    /// # Errors
    ///
    /// Returns `PreconditionFailed` when the wing does not exist.
    pub(crate) fn of_wing(
        world: &WorldState,
        air_wing_id: &AirWingId,
    ) -> Result<Self, NavalAirError> {
        let wing = world
            .entities()
            .air_wings
            .get(air_wing_id)
            .ok_or(NavalAirError::precondition("the air wing does not exist"))?;
        let stats = world
            .static_scenario()
            .effective_air_stats(&wing.unit_type_id, wing.refit_tier)
            .map_err(map_sim_error)?;
        Ok(Self {
            air_wing_id: air_wing_id.clone(),
            owner_nation: wing.owner_nation.clone(),
            airfield_hex: wing.airfield_hex,
            stats,
            strength_bps: wing.strength_bps,
            veterancy: wing.veterancy,
            loss_bps: 0,
            has_fought: false,
        })
    }

    /// Returns the strength left after the planned loss.
    pub(crate) fn remaining_bps(&self) -> u16 {
        self.strength_bps.saturating_sub(self.loss_bps)
    }

    /// Returns `true` while the wing still flies.
    pub(crate) fn is_flying(&self) -> bool {
        self.remaining_bps() > 0
    }

    /// Returns the attack the wing adds with `stat` at its remaining strength.
    pub(crate) fn attack(&self, stat: u16) -> u128 {
        attack_weight(stat, self.remaining_bps(), self.veterancy)
    }

    /// Returns the wing's durability weight at its remaining strength.
    fn durability(&self) -> u128 {
        durability_weight(
            self.stats.defense,
            self.stats.max_strength,
            self.remaining_bps(),
            self.veterancy,
        )
    }
}

/// Sums the `air_attack` of the wings still flying.
pub(crate) fn air_attack_of(wings: &[WingInBattle]) -> u128 {
    wings
        .iter()
        .map(|wing| wing.attack(wing.stats.air_attack))
        .sum()
}

/// Sums the durability of the wings still flying.
pub(crate) fn durability_of(wings: &[WingInBattle]) -> u128 {
    wings.iter().map(WingInBattle::durability).sum()
}

/// Returns `true` when at least one wing still flies.
pub(crate) fn any_flying(wings: &[WingInBattle]) -> bool {
    wings.iter().any(WingInBattle::is_flying)
}

/// Puts every wing still flying through one exchange and draws its loss under `fire`.
///
/// # Errors
///
/// Returns `IntegerOverflow` or `SimCoreError` when a total or a draw fails.
pub(crate) fn take_fire(
    context: &DrawContext,
    phase_id: SimPhaseId,
    wings: &mut [WingInBattle],
    fire: Fire,
) -> Result<(), NavalAirError> {
    for wing in wings.iter_mut().filter(|wing| wing.is_flying()) {
        let entity_key = EntityRngKey::AirWing(wing.air_wing_id.clone());
        let loss_bps = exchange_loss_bps(context, phase_id, entity_key, fire)?;
        wing.loss_bps = wing.loss_bps.saturating_add(loss_bps);
        wing.has_fought = true;
    }
    Ok(())
}

/// Air Superiority wings whose sector covers a target, sorted by their stance toward a power.
#[derive(Debug, Clone, Default)]
pub(crate) struct StandingCover {
    /// Friendly wings, which escort.
    pub escorts: Vec<WingInBattle>,
    /// Hostile wings, which intercept.
    pub interceptors: Vec<WingInBattle>,
}

/// Collects the Air Superiority wings of active nations that cover `target`, fly from an
/// airfield outside a storm and are not among `strike_wings`.
///
/// # Errors
///
/// Returns `SimCoreError` when a wing's stats or a coordinate cannot be read.
pub(crate) fn standing_cover(
    world: &WorldState,
    power: &MajorPowerId,
    target: HexId,
    strike_wings: &[AirWingId],
) -> Result<StandingCover, NavalAirError> {
    let target_coordinate = world.hex_coord(target).map_err(map_sim_error)?;
    let mut cover = StandingCover::default();
    for (air_wing_id, wing) in &world.entities().air_wings {
        let Some(directive) = &wing.directive else {
            continue;
        };
        if directive.directive != ActiveAirDirectiveKind::AirSuperiority
            || strike_wings.contains(air_wing_id)
            || !is_active_nation(world, &wing.owner_nation)
        {
            continue;
        }
        let center = world
            .hex_coord(directive.target_hex)
            .map_err(map_sim_error)?;
        if !sector_covers(center, directive.radius_hexes, target_coordinate)
            || is_storm_at(world, wing.airfield_hex)
        {
            continue;
        }
        match stance(world, power, &wing.owner_nation) {
            Stance::Friendly => cover
                .escorts
                .push(WingInBattle::of_wing(world, air_wing_id)?),
            Stance::Hostile => cover
                .interceptors
                .push(WingInBattle::of_wing(world, air_wing_id)?),
            Stance::Neutral => {}
        }
    }
    Ok(cover)
}

/// Writes the planned losses of `wings`, destroys those at zero and grants experience to the
/// survivors that fought. Wings that did not fight are listed only when `lists_idle` is set.
///
/// # Errors
///
/// Returns `SimCoreError` when a mutator rejects a write, which is an internal fault.
pub(crate) fn commit_wings(
    world: &mut WorldState,
    wings: &[WingInBattle],
    lists_idle: bool,
) -> Result<GroupResult, NavalAirError> {
    let mut result = GroupResult::default();
    for wing in wings {
        if !wing.has_fought && !lists_idle {
            continue;
        }
        let airfield = world.hex_coord(wing.airfield_hex).map_err(map_sim_error)?;
        let entry = participant(
            CombatParticipantRef::AirWing {
                id: wing.air_wing_id.clone(),
            },
            &wing.owner_nation,
            airfield,
        );
        result.participants.push(entry.clone());
        if !wing.has_fought {
            continue;
        }
        let lost_bps = wing.loss_bps.min(wing.strength_bps);
        result.losses_bps = result.losses_bps.saturating_add(u32::from(lost_bps));
        if wing.is_flying() {
            let veterancy = wing.veterancy.gain(ENGAGEMENT_XP_GAIN);
            world
                .set_air_wing_strength_and_xp(
                    &wing.air_wing_id,
                    wing.remaining_bps(),
                    veterancy,
                    None,
                    None,
                )
                .map_err(map_sim_error)?;
        } else {
            world
                .destroy_air_wing(&wing.air_wing_id)
                .map_err(map_sim_error)?;
            result.destroyed.push(entry);
        }
    }
    Ok(result)
}

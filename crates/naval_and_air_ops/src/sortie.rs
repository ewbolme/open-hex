//! The fixed mission order of design section 2.7.2: interception, anti-aircraft fire, then the
//! effect, all on one working copy of strengths.

use fog_of_war::{CombatParticipantRef, RawCombatParticipant};
use sim_core::{AirWingId, EffectiveAirStats, HexId, MajorPowerId, NationId, WorldState};

use crate::air_wings::{
    StandingCover, WingInBattle, air_attack_of, any_flying, commit_wings, durability_of,
    standing_cover, take_fire,
};
use crate::diplomacy::{is_friendly, is_hostile};
use crate::error::{NavalAirError, map_sim_error};
use crate::exchange::{DrawContext, FULL_BPS, Fire, attachment_attack_weight};
use crate::facts_world::hex_owner;
use crate::fleet::{Squadron, anti_air_weight};
use crate::reports::{GroupResult, participant};
use crate::weather::sortie_yield_bps;
use crate::{PHASE_AIR_COMBAT, PHASE_AIR_DEFENSE_FIRE};

/// Reads one attack stat of a wing.
pub(crate) type AirStat = fn(&EffectiveAirStats) -> u16;

/// One sortie against one target hex.
#[derive(Debug, Clone)]
pub(crate) struct Sortie {
    /// Random streams of the call.
    context: DrawContext,
    /// Hex the mission targets.
    pub target: HexId,
    /// Wings that fly the mission.
    strike: Vec<WingInBattle>,
    /// Weather multiplier of each strike wing, in the order of `strike`.
    yield_bps: Vec<u16>,
    /// Friendly Air Superiority wings that fought the interceptors.
    escorts: Vec<WingInBattle>,
    /// Hostile Air Superiority wings that met the sortie.
    interceptors: Vec<WingInBattle>,
    /// Fixed attachments that fired on the strike wings.
    batteries: Vec<RawCombatParticipant>,
    /// Whether any exchange took place.
    has_exchanged: bool,
}

/// Both sides' part of a sortie's report.
#[derive(Debug, Clone, Default)]
pub(crate) struct SortieResult {
    /// Strike wings and the escorts that fought.
    pub attackers: GroupResult,
    /// Interceptors and the attachments that fired.
    pub defenders: GroupResult,
}

impl Sortie {
    /// Launches `strike_wings` at `target` and plans the interception (steps 1 and 2).
    ///
    /// # Errors
    ///
    /// Returns `PreconditionFailed` when a strike wing is missing, and `IntegerOverflow` or
    /// `SimCoreError` when a total or a draw fails.
    pub(crate) fn fly(
        world: &WorldState,
        power: &MajorPowerId,
        strike_wings: &[AirWingId],
        target: HexId,
    ) -> Result<Self, NavalAirError> {
        let strike = strike_wings
            .iter()
            .map(|air_wing_id| WingInBattle::of_wing(world, air_wing_id))
            .collect::<Result<Vec<_>, _>>()?;
        let yield_bps = strike
            .iter()
            .map(|wing| sortie_yield_bps(world, wing.airfield_hex, target))
            .collect();
        let cover = standing_cover(world, power, target, strike_wings)?;
        let mut sortie = Self {
            context: DrawContext::of_action(world),
            target,
            strike,
            yield_bps,
            escorts: Vec::new(),
            interceptors: Vec::new(),
            batteries: Vec::new(),
            has_exchanged: false,
        };
        sortie.meet_interceptors(cover)?;
        Ok(sortie)
    }

    /// Exchanges once between the strike wings with their escorts and the interceptors.
    fn meet_interceptors(&mut self, cover: StandingCover) -> Result<(), NavalAirError> {
        if cover.interceptors.is_empty() {
            return Ok(());
        }
        self.escorts = cover.escorts;
        self.interceptors = cover.interceptors;
        let incoming = Fire {
            attack: air_attack_of(&self.interceptors),
            durability: durability_of(&self.strike) + durability_of(&self.escorts),
            attack_divisor: 1,
        };
        let outgoing = Fire {
            attack: air_attack_of(&self.strike) + air_attack_of(&self.escorts),
            durability: durability_of(&self.interceptors),
            attack_divisor: 1,
        };
        take_fire(&self.context, PHASE_AIR_COMBAT, &mut self.strike, incoming)?;
        take_fire(&self.context, PHASE_AIR_COMBAT, &mut self.escorts, incoming)?;
        take_fire(
            &self.context,
            PHASE_AIR_COMBAT,
            &mut self.interceptors,
            outgoing,
        )?;
        self.has_exchanged = true;
        Ok(())
    }

    /// Fires `attack` at the strike wings that still fly (step 3).
    fn take_anti_aircraft_fire(&mut self, attack: u128) -> Result<(), NavalAirError> {
        if attack == 0 || !self.has_strike_survivors() {
            return Ok(());
        }
        let fire = Fire {
            attack,
            durability: durability_of(&self.strike),
            attack_divisor: 1,
        };
        take_fire(
            &self.context,
            PHASE_AIR_DEFENSE_FIRE,
            &mut self.strike,
            fire,
        )?;
        self.has_exchanged = true;
        Ok(())
    }

    /// Takes the fire of the attachments on the target hex that are friendly to its owner, when
    /// that owner is hostile to `power`.
    ///
    /// # Errors
    ///
    /// Returns `IntegerOverflow` or `SimCoreError` when a total or a draw fails.
    pub(crate) fn take_ground_fire(
        &mut self,
        world: &WorldState,
        power: &MajorPowerId,
    ) -> Result<(), NavalAirError> {
        let Some(owner) = hex_owner(world, self.target) else {
            return Ok(());
        };
        if !is_hostile(world, power, &owner) || !self.has_strike_survivors() {
            return Ok(());
        }
        let coordinate = world.hex_coord(self.target).map_err(map_sim_error)?;
        let mut rating_total: u16 = 0;
        for (attachment_id, attachment) in &world.entities().fixed_attachments {
            let fires = attachment.hex == self.target
                && attachment.aa_rating > 0
                && is_friendly(world, &attachment.owner_power, &owner);
            if !fires {
                continue;
            }
            rating_total = rating_total.saturating_add(attachment.aa_rating);
            let battery = CombatParticipantRef::FixedAttachment {
                id: attachment_id.clone(),
            };
            let battery_owner = NationId::Major {
                id: attachment.owner_power.clone(),
            };
            self.batteries
                .push(participant(battery, &battery_owner, coordinate));
        }
        self.take_anti_aircraft_fire(attachment_attack_weight(rating_total))
    }

    /// Takes the anti-aircraft fire of the ships of `fleet`.
    ///
    /// # Errors
    ///
    /// Returns `IntegerOverflow` or `SimCoreError` when a total or a draw fails.
    pub(crate) fn take_ship_fire(&mut self, fleet: &[Squadron]) -> Result<(), NavalAirError> {
        self.take_anti_aircraft_fire(anti_air_weight(fleet))
    }

    /// Returns `true` while at least one strike wing flies.
    pub(crate) fn has_strike_survivors(&self) -> bool {
        any_flying(&self.strike)
    }

    /// Returns `true` when the strike wing `air_wing_id` still flies.
    pub(crate) fn is_flying(&self, air_wing_id: &AirWingId) -> bool {
        self.strike
            .iter()
            .any(|wing| &wing.air_wing_id == air_wing_id && wing.is_flying())
    }

    /// Returns the strike wings that still fly.
    pub(crate) fn flying_strike_wings(&self) -> impl Iterator<Item = &AirWingId> {
        self.strike
            .iter()
            .filter(|wing| wing.is_flying())
            .map(|wing| &wing.air_wing_id)
    }

    /// Returns `true` when any exchange took place.
    pub(crate) const fn has_exchanged(&self) -> bool {
        self.has_exchanged
    }

    /// Returns `yield(stat)`: the surviving strike wings' `stat` scaled by strength and weather
    /// and floored once (design section 2.7.3).
    pub(crate) fn mission_yield(&self, stat: AirStat) -> u32 {
        let undivided: u128 = self
            .strike
            .iter()
            .zip(&self.yield_bps)
            .map(|(wing, yield_bps)| {
                u128::from(stat(&wing.stats))
                    * u128::from(wing.remaining_bps())
                    * u128::from(*yield_bps)
            })
            .sum();
        u32::try_from(undivided / (FULL_BPS * FULL_BPS)).unwrap_or(u32::MAX)
    }

    /// Returns the kernel attack of the surviving strike wings with `stat`, times the weather
    /// multiplier, which the caller divides out with `FULL_BPS`.
    pub(crate) fn strike_attack(&self, stat: AirStat) -> u128 {
        self.strike
            .iter()
            .zip(&self.yield_bps)
            .map(|(wing, yield_bps)| wing.attack(stat(&wing.stats)) * u128::from(*yield_bps))
            .sum()
    }

    /// Writes the wings' losses and returns both sides' part of the report.
    ///
    /// # Errors
    ///
    /// Returns `SimCoreError` when a mutator rejects a write, which is an internal fault.
    pub(crate) fn commit(&self, world: &mut WorldState) -> Result<SortieResult, NavalAirError> {
        let mut result = SortieResult {
            attackers: commit_wings(world, &self.strike, true)?,
            defenders: commit_wings(world, &self.interceptors, false)?,
        };
        let escorts = commit_wings(world, &self.escorts, false)?;
        result.attackers.merge(escorts);
        result
            .defenders
            .participants
            .extend(self.batteries.iter().cloned());
        Ok(result)
    }
}

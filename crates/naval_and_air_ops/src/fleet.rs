//! Task Forces in an engagement: a working copy of their ships and the plan of the naval
//! exchange of design section 2.5. `fleet_losses` commits the planned losses.

use std::collections::BTreeSet;

use sim_core::{
    EffectiveNavalStats, EntityRngKey, HexId, NationId, NavalShipClass, PortShipState, ShipId,
    ShipRecord, SimPhaseId, TaskForceId, UnitTypeId, VeterancyXp, WorldState,
};

use crate::error::{NavalAirError, map_sim_error};
use crate::exchange::{DrawContext, Fire, attack_weight, durability_weight, exchange_loss_bps};

/// One ship with its strength before the engagement and the loss planned for it.
#[derive(Debug, Clone)]
pub(crate) struct ShipInBattle {
    /// Identifier of the ship, which also keys its random stream.
    pub ship_id: ShipId,
    /// Nation that owns the ship.
    pub owner_nation: NationId,
    /// Effective stats at the ship's refit tier.
    pub stats: EffectiveNavalStats,
    /// Hit points before the engagement.
    pub hp_bps: u16,
    /// Experience before the engagement.
    pub veterancy: VeterancyXp,
    /// Loss planned so far, which may exceed `hp_bps`.
    pub loss_bps: u16,
}

/// What a ship at sea and a docked ship have in common, read from either record.
struct ShipSheet<'world> {
    /// Ship template.
    unit_type_id: &'world UnitTypeId,
    /// Nation that owns the ship.
    owner_nation: &'world NationId,
    /// Hit points.
    hp_bps: u16,
    /// Experience.
    veterancy: VeterancyXp,
    /// Refit tier, which selects the template's statistics.
    refit_tier: u8,
}

impl<'world> From<&'world ShipRecord> for ShipSheet<'world> {
    /// Reads a ship that sails in a Task Force.
    fn from(ship: &'world ShipRecord) -> Self {
        Self {
            unit_type_id: &ship.unit_type_id,
            owner_nation: &ship.owner_nation,
            hp_bps: ship.hp_bps,
            veterancy: ship.veterancy,
            refit_tier: ship.refit_tier,
        }
    }
}

impl<'world> From<&'world PortShipState> for ShipSheet<'world> {
    /// Reads a docked ship.
    fn from(ship: &'world PortShipState) -> Self {
        Self {
            unit_type_id: &ship.unit_type_id,
            owner_nation: &ship.owner_nation,
            hp_bps: ship.hp_bps,
            veterancy: ship.veterancy,
            refit_tier: ship.refit_tier,
        }
    }
}

impl ShipInBattle {
    /// Builds the working copy of one ship.
    fn new(
        world: &WorldState,
        ship_id: &ShipId,
        sheet: ShipSheet<'_>,
    ) -> Result<Self, NavalAirError> {
        let stats = world
            .static_scenario()
            .effective_naval_stats(sheet.unit_type_id, sheet.refit_tier)
            .map_err(map_sim_error)?;
        Ok(Self {
            ship_id: ship_id.clone(),
            owner_nation: sheet.owner_nation.clone(),
            stats,
            hp_bps: sheet.hp_bps,
            veterancy: sheet.veterancy,
            loss_bps: 0,
        })
    }

    /// Draws the loss that `fire` causes to this ship and adds it to the planned loss.
    fn take_fire(
        &mut self,
        context: &DrawContext,
        phase_id: SimPhaseId,
        fire: Fire,
    ) -> Result<(), NavalAirError> {
        let entity_key = EntityRngKey::Ship(self.ship_id.clone());
        let loss_bps = exchange_loss_bps(context, phase_id, entity_key, fire)?;
        self.loss_bps = self.loss_bps.saturating_add(loss_bps);
        Ok(())
    }

    /// Returns `true` for a submarine, which only `asw` can hit.
    fn is_submarine(&self) -> bool {
        self.stats.ship_class == NavalShipClass::Submarine
    }

    /// Returns the hit points the ship actually loses.
    pub(crate) fn lost_bps(&self) -> u16 {
        self.loss_bps.min(self.hp_bps)
    }

    /// Returns the hit points left after the planned loss.
    pub(crate) fn remaining_bps(&self) -> u16 {
        self.hp_bps.saturating_sub(self.loss_bps)
    }

    /// Returns the ship's durability weight before the engagement.
    fn durability(&self) -> u128 {
        durability_weight(
            self.stats.armor,
            self.stats.max_hp,
            self.hp_bps,
            self.veterancy,
        )
    }
}

/// The ships of one Task Force in an engagement.
#[derive(Debug, Clone)]
pub(crate) struct Squadron {
    /// Identifier of the Task Force, or `None` while it is still being assembled.
    pub task_force_id: Option<TaskForceId>,
    /// Nation that owns the Task Force.
    pub owner_nation: NationId,
    /// Sea hex the Task Force holds during the exchange.
    pub sea_hex: HexId,
    /// Its ships in identifier order.
    pub ships: Vec<ShipInBattle>,
}

impl Squadron {
    /// Copies a Task Force as it stands in the world.
    ///
    /// # Errors
    ///
    /// Returns `PreconditionFailed` when the Task Force does not exist.
    pub(crate) fn of_task_force(
        world: &WorldState,
        task_force_id: &TaskForceId,
    ) -> Result<Self, NavalAirError> {
        let task_force = world
            .entities()
            .task_forces
            .get(task_force_id)
            .ok_or(NavalAirError::precondition("the task force does not exist"))?;
        let ships = task_force
            .ships
            .iter()
            .map(|(ship_id, ship)| ShipInBattle::new(world, ship_id, ship.into()));
        Ok(Self {
            task_force_id: Some(task_force_id.clone()),
            owner_nation: task_force.owner_nation.clone(),
            sea_hex: task_force.sea_hex,
            ships: ships.collect::<Result<_, _>>()?,
        })
    }

    /// Copies docked ships that are about to form a Task Force in `sea_hex`.
    ///
    /// # Errors
    ///
    /// Returns `PreconditionFailed` when a ship is not docked.
    pub(crate) fn of_docked_ships(
        world: &WorldState,
        owner_nation: &NationId,
        sea_hex: HexId,
        ship_ids: &BTreeSet<ShipId>,
    ) -> Result<Self, NavalAirError> {
        let ships = ship_ids.iter().map(|ship_id| {
            let ship = world
                .entities()
                .port_ships
                .get(ship_id)
                .ok_or(NavalAirError::precondition("a ship is not docked"))?;
            ShipInBattle::new(world, ship_id, ship.into())
        });
        Ok(Self {
            task_force_id: None,
            owner_nation: owner_nation.clone(),
            sea_hex,
            ships: ships.collect::<Result<_, _>>()?,
        })
    }
}

/// Copies every listed Task Force, in the order given.
///
/// # Errors
///
/// Returns `PreconditionFailed` when a Task Force does not exist.
pub(crate) fn muster(
    world: &WorldState,
    task_force_ids: &[TaskForceId],
) -> Result<Vec<Squadron>, NavalAirError> {
    task_force_ids
        .iter()
        .map(|task_force_id| Squadron::of_task_force(world, task_force_id))
        .collect()
}

/// Attack totals that one fleet fires at the other.
#[derive(Debug, Clone, Copy)]
struct Broadside {
    /// Sum of `surface_attack`, which hits every ship but submarines.
    surface: u128,
    /// Sum of `asw`, which hits submarines.
    anti_submarine: u128,
}

/// Sums what a fleet fires; beyond distance `1` only its carriers fire.
fn broadside(fleet: &[Squadron], all_ships_fire: bool) -> Broadside {
    let mut totals = Broadside {
        surface: 0,
        anti_submarine: 0,
    };
    for ship in fleet.iter().flat_map(|squadron| &squadron.ships) {
        if all_ships_fire || ship.stats.ship_class == NavalShipClass::Carrier {
            totals.surface += attack_weight(ship.stats.surface_attack, ship.hp_bps, ship.veterancy);
            totals.anti_submarine += attack_weight(ship.stats.asw, ship.hp_bps, ship.veterancy);
        }
    }
    totals
}

/// Sums the durability of a fleet's submarines, or of all its other ships.
fn group_durability(fleet: &[Squadron], submarines: bool) -> u128 {
    fleet
        .iter()
        .flat_map(|squadron| &squadron.ships)
        .filter(|ship| ship.is_submarine() == submarines)
        .map(ShipInBattle::durability)
        .sum()
}

/// Adds to every ship of `fleet` the loss that `incoming` causes to its target group.
fn take_broadside(
    context: &DrawContext,
    phase_id: SimPhaseId,
    fleet: &mut [Squadron],
    incoming: Broadside,
) -> Result<(), NavalAirError> {
    let surface_durability = group_durability(fleet, false);
    let submarine_durability = group_durability(fleet, true);
    for ship in fleet.iter_mut().flat_map(|squadron| &mut squadron.ships) {
        let (attack, durability) = if ship.is_submarine() {
            (incoming.anti_submarine, submarine_durability)
        } else {
            (incoming.surface, surface_durability)
        };
        let fire = Fire {
            attack,
            durability,
            attack_divisor: 1,
        };
        ship.take_fire(context, phase_id, fire)?;
    }
    Ok(())
}

/// Plans one simultaneous naval exchange: both fleets fire from their strength before it.
///
/// # Errors
///
/// Returns `IntegerOverflow` or `SimCoreError` when a total or a draw fails.
pub(crate) fn plan_naval_exchange(
    context: &DrawContext,
    phase_id: SimPhaseId,
    first: &mut [Squadron],
    second: &mut [Squadron],
    all_ships_fire: bool,
) -> Result<(), NavalAirError> {
    let first_broadside = broadside(first, all_ships_fire);
    let second_broadside = broadside(second, all_ships_fire);
    take_broadside(context, phase_id, first, second_broadside)?;
    take_broadside(context, phase_id, second, first_broadside)
}

/// Returns the anti-aircraft attack of a fleet at its current strength.
pub(crate) fn anti_air_weight(fleet: &[Squadron]) -> u128 {
    fleet
        .iter()
        .flat_map(|squadron| &squadron.ships)
        .map(|ship| attack_weight(ship.stats.anti_air, ship.hp_bps, ship.veterancy))
        .sum()
}

/// Plans an air strike that hits every ship of `fleet` as one group.
///
/// # Errors
///
/// Returns `IntegerOverflow` or `SimCoreError` when a total or a draw fails.
pub(crate) fn plan_air_strike(
    context: &DrawContext,
    phase_id: SimPhaseId,
    fleet: &mut [Squadron],
    attack: u128,
    attack_divisor: u128,
) -> Result<(), NavalAirError> {
    let durability = fleet
        .iter()
        .flat_map(|squadron| &squadron.ships)
        .map(ShipInBattle::durability)
        .sum();
    for ship in fleet.iter_mut().flat_map(|squadron| &mut squadron.ships) {
        let fire = Fire {
            attack,
            durability,
            attack_divisor,
        };
        ship.take_fire(context, phase_id, fire)?;
    }
    Ok(())
}

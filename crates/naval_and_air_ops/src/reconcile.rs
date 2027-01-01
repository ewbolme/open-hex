//! Ships and air wings at a captured port or airfield: who stays, who flees and who is lost
//! (design section 2.9).

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use fog_of_war::{AnnotatedDomainEvent, EventAttribution};
use sim_core::{
    AirWingId, DiplomaticStatusView, DomainEvent, HexCoord, HexId, MajorPowerId, NationId, ShipId,
    SideId, VeterancyXp, WorldState, can_share_friendly_access,
};

use crate::FACILITY_EVACUATION_LOSS_BPS;
use crate::diplomacy::controlling_power;
use crate::error::{NavalAirError, map_sim_error};
use crate::evacuation::{nearest_airfield, nearest_port_by_sea};
use crate::facts_world::hex_owner;
use crate::sides::side_id_of_nation;
use crate::types::NavalAirOutcome;

/// What happens to one ship or wing at the captured base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    /// It may stay.
    Stays,
    /// It flees to the given hex and arrives with the given strength.
    Flees(HexId, u16),
    /// It is destroyed.
    Lost,
}

/// A ship or wing as reconciliation sees it.
struct Resident<'world> {
    /// Nation that owns it.
    owner_nation: &'world NationId,
    /// Hit points or strength before the capture.
    strength_bps: u16,
}

/// Returns the refuge found earlier for `key`, or runs `search` and keeps its result. Planning never
/// changes the world and a refuge has no capacity, so an equal key always finds the same refuge.
fn refuge_for<Key: Ord>(
    known_refuges: &mut BTreeMap<Key, Option<HexId>>,
    key: Key,
    search: impl FnOnce() -> Result<Option<HexId>, NavalAirError>,
) -> Result<Option<HexId>, NavalAirError> {
    match known_refuges.entry(key) {
        Entry::Occupied(known) => Ok(*known.get()),
        Entry::Vacant(unknown) => Ok(*unknown.insert(search()?)),
    }
}

/// Decides the fate of one resident; `find_refuge` looks for its destination.
fn fate_of(
    world: &WorldState,
    new_owner: &NationId,
    resident: &Resident<'_>,
    find_refuge: impl FnOnce(&MajorPowerId) -> Result<Option<HexId>, NavalAirError>,
) -> Result<Fate, NavalAirError> {
    let has_capitulated = world
        .nation_diplomatic_status(resident.owner_nation)
        .is_none_or(|status| status.capitulated);
    if has_capitulated {
        return Ok(Fate::Lost);
    }
    let Some(power) = controlling_power(world, resident.owner_nation) else {
        return Ok(Fate::Lost);
    };
    // An unreadable relation is an internal fault: guessing "not friendly" would evacuate a base.
    if can_share_friendly_access(world, &power, new_owner).map_err(map_sim_error)? {
        return Ok(Fate::Stays);
    }
    let strength_left = resident
        .strength_bps
        .saturating_sub(FACILITY_EVACUATION_LOSS_BPS);
    match find_refuge(&power)? {
        Some(refuge) if strength_left > 0 => Ok(Fate::Flees(refuge, strength_left)),
        Some(_) | None => Ok(Fate::Lost),
    }
}

/// The ships and wings of one side that left or were lost.
#[derive(Debug, Clone, Default)]
struct SideLosses {
    /// Ships that fled to a friendly port.
    relocated_ships: Vec<ShipId>,
    /// Ships that were destroyed.
    destroyed_ships: Vec<ShipId>,
    /// Wings that fled to a friendly airfield.
    relocated_air_wings: Vec<AirWingId>,
    /// Wings that were destroyed.
    destroyed_air_wings: Vec<AirWingId>,
}

/// The planned fates of everything at the base.
#[derive(Debug, Default)]
struct Evacuation {
    /// Ships that do not stay, with their fate and experience, in identifier order.
    ships: Vec<(ShipId, Fate, VeterancyXp)>,
    /// Wings that do not stay, with their fate, experience and readiness, in identifier order.
    wings: Vec<(AirWingId, Fate, VeterancyXp, bool)>,
    /// What each side lost or moved.
    by_side: BTreeMap<SideId, SideLosses>,
}

impl Evacuation {
    /// Adds a ship or wing to what its owner's side is told: `lists` picks that side's relocated
    /// and destroyed lists, and the fate picks between them.
    ///
    /// # Errors
    ///
    /// Returns `SimCoreError` when the owner's side is unknown.
    fn record<Identifier: Clone>(
        &mut self,
        world: &WorldState,
        owner: &NationId,
        fate: Fate,
        identifier: &Identifier,
        lists: fn(&mut SideLosses) -> (&mut Vec<Identifier>, &mut Vec<Identifier>),
    ) -> Result<(), NavalAirError> {
        let side_id = side_id_of_nation(world, owner)?;
        let (relocated, destroyed) = lists(self.by_side.entry(side_id).or_default());
        match fate {
            Fate::Flees(..) => relocated.push(identifier.clone()),
            Fate::Lost => destroyed.push(identifier.clone()),
            Fate::Stays => {}
        }
        Ok(())
    }
}

impl Evacuation {
    /// Decides the fate of every ship docked at `hex`.
    fn plan_ships(
        &mut self,
        world: &WorldState,
        hex: HexId,
        new_owner: &NationId,
    ) -> Result<(), NavalAirError> {
        let mut port_by_power = BTreeMap::new();
        for (ship_id, ship) in &world.entities().port_ships {
            if ship.port_hex != hex {
                continue;
            }
            let resident = Resident {
                owner_nation: &ship.owner_nation,
                strength_bps: ship.hp_bps,
            };
            let fate = fate_of(world, new_owner, &resident, |power| {
                refuge_for(&mut port_by_power, power.clone(), || {
                    nearest_port_by_sea(world, power, hex)
                })
            })?;
            if fate != Fate::Stays {
                self.ships.push((ship_id.clone(), fate, ship.veterancy));
                self.record(world, &ship.owner_nation, fate, ship_id, |losses| {
                    (&mut losses.relocated_ships, &mut losses.destroyed_ships)
                })?;
            }
        }
        Ok(())
    }

    /// Decides the fate of every wing stationed at `hex`.
    fn plan_wings(
        &mut self,
        world: &WorldState,
        hex: HexId,
        new_owner: &NationId,
    ) -> Result<(), NavalAirError> {
        let mut airfield_by_power_and_range = BTreeMap::new();
        for (air_wing_id, wing) in &world.entities().air_wings {
            if wing.airfield_hex != hex {
                continue;
            }
            let resident = Resident {
                owner_nation: &wing.owner_nation,
                strength_bps: wing.strength_bps,
            };
            let range_hexes = world
                .static_scenario()
                .effective_air_stats(&wing.unit_type_id, wing.refit_tier)
                .map_err(map_sim_error)?
                .range_hexes;
            let fate = fate_of(world, new_owner, &resident, |power| {
                let key = (power.clone(), range_hexes);
                refuge_for(&mut airfield_by_power_and_range, key, || {
                    nearest_airfield(world, power, hex, range_hexes)
                })
            })?;
            if fate != Fate::Stays {
                self.wings
                    .push((air_wing_id.clone(), fate, wing.veterancy, wing.has_acted));
                self.record(world, &wing.owner_nation, fate, air_wing_id, |losses| {
                    (
                        &mut losses.relocated_air_wings,
                        &mut losses.destroyed_air_wings,
                    )
                })?;
            }
        }
        Ok(())
    }
}

/// Moves or removes the ships and wings of a planned evacuation.
fn commit_evacuation(world: &mut WorldState, evacuation: &Evacuation) -> Result<(), NavalAirError> {
    for (ship_id, fate, veterancy) in &evacuation.ships {
        if let Fate::Flees(refuge, hp_bps) = fate {
            world
                .relocate_port_ship(ship_id, *refuge)
                .map_err(map_sim_error)?;
            world
                .set_port_ship_hp_and_xp(ship_id, *hp_bps, *veterancy, None)
                .map_err(map_sim_error)?;
        } else {
            world.remove_port_ship(ship_id).map_err(map_sim_error)?;
        }
    }
    for (air_wing_id, fate, veterancy, has_acted) in &evacuation.wings {
        if let Fate::Flees(refuge, strength_bps) = fate {
            world
                .set_air_wing_directive(air_wing_id, None, *has_acted)
                .map_err(map_sim_error)?;
            world
                .rebase_air_wing(air_wing_id, *refuge, *has_acted)
                .map_err(map_sim_error)?;
            world
                .set_air_wing_strength_and_xp(air_wing_id, *strength_bps, *veterancy, None, None)
                .map_err(map_sim_error)?;
        } else {
            world.destroy_air_wing(air_wing_id).map_err(map_sim_error)?;
        }
    }
    Ok(())
}

/// Builds the event that tells `side_id` what it lost or moved.
fn side_event(hex: HexCoord, side_id: SideId, losses: SideLosses) -> AnnotatedDomainEvent {
    AnnotatedDomainEvent {
        event: DomainEvent::FacilityReconciled {
            hex,
            relocated_ships: losses.relocated_ships,
            destroyed_ships: losses.destroyed_ships,
            relocated_air_wings: losses.relocated_air_wings,
            destroyed_air_wings: losses.destroyed_air_wings,
        },
        attribution: EventAttribution {
            former_facility_owner_side: Some(side_id),
            moving_entity_side: None,
            contacted_entity_side: None,
        },
    }
}

/// Relocates or destroys the ships and wings that may not stay at `hex` now that `new_owner`
/// holds it. A call for an owner that no longer holds the hex changes nothing.
///
/// The caller has checked that `hex` is a land hex on the map.
///
/// # Errors
///
/// Returns `SimCoreError` when a hex cannot be read or a mutator rejects a write.
pub(crate) fn reconcile_facility(
    world: &mut WorldState,
    hex: HexId,
    new_owner: &NationId,
) -> Result<NavalAirOutcome, NavalAirError> {
    if hex_owner(world, hex).as_ref() != Some(new_owner) {
        return Ok(NavalAirOutcome::default());
    }
    let mut evacuation = Evacuation::default();
    evacuation.plan_ships(world, hex, new_owner)?;
    evacuation.plan_wings(world, hex, new_owner)?;
    let coordinate = world.hex_coord(hex).map_err(map_sim_error)?;
    commit_evacuation(world, &evacuation)?;
    let events = evacuation
        .by_side
        .into_iter()
        .map(|(side_id, losses)| side_event(coordinate, side_id, losses))
        .collect();
    Ok(NavalAirOutcome {
        events,
        combat_reports: Vec::new(),
    })
}

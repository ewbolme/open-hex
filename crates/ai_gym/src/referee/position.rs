//! Figures of a power that depend on where its forces stand (design §1.4, §2.3.1).

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    AirWingState, GroundUnitLocation, GroundUnitState, HexCoord, HexId, MajorPowerId, NationId,
    PlayableSide, UnitId, WorldState, hex_distance, odd_q_neighbors,
};

use super::allegiance::{Allegiances, owner_index, side_of_power};
use crate::sides::opposing_side;

/// Distance to an enemy ground unit from which a unit counts as away from the front.
const REAR_DISTANCE_HEXES: u32 = 9;

/// Counts of the forces that a power controls.
pub(super) struct ForceCounts {
    /// Ground units, those at sea included.
    pub(super) ground_units: u32,
    /// Air wings.
    pub(super) air_wings: u32,
    /// Air wings of a type that is meant for ground support.
    pub(super) ground_attack_air_wings: u32,
    /// Ships in port and at sea, one by one.
    pub(super) ships: u32,
}

/// Reads the position of one power in one world.
pub(super) struct PowerPosition<'world> {
    /// The world.
    world: &'world WorldState,
    /// Controllers of all nations.
    allegiances: Allegiances<'world>,
    /// The power.
    power: &'world MajorPowerId,
    /// For each nation of the nation table, whether the power is at war with it.
    is_enemy_nation: Vec<bool>,
}

/// Counts an iterator in the width that the record uses.
fn count(items: impl Iterator) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}

/// Returns the hex that `unit` stands on, or `None` at sea.
fn land_hex(unit: &GroundUnitState) -> Option<HexId> {
    match &unit.location {
        GroundUnitLocation::LandHex { hex } => Some(*hex),
        GroundUnitLocation::Embarked { .. } => None,
    }
}

/// Returns the ground strength that each major power controls in `world`.
pub(super) fn ground_strengths(world: &WorldState) -> BTreeMap<MajorPowerId, u64> {
    let allegiances = Allegiances::read(world);
    let mut strengths = BTreeMap::new();
    for unit in world.entities().ground_units.values() {
        if let Some(power) = allegiances.controller(&unit.owner_nation) {
            let strength = strengths.entry(power.clone()).or_insert(0);
            *strength += u64::from(unit.strength_bps);
        }
    }
    strengths
}

impl<'world> PowerPosition<'world> {
    /// Prepares the reads for `power` in `world`.
    pub(super) fn new(world: &'world WorldState, power: &'world MajorPowerId) -> Self {
        let nations = world.static_scenario().nation_table();
        Self {
            world,
            allegiances: Allegiances::read(world),
            power,
            is_enemy_nation: nations
                .iter()
                .map(|nation| world.can_attack_or_raid(power, nation).unwrap_or(false))
                .collect(),
        }
    }

    /// Tells whether there is a nation that the power may attack.
    pub(super) fn is_at_war(&self) -> bool {
        self.is_enemy_nation.contains(&true)
    }

    /// Tells whether the other playable side does not control the power's capital.
    pub(super) fn holds_capital(&self) -> bool {
        let powers = &self.world.diplomacy_weather().major_powers;
        let Some(state) = powers.get(self.power) else {
            return true;
        };
        let holder = self.allegiances.hex_side(state.capital_hex);
        holder.is_none() || holder != self.enemy_side()
    }

    /// Counts the forces that the power controls. An air wing is a ground-attack wing when its
    /// type has at least `min_ground_attack`.
    pub(super) fn force_counts(&self, min_ground_attack: u32) -> ForceCounts {
        let entities = self.world.entities();
        let air_wings = || {
            let wings = entities.air_wings.values();
            wings.filter(|wing| self.controls(&wing.owner_nation))
        };
        let ships_in_port = entities.port_ships.values().map(|ship| &ship.owner_nation);
        let task_forces = entities.task_forces.values();
        let ships_at_sea = task_forces
            .flat_map(|task_force| task_force.ships.values().map(|ship| &ship.owner_nation));
        ForceCounts {
            ground_units: count(self.own_ground_units()),
            air_wings: count(air_wings()),
            ground_attack_air_wings: count(
                air_wings().filter(|wing| self.ground_attack(wing) >= min_ground_attack),
            ),
            ships: count(
                ships_in_port
                    .chain(ships_at_sea)
                    .filter(|owner| self.controls(owner)),
            ),
        }
    }

    /// Counts the ground units that no applied action used, that hold no victory hex and that are
    /// away from every ground unit of the other playable side.
    pub(super) fn rear_idle_ground_units(&self, used_units: &BTreeSet<UnitId>) -> u32 {
        let enemies = self.enemy_unit_positions();
        let is_idle = |(unit_id, unit): &(&UnitId, &GroundUnitState)| {
            let Some(hex) = land_hex(unit) else {
                return false;
            };
            !used_units.contains(*unit_id)
                && !self.is_victory_hex(hex)
                && self.world.hex_coord(hex).is_ok_and(|position| {
                    enemies
                        .iter()
                        .all(|enemy| hex_distance(position, *enemy) >= REAR_DISTANCE_HEXES)
                })
        };
        count(self.own_ground_units().filter(is_idle))
    }

    /// Tells whether a hex of a nation at war with the power lies within `reach` steps over land
    /// of one of its ground units.
    pub(super) fn has_land_contact(&self, reach: u32) -> bool {
        if !self.is_at_war() {
            return false;
        }
        let mut reached = BTreeSet::new();
        let mut frontier: Vec<HexId> = self
            .own_ground_units()
            .filter_map(|(_, unit)| land_hex(unit))
            .filter(|hex| self.is_land(*hex))
            .collect();
        reached.extend(frontier.iter().copied());
        for _ in 0..reach {
            let mut next_frontier = Vec::new();
            for neighbor in frontier.iter().flat_map(|hex| self.land_neighbors(*hex)) {
                if self.is_enemy_hex(neighbor) {
                    return true;
                }
                if reached.insert(neighbor) {
                    next_frontier.push(neighbor);
                }
            }
            if next_frontier.is_empty() {
                break;
            }
            frontier = next_frontier;
        }
        // A unit can itself stand on a hex whose owner is at war with the power.
        reached.into_iter().any(|hex| self.is_enemy_hex(hex))
    }

    /// Returns the playable side that the power fights.
    fn enemy_side(&self) -> Option<PlayableSide> {
        side_of_power(self.world, self.power).map(opposing_side)
    }

    /// Tells whether the power controls `nation`.
    fn controls(&self, nation: &NationId) -> bool {
        self.allegiances.controller(nation) == Some(self.power)
    }

    /// Lists the ground units that the power controls.
    fn own_ground_units(&self) -> impl Iterator<Item = (&UnitId, &GroundUnitState)> {
        let units = self.world.entities().ground_units.iter();
        units.filter(|(_, unit)| self.controls(&unit.owner_nation))
    }

    /// Lists where the ground units of the other playable side stand.
    fn enemy_unit_positions(&self) -> Vec<HexCoord> {
        let Some(enemy_side) = self.enemy_side() else {
            return Vec::new();
        };
        let units = self.world.entities().ground_units.values();
        units
            .filter(|unit| self.allegiances.side(&unit.owner_nation) == Some(enemy_side))
            .filter_map(|unit| self.world.hex_coord(land_hex(unit)?).ok())
            .collect()
    }

    /// Returns the ground-attack value of the type of `wing`.
    fn ground_attack(&self, wing: &AirWingState) -> u32 {
        let types = &self.world.static_scenario().unit_types().air;
        types
            .get(&wing.unit_type_id)
            .map_or(0, |wing_type| u32::from(wing_type.ground_attack))
    }

    /// Tells whether `hex` has victory points.
    fn is_victory_hex(&self, hex: HexId) -> bool {
        let scenario = self.world.static_scenario();
        scenario
            .static_hex(hex)
            .is_ok_and(|static_hex| static_hex.victory_points > 0)
    }

    /// Tells whether `hex` is land.
    fn is_land(&self, hex: HexId) -> bool {
        let scenario = self.world.static_scenario();
        scenario
            .static_hex(hex)
            .is_ok_and(|static_hex| static_hex.terrain.is_land())
    }

    /// Tells whether a nation at war with the power owns `hex`.
    fn is_enemy_hex(&self, hex: HexId) -> bool {
        owner_index(self.world, hex)
            .and_then(|index| self.is_enemy_nation.get(index))
            .copied()
            .unwrap_or(false)
    }

    /// Lists the land hexes beside `hex`.
    fn land_neighbors(&self, hex: HexId) -> Vec<HexId> {
        let scenario = self.world.static_scenario();
        let Ok(coordinate) = scenario.hex_coord(hex) else {
            return Vec::new();
        };
        odd_q_neighbors(coordinate, scenario.map_width(), scenario.map_height())
            .filter_map(|(_, neighbor)| scenario.hex_id(neighbor).ok())
            .filter(|neighbor| self.is_land(*neighbor))
            .collect()
    }
}

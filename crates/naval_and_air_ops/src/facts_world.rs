//! [`RuleFacts`] answered from the live world, for direct engine calls.

use fog_of_war::derive_side_visibility;
use sim_core::{
    AirWingId, CommandNodeId, CommandNodeState, DiplomaticStatusView, GroundUnitLocation, HexId,
    MajorPowerId, NationDiplomaticStatus, NationId, ShipId, SideId, StaticScenario, TaskForceId,
    UnitId, WeatherState, WeatherZoneId, WorldState,
};

use crate::diplomacy::{is_active_nation, side_id_of, side_of_nation};
use crate::facts::{
    AirWingFacts, GroundUnitFacts, PortShipFacts, RuleFacts, ShipFacts, TaskForceFacts, UnitPlace,
};

/// The live world, narrowed to what the active side's own view would list.
pub(crate) struct WorldFacts<'world> {
    /// Live world state.
    world: &'world WorldState,
    /// Side of the active power, or `None` when the scenario does not declare it.
    active_side_id: Option<SideId>,
}

impl<'world> WorldFacts<'world> {
    /// Wraps the live world for the side whose turn it is.
    pub(crate) fn new(world: &'world WorldState) -> Self {
        Self {
            world,
            active_side_id: side_id_of(world.static_scenario(), world.active_side()),
        }
    }

    /// Returns `true` when `owner` is an active nation of the active side: the test by which
    /// the side's own view lists a force.
    fn is_own_side(&self, owner: &NationId) -> bool {
        self.active_side_id.is_some()
            && is_active_nation(self.world, owner)
            && side_of_nation(self.world, owner) == self.active_side_id
    }
}

impl DiplomaticStatusView for WorldFacts<'_> {
    /// Returns the diplomatic status of `nation`.
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.world.nation_diplomatic_status(nation)
    }
}

impl RuleFacts for WorldFacts<'_> {
    /// Returns the immutable scenario.
    fn scenario(&self) -> &StaticScenario {
        self.world.static_scenario()
    }

    /// Returns the power whose turn it is.
    fn active_power(&self) -> &MajorPowerId {
        self.world.active_power()
    }

    /// Returns the fuel in the active power's stockpile.
    fn active_power_fuel(&self) -> Option<i64> {
        let stockpiles = &self.world.economy().stockpiles;
        stockpiles
            .get(self.world.active_power())
            .map(|stockpile| stockpile.fuel)
    }

    /// Returns the weather in `zone`.
    fn weather_state(&self, zone: &WeatherZoneId) -> Option<WeatherState> {
        self.world
            .diplomacy_weather()
            .weather_zones
            .get(zone)
            .copied()
    }

    /// Returns the nation that owns `hex`.
    fn hex_owner(&self, hex: HexId) -> Option<NationId> {
        hex_owner(self.world, hex)
    }

    /// Returns a Task Force that the active side's own view lists.
    fn task_force(&self, task_force_id: &TaskForceId) -> Option<TaskForceFacts> {
        let task_force = self.world.entities().task_forces.get(task_force_id)?;
        if !self.is_own_side(&task_force.owner_nation) {
            return None;
        }
        let ships = task_force.ships.values().map(|ship| ShipFacts {
            owner_nation: ship.owner_nation.clone(),
            unit_type_id: ship.unit_type_id.clone(),
            refit_tier: ship.refit_tier,
        });
        Some(TaskForceFacts {
            owner_nation: task_force.owner_nation.clone(),
            sea_hex: self.world.hex_coord(task_force.sea_hex).ok()?,
            ships: ships.collect(),
            embarked_ground_units: task_force.embarked_ground_units.clone(),
            movement_points_remaining: task_force.movement_points_remaining,
            has_acted: task_force.has_acted,
        })
    }

    /// Returns a docked ship that the active side's own view lists.
    fn port_ship(&self, ship_id: &ShipId) -> Option<PortShipFacts> {
        let ship = self.world.entities().port_ships.get(ship_id)?;
        if !self.is_own_side(&ship.owner_nation) {
            return None;
        }
        Some(PortShipFacts {
            ship: ShipFacts {
                owner_nation: ship.owner_nation.clone(),
                unit_type_id: ship.unit_type_id.clone(),
                refit_tier: ship.refit_tier,
            },
            port_hex: self.world.hex_coord(ship.port_hex).ok()?,
        })
    }

    /// Returns an air wing that the active side's own view lists.
    fn air_wing(&self, air_wing_id: &AirWingId) -> Option<AirWingFacts> {
        let wing = self.world.entities().air_wings.get(air_wing_id)?;
        if !self.is_own_side(&wing.owner_nation) {
            return None;
        }
        Some(AirWingFacts {
            owner_nation: wing.owner_nation.clone(),
            unit_type_id: wing.unit_type_id.clone(),
            refit_tier: wing.refit_tier,
            airfield_hex: self.world.hex_coord(wing.airfield_hex).ok()?,
            has_acted: wing.has_acted,
        })
    }

    /// Returns a ground unit that the active side's own view lists.
    fn ground_unit(&self, unit_id: &UnitId) -> Option<GroundUnitFacts> {
        let unit = self.world.entities().ground_units.get(unit_id)?;
        if !self.is_own_side(&unit.owner_nation) {
            return None;
        }
        let place = match &unit.location {
            GroundUnitLocation::LandHex { hex } => {
                UnitPlace::Ashore(self.world.hex_coord(*hex).ok()?)
            }
            GroundUnitLocation::Embarked { task_force_id } => {
                UnitPlace::Aboard(task_force_id.clone())
            }
        };
        Some(GroundUnitFacts {
            owner_nation: unit.owner_nation.clone(),
            unit_type_id: unit.unit_type_id.clone(),
            refit_tier: unit.refit_tier,
            place,
            has_acted: unit.has_acted,
        })
    }

    /// Returns a command node of the active side.
    fn command_node(&self, command_node_id: &CommandNodeId) -> Option<CommandNodeState> {
        let node = self.world.entities().command_nodes.get(command_node_id)?;
        let owner = NationId::Major {
            id: node.major_power_id.clone(),
        };
        self.is_own_side(&owner).then(|| node.clone())
    }

    /// Returns the owner of a ground unit on `hex` that the active side can see.
    fn seen_ground_unit_owner_at(&self, hex: HexId) -> Option<NationId> {
        let unit_id = self.world.ground_unit_at(hex)?;
        let owner = &self
            .world
            .entities()
            .ground_units
            .get(unit_id)?
            .owner_nation;
        if !is_active_nation(self.world, owner) {
            // No view lists a unit of a non-active nation, so the rules must not see it either.
            return None;
        }
        if self.is_own_side(owner) {
            return Some(owner.clone());
        }
        // A failed visibility lookup reads as "seen", which makes the landing rules refuse.
        let is_seen = derive_side_visibility(self.world, self.active_side_id.as_ref()?)
            .map_or(true, |visibility| visibility.is_visible(hex));
        is_seen.then(|| owner.clone())
    }
}

/// Returns the nation that owns `hex` in the live world, if any.
pub(crate) fn hex_owner(world: &WorldState, hex: HexId) -> Option<NationId> {
    let owner_slot = world.hex_dynamic(hex).ok()?.owner?;
    world.nation_for_slot(owner_slot).ok().cloned()
}

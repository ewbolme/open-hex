//! [`RuleFacts`] answered from the active side's `ValidationView`.

use fog_of_war::{DetailedShipView, GroundUnitLocationView, ValidationView};
use sim_core::{
    AirWingId, CommandNodeId, CommandNodeState, DiplomaticStatusView, HexId, MajorPowerId,
    NationDiplomaticStatus, NationId, ShipId, StaticScenario, TaskForceId, UnitId, WeatherState,
    WeatherZoneId,
};

use crate::facts::{
    AirWingFacts, GroundUnitFacts, PortShipFacts, RuleFacts, ShipFacts, TaskForceFacts, UnitPlace,
};

/// The active side's view together with the scenario it plays on.
pub(crate) struct ViewFacts<'view, 'backing> {
    /// Fog-of-War-safe view of the active side.
    view: &'view ValidationView<'backing>,
    /// Immutable scenario.
    scenario: &'view StaticScenario,
}

impl<'view, 'backing> ViewFacts<'view, 'backing> {
    /// Pairs a validation view with its scenario.
    pub(crate) const fn new(
        view: &'view ValidationView<'backing>,
        scenario: &'view StaticScenario,
    ) -> Self {
        Self { view, scenario }
    }
}

/// Copies the rule-relevant fields of a ship in a Task Force view.
fn ship_facts(ship: &DetailedShipView) -> ShipFacts {
    ShipFacts {
        owner_nation: ship.owner_nation.clone(),
        unit_type_id: ship.unit_type_id.clone(),
        refit_tier: ship.refit_tier,
    }
}

impl DiplomaticStatusView for ViewFacts<'_, '_> {
    /// Returns the diplomatic status of `nation`.
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.view.nation_diplomatic_status(nation)
    }
}

impl RuleFacts for ViewFacts<'_, '_> {
    /// Returns the immutable scenario.
    fn scenario(&self) -> &StaticScenario {
        self.scenario
    }

    /// Returns the power whose turn it is.
    fn active_power(&self) -> &MajorPowerId {
        self.view.active_power()
    }

    /// Returns the fuel in the active power's stockpile.
    fn active_power_fuel(&self) -> Option<i64> {
        self.view.fuel(self.view.active_power())
    }

    /// Returns the weather in `zone`.
    fn weather_state(&self, zone: &WeatherZoneId) -> Option<WeatherState> {
        self.view.weather_state(zone)
    }

    /// Returns the nation that owns `hex`.
    fn hex_owner(&self, hex: HexId) -> Option<NationId> {
        self.view.hex_owner(hex).cloned()
    }

    /// Returns a Task Force that the active side's own view lists.
    fn task_force(&self, task_force_id: &TaskForceId) -> Option<TaskForceFacts> {
        let task_force = self.view.friendly_task_force(task_force_id)?;
        Some(TaskForceFacts {
            owner_nation: task_force.owner_nation,
            sea_hex: task_force.sea_hex,
            ships: task_force.ships.iter().map(ship_facts).collect(),
            embarked_ground_units: task_force.embarked_ground_units,
            movement_points_remaining: task_force.movement_points_remaining,
            has_acted: task_force.has_acted,
        })
    }

    /// Returns a docked ship that the active side's own view lists.
    fn port_ship(&self, ship_id: &ShipId) -> Option<PortShipFacts> {
        let ship = self.view.friendly_port_ship(ship_id)?;
        Some(PortShipFacts {
            ship: ShipFacts {
                owner_nation: ship.owner_nation,
                unit_type_id: ship.unit_type_id,
                refit_tier: ship.refit_tier,
            },
            port_hex: ship.port_hex,
        })
    }

    /// Returns an air wing that the active side's own view lists.
    fn air_wing(&self, air_wing_id: &AirWingId) -> Option<AirWingFacts> {
        let wing = self.view.friendly_air_wing(air_wing_id)?;
        Some(AirWingFacts {
            owner_nation: wing.owner_nation,
            unit_type_id: wing.unit_type_id,
            refit_tier: wing.refit_tier,
            airfield_hex: wing.airfield_hex,
            has_acted: wing.has_acted,
        })
    }

    /// Returns a ground unit that the active side's own view lists.
    fn ground_unit(&self, unit_id: &UnitId) -> Option<GroundUnitFacts> {
        let unit = self.view.friendly_ground_unit(unit_id)?;
        let place = match unit.location {
            GroundUnitLocationView::LandHex { coord } => UnitPlace::Ashore(coord),
            GroundUnitLocationView::Embarked { task_force_id } => UnitPlace::Aboard(task_force_id),
        };
        Some(GroundUnitFacts {
            owner_nation: unit.owner_nation,
            unit_type_id: unit.unit_type_id,
            refit_tier: unit.refit_tier,
            place,
            has_acted: unit.has_acted,
        })
    }

    /// Returns a command node of the active side.
    fn command_node(&self, command_node_id: &CommandNodeId) -> Option<CommandNodeState> {
        self.view.friendly_command_node(command_node_id).cloned()
    }

    /// Returns the owner of a ground unit on `hex` that the active side can see.
    fn seen_ground_unit_owner_at(&self, hex: HexId) -> Option<NationId> {
        self.view
            .friendly_ground_unit_at(hex)
            .map(|unit| unit.owner_nation)
            .or_else(|| {
                self.view
                    .spotted_ground_unit_at(hex)
                    .map(|unit| unit.owner_nation)
            })
    }
}

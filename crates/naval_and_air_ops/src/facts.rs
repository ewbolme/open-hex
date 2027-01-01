//! Read access that the action rules need.
//!
//! The rules of design section 2.3.2 are written once against [`RuleFacts`]. The validator
//! answers from the player's `ValidationView`, and a direct engine call answers from the live
//! world, so both apply the same non-hidden rules.

use std::collections::BTreeSet;

use sim_core::{
    AirWingId, CommandNodeId, CommandNodeState, DiplomaticStatusView, HexCoord, HexId,
    MajorPowerId, NationId, ShipId, StaticScenario, TaskForceId, UnitId, UnitTypeId, WeatherState,
    WeatherZoneId,
};

/// A ship as the rules see it.
#[derive(Debug, Clone)]
pub(crate) struct ShipFacts {
    /// Nation that owns the ship.
    pub owner_nation: NationId,
    /// Ship type, for its effective stats.
    pub unit_type_id: UnitTypeId,
    /// Refit tier that selects the effective stats.
    pub refit_tier: u8,
}

/// A docked ship as the rules see it.
#[derive(Debug, Clone)]
pub(crate) struct PortShipFacts {
    /// The ship itself.
    pub ship: ShipFacts,
    /// Port the ship is docked at.
    pub port_hex: HexCoord,
}

/// A Task Force of the active side as the rules see it.
#[derive(Debug, Clone)]
pub(crate) struct TaskForceFacts {
    /// Nation that owns the Task Force.
    pub owner_nation: NationId,
    /// Sea hex the Task Force is in.
    pub sea_hex: HexCoord,
    /// Its ships in identifier order.
    pub ships: Vec<ShipFacts>,
    /// Ground units aboard.
    pub embarked_ground_units: BTreeSet<UnitId>,
    /// Movement points left this turn.
    pub movement_points_remaining: u8,
    /// Whether the Task Force has used its action this turn.
    pub has_acted: bool,
}

/// An air wing of the active side as the rules see it.
#[derive(Debug, Clone)]
pub(crate) struct AirWingFacts {
    /// Nation that owns the wing.
    pub owner_nation: NationId,
    /// Wing type, for its effective stats.
    pub unit_type_id: UnitTypeId,
    /// Refit tier that selects the effective stats.
    pub refit_tier: u8,
    /// Airfield the wing is stationed at.
    pub airfield_hex: HexCoord,
    /// Whether the wing has used its action this turn.
    pub has_acted: bool,
}

/// Where a ground unit is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnitPlace {
    /// Ashore on this land hex.
    Ashore(HexCoord),
    /// Aboard this Task Force.
    Aboard(TaskForceId),
}

/// A ground unit of the active side as the rules see it.
#[derive(Debug, Clone)]
pub(crate) struct GroundUnitFacts {
    /// Nation that owns the unit.
    pub owner_nation: NationId,
    /// Unit type, for its effective stats.
    pub unit_type_id: UnitTypeId,
    /// Refit tier that selects the effective stats.
    pub refit_tier: u8,
    /// Where the unit is.
    pub place: UnitPlace,
    /// Whether the unit has used its action this turn.
    pub has_acted: bool,
}

/// What the active side may know when an action is checked.
///
/// Every lookup of a force returns `None` unless the force belongs to the active side, so a rule
/// can never depend on a hidden enemy.
pub(crate) trait RuleFacts: DiplomaticStatusView + Sized {
    /// Returns the immutable scenario.
    fn scenario(&self) -> &StaticScenario;

    /// Returns the major power whose turn it is.
    fn active_power(&self) -> &MajorPowerId;

    /// Returns the fuel stockpile of the active power.
    fn active_power_fuel(&self) -> Option<i64>;

    /// Returns the current weather of a zone.
    fn weather_state(&self, zone: &WeatherZoneId) -> Option<WeatherState>;

    /// Returns the nation that owns a hex.
    fn hex_owner(&self, hex: HexId) -> Option<NationId>;

    /// Returns a Task Force of the active side.
    fn task_force(&self, task_force_id: &TaskForceId) -> Option<TaskForceFacts>;

    /// Returns a docked ship of the active side.
    fn port_ship(&self, ship_id: &ShipId) -> Option<PortShipFacts>;

    /// Returns an air wing of the active side.
    fn air_wing(&self, air_wing_id: &AirWingId) -> Option<AirWingFacts>;

    /// Returns a ground unit of the active side.
    fn ground_unit(&self, unit_id: &UnitId) -> Option<GroundUnitFacts>;

    /// Returns a command node of the active side.
    fn command_node(&self, command_node_id: &CommandNodeId) -> Option<CommandNodeState>;

    /// Returns the owner of a ground unit that the active side can see on `hex`.
    fn seen_ground_unit_owner_at(&self, hex: HexId) -> Option<NationId>;

    /// Returns the weather at `hex`, or `None` when its zone has no recorded state.
    fn weather_at(&self, hex: HexId) -> Option<WeatherState> {
        let scenario = self.scenario();
        let weather_zone_slot = scenario.static_hex(hex).ok()?.weather_zone;
        let zone = scenario.weather_zone_for_slot(weather_zone_slot).ok()?;
        self.weather_state(zone)
    }
}

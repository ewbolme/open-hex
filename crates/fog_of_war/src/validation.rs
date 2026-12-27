//! Zero-clone read-only action validation harness, [`TurnExecutionStage`], [`ValidationView`],
//! [`DomainActionValidator`], and [`CompositeActionValidator`] (`CINV-4`, `REV-004`).

use std::fmt;

use serde::{Deserialize, Serialize};
use sim_core::{
    AirWingId, AttachmentId, CHUNK_SIZE, ChunkId, CommandNodeId, CommandNodeState, ConvoyRouteId,
    DiplomaticStatusView, EventId, GroundAction, GroundUnitLocation, HexId, MajorPowerId,
    MaterialId, MinorNationId, NationDiplomaticStatus, NationId, PlayableSide, SafeI64, ShipId,
    SideId, StaticScenario, TaskForceId, TechTrackId, TurnAction, UnitId, WeatherState,
    WeatherZoneId, WorldState,
};

use crate::dto::{
    DetailedAirWingView, DetailedGroundUnitView, DetailedPortShipView, DetailedTaskForceView,
    FixedAttachmentView, FowHexView, FowView, MajorPowerPublicView, MinorNationPublicView,
    SpottedGroundUnitView, SpottedTaskForceView, Stage2ValidationView,
};
use crate::error::{FowError, FowErrorCode, ValidationError, ValidationErrorCode};
use crate::projection::{
    project_fow_hex, to_detailed_air_wing, to_detailed_ground_unit, to_detailed_port_ship,
    to_detailed_task_force, to_fixed_attachment_view, to_spotted_ground_unit,
    to_spotted_task_force,
};
use crate::visibility::{
    HexVisibility, SideVisibility, hex_id_to_coord, is_nation_active_on_side,
    is_non_friendly_active_nation, is_power_active_on_side, is_power_on_side,
};

/// Monotonic per-turn execution stage governing visibility freezing and action gating (`REV-004`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TurnExecutionStage {
    /// Initial Stage 1 read-only reporting state at the start of a power's turn.
    TurnStart,
    /// Stage 2 map-frozen strategic orders phase (`Economy`, `Campaign`, `Ground::ReassignCommand`).
    Stage2Strategic,
    /// Stage 3 forward-only live operational execution phase.
    LiveExecution,
}

/// Returns `true` iff `action` is permitted during [`TurnExecutionStage::Stage2Strategic`]
/// (`Economy`, `Campaign`, or `GroundAction::ReassignCommand`).
pub fn is_stage2_permitted_action(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Economy { .. }
            | TurnAction::Campaign { .. }
            | TurnAction::Ground {
                action: GroundAction::ReassignCommand { .. }
            }
    )
}

/// Crate-private backing store for [`ValidationView`].
#[derive(Debug)]
enum ValidationViewBacking<'a> {
    FowView(&'a FowView),
    Live {
        world: &'a WorldState,
        visibility: &'a SideVisibility,
    },
}

/// Crate-sealed, concrete `Sized` read-only allowlist validation facade backed by either
/// `&'a FowView` or a zero-allocation `(&'a WorldState, &'a SideVisibility)` live borrower.
#[derive(Debug)]
pub struct ValidationView<'a> {
    backing: ValidationViewBacking<'a>,
}

impl<'a> ValidationView<'a> {
    /// Wraps a borrowed [`FowView`] into a read-only [`ValidationView`].
    pub fn from_fow_view(view: &'a FowView) -> Self {
        Self {
            backing: ValidationViewBacking::FowView(view),
        }
    }

    /// Wraps a borrowed live `(&WorldState, &SideVisibility)` pair with zero `FowView` allocation.
    pub(crate) fn from_live(world: &'a WorldState, visibility: &'a SideVisibility) -> Self {
        Self {
            backing: ValidationViewBacking::Live { world, visibility },
        }
    }

    /// Returns the viewing faction side identifier.
    pub fn viewing_side(&self) -> &SideId {
        match &self.backing {
            ValidationViewBacking::FowView(view) => &view.viewing_side,
            ValidationViewBacking::Live { visibility, .. } => visibility.side_id(),
        }
    }

    /// Returns the current 1-based campaign turn number.
    pub fn turn(&self) -> u32 {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.turn,
            ValidationViewBacking::Live { world, .. } => world.turn_meta().turn,
        }
    }

    /// Returns the currently active playable side.
    pub fn active_side(&self) -> PlayableSide {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.active_side,
            ValidationViewBacking::Live { world, .. } => world.turn_meta().active_side,
        }
    }

    /// Returns the currently active major power identifier.
    pub fn active_power(&self) -> &MajorPowerId {
        match &self.backing {
            ValidationViewBacking::FowView(view) => &view.active_power,
            ValidationViewBacking::Live { world, .. } => &world.turn_meta().active_power,
        }
    }

    /// Returns the permanent campaign victor, if declared.
    pub fn victor(&self) -> Option<PlayableSide> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.victor,
            ValidationViewBacking::Live { world, .. } => world.turn_meta().victor,
        }
    }

    /// Returns the map width in hex columns.
    pub fn map_width(&self) -> u16 {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.map_width,
            ValidationViewBacking::Live { world, .. } => world.static_scenario().map_width(),
        }
    }

    /// Returns the map height in hex rows.
    pub fn map_height(&self) -> u16 {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.map_height,
            ValidationViewBacking::Live { world, .. } => world.static_scenario().map_height(),
        }
    }

    /// Returns the current live weather state for `zone_id`, if declared.
    pub fn weather_state(&self, zone_id: &WeatherZoneId) -> Option<WeatherState> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.weather_zones.get(zone_id).copied(),
            ValidationViewBacking::Live { world, .. } => world
                .diplomacy_weather()
                .weather_zones
                .get(zone_id)
                .copied(),
        }
    }

    /// Returns the allowlisted diplomatic status view for `power_id`, if declared.
    pub fn major_power_view(&self, power_id: &MajorPowerId) -> Option<MajorPowerPublicView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.diplomacy.major_powers.get(power_id).cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let state = world.diplomacy_weather().major_powers.get(power_id)?;
                let capital_hex = world.static_scenario().hex_coord(state.capital_hex).ok()?;
                let include_private = &state.side_id == visibility.side_id();
                Some(MajorPowerPublicView {
                    side_id: state.side_id.clone(),
                    belligerent: state.belligerent,
                    capitulated: state.capitulated,
                    capital_hex,
                    morale_bps: include_private.then_some(state.morale_bps),
                    mobilization_bps: include_private.then_some(state.mobilization_bps),
                })
            }
        }
    }

    /// Returns the allowlisted diplomatic status view for `minor_id`, if declared.
    pub fn minor_nation_view(&self, minor_id: &MinorNationId) -> Option<MinorNationPublicView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.diplomacy.minor_nations.get(minor_id).cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let minor = world.diplomacy_weather().minor_nations.get(minor_id)?;
                let capital_hex = world.static_scenario().hex_coord(minor.capital_hex).ok()?;
                let include_private = &minor.side_id == visibility.side_id();
                Some(MinorNationPublicView {
                    side_id: minor.side_id.clone(),
                    controlling_major_power: minor.controlling_major_power.clone(),
                    default_command_node_id: if include_private {
                        minor.default_command_node_id.clone()
                    } else {
                        None
                    },
                    belligerent: minor.belligerent,
                    capitulated: minor.capitulated,
                    spawned: minor.spawned,
                    alignment: minor.alignment,
                    capital_hex,
                    morale_bps: include_private.then_some(minor.morale_bps),
                    mobilization_bps: include_private.then_some(minor.mobilization_bps),
                })
            }
        }
    }

    /// Returns the owning major power for a pending own-side decision `event_id`, if any.
    pub fn pending_decision_owner(&self, event_id: &EventId) -> Option<&MajorPowerId> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.diplomacy.pending_decisions.get(event_id),
            ValidationViewBacking::Live { world, visibility } => {
                let power_id = world.diplomacy_weather().pending_decisions.get(event_id)?;
                is_power_on_side(world, power_id, visibility.side_id()).then_some(power_id)
            }
        }
    }

    /// Returns own-side `available_ic` for `power`, or `None` if not on the viewing side.
    pub fn available_ic(&self, power: &MajorPowerId) -> Option<i64> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view
                .economy
                .stockpiles
                .get(power)
                .map(|stockpile| stockpile.available_ic.get()),
            ValidationViewBacking::Live { world, visibility } => {
                if !is_power_on_side(world, power, visibility.side_id()) {
                    return None;
                }
                world
                    .economy()
                    .stockpiles
                    .get(power)
                    .map(|stockpile| stockpile.available_ic)
            }
        }
    }

    /// Returns own-side `fuel` stockpile for `power`, or `None` if not on the viewing side.
    pub fn fuel(&self, power: &MajorPowerId) -> Option<i64> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view
                .economy
                .stockpiles
                .get(power)
                .map(|stockpile| stockpile.fuel.get()),
            ValidationViewBacking::Live { world, visibility } => {
                if !is_power_on_side(world, power, visibility.side_id()) {
                    return None;
                }
                world
                    .economy()
                    .stockpiles
                    .get(power)
                    .map(|stockpile| stockpile.fuel)
            }
        }
    }

    /// Returns own-side `manpower` reserve for `power`, or `None` if not on the viewing side.
    pub fn manpower(&self, power: &MajorPowerId) -> Option<i64> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view
                .economy
                .stockpiles
                .get(power)
                .map(|stockpile| stockpile.manpower.get()),
            ValidationViewBacking::Live { world, visibility } => {
                if !is_power_on_side(world, power, visibility.side_id()) {
                    return None;
                }
                world
                    .economy()
                    .stockpiles
                    .get(power)
                    .map(|stockpile| stockpile.manpower)
            }
        }
    }

    /// Returns own-side stockpile amount of `material_id` for `power` (`Some(0)` if absent), or
    /// `None` if `power` is not on the viewing side.
    pub fn material_amount(&self, power: &MajorPowerId, material_id: &MaterialId) -> Option<i64> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                let stockpile = view.economy.stockpiles.get(power)?;
                Some(
                    stockpile
                        .materials
                        .get(material_id)
                        .copied()
                        .map_or(0, SafeI64::get),
                )
            }
            ValidationViewBacking::Live { world, visibility } => {
                if !is_power_on_side(world, power, visibility.side_id()) {
                    return None;
                }
                let stockpile = world.economy().stockpiles.get(power)?;
                Some(stockpile.materials.get(material_id).copied().unwrap_or(0))
            }
        }
    }

    /// Returns own-side unlocked hardware tech tier for `(power, track)` (`Some(0)` if none), or
    /// `None` if `power` is not on the viewing side.
    pub fn unlocked_tech_tier(&self, power: &MajorPowerId, track: &TechTrackId) -> Option<u8> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                if !view.economy.stockpiles.contains_key(power) {
                    return None;
                }
                Some(
                    view.economy
                        .unlocked_tech_tier
                        .get(power)
                        .and_then(|tracks| tracks.get(track).copied())
                        .unwrap_or(0),
                )
            }
            ValidationViewBacking::Live { world, visibility } => {
                if !is_power_on_side(world, power, visibility.side_id()) {
                    return None;
                }
                Some(
                    world
                        .economy()
                        .unlocked_tech_tier
                        .get(power)
                        .and_then(|tracks| tracks.get(track).copied())
                        .unwrap_or(0),
                )
            }
        }
    }

    /// Returns own-side accumulated research IC progress for `(power, track)` (`Some(0)` if none),
    /// or `None` if `power` is not on the viewing side.
    pub fn tech_progress_ic(&self, power: &MajorPowerId, track: &TechTrackId) -> Option<i64> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                if !view.economy.stockpiles.contains_key(power) {
                    return None;
                }
                Some(
                    view.economy
                        .tech_progress_ic
                        .get(power)
                        .and_then(|tracks| tracks.get(track).copied().map(SafeI64::get))
                        .unwrap_or(0),
                )
            }
            ValidationViewBacking::Live { world, visibility } => {
                if !is_power_on_side(world, power, visibility.side_id()) {
                    return None;
                }
                Some(
                    world
                        .economy()
                        .tech_progress_ic
                        .get(power)
                        .and_then(|tracks| tracks.get(track).copied())
                        .unwrap_or(0),
                )
            }
        }
    }

    /// Returns own-side production queue length for `power`, or `None` if not on the viewing side.
    pub fn production_queue_len(&self, power: &MajorPowerId) -> Option<usize> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                if !view.economy.stockpiles.contains_key(power) {
                    return None;
                }
                Some(view.economy.production_queue.get(power).map_or(0, Vec::len))
            }
            ValidationViewBacking::Live { world, visibility } => {
                if !is_power_on_side(world, power, visibility.side_id()) {
                    return None;
                }
                Some(
                    world
                        .economy()
                        .production_queue
                        .get(power)
                        .map_or(0, Vec::len),
                )
            }
        }
    }

    /// Returns convoy interdiction basis points for an own-side route `route_id`, or `None`.
    pub fn convoy_interdiction_bps(&self, route_id: &ConvoyRouteId) -> Option<u16> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.economy.convoy_interdiction_bps.get(route_id).copied()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let route = world.static_scenario().convoy_routes().get(route_id)?;
                if !is_power_on_side(world, &route.sender, visibility.side_id()) {
                    return None;
                }
                world
                    .economy()
                    .convoy_interdiction_bps
                    .get(route_id)
                    .copied()
            }
        }
    }

    /// Returns the viewing side's effective [`HexVisibility`] for `hex_id` (`Unseen` out of bounds).
    pub fn hex_visibility(&self, hex_id: HexId) -> HexVisibility {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.hex_visibility(hex_id),
            ValidationViewBacking::Live { visibility, .. } => visibility.visibility_of(hex_id),
        }
    }

    /// Returns `true` iff `hex_id` is in bounds and effectively visible (`Transient` or `Persistent`).
    pub fn is_hex_visible(&self, hex_id: HexId) -> bool {
        self.hex_visibility(hex_id).is_visible()
    }

    /// Returns the public owning nation of `hex_id`, or `None` when unowned or out of bounds.
    pub fn hex_owner(&self, hex_id: HexId) -> Option<&NationId> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.hex_owner(hex_id),
            ValidationViewBacking::Live { world, .. } => {
                let dynamic_hex = world.hex_dynamic(hex_id).ok()?;
                let owner_slot = dynamic_hex.owner?;
                world.static_scenario().nation_for_slot(owner_slot).ok()
            }
        }
    }

    /// Returns the allowlisted [`FowHexView`] for `hex_id` if visible or owned, else `None`.
    pub fn hex_view(&self, hex_id: HexId) -> Option<FowHexView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.hex_view(hex_id).cloned(),
            ValidationViewBacking::Live { world, visibility } => {
                let hex_visibility = visibility.visibility_of(hex_id);
                let projected =
                    project_fow_hex(world, hex_id, hex_visibility, Some(visibility.side_id()))
                        .ok()?;
                if projected.visibility != HexVisibility::Unseen || projected.owner.is_some() {
                    Some(projected)
                } else {
                    None
                }
            }
        }
    }

    /// Returns a friendly active command hierarchy node by `node_id`, if visible to the viewing side.
    pub fn friendly_command_node(&self, node_id: &CommandNodeId) -> Option<&CommandNodeState> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.friendly_command_nodes.get(node_id),
            ValidationViewBacking::Live { world, visibility } => {
                let node = world.entities().command_nodes.get(node_id)?;
                is_power_active_on_side(world, &node.major_power_id, visibility.side_id())
                    .then_some(node)
            }
        }
    }

    /// Returns a friendly active ground unit view by `unit_id`, if owned by an own active nation.
    pub fn friendly_ground_unit(&self, unit_id: &UnitId) -> Option<DetailedGroundUnitView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.friendly_ground_units.get(unit_id).cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let unit = world.entities().ground_units.get(unit_id)?;
                if !is_nation_active_on_side(world, &unit.owner_nation, visibility.side_id()) {
                    return None;
                }
                to_detailed_ground_unit(world.static_scenario(), unit_id, unit).ok()
            }
        }
    }

    /// Returns a friendly active port ship view by `ship_id`, if owned by an own active nation.
    pub fn friendly_port_ship(&self, ship_id: &ShipId) -> Option<DetailedPortShipView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.friendly_port_ships.get(ship_id).cloned(),
            ValidationViewBacking::Live { world, visibility } => {
                let ship = world.entities().port_ships.get(ship_id)?;
                if !is_nation_active_on_side(world, &ship.owner_nation, visibility.side_id()) {
                    return None;
                }
                to_detailed_port_ship(world.static_scenario(), ship_id, ship).ok()
            }
        }
    }

    /// Returns a friendly active task force view by `task_force_id`, if owned by an own active nation.
    pub fn friendly_task_force(
        &self,
        task_force_id: &TaskForceId,
    ) -> Option<DetailedTaskForceView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.friendly_task_forces.get(task_force_id).cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let task_force = world.entities().task_forces.get(task_force_id)?;
                if !is_nation_active_on_side(world, &task_force.owner_nation, visibility.side_id())
                {
                    return None;
                }
                to_detailed_task_force(world.static_scenario(), task_force_id, task_force).ok()
            }
        }
    }

    /// Returns a friendly active air wing view by `air_wing_id`, if owned by an own active nation.
    pub fn friendly_air_wing(&self, air_wing_id: &AirWingId) -> Option<DetailedAirWingView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.friendly_air_wings.get(air_wing_id).cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let air_wing = world.entities().air_wings.get(air_wing_id)?;
                if !is_nation_active_on_side(world, &air_wing.owner_nation, visibility.side_id()) {
                    return None;
                }
                to_detailed_air_wing(world.static_scenario(), air_wing_id, air_wing).ok()
            }
        }
    }

    /// Returns a friendly active fixed attachment view by `attachment_id`, if owned by an own active power.
    pub fn friendly_fixed_attachment(
        &self,
        attachment_id: &AttachmentId,
    ) -> Option<FixedAttachmentView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.friendly_fixed_attachments.get(attachment_id).cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let attachment = world.entities().fixed_attachments.get(attachment_id)?;
                if !is_power_active_on_side(world, &attachment.owner_power, visibility.side_id()) {
                    return None;
                }
                to_fixed_attachment_view(world.static_scenario(), attachment).ok()
            }
        }
    }

    /// Returns a redacted spotted non-friendly ground unit view by `unit_id`, if spotted.
    pub fn spotted_ground_unit(&self, unit_id: &UnitId) -> Option<SpottedGroundUnitView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.spotted_ground_units.get(unit_id).cloned(),
            ValidationViewBacking::Live { world, visibility } => {
                let unit = world.entities().ground_units.get(unit_id)?;
                let GroundUnitLocation::LandHex { hex } = unit.location else {
                    return None;
                };
                if !is_non_friendly_active_nation(world, &unit.owner_nation, visibility.side_id())
                    || !visibility.is_visible(hex)
                {
                    return None;
                }
                to_spotted_ground_unit(world.static_scenario(), unit_id, unit)
                    .ok()
                    .flatten()
            }
        }
    }

    /// Returns a redacted spotted non-friendly task force view by `task_force_id`, if spotted.
    pub fn spotted_task_force(&self, task_force_id: &TaskForceId) -> Option<SpottedTaskForceView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.spotted_task_forces.get(task_force_id).cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                let task_force = world.entities().task_forces.get(task_force_id)?;
                if !is_non_friendly_active_nation(
                    world,
                    &task_force.owner_nation,
                    visibility.side_id(),
                ) || !visibility.is_visible(task_force.sea_hex)
                {
                    return None;
                }
                to_spotted_task_force(world.static_scenario(), task_force_id, task_force).ok()
            }
        }
    }

    /// Returns the land-deployed friendly ground unit at `hex_id` (ignoring `Embarked`), if any.
    pub fn friendly_ground_unit_at(&self, hex_id: HexId) -> Option<DetailedGroundUnitView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.friendly_ground_unit_at(hex_id).cloned(),
            ValidationViewBacking::Live { world, visibility } => {
                let unit_id = world.ground_unit_at(hex_id)?;
                let unit = world.entities().ground_units.get(unit_id)?;
                if !is_nation_active_on_side(world, &unit.owner_nation, visibility.side_id()) {
                    return None;
                }
                to_detailed_ground_unit(world.static_scenario(), unit_id, unit).ok()
            }
        }
    }

    /// Returns the spotted non-friendly land ground unit at `hex_id`, if any.
    pub fn spotted_ground_unit_at(&self, hex_id: HexId) -> Option<SpottedGroundUnitView> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                let coord = hex_id_to_coord(view.map_width, view.map_height, hex_id)?;
                view.spotted_ground_units
                    .values()
                    .find(|unit| unit.hex == coord)
                    .cloned()
            }
            ValidationViewBacking::Live { world, visibility } => {
                if !visibility.is_visible(hex_id) {
                    return None;
                }
                let unit_id = world.ground_unit_at(hex_id)?;
                let unit = world.entities().ground_units.get(unit_id)?;
                if !is_non_friendly_active_nation(world, &unit.owner_nation, visibility.side_id()) {
                    return None;
                }
                to_spotted_ground_unit(world.static_scenario(), unit_id, unit)
                    .ok()
                    .flatten()
            }
        }
    }

    /// Counts friendly active port ships stationed at `hex_id`.
    pub fn friendly_port_ship_count(&self, hex_id: HexId) -> u16 {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.friendly_port_ship_count(hex_id),
            ValidationViewBacking::Live { world, visibility } => {
                let scenario = world.static_scenario();
                let Ok(coord) = scenario.hex_coord(hex_id) else {
                    return 0;
                };
                let chunk_id = chunk_id_for_coord(scenario, coord);
                let Some(dynamic_chunk) = world.dynamic_chunk(chunk_id) else {
                    return 0;
                };
                let mut count = 0_u16;
                for ship_id in dynamic_chunk.port_ships {
                    if let Some(ship) = world.entities().port_ships.get(ship_id)
                        && ship.port_hex == hex_id
                        && is_nation_active_on_side(world, &ship.owner_nation, visibility.side_id())
                    {
                        count = count.saturating_add(1);
                    }
                }
                count
            }
        }
    }

    /// Counts friendly active air wings stationed at `hex_id`.
    pub fn friendly_air_wing_count(&self, hex_id: HexId) -> u16 {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.friendly_air_wing_count(hex_id),
            ValidationViewBacking::Live { world, visibility } => {
                let scenario = world.static_scenario();
                let Ok(coord) = scenario.hex_coord(hex_id) else {
                    return 0;
                };
                let chunk_id = chunk_id_for_coord(scenario, coord);
                let Some(dynamic_chunk) = world.dynamic_chunk(chunk_id) else {
                    return 0;
                };
                let mut count = 0_u16;
                for air_wing_id in dynamic_chunk.air_wings {
                    if let Some(air_wing) = world.entities().air_wings.get(air_wing_id)
                        && air_wing.airfield_hex == hex_id
                        && is_nation_active_on_side(
                            world,
                            &air_wing.owner_nation,
                            visibility.side_id(),
                        )
                    {
                        count = count.saturating_add(1);
                    }
                }
                count
            }
        }
    }

    /// Evaluates whether `hex_id` lies in a spotted hostile enemy Zone of Control for `moving_power`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::OutOfBounds`] or [`crate::FowErrorCode::UnknownPower`].
    pub fn is_hex_in_spotted_enemy_zoc(
        &self,
        scenario: &StaticScenario,
        hex_id: HexId,
        moving_power: &MajorPowerId,
    ) -> Result<bool, FowError> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => {
                view.is_hex_in_spotted_enemy_zoc(scenario, hex_id, moving_power)
            }
            ValidationViewBacking::Live { world, .. } => {
                if scenario.static_hex(hex_id).is_err() {
                    return Err(FowError::new(
                        FowErrorCode::OutOfBounds,
                        "hex identifier is out of bounds for spotted enemy ZOC query",
                    ));
                }
                if !world
                    .diplomacy_weather()
                    .major_powers
                    .contains_key(moving_power)
                {
                    return Err(FowError::new(
                        FowErrorCode::UnknownPower,
                        "moving major power does not exist in world state",
                    ));
                }
                scenario
                    .is_in_enemy_zoc(hex_id, |neighbor_hex| {
                        self.spotted_ground_unit_at(neighbor_hex)
                            .is_some_and(|enemy| {
                                sim_core::can_attack_or_raid(
                                    self,
                                    moving_power,
                                    &enemy.owner_nation,
                                )
                                .unwrap_or(false)
                            })
                    })
                    .map_err(|_| {
                        FowError::new(
                            FowErrorCode::OutOfBounds,
                            "hex identifier is out of bounds for spotted enemy ZOC query",
                        )
                    })
            }
        }
    }
}

/// Computes the `16x16` [`ChunkId`] containing an in-bounds `coord`.
fn chunk_id_for_coord(scenario: &StaticScenario, coord: sim_core::HexCoord) -> ChunkId {
    let chunk_x = coord.x / CHUNK_SIZE;
    let chunk_y = coord.y / CHUNK_SIZE;
    ChunkId(u32::from(chunk_y) * u32::from(scenario.chunk_cols()) + u32::from(chunk_x))
}

impl DiplomaticStatusView for ValidationView<'_> {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        match &self.backing {
            ValidationViewBacking::FowView(view) => view.nation_diplomatic_status(nation),
            ValidationViewBacking::Live { world, .. } => world.nation_diplomatic_status(nation),
        }
    }
}

/// Pluggable read-only domain action validator operating strictly over [`ValidationView`] and
/// [`StaticScenario`] (`CINV-2`, `CINV-4`).
pub trait DomainActionValidator {
    /// Validates `action` strictly against allowlisted `view` and immutable `scenario`.
    ///
    /// # Errors
    ///
    /// Returns a strictly non-reflecting [`ValidationError`] if `action` violates domain rules.
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError>;
}

/// Trait-object type alias for mounted domain action validators.
type BoxedDomainValidator = Box<dyn DomainActionValidator + Send + Sync>;

/// 4-domain composite validator dispatching by `TurnAction` variant and returning
/// `ValidationErrorCode::DomainNotSupported` for unmounted domains.
pub struct CompositeActionValidator {
    ground: Option<BoxedDomainValidator>,
    economy: Option<BoxedDomainValidator>,
    campaign: Option<BoxedDomainValidator>,
    naval_air: Option<BoxedDomainValidator>,
}

impl fmt::Debug for CompositeActionValidator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CompositeActionValidator")
            .field("has_ground", &self.ground.is_some())
            .field("has_economy", &self.economy.is_some())
            .field("has_campaign", &self.campaign.is_some())
            .field("has_naval_air", &self.naval_air.is_some())
            .finish()
    }
}

impl CompositeActionValidator {
    /// Creates an empty [`CompositeActionValidator`] with zero mounted domain validators.
    pub fn new() -> Self {
        Self {
            ground: None,
            economy: None,
            campaign: None,
            naval_air: None,
        }
    }

    /// Mounts a ground-domain [`DomainActionValidator`].
    pub fn with_ground(
        mut self,
        validator: impl DomainActionValidator + Send + Sync + 'static,
    ) -> Self {
        self.ground = Some(Box::new(validator));
        self
    }

    /// Mounts an economy-domain [`DomainActionValidator`].
    pub fn with_economy(
        mut self,
        validator: impl DomainActionValidator + Send + Sync + 'static,
    ) -> Self {
        self.economy = Some(Box::new(validator));
        self
    }

    /// Mounts a campaign-domain [`DomainActionValidator`].
    pub fn with_campaign(
        mut self,
        validator: impl DomainActionValidator + Send + Sync + 'static,
    ) -> Self {
        self.campaign = Some(Box::new(validator));
        self
    }

    /// Mounts a naval/air-domain [`DomainActionValidator`].
    pub fn with_naval_air(
        mut self,
        validator: impl DomainActionValidator + Send + Sync + 'static,
    ) -> Self {
        self.naval_air = Some(Box::new(validator));
        self
    }
}

impl Default for CompositeActionValidator {
    fn default() -> Self {
        Self::new()
    }
}

impl DomainActionValidator for CompositeActionValidator {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let mounted = match action {
            TurnAction::Ground { .. } => self.ground.as_deref(),
            TurnAction::Economy { .. } => self.economy.as_deref(),
            TurnAction::Campaign { .. } => self.campaign.as_deref(),
            TurnAction::NavalAir { .. } => self.naval_air.as_deref(),
        };
        match mounted {
            Some(validator) => validator.validate(view, scenario, action),
            None => Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "action domain validator is not mounted in CompositeActionValidator",
            )),
        }
    }
}

/// Executes §2.4 #8 centralized ordered validation precedence before delegating to `validator`.
pub(crate) fn validate_with_guards(
    validator: &dyn DomainActionValidator,
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    action: &TurnAction,
    enforce_stage2_filter: bool,
) -> Result<(), ValidationError> {
    if view.victor().is_some() {
        return Err(ValidationError::new(
            ValidationErrorCode::MatchEnded,
            "turn actions are rejected after a campaign victor is declared",
        ));
    }
    let active_power_valid = view
        .major_power_view(view.active_power())
        .is_some_and(|power| !power.capitulated && &power.side_id == view.viewing_side());
    if !active_power_valid {
        return Err(ValidationError::new(
            ValidationErrorCode::NotActivePower,
            "active major power is missing, capitulated, or outside the viewing side",
        ));
    }
    if enforce_stage2_filter && !is_stage2_permitted_action(action) {
        return Err(ValidationError::new(
            ValidationErrorCode::WrongTurnPhase,
            "action is not permitted during Stage 2 strategic orders",
        ));
    }
    validator.validate(view, scenario, action)
}

/// Validates a Stage 2 strategic `action` against map-frozen [`Stage2ValidationView`] with exact
/// §2.4 #8 guard precedence (`MatchEnded` -> `NotActivePower` -> `WrongTurnPhase` -> domain).
///
/// # Errors
///
/// Returns [`ValidationError`] on guard or domain validation failure.
pub fn validate_stage2_action(
    validator: &dyn DomainActionValidator,
    view: &Stage2ValidationView,
    scenario: &StaticScenario,
    action: &TurnAction,
) -> Result<(), ValidationError> {
    let validation_view = ValidationView::from_fow_view(view.as_fow_view());
    validate_with_guards(validator, &validation_view, scenario, action, true)
}

/// Validates a live `action` against [`FowView`] with exact §2.4 #8 guard precedence
/// (`MatchEnded` -> `NotActivePower` -> domain).
///
/// # Errors
///
/// Returns [`ValidationError`] on guard or domain validation failure.
pub fn validate_live_action(
    validator: &dyn DomainActionValidator,
    view: &FowView,
    scenario: &StaticScenario,
    action: &TurnAction,
) -> Result<(), ValidationError> {
    let validation_view = ValidationView::from_fow_view(view);
    validate_with_guards(validator, &validation_view, scenario, action, false)
}

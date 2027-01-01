//! Facts about single hexes: who holds them, whether ground units may enter them and what they are
//! worth.

use std::collections::{BTreeMap, BTreeSet};

use economy_and_production::MIN_SUPPLY_LEVEL_FOR_REFIT;
use fog_of_war::FowView;
use sim_core::{HexCoord, HexId, MajorPowerId, NationId, StaticHex, StaticScenario, hex_distance};

use super::hex_grid::HexGrid;
use super::war_status::{WarStatus, controls_nation, is_friendly};

/// Who holds a hex, seen from the planned power.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HexControl {
    /// Sea, which nobody owns.
    Sea,
    /// Land of the power or of a minor nation it controls.
    Own,
    /// Land of another nation that lets the units of the power pass.
    Friendly,
    /// Land that no nation owns; everybody may enter it.
    Unowned,
    /// Land of a nation that the power may attack.
    Hostile,
    /// Land that the units of the power may not enter, such as that of a neutral nation.
    Closed,
}

/// Every hex of the map with its control, and lookups of its static and visible facts.
#[derive(Debug)]
pub(crate) struct HexMap<'a> {
    /// Dimensions of the map.
    grid: HexGrid,
    /// View that the control was read from.
    view: &'a FowView,
    /// Terrain, victory points and facilities.
    scenario: &'a StaticScenario,
    /// Control of each hex, by hex index.
    control: Vec<HexControl>,
    /// Hostile hexes in ascending order.
    hostile_hexes: Vec<HexId>,
    /// Capitals of all nations.
    capitals: BTreeSet<HexId>,
}

impl<'a> HexMap<'a> {
    /// Reads the control of every hex from `view`.
    pub(crate) fn read(
        view: &'a FowView,
        scenario: &'a StaticScenario,
        power: &MajorPowerId,
        war: &WarStatus,
    ) -> Self {
        let grid = HexGrid::new(scenario);
        let control = read_control(view, scenario, power, war);
        let hostile_hexes = hexes_under(grid, &control, HexControl::Hostile).collect();
        Self {
            grid,
            view,
            scenario,
            control,
            hostile_hexes,
            capitals: read_capitals(view, grid),
        }
    }

    /// Dimensions of the map.
    pub(crate) fn grid(&self) -> HexGrid {
        self.grid
    }

    /// Who holds `hex`; a hex outside the map is closed.
    pub(crate) fn control(&self, hex: HexId) -> HexControl {
        let control = self.control.get(HexGrid::index(hex));
        control.copied().unwrap_or(HexControl::Closed)
    }

    /// Tells whether `hex` is land of a nation that the power may attack.
    pub(crate) fn is_hostile(&self, hex: HexId) -> bool {
        self.control(hex) == HexControl::Hostile
    }

    /// Tells whether `hex` is land of the power or of a minor nation it controls.
    pub(crate) fn is_own(&self, hex: HexId) -> bool {
        self.control(hex) == HexControl::Own
    }

    /// Tells whether `hex` is land that the power may enter or hostile land, over which land routes
    /// lead. Units in the way do not count.
    pub(crate) fn is_on_land_routes(&self, hex: HexId) -> bool {
        !matches!(self.control(hex), HexControl::Sea | HexControl::Closed)
    }

    /// Tells whether `hex` is sea.
    pub(crate) fn is_sea(&self, hex: HexId) -> bool {
        self.control(hex) == HexControl::Sea
    }

    /// Hostile hexes in ascending order.
    pub(crate) fn hostile_hexes(&self) -> &[HexId] {
        &self.hostile_hexes
    }

    /// Victory points that the scenario gives `hex`.
    pub(crate) fn victory_points(&self, hex: HexId) -> u16 {
        self.static_hex(hex).map_or(0, |fixed| fixed.victory_points)
    }

    /// Tells whether `hex` is the capital of any nation.
    pub(crate) fn is_capital(&self, hex: HexId) -> bool {
        self.capitals.contains(&hex)
    }

    /// Port level of `hex`; 0 means no port.
    pub(crate) fn port_level(&self, hex: HexId) -> u8 {
        self.static_hex(hex).map_or(0, |fixed| fixed.port_level)
    }

    /// Airfield level of `hex`; 0 means no airfield.
    pub(crate) fn airfield_level(&self, hex: HexId) -> u8 {
        self.static_hex(hex).map_or(0, |fixed| fixed.airfield_level)
    }

    /// Name of the city on `hex`, if the scenario has one.
    pub(crate) fn place_name(&self, hex: HexId) -> Option<&'a str> {
        self.scenario.city_name(hex)
    }

    /// Coordinate of `hex`, which must be a hex of the map.
    pub(crate) fn coord(&self, hex: HexId) -> HexCoord {
        self.grid.coord(hex)
    }

    /// Looks up the terrain and the facilities of `hex`.
    fn static_hex(&self, hex: HexId) -> Option<&'a StaticHex> {
        self.scenario.static_hex(hex).ok()
    }

    /// Tells whether `hex` is well enough in supply to reinforce, refit and base forces; the engine
    /// asks for the same level in all three cases. The view shows supply on hexes of the own side
    /// only, so every other hex counts as unsupplied.
    pub(crate) fn is_supplied(&self, hex: HexId) -> bool {
        let supply_level = self.view.hex_view(hex).and_then(|seen| seen.supply_level);
        supply_level.is_some_and(|level| level >= MIN_SUPPLY_LEVEL_FOR_REFIT)
    }

    /// Tells whether `hex` has a city.
    pub(crate) fn has_city(&self, hex: HexId) -> bool {
        self.place_name(hex).is_some()
    }

    /// Civilian and military factories on `hex` as far as the view shows them.
    pub(crate) fn visible_factories(&self, hex: HexId) -> u32 {
        self.view.hex_view(hex).map_or(0, |seen| {
            u32::from(seen.civilian_factories.unwrap_or(0))
                + u32::from(seen.military_factories.unwrap_or(0))
        })
    }

    /// Own hexes in ascending order.
    pub(crate) fn own_hexes(&self) -> impl Iterator<Item = HexId> {
        hexes_under(self.grid, &self.control, HexControl::Own)
    }

    /// Coordinate of the hex among `candidates` that is nearest to `origin`, ties by hex.
    pub(crate) fn nearest_to(
        &self,
        origin: HexCoord,
        candidates: impl Iterator<Item = HexId>,
    ) -> Option<HexCoord> {
        candidates
            .map(|hex| (hex_distance(origin, self.coord(hex)), hex))
            .min()
            .map(|(_, hex)| self.coord(hex))
    }
}

/// Lists the hexes whose entry in `control` is `wanted`, in ascending order.
fn hexes_under(
    grid: HexGrid,
    control: &[HexControl],
    wanted: HexControl,
) -> impl Iterator<Item = HexId> {
    grid.hexes()
        .zip(control)
        .filter(move |(_, control)| **control == wanted)
        .map(|(hex, _)| hex)
}

/// Determines the control of every hex, by hex index.
fn read_control(
    view: &FowView,
    scenario: &StaticScenario,
    power: &MajorPowerId,
    war: &WarStatus,
) -> Vec<HexControl> {
    let mut control: Vec<HexControl> = scenario
        .static_hexes()
        .iter()
        .map(|fixed| {
            if fixed.terrain.is_land() {
                HexControl::Unowned
            } else {
                HexControl::Sea
            }
        })
        .collect();
    let mut control_by_owner: BTreeMap<&NationId, HexControl> = BTreeMap::new();
    for seen in &view.hexes {
        let Some(owner) = &seen.owner else { continue };
        let entry = control.get_mut(HexGrid::index(seen.hex_id));
        if let Some(entry) = entry.filter(|entry| **entry != HexControl::Sea) {
            *entry = *control_by_owner
                .entry(owner)
                .or_insert_with(|| control_of_owner(view, power, war, owner));
        }
    }
    control
}

/// Determines what the land of `owner` is to `power`.
fn control_of_owner(
    view: &FowView,
    power: &MajorPowerId,
    war: &WarStatus,
    owner: &NationId,
) -> HexControl {
    if controls_nation(view, power, owner) {
        HexControl::Own
    } else if war.may_attack(owner) {
        HexControl::Hostile
    } else if is_friendly(view, power, owner) {
        HexControl::Friendly
    } else {
        HexControl::Closed
    }
}

/// Lists the capitals of all nations.
fn read_capitals(view: &FowView, grid: HexGrid) -> BTreeSet<HexId> {
    let major_powers = view.diplomacy.major_powers.values();
    let minor_nations = view.diplomacy.minor_nations.values();
    major_powers
        .map(|power| power.capital_hex)
        .chain(minor_nations.map(|nation| nation.capital_hex))
        .filter_map(|coord| grid.id(coord))
        .collect()
}

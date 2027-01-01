//! Helpers shared by the native tests: the loaded pack, hex lookups and edits on a copy of it,
//! the assertion for a rejected pack, events and decisions, the named places, and a small map
//! source.

// Each test binary uses a different subset of these helpers.
#![allow(dead_code)]

pub mod event_fixtures;
pub mod named_places;
pub mod scratch_directory;
pub mod small_source;

use std::sync::LazyLock;

use europe_atlantic_harness::{
    AuthoringCheck, AuthoringFailure, GridPosition, HarnessLists, LoadedPack, MapSource,
    MapSourceText, pack_directory, run_authoring_check,
};
use scenario_schema::{
    CanonicalHexOverride, HexCoord, HexDef, MajorPowerId, MinorNationId, NationId, ScenarioError,
    SeaZoneId, TerrainType, odd_q_neighbors,
};
use sim_core::hex_distance;

/// Last column of the American coast block.
pub const LAST_AMERICAN_COLUMN: u16 = 35;

/// First column of the Europe window; open ocean lies between it and the coast block.
pub const FIRST_EUROPEAN_COLUMN: u16 = 40;

/// The released pack, loaded once per test binary.
static RELEASED_PACK: LazyLock<Result<LoadedPack, String>> = LazyLock::new(|| {
    LoadedPack::load(&pack_directory()).map_err(|load_error| load_error.to_string())
});

/// Returns a copy of the released pack, or why it does not load.
pub fn try_released_pack() -> Result<LoadedPack, String> {
    RELEASED_PACK.clone()
}

/// Returns a copy of the released pack that a test may break.
pub fn released_pack() -> LoadedPack {
    try_released_pack().expect("the pack scenarios/europe_atlantic loads")
}

/// Builds a validated identifier from its text.
pub fn slug<Identifier>(text: &str) -> Identifier
where
    Identifier: for<'text> TryFrom<&'text str, Error = ScenarioError>,
{
    Identifier::try_from(text).expect("the test uses a valid identifier")
}

/// Refers to a major power by its identifier.
pub fn major(power: &str) -> NationId {
    NationId::Major {
        id: slug::<MajorPowerId>(power),
    }
}

/// Refers to a minor nation by its identifier.
pub fn minor(nation: &str) -> NationId {
    NationId::Minor {
        id: slug::<MinorNationId>(nation),
    }
}

/// Lists every hex of the pack's map with its resolved content.
pub fn hexes(pack: &LoadedPack) -> Vec<(HexCoord, HexDef)> {
    let map = &pack.bundle.map;
    (0..map.height)
        .flat_map(|y| (0..map.width).map(move |x| HexCoord::new(x, y)))
        .map(|coord| (coord, map.hex_at(coord).expect("the hex is on the map")))
        .collect()
}

/// Lists the hexes at most `radius` hexes away from a grid position.
pub fn hexes_near(
    pack: &LoadedPack,
    position: GridPosition,
    radius: u32,
) -> Vec<(HexCoord, HexDef)> {
    let center = hex_coord_of(position);
    let mut nearby = hexes(pack);
    nearby.retain(|(coord, _)| hex_distance(*coord, center) <= radius);
    nearby
}

/// Converts a grid position with non-negative parts to a hex coordinate.
pub fn hex_coord_of(position: GridPosition) -> HexCoord {
    let part = |number: i32| u16::try_from(number).expect("the position lies on the map");
    HexCoord::new(part(position.column), part(position.row))
}

/// Finds the hex whose city has the given name.
pub fn city(pack: &LoadedPack, name: &str) -> (HexCoord, HexDef) {
    hexes(pack)
        .into_iter()
        .find(|(_, hex)| hex.city_name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name} is a city on the map"))
}

/// Lists the neighbours of a hex with their resolved content.
pub fn neighbours(pack: &LoadedPack, coord: HexCoord) -> Vec<(HexCoord, HexDef)> {
    let map = &pack.bundle.map;
    odd_q_neighbors(coord, map.width, map.height)
        .map(|(_, neighbour)| (neighbour, map.hex_at(neighbour).expect("a neighbour hex")))
        .collect()
}

/// Edits one hex of the pack's map and keeps the map in canonical form.
pub fn edit_hex(
    pack: &mut LoadedPack,
    coord: HexCoord,
    edit: impl FnOnce(&mut CanonicalHexOverride),
) {
    let map = &mut pack.bundle.map;
    let hex_id = coord
        .checked_to_hex_id(map.width, map.height)
        .expect("the edited hex is on the map");
    let hex = map.hex_overrides.entry(hex_id).or_default();
    edit(hex);
    if hex.is_noop() {
        map.hex_overrides.remove(&hex_id);
    }
}

/// Parses the map source that the harness embeds.
pub fn released_source() -> MapSource {
    MapSource::parse(&MapSourceText::embedded()).expect("the embedded map source is well formed")
}

/// Returns the sea zone whose identifier sorts first.
pub fn first_sea_zone(pack: &LoadedPack) -> SeaZoneId {
    let mut zones = pack.bundle.map.sea_zones.keys();
    zones.next().expect("the map has a sea zone").clone()
}

/// Declares a sea zone adjacent to one that it does not touch, on both sides, and returns it.
pub fn declare_false_neighbour(pack: &mut LoadedPack, zone: &SeaZoneId) -> SeaZoneId {
    let sea_zones = &mut pack.bundle.map.sea_zones;
    let stranger = sea_zones
        .keys()
        .find(|other| *other != zone && !sea_zones[zone].adjacent_sea_zones.contains(*other))
        .expect("some zone is not adjacent to the given one")
        .clone();
    for (side, neighbour) in [(zone, &stranger), (&stranger, zone)] {
        let definition = sea_zones.get_mut(side).expect("the zone exists");
        definition.adjacent_sea_zones.insert(neighbour.clone());
    }
    stranger
}

/// Takes all morale from the Axis powers, which are then at war and capitulate in round 1.
pub fn collapse_axis(pack: &mut LoadedPack) {
    for power in ["germany", "italy"] {
        let axis_power = pack.bundle.factions.major_powers.get_mut(power);
        let axis_power = axis_power.expect("the Axis power exists");
        axis_power.initial_belligerent = true;
        axis_power.initial_morale_bps = 0;
    }
}

/// Turns a sea hex into empty, unowned plains.
pub fn fill_with_land(pack: &mut LoadedPack, coord: HexCoord) {
    edit_hex(pack, coord, |hex| {
        hex.terrain = Some(TerrainType::Plains);
        hex.sea_zone_id = None;
    });
}

/// Writes a hex coordinate as the authoring checks name it.
pub fn hex_label(coord: HexCoord) -> String {
    format!("({}, {})", coord.x, coord.y)
}

/// Runs a check with the release's own lists.
pub fn run_release_check(check: AuthoringCheck, pack: &LoadedPack) -> Vec<AuthoringFailure> {
    run_authoring_check(check, pack, &HarnessLists::release())
}

/// Asserts that a check reported the offending item under its own name.
pub fn assert_names_item(
    failures: &[AuthoringFailure],
    check: AuthoringCheck,
    item: &str,
    fault: &str,
) {
    assert!(
        failures
            .iter()
            .any(|failure| failure.check == check && failure.item.contains(item)),
        "{fault}: {check:?} must name {item}, but reported {failures:?}"
    );
}

/// One way to break a pack: what is wrong, and an edit that returns the item at fault.
pub type PackFault = (&'static str, fn(&mut LoadedPack) -> String);

/// Breaks a copy of the released pack in one respect at a time and asserts that the check names
/// the item at fault each time.
pub fn assert_faults_are_found(check: AuthoringCheck, faults: &[PackFault]) {
    for (fault, break_pack) in faults {
        let mut pack = released_pack();
        let item = break_pack(&mut pack);
        assert_names_item(&run_release_check(check, &pack), check, &item, fault);
    }
}

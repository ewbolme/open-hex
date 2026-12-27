//! Per-side persistent and transient visibility masks, targeted single-hex visibility probes,
//! and reconnaissance lifecycle helpers (`CINV-1`, `RSK-057`, `RSK-073`, `RSK-075`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sim_core::{
    CHUNK_SIZE, ChunkId, CommandNodeKind, GroundUnitLocation, HexCoord, HexId, MajorPowerId,
    NationId, PlayableSide, SideDef, SideId, StaticScenario, TaskForceState, WorldState,
    hex_distance,
};

use crate::error::{FowError, FowErrorCode};
use crate::{FACILITY_SENSOR_RANGE, FIELD_HQ_SENSOR_RANGE, FIXED_ATTACHMENT_SENSOR_RANGE};

/// Effective visibility state of a hex for a viewing side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum HexVisibility {
    /// Hex is neither persistently observed nor transiently revealed.
    Unseen,
    /// Hex is visible solely via a turn-cleared transient reveal.
    Transient,
    /// Hex is covered by persistent own-side territory, facility, or entity sensors.
    Persistent,
}

impl HexVisibility {
    /// Returns `true` for [`Self::Transient`] and [`Self::Persistent`], and `false` for
    /// [`Self::Unseen`].
    pub const fn is_visible(self) -> bool {
        matches!(self, Self::Transient | Self::Persistent)
    }
}

/// Compact opaque per-hex persistent and transient visibility masks derived for one valid side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideVisibility {
    side_id: SideId,
    map_width: u16,
    map_height: u16,
    persistent_words: Vec<u64>,
    transient_words: Vec<u64>,
    visible_count: u32,
}

/// Ascending iterator over all effectively visible [`HexId`]s in a [`SideVisibility`] bitset.
struct VisibleHexIter<'a> {
    persistent_words: &'a [u64],
    transient_words: &'a [u64],
    total_hexes: u32,
    next_word_index: usize,
    current_word_base: u32,
    remaining_bits: u64,
}

impl Iterator for VisibleHexIter<'_> {
    type Item = HexId;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.remaining_bits != 0 {
                let bit_offset = self.remaining_bits.trailing_zeros();
                self.remaining_bits &= self.remaining_bits - 1;
                let hex_index = self.current_word_base.checked_add(bit_offset)?;
                if hex_index < self.total_hexes {
                    return Some(HexId(hex_index));
                }
                return None;
            }
            let persistent = *self.persistent_words.get(self.next_word_index)?;
            let transient = *self.transient_words.get(self.next_word_index).unwrap_or(&0);
            self.current_word_base = u32::try_from(self.next_word_index).ok()?.checked_mul(64)?;
            self.next_word_index = self.next_word_index.checked_add(1)?;
            self.remaining_bits = persistent | transient;
        }
    }
}

impl SideVisibility {
    /// Returns the viewing [`SideId`] for which this mask was derived.
    pub fn side_id(&self) -> &SideId {
        &self.side_id
    }

    /// Returns the map width in hex columns.
    pub fn map_width(&self) -> u16 {
        self.map_width
    }

    /// Returns the map height in hex rows.
    pub fn map_height(&self) -> u16 {
        self.map_height
    }

    /// Returns `true` if `hex` is persistently observed; returns `false` for out-of-bounds hexes.
    pub fn is_persistent(&self, hex: HexId) -> bool {
        let Some(hex_index) = self.checked_hex_index(hex) else {
            return false;
        };
        test_bit(&self.persistent_words, hex_index)
    }

    /// Returns `true` if `hex` is present in `transient_reveals`; returns `false` when out of bounds.
    pub fn is_transient(&self, hex: HexId) -> bool {
        let Some(hex_index) = self.checked_hex_index(hex) else {
            return false;
        };
        test_bit(&self.transient_words, hex_index)
    }

    /// Returns `true` if `hex` is either persistently or transiently visible; returns `false` when
    /// out of bounds.
    pub fn is_visible(&self, hex: HexId) -> bool {
        self.visibility_of(hex).is_visible()
    }

    /// Resolves the [`HexVisibility`] of `hex`, returning [`HexVisibility::Unseen`] when out of bounds.
    pub fn visibility_of(&self, hex: HexId) -> HexVisibility {
        let Some(hex_index) = self.checked_hex_index(hex) else {
            return HexVisibility::Unseen;
        };
        if test_bit(&self.persistent_words, hex_index) {
            HexVisibility::Persistent
        } else if test_bit(&self.transient_words, hex_index) {
            HexVisibility::Transient
        } else {
            HexVisibility::Unseen
        }
    }

    /// Returns the total count of effectively visible hexes (`Persistent` or `Transient`).
    pub fn visible_hex_count(&self) -> u32 {
        self.visible_count
    }

    /// Iterates over all effectively visible [`HexId`]s in strictly ascending numeric order.
    pub fn iter_visible_hexes(&self) -> impl Iterator<Item = HexId> + '_ {
        let total_hexes = u32::from(self.map_width) * u32::from(self.map_height);
        VisibleHexIter {
            persistent_words: &self.persistent_words,
            transient_words: &self.transient_words,
            total_hexes,
            next_word_index: 0,
            current_word_base: 0,
            remaining_bits: 0,
        }
    }

    /// Returns `true` iff any hex is visible in `self` that was not visible in `previous`.
    pub(crate) fn has_new_visible_hex_over(&self, previous: &Self) -> bool {
        let word_count = self
            .persistent_words
            .len()
            .max(previous.persistent_words.len());
        for word_index in 0..word_count {
            let current_mask = self.persistent_words.get(word_index).copied().unwrap_or(0)
                | self.transient_words.get(word_index).copied().unwrap_or(0);
            let previous_mask = previous
                .persistent_words
                .get(word_index)
                .copied()
                .unwrap_or(0)
                | previous
                    .transient_words
                    .get(word_index)
                    .copied()
                    .unwrap_or(0);
            if (current_mask & !previous_mask) != 0 {
                return true;
            }
        }
        false
    }

    /// Converts an in-bounds [`HexId`] to its dense array index.
    fn checked_hex_index(&self, hex: HexId) -> Option<usize> {
        let total_hexes = u32::from(self.map_width) * u32::from(self.map_height);
        if hex.0 >= total_hexes {
            return None;
        }
        usize::try_from(hex.0).ok()
    }
}

/// Sets bit `hex_index` inside a dense `u64` bitset slice.
fn set_bit(words: &mut [u64], hex_index: usize) {
    let word_index = hex_index / 64;
    let bit_offset = hex_index % 64;
    if let Some(word) = words.get_mut(word_index) {
        *word |= 1_u64 << bit_offset;
    }
}

/// Reads bit `hex_index` from a dense `u64` bitset slice.
fn test_bit(words: &[u64], hex_index: usize) -> bool {
    let word_index = hex_index / 64;
    let bit_offset = hex_index % 64;
    words
        .get(word_index)
        .is_some_and(|word| (word & (1_u64 << bit_offset)) != 0)
}

/// Converts a row-major [`HexId`] to a 2D [`HexCoord`] using checked arithmetic, returning `None`
/// when map dimensions are zero or `hex_id` lies out of bounds.
pub(crate) fn hex_id_to_coord(map_width: u16, map_height: u16, hex_id: HexId) -> Option<HexCoord> {
    if map_width == 0 || map_height == 0 {
        return None;
    }
    let total_hexes = u32::from(map_width).checked_mul(u32::from(map_height))?;
    if hex_id.0 >= total_hexes {
        return None;
    }
    let width_u32 = u32::from(map_width);
    let column = u16::try_from(hex_id.0.checked_rem(width_u32)?).ok()?;
    let row = u16::try_from(hex_id.0.checked_div(width_u32)?).ok()?;
    Some(HexCoord::new(column, row))
}

/// Visits every in-bounds `(HexId, HexCoord)` within `hex_distance(center, candidate) <= radius`
/// using exact `odd-q` cube bounds in `O(radius^2)` time.
pub(crate) fn for_each_hex_in_radius(
    map_width: u16,
    map_height: u16,
    center: HexCoord,
    radius: u8,
    mut visit: impl FnMut(HexId, HexCoord),
) {
    if map_width == 0 || map_height == 0 || center.x >= map_width || center.y >= map_height {
        return;
    }
    let radius_i32 = i32::from(radius);
    let center_q = i32::from(center.x);
    let center_r = i32::from(center.y) - (center_q >> 1);
    let min_x = center.x.saturating_sub(u16::from(radius));
    let max_x = center
        .x
        .saturating_add(u16::from(radius))
        .min(map_width - 1);
    let max_y_i32 = i32::from(map_height - 1);

    for column in min_x..=max_x {
        let column_i32 = i32::from(column);
        let delta_q = column_i32 - center_q;
        let min_delta_r = (-radius_i32).max(-radius_i32 - delta_q);
        let max_delta_r = radius_i32.min(radius_i32 - delta_q);
        let row_shift = column_i32 >> 1;
        let min_row_i32 = (center_r + min_delta_r + row_shift).clamp(0, max_y_i32);
        let max_row_i32 = (center_r + max_delta_r + row_shift).clamp(0, max_y_i32);
        let raw_min_row = center_r + min_delta_r + row_shift;
        let raw_max_row = center_r + max_delta_r + row_shift;
        if raw_max_row < 0 || raw_min_row > max_y_i32 {
            continue;
        }
        if let (Ok(min_row), Ok(max_row)) = (u16::try_from(min_row_i32), u16::try_from(max_row_i32))
        {
            for row in min_row..=max_row {
                let coord = HexCoord::new(column, row);
                if let Some(hex_id) = coord.checked_to_hex_id(map_width, map_height) {
                    visit(hex_id, coord);
                }
            }
        }
    }
}

/// Validates that `side` is a declared playable side or an active (spawned, unaligned) neutral side.
pub(crate) fn validate_viewing_side(world: &WorldState, side: &SideId) -> Result<(), FowError> {
    let side_def = world.static_scenario().sides().get(side).ok_or_else(|| {
        FowError::new(
            FowErrorCode::UnknownSide,
            "side is not declared in scenario",
        )
    })?;
    match side_def {
        SideDef::Playable { .. } => Ok(()),
        SideDef::Neutral => {
            let occupied = world
                .diplomacy_weather()
                .minor_nations
                .values()
                .any(|minor| {
                    minor.spawned
                        && minor.controlling_major_power.is_none()
                        && &minor.side_id == side
                });
            if occupied {
                Ok(())
            } else {
                Err(FowError::new(
                    FowErrorCode::InactiveSide,
                    "neutral side is unspawned or vacated",
                ))
            }
        }
    }
}

/// Returns all currently valid active viewing sides (playable sides plus active neutral sides).
pub(crate) fn active_viewing_sides(world: &WorldState) -> Vec<SideId> {
    world
        .static_scenario()
        .sides()
        .keys()
        .filter(|side_id| validate_viewing_side(world, side_id).is_ok())
        .cloned()
        .collect()
}

/// Resolves the declared [`SideId`] for `playable_side`, if present in the scenario.
pub(crate) fn playable_side_id(world: &WorldState, playable_side: PlayableSide) -> Option<&SideId> {
    world
        .static_scenario()
        .sides()
        .iter()
        .find_map(|(side_id, side_def)| match side_def {
            SideDef::Playable { side } if *side == playable_side => Some(side_id),
            _ => None,
        })
}

/// Resolves the [`PlayableSide`] of `side_id`, returning `None` for neutral or unknown sides.
pub(crate) fn playable_side_for_id(world: &WorldState, side_id: &SideId) -> Option<PlayableSide> {
    match world.static_scenario().sides().get(side_id)? {
        SideDef::Playable { side } => Some(*side),
        SideDef::Neutral => None,
    }
}

/// Returns `true` iff `power` exists and belongs to `side`.
pub(crate) fn is_power_on_side(world: &WorldState, power: &MajorPowerId, side: &SideId) -> bool {
    world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .is_some_and(|state| &state.side_id == side)
}

/// Returns `true` iff `power` exists, belongs to `side`, and has not capitulated.
pub(crate) fn is_power_active_on_side(
    world: &WorldState,
    power: &MajorPowerId,
    side: &SideId,
) -> bool {
    world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .is_some_and(|state| &state.side_id == side && !state.capitulated)
}

/// Returns `true` iff `power` exists and has not capitulated.
pub(crate) fn is_power_active(world: &WorldState, power: &MajorPowerId) -> bool {
    world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .is_some_and(|state| !state.capitulated)
}

/// Resolves the current [`SideId`] of `nation`, if declared in the world state.
pub(crate) fn nation_side_id<'a>(world: &'a WorldState, nation: &NationId) -> Option<&'a SideId> {
    match nation {
        NationId::Major { id } => world
            .diplomacy_weather()
            .major_powers
            .get(id)
            .map(|power| &power.side_id),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .map(|minor| &minor.side_id),
    }
}

/// Returns `true` iff `nation` belongs to `side`, is spawned, and has not capitulated.
pub(crate) fn is_nation_active_on_side(
    world: &WorldState,
    nation: &NationId,
    side: &SideId,
) -> bool {
    match nation {
        NationId::Major { id } => is_power_active_on_side(world, id, side),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .is_some_and(|minor| &minor.side_id == side && minor.spawned && !minor.capitulated),
    }
}

/// Returns `true` iff `nation` is spawned and has not capitulated.
pub(crate) fn is_nation_active(world: &WorldState, nation: &NationId) -> bool {
    match nation {
        NationId::Major { id } => is_power_active(world, id),
        NationId::Minor { id } => world
            .diplomacy_weather()
            .minor_nations
            .get(id)
            .is_some_and(|minor| minor.spawned && !minor.capitulated),
    }
}

/// Returns `true` iff `nation` is an active non-friendly nation relative to `viewing_side`.
pub(crate) fn is_non_friendly_active_nation(
    world: &WorldState,
    nation: &NationId,
    viewing_side: &SideId,
) -> bool {
    is_nation_active(world, nation)
        && nation_side_id(world, nation).is_some_and(|nation_side| nation_side != viewing_side)
}

/// Returns `true` iff `power` is an active non-friendly major power relative to `viewing_side`.
pub(crate) fn is_non_friendly_active_power(
    world: &WorldState,
    power: &MajorPowerId,
    viewing_side: &SideId,
) -> bool {
    world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .is_some_and(|state| !state.capitulated && &state.side_id != viewing_side)
}

/// Returns `true` when `hex_id` contains any of the five persistent facility sensor triggers.
pub(crate) fn has_persistent_facility(scenario: &StaticScenario, hex_id: HexId) -> bool {
    let Ok(static_hex) = scenario.static_hex(hex_id) else {
        return false;
    };
    scenario.city_name(hex_id).is_some()
        || static_hex.victory_points > 0
        || static_hex.port_level > 0
        || static_hex.airfield_level > 0
        || static_hex.depot_level > 0
}

/// Computes the defensive maximum ship sensor range across a task force's conserved ships.
pub(crate) fn task_force_sensor_range(
    scenario: &StaticScenario,
    task_force: &TaskForceState,
) -> u8 {
    task_force
        .ships
        .values()
        .filter_map(|ship| {
            scenario
                .effective_naval_stats(&ship.unit_type_id, ship.refit_tier)
                .ok()
                .map(|stats| stats.sensor_range)
        })
        .max()
        .unwrap_or(0)
}

/// Marks every in-bounds hex within `radius` of `center` in `persistent_words`.
fn mark_persistent_disk(
    persistent_words: &mut [u64],
    map_width: u16,
    map_height: u16,
    center: HexCoord,
    radius: u8,
) {
    for_each_hex_in_radius(map_width, map_height, center, radius, |hex_id, _| {
        if let Ok(hex_index) = usize::try_from(hex_id.0) {
            set_bit(persistent_words, hex_index);
        }
    });
}

/// Marks owned land hexes and facility sensor disks for `side`.
fn apply_territory_and_facility_sensors(
    world: &WorldState,
    side: &SideId,
    persistent_words: &mut [u64],
) {
    let scenario = world.static_scenario();
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();

    for (hex_index, dynamic_hex) in world.hexes().iter().enumerate() {
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let Ok(owner_nation) = scenario.nation_for_slot(owner_slot) else {
            continue;
        };
        if !is_nation_active_on_side(world, owner_nation, side) {
            continue;
        }
        let Ok(hex_id_u32) = u32::try_from(hex_index) else {
            continue;
        };
        let hex_id = HexId(hex_id_u32);
        let Ok(static_hex) = scenario.static_hex(hex_id) else {
            continue;
        };
        if !static_hex.terrain.is_land() {
            continue;
        }
        set_bit(persistent_words, hex_index);
        if has_persistent_facility(scenario, hex_id)
            && let Ok(coord) = scenario.hex_coord(hex_id)
        {
            mark_persistent_disk(
                persistent_words,
                map_width,
                map_height,
                coord,
                FACILITY_SENSOR_RANGE,
            );
        }
    }
}

/// Marks persistent sensor disks for active fixed attachments, Field HQs, ground units, naval
/// vessels, and air wings belonging to `side`.
fn apply_entity_sensors(world: &WorldState, side: &SideId, persistent_words: &mut [u64]) {
    let scenario = world.static_scenario();
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let entities = world.entities();

    for attachment in entities.fixed_attachments.values() {
        if is_power_active_on_side(world, &attachment.owner_power, side)
            && let Ok(coord) = scenario.hex_coord(attachment.hex)
        {
            mark_persistent_disk(
                persistent_words,
                map_width,
                map_height,
                coord,
                FIXED_ATTACHMENT_SENSOR_RANGE,
            );
        }
    }

    for command_node in entities.command_nodes.values() {
        if let CommandNodeKind::FieldHq { hex } = command_node.kind
            && is_power_active_on_side(world, &command_node.major_power_id, side)
        {
            mark_persistent_disk(
                persistent_words,
                map_width,
                map_height,
                hex,
                FIELD_HQ_SENSOR_RANGE,
            );
        }
    }

    for ground_unit in entities.ground_units.values() {
        let GroundUnitLocation::LandHex { hex } = ground_unit.location else {
            continue;
        };
        if !is_nation_active_on_side(world, &ground_unit.owner_nation, side) {
            continue;
        }
        if let (Ok(coord), Ok(stats)) = (
            scenario.hex_coord(hex),
            scenario.effective_ground_stats(&ground_unit.unit_type_id, ground_unit.refit_tier),
        ) {
            mark_persistent_disk(
                persistent_words,
                map_width,
                map_height,
                coord,
                stats.sensor_range,
            );
        }
    }

    for port_ship in entities.port_ships.values() {
        if !is_nation_active_on_side(world, &port_ship.owner_nation, side) {
            continue;
        }
        if let (Ok(coord), Ok(stats)) = (
            scenario.hex_coord(port_ship.port_hex),
            scenario.effective_naval_stats(&port_ship.unit_type_id, port_ship.refit_tier),
        ) {
            mark_persistent_disk(
                persistent_words,
                map_width,
                map_height,
                coord,
                stats.sensor_range,
            );
        }
    }

    for task_force in entities.task_forces.values() {
        if !is_nation_active_on_side(world, &task_force.owner_nation, side) {
            continue;
        }
        if let Ok(coord) = scenario.hex_coord(task_force.sea_hex) {
            let sensor_range = task_force_sensor_range(scenario, task_force);
            mark_persistent_disk(persistent_words, map_width, map_height, coord, sensor_range);
        }
    }

    for air_wing in entities.air_wings.values() {
        if !is_nation_active_on_side(world, &air_wing.owner_nation, side) {
            continue;
        }
        if let (Ok(coord), Ok(stats)) = (
            scenario.hex_coord(air_wing.airfield_hex),
            scenario.effective_air_stats(&air_wing.unit_type_id, air_wing.refit_tier),
        ) {
            mark_persistent_disk(
                persistent_words,
                map_width,
                map_height,
                coord,
                stats.sensor_range,
            );
        }
    }
}

/// Derives deterministic persistent and transient visibility for a valid active `side`.
///
/// # Errors
///
/// Returns [`crate::FowErrorCode::UnknownSide`] or [`crate::FowErrorCode::InactiveSide`] when
/// `side` is undeclared, unspawned, or vacated.
pub fn derive_side_visibility(
    world: &WorldState,
    side: &SideId,
) -> Result<SideVisibility, FowError> {
    validate_viewing_side(world, side)?;
    let scenario = world.static_scenario();
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let total_hexes = usize::from(map_width) * usize::from(map_height);
    let word_count = total_hexes.div_ceil(64);
    let mut persistent_words = vec![0_u64; word_count];
    let mut transient_words = vec![0_u64; word_count];

    apply_territory_and_facility_sensors(world, side, &mut persistent_words);
    apply_entity_sensors(world, side, &mut persistent_words);

    if let Some(reveals) = world.transient_reveals().get(side) {
        for &hex_id in reveals {
            if let Ok(hex_index) = usize::try_from(hex_id.0)
                && hex_index < total_hexes
            {
                set_bit(&mut transient_words, hex_index);
            }
        }
    }

    let mut visible_count = 0_u32;
    for (persistent_word, transient_word) in persistent_words.iter().zip(&transient_words) {
        visible_count =
            visible_count.saturating_add((persistent_word | transient_word).count_ones());
    }

    Ok(SideVisibility {
        side_id: side.clone(),
        map_width,
        map_height,
        persistent_words,
        transient_words,
        visible_count,
    })
}

/// Precomputes the maximum persistent sensor range across all declared facilities, HQs,
/// attachments, and unit/ship/air types across all legal refit tiers for `O(local_chunks)` probes.
pub(crate) fn compute_max_sensor_range(scenario: &StaticScenario) -> u8 {
    let mut max_range = FACILITY_SENSOR_RANGE
        .max(FIELD_HQ_SENSOR_RANGE)
        .max(FIXED_ATTACHMENT_SENSOR_RANGE);

    for (unit_type_id, unit_def) in &scenario.unit_types().ground {
        let max_tier = unit_def
            .tech_track
            .as_ref()
            .and_then(|track| scenario.tech().tracks.get(track))
            .map_or(0, |track_def| track_def.max_tier);
        for tier in 0..=max_tier {
            if let Ok(stats) = scenario.effective_ground_stats(unit_type_id, tier) {
                max_range = max_range.max(stats.sensor_range);
            }
        }
    }

    for (ship_type_id, ship_def) in &scenario.unit_types().naval {
        let max_tier = ship_def
            .tech_track
            .as_ref()
            .and_then(|track| scenario.tech().tracks.get(track))
            .map_or(0, |track_def| track_def.max_tier);
        for tier in 0..=max_tier {
            if let Ok(stats) = scenario.effective_naval_stats(ship_type_id, tier) {
                max_range = max_range.max(stats.sensor_range);
            }
        }
    }

    for (air_type_id, air_def) in &scenario.unit_types().air {
        let max_tier = air_def
            .tech_track
            .as_ref()
            .and_then(|track| scenario.tech().tracks.get(track))
            .map_or(0, |track_def| track_def.max_tier);
        for tier in 0..=max_tier {
            if let Ok(stats) = scenario.effective_air_stats(air_type_id, tier) {
                max_range = max_range.max(stats.sensor_range);
            }
        }
    }

    max_range
}

/// Checks whether any entity inside `chunk_id` grants `side` persistent vision over `target_coord`.
fn chunk_grants_visibility(
    world: &WorldState,
    side: &SideId,
    chunk_id: ChunkId,
    target_coord: HexCoord,
) -> bool {
    let Some(chunk) = world.dynamic_chunk(chunk_id) else {
        return false;
    };
    let scenario = world.static_scenario();
    let entities = world.entities();

    for attachment_id in chunk.fixed_attachments {
        if let Some(attachment) = entities.fixed_attachments.get(attachment_id)
            && is_power_active_on_side(world, &attachment.owner_power, side)
            && let Ok(coord) = scenario.hex_coord(attachment.hex)
            && hex_distance(coord, target_coord) <= u32::from(FIXED_ATTACHMENT_SENSOR_RANGE)
        {
            return true;
        }
    }

    for node_id in chunk.field_hqs {
        if let Some(node) = entities.command_nodes.get(node_id)
            && let CommandNodeKind::FieldHq { hex } = node.kind
            && is_power_active_on_side(world, &node.major_power_id, side)
            && hex_distance(hex, target_coord) <= u32::from(FIELD_HQ_SENSOR_RANGE)
        {
            return true;
        }
    }

    for unit_id in chunk.ground_units {
        if let Some(unit) = entities.ground_units.get(unit_id)
            && let GroundUnitLocation::LandHex { hex } = unit.location
            && is_nation_active_on_side(world, &unit.owner_nation, side)
            && let (Ok(coord), Ok(stats)) = (
                scenario.hex_coord(hex),
                scenario.effective_ground_stats(&unit.unit_type_id, unit.refit_tier),
            )
            && hex_distance(coord, target_coord) <= u32::from(stats.sensor_range)
        {
            return true;
        }
    }

    for ship_id in chunk.port_ships {
        if let Some(ship) = entities.port_ships.get(ship_id)
            && is_nation_active_on_side(world, &ship.owner_nation, side)
            && let (Ok(coord), Ok(stats)) = (
                scenario.hex_coord(ship.port_hex),
                scenario.effective_naval_stats(&ship.unit_type_id, ship.refit_tier),
            )
            && hex_distance(coord, target_coord) <= u32::from(stats.sensor_range)
        {
            return true;
        }
    }

    for task_force_id in chunk.task_forces {
        if let Some(task_force) = entities.task_forces.get(task_force_id)
            && is_nation_active_on_side(world, &task_force.owner_nation, side)
            && let Ok(coord) = scenario.hex_coord(task_force.sea_hex)
            && hex_distance(coord, target_coord)
                <= u32::from(task_force_sensor_range(scenario, task_force))
        {
            return true;
        }
    }

    for air_wing_id in chunk.air_wings {
        if let Some(air_wing) = entities.air_wings.get(air_wing_id)
            && is_nation_active_on_side(world, &air_wing.owner_nation, side)
            && let (Ok(coord), Ok(stats)) = (
                scenario.hex_coord(air_wing.airfield_hex),
                scenario.effective_air_stats(&air_wing.unit_type_id, air_wing.refit_tier),
            )
            && hex_distance(coord, target_coord) <= u32::from(stats.sensor_range)
        {
            return true;
        }
    }

    false
}

/// Evaluates whether `target_hex` is visible to `side` in `O(local_chunks)` time without
/// allocating a full-map [`SideVisibility`] mask or reading `FowTracker` caches (`§2.4 #7`).
pub(crate) fn probe_hex_visible_for_side(
    world: &WorldState,
    side: &SideId,
    target_hex: HexId,
    max_sensor_range: u8,
) -> bool {
    let scenario = world.static_scenario();
    let Ok(target_coord) = scenario.hex_coord(target_hex) else {
        return false;
    };

    if world
        .transient_reveals()
        .get(side)
        .is_some_and(|reveals| reveals.contains(&target_hex))
    {
        return true;
    }

    if let (Ok(static_hex), Ok(dynamic_hex)) = (
        scenario.static_hex(target_hex),
        world.hex_dynamic(target_hex),
    ) && static_hex.terrain.is_land()
        && let Some(owner_slot) = dynamic_hex.owner
        && let Ok(owner_nation) = scenario.nation_for_slot(owner_slot)
        && is_nation_active_on_side(world, owner_nation, side)
    {
        return true;
    }

    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let mut facility_visible = false;
    for_each_hex_in_radius(
        map_width,
        map_height,
        target_coord,
        FACILITY_SENSOR_RANGE,
        |candidate_hex, _| {
            if facility_visible {
                return;
            }
            if let (Ok(static_hex), Ok(dynamic_hex)) = (
                scenario.static_hex(candidate_hex),
                world.hex_dynamic(candidate_hex),
            ) && static_hex.terrain.is_land()
                && has_persistent_facility(scenario, candidate_hex)
                && let Some(owner_slot) = dynamic_hex.owner
                && let Ok(owner_nation) = scenario.nation_for_slot(owner_slot)
                && is_nation_active_on_side(world, owner_nation, side)
            {
                facility_visible = true;
            }
        },
    );
    if facility_visible {
        return true;
    }

    if map_width == 0 || map_height == 0 {
        return false;
    }
    let radius_u16 = u16::from(max_sensor_range);
    let min_chunk_x = target_coord.x.saturating_sub(radius_u16) / CHUNK_SIZE;
    let max_chunk_x = target_coord.x.saturating_add(radius_u16).min(map_width - 1) / CHUNK_SIZE;
    let min_chunk_y = target_coord.y.saturating_sub(radius_u16) / CHUNK_SIZE;
    let max_chunk_y = target_coord
        .y
        .saturating_add(radius_u16)
        .min(map_height - 1)
        / CHUNK_SIZE;
    let chunk_cols = scenario.chunk_cols();

    for chunk_y in min_chunk_y..=max_chunk_y {
        for chunk_x in min_chunk_x..=max_chunk_x {
            let chunk_id = ChunkId(u32::from(chunk_y) * u32::from(chunk_cols) + u32::from(chunk_x));
            if chunk_grants_visibility(world, side, chunk_id, target_coord) {
                return true;
            }
        }
    }

    false
}

/// Atomically records transient recon reveals for `side` across `hexes`, returning the count of
/// newly added hexes not previously present in `side`'s transient reveal set.
///
/// # Errors
///
/// Fails closed atomically with zero partial writes on [`crate::FowErrorCode::UnknownSide`],
/// [`crate::FowErrorCode::InactiveSide`], or [`crate::FowErrorCode::OutOfBounds`].
pub fn apply_recon_sweep(
    world: &mut WorldState,
    side: &SideId,
    hexes: &[HexId],
) -> Result<u32, FowError> {
    validate_viewing_side(world, side)?;
    for &hex_id in hexes {
        if world.static_scenario().static_hex(hex_id).is_err() {
            return Err(FowError::new(
                FowErrorCode::OutOfBounds,
                "recon sweep hex identifier is out of bounds",
            ));
        }
    }

    let existing_reveals = world.transient_reveals().get(side);
    let mut newly_added_hexes: BTreeSet<HexId> = BTreeSet::new();
    for &hex_id in hexes {
        let already_revealed = existing_reveals.is_some_and(|set| set.contains(&hex_id));
        if !already_revealed {
            newly_added_hexes.insert(hex_id);
        }
    }
    let added_count = u32::try_from(newly_added_hexes.len()).map_err(|_| {
        FowError::new(
            FowErrorCode::IntegerOverflow,
            "newly added recon reveal count exceeded u32",
        )
    })?;

    world.apply_transient_reveals(side, hexes).map_err(|_| {
        FowError::new(
            FowErrorCode::SimCoreError,
            "failed to apply transient reveals to world state",
        )
    })?;

    Ok(added_count)
}

/// Records transient recon reveals for `side` across all in-bounds hexes within `radius` of
/// `center`, clamping off-map disk hexes cleanly and returning the newly added hex count.
///
/// # Errors
///
/// Fails closed with [`crate::FowErrorCode::UnknownSide`], [`crate::FowErrorCode::InactiveSide`],
/// or [`crate::FowErrorCode::OutOfBounds`] (strictly when `center` is out of bounds).
pub fn apply_recon_sweep_radius(
    world: &mut WorldState,
    side: &SideId,
    center: HexId,
    radius: u8,
) -> Result<u32, FowError> {
    validate_viewing_side(world, side)?;
    let center_coord = world.hex_coord(center).map_err(|_| {
        FowError::new(
            FowErrorCode::OutOfBounds,
            "recon sweep center hex identifier is out of bounds",
        )
    })?;
    let map_width = world.static_scenario().map_width();
    let map_height = world.static_scenario().map_height();

    let mut disk_hexes = Vec::new();
    for_each_hex_in_radius(map_width, map_height, center_coord, radius, |hex_id, _| {
        disk_hexes.push(hex_id);
    });

    apply_recon_sweep(world, side, &disk_hexes)
}

/// Clears all turn-scoped transient reveals for an active `side`.
///
/// # Errors
///
/// Returns [`crate::FowErrorCode::UnknownSide`] or [`crate::FowErrorCode::InactiveSide`] on
/// invalid or vacated sides.
pub fn clear_side_transient_reveals(world: &mut WorldState, side: &SideId) -> Result<(), FowError> {
    validate_viewing_side(world, side)?;
    world.clear_transient_reveals(side).map_err(|_| {
        FowError::new(
            FowErrorCode::SimCoreError,
            "failed to clear transient reveals in world state",
        )
    })
}

/// Returns `Ok(true)` iff no non-capitulated `MajorPowerId` on `power`'s side is lexicographically
/// greater than `power`.
///
/// # Errors
///
/// Returns [`crate::FowErrorCode::UnknownPower`] when `power` does not exist in `world`.
pub fn is_last_active_power_on_side(
    world: &WorldState,
    power: &MajorPowerId,
) -> Result<bool, FowError> {
    let power_state = world
        .diplomacy_weather()
        .major_powers
        .get(power)
        .ok_or_else(|| {
            FowError::new(
                FowErrorCode::UnknownPower,
                "major power does not exist in world state",
            )
        })?;
    let side_id = &power_state.side_id;
    let has_later_active_power =
        world
            .diplomacy_weather()
            .major_powers
            .iter()
            .any(|(other_power, other_state)| {
                &other_state.side_id == side_id && !other_state.capitulated && other_power > power
            });
    Ok(!has_later_active_power)
}

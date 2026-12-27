//! Per-side persistent and transient visibility masks, targeted single-hex visibility probes,
//! and reconnaissance lifecycle helpers (`CINV-1`, `RSK-057`, `RSK-073`, `RSK-075`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sim_core::{
    CHUNK_SIZE, ChunkId, CommandNodeKind, GroundUnitLocation, HexCoord, HexId, MajorPowerId,
    NationId, PlayableSide, SideDef, SideId, StaticScenario, TaskForceState, TechTrackId,
    WorldState, hex_distance,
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
        let raw_min_row = center_r + min_delta_r + row_shift;
        let raw_max_row = center_r + max_delta_r + row_shift;
        if raw_max_row < 0 || raw_min_row > max_y_i32 {
            continue;
        }
        let min_row_i32 = raw_min_row.clamp(0, max_y_i32);
        let max_row_i32 = raw_max_row.clamp(0, max_y_i32);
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

/// Marks persistent sensor disks for active fixed attachments and on-map `FieldHq` nodes on `side`.
fn apply_fixed_and_hq_sensors(world: &WorldState, side: &SideId, persistent_words: &mut [u64]) {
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
}

/// Marks persistent sensor disks for active land-deployed ground units on `side`.
fn apply_ground_unit_sensors(world: &WorldState, side: &SideId, persistent_words: &mut [u64]) {
    let scenario = world.static_scenario();
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();

    for ground_unit in world.entities().ground_units.values() {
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
}

/// Marks persistent sensor disks for active port ships and sea task forces on `side`.
fn apply_naval_sensors(world: &WorldState, side: &SideId, persistent_words: &mut [u64]) {
    let scenario = world.static_scenario();
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();
    let entities = world.entities();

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
}

/// Marks persistent sensor disks for active airfield-based air wings on `side`.
fn apply_air_wing_sensors(world: &WorldState, side: &SideId, persistent_words: &mut [u64]) {
    let scenario = world.static_scenario();
    let map_width = scenario.map_width();
    let map_height = scenario.map_height();

    for air_wing in world.entities().air_wings.values() {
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

/// Marks persistent sensor disks for active fixed attachments, Field HQs, ground units, naval
/// vessels, and air wings belonging to `side`.
fn apply_entity_sensors(world: &WorldState, side: &SideId, persistent_words: &mut [u64]) {
    apply_fixed_and_hq_sensors(world, side, persistent_words);
    apply_ground_unit_sensors(world, side, persistent_words);
    apply_naval_sensors(world, side, persistent_words);
    apply_air_wing_sensors(world, side, persistent_words);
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

/// Resolves the maximum upgrade tier declared for an optional technology track.
fn track_max_tier(scenario: &StaticScenario, tech_track: Option<&TechTrackId>) -> u8 {
    tech_track
        .and_then(|track| scenario.tech().tracks.get(track))
        .map_or(0, |track_definition| track_definition.max_tier)
}

/// Precomputes the maximum persistent sensor range across all declared facilities, HQs,
/// attachments, and unit/ship/air types across all legal refit tiers for `O(local_chunks)` probes.
pub(crate) fn compute_max_sensor_range(scenario: &StaticScenario) -> u8 {
    let mut max_range = FACILITY_SENSOR_RANGE
        .max(FIELD_HQ_SENSOR_RANGE)
        .max(FIXED_ATTACHMENT_SENSOR_RANGE);

    for (unit_type_id, unit_definition) in &scenario.unit_types().ground {
        let max_tier = track_max_tier(scenario, unit_definition.tech_track.as_ref());
        for tier in 0..=max_tier {
            if let Ok(stats) = scenario.effective_ground_stats(unit_type_id, tier) {
                max_range = max_range.max(stats.sensor_range);
            }
        }
    }

    for (ship_type_id, ship_definition) in &scenario.unit_types().naval {
        let max_tier = track_max_tier(scenario, ship_definition.tech_track.as_ref());
        for tier in 0..=max_tier {
            if let Ok(stats) = scenario.effective_naval_stats(ship_type_id, tier) {
                max_range = max_range.max(stats.sensor_range);
            }
        }
    }

    for (air_type_id, air_definition) in &scenario.unit_types().air {
        let max_tier = track_max_tier(scenario, air_definition.tech_track.as_ref());
        for tier in 0..=max_tier {
            if let Ok(stats) = scenario.effective_air_stats(air_type_id, tier) {
                max_range = max_range.max(stats.sensor_range);
            }
        }
    }

    max_range
}

/// Checks whether fixed attachments or Field HQs inside `chunk` illuminate `target_coord`.
fn chunk_fixed_or_hq_grants_visibility(
    world: &WorldState,
    side: &SideId,
    chunk: sim_core::DynamicChunkRef<'_>,
    target_coord: HexCoord,
) -> bool {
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

    false
}

/// Checks whether ground units or air wings inside `chunk` illuminate `target_coord`.
fn chunk_ground_or_air_grants_visibility(
    world: &WorldState,
    side: &SideId,
    chunk: sim_core::DynamicChunkRef<'_>,
    target_coord: HexCoord,
) -> bool {
    let scenario = world.static_scenario();
    let entities = world.entities();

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

/// Checks whether port ships or task forces inside `chunk` illuminate `target_coord`.
fn chunk_naval_grants_visibility(
    world: &WorldState,
    side: &SideId,
    chunk: sim_core::DynamicChunkRef<'_>,
    target_coord: HexCoord,
) -> bool {
    let scenario = world.static_scenario();
    let entities = world.entities();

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

    false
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
    chunk_fixed_or_hq_grants_visibility(world, side, chunk, target_coord)
        || chunk_ground_or_air_grants_visibility(world, side, chunk, target_coord)
        || chunk_naval_grants_visibility(world, side, chunk, target_coord)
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

#[cfg(test)]
mod tests {
    //! Crate-internal parity tests proving `probe_hex_visible_for_side` matches
    //! `derive_side_visibility::is_visible` bit-for-bit across `16x16` chunk boundaries for all
    //! eight persistent sensor sources, transient reveals, and capitulated-entity exclusion
    //! (`§2.4 #2`, `§2.4 #7`, `INV-1`).

    use std::collections::{BTreeMap, BTreeSet};

    use scenario_schema::{
        AirWingPlacement, AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec,
        CanonicalHexOverride, CommandNodeDef, CommandNodeId, CommandNodeKind, EconomySpec,
        EventsSpec, FactionsSpec, FactoryRules, FixedAttachmentPlacement, GroundUnitPlacement,
        GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef, MapBundle, MaterialId,
        NationEconomyInit, NationId, NavalShipClass, NavalShipPlacement, NavalShipTypeDef, OobSpec,
        PlayableSide, PortShipPlacement, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId,
        RolesSpec, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SeaZoneDef, Season, SideDef,
        SideId, StaffStageDef, StaffStagePhase, TaskForcePlacement, TechSpec, TechTierModifiers,
        TechTrackDef, TerrainType, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef,
    };
    use sim_core::{VeterancyXp, WorldState};

    use super::{
        apply_recon_sweep, compute_max_sensor_range, derive_side_visibility,
        probe_hex_visible_for_side,
    };

    const PARITY_MAP_WIDTH: u16 = 32;
    const PARITY_MAP_HEIGHT: u16 = 32;

    /// Parses a validated scenario identifier from a string literal in visibility tests.
    fn parse_id<T>(raw: &str) -> T
    where
        T: std::str::FromStr,
        T::Err: std::fmt::Debug,
    {
        raw.parse().expect("valid visibility test slug")
    }

    /// Computes a row-major [`HexId`] on the `32x32` multi-chunk parity map.
    const fn parity_hex_id(column: u16, row: u16) -> HexId {
        HexId((row as u32) * (PARITY_MAP_WIDTH as u32) + (column as u32))
    }

    /// Builds a `NationId::Major` reference from a power slug.
    fn major_nation(power_slug: &str) -> NationId {
        NationId::Major {
            id: parse_id(power_slug),
        }
    }

    /// Builds the `32x32` (`2x2` chunk) map and temperate weather spec for sensor-parity testing.
    fn build_parity_map_and_weather() -> (MapBundle, WeatherSpec) {
        let mut hex_overrides = BTreeMap::new();
        for row in 19..=27 {
            for column in 16..=21 {
                hex_overrides.insert(
                    parity_hex_id(column, row),
                    CanonicalHexOverride {
                        terrain: Some(TerrainType::Coastal),
                        sea_zone_id: Some(parse_id("channel")),
                        ..CanonicalHexOverride::default()
                    },
                );
            }
        }

        let land_seeds: &[(u16, u16, &str, u8, u8, u8)] = &[
            (2, 2, "uk", 0, 0, 0),
            (15, 2, "uk", 0, 0, 1),
            (5, 15, "uk", 0, 0, 0),
            (15, 8, "uk", 0, 0, 0),
            (15, 15, "uk", 0, 0, 0),
            (15, 22, "uk", 1, 0, 0),
            (25, 17, "uk", 0, 1, 0),
            (28, 2, "france", 0, 0, 0),
            (25, 5, "france", 0, 0, 0),
            (28, 6, "france", 0, 0, 1),
            (28, 10, "france", 0, 0, 0),
            (22, 22, "france", 1, 0, 0),
            (28, 26, "france", 0, 1, 0),
            (31, 0, "germany", 0, 0, 0),
        ];
        for &(column, row, owner, port_level, airfield_level, depot_level) in land_seeds {
            hex_overrides.insert(
                parity_hex_id(column, row),
                CanonicalHexOverride {
                    initial_owner: Some(major_nation(owner)),
                    port_level,
                    airfield_level,
                    depot_level,
                    ..CanonicalHexOverride::default()
                },
            );
        }

        let map = MapBundle {
            width: PARITY_MAP_WIDTH,
            height: PARITY_MAP_HEIGHT,
            default_terrain: TerrainType::Plains,
            default_weather_zone: parse_id("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::from([(
                parse_id("channel"),
                SeaZoneDef {
                    name: "Channel".to_owned(),
                    adjacent_sea_zones: BTreeSet::new(),
                },
            )]),
            hex_overrides,
        };
        let transitions = BTreeMap::from([
            (Season::Spring, [10_000, 0, 0, 0]),
            (Season::Summer, [10_000, 0, 0, 0]),
            (Season::Autumn, [10_000, 0, 0, 0]),
            (Season::Winter, [10_000, 0, 0, 0]),
        ]);
        let weather = WeatherSpec {
            zones: BTreeMap::from([(
                parse_id("temperate"),
                WeatherZoneDef {
                    name: "Temperate".to_owned(),
                    initial_weather: WeatherState::Clear,
                    transitions,
                },
            )]),
        };
        (map, weather)
    }

    /// Builds `allies` (`uk` + capitulating `france`) and `axis` (`germany`) factions.
    fn build_parity_factions() -> FactionsSpec {
        FactionsSpec {
            sides: BTreeMap::from([
                (
                    parse_id("allies"),
                    SideDef::Playable {
                        side: PlayableSide::Allies,
                    },
                ),
                (
                    parse_id("axis"),
                    SideDef::Playable {
                        side: PlayableSide::Axis,
                    },
                ),
            ]),
            major_powers: BTreeMap::from([
                (
                    parse_id("uk"),
                    MajorPowerDef {
                        side_id: parse_id("allies"),
                        initial_belligerent: true,
                        initial_morale_bps: 8_000,
                        initial_mobilization_bps: 6_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(2, 2),
                    },
                ),
                (
                    parse_id("france"),
                    MajorPowerDef {
                        side_id: parse_id("allies"),
                        initial_belligerent: true,
                        initial_morale_bps: 7_000,
                        initial_mobilization_bps: 5_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(28, 2),
                    },
                ),
                (
                    parse_id("germany"),
                    MajorPowerDef {
                        side_id: parse_id("axis"),
                        initial_belligerent: true,
                        initial_morale_bps: 8_000,
                        initial_mobilization_bps: 6_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(31, 0),
                    },
                ),
            ]),
            minor_nations: BTreeMap::new(),
        }
    }

    /// Builds tech track and unit templates exercising tiered ground, naval, and air sensor ranges.
    fn build_parity_tech_and_unit_types() -> (TechSpec, UnitTypesSpec) {
        let tech = TechSpec {
            tracks: BTreeMap::from([(
                parse_id("radar_track"),
                TechTrackDef {
                    max_tier: 2,
                    tier_costs_ic: vec![50, 100],
                    tier_modifiers: vec![
                        TechTierModifiers {
                            attack_bonus_bps: 0,
                            defense_bonus_bps: 0,
                            movement_bonus: 0,
                            range_bonus: 0,
                            sensor_bonus: 1,
                            ic_efficiency_bps: 0,
                        },
                        TechTierModifiers {
                            attack_bonus_bps: 0,
                            defense_bonus_bps: 0,
                            movement_bonus: 0,
                            range_bonus: 0,
                            sensor_bonus: 2,
                            ic_efficiency_bps: 0,
                        },
                    ],
                },
            )]),
            national_affinities: BTreeMap::new(),
            initial_tech_tiers: BTreeMap::new(),
        };
        let unit_types = UnitTypesSpec {
            ground: BTreeMap::from([(
                parse_id("recon_div"),
                GroundUnitTypeDef {
                    max_strength: 100,
                    soft_attack: 10,
                    hard_attack: 4,
                    hardness_bps: 1_000,
                    defense: 10,
                    movement_points: 3,
                    sensor_range: 1,
                    supply_use: 1,
                    fuel_use: 0,
                    ic_cost: 10,
                    manpower_cost: 500,
                    material_costs: BTreeMap::new(),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: Some(parse_id("radar_track")),
                },
            )]),
            naval: BTreeMap::from([
                (
                    parse_id("cruiser"),
                    NavalShipTypeDef {
                        max_hp: 100,
                        surface_attack: 10,
                        anti_air: 5,
                        asw: 5,
                        armor: 5,
                        speed_knots: 6,
                        range_hexes: 8,
                        sensor_range: 2,
                        fuel_use: 1,
                        ship_class: NavalShipClass::Surface,
                        amphibious_capacity: 0,
                        ic_cost: 20,
                        manpower_cost: 200,
                        material_costs: BTreeMap::new(),
                        refit_material_costs: BTreeMap::new(),
                        tech_track: None,
                    },
                ),
                (
                    parse_id("scout_cruiser"),
                    NavalShipTypeDef {
                        max_hp: 100,
                        surface_attack: 8,
                        anti_air: 5,
                        asw: 6,
                        armor: 4,
                        speed_knots: 7,
                        range_hexes: 10,
                        sensor_range: 3,
                        fuel_use: 1,
                        ship_class: NavalShipClass::Surface,
                        amphibious_capacity: 0,
                        ic_cost: 24,
                        manpower_cost: 200,
                        material_costs: BTreeMap::new(),
                        refit_material_costs: BTreeMap::new(),
                        tech_track: None,
                    },
                ),
            ]),
            air: BTreeMap::from([(
                parse_id("recon_wing"),
                AirWingTypeDef {
                    max_strength: 100,
                    air_attack: 8,
                    ground_attack: 4,
                    naval_attack: 4,
                    strategic_bombing: 0,
                    defense: 8,
                    range_hexes: 6,
                    sensor_range: 4,
                    fuel_use: 1,
                    ic_cost: 18,
                    manpower_cost: 150,
                    material_costs: BTreeMap::new(),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            )]),
        };
        (tech, unit_types)
    }

    /// Builds command nodes and all six entity classes for both active `uk` and capitulated `france`.
    fn build_parity_oob() -> OobSpec {
        let command_nodes = BTreeMap::from([
            (
                parse_id("uk_high"),
                CommandNodeDef {
                    major_power_id: parse_id("uk"),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            ),
            (
                parse_id("uk_theater"),
                CommandNodeDef {
                    major_power_id: parse_id("uk"),
                    parent: Some(parse_id("uk_high")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            ),
            (
                parse_id("uk_field_hq"),
                CommandNodeDef {
                    major_power_id: parse_id("uk"),
                    parent: Some(parse_id("uk_theater")),
                    kind: CommandNodeKind::FieldHq {
                        hex: HexCoord::new(15, 8),
                    },
                },
            ),
            (
                parse_id("france_high"),
                CommandNodeDef {
                    major_power_id: parse_id("france"),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            ),
            (
                parse_id("france_theater"),
                CommandNodeDef {
                    major_power_id: parse_id("france"),
                    parent: Some(parse_id("france_high")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            ),
            (
                parse_id("france_field_hq"),
                CommandNodeDef {
                    major_power_id: parse_id("france"),
                    parent: Some(parse_id("france_theater")),
                    kind: CommandNodeKind::FieldHq {
                        hex: HexCoord::new(28, 10),
                    },
                },
            ),
            (
                parse_id("germany_high"),
                CommandNodeDef {
                    major_power_id: parse_id("germany"),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            ),
            (
                parse_id("germany_theater"),
                CommandNodeDef {
                    major_power_id: parse_id("germany"),
                    parent: Some(parse_id("germany_high")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            ),
        ]);

        OobSpec {
            command_nodes,
            ground_units: BTreeMap::from([
                (
                    parse_id("uk_recon_1"),
                    GroundUnitPlacement {
                        unit_type_id: parse_id("recon_div"),
                        owner_nation: major_nation("uk"),
                        command_node_id: parse_id("uk_theater"),
                        hex: HexCoord::new(15, 15),
                        strength_bps: 10_000,
                        experience_bps: 0,
                    },
                ),
                (
                    parse_id("france_recon_1"),
                    GroundUnitPlacement {
                        unit_type_id: parse_id("recon_div"),
                        owner_nation: major_nation("france"),
                        command_node_id: parse_id("france_theater"),
                        hex: HexCoord::new(25, 5),
                        strength_bps: 10_000,
                        experience_bps: 0,
                    },
                ),
            ]),
            port_ships: BTreeMap::from([
                (
                    parse_id("uk_port_cruiser"),
                    PortShipPlacement {
                        unit_type_id: parse_id("cruiser"),
                        owner_nation: major_nation("uk"),
                        command_node_id: parse_id("uk_theater"),
                        port_hex: HexCoord::new(15, 22),
                        hp_bps: 10_000,
                    },
                ),
                (
                    parse_id("france_port_cruiser"),
                    PortShipPlacement {
                        unit_type_id: parse_id("cruiser"),
                        owner_nation: major_nation("france"),
                        command_node_id: parse_id("france_theater"),
                        port_hex: HexCoord::new(22, 22),
                        hp_bps: 10_000,
                    },
                ),
            ]),
            task_forces: BTreeMap::from([
                (
                    parse_id("uk_task_force"),
                    TaskForcePlacement {
                        owner_nation: major_nation("uk"),
                        command_node_id: parse_id("uk_theater"),
                        sea_hex: HexCoord::new(17, 26),
                        ships: BTreeMap::from([
                            (
                                parse_id("uk_tf_cruiser"),
                                NavalShipPlacement {
                                    unit_type_id: parse_id("cruiser"),
                                    hp_bps: 10_000,
                                },
                            ),
                            (
                                parse_id("uk_tf_scout"),
                                NavalShipPlacement {
                                    unit_type_id: parse_id("scout_cruiser"),
                                    hp_bps: 10_000,
                                },
                            ),
                        ]),
                    },
                ),
                (
                    parse_id("france_task_force"),
                    TaskForcePlacement {
                        owner_nation: major_nation("france"),
                        command_node_id: parse_id("france_theater"),
                        sea_hex: HexCoord::new(19, 20),
                        ships: BTreeMap::from([(
                            parse_id("france_tf_scout"),
                            NavalShipPlacement {
                                unit_type_id: parse_id("scout_cruiser"),
                                hp_bps: 10_000,
                            },
                        )]),
                    },
                ),
            ]),
            air_wings: BTreeMap::from([
                (
                    parse_id("uk_recon_wing"),
                    AirWingPlacement {
                        unit_type_id: parse_id("recon_wing"),
                        owner_nation: major_nation("uk"),
                        command_node_id: parse_id("uk_theater"),
                        airfield_hex: HexCoord::new(25, 17),
                        strength_bps: 10_000,
                    },
                ),
                (
                    parse_id("france_recon_wing"),
                    AirWingPlacement {
                        unit_type_id: parse_id("recon_wing"),
                        owner_nation: major_nation("france"),
                        command_node_id: parse_id("france_theater"),
                        airfield_hex: HexCoord::new(28, 26),
                        strength_bps: 10_000,
                    },
                ),
            ]),
            fixed_attachments: vec![
                FixedAttachmentPlacement {
                    id: parse_id("france_fort_capital"),
                    owner_power: parse_id("france"),
                    hex: HexCoord::new(28, 2),
                    fort_bonus: 1,
                    aa_rating: 1,
                    coastal_battery: 0,
                },
                FixedAttachmentPlacement {
                    id: parse_id("uk_fort_border"),
                    owner_power: parse_id("uk"),
                    hex: HexCoord::new(5, 15),
                    fort_bonus: 1,
                    aa_rating: 1,
                    coastal_battery: 0,
                },
            ],
            minor_mobilization_forces: BTreeMap::new(),
        }
    }

    /// Builds economy stockpiles and staff roles for `uk`, `france`, and `germany`.
    fn build_parity_economy_and_roles() -> (EconomySpec, RolesSpec) {
        let raw_materials: MaterialId = parse_id("raw_materials");
        let make_stockpile = || NationEconomyInit {
            materials: BTreeMap::from([(raw_materials.clone(), 50)]),
            fuel: 50,
            manpower: 1_000,
        };
        let economy = EconomySpec {
            initial_stockpiles: BTreeMap::from([
                (parse_id("uk"), make_stockpile()),
                (parse_id("france"), make_stockpile()),
                (parse_id("germany"), make_stockpile()),
            ]),
            factory_rules: FactoryRules {
                ic_per_military_factory: 10,
                input_recipe: BTreeMap::from([(raw_materials, 1)]),
                conversion_ic_cost: 20,
                min_mobilization_bps_for_conversion: 4_000,
                new_military_factory_ic_cost: 50,
                mine_build_ic_cost: 30,
                infra_repair_ic_cost: 10,
            },
            deposit_hexes: BTreeMap::new(),
            convoy_routes: BTreeMap::new(),
        };

        let make_power_roles = |prefix: &str, high_command: &str, theater: &str| {
            let high_command_id: CommandNodeId = parse_id(high_command);
            BTreeMap::from([
                (
                    parse_id::<RoleId>(&format!("{prefix}_civilian")),
                    RoleBindingDef {
                        archetype: RoleArchetype::CivilianLeadership,
                        command_node_id: high_command_id.clone(),
                    },
                ),
                (
                    parse_id::<RoleId>(&format!("{prefix}_intel")),
                    RoleBindingDef {
                        archetype: RoleArchetype::IntelligenceOffice,
                        command_node_id: high_command_id.clone(),
                    },
                ),
                (
                    parse_id::<RoleId>(&format!("{prefix}_high_command")),
                    RoleBindingDef {
                        archetype: RoleArchetype::HighCommand,
                        command_node_id: high_command_id,
                    },
                ),
                (
                    parse_id::<RoleId>(&format!("{prefix}_theater_role")),
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: parse_id(theater),
                    },
                ),
            ])
        };
        let roles = RolesSpec {
            staff_cycle: vec![
                StaffStageDef {
                    stage_id: parse_id("stage_report"),
                    phase: StaffStagePhase::Report,
                    roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
                },
                StaffStageDef {
                    stage_id: parse_id("stage_strategic"),
                    phase: StaffStagePhase::Strategic,
                    roles: BTreeSet::from([
                        RoleArchetype::CivilianLeadership,
                        RoleArchetype::IntelligenceOffice,
                        RoleArchetype::HighCommand,
                    ]),
                },
                StaffStageDef {
                    stage_id: parse_id("stage_operational"),
                    phase: StaffStagePhase::Operational,
                    roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
                },
            ],
            power_roles: BTreeMap::from([
                (
                    parse_id("uk"),
                    make_power_roles("uk", "uk_high", "uk_theater"),
                ),
                (
                    parse_id("france"),
                    make_power_roles("france", "france_high", "france_theater"),
                ),
                (
                    parse_id("germany"),
                    make_power_roles("germany", "germany_high", "germany_theater"),
                ),
            ]),
        };
        (economy, roles)
    }

    /// Constructs the `32x32` multi-chunk parity world with upgraded ground `refit_tier`,
    /// transient reveal, and capitulated `france`.
    fn build_multi_chunk_parity_world() -> WorldState {
        let (map, weather) = build_parity_map_and_weather();
        let (tech, unit_types) = build_parity_tech_and_unit_types();
        let (economy, roles) = build_parity_economy_and_roles();
        let bundle = ScenarioBundle {
            meta: ScenarioMeta {
                scenario_id: "visibility_probe_parity".to_owned(),
                schema_version: SCHEMA_VERSION.to_owned(),
                ruleset_version: RULESET_VERSION.to_owned(),
                canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
                calendar: CalendarSpec {
                    start_year: 1939,
                    start_month: 9,
                    start_day: 1,
                    days_per_round: 14,
                    max_rounds: 20,
                },
            },
            map,
            weather,
            factions: build_parity_factions(),
            unit_types,
            oob: build_parity_oob(),
            economy,
            tech,
            events: EventsSpec {
                events: BTreeMap::new(),
            },
            roles,
        };

        let mut world =
            WorldState::from_scenario(bundle, 801).expect("multi-chunk parity world must build");
        world
            .set_ground_unit_strength_and_xp(
                &parse_id("uk_recon_1"),
                10_000,
                VeterancyXp::ZERO,
                Some(2),
                None,
            )
            .expect("upgrade uk_recon_1 to refit_tier 2");
        apply_recon_sweep(&mut world, &parse_id("allies"), &[parity_hex_id(30, 30)])
            .expect("apply isolated transient reveal");
        world
            .capitulate_nation(&major_nation("france"))
            .expect("capitulate france to verify capitulated-entity exclusion");
        world
    }

    /// Proves `probe_hex_visible_for_side` matches `derive_side_visibility::is_visible` across all
    /// `1,024` hexes of a `2x2`-chunk (`32x32`) map crossing `16x16` boundaries for all eight
    /// persistent sensor sources, transient reveals, and capitulated-entity exclusion (`CODE-006`).
    #[test]
    fn probe_hex_visible_matches_derive_side_visibility_across_multi_chunk_boundaries() {
        let world = build_multi_chunk_parity_world();
        let max_sensor_range = compute_max_sensor_range(world.static_scenario());
        assert_eq!(max_sensor_range, 4);

        let allies: SideId = parse_id("allies");
        let axis: SideId = parse_id("axis");
        let total_hexes = u32::from(PARITY_MAP_WIDTH) * u32::from(PARITY_MAP_HEIGHT);

        for side in [&allies, &axis] {
            let derived_visibility =
                derive_side_visibility(&world, side).expect("derive visibility");
            for raw_hex_index in 0..total_hexes {
                let hex_id = HexId(raw_hex_index);
                assert_eq!(
                    probe_hex_visible_for_side(&world, side, hex_id, max_sensor_range),
                    derived_visibility.is_visible(hex_id),
                    "probe/derive mismatch for side `{side:?}` at {hex_id:?}"
                );
            }
        }

        // Spot-verify each of the 8 persistent sources + transient reveal crosses chunk boundaries.
        let allies_expected_visible = [
            ("bare_owned_hex", parity_hex_id(2, 2)),
            ("facility_across_x_chunk", parity_hex_id(16, 2)),
            ("fixed_attachment_across_y_chunk", parity_hex_id(5, 16)),
            ("field_hq_across_x_chunk", parity_hex_id(16, 8)),
            (
                "refit_ground_unit_across_diagonal_chunk",
                parity_hex_id(16, 17),
            ),
            (
                "port_ship_beyond_facility_across_x_chunk",
                parity_hex_id(17, 22),
            ),
            ("task_force_across_x_chunk", parity_hex_id(14, 26)),
            ("air_wing_across_y_chunk", parity_hex_id(25, 13)),
            ("transient_reveal", parity_hex_id(30, 30)),
        ];
        for (source_label, hex_id) in allies_expected_visible {
            assert!(
                probe_hex_visible_for_side(&world, &allies, hex_id, max_sensor_range),
                "expected visible for `{source_label}` at {hex_id:?}"
            );
        }

        // Verify bare owned hex grants distance-0 only and capitulated France grants zero vision.
        let allies_expected_unseen = [
            ("neighbor_of_bare_owned_hex", parity_hex_id(2, 3)),
            ("capitulated_france_capital", parity_hex_id(28, 2)),
            ("capitulated_france_facility_neighbor", parity_hex_id(28, 7)),
            ("capitulated_france_field_hq", parity_hex_id(28, 10)),
            ("capitulated_france_ground_unit", parity_hex_id(25, 5)),
            ("capitulated_france_port_ship", parity_hex_id(22, 22)),
            ("capitulated_france_task_force", parity_hex_id(19, 20)),
            ("capitulated_france_air_wing", parity_hex_id(28, 26)),
        ];
        for (source_label, hex_id) in allies_expected_unseen {
            assert!(
                !probe_hex_visible_for_side(&world, &allies, hex_id, max_sensor_range),
                "expected unseen for `{source_label}` at {hex_id:?}"
            );
        }
    }
}

//! The Europe window: the part of the map that is drawn at projected position.

use std::ops::RangeInclusive;

use super::MapDerivationError;
use crate::map_frame::{FIRST_EUROPE_COLUMN, MAP_HEIGHT, MAP_WIDTH};
use crate::map_source::ReferencePlace;
use crate::projection::project;

/// Columns of the Europe window.
const COLUMNS: RangeInclusive<i32> = FIRST_EUROPE_COLUMN as i32..=MAP_WIDTH as i32 - 1;
/// Rows of the Europe window.
const ROWS: RangeInclusive<i32> = 0..=MAP_HEIGHT as i32 - 1;
/// Named places of the American coast block, which has its own frame.
const AMERICAN_PORTS: [&str; 4] = ["Halifax", "New York", "Washington", "Norfolk"];

/// Refuses a place that belongs in the Europe window and projects outside it.
pub(super) fn check_reference_places(places: &[ReferencePlace]) -> Result<(), MapDerivationError> {
    let outside_place = places
        .iter()
        .find(|place| !AMERICAN_PORTS.contains(&place.name.as_str()) && !is_in_window(place));
    match outside_place {
        Some(place) => Err(MapDerivationError::PlaceOutsideWindow {
            place: place.name.clone(),
        }),
        None => Ok(()),
    }
}

/// Returns whether a place projects into the Europe window.
fn is_in_window(place: &ReferencePlace) -> bool {
    let position = project(place.latitude, place.longitude);
    COLUMNS.contains(&position.column) && ROWS.contains(&position.row)
}

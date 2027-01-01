//! The Scope check: the calendar, the map size and the content that the design requires (§2.3).
//!
//! It covers the counts, ship classes, nations, named places, routes and staff of §2.3. The members
//! that §2.3 requires by name (the kinds of ground and air unit, the Ploesti, Baku and northern
//! Swedish deposits, and the required events) are not checked here; `tests/released_content.rs`
//! asserts them on the released pack.

mod counts;
mod nation_content;
mod roster;
mod staff;

use ground_and_supply::CalendarDate;
use scenario_schema::{CalendarSpec, EventEffect};

use super::Fault;
use super::date_text::date_text;
use super::event_effects::all_effects;
use super::map_grid::MapGrid;
use crate::hex_label::hex_label;
use crate::loaded_pack::LoadedPack;
use crate::map_frame::{MAP_HEIGHT, MAP_WIDTH};

/// Calendar of the release: 150 rounds of two weeks from 1 September 1939.
const RELEASE_CALENDAR: CalendarSpec = CalendarSpec {
    start_year: 1939,
    start_month: 9,
    start_day: 1,
    days_per_round: 14,
    max_rounds: 150,
};

/// Finds content that is missing, out of bounds or against a rule of the design's scope.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let bundle = &pack.bundle;
    let grid = MapGrid::new(&bundle.map);
    let mut faults = find_calendar_or_size_faults(pack);
    faults.extend(counts::find_faults(bundle));
    faults.extend(roster::find_faults(bundle, &grid));
    faults.extend(nation_content::find_faults(bundle, &grid));
    faults.extend(staff::find_faults(bundle));
    faults.extend(find_event_faults(pack));
    faults.extend(find_scattered_victory_points(&grid));
    faults
}

/// Finds a calendar or a map size other than the release's.
fn find_calendar_or_size_faults(pack: &LoadedPack) -> Vec<Fault> {
    let mut faults = Vec::new();
    if pack.bundle.meta.calendar != RELEASE_CALENDAR {
        faults.push(Fault::new(
            "calendar",
            format!(
                "the game {}, but the release {}; correct the calendar in scenario.toml",
                describe_calendar(&pack.bundle.meta.calendar),
                describe_calendar(&RELEASE_CALENDAR)
            ),
        ));
    }
    let (width, height) = (pack.bundle.map.width, pack.bundle.map.height);
    if (width, height) != (MAP_WIDTH, MAP_HEIGHT) {
        faults.push(Fault::new(
            "map size",
            format!(
                "the map has {width} x {height} hexes; \
                 it needs {MAP_WIDTH} x {MAP_HEIGHT}, so correct the map source"
            ),
        ));
    }
    faults
}

/// Says when a game with this calendar starts and how long it lasts.
fn describe_calendar(calendar: &CalendarSpec) -> String {
    let start_date = CalendarDate {
        year: calendar.start_year,
        month: calendar.start_month,
        day: calendar.start_day,
    };
    format!(
        "starts on {}, with {} days per round and {} rounds",
        date_text(start_date),
        calendar.days_per_round,
        calendar.max_rounds
    )
}

/// Finds decisions without a real choice and events that end the game.
fn find_event_faults(pack: &LoadedPack) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (event_id, event) in &pack.bundle.events.events {
        if let Some(decision) = &event.decision_prompt
            && (decision.options.len() < 2
                || !decision.options.contains_key(&decision.default_option_id))
        {
            faults.push(Fault::new(
                event_id.as_str(),
                "the decision needs at least two options, and its default must be one of them; \
                 add the missing option",
            ));
        }
        let ends_game = |effect| matches!(effect, &EventEffect::TriggerVictory { .. });
        if all_effects(event).any(ends_game) {
            faults.push(Fault::new(
                event_id.as_str(),
                "the event triggers victory, which only capitulation and victory points may do; \
                 remove the effect",
            ));
        }
    }
    faults
}

/// Finds the hexes that carry victory points and are no named place.
fn find_scattered_victory_points(grid: &MapGrid) -> Vec<Fault> {
    grid.hexes()
        .filter(|(_, hex)| hex.victory_points > 0 && hex.city_name.is_none())
        .map(|(coord, hex)| {
            Fault::new(
                hex_label(coord),
                format!(
                    "the hex has {} victory points and no name; \
                     name the place in the sites table or remove its points",
                    hex.victory_points
                ),
            )
        })
        .collect()
}

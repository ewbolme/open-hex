//! The text form of a calendar date in the reasons of faults.

use ground_and_supply::CalendarDate;

/// Writes a date as year, month and day.
pub(super) fn date_text(date: CalendarDate) -> String {
    format!("{}-{:02}-{:02}", date.year, date.month, date.day)
}

//! Proleptic Gregorian checked-integer calendar conversion strictly for `ConditionExpr::DateAtLeast`
//! (`G-4`, `INV-1`).

use sim_core::CalendarSpec;

use crate::error::{CampaignError, CampaignErrorCode};
use crate::types::CampaignCalendarDate;

/// Returns `true` iff astronomical proleptic Gregorian `year` is a leap year.
fn is_leap_year(year: i32) -> bool {
    let year_wide = i64::from(year);
    (year_wide.rem_euclid(4) == 0 && year_wide.rem_euclid(100) != 0)
        || year_wide.rem_euclid(400) == 0
}

/// Returns the number of days in astronomical proleptic Gregorian `(year, month)`, or `None`
/// when `month` is outside `1..=12`.
fn days_in_month(year: i32, month: u8) -> Option<u8> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if is_leap_year(year) { 29 } else { 28 }),
        _ => None,
    }
}

/// Validates that `(year, month, day)` is a legal astronomical proleptic Gregorian civil date.
pub(crate) fn validate_proleptic_gregorian_date(
    year: i32,
    month: u8,
    day: u8,
) -> Result<(), CampaignError> {
    let max_day = days_in_month(year, month).ok_or_else(|| {
        CampaignError::new(
            CampaignErrorCode::InvalidCalendar,
            "calendar month must be within 1..=12",
        )
    })?;
    if day == 0 || day > max_day {
        return Err(CampaignError::new(
            CampaignErrorCode::InvalidCalendar,
            "calendar day is out of range for the specified year and month",
        ));
    }
    Ok(())
}

/// Converts a validated proleptic Gregorian civil date to a signed day ordinal anchored at
/// `0000-03-01` using pure checked integer arithmetic.
fn ordinal_from_civil(year: i32, month: u8, day: u8) -> Result<i64, CampaignError> {
    let adjusted_year = if month <= 2 {
        i64::from(year) - 1
    } else {
        i64::from(year)
    };
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year.rem_euclid(400);
    let shifted_month = if month > 2 {
        i64::from(month) - 3
    } else {
        i64::from(month) + 9
    };
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

    era.checked_mul(146_097)
        .and_then(|era_days| era_days.checked_add(day_of_era))
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::IntegerOverflow,
                "calendar ordinal arithmetic overflowed i64",
            )
        })
}

/// Converts a signed day ordinal anchored at `0000-03-01` back into a [`CampaignCalendarDate`].
fn civil_from_ordinal(ordinal: i64) -> Result<CampaignCalendarDate, CampaignError> {
    let era = ordinal.div_euclid(146_097);
    let day_of_era = ordinal.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let adjusted_year = era
        .checked_mul(400)
        .and_then(|era_years| era_years.checked_add(year_of_era))
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::IntegerOverflow,
                "calendar year arithmetic overflowed i64",
            )
        })?;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day_wide = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month_wide = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year_wide = if month_wide <= 2 {
        adjusted_year.checked_add(1).ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::IntegerOverflow,
                "calendar year adjustment overflowed i64",
            )
        })?
    } else {
        adjusted_year
    };

    let year = i32::try_from(year_wide).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "computed calendar year exceeded i32 bounds",
        )
    })?;
    let month = u8::try_from(month_wide).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::InvalidCalendar,
            "computed calendar month exceeded u8 bounds",
        )
    })?;
    let day = u8::try_from(day_wide).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::InvalidCalendar,
            "computed calendar day exceeded u8 bounds",
        )
    })?;

    Ok(CampaignCalendarDate { year, month, day })
}

/// Maps a 1-based campaign `turn` and scenario `calendar` to an exact proleptic Gregorian
/// [`CampaignCalendarDate`] using checked integer arithmetic bit-identical to `ground_and_supply`.
pub(crate) fn campaign_date_for_turn(
    calendar: &CalendarSpec,
    turn: u32,
) -> Result<CampaignCalendarDate, CampaignError> {
    if turn == 0 || calendar.days_per_round == 0 {
        return Err(CampaignError::new(
            CampaignErrorCode::InvalidCalendar,
            "campaign turn and days_per_round must be at least 1",
        ));
    }
    validate_proleptic_gregorian_date(
        calendar.start_year,
        calendar.start_month,
        calendar.start_day,
    )?;

    let start_ordinal = ordinal_from_civil(
        calendar.start_year,
        calendar.start_month,
        calendar.start_day,
    )?;
    let elapsed_days_u64 = u64::from(turn - 1)
        .checked_mul(u64::from(calendar.days_per_round))
        .ok_or_else(|| {
            CampaignError::new(
                CampaignErrorCode::IntegerOverflow,
                "elapsed campaign days overflowed u64",
            )
        })?;
    let elapsed_days = i64::try_from(elapsed_days_u64).map_err(|_| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "elapsed campaign days exceeded i64 bounds",
        )
    })?;
    let target_ordinal = start_ordinal.checked_add(elapsed_days).ok_or_else(|| {
        CampaignError::new(
            CampaignErrorCode::IntegerOverflow,
            "campaign day ordinal overflowed i64",
        )
    })?;

    civil_from_ordinal(target_ordinal)
}

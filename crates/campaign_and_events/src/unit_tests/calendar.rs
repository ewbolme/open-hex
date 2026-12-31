//! Unit tests for crate-internal proleptic Gregorian [`crate::campaign_date_for_turn`]
//! covering leap years, century boundaries, astronomical year `0` and negative years, large-span
//! checked arithmetic, invalid turn/calendar rejection, and `i32` year narrowing overflow
//! (`G-4`, `INV-1`).

use sim_core::CalendarSpec;

use crate::{CampaignCalendarDate, CampaignErrorCode, campaign_date_for_turn};

/// Constructs a [`CalendarSpec`] from explicit start date and `days_per_round`.
const fn make_calendar(
    start_year: i32,
    start_month: u8,
    start_day: u8,
    days_per_round: u16,
) -> CalendarSpec {
    CalendarSpec {
        start_year,
        start_month,
        start_day,
        days_per_round,
        max_rounds: 100,
    }
}

/// Verifies proleptic Gregorian mapping across turn 1, leap years, century boundaries, year `0`
/// and negative astronomical years, `i32::MIN`, and multi-millennium checked spans (`G-4`, `INV-1`).
#[test]
fn campaign_date_for_turn_maps_leap_years_centuries_and_astronomical_bounds() {
    let cases = [
        (
            "turn 1 returns exact start date",
            make_calendar(1939, 9, 1, 14),
            1,
            CampaignCalendarDate {
                year: 1939,
                month: 9,
                day: 1,
            },
        ),
        (
            "14-day round advances within month",
            make_calendar(1939, 9, 1, 14),
            2,
            CampaignCalendarDate {
                year: 1939,
                month: 9,
                day: 15,
            },
        ),
        (
            "1940 leap year includes Feb 29",
            make_calendar(1940, 2, 28, 1),
            2,
            CampaignCalendarDate {
                year: 1940,
                month: 2,
                day: 29,
            },
        ),
        (
            "1940 leap year advances Feb 29 to Mar 1",
            make_calendar(1940, 2, 28, 1),
            3,
            CampaignCalendarDate {
                year: 1940,
                month: 3,
                day: 1,
            },
        ),
        (
            "1900 non-leap century skips Feb 29",
            make_calendar(1900, 2, 28, 1),
            2,
            CampaignCalendarDate {
                year: 1900,
                month: 3,
                day: 1,
            },
        ),
        (
            "2000 400-year century includes Feb 29",
            make_calendar(2000, 2, 28, 1),
            2,
            CampaignCalendarDate {
                year: 2000,
                month: 2,
                day: 29,
            },
        ),
        (
            "2100 non-leap century skips Feb 29",
            make_calendar(2100, 2, 28, 1),
            2,
            CampaignCalendarDate {
                year: 2100,
                month: 3,
                day: 1,
            },
        ),
        (
            "year-end rollover crosses Dec 31 to Jan 1",
            make_calendar(1939, 12, 25, 7),
            2,
            CampaignCalendarDate {
                year: 1940,
                month: 1,
                day: 1,
            },
        ),
        (
            "astronomical year 0 is a leap year (0000-02-28 -> 02-29)",
            make_calendar(0, 2, 28, 1),
            2,
            CampaignCalendarDate {
                year: 0,
                month: 2,
                day: 29,
            },
        ),
        (
            "astronomical year 0 advances Feb 29 to Mar 1",
            make_calendar(0, 2, 28, 1),
            3,
            CampaignCalendarDate {
                year: 0,
                month: 3,
                day: 1,
            },
        ),
        (
            "negative year -1 rolls over to year 0",
            make_calendar(-1, 12, 31, 1),
            2,
            CampaignCalendarDate {
                year: 0,
                month: 1,
                day: 1,
            },
        ),
        (
            "negative non-leap century -100 skips Feb 29",
            make_calendar(-100, 2, 28, 1),
            2,
            CampaignCalendarDate {
                year: -100,
                month: 3,
                day: 1,
            },
        ),
        (
            "negative 400-year leap century -400 includes Feb 29",
            make_calendar(-400, 2, 28, 1),
            2,
            CampaignCalendarDate {
                year: -400,
                month: 2,
                day: 29,
            },
        ),
        (
            "minimum astronomical i32::MIN year succeeds on turn 1",
            make_calendar(i32::MIN, 1, 1, 1),
            1,
            CampaignCalendarDate {
                year: i32::MIN,
                month: 1,
                day: 1,
            },
        ),
        // (100_000 - 1) * 50_000 = 4_999_950_000 days from 1939-09-01 (ordinal 708_388 -> 5_000_658_388).
        (
            "large turn and days_per_round span stays exact without u32 overflow",
            make_calendar(1939, 9, 1, 50_000),
            100_000,
            CampaignCalendarDate {
                year: 13_691_337,
                month: 10,
                day: 21,
            },
        ),
    ];

    for (label, calendar, turn, expected_date) in cases {
        let actual_date = campaign_date_for_turn(&calendar, turn).expect(label);
        assert_eq!(actual_date, expected_date, "{label}");
    }
}

/// Verifies invalid turn numbers, zero `days_per_round`, and invalid proleptic Gregorian start
/// dates fail closed with `CampaignErrorCode::InvalidCalendar` (`G-4`, `INV-1`).
#[test]
fn campaign_date_for_turn_rejects_invalid_turns_and_calendars() {
    let invalid_cases = [
        ("turn zero", make_calendar(1939, 9, 1, 14), 0),
        ("zero days_per_round", make_calendar(1939, 9, 1, 0), 1),
        ("month zero", make_calendar(1939, 0, 1, 14), 1),
        ("month thirteen", make_calendar(1939, 13, 1, 14), 1),
        ("day zero", make_calendar(1939, 9, 0, 14), 1),
        ("Feb 29 in non-leap 1939", make_calendar(1939, 2, 29, 14), 1),
        (
            "Feb 29 in non-leap century 1900",
            make_calendar(1900, 2, 29, 14),
            1,
        ),
        (
            "Feb 30 in leap year 1940",
            make_calendar(1940, 2, 30, 14),
            1,
        ),
        ("Jan 32 in 1939", make_calendar(1939, 1, 32, 14), 1),
        ("Apr 31", make_calendar(1939, 4, 31, 14), 1),
    ];

    for (label, calendar, turn) in invalid_cases {
        let error = campaign_date_for_turn(&calendar, turn).expect_err(label);
        assert_eq!(error.code, CampaignErrorCode::InvalidCalendar, "{label}");
    }
}

/// Verifies advancing past `i32::MAX` calendar years fails closed with
/// `CampaignErrorCode::IntegerOverflow` without panicking (`G-4`, `INV-1`).
#[test]
fn campaign_date_for_turn_rejects_i32_year_narrowing_overflow() {
    let boundary_calendar = make_calendar(i32::MAX, 12, 31, 1);
    let exact_max_date =
        campaign_date_for_turn(&boundary_calendar, 1).expect("i32::MAX-12-31 on turn 1 is valid");
    assert_eq!(
        exact_max_date,
        CampaignCalendarDate {
            year: i32::MAX,
            month: 12,
            day: 31,
        }
    );

    let overflow_error = campaign_date_for_turn(&boundary_calendar, 2)
        .expect_err("advancing 1 day past i32::MAX-12-31 must overflow i32 year");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
}

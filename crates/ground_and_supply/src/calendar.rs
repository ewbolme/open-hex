//! Proleptic Gregorian calendar arithmetic, seasonal mapping, and deterministic round-start
//! weather progression (`G-1`, `INV-1`, `INV-3`).

use std::collections::BTreeMap;

use sim_core::{
    BPS_SCALE, CalendarSpec, EntityRngKey, Season, SimDomainId, SimRngKey, WeatherState,
    WeatherZoneId, WorldState,
};

use crate::PHASE_WEATHER_ROLL;
use crate::error::{GroundError, GroundErrorCode, map_sim_error};
use crate::types::CalendarDate;

/// Canonical ordering of weather transition probability weights (`[w0, w1, w2, w3]`).
const WEATHER_STATE_ORDER: [WeatherState; 4] = [
    WeatherState::Clear,
    WeatherState::MudRain,
    WeatherState::SnowBlizzard,
    WeatherState::RoughSeasStorm,
];

/// Returns `true` iff astronomical proleptic Gregorian `year` is a leap year.
fn is_leap_year(year: i32) -> bool {
    let year_wide = i64::from(year);
    (year_wide.rem_euclid(4) == 0 && year_wide.rem_euclid(100) != 0)
        || year_wide.rem_euclid(400) == 0
}

/// Returns the number of days in proleptic Gregorian `(year, month)`, or `None` if `month` is
/// outside `1..=12`.
fn days_in_month(year: i32, month: u8) -> Option<u8> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if is_leap_year(year) { 29 } else { 28 }),
        _ => None,
    }
}

/// Converts a validated proleptic Gregorian civil date to an exact signed day ordinal anchored at
/// `0000-03-01` using pure checked integer arithmetic.
fn ordinal_from_civil(year: i32, month: u8, day: u8) -> Result<i64, GroundError> {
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
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "calendar ordinal arithmetic overflowed i64",
            )
        })
}

/// Converts an exact signed day ordinal anchored at `0000-03-01` back into a [`CalendarDate`].
fn civil_from_ordinal(ordinal: i64) -> Result<CalendarDate, GroundError> {
    let era = ordinal.div_euclid(146_097);
    let day_of_era = ordinal.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let adjusted_year = era
        .checked_mul(400)
        .and_then(|era_years| era_years.checked_add(year_of_era))
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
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
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "calendar year adjustment overflowed i64",
            )
        })?
    } else {
        adjusted_year
    };

    let year = i32::try_from(year_wide).map_err(|_| {
        GroundError::new(
            GroundErrorCode::IntegerOverflow,
            "computed calendar year exceeded i32 bounds",
        )
    })?;
    let month = u8::try_from(month_wide).map_err(|_| {
        GroundError::new(
            GroundErrorCode::InvalidTurn,
            "computed calendar month exceeded u8 bounds",
        )
    })?;
    let day = u8::try_from(day_wide).map_err(|_| {
        GroundError::new(
            GroundErrorCode::InvalidTurn,
            "computed calendar day exceeded u8 bounds",
        )
    })?;
    Ok(CalendarDate { year, month, day })
}

/// Maps a 1-based campaign `turn` and scenario `calendar` to an exact proleptic Gregorian
/// [`CalendarDate`] using pure checked integer arithmetic.
///
/// # Errors
///
/// Returns [`GroundErrorCode::InvalidTurn`] when `turn == 0`, `calendar.days_per_round == 0`, or
/// the scenario start date is not a valid proleptic Gregorian date; returns
/// [`GroundErrorCode::IntegerOverflow`] if day or year arithmetic overflows.
pub fn calendar_date_for_turn(
    calendar: &CalendarSpec,
    turn: u32,
) -> Result<CalendarDate, GroundError> {
    if turn == 0 {
        return Err(GroundError::new(
            GroundErrorCode::InvalidTurn,
            "campaign turn must be at least 1",
        ));
    }
    if calendar.days_per_round == 0 {
        return Err(GroundError::new(
            GroundErrorCode::InvalidTurn,
            "calendar days_per_round must be greater than zero",
        ));
    }
    let Some(max_day_in_month) = days_in_month(calendar.start_year, calendar.start_month) else {
        return Err(GroundError::new(
            GroundErrorCode::InvalidTurn,
            "calendar start_month is out of range 1..=12",
        ));
    };
    if calendar.start_day == 0 || calendar.start_day > max_day_in_month {
        return Err(GroundError::new(
            GroundErrorCode::InvalidTurn,
            "calendar start_day is invalid for start_year and start_month",
        ));
    }

    let elapsed_days_u64 = u64::from(turn - 1)
        .checked_mul(u64::from(calendar.days_per_round))
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "elapsed calendar days overflowed u64",
            )
        })?;
    let elapsed_days = i64::try_from(elapsed_days_u64).map_err(|_| {
        GroundError::new(
            GroundErrorCode::IntegerOverflow,
            "elapsed calendar days overflowed i64",
        )
    })?;

    let start_ordinal = ordinal_from_civil(
        calendar.start_year,
        calendar.start_month,
        calendar.start_day,
    )?;
    let target_ordinal = start_ordinal.checked_add(elapsed_days).ok_or_else(|| {
        GroundError::new(
            GroundErrorCode::IntegerOverflow,
            "target calendar ordinal overflowed i64",
        )
    })?;
    civil_from_ordinal(target_ordinal)
}

/// Maps a 1-based campaign `turn` and scenario `calendar` to its seasonal weather bucket.
///
/// # Errors
///
/// Propagates calendar validation and overflow errors from [`calendar_date_for_turn`].
pub fn season_for_turn(calendar: &CalendarSpec, turn: u32) -> Result<Season, GroundError> {
    let calendar_date = calendar_date_for_turn(calendar, turn)?;
    match calendar_date.month {
        3..=5 => Ok(Season::Spring),
        6..=8 => Ok(Season::Summer),
        9..=11 => Ok(Season::Autumn),
        12 | 1 | 2 => Ok(Season::Winter),
        _ => Err(GroundError::new(
            GroundErrorCode::InvalidTurn,
            "computed calendar month is outside 1..=12",
        )),
    }
}

/// Selects a [`WeatherState`] from a `10_000`-bps transition table using strict `<` cumulative
/// bucket comparison so zero-weight entries are never selected.
fn select_weather_from_weights(
    weights: &[u16; 4],
    sample_bps: u16,
) -> Result<WeatherState, GroundError> {
    let total_weight: u32 = weights.iter().map(|&weight| u32::from(weight)).sum();
    if total_weight != u32::from(BPS_SCALE) {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "weather zone seasonal transition weights do not sum to 10_000 bps",
        ));
    }

    let sample_wide = u32::from(sample_bps);
    let mut cumulative_weight: u32 = 0;
    for (&weight, weather_state) in weights.iter().zip(WEATHER_STATE_ORDER) {
        cumulative_weight = cumulative_weight.saturating_add(u32::from(weight));
        if sample_wide < cumulative_weight {
            return Ok(weather_state);
        }
    }
    Err(GroundError::new(
        GroundErrorCode::PreconditionFailed,
        "weather PRNG sample fell outside 10_000-bps transition distribution",
    ))
}

/// Phase 1 read-only pre-computation of round-start seasonal weather rolls for `target_turn`
/// across all declared weather zones using `PHASE_WEATHER_ROLL` and `action_seq: 0`.
pub(crate) fn precompute_round_weather(
    world: &WorldState,
    target_turn: u32,
) -> Result<BTreeMap<WeatherZoneId, WeatherState>, GroundError> {
    let scenario = world.static_scenario();
    let season = season_for_turn(&scenario.meta().calendar, target_turn)?;
    let match_seed = world.turn_meta().match_seed;
    let mut rolled_weather = BTreeMap::new();

    for (zone_id, zone_definition) in &scenario.weather().zones {
        if !world
            .diplomacy_weather()
            .weather_zones
            .contains_key(zone_id)
        {
            return Err(GroundError::new(
                GroundErrorCode::SimCoreError,
                "declared weather zone is missing from runtime world state",
            ));
        }
        let weights = zone_definition.transitions.get(&season).ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "weather zone is missing transition weights for target season",
            )
        })?;
        let rng_key = SimRngKey {
            match_seed,
            turn: target_turn,
            phase_id: PHASE_WEATHER_ROLL,
            domain_id: SimDomainId::Ground,
            entity_key: EntityRngKey::WeatherZone(zone_id.clone()),
            action_seq: 0,
        };
        let mut draw_idx = 0_u32;
        let sample_bps = rng_key.draw_bps(&mut draw_idx).map_err(map_sim_error)?;
        let selected_state = select_weather_from_weights(weights, sample_bps)?;
        rolled_weather.insert(zone_id.clone(), selected_state);
    }

    Ok(rolled_weather)
}

/// Rolls round-start `zone.weather` across all declared weather zones at [`PHASE_WEATHER_ROLL`]
/// using `action_seq: 0` with two-phase pre-validate-then-commit atomicity.
///
/// # Errors
///
/// Returns [`GroundError`] with zero `WorldState` mutation if turn/calendar validation, weather
/// table validation, or PRNG sampling fails.
pub fn roll_round_weather(world: &mut WorldState) -> Result<(), GroundError> {
    let rolled_weather = precompute_round_weather(world, world.turn_meta().turn)?;
    for (zone_id, weather_state) in rolled_weather {
        world
            .set_weather_zone_state(&zone_id, weather_state)
            .map_err(map_sim_error)?;
    }
    Ok(())
}

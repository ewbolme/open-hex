//! Wall-clock times of one game. This is the only place of the crate that reads the clock.

use std::time::{Duration, Instant};

use super::MatchTimings;
use crate::match_runner::GameTimer;

/// Measures the power turns and the whole of one game.
pub(super) struct Stopwatch {
    game_start: Instant,
    /// Start of the power turn in progress, if any.
    power_turn_start: Option<Instant>,
    power_turn_times: Vec<Duration>,
    game_time: Duration,
}

impl Stopwatch {
    /// Starts to time a game.
    pub(super) fn start() -> Self {
        Self {
            game_start: Instant::now(),
            power_turn_start: None,
            power_turn_times: Vec::new(),
            game_time: Duration::ZERO,
        }
    }

    /// Returns the times of the finished game; those of power turns are zero when none was played.
    pub(super) fn into_timings(mut self) -> MatchTimings {
        self.power_turn_times.sort_unstable();
        MatchTimings {
            power_turn_median_micros: whole_micros(median(&self.power_turn_times)),
            power_turn_worst_micros: whole_micros(
                self.power_turn_times.last().copied().unwrap_or_default(),
            ),
            total_micros: whole_micros(self.game_time),
        }
    }
}

impl GameTimer for Stopwatch {
    fn power_turn_started(&mut self) {
        self.power_turn_start = Some(Instant::now());
    }

    fn power_turn_finished(&mut self) {
        if let Some(start) = self.power_turn_start.take() {
            self.power_turn_times.push(start.elapsed());
        }
    }

    fn game_finished(&mut self) {
        self.game_time = self.game_start.elapsed();
    }
}

/// Returns the median of `sorted_times`, for an even number the lower of the middle two.
fn median(sorted_times: &[Duration]) -> Duration {
    let middle = sorted_times.len().saturating_sub(1) / 2;
    sorted_times.get(middle).copied().unwrap_or_default()
}

/// Converts a time to whole microseconds.
fn whole_micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

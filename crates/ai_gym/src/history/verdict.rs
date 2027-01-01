//! Judges one condition of a milestone on a record (design §2.4).

use sim_core::{HexCoord, NationId, PlayableSide};

use super::game_story::{
    fall_round, hex_name, holdings, is_broken_off, score_peak, starting_victory_points,
};
use crate::expectations::MilestoneCondition;
use crate::record::{GameOutcome, GameRecord, HexSide};
use crate::sides::{opposing_side, side_name};

/// Whether a condition is met, and why.
pub(super) struct Verdict {
    /// Whether it is met.
    pub(super) met: bool,
    /// The round that decided it, when one did.
    pub(super) round: Option<u32>,
    /// One plain sentence without its full stop.
    pub(super) note: String,
}

/// Rounds from the first to the last one in which something has to happen.
#[derive(Clone, Copy)]
struct Window {
    /// First round.
    from_round: u32,
    /// Last round.
    to_round: u32,
}

impl Verdict {
    /// Builds the verdict of a condition that is met.
    fn met(round: Option<u32>, note: String) -> Self {
        Self {
            met: true,
            round,
            note,
        }
    }

    /// Builds the verdict of a condition that is not met.
    fn not_met(round: Option<u32>, note: String) -> Self {
        Self {
            met: false,
            round,
            note,
        }
    }
}

impl std::fmt::Display for Window {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the window {} to {}",
            self.from_round, self.to_round
        )
    }
}

impl Window {
    /// Says where `round` lies: before, in or after the window.
    fn place(self, round: u32) -> &'static str {
        if round < self.from_round {
            "before"
        } else if round > self.to_round {
            "after"
        } else {
            "in"
        }
    }

    /// Tells whether `round` lies in the window.
    fn contains(self, round: u32) -> bool {
        (self.from_round..=self.to_round).contains(&round)
    }

    /// Returns the verdict of a condition that needs rounds of this window which `record` lacks:
    /// the game ended before it, or broke off inside it.
    fn unplayed(self, record: &GameRecord) -> Option<Verdict> {
        let final_round = record.final_round;
        let note = if final_round < self.from_round {
            format!("the game ended in round {final_round}, before {self}")
        } else if is_broken_off(record) && final_round < self.to_round {
            format!("the game broke off in round {final_round}, before the end of {self}")
        } else {
            return None;
        };
        Some(Verdict::not_met(None, note))
    }
}

/// Judges `condition` on `record`.
pub(super) fn judge(record: &GameRecord, condition: &MilestoneCondition) -> Verdict {
    match condition {
        MilestoneCondition::Capitulates {
            nations,
            from_round,
            to_round,
        } => {
            let window = Window {
                from_round: *from_round,
                to_round: *to_round,
            };
            judge_capitulates(record, nations, window)
        }
        MilestoneCondition::NeverCapitulates { nation } => judge_never_capitulates(record, nation),
        MilestoneCondition::SideHolds {
            side,
            hexes,
            at_round,
        } => judge_side_holds(record, *side, hexes, *at_round),
        MilestoneCondition::SideNeverHolds { side, hexes } => {
            judge_side_never_holds(record, *side, hexes)
        }
        MilestoneCondition::SideRegains {
            side,
            hex,
            from_round,
            to_round,
        } => {
            let window = Window {
                from_round: *from_round,
                to_round: *to_round,
            };
            judge_side_regains(record, *side, *hex, window)
        }
        MilestoneCondition::ScorePeaks {
            side,
            from_round,
            to_round,
            at_least_percent_of_start,
        } => {
            let window = Window {
                from_round: *from_round,
                to_round: *to_round,
            };
            judge_score_peaks(record, *side, window, *at_least_percent_of_start)
        }
        MilestoneCondition::Victor { side } => judge_victor(record, *side),
    }
}

/// Returns the identifier of `nation`.
fn nation_name(nation: &NationId) -> &str {
    match nation {
        NationId::Major { id } => id.as_str(),
        NationId::Minor { id } => id.as_str(),
    }
}

/// Judges whether all `nations` fell in `window`. The first one that did not decides.
fn judge_capitulates(record: &GameRecord, nations: &[NationId], window: Window) -> Verdict {
    let mut latest_round = None;
    let mut falls = Vec::new();
    for nation in nations {
        let name = nation_name(nation);
        let Some(round) = fall_round(record, nation) else {
            let final_round = record.final_round;
            let note = format!("{name} did not capitulate up to round {final_round}, the last one");
            return Verdict::not_met(None, note);
        };
        let place = window.place(round);
        let note = format!("{name} capitulated in round {round}, {place} {window}");
        if !window.contains(round) {
            return Verdict::not_met(Some(round), note);
        }
        latest_round = latest_round.max(Some(round));
        falls.push(note);
    }
    Verdict::met(latest_round, falls.join("; "))
}

/// Judges whether `nation` stood to the end of the game.
fn judge_never_capitulates(record: &GameRecord, nation: &NationId) -> Verdict {
    let name = nation_name(nation);
    match fall_round(record, nation) {
        Some(round) => {
            Verdict::not_met(Some(round), format!("{name} capitulated in round {round}"))
        }
        None => judge_never(record, &format!("{name} did not capitulate")),
    }
}

/// Gives the verdict on something that must never happen and did not happen in the rounds played;
/// `statement` says so.
fn judge_never(record: &GameRecord, statement: &str) -> Verdict {
    let final_round = record.final_round;
    if is_broken_off(record) {
        let note = format!("{statement} up to round {final_round}, but the game did not finish");
        return Verdict::not_met(None, note);
    }
    let note = format!("{statement} up to round {final_round}, the last one played");
    Verdict::met(None, note)
}

/// Judges whether `side` held all `hexes` at the end of `at_round`.
fn judge_side_holds(
    record: &GameRecord,
    side: PlayableSide,
    hexes: &[HexCoord],
    at_round: u32,
) -> Verdict {
    let final_round = record.final_round;
    if !(1..=final_round).contains(&at_round) {
        let note =
            format!("round {at_round} was not played: the game ended in round {final_round}");
        return Verdict::not_met(None, note);
    }
    let holder = side_name(side);
    let lost_hex = hexes.iter().find(|hex| {
        holdings(record, **hex, at_round)
            .last()
            .is_none_or(|holding| holding.side != HexSide::of(Some(side)))
    });
    match lost_hex {
        Some(hex) => {
            let name = hex_name(record, *hex);
            let note = format!("the {holder} did not hold {name} at the end of round {at_round}");
            Verdict::not_met(Some(at_round), note)
        }
        None => {
            let names: Vec<String> = hexes.iter().map(|hex| hex_name(record, *hex)).collect();
            let names = names.join(" and ");
            let note = format!("the {holder} held {names} at the end of round {at_round}");
            Verdict::met(Some(at_round), note)
        }
    }
}

/// Judges whether `side` held none of `hexes` at any time. The earliest holding decides.
fn judge_side_never_holds(record: &GameRecord, side: PlayableSide, hexes: &[HexCoord]) -> Verdict {
    let holder = side_name(side);
    let first_held = hexes
        .iter()
        .flat_map(|hex| {
            holdings(record, *hex, record.final_round)
                .into_iter()
                .filter(|holding| holding.side == HexSide::of(Some(side)))
                .map(|holding| (holding.since_round, *hex))
        })
        .min();
    match first_held {
        Some((Some(round), hex)) => {
            let name = hex_name(record, hex);
            Verdict::not_met(
                Some(round),
                format!("the {holder} took {name} in round {round}"),
            )
        }
        Some((None, hex)) => {
            let name = hex_name(record, hex);
            Verdict::not_met(None, format!("the {holder} held {name} from the start"))
        }
        None => {
            let names: Vec<String> = hexes.iter().map(|hex| hex_name(record, *hex)).collect();
            judge_never(
                record,
                &format!("the {holder} did not hold {}", names.join(" or ")),
            )
        }
    }
}

/// Judges whether `side` held `hex` at the end of `window`, or of a complete game that ended
/// inside it, after the other side had held it.
fn judge_side_regains(
    record: &GameRecord,
    side: PlayableSide,
    hex: HexCoord,
    window: Window,
) -> Verdict {
    if let Some(verdict) = window.unplayed(record) {
        return verdict;
    }
    let (holder, name) = (side_name(side), hex_name(record, hex));
    let last_round = window.to_round.min(record.final_round);
    let mut earlier_holdings = holdings(record, hex, last_round);
    let last_holding = earlier_holdings
        .pop()
        .filter(|holding| holding.side == HexSide::of(Some(side)));
    let Some(last_holding) = last_holding else {
        let note = format!("the {holder} did not hold {name} at the end of round {last_round}");
        return Verdict::not_met(Some(last_round), note);
    };
    let other_side = opposing_side(side);
    let was_lost = earlier_holdings
        .iter()
        .any(|holding| holding.side == HexSide::of(Some(other_side)));
    match last_holding.since_round {
        Some(round) if was_lost => {
            let note = format!("the {holder} regained {name} in round {round} and kept it");
            Verdict::met(Some(round), note)
        }
        _ => {
            let other_holder = side_name(other_side);
            let note =
                format!("the {other_holder} never held {name} before, so it was not regained");
            Verdict::not_met(None, note)
        }
    }
}

/// Judges whether the highest total of `side` was first reached in `window` and is at least
/// `least_percent` percent of its starting total.
fn judge_score_peaks(
    record: &GameRecord,
    side: PlayableSide,
    window: Window,
    least_percent: u32,
) -> Verdict {
    if let Some(verdict) = window.unplayed(record) {
        return verdict;
    }
    let peak = score_peak(record, side);
    let (Some(peak), Some(start)) = (peak, starting_victory_points(record, side)) else {
        return Verdict::not_met(None, "the record holds no score".to_owned());
    };
    let is_high_enough =
        i128::from(peak.victory_points) * 100 >= i128::from(start) * i128::from(least_percent);
    let met = window.contains(peak.round) && is_high_enough;
    let note = format!(
        "the score of the {} peaked at {} in round {}, {} {window}; it started at {start} and {} \
         percent of that are asked for",
        side_name(side),
        peak.victory_points,
        peak.round,
        window.place(peak.round),
        least_percent,
    );
    Verdict {
        met,
        round: Some(peak.round),
        note,
    }
}

/// Judges whether `side` won.
fn judge_victor(record: &GameRecord, side: PlayableSide) -> Verdict {
    let final_round = record.final_round;
    match &record.outcome {
        GameOutcome::Victory { side: victor } => Verdict {
            met: *victor == side,
            round: Some(final_round),
            note: format!("the {} won in round {final_round}", side_name(*victor)),
        },
        GameOutcome::RoundLimitReached => {
            let note =
                format!("the game stopped at the round limit {final_round} without a victor");
            Verdict::not_met(None, note)
        }
        GameOutcome::Forfeit { .. } | GameOutcome::EngineFailure { .. } => Verdict::not_met(
            None,
            format!("the game did not finish after round {final_round}"),
        ),
    }
}

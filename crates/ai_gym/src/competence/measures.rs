//! The measures of one power over one game (design §2.3.2).

use sim_core::MajorPowerId;

use super::PowerCompetence;
use crate::count::count;
use crate::record::{GameRecord, PowerRound};

/// Rounds in one window of the worst own-turn loss.
const LOSS_WINDOW_ROUNDS: u32 = 10;

/// A power turn with its round.
struct Turn<'record> {
    /// The round.
    round: u32,
    /// The figures of the turn.
    figures: &'record PowerRound,
}

/// Returns `part` in percent of `whole`, rounded down, or `None` without a whole.
fn percent(part: i128, whole: i128) -> Option<i64> {
    let share = part.checked_mul(100)?.checked_div(whole)?;
    i64::try_from(share).ok()
}

/// Returns the sum of a figure over `turns`.
fn sum<'turn, Figure: Into<i128>>(
    turns: impl IntoIterator<Item = &'turn Turn<'turn>>,
    figure: impl Fn(&PowerRound) -> Figure,
) -> i128 {
    turns
        .into_iter()
        .map(|turn| figure(turn.figures).into())
        .sum()
}

/// Measures `power` over the turns that `record` holds of it.
pub(super) fn measure_power(record: &GameRecord, power: &MajorPowerId) -> PowerCompetence {
    let turns: Vec<Turn<'_>> = record
        .rounds
        .iter()
        .flat_map(|row| {
            row.powers.iter().map(|figures| Turn {
                round: row.round,
                figures,
            })
        })
        .filter(|turn| turn.figures.major_power_id == *power)
        .collect();
    let turns_at_war = || turns.iter().filter(|turn| turn.figures.at_war);
    let without_contact = turns_at_war()
        .find(|turn| !turn.figures.land_contact)
        .map(|turn| turn.round);
    let contact_after_that = without_contact.and_then(|first_round| {
        turns
            .iter()
            .find(|turn| turn.round > first_round && turn.figures.land_contact)
            .map(|turn| turn.round)
    });
    let undefended_losses = record
        .lost_undefended
        .iter()
        .filter(|loss| loss.major_power_id == *power && loss.rear_idle_ground_units > 0);
    PowerCompetence {
        major_power_id: power.clone(),
        exchange_percent: percent(
            sum(&turns, |figures| {
                figures.own_turn_enemy_ground_strength_destroyed
            }),
            sum(&turns, |figures| figures.own_turn_ground_strength_lost),
        ),
        worst_ten_round_own_turn_loss_percent: worst_window_loss(&turns, record.final_round),
        unspent_capacity_percent: unspent_capacity(&turns),
        supported_attack_percent: supported_attacks(&turns),
        rear_idle_ground_percent: percent(
            sum(turns_at_war(), |figures| figures.rear_idle_ground_units),
            sum(turns_at_war(), |figures| figures.ground_units),
        ),
        victory_hexes_lost_undefended_with_rear_idle_units: count(undefended_losses),
        ground_attacks: turns.iter().fold(0, |attacks: u32, turn| {
            attacks.saturating_add(turn.figures.ground_attacks)
        }),
        rounds_at_war: count(turns_at_war()),
        rounds_with_land_contact: count(turns.iter().filter(|turn| turn.figures.land_contact)),
        first_round_at_war_without_land_contact: without_contact,
        first_round_with_land_contact_after_that: contact_after_that,
    }
}

/// Returns the largest share of its strength that the power lost in its own turns within one
/// window. Only whole windows count, except that a short game is one window.
fn worst_window_loss(turns: &[Turn<'_>], final_round: u32) -> Option<i64> {
    let last_start = final_round.saturating_sub(LOSS_WINDOW_ROUNDS - 1).max(1);
    turns
        .iter()
        .filter(|first| first.round <= last_start)
        .filter_map(|first| {
            let window = first.round..first.round.saturating_add(LOSS_WINDOW_ROUNDS);
            let in_window = turns.iter().filter(|turn| window.contains(&turn.round));
            let lost = sum(in_window, |figures| figures.own_turn_ground_strength_lost);
            percent(lost, first.figures.ground_strength.into())
        })
        .max()
}

/// Returns the share of the capacity that the power left unspent at war while it held its capital.
fn unspent_capacity(turns: &[Turn<'_>]) -> Option<i64> {
    let capacities = turns
        .iter()
        .filter(|turn| turn.figures.at_war && turn.figures.holds_capital)
        .filter_map(|turn| {
            turn.figures
                .capacity_unspent
                .zip(turn.figures.capacity_available)
        });
    let (unspent, available) = capacities.fold(
        (0, 0),
        |(unspent, available), (turn_unspent, turn_available)| {
            (
                unspent + i128::from(turn_unspent),
                available + i128::from(turn_available),
            )
        },
    );
    percent(unspent, available)
}

/// Returns the share of supported attacks over the turns with both an attack and a wing for it.
fn supported_attacks(turns: &[Turn<'_>]) -> Option<i64> {
    let with_wing = || {
        turns.iter().filter(|turn| {
            turn.figures.ground_attack_air_wings > 0 && turn.figures.ground_attacks > 0
        })
    };
    percent(
        sum(with_wing(), |figures| figures.supported_ground_attacks),
        sum(with_wing(), |figures| figures.ground_attacks),
    )
}

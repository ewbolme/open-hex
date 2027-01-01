//! Hand-made records with known figures.

use std::path::PathBuf;

use ai_gym::{
    Capitulation, ControlChange, GameOutcome, GameRecord, HexSide, LostUndefended, PowerRound,
    RoundRow, SeatDescription, SeatFaultKind, VictoryHex,
};
use sim_core::{HexCoord, NationId, PlayableSide};

use super::games::{ALLIED_ENTRY, AXIS_ENTRY, fault};
use super::scenario::{
    BELGIUM, BERLIN, BRUSSELS, GERMANY, LONDON, MATCH_SEED, OSTEND, SCENARIO_ID, UK, major, minor,
    slug, small_war, static_scenario,
};
use super::scratch::ScratchDirectory;

/// Builds the record of a game that the Allies won in `final_round` and in which nothing else
/// happened.
///
/// The Allies have London, Ostend and 150 victory points in every round, the Axis has Berlin and
/// 80; Brussels is neutral. Britain and Germany took a quiet turn in every round.
pub fn quiet_record(final_round: u32) -> GameRecord {
    GameRecord {
        scenario_id: SCENARIO_ID.to_owned(),
        scenario_bundle_hash: "ab".repeat(32),
        seed: MATCH_SEED,
        allies_entry: ALLIED_ENTRY.to_owned(),
        axis_entry: AXIS_ENTRY.to_owned(),
        allies: None,
        axis: None,
        gym_protocol: 1,
        baseline_commit: None,
        baseline_clean: None,
        land_contact_reach: 6,
        support_wing_min_ground_attack: 1,
        nations: vec![major(GERMANY), major(UK), minor(BELGIUM)],
        victory_hexes: vec![
            victory_hex(LONDON, "London", 10, HexSide::Allies),
            victory_hex(OSTEND, "Ostend", 10, HexSide::Allies),
            victory_hex(BERLIN, "Berlin", 10, HexSide::Axis),
            victory_hex(BRUSSELS, "Brussels", 10, HexSide::Neutral),
        ],
        allies_starting_victory_points: Some(150),
        axis_starting_victory_points: Some(80),
        outcome: GameOutcome::Victory {
            side: PlayableSide::Allies,
        },
        repeatable: true,
        final_round,
        final_state_hash: Some("cd".repeat(32)),
        allies_final_victory_points: Some(150),
        axis_final_victory_points: Some(80),
        rounds: (1..=final_round).map(quiet_round).collect(),
        seat_diagnostics: Vec::new(),
        capitulations: Vec::new(),
        control_changes: Vec::new(),
        lost_undefended: Vec::new(),
        steps: None,
        snapshots: None,
    }
}

/// Builds the record of a game of a tournament on the small war that the Allies won, between seats
/// of AI version 1 without a commit.
pub fn tournament_record(allies: &str, axis: &str, seed: u64) -> GameRecord {
    let bundle_hash = static_scenario(small_war()).bundle_hash().to_hex();
    let seat = |entry_name: &str| SeatDescription {
        entry_name: entry_name.to_owned(),
        ai_version: 1,
        scenario_bundle_hash: bundle_hash.clone(),
        protocol: 1,
        state_hash: "ef".repeat(32),
        baseline_commit: None,
        entry_commit: None,
    };
    GameRecord {
        seed,
        allies_entry: allies.to_owned(),
        axis_entry: axis.to_owned(),
        allies: Some(seat(allies)),
        axis: Some(seat(axis)),
        scenario_bundle_hash: bundle_hash.clone(),
        ..quiet_record(1)
    }
}

/// Builds the records of every game between `entries` on `seed`.
pub fn tournament_records(entries: &[&str], seed: u64) -> Vec<GameRecord> {
    entries
        .iter()
        .flat_map(|allies| entries.iter().map(move |axis| (allies, axis)))
        .map(|(allies, axis)| tournament_record(allies, axis, seed))
        .collect()
}

/// Builds the records of every game between `entries` on `seed` but for the one of `allies` against
/// `axis`.
pub fn tournament_records_without(
    entries: &[&str],
    seed: u64,
    [allies, axis]: [&str; 2],
) -> Vec<GameRecord> {
    let mut records = tournament_records(entries, seed);
    records.retain(|record| [&*record.allies_entry, &*record.axis_entry] != [allies, axis]);
    records
}

/// Saves `record` as the file `name` in `directory`.
pub fn save_record(directory: &ScratchDirectory, name: &str, record: &GameRecord) -> PathBuf {
    let text = serde_json::to_string(record).expect("a record has a JSON form");
    directory.write(name, &text)
}

/// Describes a hex with `victory_points`.
pub fn victory_hex(
    hex: HexCoord,
    name: &str,
    victory_points: u16,
    start_side: HexSide,
) -> VictoryHex {
    VictoryHex {
        hex,
        name: Some(name.to_owned()),
        victory_points,
        start_side,
    }
}

/// Builds a round in which both powers took a quiet turn.
fn quiet_round(round: u32) -> RoundRow {
    RoundRow {
        round,
        allies_victory_points: 150,
        axis_victory_points: 80,
        powers: vec![quiet_turn(UK), quiet_turn(GERMANY)],
    }
}

/// Builds a turn at war, in contact, with ten ground units of 1000 basis points each, in which the
/// power neither fought nor left anything idle or unspent.
fn quiet_turn(power: &str) -> PowerRound {
    PowerRound {
        major_power_id: slug(power),
        at_war: true,
        land_contact: true,
        holds_capital: true,
        ground_units: 10,
        ground_strength: 10_000,
        air_wings: 0,
        ground_attack_air_wings: 0,
        ships: 0,
        rear_idle_ground_units: 0,
        own_turn_ground_strength_lost: 0,
        own_turn_enemy_ground_strength_destroyed: 0,
        ground_attacks: 0,
        supported_ground_attacks: 0,
        capacity_available: Some(100),
        capacity_unspent: Some(0),
    }
}

/// Returns the British turn of `round` for a change.
pub fn british_turn(record: &mut GameRecord, round: u32) -> &mut PowerRound {
    record
        .rounds
        .iter_mut()
        .find(|row| row.round == round)
        .and_then(|row| {
            row.powers
                .iter_mut()
                .find(|turn| turn.major_power_id.as_str() == UK)
        })
        .expect("fixture: Britain took a turn in the round")
}

/// Removes the British turn of `round`, as if Britain had taken none.
pub fn remove_british_turn(record: &mut GameRecord, round: u32) {
    let row = record.rounds.iter_mut().find(|row| row.round == round);
    row.expect("fixture: the round was played")
        .powers
        .retain(|turn| turn.major_power_id.as_str() != UK);
}

/// Adds the fall of `nation` in `round`.
pub fn add_capitulation(record: &mut GameRecord, nation: NationId, round: u32) {
    record.capitulations.push(Capitulation { nation, round });
}

/// Adds a control change of a hex in `round`.
pub fn add_control_change(
    record: &mut GameRecord,
    hex: HexCoord,
    round: u32,
    from_side: HexSide,
    to_side: HexSide,
) {
    record.control_changes.push(ControlChange {
        hex,
        name: None,
        round,
        from_side,
        to_side,
    });
}

/// Adds a British victory hex that fell empty in `round` while Britain had `rear_idle_ground_units`.
pub fn add_undefended_loss(record: &mut GameRecord, round: u32, rear_idle_ground_units: u32) {
    record.lost_undefended.push(LostUndefended {
        hex: OSTEND,
        round,
        major_power_id: slug(UK),
        rear_idle_ground_units,
    });
}

/// Sets the Axis victory points at the end of `round`.
pub fn set_axis_victory_points(record: &mut GameRecord, round: u32, victory_points: i64) {
    let row = record.rounds.iter_mut().find(|row| row.round == round);
    row.expect("fixture: the round was played")
        .axis_victory_points = victory_points;
}

/// Lets the record end at the round limit instead of in a victory.
pub fn stopped_at_round_limit(mut record: GameRecord) -> GameRecord {
    record.outcome = GameOutcome::RoundLimitReached;
    record
}

/// Lets the record end in a forfeit of the Axis instead of in a victory.
pub fn forfeited(mut record: GameRecord) -> GameRecord {
    record.outcome = GameOutcome::Forfeit {
        side: PlayableSide::Axis,
        fault: fault(SeatFaultKind::AiError),
    };
    record
}

/// Lets the record end in a failure of the engine instead of in a victory.
pub fn broken_off(mut record: GameRecord) -> GameRecord {
    record.outcome = GameOutcome::EngineFailure {
        message: "made by the test".to_owned(),
    };
    record
}

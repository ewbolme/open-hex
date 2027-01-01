//! Games between scripted seats and readings of their records.

use ai_gym::{GameJob, GameOptions, GameRecord, PowerRound, SeatFault, SeatFaultKind, SeatSlot};
use ai_gym::{GameOutcome, play_game};
use sim_core::{NationId, PlayableSide, ScenarioBundle};
use turn_engine::ReplayStep;

use super::scenario::{MATCH_SEED, UK, static_scenario};
use super::scripted_seat::{ScriptedSeat, script};

/// Entry name of the Allied seat.
pub const ALLIED_ENTRY: &str = "alpha";
/// Entry name of the Axis seat.
pub const AXIS_ENTRY: &str = "beta";

/// Builds options that keep nothing, stop nothing and hold the default values of a pack.
pub fn plain_options() -> GameOptions {
    GameOptions {
        round_limit: None,
        keep_steps: false,
        snapshot_every: None,
        baseline_commit: None,
        baseline_clean: None,
        land_contact_reach: 6,
        support_wing_min_ground_attack: 1,
    }
}

/// Builds [`plain_options`] for a game that stops after `round`.
pub fn stop_after(round: u32) -> GameOptions {
    GameOptions {
        round_limit: Some(round),
        ..plain_options()
    }
}

/// Describes the game on `bundle` with [`MATCH_SEED`].
pub fn job(bundle: ScenarioBundle) -> GameJob {
    GameJob {
        scenario_id: bundle.meta.scenario_id.clone(),
        scenario: static_scenario(bundle),
        seed: MATCH_SEED,
    }
}

/// Plays `job` between two seats.
pub fn play_seats(
    job: &GameJob,
    allies: &mut ScriptedSeat,
    axis: &mut ScriptedSeat,
    options: &GameOptions,
) -> GameRecord {
    play_game(job, SeatSlot::Ready(allies), SeatSlot::Ready(axis), options)
}

/// Plays a game on `bundle` in which both sides follow `turns`.
pub fn play_script(
    bundle: ScenarioBundle,
    turns: Vec<(u32, &str, Vec<ReplayStep>)>,
    options: &GameOptions,
) -> GameRecord {
    let job = job(bundle);
    let (mut allies, mut axis) = scripted_seats(&job, turns);
    play_seats(&job, &mut allies, &mut axis, options)
}

/// Plays one round on `bundle` in which Britain takes `steps`.
pub fn play_british_turn(bundle: ScenarioBundle, steps: Vec<ReplayStep>) -> GameRecord {
    play_script(bundle, vec![(1, UK, steps)], &stop_after(1))
}

/// Starts the Allied and the Axis seat of `job`, which both follow `turns`.
pub fn scripted_seats(
    job: &GameJob,
    turns: Vec<(u32, &str, Vec<ReplayStep>)>,
) -> (ScriptedSeat, ScriptedSeat) {
    let script = script(turns);
    (
        ScriptedSeat::new(ALLIED_ENTRY, job, script.clone()),
        ScriptedSeat::new(AXIS_ENTRY, job, script),
    )
}

/// Starts the Allied and the Axis seat of `job`, which never give an order.
pub fn idle_seats(job: &GameJob) -> (ScriptedSeat, ScriptedSeat) {
    scripted_seats(job, Vec::new())
}

/// Builds the slot of a seat that could not be started.
pub fn not_started<'seat>(entry_name: &str) -> SeatSlot<'seat> {
    SeatSlot::NotStarted {
        entry_name: entry_name.to_owned(),
        fault: fault(SeatFaultKind::Start),
    }
}

/// Builds a fault without code and steps.
pub fn fault(kind: SeatFaultKind) -> SeatFault {
    SeatFault {
        kind,
        message: "made by the test".to_owned(),
        code: None,
        steps: Vec::new(),
    }
}

/// Returns the side at fault and the kind of its fault.
pub fn forfeit(record: &GameRecord) -> (PlayableSide, SeatFaultKind) {
    let (side, fault) = forfeit_fault(record);
    (side, fault.kind)
}

/// Returns the side at fault and its whole fault.
pub fn forfeit_fault(record: &GameRecord) -> (PlayableSide, &SeatFault) {
    match &record.outcome {
        GameOutcome::Forfeit { side, fault } => (*side, fault),
        other => panic!("the game did not end in a forfeit: {other:?}"),
    }
}

/// Lists the capitulations of `record` with their rounds.
pub fn falls(record: &GameRecord) -> Vec<(NationId, u32)> {
    record
        .capitulations
        .iter()
        .map(|fall| (fall.nation.clone(), fall.round))
        .collect()
}

/// Returns the row of the turn that `power` took in `round`.
pub fn power_round<'record>(
    record: &'record GameRecord,
    round: u32,
    power: &str,
) -> &'record PowerRound {
    find_power_round(record, round, power)
        .unwrap_or_else(|| panic!("no row of {power} in round {round}: {record:?}"))
}

/// Returns the row of the turn that `power` took in `round`, if it took one.
pub fn find_power_round<'record>(
    record: &'record GameRecord,
    round: u32,
    power: &str,
) -> Option<&'record PowerRound> {
    record
        .rounds
        .iter()
        .find(|row| row.round == round)?
        .powers
        .iter()
        .find(|row| row.major_power_id.as_str() == power)
}

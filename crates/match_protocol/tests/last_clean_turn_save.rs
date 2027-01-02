//! `MatchSession::last_clean_turn_save_bytes` (`wasm_bridge` design §2.6.1): the save of the last
//! clean boundary, with and without an open turn, and what it writes for dispatches and memory
//! banks. Its refusal of a missing or stale checkpoint is a white-box test inside the crate.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::{
    allies_side, build_genuinely_poisoned_session, make_dispatch, make_memory_envelope,
    mid_turn_victory_action, mid_turn_victory_bundle, sandbox_bundle, slug,
};
use match_protocol::{MatchProtocolErrorCode, MatchSession};
use sim_core::{
    GroundAction, MemoryBankKind, ScenarioBundle, StaticScenario, TurnAction, WorldStateHash,
};

/// Starts a match on `bundle`.
fn session_on(bundle: ScenarioBundle) -> MatchSession {
    let scenario = StaticScenario::from_bundle(bundle).expect("fixture: valid scenario");
    MatchSession::new(scenario, "last-clean-turn", 1939).expect("fixture: the match starts")
}

/// Starts a match on the sandbox and closes the British turn, so that the American one is next.
/// Returns it with the state hash of that boundary.
fn session_after_one_turn() -> (MatchSession, WorldStateHash) {
    let mut session = session_on(sandbox_bundle());
    session
        .end_turn("turn-1")
        .expect("fixture: the turn closes");
    let boundary_hash = session.state_hash();
    (session, boundary_hash)
}

/// Gives the first American order, which opens the turn.
fn open_the_turn(session: &mut MatchSession) {
    let order = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("usa_infantry_1"),
        },
    };
    session
        .apply_action(&order)
        .expect("fixture: a legal order");
}

/// Records a dispatch of an allied power.
fn record(session: &mut MatchSession, sequence: u32, turn_seq: u32, power: &str) {
    let role = format!("{power}_high_command");
    let dispatch = make_dispatch(
        sequence,
        turn_seq,
        1,
        "allies",
        power,
        &role,
        "stage_strategic",
        "Report.",
    );
    session
        .record_staff_dispatch(dispatch)
        .expect("fixture: a valid dispatch");
}

/// Writes the last clean turn of `session`, which plays on `bundle`, and loads it into a new
/// session.
fn reloaded(session: &MatchSession, bundle: ScenarioBundle) -> MatchSession {
    let save = session
        .last_clean_turn_save_bytes()
        .expect("the boundary is saved");
    let scenario = StaticScenario::from_bundle(bundle).expect("fixture: valid scenario");
    MatchSession::from_save_bytes(scenario, &save).expect("the save loads")
}

/// Between two turns the save has the content of `to_save_bytes`.
#[test]
fn save_without_an_open_turn_equals_the_ordinary_save() {
    let (session, boundary_hash) = session_after_one_turn();
    let ordinary_save = session.to_save_bytes().expect("fixture: a clean boundary");
    let save = session
        .last_clean_turn_save_bytes()
        .expect("the boundary is saved");
    let header = |bytes: &[u8]| MatchSession::inspect_save_header(bytes).expect("a valid header");
    assert_eq!(header(&save), header(&ordinary_save));
    assert_eq!(
        reloaded(&session, sandbox_bundle()).state_hash(),
        boundary_hash
    );
}

/// With an open turn the save is that of the boundary before it, and the open turn goes on.
#[test]
fn save_with_an_open_turn_holds_the_boundary_before_it() {
    let (mut session, boundary_hash) = session_after_one_turn();
    open_the_turn(&mut session);
    let open_hash = session.state_hash();
    let loaded = reloaded(&session, sandbox_bundle());
    assert_eq!(loaded.state_hash(), boundary_hash);
    assert_eq!(
        (loaded.current_turn_seq(), loaded.pending_steps().len()),
        (1, 0)
    );
    assert_eq!(
        (session.state_hash(), session.pending_steps().len()),
        (open_hash, 1)
    );
}

/// The strategic stage of the first turn can be saved too: the boundary is the start of the match.
#[test]
fn save_in_the_first_strategic_stage_holds_the_start_of_the_match() {
    let mut session = session_on(sandbox_bundle());
    let start_hash = session.state_hash();
    session.begin_stage2().expect("fixture: the stage opens");
    let loaded = reloaded(&session, sandbox_bundle());
    assert_eq!(
        (loaded.state_hash(), loaded.current_turn_seq()),
        (start_hash, 0)
    );
}

/// A victory inside the open turn is not yet part of the boundary.
#[test]
fn save_after_an_unsealed_victory_has_no_victor() {
    let mut session = session_on(mid_turn_victory_bundle());
    session
        .apply_action(&mid_turn_victory_action())
        .expect("fixture: the winning answer");
    assert_eq!(reloaded(&session, mid_turn_victory_bundle()).victor(), None);
}

/// Dispatches are kept up to the first one of the open turn; one of a closed turn that was stored
/// after it is left out with it.
#[test]
fn save_keeps_the_dispatches_before_the_first_unsealed_one() {
    let (mut session, _) = session_after_one_turn();
    record(&mut session, 1, 1, "uk");
    record(&mut session, 2, 2, "usa");
    record(&mut session, 3, 1, "uk");
    let loaded = reloaded(&session, sandbox_bundle());
    let sequences: Vec<u32> = loaded
        .staff_dispatches_for_side(&allies_side())
        .iter()
        .map(|dispatch| dispatch.sequence)
        .collect();
    assert_eq!(sequences, [1]);
}

/// A dispatch alone opens the turn: the ordinary save refuses and this one leaves it out.
#[test]
fn save_with_only_an_open_dispatch_leaves_it_out() {
    let (mut session, _) = session_after_one_turn();
    record(&mut session, 1, 2, "usa");
    assert!(session.to_save_bytes().is_err());
    assert!(
        reloaded(&session, sandbox_bundle())
            .staff_dispatches_for_side(&allies_side())
            .is_empty()
    );
}

/// Memory banks are the latest ones, also when they were written during the open turn.
#[test]
fn save_holds_the_memory_bank_of_the_open_turn() {
    let (mut session, _) = session_after_one_turn();
    open_the_turn(&mut session);
    let bank = make_memory_envelope("allies", "usa", 1, MemoryBankKind::Intel, r#"{"seen":1}"#);
    session
        .set_memory_envelope(&allies_side(), bank.clone())
        .expect("fixture: a valid bank");
    let loaded = reloaded(&session, sandbox_bundle());
    let stored = loaded.memory_envelope(&allies_side(), &slug("usa"), MemoryBankKind::Intel);
    assert_eq!(stored.expect("the power is known"), Some(&bank));
}

/// A session that an engine fault has broken is not saved.
#[test]
fn poisoned_session_is_refused() {
    let (_, session, _) = build_genuinely_poisoned_session("last-clean-turn", 1939, true, false);
    let error = session
        .last_clean_turn_save_bytes()
        .expect_err("the session is broken");
    assert_eq!(error.code, MatchProtocolErrorCode::SessionPoisoned);
}

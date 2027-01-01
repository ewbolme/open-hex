//! Contract tests for deterministic checkpoint retention (`MAX_RETAINED_CHECKPOINTS = 16`,
//! 750-turn worst-case gap and determinism), `TurnStart`/sealed-terminal save boundaries, and
//! `MatchSession::recover_last_clean_turn` (`G-2`, `G-5`, `INV-1`, `INV-5`).

mod common;

use common::{
    allies_side, build_genuinely_poisoned_session, make_dispatch, mid_turn_victory_action,
    mid_turn_victory_bundle, sandbox_bundle, slug, tiny_two_power_bundle, unpack_save_container,
};
use match_protocol::{MAX_RETAINED_CHECKPOINTS, MatchProtocolErrorCode, MatchSession};
use sim_core::{GroundAction, MemoryBankKind, StaticScenario, TurnAction};

/// Computes the exact expected retained `turn_seq` list after `total_turns` using the
/// authoritative `design.md` §2.3 closed-form interior-gap eviction rule.
fn expected_retained_turn_seqs(total_turns: u32) -> Vec<u32> {
    let mut retained: Vec<u32> = vec![0];
    for turn_seq in 1..=total_turns {
        retained.push(turn_seq);
        while retained.len() > MAX_RETAINED_CHECKPOINTS {
            let mut evict_index = 1_usize;
            let mut smallest_gap = u32::MAX;
            for interior_index in 1..(retained.len() - 1) {
                let gap = retained[interior_index + 1] - retained[interior_index - 1];
                if gap < smallest_gap
                    || (gap == smallest_gap && retained[interior_index] < retained[evict_index])
                {
                    smallest_gap = gap;
                    evict_index = interior_index;
                }
            }
            retained.remove(evict_index);
        }
    }
    retained
}

/// Verifies deterministic checkpoint retention strictly caps `SaveBody::checkpoints` at 16,
/// preserves `0` and `latest`, matches exact tie-break eviction over a 750-turn campaign with
/// bounded worst-case gap, and emits bit-identical saves across independent runs (`G-2`, `INV-1`,
/// `INV-5`, `§2.3`).
#[test]
fn checkpoint_retention_caps_at_16_over_750_turns_with_bounded_gap_and_determinism() {
    let scenario =
        StaticScenario::from_bundle(tiny_two_power_bundle(400)).expect("tiny 400-round scenario");
    let mut first_session =
        MatchSession::new(scenario.clone(), "soak-750", 750).expect("first session");
    let mut second_session =
        MatchSession::new(scenario.clone(), "soak-750", 750).expect("second session");

    for turn_seq in 1..=750_u32 {
        let key = format!("turn-{turn_seq}");
        let _ = first_session.end_turn(key.clone()).expect("first end_turn");
        let _ = second_session.end_turn(key).expect("second end_turn");
    }

    let first_save = first_session.to_save_bytes().expect("first save");
    let second_save = second_session.to_save_bytes().expect("second save");
    assert_eq!(
        first_save, second_save,
        "750-turn saves must be bit-identical across runs"
    );

    let header = MatchSession::inspect_save_header(&first_save).expect("inspect 750-turn header");
    assert_eq!(header.turn_seq, 750);
    assert_eq!(
        header.retained_checkpoint_count as usize,
        MAX_RETAINED_CHECKPOINTS
    );

    let unpacked = unpack_save_container(&first_save);
    let actual_turn_seqs: Vec<u32> = unpacked.body_json["checkpoints"]
        .as_array()
        .expect("checkpoints array")
        .iter()
        .map(|entry| entry["turn_seq"].as_u64().expect("turn_seq") as u32)
        .collect();
    let expected = expected_retained_turn_seqs(750);
    assert_eq!(actual_turn_seqs, expected);
    assert_eq!(actual_turn_seqs.first().copied(), Some(0));
    assert_eq!(actual_turn_seqs.last().copied(), Some(750));

    let worst_gap = actual_turn_seqs
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .max()
        .expect("non-empty windows");
    assert!(
        worst_gap <= 128,
        "750-turn checkpoint coverage must stay sparse without collapsing to tail (gap={worst_gap})"
    );

    let restored =
        MatchSession::from_save_bytes(scenario, &first_save).expect("reload 750-turn save");
    assert_eq!(restored.current_turn_seq(), 750);
    assert_eq!(restored.state_hash(), first_session.state_hash());
}

/// Verifies `to_save_bytes` enforces `TurnStart`/sealed-terminal boundaries by rejecting pending
/// steps, `Stage2Strategic`, unsealed dispatches, and poisoned sessions, while permitting sealed
/// victorious matches (`G-2`, `INV-5`).
#[test]
fn to_save_bytes_enforces_turn_start_unsealed_dispatch_poison_and_sealed_victory_boundaries() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");

    // Pending step in Stage 2 rejected with InvalidBoundary.
    let mut stage2_session =
        MatchSession::new(scenario.clone(), "save-stage2", 720).expect("new session");
    stage2_session.begin_stage2().expect("enter stage 2");
    assert_eq!(
        stage2_session
            .to_save_bytes()
            .expect_err("Stage2Strategic must block save")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    // Pending step in LiveExecution rejected with InvalidBoundary.
    let mut live_pending_session =
        MatchSession::new(scenario.clone(), "save-pending", 721).expect("new session");
    let _ = live_pending_session
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        })
        .expect("entrench unit");
    assert_eq!(
        live_pending_session
            .to_save_bytes()
            .expect_err("pending live steps must block save")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    // Unsealed open-turn dispatch at TurnStart rejected with InvalidBoundary.
    let mut unsealed_dispatch_session =
        MatchSession::new(scenario, "save-unsealed-dispatch", 722).expect("new session");
    unsealed_dispatch_session
        .record_staff_dispatch(make_dispatch(
            1,
            1,
            1,
            "allies",
            "uk",
            "uk_high_command",
            "stage_strategic",
            "Open turn dispatch",
        ))
        .expect("record open turn dispatch");
    assert_eq!(
        unsealed_dispatch_session
            .to_save_bytes()
            .expect_err("unsealed dispatch must block save")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );

    // Poisoned session rejected with SessionPoisoned.
    let (_, poisoned_session, _) =
        build_genuinely_poisoned_session("save-poisoned", 723, false, false);
    assert_eq!(
        poisoned_session
            .to_save_bytes()
            .expect_err("poisoned session must block save")
            .code,
        MatchProtocolErrorCode::SessionPoisoned
    );

    // Sealed mid-turn victory is permitted and round-trips cleanly.
    let victory_scenario =
        StaticScenario::from_bundle(mid_turn_victory_bundle()).expect("victory scenario");
    let mut victory_session =
        MatchSession::new(victory_scenario.clone(), "save-victory", 724).expect("victory session");
    let _ = victory_session
        .apply_action(&mid_turn_victory_action())
        .expect("trigger mid-turn victory");
    assert_eq!(
        victory_session
            .to_save_bytes()
            .expect_err("unsealed mid-turn victory must block save")
            .code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    let _ = victory_session
        .seal_terminal_turn("seal-win-1")
        .expect("seal terminal victory");
    let victory_save = victory_session
        .to_save_bytes()
        .expect("sealed victorious match must save cleanly");
    let reloaded_victory =
        MatchSession::from_save_bytes(victory_scenario, &victory_save).expect("reload victory");
    assert_eq!(reloaded_victory.victor(), victory_session.victor());
    assert_eq!(reloaded_victory.state_hash(), victory_session.state_hash());
}

/// Verifies `MatchSession::recover_last_clean_turn` rejects unpoisoned `TurnStart` and mid-turn
/// sessions with `InvalidBoundary` and zero mutation (`G-5`, `INV-4`, `INV-5`).
#[test]
fn recover_last_clean_turn_rejects_unpoisoned_turn_start_and_mid_turn_without_mutation() {
    let scenario = StaticScenario::from_bundle(sandbox_bundle()).expect("sandbox scenario");
    let mut session = MatchSession::new(scenario, "recover-unpoisoned", 725).expect("new session");
    let turn_start_hash = session.state_hash();

    let turn_start_error = session
        .recover_last_clean_turn()
        .expect_err("unpoisoned TurnStart recovery must fail");
    assert_eq!(
        turn_start_error.code,
        MatchProtocolErrorCode::InvalidBoundary
    );
    assert_eq!(session.state_hash(), turn_start_hash);

    let _ = session
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        })
        .expect("apply live entrench");
    let mid_turn_hash = session.state_hash();
    assert_ne!(mid_turn_hash, turn_start_hash);

    let mid_turn_error = session
        .recover_last_clean_turn()
        .expect_err("unpoisoned mid-turn recovery must fail");
    assert_eq!(mid_turn_error.code, MatchProtocolErrorCode::InvalidBoundary);
    assert_eq!(
        session.state_hash(),
        mid_turn_hash,
        "mid-turn state must remain untouched"
    );
}

/// Verifies `MatchSession::recover_last_clean_turn` restores a poisoned session to the latest
/// clean checkpoint, clears pending steps, discards unsealed dispatches, preserves committed
/// history, sealed dispatches, and memories, and resets `FowTracker` `state_revision` to `1`
/// (`G-5`, `INV-5`).
#[test]
fn recover_last_clean_turn_restores_poisoned_session_and_resets_fow_state_revision() {
    let (_, mut session, clean_checkpoint_hash) =
        build_genuinely_poisoned_session("recover-poisoned", 726, true, true);
    assert!(session.is_poisoned());

    session
        .recover_last_clean_turn()
        .expect("recover_last_clean_turn must succeed on poisoned session");

    assert!(!session.is_poisoned());
    assert_eq!(session.state_hash(), clean_checkpoint_hash);
    assert_eq!(session.current_turn_seq(), 3);
    assert_eq!(session.stage(), fog_of_war::TurnExecutionStage::TurnStart);

    // Unsealed Turn-4 dispatch was discarded while sealed Turn-1 dispatch survived.
    let allies_dispatches = session.staff_dispatches_for_side(&allies_side());
    assert_eq!(allies_dispatches.len(), 1);
    assert_eq!(allies_dispatches[0].sequence, 1);
    assert_eq!(allies_dispatches[0].turn_seq, 1);

    // Verified memory envelope survived recovery.
    let stored_memory = session
        .memory_envelope(&allies_side(), &slug("uk"), MemoryBankKind::Intel)
        .expect("own-side memory lookup");
    assert!(stored_memory.is_some());

    // Committed turn history survived recovery and pending steps were cleared (save succeeds).
    assert!(session.export_turn_bundle(3).is_ok());
    assert!(session.to_save_bytes().is_ok());

    // FowTracker state_revision reset back to 1 after engine rebuild.
    let fresh_view = session.fow_view(&allies_side()).expect("allies fow_view");
    assert_eq!(fresh_view.state_revision, 1);
}

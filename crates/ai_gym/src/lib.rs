#![cfg(not(target_arch = "wasm32"))]
#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Referee, seats, history scoring and tournaments for versions of the Standard AI.
//!
//! In a game of the gym a referee ([`play_game`]) holds the one authoritative engine and two
//! [`Seat`]s each play the power turns of one side. The referee keeps a [`GameRecord`], which is
//! scored against history milestones ([`score_history`]) and measured for competence
//! ([`measure_competence`]). [`run_tournament`] compares versions, and
//! [`table_from_records`] builds the same table from saved records.
//!
//! The crate is native only: on `wasm32` it is empty.

mod child_program;
pub mod cli;
mod competence;
mod contestant;
mod count;
mod entry;
mod error;
mod expectations;
mod game;
mod history;
mod identity;
mod in_process_seat;
mod panic_guard;
mod playable_scenario;
mod process_seat;
mod protocol;
mod record;
mod referee;
mod restricted_engine;
mod results;
mod run;
mod seat;
mod seat_builder;
mod seat_server;
mod sides;
mod standard_ai_adapter;
mod standard_error;
mod step_form;
mod tournament;
mod whole_file;
mod wording;
mod worker_pool;

pub use competence::{CompetenceResult, PowerCompetence, check_competence, measure_competence};
pub use entry::{Entry, EntrySource};
pub use error::{GymError, GymErrorCode};
pub use expectations::{
    CompetenceThresholds, Expectations, Milestone, MilestoneCondition, load_expectations,
};
pub use game::{GameJob, GameOptions, SeatSlot, play_game};
pub use history::{HistoryScore, MilestoneResult, score_history};
pub use in_process_seat::{InProcessSeat, TurnPlayer};
pub use process_seat::ProcessSeat;
pub use record::{
    Capitulation, ControlChange, GameOutcome, GameRecord, HexSide, LostUndefended, MapSnapshot,
    PowerRound, RoundRow, SeatDiagnosticsRow, SnapshotGroundUnit, VictoryHex, load_record,
};
pub use restricted_engine::RestrictedEngine;
pub use results::{PlayResult, ScoreResult};
pub use seat::{
    AiTurn, Seat, SeatDescription, SeatDiagnostics, SeatFault, SeatFaultKind, SeatTurn,
};
pub use seat_builder::{Baseline, BuiltSeat, build_seat, resolve_baseline};
pub use tournament::{
    CompetenceFailure, CompetenceTally, ExcludedEntry, ForfeitCount, GameLine, HistoryCount,
    IncompleteGame, MilestoneTally, MissingGame, PairingResult, SeedMargin, SelfPlayResult,
    TournamentEntry, TournamentPlan, TournamentTable, run_tournament, table_from_records,
};

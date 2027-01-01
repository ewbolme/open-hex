//! `ai-gym seat`: one game served as a seat over standard input and output.

use std::io;
use std::path::PathBuf;

use clap::Args;

use super::{DELIVERED, NOT_DELIVERED};
use crate::error::GymError;
use crate::in_process_seat::InProcessSeat;
use crate::playable_scenario::load_scenario;
use crate::seat_server::{ServiceEnd, serve};
use crate::standard_error::report;

/// Name of the entry in the seat's own process. The referee has the real one.
const LOCAL_ENTRY_NAME: &str = "seat";

/// Arguments of `ai-gym seat`.
#[derive(Debug, Args)]
pub(super) struct SeatArguments {
    /// Scenario directory or .openhex archive.
    #[arg(long, value_name = "PATH")]
    scenario: PathBuf,
    /// Match seed.
    #[arg(long, value_name = "SEED")]
    seed: u64,
}

/// Serves the seat until it is stopped, its input ends or it reported a failure.
pub(super) fn run(arguments: &SeatArguments) -> Result<u8, GymError> {
    let scenario = load_scenario(&arguments.scenario)?.scenario;
    let mut seat = InProcessSeat::new(LOCAL_ENTRY_NAME, scenario, arguments.seed)?;
    let (mut requests, mut answers) = (io::stdin().lock(), io::stdout().lock());
    Ok(match serve(&mut seat, &mut requests, &mut answers) {
        Ok(ServiceEnd::Stopped) => DELIVERED,
        Ok(ServiceEnd::Failed) => NOT_DELIVERED,
        Err(error) => {
            report(&format!("the conversation with the gym broke off: {error}"));
            NOT_DELIVERED
        }
    })
}

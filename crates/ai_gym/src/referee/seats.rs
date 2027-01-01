//! The two seats of a game as the referee deals with them.

use sim_core::PlayableSide;

use crate::game::{GameOptions, SeatSlot};
use crate::panic_guard::guarded;
use crate::protocol::PROTOCOL_VERSION;
use crate::record::GameOutcome;
use crate::seat::{Seat, SeatDescription, SeatFault, SeatFaultKind};
use crate::sides::side_name;

/// What a message says in place of a value that there is not.
const UNKNOWN: &str = "unknown";

/// The seat of one side with the description it gave before the game.
enum SideSeat<'seat> {
    /// A started seat.
    Started {
        /// The seat.
        seat: &'seat mut dyn Seat,
        /// What it said about itself, or `None` when it panicked instead.
        description: Option<SeatDescription>,
    },
    /// A seat that could not be started.
    NotStarted {
        /// Name of the entry.
        entry_name: String,
        /// Why it could not be started.
        fault: SeatFault,
    },
}

/// Both seats of a game.
pub(super) struct Seats<'seat> {
    /// Plays the Allies.
    allies: SideSeat<'seat>,
    /// Plays the Axis.
    axis: SideSeat<'seat>,
}

/// What the referee's side of a game is, to hold a seat's description against.
pub(super) struct ExpectedSeat<'game> {
    /// Bundle hash of the scenario.
    pub(super) scenario_bundle_hash: &'game str,
    /// State hash of the referee's engine.
    pub(super) state_hash: &'game str,
    /// Options of the game, which hold the run's baseline commit.
    pub(super) options: &'game GameOptions,
}

impl<'seat> SideSeat<'seat> {
    /// Takes over a slot and reads the description of its seat.
    fn new<'slot: 'seat>(slot: SeatSlot<'slot>) -> Self {
        match slot {
            SeatSlot::Ready(seat) => {
                let description = guarded(|| seat.describe()).ok();
                Self::Started { seat, description }
            }
            SeatSlot::NotStarted { entry_name, fault } => Self::NotStarted { entry_name, fault },
        }
    }

    /// Returns the description of a started seat.
    fn description(&self) -> Option<&SeatDescription> {
        match self {
            Self::Started { description, .. } => description.as_ref(),
            Self::NotStarted { .. } => None,
        }
    }

    /// Returns the name of the entry.
    fn entry_name(&self) -> &str {
        match self {
            Self::Started { description, .. } => description
                .as_ref()
                .map_or(UNKNOWN, |description| &description.entry_name),
            Self::NotStarted { entry_name, .. } => entry_name,
        }
    }
}

impl<'seat> Seats<'seat> {
    /// Takes over the seats of a game.
    pub(super) fn new<'allies: 'seat, 'axis: 'seat>(
        allies: SeatSlot<'allies>,
        axis: SeatSlot<'axis>,
    ) -> Self {
        Self {
            allies: SideSeat::new(allies),
            axis: SideSeat::new(axis),
        }
    }

    /// Returns the name of the entry that plays `side`.
    pub(super) fn entry_name(&self, side: PlayableSide) -> String {
        self.of(side).entry_name().to_owned()
    }

    /// Returns what the seat of `side` said about itself, or `None` when it did not start.
    pub(super) fn description(&self, side: PlayableSide) -> Option<SeatDescription> {
        self.of(side).description().cloned()
    }

    /// Checks that the seat of `side` started and plays the referee's game.
    pub(super) fn check(
        &self,
        side: PlayableSide,
        expected: &ExpectedSeat<'_>,
    ) -> Result<(), GameOutcome> {
        let checked = match self.of(side) {
            SideSeat::Started {
                description: Some(description),
                ..
            } => check_description(description, expected),
            SideSeat::Started {
                description: None, ..
            } => {
                return Err(GameOutcome::EngineFailure {
                    message: format!(
                        "the seat of the {} panicked while it described itself",
                        side_name(side)
                    ),
                });
            }
            SideSeat::NotStarted { fault, .. } => Err(fault.clone()),
        };
        checked.map_err(|fault| GameOutcome::Forfeit { side, fault })
    }

    /// Makes one exchange with the seat of `side`; a fault is a forfeit of that side.
    pub(super) fn ask<Answer>(
        &mut self,
        side: PlayableSide,
        exchange: impl FnOnce(&mut dyn Seat) -> Result<Answer, SeatFault>,
    ) -> Result<Answer, GameOutcome> {
        let side_seat = match side {
            PlayableSide::Allies => &mut self.allies,
            PlayableSide::Axis => &mut self.axis,
        };
        let answer = match side_seat {
            SideSeat::Started { seat, .. } => exchange(&mut **seat),
            SideSeat::NotStarted { fault, .. } => Err(fault.clone()),
        };
        answer.map_err(|fault| GameOutcome::Forfeit { side, fault })
    }

    /// Tells every started seat that the game is over. A panic of one of them changes nothing any
    /// more.
    pub(super) fn stop(self) {
        for side_seat in [self.allies, self.axis] {
            if let SideSeat::Started { seat, .. } = side_seat {
                let _ = guarded(|| seat.stop());
            }
        }
    }

    /// Returns the seat of `side`.
    fn of(&self, side: PlayableSide) -> &SideSeat<'seat> {
        match side {
            PlayableSide::Allies => &self.allies,
            PlayableSide::Axis => &self.axis,
        }
    }
}

/// Checks the description of a started seat in the order of design §2.2.2.
fn check_description(
    description: &SeatDescription,
    expected: &ExpectedSeat<'_>,
) -> Result<(), SeatFault> {
    let gym_protocol = PROTOCOL_VERSION.to_string();
    compare(
        "protocol number",
        &description.protocol.to_string(),
        &gym_protocol,
    )?;
    compare(
        "scenario bundle hash",
        &description.scenario_bundle_hash,
        expected.scenario_bundle_hash,
    )?;
    compare(
        "starting state hash",
        &description.state_hash,
        expected.state_hash,
    )?;
    match &description.baseline_commit {
        Some(seat_baseline) => match expected.options.baseline_commit.as_deref() {
            Some(run_baseline) => compare("baseline commit", seat_baseline, run_baseline),
            None => Err(mismatch("baseline commit", seat_baseline, UNKNOWN)),
        },
        None => Ok(()),
    }
}

/// Compares one value of the seat with the referee's.
fn compare(check: &str, seat_value: &str, referee_value: &str) -> Result<(), SeatFault> {
    if seat_value == referee_value {
        return Ok(());
    }
    Err(mismatch(check, seat_value, referee_value))
}

/// Builds the fault of a seat whose value differs from the referee's.
fn mismatch(check: &str, seat_value: &str, referee_value: &str) -> SeatFault {
    SeatFault::new(
        SeatFaultKind::Mismatch,
        format!("wrong {check}: the seat has {seat_value}, the referee has {referee_value}"),
    )
}

//! The dispatch core: the scenario slot, the match slot and the replay slot, and what all typed
//! methods share. The methods of each area are in the module of that area.

use tactical_executor::PROTOCOL_ABI_VERSION;

use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::live_match::MemoryStatisticsDto;
use crate::match_slot::LiveMatch;
use crate::replay_slot::OpenReplay;
use crate::request_json::to_json;
use crate::scenario_slot::ScenarioSlot;

/// What the bridge did about a session that an engine fault left unusable (design §2.3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Recovery {
    /// The session is sound; nothing was done.
    Sound,
    /// The last clean boundary was restored and the open turn is gone.
    TurnDiscarded,
    /// The boundary could not be restored and the match was closed.
    MatchClosed,
}

impl Recovery {
    /// Tells whether the session needed no recovery.
    pub(crate) const fn left_the_match_sound(self) -> bool {
        matches!(self, Self::Sound)
    }

    /// Marks `error` with what the recovery did to the match.
    pub(crate) fn mark(self, error: BridgeError) -> BridgeError {
        match self {
            Self::Sound => error,
            Self::TurnDiscarded => error.turn_discarded(),
            Self::MatchClosed => error.match_closed(),
        }
    }
}

/// One bridge: at most one scenario, one live match and one replay (INV-8).
///
/// Structured requests and results are JSON text; every failure is a [`BridgeError`].
#[derive(Debug, Default)]
pub struct BridgeCore {
    /// The loaded scenario.
    pub(crate) scenario: Option<ScenarioSlot>,
    /// The live match.
    pub(crate) live_match: Option<LiveMatch>,
    /// The open replay.
    pub(crate) replay: Option<OpenReplay>,
    /// The view epoch given out last; the first one given out is 1.
    last_view_epoch: u32,
    /// Whether `init_match` may read a scenario from a directory; only the native program does.
    pub(crate) accepts_directory_sources: bool,
    /// How many open turns this bridge has discarded while restoring a clean boundary; the
    /// native program tells its client of each one.
    #[cfg(feature = "match-host")]
    discarded_turn_count: u32,
}

impl BridgeCore {
    /// Creates a bridge with three empty slots.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the `PROTOCOL_ABI_VERSION` that the crate was compiled with.
    #[must_use]
    pub fn abi_version(&self) -> &'static str {
        PROTOCOL_ABI_VERSION
    }

    /// Returns the `MemoryStatisticsDto` of this instance.
    ///
    /// # Errors
    ///
    /// `INTERNAL_ERROR` when the result cannot be written as JSON.
    pub fn get_memory_statistics(&mut self) -> Result<String, BridgeError> {
        to_json(&MemoryStatisticsDto {
            linear_memory_pages: linear_memory_pages(),
        })
    }

    /// Returns the loaded scenario, or `SCENARIO_NOT_LOADED`.
    pub(crate) fn scenario(&self) -> Result<&ScenarioSlot, BridgeError> {
        let scenario = self.scenario.as_ref();
        scenario.ok_or_else(|| BridgeError::new(BridgeErrorCode::ScenarioNotLoaded))
    }

    /// Returns the live match, or `MATCH_NOT_OPEN`.
    pub(crate) fn live_match(&self) -> Result<&LiveMatch, BridgeError> {
        let live_match = self.live_match.as_ref();
        live_match.ok_or_else(|| BridgeError::new(BridgeErrorCode::MatchNotOpen))
    }

    /// Returns the live match for a change, or `MATCH_NOT_OPEN`.
    pub(crate) fn live_match_mut(&mut self) -> Result<&mut LiveMatch, BridgeError> {
        let live_match = self.live_match.as_mut();
        live_match.ok_or_else(|| BridgeError::new(BridgeErrorCode::MatchNotOpen))
    }

    /// Takes the next view epoch of this instance.
    pub(crate) fn next_view_epoch(&mut self) -> u32 {
        self.last_view_epoch = self.last_view_epoch.saturating_add(1);
        self.last_view_epoch
    }

    /// Returns how many open turns this bridge has discarded so far.
    #[cfg(feature = "match-host")]
    pub(crate) const fn discarded_turn_count(&self) -> u32 {
        self.discarded_turn_count
    }

    /// Restores the last clean boundary when an engine fault has left the session unusable, and
    /// closes the match when that fails too, so that no later call meets such a session.
    pub(crate) fn recover_if_poisoned(&mut self) -> Recovery {
        let Some(live_match) = self.live_match.as_mut() else {
            return Recovery::Sound;
        };
        if !live_match.session.is_poisoned() {
            return Recovery::Sound;
        }
        if live_match.session.recover_last_clean_turn().is_err() {
            self.live_match = None;
            return Recovery::MatchClosed;
        }
        #[cfg(feature = "match-host")]
        {
            self.discarded_turn_count = self.discarded_turn_count.saturating_add(1);
        }
        let view_epoch = self.next_view_epoch();
        if let Some(restored_match) = self.live_match.as_mut() {
            restored_match.enter_new_state(view_epoch);
        }
        Recovery::TurnDiscarded
    }
}

/// Reads the size of the module's linear memory in pages.
#[cfg(target_arch = "wasm32")]
fn linear_memory_pages() -> u32 {
    u32::try_from(core::arch::wasm32::memory_size(0)).unwrap_or(u32::MAX)
}

/// Outside WebAssembly there is no linear memory to measure.
#[cfg(not(target_arch = "wasm32"))]
const fn linear_memory_pages() -> u32 {
    0
}

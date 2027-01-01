//! The start position, built from a pack and examined with the rule crates.

use std::collections::{BTreeMap, BTreeSet};

use campaign_and_events::CampaignError;
use economy_and_production::EconomyError;
use fog_of_war::FowError;
use ground_and_supply::GroundError;
use scenario_schema::{EventId, MajorPowerId, NationId, PlayableSide};
use sim_core::SimError;

use crate::loaded_pack::LoadedPack;

/// A rule crate refused the start position.
#[derive(Debug, thiserror::Error)]
pub enum StartPositionError {
    /// `sim_core` could not build the world.
    #[error(transparent)]
    World(#[from] SimError),
    /// `ground_and_supply` could not compute supply.
    #[error(transparent)]
    Supply(#[from] GroundError),
    /// `fog_of_war` could not build a side's view.
    #[error(transparent)]
    View(#[from] FowError),
    /// `economy_and_production` could not start a power's turn.
    #[error(transparent)]
    Economy(#[from] EconomyError),
    /// `campaign_and_events` could not evaluate the first round.
    #[error(transparent)]
    Campaign(#[from] CampaignError),
    /// The start position check is not built yet.
    #[error("the start position check is not built yet")]
    NotBuilt,
}

/// Ground units of one major power and the minor nations aligned to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnitsInSupply {
    /// Units on a hex with a supply level of at least 50.
    pub in_supply: u32,
    /// All units on the map.
    pub total: u32,
}

/// Supply of the start position under one weather.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SupplyReport {
    /// Whether the capital of each major power and each aligned minor nation is in supply.
    pub capitals: BTreeMap<NationId, bool>,
    /// Ground units in supply, by major power.
    pub ground_units: BTreeMap<MajorPowerId, UnitsInSupply>,
}

/// What the rule crates make of the start position.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StartPositionReport {
    /// Whether the entity conservation check of `sim_core` passes.
    pub entities_conserved: bool,
    /// Playable sides for which `fog_of_war` built a view.
    pub sides_with_view: BTreeSet<PlayableSide>,
    /// Supply under the pack's initial weather.
    pub initial_supply: SupplyReport,
    /// Supply with every weather zone set to `snow_blizzard`.
    pub snow_supply: SupplyReport,
    /// Industrial capacity of each major power in its first turn.
    pub industrial_capacity: BTreeMap<MajorPowerId, i64>,
    /// Events that fire in round 1.
    pub events_in_round_one: Vec<EventId>,
    /// Nations that capitulate in round 1.
    pub capitulations_in_round_one: Vec<NationId>,
    /// Side that has won in round 1.
    pub victor_in_round_one: Option<PlayableSide>,
}

/// Builds the initial world of `pack` and examines it with the rule crates.
///
/// The report is the same for every match seed.
///
/// # Errors
///
/// Returns [`StartPositionError`] when a rule crate returns an error.
pub fn check_start_position(_pack: &LoadedPack) -> Result<StartPositionReport, StartPositionError> {
    Err(StartPositionError::NotBuilt)
}

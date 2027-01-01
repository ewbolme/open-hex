//! The start position, built from a pack and examined with the rule crates.

mod supply;

use std::collections::{BTreeMap, BTreeSet};

use campaign_and_events::{
    CampaignError, evaluate_campaign_events, evaluate_capitulations, evaluate_victory,
};
use economy_and_production::{EconomyError, start_power_economy_turn};
use fog_of_war::{FowError, FowSession};
use ground_and_supply::GroundError;
use scenario_schema::{
    EventId, HexCoord, HexId, MajorPowerId, NationId, PlayableSide, SideDef, SideId, UnitId,
    WeatherZoneId,
};
use sim_core::{SimError, WorldState};

pub use self::supply::{SupplyReport, UnitsInSupply};
use self::supply::{examine_initial_supply, examine_snow_supply};
use crate::hex_label::{hex_id_label, hex_label};
use crate::loaded_pack::LoadedPack;
use crate::nation_identifier::nation_identifier;
use crate::world_setup::build_start_world;

/// A rule crate refused the start position.
#[derive(Debug, thiserror::Error)]
pub enum StartPositionError {
    /// `sim_core` could not build the world.
    #[error(
        "cannot build the world of round 1: {0}; load the pack with scenario_schema and correct \
         the entry it rejects"
    )]
    World(#[source] SimError),
    /// `sim_core` could not set a weather zone to snow.
    #[error(
        "cannot set weather zone {zone} to snow in round 1: {source}; check the zone in \
         data/weather.toml"
    )]
    Snow {
        /// Weather zone that was being set.
        zone: WeatherZoneId,
        /// Error of `sim_core`.
        source: SimError,
    },
    /// `ground_and_supply` could not compute supply.
    #[error(
        "cannot compute supply in round 1 under {weather}: {source}; check the depots, ports, \
         rail and headquarters of the pack"
    )]
    Supply {
        /// Weather for which supply was computed.
        weather: &'static str,
        /// Error of `ground_and_supply`.
        source: GroundError,
    },
    /// The hex of a capital could not be read.
    #[error(
        "cannot read the supply of the capital of {} at hex {}: {source}; \
         correct the nation's capital_hex",
        nation_identifier(nation),
        hex_label(HexCoord::new(*column, *row))
    )]
    CapitalHex {
        /// Nation whose capital was examined.
        nation: NationId,
        /// Column of the capital's hex.
        column: u16,
        /// Row of the capital's hex.
        row: u16,
        /// Error of `sim_core`.
        source: SimError,
    },
    /// The hex of a ground unit could not be read.
    #[error(
        "cannot read the supply of ground unit {unit} at hex {}: {source}; correct the \
         unit's hex in data/oob.toml",
        hex_id_label(*hex, *map_width)
    )]
    UnitHex {
        /// Ground unit that was examined.
        unit: UnitId,
        /// Hex the unit stands on.
        hex: HexId,
        /// Width of the map, from which the message gives the hex as `(x, y)`.
        map_width: u16,
        /// Error of `sim_core`.
        source: SimError,
    },
    /// `fog_of_war` could not build a side's view.
    #[error(
        "cannot build the view of side {side} in round 1: {source}; check the side and its powers \
         in the pack's factions"
    )]
    View {
        /// Side whose view was being built.
        side: SideId,
        /// Error of `fog_of_war`.
        source: FowError,
    },
    /// `economy_and_production` could not start a power's turn.
    #[error(
        "cannot start the economy of {power} in round 1: {source}; check the power's factories, \
         stockpiles and research in the pack"
    )]
    Economy {
        /// Major power whose turn was being started.
        power: MajorPowerId,
        /// Error of `economy_and_production`.
        source: EconomyError,
    },
    /// `campaign_and_events` could not evaluate the first round.
    #[error("cannot evaluate the {step} of round 1: {source}; {next_step}")]
    Campaign {
        /// What was being evaluated.
        step: &'static str,
        /// What to check in the pack.
        next_step: &'static str,
        /// Error of `campaign_and_events`.
        source: CampaignError,
    },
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

/// Outcome of the campaign rules in round 1.
struct RoundOneOutcome {
    /// Events that fired.
    events: Vec<EventId>,
    /// Nations that capitulated.
    capitulations: Vec<NationId>,
    /// Side that has won.
    victor: Option<PlayableSide>,
}

/// Builds the initial world of `pack` and examines it with the rule crates.
///
/// The report is the same for every match seed.
///
/// # Errors
///
/// Returns [`StartPositionError`] when a rule crate returns an error.
pub fn check_start_position(pack: &LoadedPack) -> Result<StartPositionReport, StartPositionError> {
    let start_world = build_start_world(pack).map_err(StartPositionError::World)?;
    let round_one = evaluate_round_one(start_world.clone())?;
    Ok(StartPositionReport {
        entities_conserved: start_world.verify_cinv6().is_ok(),
        sides_with_view: build_side_views(&start_world)?,
        initial_supply: examine_initial_supply(&start_world)?,
        snow_supply: examine_snow_supply(&start_world)?,
        industrial_capacity: measure_industrial_capacity(start_world)?,
        events_in_round_one: round_one.events,
        capitulations_in_round_one: round_one.capitulations,
        victor_in_round_one: round_one.victor,
    })
}

/// Builds the view of each playable side and returns the sides that have one.
fn build_side_views(
    start_world: &WorldState,
) -> Result<BTreeSet<PlayableSide>, StartPositionError> {
    let session = FowSession::new(start_world.clone());
    let mut sides_with_view = BTreeSet::new();
    for (side, definition) in start_world.static_scenario().sides() {
        if let SideDef::Playable {
            side: playable_side,
        } = definition
        {
            session
                .fow_view(side)
                .map_err(|source| StartPositionError::View {
                    side: side.clone(),
                    source,
                })?;
            sides_with_view.insert(*playable_side);
        }
    }
    Ok(sides_with_view)
}

/// Starts the first economy turn of each major power and returns the capacity it produced.
fn measure_industrial_capacity(
    mut world: WorldState,
) -> Result<BTreeMap<MajorPowerId, i64>, StartPositionError> {
    let powers: Vec<MajorPowerId> = world
        .static_scenario()
        .major_power_defs()
        .keys()
        .cloned()
        .collect();
    powers
        .into_iter()
        .map(|power| match start_power_economy_turn(&mut world, &power) {
            Ok(report) => Ok((power, report.produced_ic)),
            Err(source) => Err(StartPositionError::Economy { power, source }),
        })
        .collect()
}

/// Evaluates events, capitulations and victory once, as at the end of round 1.
fn evaluate_round_one(mut world: WorldState) -> Result<RoundOneOutcome, StartPositionError> {
    let events = evaluate_campaign_events(&mut world)
        .map_err(|source| StartPositionError::Campaign {
            step: "events",
            next_step: "run the Events authoring check and correct data/events.toml",
            source,
        })?
        .triggered_events;
    // An event may end the match, after which capitulations are not evaluated.
    let capitulations = if world.turn_meta().victor.is_some() {
        Vec::new()
    } else {
        evaluate_capitulations(&mut world)
            .map_err(|source| StartPositionError::Campaign {
                step: "capitulations",
                next_step: "check the morale and capital of each nation in the pack",
                source,
            })?
            .capitulated_nations
    };
    let victor = evaluate_victory(&mut world, true)
        .map_err(|source| StartPositionError::Campaign {
            step: "victory",
            next_step: "run the Victory authoring check and correct the victory points",
            source,
        })?
        .winner;
    Ok(RoundOneOutcome {
        events,
        capitulations,
        victor,
    })
}

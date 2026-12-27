//! Read-only `FowView`-safe diplomatic status view, belligerency and friendly-access predicates,
//! and runtime diplomacy/weather state structs (`CINV-2`, `RSK-040`, `RSK-075`, `RSK-121`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    CommandNodeId, EventId, HexId, InitialAlignment, MajorPowerId, MinorNationId, NationId, SideId,
    WeatherState, WeatherZoneId,
};
use serde::{Deserialize, Serialize};

use crate::error::{SimError, SimErrorCode};

/// Read-only diplomatic status snapshot for a nation, safe for `FowView` callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationDiplomaticStatus {
    /// Current faction side identifier (immutable for major powers).
    pub side_id: SideId,
    /// Whether this nation is currently belligerent at war.
    pub belligerent: bool,
    /// Whether this nation has capitulated.
    pub capitulated: bool,
    /// Whether this nation is currently spawned on the map.
    pub spawned: bool,
    /// Controlling major power for aligned minor nations, or `None`.
    pub controlling_major_power: Option<MajorPowerId>,
}

/// Read-only diplomatic lookup abstraction shared by `WorldState`, `DiplomacyWeatherState`, and
/// downstream `FowView` implementations (`CINV-2`).
pub trait DiplomaticStatusView {
    /// Returns the diplomatic status of `nation`, or `None` if `nation` does not exist.
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus>;
}

/// Evaluates whether `actor` may attack or raid `target` under pair-wise belligerency rules.
///
/// Precedence:
/// 1. Both `actor` and `target` must exist (`Err(UnknownEntity)` otherwise).
/// 2. Returns `Ok(false)` if either nation is unspawned or capitulated.
/// 3. Requires both nations belligerent with distinct `SideId`s.
///
/// # Errors
///
/// Returns [`SimErrorCode::UnknownEntity`] if either `actor` or `target` is absent from `diplomacy`.
pub fn can_attack_or_raid(
    diplomacy: &impl DiplomaticStatusView,
    actor: &MajorPowerId,
    target: &NationId,
) -> Result<bool, SimError> {
    let actor_nation = NationId::Major { id: actor.clone() };
    let actor_status = diplomacy
        .nation_diplomatic_status(&actor_nation)
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "actor major power does not exist in diplomatic view",
            )
        })?;
    let target_status = diplomacy.nation_diplomatic_status(target).ok_or_else(|| {
        SimError::new(
            SimErrorCode::UnknownEntity,
            "target nation does not exist in diplomatic view",
        )
    })?;

    if !actor_status.spawned
        || actor_status.capitulated
        || !target_status.spawned
        || target_status.capitulated
    {
        return Ok(false);
    }

    Ok(actor_status.belligerent
        && target_status.belligerent
        && actor_status.side_id != target_status.side_id)
}

/// Evaluates whether `actor` may share friendly transit, basing, or supply access with
/// `territory_owner`.
///
/// Precedence:
/// 1. Both `actor` and `territory_owner` must exist (`Err(UnknownEntity)` otherwise).
/// 2. Returns `Ok(false)` if either nation is unspawned or capitulated.
/// 3. Returns `Ok(true)` for same-power access (`actor == territory_owner` or
///    `territory_owner.controlling_major_power == Some(actor)`), even while pre-war neutral.
/// 4. Requires both nations belligerent with matching `SideId` for cross-power allied access.
///
/// # Errors
///
/// Returns [`SimErrorCode::UnknownEntity`] if either `actor` or `territory_owner` is absent from
/// `diplomacy`.
pub fn can_share_friendly_access(
    diplomacy: &impl DiplomaticStatusView,
    actor: &MajorPowerId,
    territory_owner: &NationId,
) -> Result<bool, SimError> {
    let actor_nation = NationId::Major { id: actor.clone() };
    let actor_status = diplomacy
        .nation_diplomatic_status(&actor_nation)
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "actor major power does not exist in diplomatic view",
            )
        })?;
    let owner_status = diplomacy
        .nation_diplomatic_status(territory_owner)
        .ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "territory owner nation does not exist in diplomatic view",
            )
        })?;

    if !actor_status.spawned
        || actor_status.capitulated
        || !owner_status.spawned
        || owner_status.capitulated
    {
        return Ok(false);
    }

    let is_same_controlling_power = matches!(territory_owner, NationId::Major { id } if id == actor)
        || owner_status.controlling_major_power.as_ref() == Some(actor);
    if is_same_controlling_power {
        return Ok(true);
    }

    Ok(actor_status.belligerent
        && owner_status.belligerent
        && actor_status.side_id == owner_status.side_id)
}

/// Runtime diplomatic and morale/mobilization state of a major power.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajorPowerState {
    /// Immutable playable side identifier.
    pub side_id: SideId,
    /// One-way war-entry flag.
    pub belligerent: bool,
    /// One-way capitulation flag.
    pub capitulated: bool,
    /// Current national morale in basis points (`0..=BPS_SCALE`).
    pub morale_bps: u16,
    /// Current industrial mobilization in basis points (`0..=BPS_SCALE`).
    pub mobilization_bps: u16,
    /// Immutable land capital hex identifier.
    pub capital_hex: HexId,
}

/// Runtime diplomatic, lifecycle, and morale/mobilization state of a minor nation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinorNationState {
    /// Current side identifier (isolated neutral side when unaligned, controller's side when aligned).
    pub side_id: SideId,
    /// Controlling major power once aligned, or `None`.
    pub controlling_major_power: Option<MajorPowerId>,
    /// Default active command node once aligned, or `None`.
    pub default_command_node_id: Option<CommandNodeId>,
    /// War-entry flag coupled to controlling major power.
    pub belligerent: bool,
    /// One-way capitulation flag.
    pub capitulated: bool,
    /// Whether this minor nation has spawned on the map.
    pub spawned: bool,
    /// Optional diplomatic alignment lean (unaligned non-spawnable minors only; non-zero bps).
    pub alignment: Option<InitialAlignment>,
    /// Current morale in basis points (`0..=BPS_SCALE`).
    pub morale_bps: u16,
    /// Current mobilization in basis points (`0..=BPS_SCALE`).
    pub mobilization_bps: u16,
    /// Immutable land capital hex identifier.
    pub capital_hex: HexId,
}

/// Canonical diplomacy, seasonal weather, decision flags, and campaign event tracking state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiplomacyWeatherState {
    /// Per-major-power runtime diplomatic state keyed 1:1 with declared major powers.
    pub major_powers: BTreeMap<MajorPowerId, MajorPowerState>,
    /// Per-minor-nation runtime diplomatic state keyed 1:1 with declared minor nations.
    pub minor_nations: BTreeMap<MinorNationId, MinorNationState>,
    /// Current weather state per weather zone keyed 1:1 with declared weather zones.
    pub weather_zones: BTreeMap<WeatherZoneId, WeatherState>,
    /// Active campaign decision flags (`false` entries stripped).
    pub decision_flags: BTreeMap<String, bool>,
    /// One-shot campaign events that have already fired.
    pub fired_one_shot_events: BTreeSet<EventId>,
    /// Currently pending interactive decision prompts mapped to their target major power.
    pub pending_decisions: BTreeMap<EventId, MajorPowerId>,
}

impl DiplomaticStatusView for DiplomacyWeatherState {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        match nation {
            NationId::Major { id } => {
                let power = self.major_powers.get(id)?;
                Some(NationDiplomaticStatus {
                    side_id: power.side_id.clone(),
                    belligerent: power.belligerent,
                    capitulated: power.capitulated,
                    spawned: true,
                    controlling_major_power: Some(id.clone()),
                })
            }
            NationId::Minor { id } => {
                let minor = self.minor_nations.get(id)?;
                Some(NationDiplomaticStatus {
                    side_id: minor.side_id.clone(),
                    belligerent: minor.belligerent,
                    capitulated: minor.capitulated,
                    spawned: minor.spawned,
                    controlling_major_power: minor.controlling_major_power.clone(),
                })
            }
        }
    }
}

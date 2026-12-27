//! Shared seeded ground combat kernel resolving deliberate `AttackHex`, `SurpriseEncounter`
//! ambushes, and Cut 10 `AmphibiousAssault` with two-phase read-then-commit atomicity (`G-5`,
//! `INV-1`, `INV-3`, `INV-4`, `INV-5`, `RSK-024`, `RSK-122`).

use std::cmp::Reverse;
use std::collections::BTreeSet;

use fog_of_war::{
    AnnotatedDomainEvent, CombatDomain, CombatParticipantRef, CombatSupportView,
    RawCombatParticipant, RawCombatReport,
};
use sim_core::{
    CommandNodeKind, EffectiveGroundStats, EntityRngKey, GroundUnitLocation, GroundUnitState,
    HexCoord, HexId, MajorPowerId, NationId, PlayableSide, SideId, SimDomainId, SimPhaseId,
    SimRngKey, TerrainType, UnitId, VeterancyTier, VeterancyXp, WeatherState, WorldState,
    hex_distance, odd_q_neighbors,
};

use crate::capture::capture_land_hex;
use crate::diplomacy::{playable_side_for_side_id, resolve_active_controller, side_id_for_nation};
use crate::error::{GroundError, GroundErrorCode, map_sim_error};
use crate::movement::direction_between_coordinates;
use crate::types::{GroundActionOutcome, GroundCombatRequest};
use crate::{
    BASE_EXCHANGE_LOSS_BPS, ENCIRCLED_EXTRA_LOSS_BPS, FIELD_HQ_COMBAT_BONUS_BPS,
    FIELD_HQ_COMMAND_RANGE_HEXES, MAX_COMBAT_LOSS_BPS, MIN_COMBAT_LOSS_BPS,
    RETREAT_LOW_STRENGTH_BPS, RETREAT_TRIGGER_LOSS_BPS,
};

/// Verified Phase 1 combatants, controllers, coordinates, sides, weather, and effective stats.
struct ValidatedCombatContext<'a> {
    attacker: &'a GroundUnitState,
    defender: &'a GroundUnitState,
    attacker_is_embarked: bool,
    attacker_coordinate: HexCoord,
    target_coordinate: HexCoord,
    attacker_controller: MajorPowerId,
    defender_controller: MajorPowerId,
    attacker_side_id: SideId,
    defender_side_id: SideId,
    attacker_playable_side: Option<PlayableSide>,
    attacker_stats: EffectiveGroundStats,
    defender_stats: EffectiveGroundStats,
    target_terrain: TerrainType,
    target_supply_level: u16,
    target_fort_level: u8,
    target_weather: WeatherState,
}

/// Summarized active combat support bonuses and report metadata for a single engagement.
struct EvaluatedCombatSupport {
    attacker_bonus_bps: i64,
    defender_penalty_bps: i64,
    cas_applied: bool,
    shore_bombardment_applied: bool,
    summary: Option<CombatSupportView>,
    supporting_participants: Vec<RawCombatParticipant>,
}

/// Evaluated additive combat modifiers, combat support summary, and fortification participants.
struct ComputedCombatModifiers {
    attacker_modifier_bps: i64,
    defender_modifier_bps: i64,
    support: EvaluatedCombatSupport,
    fortification_participants: Vec<RawCombatParticipant>,
}

/// Pre-validated and pre-rolled ground combat resolution plan produced in Phase 1 before any
/// `WorldState` mutation occurs in Phase 2.
pub(crate) struct PreparedGroundCombat {
    request: GroundCombatRequest,
    attacker_is_embarked: bool,
    attacker_coordinate: HexCoord,
    target_coordinate: HexCoord,
    attacker_owner_nation: NationId,
    defender_owner_nation: NationId,
    attacker_side_id: SideId,
    defender_side_id: SideId,
    attacker_pre_strength: u16,
    defender_pre_strength: u16,
    attacker_pre_entrenchment: u8,
    attacker_pre_veterancy: VeterancyXp,
    defender_pre_veterancy: VeterancyXp,
    defender_pre_has_acted: bool,
    attacker_loss_bps: u16,
    final_defender_loss_bps: u16,
    defender_retreat_hex: Option<HexId>,
    attacker_participants: Vec<RawCombatParticipant>,
    defender_participants: Vec<RawCombatParticipant>,
    attacker_nations: BTreeSet<NationId>,
    defender_nations: BTreeSet<NationId>,
    cas_applied: bool,
    shore_bombardment_applied: bool,
    own_combat_support_summary: Option<CombatSupportView>,
}

/// Result of applying attacker casualties, advance-after-combat, and target hex capture.
struct AttackerCommitOutcome {
    attacker_destroyed: Vec<RawCombatParticipant>,
    captured_destroyed_attachments: Vec<RawCombatParticipant>,
    target_hex_captured: bool,
    target_infra_damage_delta: u16,
    events: Vec<AnnotatedDomainEvent>,
}

/// Draws the `(attacker_roll, defender_roll)` basis-point variance pair for a ground combat
/// engagement reading the pre-increment `world.turn_meta().action_seq`.
pub(crate) fn draw_combat_rolls(
    world: &WorldState,
    phase_id: SimPhaseId,
    attacker_id: &UnitId,
    defender_id: &UnitId,
) -> Result<(u16, u16), GroundError> {
    let rng_key = SimRngKey {
        match_seed: world.turn_meta().match_seed,
        turn: world.turn_meta().turn,
        phase_id,
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::GroundCombat {
            attacker: attacker_id.clone(),
            defender: defender_id.clone(),
        },
        action_seq: world.turn_meta().action_seq,
    };
    let mut draw_idx = 0_u32;
    let attacker_roll = rng_key.draw_bps(&mut draw_idx).map_err(map_sim_error)?;
    let defender_roll = rng_key.draw_bps(&mut draw_idx).map_err(map_sim_error)?;
    Ok((attacker_roll, defender_roll))
}

/// Computes the supply combat modifier curve (`>= 50 => 0`, `1..=49 => -50 * (50 - supply)`,
/// `0 => -5_000`).
const fn supply_combat_modifier_bps(supply_level: u16) -> i64 {
    if supply_level >= 50 {
        0
    } else if supply_level == 0 {
        -5_000
    } else {
        -50 * (50 - supply_level as i64)
    }
}

/// Returns the attacker weather combat penalty in basis points.
const fn attacker_weather_modifier_bps(weather: WeatherState) -> i64 {
    match weather {
        WeatherState::Clear => 0,
        WeatherState::RoughSeasStorm => -1_000,
        WeatherState::MudRain => -2_000,
        WeatherState::SnowBlizzard => -2_500,
    }
}

/// Returns the defender weather combat modifier in basis points.
const fn defender_weather_modifier_bps(weather: WeatherState) -> i64 {
    match weather {
        WeatherState::SnowBlizzard => 1_000,
        WeatherState::Clear | WeatherState::MudRain | WeatherState::RoughSeasStorm => 0,
    }
}

/// Returns the defender terrain combat bonus in basis points.
const fn defender_terrain_modifier_bps(terrain: TerrainType) -> i64 {
    match terrain {
        TerrainType::Plains | TerrainType::Desert => 0,
        TerrainType::Tundra => 1_000,
        TerrainType::Forest => 2_000,
        TerrainType::Hills => 2_500,
        TerrainType::Marsh => 3_000,
        TerrainType::Urban => 4_000,
        TerrainType::Mountain => 5_000,
        TerrainType::Coastal | TerrainType::Ocean => 0,
    }
}

/// Returns the discrete `VeterancyXp::tier()` combat bonus in basis points.
const fn veterancy_combat_modifier_bps(veterancy: VeterancyXp) -> i64 {
    match veterancy.tier() {
        VeterancyTier::Green => 0,
        VeterancyTier::Regular => 500,
        VeterancyTier::Seasoned => 1_000,
        VeterancyTier::Veteran => 1_500,
        VeterancyTier::Elite => 2_000,
    }
}

/// Computes the Direct `FieldHq` combat bonus (`+1_500` bps) for a land-deployed unit within
/// `FIELD_HQ_COMMAND_RANGE_HEXES` of its directly assigned same-power `FieldHq`.
fn direct_field_hq_bonus_bps(
    world: &WorldState,
    unit: &GroundUnitState,
    unit_controller: &MajorPowerId,
    unit_coordinate: HexCoord,
    is_embarked: bool,
) -> i64 {
    if is_embarked {
        return 0;
    }
    let Some(command_node) = world.entities().command_nodes.get(&unit.command_node_id) else {
        return 0;
    };
    if &command_node.major_power_id != unit_controller {
        return 0;
    }
    match command_node.kind {
        CommandNodeKind::FieldHq { hex: hq_coordinate }
            if hex_distance(unit_coordinate, hq_coordinate)
                <= u32::from(FIELD_HQ_COMMAND_RANGE_HEXES) =>
        {
            i64::from(FIELD_HQ_COMBAT_BONUS_BPS)
        }
        _ => 0,
    }
}

/// Evaluates read-only `CombatSupportInput` modifiers and supporting participant entries without
/// modifying or clearing `turn_meta.combat_support` (`INV-5`).
fn evaluate_combat_support(
    world: &WorldState,
    request: &GroundCombatRequest,
    attacker_playable_side: Option<PlayableSide>,
    target_coordinate: HexCoord,
) -> Result<EvaluatedCombatSupport, GroundError> {
    let empty_support = EvaluatedCombatSupport {
        attacker_bonus_bps: 0,
        defender_penalty_bps: 0,
        cas_applied: false,
        shore_bombardment_applied: false,
        summary: None,
        supporting_participants: Vec::new(),
    };
    if !request.allow_combat_support {
        return Ok(empty_support);
    }
    let Some(support) = world.turn_meta().combat_support.as_ref() else {
        return Ok(empty_support);
    };
    if support.target_hex != request.target_hex
        || Some(support.attacker_side) != attacker_playable_side
    {
        return Ok(empty_support);
    }

    let attacker_bonus_bps = i64::from(support.cas_attack_bonus_bps.clamp(-5_000, 10_000))
        + i64::from(
            support
                .shore_bombardment_attack_bonus_bps
                .clamp(-5_000, 10_000),
        );
    let defender_penalty_bps = i64::from(support.cas_defense_penalty_bps.clamp(0, 8_000))
        + i64::from(
            support
                .shore_bombardment_defense_penalty_bps
                .clamp(0, 8_000),
        );
    let cas_applied = support.cas_attack_bonus_bps != 0
        || support.cas_defense_penalty_bps != 0
        || !support.supporting_air_wings.is_empty();
    let shore_bombardment_applied = support.shore_bombardment_attack_bonus_bps != 0
        || support.shore_bombardment_defense_penalty_bps != 0
        || !support.supporting_task_forces.is_empty();

    let mut supporting_participants = Vec::new();
    for air_wing_id in &support.supporting_air_wings {
        if let Some(air_wing) = world.entities().air_wings.get(air_wing_id) {
            let airfield_coordinate = world
                .hex_coord(air_wing.airfield_hex)
                .map_err(map_sim_error)?;
            supporting_participants.push(RawCombatParticipant {
                participant: CombatParticipantRef::AirWing {
                    id: air_wing_id.clone(),
                },
                owner_nation: air_wing.owner_nation.clone(),
                hex: airfield_coordinate,
            });
        }
    }
    for task_force_id in &support.supporting_task_forces {
        if let Some(task_force) = world.entities().task_forces.get(task_force_id) {
            let sea_coordinate = world.hex_coord(task_force.sea_hex).map_err(map_sim_error)?;
            supporting_participants.push(RawCombatParticipant {
                participant: CombatParticipantRef::TaskForce {
                    id: task_force_id.clone(),
                },
                owner_nation: task_force.owner_nation.clone(),
                hex: sea_coordinate,
            });
        }
    }

    let summary = Some(CombatSupportView {
        target_hex: target_coordinate,
        attacker_side: support.attacker_side,
        cas_attack_bonus_bps: support.cas_attack_bonus_bps,
        cas_defense_penalty_bps: support.cas_defense_penalty_bps,
        shore_bombardment_attack_bonus_bps: support.shore_bombardment_attack_bonus_bps,
        shore_bombardment_defense_penalty_bps: support.shore_bombardment_defense_penalty_bps,
        supporting_air_wings: support.supporting_air_wings.clone(),
        supporting_task_forces: support.supporting_task_forces.clone(),
    });

    Ok(EvaluatedCombatSupport {
        attacker_bonus_bps,
        defender_penalty_bps,
        cas_applied,
        shore_bombardment_applied,
        summary,
        supporting_participants,
    })
}

/// Evaluates friendly-access fortification bonus (`min(6_000, 1_000 * total_fort)`) and collects
/// participating fixed attachments (`fort_bonus > 0`) on `target_hex`.
fn evaluate_defender_fortifications(
    world: &WorldState,
    defender_controller: &MajorPowerId,
    target_hex: HexId,
    target_coordinate: HexCoord,
    base_fort_level: u8,
) -> Result<(i64, Vec<RawCombatParticipant>), GroundError> {
    let mut total_fortification_level: u64 = u64::from(base_fort_level);
    let mut fortification_participants = Vec::new();

    for (attachment_id, attachment) in &world.entities().fixed_attachments {
        if attachment.hex != target_hex {
            continue;
        }
        let attachment_nation = NationId::Major {
            id: attachment.owner_power.clone(),
        };
        if world
            .can_share_friendly_access(defender_controller, &attachment_nation)
            .map_err(map_sim_error)?
        {
            total_fortification_level =
                total_fortification_level.saturating_add(u64::from(attachment.fort_bonus));
            if attachment.fort_bonus > 0 {
                fortification_participants.push(RawCombatParticipant {
                    participant: CombatParticipantRef::FixedAttachment {
                        id: attachment_id.clone(),
                    },
                    owner_nation: attachment_nation,
                    hex: target_coordinate,
                });
            }
        }
    }

    let fortification_bonus_bps =
        i64::try_from(total_fortification_level.saturating_mul(1_000).min(6_000)).unwrap_or(6_000);
    Ok((fortification_bonus_bps, fortification_participants))
}

/// Computes exact non-truncating `u128` base casualty exchange `(attacker_loss_bps,
/// defender_loss_bps)` clamped to unit pre-combat strengths (`RSK-122`).
#[allow(clippy::too_many_arguments)]
fn compute_exchange_losses(
    attacker_stats: EffectiveGroundStats,
    defender_stats: EffectiveGroundStats,
    attacker_strength_bps: u16,
    defender_strength_bps: u16,
    attacker_modifier_bps: i64,
    defender_modifier_bps: i64,
    attacker_roll: u16,
    defender_roll: u16,
) -> (u16, u16) {
    let hardness = u128::from(defender_stats.hardness_bps.min(10_000));
    let base_attack_scaled = (u128::from(attacker_stats.soft_attack) * (10_000 - hardness)
        + u128::from(attacker_stats.hard_attack) * hardness)
        .max(10_000);
    let base_defense_scaled = u128::from(defender_stats.defense).max(1) * 10_000;

    let attacker_multiplier =
        u128::try_from((10_000_i64 + attacker_modifier_bps).clamp(1_000, 100_000)).unwrap_or(1_000);
    let defender_multiplier =
        u128::try_from((10_000_i64 + defender_modifier_bps).clamp(1_000, 100_000)).unwrap_or(1_000);

    let attacker_variance = 8_500_u128 + (u128::from(attacker_roll) * 3_000_u128) / 10_000_u128;
    let defender_variance = 8_500_u128 + (u128::from(defender_roll) * 3_000_u128) / 10_000_u128;

    let effective_attack = (base_attack_scaled
        * u128::from(attacker_strength_bps)
        * attacker_multiplier
        * attacker_variance)
        .max(1);
    let effective_defense = (base_defense_scaled
        * u128::from(defender_strength_bps)
        * defender_multiplier
        * defender_variance)
        .max(1);

    let base_exchange = u128::from(BASE_EXCHANGE_LOSS_BPS);
    let min_loss = u128::from(MIN_COMBAT_LOSS_BPS);
    let max_loss = u128::from(MAX_COMBAT_LOSS_BPS);

    let raw_defender_loss = u16::try_from(
        ((base_exchange * effective_attack) / effective_defense).clamp(min_loss, max_loss),
    )
    .unwrap_or(MAX_COMBAT_LOSS_BPS);
    let raw_attacker_loss = u16::try_from(
        ((base_exchange * effective_defense) / effective_attack).clamp(min_loss, max_loss),
    )
    .unwrap_or(MAX_COMBAT_LOSS_BPS);

    (
        raw_attacker_loss.min(attacker_strength_bps),
        raw_defender_loss.min(defender_strength_bps),
    )
}

/// Ordering key for selecting the optimal adjacent retreat hex (`§2.3.5 #3`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct RetreatCandidate {
    /// `true` when the hex is not inside hostile Zone of Control.
    not_in_hostile_zoc: bool,
    /// Dynamic supply level of the candidate hex.
    supply_level: u16,
    /// Reversed hex identifier so lowest `HexId` wins ties when maximizing.
    reverse_hex: Reverse<HexId>,
}

/// Selects the optimal adjacent retreat land hex maximizing `(not_in_hostile_zoc, supply_level)`
/// with lowest `HexId` tie-breaker (`§2.3.5 #3`).
fn select_retreat_hex(
    world: &WorldState,
    target_coordinate: HexCoord,
    defender_controller: &MajorPowerId,
) -> Result<Option<HexId>, GroundError> {
    let scenario = world.static_scenario();
    let mut best_retreat: Option<RetreatCandidate> = None;

    for (_, neighbor_coordinate) in odd_q_neighbors(
        target_coordinate,
        scenario.map_width(),
        scenario.map_height(),
    ) {
        let neighbor_hex = scenario
            .hex_id(neighbor_coordinate)
            .map_err(map_sim_error)?;
        if !scenario
            .static_hex(neighbor_hex)
            .map_err(map_sim_error)?
            .terrain
            .is_land()
        {
            continue;
        }
        if world.ground_unit_at(neighbor_hex).is_some() {
            continue;
        }
        let neighbor_dynamic = world.hex_dynamic(neighbor_hex).map_err(map_sim_error)?;
        if let Some(owner_slot) = neighbor_dynamic.owner {
            let owner_nation = scenario
                .nation_for_slot(owner_slot)
                .map_err(map_sim_error)?;
            if !world
                .can_share_friendly_access(defender_controller, owner_nation)
                .map_err(map_sim_error)?
            {
                continue;
            }
        }
        let not_in_hostile_zoc = !world
            .is_in_enemy_zoc(neighbor_hex, defender_controller)
            .map_err(map_sim_error)?;
        let candidate = RetreatCandidate {
            not_in_hostile_zoc,
            supply_level: neighbor_dynamic.supply_level,
            reverse_hex: Reverse(neighbor_hex),
        };
        if best_retreat.is_none_or(|best| candidate > best) {
            best_retreat = Some(candidate);
        }
    }

    Ok(best_retreat.map(|candidate| candidate.reverse_hex.0))
}

/// Validates attacker location/domain compatibility and returns `true` iff attacker is `Embarked`.
fn validate_attacker_location_and_domain(
    world: &WorldState,
    attacker: &GroundUnitState,
    request: &GroundCombatRequest,
) -> Result<bool, GroundError> {
    match (&attacker.location, request.domain) {
        (
            GroundUnitLocation::LandHex { hex },
            CombatDomain::Ground | CombatDomain::SurpriseAmbush,
        ) => {
            if *hex != request.attacker_hex {
                return Err(GroundError::new(
                    GroundErrorCode::PreconditionFailed,
                    "attacker_hex does not match attacking land unit location",
                ));
            }
            let attacker_static = world
                .static_scenario()
                .static_hex(request.attacker_hex)
                .map_err(|_| {
                    GroundError::new(
                        GroundErrorCode::PreconditionFailed,
                        "attacker_hex lies outside scenario bounds",
                    )
                })?;
            if !attacker_static.terrain.is_land() {
                return Err(GroundError::new(
                    GroundErrorCode::PreconditionFailed,
                    "land attacker must occupy a land hex",
                ));
            }
            Ok(false)
        }
        (GroundUnitLocation::Embarked { task_force_id }, CombatDomain::Amphibious) => {
            let task_force = world
                .entities()
                .task_forces
                .get(task_force_id)
                .ok_or_else(|| {
                    GroundError::new(
                        GroundErrorCode::PreconditionFailed,
                        "carrying task force for embarked attacker does not exist",
                    )
                })?;
            if task_force.sea_hex != request.attacker_hex {
                return Err(GroundError::new(
                    GroundErrorCode::PreconditionFailed,
                    "attacker_hex does not match carrying task force sea_hex",
                ));
            }
            let _ = world
                .static_scenario()
                .static_hex(request.attacker_hex)
                .map_err(|_| {
                    GroundError::new(
                        GroundErrorCode::PreconditionFailed,
                        "embarked attacker sea_hex lies outside scenario bounds",
                    )
                })?;
            Ok(true)
        }
        _ => Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "combat domain is incompatible with attacker unit location",
        )),
    }
}

/// Verified Phase 1 combatant references, location geometry, and target static hex metadata.
struct VerifiedCombatGeometry<'a> {
    attacker: &'a GroundUnitState,
    defender: &'a GroundUnitState,
    attacker_is_embarked: bool,
    attacker_coordinate: HexCoord,
    target_coordinate: HexCoord,
    target_static: &'a sim_core::StaticHex,
}

/// Validates combatant existence, strength, domain/location compatibility, and adjacent land
/// target geometry.
fn validate_combat_geometry<'a>(
    world: &'a WorldState,
    request: &GroundCombatRequest,
) -> Result<VerifiedCombatGeometry<'a>, GroundError> {
    if world.turn_meta().victor.is_some() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "cannot resolve ground combat after campaign victory",
        ));
    }
    if request.attacker_id == request.defender_id {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "attacker and defender unit identifiers must differ",
        ));
    }

    let attacker = world
        .entities()
        .ground_units
        .get(&request.attacker_id)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "attacking ground unit does not exist",
            )
        })?;
    let defender = world
        .entities()
        .ground_units
        .get(&request.defender_id)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "defending ground unit does not exist",
            )
        })?;
    if attacker.strength_bps == 0 || defender.strength_bps == 0 {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "combatants must have positive pre-combat strength",
        ));
    }

    let attacker_is_embarked = validate_attacker_location_and_domain(world, attacker, request)?;
    match defender.location {
        GroundUnitLocation::LandHex { hex } if hex == request.target_hex => {}
        _ => {
            return Err(GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "defending unit must be deployed on target_hex",
            ));
        }
    }

    let scenario = world.static_scenario();
    let target_static = scenario.static_hex(request.target_hex).map_err(|_| {
        GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "target_hex lies outside scenario bounds",
        )
    })?;
    if !target_static.terrain.is_land() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "combat target_hex must be a land hex",
        ));
    }

    let attacker_coordinate = scenario
        .hex_coord(request.attacker_hex)
        .map_err(map_sim_error)?;
    let target_coordinate = scenario
        .hex_coord(request.target_hex)
        .map_err(map_sim_error)?;
    if hex_distance(attacker_coordinate, target_coordinate) != 1 {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "attacker_hex and target_hex must be adjacent",
        ));
    }

    Ok(VerifiedCombatGeometry {
        attacker,
        defender,
        attacker_is_embarked,
        attacker_coordinate,
        target_coordinate,
        target_static,
    })
}

/// Validates all Phase 1 read-only combat preconditions and resolves combatant context.
fn validate_combat_preconditions<'a>(
    world: &'a WorldState,
    request: &GroundCombatRequest,
) -> Result<ValidatedCombatContext<'a>, GroundError> {
    let geometry = validate_combat_geometry(world, request)?;
    let scenario = world.static_scenario();

    let attacker_controller = resolve_active_controller(world, &geometry.attacker.owner_nation)?;
    let defender_controller = resolve_active_controller(world, &geometry.defender.owner_nation)?;
    if !world
        .can_attack_or_raid(&attacker_controller, &geometry.defender.owner_nation)
        .map_err(map_sim_error)?
    {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "attacker lacks belligerent war status against defender",
        ));
    }

    let attacker_side_id = side_id_for_nation(world, &geometry.attacker.owner_nation)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "attacker nation side is missing",
            )
        })?
        .clone();
    let defender_side_id = side_id_for_nation(world, &geometry.defender.owner_nation)
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "defender nation side is missing",
            )
        })?
        .clone();
    let attacker_playable_side = playable_side_for_side_id(scenario, &attacker_side_id);

    let attacker_stats = scenario
        .effective_ground_stats(
            &geometry.attacker.unit_type_id,
            geometry.attacker.refit_tier,
        )
        .map_err(map_sim_error)?;
    let defender_stats = scenario
        .effective_ground_stats(
            &geometry.defender.unit_type_id,
            geometry.defender.refit_tier,
        )
        .map_err(map_sim_error)?;

    let target_dynamic = world
        .hex_dynamic(request.target_hex)
        .map_err(map_sim_error)?;
    let target_weather_zone = scenario
        .weather_zone_for_slot(geometry.target_static.weather_zone)
        .map_err(map_sim_error)?;
    let target_weather = world
        .diplomacy_weather()
        .weather_zones
        .get(target_weather_zone)
        .copied()
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "target hex weather zone state is missing",
            )
        })?;

    Ok(ValidatedCombatContext {
        attacker: geometry.attacker,
        defender: geometry.defender,
        attacker_is_embarked: geometry.attacker_is_embarked,
        attacker_coordinate: geometry.attacker_coordinate,
        target_coordinate: geometry.target_coordinate,
        attacker_controller,
        defender_controller,
        attacker_side_id,
        defender_side_id,
        attacker_playable_side,
        attacker_stats,
        defender_stats,
        target_terrain: geometry.target_static.terrain,
        target_supply_level: target_dynamic.supply_level,
        target_fort_level: target_dynamic.fort_level,
        target_weather,
    })
}

/// Sums additive attacker and defender combat modifiers in basis points and evaluates active
/// combat support and friendly fortifications.
fn compute_combat_modifiers(
    world: &WorldState,
    request: &GroundCombatRequest,
    context: &ValidatedCombatContext<'_>,
) -> Result<ComputedCombatModifiers, GroundError> {
    let scenario = world.static_scenario();
    let support = evaluate_combat_support(
        world,
        request,
        context.attacker_playable_side,
        context.target_coordinate,
    )?;
    let (fortification_bonus_bps, fortification_participants) = evaluate_defender_fortifications(
        world,
        &context.defender_controller,
        request.target_hex,
        context.target_coordinate,
        context.target_fort_level,
    )?;

    let attacker_supply_penalty = if context.attacker_is_embarked {
        0
    } else {
        let attacker_dynamic = world
            .hex_dynamic(request.attacker_hex)
            .map_err(map_sim_error)?;
        supply_combat_modifier_bps(attacker_dynamic.supply_level)
    };
    let crossing_penalty =
        if request.domain == CombatDomain::Ground && !context.attacker_is_embarked {
            let attacker_static = scenario
                .static_hex(request.attacker_hex)
                .map_err(map_sim_error)?;
            match direction_between_coordinates(scenario, request.attacker_hex, request.target_hex)
                .map_err(map_sim_error)?
            {
                Some(direction) if attacker_static.has_strait(direction) => -3_500,
                Some(direction) if attacker_static.has_river(direction) => -2_000,
                _ => 0,
            }
        } else {
            0
        };

    let attacker_modifier_bps = attacker_supply_penalty
        + attacker_weather_modifier_bps(context.target_weather)
        + crossing_penalty
        + direct_field_hq_bonus_bps(
            world,
            context.attacker,
            &context.attacker_controller,
            context.attacker_coordinate,
            context.attacker_is_embarked,
        )
        + veterancy_combat_modifier_bps(context.attacker.veterancy)
        + support.attacker_bonus_bps
        + i64::from(request.extra_attacker_bps);

    let defender_modifier_bps = defender_terrain_modifier_bps(context.target_terrain)
        + supply_combat_modifier_bps(context.target_supply_level)
        + defender_weather_modifier_bps(context.target_weather)
        + 1_000 * i64::from(context.defender.entrenchment)
        + fortification_bonus_bps
        + direct_field_hq_bonus_bps(
            world,
            context.defender,
            &context.defender_controller,
            context.target_coordinate,
            false,
        )
        + veterancy_combat_modifier_bps(context.defender.veterancy)
        - support.defender_penalty_bps
        + i64::from(request.extra_defender_bps);

    Ok(ComputedCombatModifiers {
        attacker_modifier_bps,
        defender_modifier_bps,
        support,
        fortification_participants,
    })
}

/// Resolves whether a surviving outnumbered defender retreats or suffers encirclement attrition.
fn resolve_retreat_or_encirclement(
    world: &WorldState,
    request: &GroundCombatRequest,
    context: &ValidatedCombatContext<'_>,
    attacker_loss_bps: u16,
    base_defender_loss_bps: u16,
) -> Result<(u16, Option<HexId>), GroundError> {
    let attacker_survives = context.attacker.strength_bps > attacker_loss_bps;
    let defender_survives_base = context.defender.strength_bps > base_defender_loss_bps;
    let should_retreat = request.allow_retreat
        && attacker_survives
        && defender_survives_base
        && base_defender_loss_bps > attacker_loss_bps
        && (base_defender_loss_bps >= RETREAT_TRIGGER_LOSS_BPS
            || (context.defender.strength_bps - base_defender_loss_bps) < RETREAT_LOW_STRENGTH_BPS);

    if !should_retreat {
        return Ok((base_defender_loss_bps, None));
    }

    if let Some(retreat_hex) = select_retreat_hex(
        world,
        context.target_coordinate,
        &context.defender_controller,
    )? {
        Ok((base_defender_loss_bps, Some(retreat_hex)))
    } else {
        let encircled_loss = base_defender_loss_bps
            .saturating_add(ENCIRCLED_EXTRA_LOSS_BPS)
            .min(context.defender.strength_bps);
        Ok((encircled_loss, None))
    }
}

/// Phase 1 read-only combat validation, modifier summation, PRNG draw, and retreat/encirclement
/// determination.
pub(crate) fn prepare_ground_combat(
    world: &WorldState,
    request: &GroundCombatRequest,
    pre_drawn_rolls: Option<(u16, u16)>,
) -> Result<PreparedGroundCombat, GroundError> {
    let context = validate_combat_preconditions(world, request)?;
    let modifiers = compute_combat_modifiers(world, request, &context)?;

    let (attacker_roll, defender_roll) = match pre_drawn_rolls {
        Some(rolls) => rolls,
        None => draw_combat_rolls(
            world,
            request.phase_id,
            &request.attacker_id,
            &request.defender_id,
        )?,
    };

    let (attacker_loss_bps, base_defender_loss_bps) = compute_exchange_losses(
        context.attacker_stats,
        context.defender_stats,
        context.attacker.strength_bps,
        context.defender.strength_bps,
        modifiers.attacker_modifier_bps,
        modifiers.defender_modifier_bps,
        attacker_roll,
        defender_roll,
    );
    let (final_defender_loss_bps, defender_retreat_hex) = resolve_retreat_or_encirclement(
        world,
        request,
        &context,
        attacker_loss_bps,
        base_defender_loss_bps,
    )?;

    let mut attacker_participants = vec![RawCombatParticipant {
        participant: CombatParticipantRef::GroundUnit {
            id: request.attacker_id.clone(),
        },
        owner_nation: context.attacker.owner_nation.clone(),
        hex: context.attacker_coordinate,
    }];
    attacker_participants.extend(modifiers.support.supporting_participants);
    let attacker_nations: BTreeSet<NationId> = attacker_participants
        .iter()
        .map(|participant| participant.owner_nation.clone())
        .collect();

    let mut defender_participants = vec![RawCombatParticipant {
        participant: CombatParticipantRef::GroundUnit {
            id: request.defender_id.clone(),
        },
        owner_nation: context.defender.owner_nation.clone(),
        hex: context.target_coordinate,
    }];
    defender_participants.extend(modifiers.fortification_participants);
    let defender_nations: BTreeSet<NationId> = defender_participants
        .iter()
        .map(|participant| participant.owner_nation.clone())
        .collect();

    Ok(PreparedGroundCombat {
        request: request.clone(),
        attacker_is_embarked: context.attacker_is_embarked,
        attacker_coordinate: context.attacker_coordinate,
        target_coordinate: context.target_coordinate,
        attacker_owner_nation: context.attacker.owner_nation.clone(),
        defender_owner_nation: context.defender.owner_nation.clone(),
        attacker_side_id: context.attacker_side_id,
        defender_side_id: context.defender_side_id,
        attacker_pre_strength: context.attacker.strength_bps,
        defender_pre_strength: context.defender.strength_bps,
        attacker_pre_entrenchment: context.attacker.entrenchment,
        attacker_pre_veterancy: context.attacker.veterancy,
        defender_pre_veterancy: context.defender.veterancy,
        defender_pre_has_acted: context.defender.has_acted,
        attacker_loss_bps,
        final_defender_loss_bps,
        defender_retreat_hex,
        attacker_participants,
        defender_participants,
        attacker_nations,
        defender_nations,
        cas_applied: modifiers.support.cas_applied,
        shore_bombardment_applied: modifiers.support.shore_bombardment_applied,
        own_combat_support_summary: modifiers.support.summary,
    })
}

/// Applies defender casualties, XP gain, destruction, or retreat (including unowned retreat
/// capture) in Phase 2.
fn apply_defender_combat_outcome(
    world: &mut WorldState,
    prepared: &PreparedGroundCombat,
) -> Result<(Vec<RawCombatParticipant>, Vec<AnnotatedDomainEvent>), GroundError> {
    let mut defender_destroyed = Vec::new();
    let mut events = Vec::new();

    if prepared.defender_pre_strength <= prepared.final_defender_loss_bps {
        world
            .destroy_ground_unit(&prepared.request.defender_id)
            .map_err(map_sim_error)?;
        defender_destroyed.push(RawCombatParticipant {
            participant: CombatParticipantRef::GroundUnit {
                id: prepared.request.defender_id.clone(),
            },
            owner_nation: prepared.defender_owner_nation.clone(),
            hex: prepared.target_coordinate,
        });
        return Ok((defender_destroyed, events));
    }

    let defender_remaining_strength =
        prepared.defender_pre_strength - prepared.final_defender_loss_bps;
    let defender_veterancy_delta = 250_u32 + (u32::from(prepared.attacker_loss_bps) / 20);
    let updated_defender_xp = prepared
        .defender_pre_veterancy
        .gain(defender_veterancy_delta);
    world
        .set_ground_unit_strength_and_xp(
            &prepared.request.defender_id,
            defender_remaining_strength,
            updated_defender_xp,
            None,
            None,
        )
        .map_err(map_sim_error)?;

    if let Some(retreat_hex) = prepared.defender_retreat_hex {
        let retreat_was_unowned = world
            .hex_dynamic(retreat_hex)
            .map_err(map_sim_error)?
            .owner
            .is_none();
        world
            .move_ground_unit(
                &prepared.request.defender_id,
                retreat_hex,
                0,
                prepared.defender_pre_has_acted,
            )
            .map_err(map_sim_error)?;
        world
            .entrench_ground_unit(
                &prepared.request.defender_id,
                0,
                prepared.defender_pre_has_acted,
            )
            .map_err(map_sim_error)?;
        if retreat_was_unowned {
            let retreat_capture =
                capture_land_hex(world, retreat_hex, &prepared.defender_owner_nation)?;
            events.extend(retreat_capture.events);
        }
    }

    Ok((defender_destroyed, events))
}

/// Applies attacker casualties, XP gain, destruction, advance-after-combat with target capture,
/// or non-advancing readiness pinning in Phase 2.
fn apply_attacker_combat_outcome(
    world: &mut WorldState,
    prepared: &PreparedGroundCombat,
) -> Result<AttackerCommitOutcome, GroundError> {
    if prepared.attacker_pre_strength <= prepared.attacker_loss_bps {
        world
            .destroy_ground_unit(&prepared.request.attacker_id)
            .map_err(map_sim_error)?;
        return Ok(AttackerCommitOutcome {
            attacker_destroyed: vec![RawCombatParticipant {
                participant: CombatParticipantRef::GroundUnit {
                    id: prepared.request.attacker_id.clone(),
                },
                owner_nation: prepared.attacker_owner_nation.clone(),
                hex: prepared.attacker_coordinate,
            }],
            captured_destroyed_attachments: Vec::new(),
            target_hex_captured: false,
            target_infra_damage_delta: 0,
            events: Vec::new(),
        });
    }

    let attacker_remaining_strength = prepared.attacker_pre_strength - prepared.attacker_loss_bps;
    let attacker_veterancy_delta = 250_u32 + (u32::from(prepared.final_defender_loss_bps) / 20);
    let updated_attacker_xp = prepared
        .attacker_pre_veterancy
        .gain(attacker_veterancy_delta);
    world
        .set_ground_unit_strength_and_xp(
            &prepared.request.attacker_id,
            attacker_remaining_strength,
            updated_attacker_xp,
            None,
            None,
        )
        .map_err(map_sim_error)?;

    let target_is_unoccupied = world.ground_unit_at(prepared.request.target_hex).is_none();
    if !prepared.request.allow_advance_and_capture || !target_is_unoccupied {
        // Preserve entrenchment on every surviving non-advancing LandHex or Embarked attacker.
        world
            .set_ground_unit_mp_and_acted(&prepared.request.attacker_id, 0, true)
            .map_err(map_sim_error)?;
        return Ok(AttackerCommitOutcome {
            attacker_destroyed: Vec::new(),
            captured_destroyed_attachments: Vec::new(),
            target_hex_captured: false,
            target_infra_damage_delta: 0,
            events: Vec::new(),
        });
    }

    if prepared.attacker_is_embarked {
        world
            .disembark_ground_unit(&prepared.request.attacker_id, prepared.request.target_hex)
            .map_err(map_sim_error)?;
        if prepared.attacker_pre_entrenchment > 0 {
            world
                .entrench_ground_unit(&prepared.request.attacker_id, 0, true)
                .map_err(map_sim_error)?;
        }
    } else {
        world
            .move_ground_unit(
                &prepared.request.attacker_id,
                prepared.request.target_hex,
                0,
                true,
            )
            .map_err(map_sim_error)?;
        world
            .entrench_ground_unit(&prepared.request.attacker_id, 0, true)
            .map_err(map_sim_error)?;
    }

    let target_capture = capture_land_hex(
        world,
        prepared.request.target_hex,
        &prepared.attacker_owner_nation,
    )?;
    let captured_destroyed_attachments = target_capture
        .removed_attachments
        .into_iter()
        .map(|removed_attachment| RawCombatParticipant {
            participant: CombatParticipantRef::FixedAttachment {
                id: removed_attachment.id,
            },
            owner_nation: NationId::Major {
                id: removed_attachment.owner_power,
            },
            hex: prepared.target_coordinate,
        })
        .collect();

    Ok(AttackerCommitOutcome {
        attacker_destroyed: Vec::new(),
        captured_destroyed_attachments,
        target_hex_captured: target_capture.captured,
        target_infra_damage_delta: target_capture.infra_damage_delta,
        events: target_capture.events,
    })
}

/// Phase 2 infallible forward-only commit of a [`PreparedGroundCombat`] onto `world`.
pub(crate) fn commit_ground_combat(
    world: &mut WorldState,
    prepared: PreparedGroundCombat,
) -> Result<GroundActionOutcome, GroundError> {
    let (mut defender_destroyed, mut events) = apply_defender_combat_outcome(world, &prepared)?;
    let attacker_commit = apply_attacker_combat_outcome(world, &prepared)?;
    events.extend(attacker_commit.events);

    let mut defender_nations = prepared.defender_nations;
    for destroyed_attachment in attacker_commit.captured_destroyed_attachments {
        defender_nations.insert(destroyed_attachment.owner_nation.clone());
        defender_destroyed.push(destroyed_attachment);
    }

    let report = RawCombatReport {
        turn: world.turn_meta().turn,
        domain: prepared.request.domain,
        hex: prepared.target_coordinate,
        attacker_side: prepared.attacker_side_id,
        defender_side: prepared.defender_side_id,
        attacker_nations: prepared.attacker_nations,
        defender_nations,
        attacker_participants: prepared.attacker_participants,
        defender_participants: prepared.defender_participants,
        attacker_losses_bps: u32::from(prepared.attacker_loss_bps),
        defender_losses_bps: u32::from(prepared.final_defender_loss_bps),
        attacker_destroyed: attacker_commit.attacker_destroyed,
        defender_destroyed,
        hex_captured: attacker_commit.target_hex_captured,
        cas_applied: prepared.cas_applied,
        shore_bombardment_applied: prepared.shore_bombardment_applied,
        own_combat_support_summary: prepared.own_combat_support_summary,
        infra_damage_delta: attacker_commit.target_infra_damage_delta,
    };

    Ok(GroundActionOutcome {
        events,
        combat_reports: vec![report],
    })
}

/// Resolves ground combat using pre-drawn PRNG rolls (used by `MoveUnit` Phase 2 Step 5 after
/// move and capture reconciliation).
pub(crate) fn resolve_ground_combat_with_rolls(
    world: &mut WorldState,
    request: &GroundCombatRequest,
    pre_drawn_rolls: (u16, u16),
) -> Result<GroundActionOutcome, GroundError> {
    let prepared = prepare_ground_combat(world, request, Some(pre_drawn_rolls))?;
    commit_ground_combat(world, prepared)
}

/// Shared seeded ground combat kernel resolving deliberate `AttackHex`, `SurpriseEncounter`
/// ambushes, and Cut 10 `AmphibiousAssault` with two-phase read-then-commit atomicity.
///
/// # Inputs & Preconditions
///
/// - `world`: Validated read-only during Phase 1 (reading pre-increment
///   `world.turn_meta().action_seq` without advancing it and reading `turn_meta.combat_support`
///   without clearing it). Mutated only in Phase 2 to apply defender casualties, XP gain,
///   destruction, or retreat (including unowned retreat hex capture), followed by attacker
///   casualties, XP gain, destruction, readiness pinning (`movement_points_remaining = 0`,
///   `has_acted = true`), and optional advance or disembarkation with `target_hex` capture. Fuel
///   deduction is left to the caller.
/// - `request`: [`GroundCombatRequest`] specifying distinct positive-strength combatants with
///   active non-capitulated controlling major powers, pair-wise belligerent war status, adjacent
///   `attacker_hex` and land `target_hex`, a land-deployed defender on `target_hex`, and an
///   attacker location compatible with `request.domain` (`LandHex` for [`CombatDomain::Ground`]
///   and [`CombatDomain::SurpriseAmbush`], or `Embarked` on a task force at `attacker_hex` for
///   [`CombatDomain::Amphibious`]). Honors `phase_id`, `allow_combat_support`, `allow_retreat`,
///   `allow_advance_and_capture`, `extra_attacker_bps`, and `extra_defender_bps`.
///
/// # Returns
///
/// Returns a [`GroundActionOutcome`] containing any `DomainEvent::HexCaptured` events emitted by
/// an unowned defender retreat or advancing attacker capture, plus a single unfiltered
/// [`RawCombatReport`] summarizing participants, losses, destroyed units and fixed attachments,
/// capture status, combat support flags, and `infra_damage_delta`.
///
/// # Errors
///
/// Returns [`GroundErrorCode::PreconditionFailed`], [`GroundErrorCode::IntegerOverflow`], or
/// [`GroundErrorCode::SimCoreError`] with zero `WorldState` mutation when campaign victory is
/// declared or any combatant, geometry, diplomatic, weather, or PRNG precondition fails.
pub fn resolve_ground_combat(
    world: &mut WorldState,
    request: &GroundCombatRequest,
) -> Result<GroundActionOutcome, GroundError> {
    let prepared = prepare_ground_combat(world, request, None)?;
    commit_ground_combat(world, prepared)
}

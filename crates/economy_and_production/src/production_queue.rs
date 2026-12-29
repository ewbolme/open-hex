//! Unified FIFO production queue advancement, single-pass Tier 3 hex fallback indexing,
//! atomic near-`u64::MAX` allocation probing, and `CINV-6` entity deployment
//! (`advance_power_production_queue`, `G-6`, `INV-1`, `INV-3`, `INV-6`).

use std::collections::BTreeSet;

use sim_core::{
    AirWingId, AirWingState, BPS_SCALE, GroundUnitLocation, GroundUnitState, HexCoord, HexId,
    MajorPowerId, NationId, PortShipState, ProductionQueueItem, ShipId, UnitId, VeterancyXp,
    WorldState, hex_distance,
};

use crate::MAX_PRODUCTION_IC_PER_ITEM_PER_TURN;
use crate::diplomacy::{
    clone_power_stockpile, ensure_active_major_power, ensure_match_active, hex_owner_nation,
    is_actively_controlled_by_power, nation_capital_hex,
};
use crate::error::{EconomyError, EconomyErrorCode, map_sim_error};
use crate::queue_sanitization::{is_operational_command_node, sanitize_power_production_queue};
use crate::templates::{UnitDomain, resolve_unit_template};
use crate::types::{DeployedEntityRef, ProductionQueueTickReport};

/// Pre-indexed land hex eligible as a Tier 3 fallback deployment candidate for `power`.
struct Tier3FallbackHex {
    hex_id: HexId,
    coord: HexCoord,
    owner_nation: NationId,
    controlled_by_power: bool,
    has_port: bool,
    has_airfield: bool,
}

/// Precomputed entity payload staged in Step 3 so Step 4 commits without fallible lookups.
enum PlannedDeployment {
    GroundUnit(GroundUnitState),
    PortShip(PortShipState),
    AirWing(AirWingState),
}

/// Pre-validated retained queue items, staged entity deployments, and deferral count ready to commit.
struct PlannedQueueDeployments {
    retained_queue: Vec<ProductionQueueItem>,
    planned_deployments: Vec<PlannedDeployment>,
    deferred_count: usize,
}

/// Dry-run dynamic entity ID probe state mirroring `sim_core`'s `probe_next_entity_id` cursor.
struct AllocationProbe {
    next_entity_seq: u64,
    planned_unit_ids: BTreeSet<UnitId>,
    planned_ship_ids: BTreeSet<ShipId>,
    planned_air_wing_ids: BTreeSet<AirWingId>,
}

impl AllocationProbe {
    /// Initializes an allocation probe starting at `world.turn_meta().next_entity_seq`.
    fn new(world: &WorldState) -> Self {
        Self {
            next_entity_seq: world.turn_meta().next_entity_seq,
            planned_unit_ids: BTreeSet::new(),
            planned_ship_ids: BTreeSet::new(),
            planned_air_wing_ids: BTreeSet::new(),
        }
    }

    /// Probes the next collision-free `dyn_u_<seq>` without mutating `world`.
    fn probe_unit_id(&mut self, world: &WorldState) -> Result<(), EconomyError> {
        let allocated = probe_next_entity_id(
            &mut self.next_entity_seq,
            "dyn_u_",
            |candidate_slug| {
                UnitId::new(candidate_slug).map_err(|_| {
                    EconomyError::new(
                        EconomyErrorCode::PreconditionFailed,
                        "generated dynamic UnitId violated slug constraints",
                    )
                })
            },
            |candidate| {
                world.entities().ground_units.contains_key(candidate)
                    || self.planned_unit_ids.contains(candidate)
            },
        )?;
        self.planned_unit_ids.insert(allocated);
        Ok(())
    }

    /// Probes the next collision-free `dyn_s_<seq>` checking `port_ships`, `task_forces[*].ships`,
    /// and earlier planned batch ship IDs without mutating `world`.
    fn probe_ship_id(&mut self, world: &WorldState) -> Result<(), EconomyError> {
        let allocated = probe_next_entity_id(
            &mut self.next_entity_seq,
            "dyn_s_",
            |candidate_slug| {
                ShipId::new(candidate_slug).map_err(|_| {
                    EconomyError::new(
                        EconomyErrorCode::PreconditionFailed,
                        "generated dynamic ShipId violated slug constraints",
                    )
                })
            },
            |candidate| {
                world.entities().port_ships.contains_key(candidate)
                    || world
                        .entities()
                        .task_forces
                        .values()
                        .any(|task_force| task_force.ships.contains_key(candidate))
                    || self.planned_ship_ids.contains(candidate)
            },
        )?;
        self.planned_ship_ids.insert(allocated);
        Ok(())
    }

    /// Probes the next collision-free `dyn_aw_<seq>` without mutating `world`.
    fn probe_air_wing_id(&mut self, world: &WorldState) -> Result<(), EconomyError> {
        let allocated = probe_next_entity_id(
            &mut self.next_entity_seq,
            "dyn_aw_",
            |candidate_slug| {
                AirWingId::new(candidate_slug).map_err(|_| {
                    EconomyError::new(
                        EconomyErrorCode::PreconditionFailed,
                        "generated dynamic AirWingId violated slug constraints",
                    )
                })
            },
            |candidate| {
                world.entities().air_wings.contains_key(candidate)
                    || self.planned_air_wing_ids.contains(candidate)
            },
        )?;
        self.planned_air_wing_ids.insert(allocated);
        Ok(())
    }
}

/// Advances `cursor` in lockstep with `sim_core`'s `probe_next_entity_id`, evaluating
/// `checked_add(1)` before occupancy checks so `u64::MAX` always fails with `IntegerOverflow`.
fn probe_next_entity_id<T>(
    cursor: &mut u64,
    prefix: &str,
    parse: impl Fn(String) -> Result<T, EconomyError>,
    is_occupied: impl Fn(&T) -> bool,
) -> Result<T, EconomyError> {
    loop {
        let current = *cursor;
        let candidate_slug = format!("{prefix}{current}");
        let candidate_id = parse(candidate_slug)?;
        let next_entity_seq = current.checked_add(1).ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "next_entity_seq exhausted u64::MAX while allocating dynamic entity ID",
            )
        })?;
        *cursor = next_entity_seq;
        if !is_occupied(&candidate_id) {
            return Ok(candidate_id);
        }
    }
}

/// Collects all friendly-accessible land hexes for `power` in a single linear pass over the map
/// (`REV-065`).
fn collect_tier3_fallback_index(
    world: &WorldState,
    power: &MajorPowerId,
) -> Result<Vec<Tier3FallbackHex>, EconomyError> {
    let scenario = world.static_scenario();
    let mut candidates = Vec::new();

    for (hex_index, (static_hex, dynamic_hex)) in scenario
        .static_hexes()
        .iter()
        .zip(world.hexes().iter())
        .enumerate()
    {
        if !static_hex.terrain.is_land() {
            continue;
        }
        let Some(owner_slot) = dynamic_hex.owner else {
            continue;
        };
        let owner_nation = world.nation_for_slot(owner_slot).map_err(map_sim_error)?;
        if !world
            .can_share_friendly_access(power, owner_nation)
            .map_err(map_sim_error)?
        {
            continue;
        }
        let hex_id_u32 = u32::try_from(hex_index).map_err(|_| {
            EconomyError::new(
                EconomyErrorCode::IntegerOverflow,
                "map hex index exceeded u32 bounds",
            )
        })?;
        let hex_id = HexId(hex_id_u32);
        let coord = scenario.hex_coord(hex_id).map_err(map_sim_error)?;
        candidates.push(Tier3FallbackHex {
            hex_id,
            coord,
            owner_nation: owner_nation.clone(),
            controlled_by_power: is_actively_controlled_by_power(world, owner_nation, power),
            has_port: static_hex.port_level > 0,
            has_airfield: static_hex.airfield_level > 0,
        });
    }

    Ok(candidates)
}

/// Evaluates whether `hex_id` is legal for deploying a unit of `domain` under `power`.
fn is_hex_eligible_for_deployment(
    world: &WorldState,
    power: &MajorPowerId,
    hex_id: HexId,
    domain: UnitDomain,
    claimed_ground_hexes: &BTreeSet<HexId>,
) -> Result<bool, EconomyError> {
    let static_hex = world
        .static_scenario()
        .static_hex(hex_id)
        .map_err(map_sim_error)?;
    if !static_hex.terrain.is_land() {
        return Ok(false);
    }
    let facility_and_occupancy_valid = match domain {
        UnitDomain::Ground => {
            world.ground_unit_at(hex_id).is_none() && !claimed_ground_hexes.contains(&hex_id)
        }
        UnitDomain::Naval => static_hex.port_level > 0,
        UnitDomain::Air => static_hex.airfield_level > 0,
    };
    if !facility_and_occupancy_valid {
        return Ok(false);
    }
    let Some(owner_nation) = hex_owner_nation(world, hex_id)? else {
        return Ok(false);
    };
    world
        .can_share_friendly_access(power, owner_nation)
        .map_err(map_sim_error)
}

/// Selects the lexicographically minimum Tier 3 fallback hex by `(owner_tier, distance, hex_id)`.
fn select_best_tier3_hex(
    world: &WorldState,
    owner_nation: &NationId,
    target_coord: HexCoord,
    domain: UnitDomain,
    tier3_candidates: &[Tier3FallbackHex],
    claimed_ground_hexes: &BTreeSet<HexId>,
) -> Option<HexId> {
    let mut best_candidate: Option<((u8, u32, HexId), HexId)> = None;

    for candidate in tier3_candidates {
        let domain_eligible = match domain {
            UnitDomain::Ground => {
                world.ground_unit_at(candidate.hex_id).is_none()
                    && !claimed_ground_hexes.contains(&candidate.hex_id)
            }
            UnitDomain::Naval => candidate.has_port,
            UnitDomain::Air => candidate.has_airfield,
        };
        if !domain_eligible {
            continue;
        }
        let owner_tier: u8 = if &candidate.owner_nation == owner_nation {
            0
        } else if candidate.controlled_by_power {
            1
        } else {
            2
        };
        let sort_key = (
            owner_tier,
            hex_distance(target_coord, candidate.coord),
            candidate.hex_id,
        );
        if best_candidate
            .as_ref()
            .is_none_or(|(best_key, _)| sort_key < *best_key)
        {
            best_candidate = Some((sort_key, candidate.hex_id));
        }
    }

    best_candidate.map(|(_, hex_id)| hex_id)
}

/// Resolves Tiers 1 -> 2 -> 3 deployment hex for a completed queue item, returning `None` (Tier 4
/// deferral) when zero legal hexes exist.
fn resolve_deployment_hex(
    world: &WorldState,
    power: &MajorPowerId,
    item: &ProductionQueueItem,
    domain: UnitDomain,
    tier3_candidates: &[Tier3FallbackHex],
    claimed_ground_hexes: &BTreeSet<HexId>,
) -> Result<Option<HexId>, EconomyError> {
    // Tier 1: requested target_hex.
    if is_hex_eligible_for_deployment(world, power, item.target_hex, domain, claimed_ground_hexes)?
    {
        return Ok(Some(item.target_hex));
    }

    // Tier 2: owner_nation.capital_hex.
    let capital_hex = nation_capital_hex(world, &item.owner_nation)?;
    if capital_hex != item.target_hex
        && is_hex_eligible_for_deployment(world, power, capital_hex, domain, claimed_ground_hexes)?
    {
        return Ok(Some(capital_hex));
    }

    // Tier 3: lexicographic minimum (owner_tier, hex_distance(target, candidate), candidate_hex_id).
    let target_coord = world
        .static_scenario()
        .hex_coord(item.target_hex)
        .map_err(map_sim_error)?;
    Ok(select_best_tier3_hex(
        world,
        &item.owner_nation,
        target_coord,
        domain,
        tier3_candidates,
        claimed_ground_hexes,
    ))
}

/// Pre-validates a retained [`ProductionQueueItem`] against `sim_core::set_production_queue` rules
/// before committing any mutation.
fn prevalidate_retained_queue_item(
    world: &WorldState,
    power: &MajorPowerId,
    item: &ProductionQueueItem,
) -> Result<(), EconomyError> {
    if !is_actively_controlled_by_power(world, &item.owner_nation, power) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "retained queue item owner is not active and controlled by enclosing power",
        ));
    }
    if !is_operational_command_node(
        &world.entities().command_nodes,
        &item.command_node_id,
        power,
    ) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "retained queue item command_node_id is not operational for enclosing power",
        ));
    }
    let scenario = world.static_scenario();
    let template = resolve_unit_template(scenario, &item.unit_type_id).ok_or_else(|| {
        EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "retained queue item references unknown unit_type_id",
        )
    })?;
    let target_static = scenario
        .static_hex(item.target_hex)
        .map_err(map_sim_error)?;
    let facility_valid = target_static.terrain.is_land()
        && match template.domain {
            UnitDomain::Ground => true,
            UnitDomain::Naval => target_static.port_level > 0,
            UnitDomain::Air => target_static.airfield_level > 0,
        };
    if !facility_valid {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "retained queue item target_hex lacks required domain facility",
        ));
    }
    if item.remaining_ic < 0 || item.total_ic < 0 || item.remaining_ic > item.total_ic {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "retained queue item violates 0 <= remaining_ic <= total_ic",
        ));
    }
    Ok(())
}

/// Probes a dynamic ground unit ID and builds a full-strength [`GroundUnitState`] at `deploy_hex`.
fn stage_ground_deployment(
    world: &WorldState,
    item: &ProductionQueueItem,
    deploy_hex: HexId,
    deployed_tier: u8,
    probe: &mut AllocationProbe,
) -> Result<PlannedDeployment, EconomyError> {
    probe.probe_unit_id(world)?;
    let movement_points = world
        .static_scenario()
        .effective_ground_stats(&item.unit_type_id, deployed_tier)
        .map_err(map_sim_error)?
        .movement_points;
    Ok(PlannedDeployment::GroundUnit(GroundUnitState {
        unit_type_id: item.unit_type_id.clone(),
        owner_nation: item.owner_nation.clone(),
        command_node_id: item.command_node_id.clone(),
        location: GroundUnitLocation::LandHex { hex: deploy_hex },
        strength_bps: BPS_SCALE,
        veterancy: VeterancyXp::ZERO,
        entrenchment: 0,
        movement_points_remaining: movement_points,
        has_acted: false,
        refit_tier: deployed_tier,
    }))
}

/// Probes a dynamic ship ID and builds a full-HP [`PortShipState`] stationed at `deploy_hex`.
fn stage_naval_deployment(
    world: &WorldState,
    item: &ProductionQueueItem,
    deploy_hex: HexId,
    deployed_tier: u8,
    probe: &mut AllocationProbe,
) -> Result<PlannedDeployment, EconomyError> {
    probe.probe_ship_id(world)?;
    // Validate naval template and deployed tier pre-commit; PortShipState does not store derived stats.
    let _ = world
        .static_scenario()
        .effective_naval_stats(&item.unit_type_id, deployed_tier)
        .map_err(map_sim_error)?;
    Ok(PlannedDeployment::PortShip(PortShipState {
        unit_type_id: item.unit_type_id.clone(),
        owner_nation: item.owner_nation.clone(),
        command_node_id: item.command_node_id.clone(),
        port_hex: deploy_hex,
        hp_bps: BPS_SCALE,
        veterancy: VeterancyXp::ZERO,
        refit_tier: deployed_tier,
    }))
}

/// Probes a dynamic air wing ID and builds a full-strength [`AirWingState`] stationed at `deploy_hex`.
fn stage_air_deployment(
    world: &WorldState,
    item: &ProductionQueueItem,
    deploy_hex: HexId,
    deployed_tier: u8,
    probe: &mut AllocationProbe,
) -> Result<PlannedDeployment, EconomyError> {
    probe.probe_air_wing_id(world)?;
    // Validate air template and deployed tier pre-commit; AirWingState does not store derived stats.
    let _ = world
        .static_scenario()
        .effective_air_stats(&item.unit_type_id, deployed_tier)
        .map_err(map_sim_error)?;
    Ok(PlannedDeployment::AirWing(AirWingState {
        unit_type_id: item.unit_type_id.clone(),
        owner_nation: item.owner_nation.clone(),
        command_node_id: item.command_node_id.clone(),
        airfield_hex: deploy_hex,
        strength_bps: BPS_SCALE,
        veterancy: VeterancyXp::ZERO,
        refit_tier: deployed_tier,
        directive: None,
        has_acted: false,
    }))
}

/// Verifies owner control, resolves deployed hardware tier, and stages one [`PlannedDeployment`].
fn stage_completed_deployment(
    world: &WorldState,
    power: &MajorPowerId,
    item: &ProductionQueueItem,
    deploy_hex: HexId,
    domain: UnitDomain,
    tech_track: Option<&sim_core::TechTrackId>,
    probe: &mut AllocationProbe,
) -> Result<PlannedDeployment, EconomyError> {
    if !is_actively_controlled_by_power(world, &item.owner_nation, power) {
        return Err(EconomyError::new(
            EconomyErrorCode::PreconditionFailed,
            "completed production item owner is not active and controlled by enclosing power",
        ));
    }
    let deployed_tier = match tech_track {
        Some(track_id) => world
            .unlocked_tech_tier(power, track_id)
            .map_err(map_sim_error)?,
        None => 0,
    };

    match domain {
        UnitDomain::Ground => {
            stage_ground_deployment(world, item, deploy_hex, deployed_tier, probe)
        }
        UnitDomain::Naval => stage_naval_deployment(world, item, deploy_hex, deployed_tier, probe),
        UnitDomain::Air => stage_air_deployment(world, item, deploy_hex, deployed_tier, probe),
    }
}

/// Applies FIFO IC funding capped at [`MAX_PRODUCTION_IC_PER_ITEM_PER_TURN`] per item and
/// returns total Military IC spent.
fn apply_fifo_ic_funding(
    funded_items: &mut [ProductionQueueItem],
    available_ic: &mut i64,
) -> Result<i64, EconomyError> {
    let mut ic_spent: i64 = 0;
    for item in funded_items {
        if *available_ic <= 0 {
            break;
        }
        if item.remaining_ic > 0 {
            let applied_ic = item
                .remaining_ic
                .min(*available_ic)
                .min(MAX_PRODUCTION_IC_PER_ITEM_PER_TURN);
            item.remaining_ic -= applied_ic;
            *available_ic -= applied_ic;
            ic_spent = ic_spent.checked_add(applied_ic).ok_or_else(|| {
                EconomyError::new(
                    EconomyErrorCode::IntegerOverflow,
                    "total production queue IC spent overflowed i64",
                )
            })?;
        }
    }
    Ok(ic_spent)
}

/// Resolves a completed queue item's deployment hex and stages its payload, returning `None`
/// when zero legal hexes exist (Tier 4 deferral).
fn plan_completed_queue_item(
    world: &WorldState,
    power: &MajorPowerId,
    item: &ProductionQueueItem,
    tier3_candidates: &[Tier3FallbackHex],
    claimed_ground_hexes: &mut BTreeSet<HexId>,
    allocation_probe: &mut AllocationProbe,
) -> Result<Option<PlannedDeployment>, EconomyError> {
    let template =
        resolve_unit_template(world.static_scenario(), &item.unit_type_id).ok_or_else(|| {
            EconomyError::new(
                EconomyErrorCode::PreconditionFailed,
                "completed production item references unknown unit_type_id",
            )
        })?;
    let Some(deploy_hex) = resolve_deployment_hex(
        world,
        power,
        item,
        template.domain,
        tier3_candidates,
        claimed_ground_hexes,
    )?
    else {
        return Ok(None);
    };

    if matches!(template.domain, UnitDomain::Ground) {
        claimed_ground_hexes.insert(deploy_hex);
    }
    let planned = stage_completed_deployment(
        world,
        power,
        item,
        deploy_hex,
        template.domain,
        template.tech_track,
        allocation_probe,
    )?;
    Ok(Some(planned))
}

/// Runs Step 3 pre-commit deployment planning: Tier 3 fallback indexing, 4-tier hex resolution,
/// retained-item validation, and dry-run dynamic ID probing without mutating `world`.
fn plan_queue_deployments(
    world: &WorldState,
    power: &MajorPowerId,
    funded_items: Vec<ProductionQueueItem>,
) -> Result<PlannedQueueDeployments, EconomyError> {
    let has_completed_items = funded_items.iter().any(|item| item.remaining_ic == 0);
    let tier3_candidates = if has_completed_items {
        collect_tier3_fallback_index(world, power)?
    } else {
        Vec::new()
    };

    let mut retained_queue = Vec::with_capacity(funded_items.len());
    let mut planned_deployments = Vec::new();
    let mut claimed_ground_hexes: BTreeSet<HexId> = BTreeSet::new();
    let mut allocation_probe = AllocationProbe::new(world);
    let mut deferred_count: usize = 0;

    for item in funded_items {
        if item.remaining_ic > 0 {
            prevalidate_retained_queue_item(world, power, &item)?;
            retained_queue.push(item);
            continue;
        }

        if let Some(planned) = plan_completed_queue_item(
            world,
            power,
            &item,
            &tier3_candidates,
            &mut claimed_ground_hexes,
            &mut allocation_probe,
        )? {
            planned_deployments.push(planned);
        } else {
            prevalidate_retained_queue_item(world, power, &item)?;
            retained_queue.push(item);
            deferred_count += 1;
        }
    }

    Ok(PlannedQueueDeployments {
        retained_queue,
        planned_deployments,
        deferred_count,
    })
}

/// Allocates pre-verified dynamic IDs and spawns all planned deployments in FIFO order.
fn commit_planned_deployments(
    world: &mut WorldState,
    planned_deployments: Vec<PlannedDeployment>,
) -> Result<Vec<DeployedEntityRef>, EconomyError> {
    let mut deployed = Vec::with_capacity(planned_deployments.len());
    for deployment in planned_deployments {
        match deployment {
            PlannedDeployment::GroundUnit(ground_state) => {
                let unit_id = world.allocate_unit_id().map_err(map_sim_error)?;
                world
                    .spawn_ground_unit(unit_id.clone(), ground_state)
                    .map_err(map_sim_error)?;
                deployed.push(DeployedEntityRef::GroundUnit(unit_id));
            }
            PlannedDeployment::PortShip(port_ship_state) => {
                let ship_id = world.allocate_ship_id().map_err(map_sim_error)?;
                world
                    .add_port_ship(ship_id.clone(), port_ship_state)
                    .map_err(map_sim_error)?;
                deployed.push(DeployedEntityRef::PortShip(ship_id));
            }
            PlannedDeployment::AirWing(air_wing_state) => {
                let air_wing_id = world.allocate_air_wing_id().map_err(map_sim_error)?;
                world
                    .add_air_wing(air_wing_id.clone(), air_wing_state)
                    .map_err(map_sim_error)?;
                deployed.push(DeployedEntityRef::AirWing(air_wing_id));
            }
        }
    }
    Ok(deployed)
}

/// Advances `power`'s unified FIFO production queue, applies bounded per-item IC funding, and
/// deploys completed entities via `CINV-6` mutators with 4-tier hex fallback.
///
/// Prunes capitulated minor-nation orders prior to funding, caps per-item IC spend at
/// [`MAX_PRODUCTION_IC_PER_ITEM_PER_TURN`], probes all dynamic entity IDs and entity invariants
/// before committing any mutation, writes `set_production_queue` strictly before
/// `set_power_economy`, and deploys completed entities in FIFO order.
///
/// # Errors
///
/// Returns [`EconomyErrorCode::MatchEnded`] when a victor is declared,
/// [`EconomyErrorCode::InactivePower`] when `power` has capitulated,
/// [`EconomyErrorCode::PreconditionFailed`] when `power` is unknown or lacks operational command
/// nodes for surviving orders, [`EconomyErrorCode::IntegerOverflow`] on `next_entity_seq`
/// `u64::MAX` exhaustion, or [`EconomyErrorCode::SimCoreError`] with strictly zero `WorldState`
/// mutation.
pub fn advance_power_production_queue(
    world: &mut WorldState,
    power: &MajorPowerId,
) -> Result<ProductionQueueTickReport, EconomyError> {
    ensure_match_active(world)?;
    let _ = ensure_active_major_power(world, power)?;

    let mut staged_stockpile = clone_power_stockpile(world, power)?;
    // Step 1 + Step 3 defensive sanitization.
    let sanitized = sanitize_power_production_queue(world, power)?;
    let mut funded_items = sanitized.items;

    // Step 2: FIFO IC funding bounded per item per turn.
    let ic_spent = apply_fifo_ic_funding(&mut funded_items, &mut staged_stockpile.available_ic)?;

    // Step 3: 4-tier fallback deployment planning, dry-run ID probing, and pre-commit validation.
    let planned = plan_queue_deployments(world, power, funded_items)?;

    // Step 4: Commit set_production_queue strictly before set_power_economy, then spawn entities.
    world
        .set_production_queue(power, planned.retained_queue)
        .map_err(map_sim_error)?;
    world
        .set_power_economy(power, staged_stockpile)
        .map_err(map_sim_error)?;
    let deployed = commit_planned_deployments(world, planned.planned_deployments)?;

    Ok(ProductionQueueTickReport {
        power_id: power.clone(),
        ic_spent,
        deployed,
        deferred_count: planned.deferred_count,
        pruned_capitulated_count: sanitized.pruned_capitulated_count,
    })
}

//! Public quote structures and host-only non-hashed telemetry report types for
//! `economy_and_production` (`G-1`, `CINV-2`).

use sim_core::{AirWingId, ConvoyRouteId, MajorPowerId, MaterialMap, ShipId, TechTrackId, UnitId};

/// Input parameters for projecting infrastructure damage points repaired from an IC spend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InfraRepairQuoteInput {
    /// Industrial Capacity spent on infrastructure repair.
    pub ic_spend: i64,
    /// Scenario-configured IC cost per [`crate::INFRA_REPAIR_STEP_POINTS`] repair increment.
    pub cost_per_step: i64,
}

/// Unit template base costs used to quote proportional reinforcement or port repair costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReinforceBaseCosts<'a> {
    /// Full-unit Military IC production cost.
    pub ic_cost: i64,
    /// Full-unit manpower cost.
    pub manpower_cost: i64,
    /// Full-unit material cost map used for reinforcement/repair scaling (`refit_material_costs`).
    pub material_costs: &'a MaterialMap,
}

/// Quoted strength restoration and proportional ceiling resource costs for one reinforcement step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReinforceCostQuote {
    /// Basis points of strength/HP restored (`1..=REINFORCE_STEP_BPS`).
    pub added_bps: u16,
    /// Proportional ceiling Military IC cost.
    pub ic_cost: i64,
    /// Proportional ceiling manpower cost.
    pub manpower_cost: i64,
    /// Zero-stripped proportional ceiling material costs.
    pub material_costs: MaterialMap,
}

/// Host-only summary of resource expenditures and state changes from `execute_economy_action`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EconomyActionOutcome {
    /// Military IC deducted by this action.
    pub ic_spent: i64,
    /// Manpower reserve deducted by this action.
    pub manpower_spent: i64,
    /// Zero-stripped raw materials deducted by this action.
    pub materials_spent: MaterialMap,
    /// Actual infrastructure damage points removed by `RepairInfra`.
    pub infra_repaired: u16,
    /// Strength or hull hit points restored by reinforcement or port repair actions.
    pub restored_bps: u16,
    /// Updated hardware refit tier written by `RefitEntity`, if applicable.
    pub new_refit_tier: Option<u8>,
}

/// Host-only per-route sea convoy transfer telemetry emitted by `resolve_convoy_routes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyRouteOutcome {
    /// Convoy route identifier.
    pub route_id: ConvoyRouteId,
    /// Sending major power identifier.
    pub sender: MajorPowerId,
    /// Receiving major power identifier.
    pub receiver: MajorPowerId,
    /// Whether the convoy route satisfied diplomatic, capitulation, and port-access checks.
    pub active: bool,
    /// Effective port-and-weather throughput capacity in basis points (`0..=10_000`).
    pub capacity_bps: u16,
    /// Applied convoy interdiction loss rate in basis points (`0..=10_000`).
    pub interdiction_bps: u16,
    /// Actual materials dispatched from the sender's pre-convoy stockpile.
    pub shipped_materials: MaterialMap,
    /// Pre-clamp materials surviving interdiction for delivery to the receiver.
    pub delivered_materials: MaterialMap,
    /// Materials lost to convoy interdiction (`delivered + lost == shipped`).
    pub lost_materials: MaterialMap,
    /// Actual fuel dispatched from the sender's pre-convoy stockpile.
    pub shipped_fuel: i64,
    /// Pre-clamp fuel surviving interdiction for delivery to the receiver.
    pub delivered_fuel: i64,
    /// Fuel lost to convoy interdiction (`delivered_fuel + lost_fuel == shipped_fuel`).
    pub lost_fuel: i64,
}

/// Host-only report across all convoy routes evaluated in canonical `ConvoyRouteId` order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyPhaseReport {
    /// Per-route convoy transfer outcomes in ascending `ConvoyRouteId` order.
    pub routes: Vec<ConvoyRouteOutcome>,
}

/// Hardware Tech R&D tier breakthrough recorded during `start_power_economy_turn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechBreakthrough {
    /// Technology track that advanced.
    pub track_id: TechTrackId,
    /// Hardware tier before breakthrough.
    pub previous_tier: u8,
    /// Monotonically incremented hardware tier after breakthrough.
    pub new_tier: u8,
    /// Non-negative research IC progress carried into the next tier (`0` at `max_tier`).
    pub remaining_progress_ic: i64,
}

/// Host-only telemetry report emitted by `start_power_economy_turn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerEconomyTickReport {
    /// Major power whose start-of-turn economy and R&D tick executed.
    pub power_id: MajorPowerId,
    /// Total materials extracted from developed controlled deposits (saturated to `MAX_JS_SAFE_INT`).
    pub extracted_materials: MaterialMap,
    /// Total fuel extracted from developed controlled deposits (saturated to `MAX_JS_SAFE_INT`).
    pub extracted_fuel: i64,
    /// Total manpower gained across controlled major and aligned-minor land hexes.
    pub manpower_gained: i64,
    /// Nominal full-capacity Military IC prior to raw-material coverage scaling.
    pub nominal_ic: i64,
    /// Actual Military IC produced and written to `available_ic`.
    pub produced_ic: i64,
    /// Raw materials consumed by Military Factory scaling.
    pub consumed_materials: MaterialMap,
    /// Raw-material coverage ratio written to `last_ic_headroom_bps` (`0..=10_000`).
    pub ic_headroom_bps: u16,
    /// Hardware Tech R&D breakthroughs unlocked during this tick.
    pub breakthroughs: Vec<TechBreakthrough>,
    /// Count of capitulated minor-nation production orders pruned from this power's queue.
    pub pruned_capitulated_count: usize,
}

/// Reference to a newly deployed entity spawned from a completed production queue order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeployedEntityRef {
    /// Deployed primary ground unit.
    GroundUnit(UnitId),
    /// Deployed port-stationed naval ship.
    PortShip(ShipId),
    /// Deployed airfield-stationed air wing.
    AirWing(AirWingId),
}

/// Host-only telemetry report emitted by `advance_power_production_queue`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionQueueTickReport {
    /// Major power whose production queue advanced.
    pub power_id: MajorPowerId,
    /// Total Military IC applied across queued orders this turn.
    pub ic_spent: i64,
    /// Entities deployed in FIFO completion order.
    pub deployed: Vec<DeployedEntityRef>,
    /// Count of completed (`remaining_ic == 0`) orders safely deferred due to zero legal hexes.
    pub deferred_count: usize,
    /// Count of capitulated minor-nation orders pruned prior to funding.
    pub pruned_capitulated_count: usize,
}

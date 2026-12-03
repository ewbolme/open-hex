//! Economy, convoy, hardware R&D (`TechSpec`), and declarative `EventsSpec` types.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    CommandNodeId, ConvoyRouteId, DecisionOptionId, EventId, HexCoord, HexId, MajorPowerId,
    MaterialMap, MinorNationId, MobilizationUnitDef, NationId, PlayableSide, SeaZoneId, SideId,
    TechTrackId,
};

/// Starting resource stockpiles for a `MajorPower`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationEconomyInit {
    /// Starting raw materials (non-negative; explicit zero entries stripped).
    #[serde(default)]
    pub materials: MaterialMap,
    /// Starting fuel stockpile (`>= 0`).
    pub fuel: i64,
    /// Starting manpower reserve (`>= 0`).
    pub manpower: i64,
}

/// Scenario-wide industrial capacity and construction rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactoryRules {
    /// Industrial Capacity produced per military factory (`> 0`).
    pub ic_per_military_factory: i64,
    /// Material inputs consumed per factory cycle (non-negative; zero entries stripped).
    #[serde(default)]
    pub input_recipe: MaterialMap,
    /// IC cost to convert a civilian factory into a military factory (`> 0`).
    pub conversion_ic_cost: i64,
    /// Minimum national mobilization required for factory conversion (`0..=10_000` bps).
    pub min_mobilization_bps_for_conversion: u16,
    /// IC cost to construct a new military factory (`> 0`).
    pub new_military_factory_ic_cost: i64,
    /// IC cost to develop a resource deposit / mine (`> 0`).
    pub mine_build_ic_cost: i64,
    /// IC cost to repair damaged infrastructure (`> 0`).
    pub infra_repair_ic_cost: i64,
}

/// Authored resource deposit entry in [`RawEconomySpec::deposits`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepositPlacement {
    /// Land hex coordinate containing the deposit (unique across `deposits`).
    pub coord: HexCoord,
    /// Per-turn material output when developed (non-negative; zero entries stripped).
    #[serde(default)]
    pub yield_per_turn: MaterialMap,
    /// Per-turn fuel output when developed (`>= 0`).
    pub fuel_yield: i64,
    /// Whether the deposit begins already developed at turn 0.
    pub starts_developed: bool,
}

/// Canonical resource deposit definition keyed by [`HexId`] in [`EconomySpec::deposit_hexes`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepositDef {
    /// Per-turn material output when developed (non-negative; zero entries stripped).
    #[serde(default)]
    pub yield_per_turn: MaterialMap,
    /// Per-turn fuel output when developed (`>= 0`).
    pub fuel_yield: i64,
    /// Whether the deposit begins already developed at turn 0.
    pub starts_developed: bool,
}

/// Sea convoy route between two distinct same-side `MajorPower`s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvoyRouteDef {
    /// Sending major power (`sender != receiver`, same playable side as `receiver`).
    pub sender: MajorPowerId,
    /// Receiving major power.
    pub receiver: MajorPowerId,
    /// Land port hex (`port_level > 0`, distinct from `dest_port`, adjacent to `sea_zone_path[0]`).
    pub origin_port: HexCoord,
    /// Land port hex (`port_level > 0`, adjacent to `sea_zone_path[last]`).
    pub dest_port: HexCoord,
    /// Non-empty simple (non-repeating) contiguous path of adjacent sea zones.
    pub sea_zone_path: Vec<SeaZoneId>,
    /// Materials transferred per turn (non-negative; zero entries stripped).
    #[serde(default)]
    pub materials: MaterialMap,
    /// Fuel transferred per turn (`>= 0`).
    pub fuel: i64,
}

/// Raw authored economy specification prior to `HexCoord -> HexId` deposit normalization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawEconomySpec {
    /// Initial stockpiles keyed 1:1 with `FactionsSpec::major_powers`.
    pub initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>,
    /// Scenario-wide industrial capacity and construction rules.
    pub factory_rules: FactoryRules,
    /// Authored resource deposits (normalized into `EconomySpec::deposit_hexes`).
    #[serde(default)]
    pub deposits: Vec<DepositPlacement>,
    /// Predefined sea convoy routes.
    #[serde(default)]
    pub convoy_routes: BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
}

/// Canonical normalized economy specification inside [`crate::ScenarioBundle`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EconomySpec {
    /// Initial stockpiles keyed 1:1 with `FactionsSpec::major_powers`.
    pub initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>,
    /// Scenario-wide industrial capacity and construction rules.
    pub factory_rules: FactoryRules,
    /// Resource deposits keyed by dense row-major [`HexId`].
    pub deposit_hexes: BTreeMap<HexId, DepositDef>,
    /// Validated sea convoy routes.
    pub convoy_routes: BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
}

/// Per-tier hardware R&D combat/efficiency modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechTierModifiers {
    /// Additive attack bonus in basis points.
    pub attack_bonus_bps: i32,
    /// Additive defense bonus in basis points.
    pub defense_bonus_bps: i32,
    /// Additive movement-point modifier.
    pub movement_bonus: i8,
    /// Additive operational range modifier in hexes.
    pub range_bonus: i16,
    /// Additive sensor range modifier in hexes.
    pub sensor_bonus: i8,
    /// Additive IC production efficiency modifier in basis points.
    pub ic_efficiency_bps: i32,
}

/// Hardware R&D technology track definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechTrackDef {
    /// Maximum unlockable tier (`>= 1`); must match `tier_costs_ic.len()` and `tier_modifiers.len()`.
    pub max_tier: u8,
    /// IC research cost per tier (each entry `> 0`).
    pub tier_costs_ic: Vec<i64>,
    /// Combat and efficiency modifiers granted at each tier.
    pub tier_modifiers: Vec<TechTierModifiers>,
}

/// Complete hardware R&D specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechSpec {
    /// Researchable hardware technology tracks.
    #[serde(default)]
    pub tracks: BTreeMap<TechTrackId, TechTrackDef>,
    /// Per-power research affinities (`0..=MAX_TECH_AFFINITY_BPS`; zero entries and empty inner maps stripped).
    #[serde(default)]
    pub national_affinities: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u16>>,
    /// Optional per-power starting unlocked tech tier per track (`0..=track.max_tier`).
    ///
    /// Absent keys default to tier `0`. Explicit `0` entries and resulting empty per-power maps
    /// are stripped during canonical normalization prior to hashing.
    #[serde(default)]
    pub initial_tech_tiers: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>,
}

/// Complete declarative diplomatic and campaign events specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventsSpec {
    /// Named declarative campaign events evaluated by the simulation engine.
    #[serde(default)]
    pub events: BTreeMap<EventId, DeclarativeEventDef>,
}

/// Declarative event trigger, optional decision prompt, and immediate effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarativeEventDef {
    /// If `true`, the event fires at most once per campaign.
    pub one_shot: bool,
    /// Boolean trigger expression (validated to depth `<= MAX_EVENT_CONDITION_DEPTH`).
    pub condition: ConditionExpr,
    /// Optional interactive player/LLM decision attached to this event.
    #[serde(default)]
    pub decision_prompt: Option<DecisionSpec>,
    /// Immediate effects applied when the event triggers.
    #[serde(default)]
    pub effects: Vec<EventEffect>,
}

/// Optional decision prompt attached to a [`DeclarativeEventDef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionSpec {
    /// Major power prompted to choose an option.
    pub target_major_power: MajorPowerId,
    /// Localization/prompt identifier (non-empty; control/Bidi/zero-width characters forbidden).
    pub prompt_key: String,
    /// Fallback option chosen automatically on timeout (must exist in `options`).
    pub default_option_id: DecisionOptionId,
    /// Available choices keyed by [`DecisionOptionId`].
    pub options: BTreeMap<DecisionOptionId, DecisionOptionDef>,
}

/// Single option within a [`DecisionSpec`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionOptionDef {
    /// Localization/label identifier (non-empty; control/Bidi/zero-width characters forbidden).
    pub label_key: String,
    /// Effects applied when this option is selected (validated identically to top-level event effects).
    #[serde(default)]
    pub effects: Vec<EventEffect>,
}

/// Strictly declarative boolean AST for event triggers (leaf depth = 1, max depth `<= 8`, `REV-030`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConditionExpr {
    /// Logical conjunction over a non-empty list of child conditions.
    All {
        /// Child expressions (must be non-empty).
        conditions: Vec<ConditionExpr>,
    },
    /// Logical disjunction over a non-empty list of child conditions.
    Any {
        /// Child expressions (must be non-empty).
        conditions: Vec<ConditionExpr>,
    },
    /// Logical negation of a child condition.
    Not {
        /// Negated child expression.
        condition: Box<ConditionExpr>,
    },
    /// True once the campaign reaches at least `turn` (`>= 1`).
    TurnAtLeast {
        /// 1-based turn number (`>= 1`).
        turn: u32,
    },
    /// True once the campaign calendar reaches at least `(year, month, day)` (proleptic Gregorian, `1..=9999`).
    DateAtLeast {
        /// Year in `1..=9999`.
        year: i32,
        /// Month in `1..=12`.
        month: u8,
        /// Valid calendar day for `(year, month)`.
        day: u8,
    },
    /// True when the specified land hex is controlled by `side`.
    HexControlledBy {
        /// Valid land hex coordinate.
        hex: HexCoord,
        /// Controlling faction side.
        side: SideId,
    },
    /// True when `nation` is currently belligerent.
    NationBelligerent {
        /// Target major power or minor nation.
        nation: NationId,
    },
    /// True when `nation` has capitulated.
    NationCapitulated {
        /// Target major power or minor nation.
        nation: NationId,
    },
    /// True when campaign decision flag `flag` is set.
    DecisionFlagSet {
        /// Flag identifier (non-empty; control/Bidi/zero-width characters forbidden).
        flag: String,
    },
    /// True when `minor_nation`'s diplomatic lean toward `side` is at least `threshold_bps` (`0..=10_000`).
    AlignmentAtLeast {
        /// Target minor nation.
        minor_nation: MinorNationId,
        /// Playable side being measured.
        side: PlayableSide,
        /// Alignment threshold in basis points (`0..=10_000`).
        threshold_bps: u16,
    },
}

/// Declarative event and decision-option effects (validated uniformly across top-level and option lists).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EventEffect {
    /// One-way war entry (`belligerent == true`) for a `MajorPower` or pre-aligned `MinorNation`.
    SetBelligerent {
        /// Target major power or pre-aligned minor nation.
        nation: NationId,
        /// Must be `true` (one-way war entry per `REV-029`).
        belligerent: bool,
    },
    /// Declares war between `aggressor` and a non-same-side `target`.
    DeclareWar {
        /// Aggressor major power.
        aggressor: MajorPowerId,
        /// Target major power or minor nation on a different side.
        target: NationId,
    },
    /// Aligns an unaligned, non-`spawnable_midgame` minor nation under `controlling_major_power`.
    AlignMinor {
        /// Target unaligned non-spawnable minor nation (`REV-070`).
        minor_nation: MinorNationId,
        /// Major power assuming control of the minor nation.
        controlling_major_power: MajorPowerId,
    },
    /// Transfers control of zero or more unique land hexes (canonically sorted by `(y, x)`).
    TransferHexes {
        /// Unique land hex coordinates to transfer.
        hexes: Vec<HexCoord>,
        /// Recipient nation.
        new_owner: NationId,
    },
    /// Spawns a `spawnable_midgame == true` minor nation under `controlling_major_power`.
    SpawnMinorNation {
        /// Minor nation declared with `spawnable_midgame == true`.
        minor_nation: MinorNationId,
        /// Major power controlling the spawned minor nation.
        controlling_major_power: MajorPowerId,
    },
    /// Spawns a unit at a domain-matching hex under `owner_nation`.
    SpawnUnit {
        /// Unit type template and target hex.
        unit: MobilizationUnitDef,
        /// Owning nation.
        owner_nation: NationId,
        /// Required active command node for major powers and pre-aligned minors; `None` strictly for unaligned/spawnable minors.
        #[serde(default)]
        command_node_id: Option<CommandNodeId>,
    },
    /// Adjusts `nation` morale by `delta_bps` (`-10_000..=10_000`).
    AdjustMorale {
        /// Target nation.
        nation: NationId,
        /// Signed morale delta in basis points (`-10_000..=10_000`).
        delta_bps: i16,
    },
    /// Adjusts `nation` mobilization by `delta_bps` (`-10_000..=10_000`).
    AdjustMobilization {
        /// Target nation.
        nation: NationId,
        /// Signed mobilization delta in basis points (`-10_000..=10_000`).
        delta_bps: i16,
    },
    /// Sets or clears a named campaign decision flag.
    SetDecisionFlag {
        /// Flag identifier (non-empty; control/Bidi/zero-width characters forbidden).
        flag: String,
        /// Boolean value assigned to the flag.
        value: bool,
    },
    /// Grants non-negative materials, fuel, and manpower to `major_power`.
    GrantResources {
        /// Recipient major power.
        major_power: MajorPowerId,
        /// Material grant (non-negative; zero entries stripped).
        #[serde(default)]
        materials: MaterialMap,
        /// Fuel grant (`>= 0`).
        fuel: i64,
        /// Manpower grant (`>= 0`).
        manpower: i64,
    },
    /// Ends the campaign with victory awarded to `winner`.
    TriggerVictory {
        /// Winning playable side.
        winner: PlayableSide,
    },
}

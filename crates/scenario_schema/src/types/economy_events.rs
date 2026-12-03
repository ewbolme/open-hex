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
    #[serde(default)]
    pub materials: MaterialMap,
    pub fuel: i64,
    pub manpower: i64,
}

/// Scenario-wide industrial capacity and construction rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactoryRules {
    pub ic_per_military_factory: i64,
    #[serde(default)]
    pub input_recipe: MaterialMap,
    pub conversion_ic_cost: i64,
    pub min_mobilization_bps_for_conversion: u16,
    pub new_military_factory_ic_cost: i64,
    pub mine_build_ic_cost: i64,
    pub infra_repair_ic_cost: i64,
}

/// Authored resource deposit entry in [`RawEconomySpec::deposits`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepositPlacement {
    pub coord: HexCoord,
    #[serde(default)]
    pub yield_per_turn: MaterialMap,
    pub fuel_yield: i64,
    pub starts_developed: bool,
}

/// Canonical resource deposit definition keyed by [`HexId`] in [`EconomySpec::deposit_hexes`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepositDef {
    #[serde(default)]
    pub yield_per_turn: MaterialMap,
    pub fuel_yield: i64,
    pub starts_developed: bool,
}

/// Sea convoy route between two distinct same-side `MajorPower`s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvoyRouteDef {
    pub sender: MajorPowerId,
    pub receiver: MajorPowerId,
    pub origin_port: HexCoord,
    pub dest_port: HexCoord,
    pub sea_zone_path: Vec<SeaZoneId>,
    #[serde(default)]
    pub materials: MaterialMap,
    pub fuel: i64,
}

/// Raw authored economy specification prior to `HexCoord -> HexId` deposit normalization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawEconomySpec {
    pub initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>,
    pub factory_rules: FactoryRules,
    #[serde(default)]
    pub deposits: Vec<DepositPlacement>,
    #[serde(default)]
    pub convoy_routes: BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
}

/// Canonical normalized economy specification inside [`crate::ScenarioBundle`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EconomySpec {
    pub initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>,
    pub factory_rules: FactoryRules,
    pub deposit_hexes: BTreeMap<HexId, DepositDef>,
    pub convoy_routes: BTreeMap<ConvoyRouteId, ConvoyRouteDef>,
}

/// Per-tier hardware R&D combat/efficiency modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechTierModifiers {
    pub attack_bonus_bps: i32,
    pub defense_bonus_bps: i32,
    pub movement_bonus: i8,
    pub range_bonus: i16,
    pub sensor_bonus: i8,
    pub ic_efficiency_bps: i32,
}

/// Hardware R&D technology track definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechTrackDef {
    pub max_tier: u8,
    pub tier_costs_ic: Vec<i64>,
    pub tier_modifiers: Vec<TechTierModifiers>,
}

/// Complete hardware R&D specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechSpec {
    #[serde(default)]
    pub tracks: BTreeMap<TechTrackId, TechTrackDef>,
    #[serde(default)]
    pub national_affinities: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u16>>,
}

/// Complete declarative diplomatic and campaign events specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventsSpec {
    #[serde(default)]
    pub events: BTreeMap<EventId, DeclarativeEventDef>,
}

/// Declarative event trigger, optional decision prompt, and immediate effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarativeEventDef {
    pub one_shot: bool,
    pub condition: ConditionExpr,
    #[serde(default)]
    pub decision_prompt: Option<DecisionSpec>,
    #[serde(default)]
    pub effects: Vec<EventEffect>,
}

/// Optional decision prompt attached to a [`DeclarativeEventDef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionSpec {
    pub target_major_power: MajorPowerId,
    pub prompt_key: String,
    pub default_option_id: DecisionOptionId,
    pub options: BTreeMap<DecisionOptionId, DecisionOptionDef>,
}

/// Single option within a [`DecisionSpec`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionOptionDef {
    pub label_key: String,
    #[serde(default)]
    pub effects: Vec<EventEffect>,
}

/// Strictly declarative boolean AST for event triggers (max depth `<= 8`, `REV-030`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConditionExpr {
    All {
        conditions: Vec<ConditionExpr>,
    },
    Any {
        conditions: Vec<ConditionExpr>,
    },
    Not {
        condition: Box<ConditionExpr>,
    },
    TurnAtLeast {
        turn: u32,
    },
    DateAtLeast {
        year: i32,
        month: u8,
        day: u8,
    },
    HexControlledBy {
        hex: HexCoord,
        side: SideId,
    },
    NationBelligerent {
        nation: NationId,
    },
    NationCapitulated {
        nation: NationId,
    },
    DecisionFlagSet {
        flag: String,
    },
    AlignmentAtLeast {
        minor_nation: MinorNationId,
        side: PlayableSide,
        threshold_bps: u16,
    },
}

/// Declarative event and decision-option effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EventEffect {
    SetBelligerent {
        nation: NationId,
        belligerent: bool,
    },
    DeclareWar {
        aggressor: MajorPowerId,
        target: NationId,
    },
    AlignMinor {
        minor_nation: MinorNationId,
        controlling_major_power: MajorPowerId,
    },
    TransferHexes {
        hexes: Vec<HexCoord>,
        new_owner: NationId,
    },
    SpawnMinorNation {
        minor_nation: MinorNationId,
        controlling_major_power: MajorPowerId,
    },
    SpawnUnit {
        unit: MobilizationUnitDef,
        owner_nation: NationId,
        #[serde(default)]
        command_node_id: Option<CommandNodeId>,
    },
    AdjustMorale {
        nation: NationId,
        delta_bps: i16,
    },
    AdjustMobilization {
        nation: NationId,
        delta_bps: i16,
    },
    SetDecisionFlag {
        flag: String,
        value: bool,
    },
    GrantResources {
        major_power: MajorPowerId,
        #[serde(default)]
        materials: MaterialMap,
        fuel: i64,
        manpower: i64,
    },
    TriggerVictory {
        winner: PlayableSide,
    },
}

//! Tuning values of the heuristics. The build may change a value and records the final one here.
//!
//! Shares and ratios are whole percentages, because the crate uses integer arithmetic only.
//! Distances are in hexes.

/// Share of available industrial capacity that upkeep, research, industry and refit may spend
/// together at war.
pub const WARTIME_NON_PRODUCTION_CAPACITY_PERCENT: u32 = 40;
/// Strength below which a unit, ship or air wing is reinforced or repaired.
pub const UPKEEP_STRENGTH_THRESHOLD_PERCENT: u32 = 70;
/// Share of available industrial capacity invested in research at war.
pub const WARTIME_RESEARCH_CAPACITY_PERCENT: u32 = 10;
/// Share of available industrial capacity invested in research at peace.
pub const PEACETIME_RESEARCH_CAPACITY_PERCENT: u32 = 15;
/// Target share of ground units in a power's forces.
pub const GROUND_FORCE_TARGET_PERCENT: u32 = 60;
/// Target share of air wings in a power's forces.
pub const AIR_FORCE_TARGET_PERCENT: u32 = 20;
/// Target share of ships in a power's forces.
pub const NAVAL_FORCE_TARGET_PERCENT: u32 = 20;
/// Most upkeep candidates proposed in one turn.
pub const MAX_UPKEEP_CANDIDATES: usize = 16;
/// Most refit candidates proposed in one turn.
pub const MAX_REFIT_CANDIDATES: usize = 4;
/// Distance to a hostile hex or unit within which the unit on a victory hex is its garrison.
pub const GARRISON_THREAT_DISTANCE: u32 = 4;
/// Longest land route by which a hostile hex is in reach of a theatre.
pub const LAND_REACH_DISTANCE: u32 = 8;
/// Distance from a theatre's units within which spotted hostile ground units count as its enemy.
pub const ENEMY_STRENGTH_DISTANCE: u32 = 8;
/// Lowest ratio of own to enemy strength for the `Offensive` posture.
pub const OFFENSIVE_STRENGTH_RATIO_PERCENT: u32 = 150;
/// Lowest ratio of own to enemy strength for the `Balanced` posture.
pub const BALANCED_STRENGTH_RATIO_PERCENT: u32 = 80;
/// Most capture targets of a theatre with the `Offensive` posture.
pub const MAX_OFFENSIVE_CAPTURE_TARGETS: usize = 3;
/// Score of a capture target for each victory point on it.
pub const CAPTURE_SCORE_PER_VICTORY_POINT: i64 = 10;
/// Score of a capture target that is the capital of a nation.
pub const CAPTURE_SCORE_CAPITAL: i64 = 50;
/// Score of a capture target with a port.
pub const CAPTURE_SCORE_PORT: i64 = 20;
/// Score of a capture target with an airfield.
pub const CAPTURE_SCORE_AIRFIELD: i64 = 20;
/// Score that a capture target loses for each hex of the land route to it.
pub const CAPTURE_SCORE_LOSS_PER_HEX: i64 = 10;
/// Farthest point of its own route that an advancing unit is sent to in one turn.
pub const ADVANCE_STEP_DISTANCE: u32 = 12;
/// Distance from a port with own ships or from an own task force within which a hostile convoy
/// route may be raided.
pub const CONVOY_RAID_REACH_DISTANCE: u32 = 24;
/// Rounds after its own round in which a High Command summary still binds.
pub const HIGH_COMMAND_BINDING_ROUNDS: u32 = 3;

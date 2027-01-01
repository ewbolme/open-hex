//! Objectives under construction: units with the same task share one, and the caps of the executor
//! hold at every moment.

use std::collections::BTreeMap;

use sim_core::{HexCoord, UnitId};
use tactical_executor::{GroundObjective, MAX_ASSIGNED_UNITS_PER_OBJECTIVE, MAX_PLAN_OBJECTIVES};

use crate::situation::theaters::LandUnit;

use super::GroundOrders;

/// Weight of the objective with the best capture target. The executor lets a higher weight go first
/// when two objectives want the same unit; each later target weighs one less.
const BEST_CAPTURE_PRIORITY: u8 = 10;
/// Weight of every other objective.
const DEFAULT_PRIORITY: u8 = 1;

/// What a unit is told to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum GroundTask {
    /// Take a hostile hex.
    Capture {
        /// The hostile hex.
        target: HexCoord,
        /// Place of the target among those of the theatre; 0 is the best.
        rank: u8,
    },
    /// March to a point, which may lie on friendly ground.
    March {
        /// The point.
        point: HexCoord,
    },
    /// Go to an own hex if not yet there, and entrench.
    Hold {
        /// The hex.
        hex: HexCoord,
    },
}

/// Tasks in the order in which they were first given, with their units.
#[derive(Debug, Default)]
pub(super) struct ObjectiveList {
    /// Each task with the units that share it.
    objectives: Vec<(GroundTask, Vec<UnitId>)>,
    /// Position of each task in `objectives`.
    position_by_task: BTreeMap<GroundTask, usize>,
    /// Whether any unit has a task other than to hold where it stands.
    has_movement: bool,
    /// Units that found no room.
    units_without_orders: u32,
}

impl ObjectiveList {
    /// Gives `unit` the task `task`, or counts it as left out when the objective or the list is full.
    pub(super) fn assign(&mut self, unit: &LandUnit<'_>, coord: HexCoord, task: GroundTask) {
        self.has_movement |= task != GroundTask::Hold { hex: coord };
        let position = match self.position_by_task.get(&task) {
            Some(&position) => position,
            None if self.objectives.len() < MAX_PLAN_OBJECTIVES => {
                self.position_by_task.insert(task, self.objectives.len());
                self.objectives.push((task, Vec::new()));
                self.objectives.len() - 1
            }
            None => return self.leave_out_one(),
        };
        match self.objectives.get_mut(position) {
            Some((_, units)) if units.len() < MAX_ASSIGNED_UNITS_PER_OBJECTIVE => {
                units.push(unit.unit.unit_id.clone());
            }
            _ => self.leave_out_one(),
        }
    }

    /// Counts a unit that gets no order.
    pub(super) fn leave_out_one(&mut self) {
        self.units_without_orders = self.units_without_orders.saturating_add(1);
    }

    /// Writes the objectives for the executor. When every unit only holds where it stands there are
    /// none, because the executor's hold fallback orders just that, for units beyond the caps too.
    pub(super) fn into_orders(self) -> GroundOrders {
        if !self.has_movement {
            return GroundOrders::default();
        }
        GroundOrders {
            objectives: self
                .objectives
                .into_iter()
                .map(|(task, units)| ground_objective(task, units))
                .collect(),
            units_without_orders: self.units_without_orders,
        }
    }
}

/// Writes one objective. `assigned_units` is never empty, which would draw every idle unit.
fn ground_objective(task: GroundTask, assigned_units: Vec<UnitId>) -> GroundObjective {
    match task {
        GroundTask::Capture { target, rank } => GroundObjective::CaptureHex {
            target_hex: target,
            priority: BEST_CAPTURE_PRIORITY
                .saturating_sub(rank)
                .max(DEFAULT_PRIORITY),
            assigned_units,
        },
        GroundTask::March { point } => GroundObjective::AdvanceAxis {
            waypoints: vec![point],
            priority: DEFAULT_PRIORITY,
            assigned_units,
        },
        GroundTask::Hold { hex } => GroundObjective::HoldHex {
            target_hex: hex,
            priority: DEFAULT_PRIORITY,
            entrench: true,
            assigned_units,
        },
    }
}

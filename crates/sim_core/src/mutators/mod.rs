//! Forward-only `CINV-6` and shared-field [`WorldState`] mutators plus deterministic monotonic
//! sequence and entity ID allocators (`CINV-1`, `CINV-6`, `INV-3`).

mod command;
mod ground;
mod naval_air;
mod world;

use scenario_schema::{AirWingId, ShipId, TaskForceId, UnitId};

use crate::error::{SimError, SimErrorCode};
use crate::state::WorldState;
use crate::types::{EntityState, TurnMetaState};

/// Returns `true` when `ship_id` exists in `port_ships` or inside any active task force's `ships`.
pub(crate) fn ship_id_exists_globally(entities: &EntityState, ship_id: &ShipId) -> bool {
    entities.port_ships.contains_key(ship_id)
        || entities
            .task_forces
            .values()
            .any(|task_force| task_force.ships.contains_key(ship_id))
}

/// Removes `task_force_id` from `turn_meta.combat_support.supporting_task_forces` if present.
pub(crate) fn prune_task_force_from_combat_support(
    turn_meta: &mut TurnMetaState,
    task_force_id: &TaskForceId,
) {
    if let Some(support) = turn_meta.combat_support.as_mut() {
        support.supporting_task_forces.remove(task_force_id);
    }
}

/// Removes `air_wing_id` from `turn_meta.combat_support.supporting_air_wings` if present.
pub(crate) fn prune_air_wing_from_combat_support(
    turn_meta: &mut TurnMetaState,
    air_wing_id: &AirWingId,
) {
    if let Some(support) = turn_meta.combat_support.as_mut() {
        support.supporting_air_wings.remove(air_wing_id);
    }
}

/// Probes forward atomically from `start_seq` with `prefix`, skipping IDs where `is_occupied`
/// returns `true`, and returns `(allocated_id, next_seq)` without mutating caller state on
/// `u64::MAX` overflow.
fn probe_next_entity_id<T, Parse, IsOccupied>(
    start_seq: u64,
    prefix: &str,
    parse: Parse,
    is_occupied: IsOccupied,
) -> Result<(T, u64), SimError>
where
    Parse: Fn(String) -> Result<T, SimError>,
    IsOccupied: Fn(&T) -> bool,
{
    let mut cursor = start_seq;
    loop {
        let candidate_slug = format!("{prefix}{cursor}");
        let candidate_id = parse(candidate_slug)?;
        let next_seq = cursor.checked_add(1).ok_or_else(|| {
            SimError::new(
                SimErrorCode::IntegerOverflow,
                "next_entity_seq exhausted u64::MAX while allocating dynamic entity ID",
            )
        })?;
        if !is_occupied(&candidate_id) {
            return Ok((candidate_id, next_seq));
        }
        cursor = next_seq;
    }
}

impl WorldState {
    /// Increments `turn_meta.action_seq` by `1`, returning the new sequence value.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::IntegerOverflow`] without mutating `action_seq` if it is already
    /// `u64::MAX`.
    pub fn advance_action_seq(&mut self) -> Result<u64, SimError> {
        let next_seq = self.turn_meta.action_seq.checked_add(1).ok_or_else(|| {
            SimError::new(
                SimErrorCode::IntegerOverflow,
                "action_seq overflowed u64::MAX",
            )
        })?;
        self.turn_meta.action_seq = next_seq;
        Ok(next_seq)
    }

    /// Allocates the next collision-free deterministic [`UnitId`] (`dyn_u_<seq>`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::IntegerOverflow`] without modifying `next_entity_seq` on `u64::MAX`
    /// exhaustion.
    pub fn allocate_unit_id(&mut self) -> Result<UnitId, SimError> {
        let (unit_id, next_seq) = probe_next_entity_id(
            self.turn_meta.next_entity_seq,
            "dyn_u_",
            |candidate| {
                UnitId::new(candidate).map_err(|_| {
                    SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "generated dynamic UnitId violated slug constraints",
                    )
                })
            },
            |candidate| self.entities.ground_units.contains_key(candidate),
        )?;
        self.turn_meta.next_entity_seq = next_seq;
        Ok(unit_id)
    }

    /// Allocates the next collision-free deterministic [`ShipId`] (`dyn_s_<seq>`), skipping IDs
    /// occupied in both `port_ships` and `task_forces[*].ships`.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::IntegerOverflow`] without modifying `next_entity_seq` on `u64::MAX`
    /// exhaustion.
    pub fn allocate_ship_id(&mut self) -> Result<ShipId, SimError> {
        let (ship_id, next_seq) = probe_next_entity_id(
            self.turn_meta.next_entity_seq,
            "dyn_s_",
            |candidate| {
                ShipId::new(candidate).map_err(|_| {
                    SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "generated dynamic ShipId violated slug constraints",
                    )
                })
            },
            |candidate| ship_id_exists_globally(&self.entities, candidate),
        )?;
        self.turn_meta.next_entity_seq = next_seq;
        Ok(ship_id)
    }

    /// Allocates the next collision-free deterministic [`TaskForceId`] (`dyn_tf_<seq>`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::IntegerOverflow`] without modifying `next_entity_seq` on `u64::MAX`
    /// exhaustion.
    pub fn allocate_task_force_id(&mut self) -> Result<TaskForceId, SimError> {
        let (task_force_id, next_seq) = probe_next_entity_id(
            self.turn_meta.next_entity_seq,
            "dyn_tf_",
            |candidate| {
                TaskForceId::new(candidate).map_err(|_| {
                    SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "generated dynamic TaskForceId violated slug constraints",
                    )
                })
            },
            |candidate| self.entities.task_forces.contains_key(candidate),
        )?;
        self.turn_meta.next_entity_seq = next_seq;
        Ok(task_force_id)
    }

    /// Allocates the next collision-free deterministic [`AirWingId`] (`dyn_aw_<seq>`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::IntegerOverflow`] without modifying `next_entity_seq` on `u64::MAX`
    /// exhaustion.
    pub fn allocate_air_wing_id(&mut self) -> Result<AirWingId, SimError> {
        let (air_wing_id, next_seq) = probe_next_entity_id(
            self.turn_meta.next_entity_seq,
            "dyn_aw_",
            |candidate| {
                AirWingId::new(candidate).map_err(|_| {
                    SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "generated dynamic AirWingId violated slug constraints",
                    )
                })
            },
            |candidate| self.entities.air_wings.contains_key(candidate),
        )?;
        self.turn_meta.next_entity_seq = next_seq;
        Ok(air_wing_id)
    }
}

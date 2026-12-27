//! Forward-only shared-field land-hex mutators on [`WorldState`] (`INV-3`, `INV-4`, `INV-5`).

use scenario_schema::{CommandNodeKind, HexCoord, HexId, NationId};

use crate::error::{SimError, SimErrorCode};
use crate::state::WorldState;
use crate::types::NationSlot;

impl WorldState {
    /// Validates `hex` is an in-bounds land hex and returns its dense arena index.
    fn land_hex_index(&self, hex: HexId) -> Result<usize, SimError> {
        let static_hex = self.static_scenario.static_hex(hex)?;
        if !static_hex.terrain.is_land() {
            return Err(SimError::new(
                SimErrorCode::InvalidTerrain,
                "hex mutator requires a land hex",
            ));
        }
        usize::try_from(hex.0).map_err(|_| {
            SimError::new(SimErrorCode::OutOfBounds, "hex identifier is out of bounds")
        })
    }

    /// Validates that `nation` is an existing spawned nation and resolves its interned [`NationSlot`].
    fn resolve_hex_owner_slot(&self, nation: &NationId) -> Result<NationSlot, SimError> {
        match nation {
            NationId::Major { id } => {
                if !self.diplomacy_weather.major_powers.contains_key(id) {
                    return Err(SimError::new(
                        SimErrorCode::UnknownEntity,
                        "hex owner major power does not exist",
                    ));
                }
            }
            NationId::Minor { id } => {
                let minor = self
                    .diplomacy_weather
                    .minor_nations
                    .get(id)
                    .ok_or_else(|| {
                        SimError::new(
                            SimErrorCode::UnknownEntity,
                            "hex owner minor nation does not exist",
                        )
                    })?;
                if !minor.spawned {
                    return Err(SimError::new(
                        SimErrorCode::InvalidStateTransition,
                        "unspawned minor nation cannot own hexes",
                    ));
                }
            }
        }
        self.static_scenario.nation_slot(nation).ok_or_else(|| {
            SimError::new(
                SimErrorCode::UnknownEntity,
                "hex owner missing from nation intern table",
            )
        })
    }

    /// Ensures a land hex holds no factories, `FieldHq`, or fixed attachments before clearing its owner.
    fn ensure_hex_owner_clearable(
        &self,
        hex: HexId,
        hex_coordinate: HexCoord,
    ) -> Result<(), SimError> {
        let hex_dynamic = self.hex_dynamic(hex)?;
        if hex_dynamic.civilian_factories > 0 || hex_dynamic.military_factories > 0 {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot clear owner on a land hex holding factories",
            ));
        }
        let has_field_hq = self.entities.command_nodes.values().any(|command_node| {
            matches!(
                command_node.kind,
                CommandNodeKind::FieldHq {
                    hex: field_hq_coordinate,
                } if field_hq_coordinate == hex_coordinate
            )
        });
        if has_field_hq {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot clear owner on a land hex holding an active FieldHq",
            ));
        }
        let has_attachment = self
            .entities
            .fixed_attachments
            .values()
            .any(|attachment| attachment.hex == hex);
        if has_attachment {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot clear owner on a land hex holding a fixed attachment",
            ));
        }
        Ok(())
    }

    /// Sets or clears (`None`) ownership on a land hex while rejecting unspawned minors and
    /// preventing clearing ownership on hexes holding factories, `FieldHq`s, or attachments.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`],
    /// [`SimErrorCode::UnknownEntity`], or [`SimErrorCode::InvalidStateTransition`] with zero
    /// mutation.
    pub fn set_hex_owner(&mut self, hex: HexId, owner: Option<NationId>) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        let hex_coordinate = self.static_scenario.hex_coord(hex)?;

        let resolved_slot = match owner {
            Some(ref nation) => Some(self.resolve_hex_owner_slot(nation)?),
            None => {
                self.ensure_hex_owner_clearable(hex, hex_coordinate)?;
                None
            }
        };

        if let Some(hex_dynamic_mut) = self.hexes.get_mut(hex_index) {
            hex_dynamic_mut.owner = resolved_slot;
        }
        Ok(())
    }

    /// Sets civilian and military factory counts on an owned land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn set_hex_factories(
        &mut self,
        hex: HexId,
        civilian_factories: u16,
        military_factories: u16,
    ) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if self.hex_dynamic(hex)?.owner.is_none() {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot set factories on an unowned land hex",
            ));
        }
        if let Some(hex_dynamic_mut) = self.hexes.get_mut(hex_index) {
            hex_dynamic_mut.civilian_factories = civilian_factories;
            hex_dynamic_mut.military_factories = military_factories;
        }
        Ok(())
    }

    /// Sets `mine_developed` on a land hex (requiring `hex` in `deposit_hexes` when `true`).
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`], [`SimErrorCode::InvalidTerrain`], or
    /// [`SimErrorCode::InvalidStateTransition`] with zero mutation.
    pub fn set_hex_mine_developed(&mut self, hex: HexId, developed: bool) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if developed && !self.static_scenario.deposit_hexes().contains_key(&hex) {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "cannot develop a mine on a hex without a resource deposit",
            ));
        }
        if let Some(hex_dynamic_mut) = self.hexes.get_mut(hex_index) {
            hex_dynamic_mut.mine_developed = developed;
        }
        Ok(())
    }

    /// Sets `fort_level` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_fort_level(&mut self, hex: HexId, fort_level: u8) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_dynamic_mut) = self.hexes.get_mut(hex_index) {
            hex_dynamic_mut.fort_level = fort_level;
        }
        Ok(())
    }

    /// Sets `infra_damage` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_infra_damage(&mut self, hex: HexId, infra_damage: u16) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_dynamic_mut) = self.hexes.get_mut(hex_index) {
            hex_dynamic_mut.infra_damage = infra_damage;
        }
        Ok(())
    }

    /// Sets `supply_level` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_supply_level(&mut self, hex: HexId, supply_level: u16) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_dynamic_mut) = self.hexes.get_mut(hex_index) {
            hex_dynamic_mut.supply_level = supply_level;
        }
        Ok(())
    }

    /// Sets `air_interdiction` on a land hex.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::OutOfBounds`] or [`SimErrorCode::InvalidTerrain`].
    pub fn set_hex_air_interdiction(
        &mut self,
        hex: HexId,
        air_interdiction: u16,
    ) -> Result<(), SimError> {
        let hex_index = self.land_hex_index(hex)?;
        if let Some(hex_dynamic_mut) = self.hexes.get_mut(hex_index) {
            hex_dynamic_mut.air_interdiction = air_interdiction;
        }
        Ok(())
    }
}

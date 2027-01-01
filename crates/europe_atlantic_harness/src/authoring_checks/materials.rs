//! The Materials check: the pack names only the materials that the harness's list allows.

use super::Fault;
use super::material_places::places_by_material;
use crate::loaded_pack::LoadedPack;
use crate::release_lists::HarnessLists;

/// Finds the materials that the harness's list does not allow.
pub(super) fn find_faults(pack: &LoadedPack, lists: &HarnessLists) -> Vec<Fault> {
    places_by_material(&pack.bundle)
        .into_iter()
        .filter(|(material, _)| !lists.allowed_materials.contains(*material))
        .map(|(material, places)| {
            let place_list = places.into_iter().collect::<Vec<_>>().join(", ");
            Fault::new(
                material.as_str(),
                format!(
                    "the material is not one of the declared few, but appears in: {place_list}; \
                     correct its spelling, or add it to the harness's allowed materials"
                ),
            )
        })
        .collect()
}

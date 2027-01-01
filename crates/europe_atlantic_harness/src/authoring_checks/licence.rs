//! The Licence check: the manifest and the licence file both put the pack under CC0 1.0.

use super::Fault;
use crate::loaded_pack::LoadedPack;

/// SPDX identifier that the manifest must give.
const LICENCE_IDENTIFIER: &str = "CC0-1.0";

/// Name of the licence that the licence file must contain.
const LICENCE_NAME: &str = "CC0 1.0";

/// Finds a manifest or a licence file that does not name CC0 1.0.
pub(super) fn find_faults(pack: &LoadedPack) -> Vec<Fault> {
    let mut faults = Vec::new();
    if pack.metadata.license.as_deref() != Some(LICENCE_IDENTIFIER) {
        let stated_licence = pack.metadata.license.as_deref().unwrap_or("no licence");
        faults.push(Fault::new(
            "license",
            format!(
                "the manifest states {stated_licence}; set license = \"{LICENCE_IDENTIFIER}\" \
                 in scenario.toml"
            ),
        ));
    }
    let names_licence = |text: &String| text.contains(LICENCE_NAME);
    if !pack.license_text.as_ref().is_some_and(names_licence) {
        let state = if pack.license_text.is_some() {
            "does not name"
        } else {
            "is missing and must name"
        };
        faults.push(Fault::new(
            "LICENSE",
            format!(
                "the licence file {state} {LICENCE_NAME}; put the CC0 1.0 legal text at the \
                 root of the pack"
            ),
        ));
    }
    faults
}

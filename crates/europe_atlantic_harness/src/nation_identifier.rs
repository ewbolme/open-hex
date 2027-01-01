//! The identifier text of a nation, whether it is a major power or a minor nation.

use scenario_schema::NationId;

/// Returns the identifier of a major power or a minor nation as the pack writes it.
pub(crate) fn nation_identifier(nation: &NationId) -> &str {
    match nation {
        NationId::Major { id } => id.as_str(),
        NationId::Minor { id } => id.as_str(),
    }
}

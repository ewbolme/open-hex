//! The map source that the harness embeds, for the checks that compare the pack with its legend
//! or its reference table.

use std::sync::LazyLock;

use super::Fault;
use crate::map_source::{MalformedSource, MapSource, MapSourceText};

/// The embedded map source, parsed once because its text never changes.
static EMBEDDED_SOURCE: LazyLock<Result<MapSource, MalformedSource>> =
    LazyLock::new(|| MapSource::parse(&MapSourceText::embedded()));

/// Returns the embedded map source, or the fault to report when it cannot be read.
pub(super) fn embedded_source() -> Result<&'static MapSource, Fault> {
    EMBEDDED_SOURCE.as_ref().map_err(|malformed| {
        Fault::new(
            "map source",
            format!("the harness cannot compare the pack with it: {malformed}; correct that line"),
        )
    })
}

//! Counting in the width that records and tables use.

/// Counts `items`. A count beyond the range of the type stays at its largest value.
pub(crate) fn count(items: impl Iterator) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}

//! Contestants of a game or tournament.

use std::path::PathBuf;

/// One contestant: a name and a way to get a seat for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Name of the entry in records and tables.
    pub name: String,
    /// Where its seats come from.
    pub source: EntrySource,
}

/// Where the seats of an entry come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntrySource {
    /// The gym's own build of the AI.
    InProcess,
    /// A seat program.
    Program(PathBuf),
    /// A revision of the repository, from which the gym builds a seat program first.
    Revision(String),
}

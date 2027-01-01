//! Contestants of a game or tournament.

use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;

use crate::error::{GymError, GymErrorCode};

/// How the command line writes the gym's own seat.
pub(crate) const IN_PROCESS_SOURCE: &str = "self";
/// What the command line writes before a revision.
pub(crate) const REVISION_PREFIX: &str = "rev:";
/// Most characters of a name.
pub(crate) const MAX_NAME_LENGTH: usize = 64;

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

impl fmt::Display for EntrySource {
    /// Writes the source as the command line does.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InProcess => formatter.write_str(IN_PROCESS_SOURCE),
            Self::Program(program) => write!(formatter, "{}", program.display()),
            Self::Revision(revision) => write!(formatter, "{REVISION_PREFIX}{revision}"),
        }
    }
}

/// Tells whether a name may have `character`. Names become parts of file names.
pub(crate) const fn is_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
}

/// Checks that `name` fits the pattern of design §2.2.5.
///
/// # Errors
///
/// Returns `BadArguments` with the name.
pub(crate) fn check_name(name: &str) -> Result<(), GymError> {
    let fits_pattern = (1..=MAX_NAME_LENGTH).contains(&name.len())
        && !name.starts_with('.')
        && name.chars().all(is_name_character);
    if fits_pattern {
        return Ok(());
    }
    Err(refuse(format!(
        "the entry name `{name}` is not accepted: {}",
        name_rule()
    )))
}

/// Tells in a message which names [`check_name`] accepts.
pub(crate) fn name_rule() -> String {
    format!(
        "use 1 to {MAX_NAME_LENGTH} letters, digits, dots, underscores and hyphens, and no dot at \
         the start"
    )
}

/// Checks that every entry has a usable name of its own. Only a revision that does not resolve, as
/// `resolves` tells, may be named as it is written: it then plays no game.
///
/// # Errors
///
/// Returns `BadArguments` with the first name at fault.
pub(crate) fn check_names(
    entries: &[Entry],
    resolves: impl Fn(&str) -> bool,
) -> Result<(), GymError> {
    let mut names = BTreeSet::new();
    for entry in entries {
        let is_exempt = match &entry.source {
            EntrySource::Revision(revision) => {
                entry.name == entry.source.to_string() && !resolves(revision)
            }
            EntrySource::InProcess | EntrySource::Program(_) => false,
        };
        if !is_exempt {
            check_name(&entry.name)?;
        }
        if !names.insert(&entry.name) {
            return Err(refuse(format!(
                "the entry name `{}` is given twice: write `another-name={}`",
                entry.name, entry.source
            )));
        }
    }
    Ok(())
}

/// Builds the error of an entry name that is not accepted.
fn refuse(message: String) -> GymError {
    GymError::new(GymErrorCode::BadArguments, message)
}

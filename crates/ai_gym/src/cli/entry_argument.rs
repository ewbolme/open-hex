//! Reading of an entry as it is written on the command line.

use std::path::{Path, PathBuf};

use crate::entry::{
    Entry, EntrySource, IN_PROCESS_SOURCE, MAX_NAME_LENGTH, REVISION_PREFIX, check_name,
    is_name_character,
};
use crate::error::{GymError, GymErrorCode};
use crate::seat_builder::resolve_revision;

/// How many characters of a commit go into the name of an unnamed revision.
const COMMIT_CHARACTERS_IN_NAME: usize = 12;

/// Reads `text`, which is `name=source` or just `source`. An entry without a name gets one; that of
/// a revision comes from its commit in `repository`.
///
/// # Errors
///
/// Returns `BadArguments` for an unusable name or a missing source.
pub(super) fn parse_entry(text: &str, repository: &Path) -> Result<Entry, GymError> {
    let (name, source) = match text.split_once('=') {
        Some((name, source)) => (Some(name.to_owned()), source),
        None => (None, text),
    };
    if let Some(name) = &name {
        check_name(name)?;
    }
    let source = parse_source(source).ok_or_else(|| {
        let message = format!(
            "the entry `{text}` has no source: write `{IN_PROCESS_SOURCE}`, the path of a seat \
             program or `{REVISION_PREFIX}` with a revision"
        );
        GymError::new(GymErrorCode::BadArguments, message)
    })?;
    Ok(Entry {
        name: name.unwrap_or_else(|| default_name(&source, repository)),
        source,
    })
}

/// Reads the source of an entry; an empty one is none.
fn parse_source(text: &str) -> Option<EntrySource> {
    if text == IN_PROCESS_SOURCE {
        return Some(EntrySource::InProcess);
    }
    match text.strip_prefix(REVISION_PREFIX) {
        Some(revision) => {
            (!revision.is_empty()).then(|| EntrySource::Revision(revision.to_owned()))
        }
        None => (!text.is_empty()).then(|| EntrySource::Program(PathBuf::from(text))),
    }
}

/// Names an entry after its source. A revision that does not resolve is named as it is written;
/// the run then tells why it cannot be built.
fn default_name(source: &EntrySource, repository: &Path) -> String {
    match source {
        EntrySource::InProcess => IN_PROCESS_SOURCE.to_owned(),
        EntrySource::Program(program) => program_name(program),
        EntrySource::Revision(revision) => match resolve_revision(repository, revision) {
            Ok(commit) => {
                let start: String = commit.chars().take(COMMIT_CHARACTERS_IN_NAME).collect();
                format!("rev-{start}")
            }
            Err(_) => source.to_string(),
        },
    }
}

/// Makes the file name of `program` fit the pattern of names.
fn program_name(program: &Path) -> String {
    let file_name = program.file_name().unwrap_or_default().to_string_lossy();
    let name: String = file_name
        .trim_start_matches('.')
        .chars()
        .map(|character| {
            if is_name_character(character) {
                character
            } else {
                '-'
            }
        })
        .take(MAX_NAME_LENGTH)
        .collect();
    if name.is_empty() {
        "program".to_owned()
    } else {
        name
    }
}

//! The save file of the bridge: a container of `match_protocol`, alone or behind the draft of
//! an open turn (design §2.6.2).

use match_protocol::{ProtocolReplayStep, SAVE_CONTAINER_MAGIC, StaffDispatchRecord};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sim_core::WorldStateHash;

use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;

/// The limit on a save file, in both directions.
pub(crate) const MAX_SAVE_FILE_BYTES: usize = 16 * 1024 * 1024;
/// The first bytes of a save file that has a draft.
const DRAFT_FILE_MAGIC: [u8; 4] = *b"OHWB";
/// The format version of a save file that has a draft.
const DRAFT_FILE_VERSION: u16 = 1;

/// The orders of an open turn, kept beside the container of the last clean boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TurnDraft {
    /// The match the draft belongs to.
    pub(crate) match_id: String,
    /// Number of closed power turns at the boundary.
    pub(crate) turn_seq: u32,
    /// The state hash at the save.
    pub(crate) state_hash: WorldStateHash,
    /// The steps of the open turn.
    pub(crate) steps: Vec<ProtocolReplayStep>,
    /// The dispatches the container leaves out, in order.
    pub(crate) staff_dispatches: Vec<StaffDispatchRecord>,
}

/// The draft part of a save file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DraftSection<'file> {
    /// The file is a bare container.
    Absent,
    /// The draft's bytes do not have the digest the file names.
    Damaged,
    /// The draft's bytes, with a matching digest.
    Whole(&'file [u8]),
}

/// A save file taken apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SaveFileParts<'file> {
    /// The draft part.
    pub(crate) draft: DraftSection<'file>,
    /// The container of `match_protocol`.
    pub(crate) container: &'file [u8],
}

/// Refuses a save file over the size limit.
///
/// # Errors
///
/// `SAVE_TOO_LARGE`.
pub(crate) fn check_save_file_size(save_file_bytes: usize) -> Result<(), BridgeError> {
    if save_file_bytes > MAX_SAVE_FILE_BYTES {
        return Err(BridgeError::new(BridgeErrorCode::SaveTooLarge));
    }
    Ok(())
}

/// Takes a save file of either form apart, before anything is decoded.
///
/// # Errors
///
/// `SAVE_TOO_LARGE` for a file over the limit; `SAVE_FORMAT_INVALID` for a file of neither form
/// or with a draft frame that is cut short or of another version.
pub(crate) fn split_save_file(save: &[u8]) -> Result<SaveFileParts<'_>, BridgeError> {
    check_save_file_size(save.len())?;
    if save.starts_with(&SAVE_CONTAINER_MAGIC) {
        return Ok(SaveFileParts {
            draft: DraftSection::Absent,
            container: save,
        });
    }
    split_draft_file(save).ok_or_else(|| BridgeError::new(BridgeErrorCode::SaveFormatInvalid))
}

/// Takes apart a save file that has a draft; `None` when its frame is not sound.
fn split_draft_file(save: &[u8]) -> Option<SaveFileParts<'_>> {
    let after_magic = save.strip_prefix(&DRAFT_FILE_MAGIC)?;
    let (version_bytes, after_version) = after_magic.split_first_chunk::<2>()?;
    if u16::from_le_bytes(*version_bytes) != DRAFT_FILE_VERSION {
        return None;
    }
    let (length_bytes, after_length) = after_version.split_first_chunk::<4>()?;
    let (named_digest, after_digest) = after_length.split_first_chunk::<32>()?;
    let draft_length = usize::try_from(u32::from_le_bytes(*length_bytes)).ok()?;
    let (draft_bytes, container) = after_digest.split_at_checked(draft_length)?;
    let draft = if Sha256::digest(draft_bytes).as_slice() == named_digest {
        DraftSection::Whole(draft_bytes)
    } else {
        DraftSection::Damaged
    };
    Some(SaveFileParts { draft, container })
}

/// Writes a save file that holds `draft` before `container`.
///
/// # Errors
///
/// `INTERNAL_ERROR` when the draft cannot be written as JSON; `SAVE_TOO_LARGE` when the draft
/// alone is over the limit.
pub(crate) fn join_save_file(draft: &TurnDraft, container: &[u8]) -> Result<Vec<u8>, BridgeError> {
    let draft_bytes =
        serde_json::to_vec(draft).map_err(|_| BridgeError::new(BridgeErrorCode::InternalError))?;
    check_save_file_size(draft_bytes.len())?;
    let draft_length = u32::try_from(draft_bytes.len())
        .map_err(|_| BridgeError::new(BridgeErrorCode::SaveTooLarge))?;
    let mut save_file = Vec::with_capacity(
        draft_bytes
            .len()
            .saturating_add(container.len())
            .saturating_add(42),
    );
    save_file.extend_from_slice(&DRAFT_FILE_MAGIC);
    save_file.extend_from_slice(&DRAFT_FILE_VERSION.to_le_bytes());
    save_file.extend_from_slice(&draft_length.to_le_bytes());
    save_file.extend_from_slice(Sha256::digest(&draft_bytes).as_slice());
    save_file.extend_from_slice(&draft_bytes);
    save_file.extend_from_slice(container);
    Ok(save_file)
}

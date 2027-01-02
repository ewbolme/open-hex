//! The save file of design §2.6.2, taken apart and put together byte by byte.

use serde_json::Value;
use sha2::{Digest, Sha256};

/// Bytes before the draft: the mark, the version, the draft's length and its digest.
pub const DRAFT_OFFSET: usize = 42;

/// Splits a save file with an open turn into its draft and the container behind it.
pub fn split_save(save: &[u8]) -> (Value, Vec<u8>) {
    assert_eq!(&save[..4], b"OHWB", "the save holds a draft");
    assert_eq!(save[4..6], 1_u16.to_le_bytes(), "format version");
    let length_bytes: [u8; 4] = save[6..10].try_into().expect("four bytes");
    let length = u32::from_le_bytes(length_bytes) as usize;
    let (draft, container) = save[DRAFT_OFFSET..].split_at(length);
    assert_eq!(save[10..DRAFT_OFFSET], Sha256::digest(draft)[..], "digest");
    let draft = serde_json::from_slice(draft).expect("the draft is JSON");
    (draft, container.to_vec())
}

/// Builds a save file from a draft and the container of its boundary.
pub fn join_save(draft: &Value, container: &[u8]) -> Vec<u8> {
    let draft = draft.to_string().into_bytes();
    let length = u32::try_from(draft.len()).expect("fixture: a short draft");
    [
        &b"OHWB"[..],
        &1_u16.to_le_bytes(),
        &length.to_le_bytes(),
        &Sha256::digest(&draft)[..],
        &draft,
        container,
    ]
    .concat()
}

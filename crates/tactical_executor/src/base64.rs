//! Pure-Rust strict RFC 4648 base64 decoder for `.openhex` archives with pre-allocation size
//! enforcement and canonical §3.5 zero-padding-bit validation (`design.md` §2.3.4 #2, §3.3).

use crate::MAX_OPENHEX_BASE64_DECODED_BYTES;
use crate::error::{TacticalError, TacticalErrorCode};

/// Maps a standard RFC 4648 base64 ASCII byte (`A-Z`, `a-z`, `0-9`, `+`, `/`) to its 6-bit value.
const fn decode_sextet(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Constructs an [`TacticalErrorCode::InvalidBase64`] error with a static non-reflecting message.
const fn invalid_base64_error() -> TacticalError {
    TacticalError::new(
        TacticalErrorCode::InvalidBase64,
        "encoded .openhex payload violates strict RFC 4648 base64 syntax",
    )
}

/// Constructs a [`TacticalErrorCode::FramingLimitExceeded`] error for oversized base64 payloads.
const fn framing_limit_error() -> TacticalError {
    TacticalError::new(
        TacticalErrorCode::FramingLimitExceeded,
        "encoded .openhex base64 payload exceeds maximum decoded archive byte cap",
    )
}

/// Decodes a strict standard RFC 4648 base64 string (enforcing §3.5 canonical zero padding bits
/// and pre-allocation [`MAX_OPENHEX_BASE64_DECODED_BYTES`] bounds) into raw archive bytes.
///
/// # Errors
///
/// Returns [`TacticalErrorCode::FramingLimitExceeded`] when the decoded length would exceed
/// [`MAX_OPENHEX_BASE64_DECODED_BYTES`], or [`TacticalErrorCode::InvalidBase64`] on invalid
/// syntax, non-standard characters, or non-zero padding bits.
pub fn decode_openhex_base64(encoded: &str) -> Result<Vec<u8>, TacticalError> {
    let encoded_bytes = encoded.as_bytes();
    let max_encoded_bytes = MAX_OPENHEX_BASE64_DECODED_BYTES.div_ceil(3) * 4;
    if encoded_bytes.len() > max_encoded_bytes {
        return Err(framing_limit_error());
    }
    if encoded_bytes.is_empty() {
        return Ok(Vec::new());
    }
    if !encoded_bytes.len().is_multiple_of(4) {
        return Err(invalid_base64_error());
    }

    let trailing_padding = match encoded_bytes.last_chunk::<2>() {
        Some([b'=', b'=']) => 2_usize,
        Some([_, b'=']) => 1_usize,
        _ => 0_usize,
    };
    let decoded_len = (encoded_bytes.len() / 4) * 3 - trailing_padding;
    if decoded_len > MAX_OPENHEX_BASE64_DECODED_BYTES {
        return Err(framing_limit_error());
    }

    let mut decoded_bytes = Vec::with_capacity(decoded_len);
    let (chunks, remainder) = encoded_bytes.as_chunks::<4>();
    if !remainder.is_empty() {
        return Err(invalid_base64_error());
    }
    let total_chunks = chunks.len();

    for (chunk_index, &[first_byte, second_byte, third_byte, fourth_byte]) in
        chunks.iter().enumerate()
    {
        let is_final_chunk = chunk_index + 1 == total_chunks;
        if !is_final_chunk || (third_byte != b'=' && fourth_byte != b'=') {
            let first_sextet = decode_sextet(first_byte).ok_or_else(invalid_base64_error)?;
            let second_sextet = decode_sextet(second_byte).ok_or_else(invalid_base64_error)?;
            let third_sextet = decode_sextet(third_byte).ok_or_else(invalid_base64_error)?;
            let fourth_sextet = decode_sextet(fourth_byte).ok_or_else(invalid_base64_error)?;
            decoded_bytes.push((first_sextet << 2) | (second_sextet >> 4));
            decoded_bytes.push((second_sextet << 4) | (third_sextet >> 2));
            decoded_bytes.push((third_sextet << 6) | fourth_sextet);
        } else if third_byte == b'=' && fourth_byte == b'=' {
            let first_sextet = decode_sextet(first_byte).ok_or_else(invalid_base64_error)?;
            let second_sextet = decode_sextet(second_byte).ok_or_else(invalid_base64_error)?;
            if (second_sextet & 0x0f) != 0 {
                return Err(invalid_base64_error());
            }
            decoded_bytes.push((first_sextet << 2) | (second_sextet >> 4));
        } else if fourth_byte == b'=' {
            let first_sextet = decode_sextet(first_byte).ok_or_else(invalid_base64_error)?;
            let second_sextet = decode_sextet(second_byte).ok_or_else(invalid_base64_error)?;
            let third_sextet = decode_sextet(third_byte).ok_or_else(invalid_base64_error)?;
            if (third_sextet & 0x03) != 0 {
                return Err(invalid_base64_error());
            }
            decoded_bytes.push((first_sextet << 2) | (second_sextet >> 4));
            decoded_bytes.push((second_sextet << 4) | (third_sextet >> 2));
        } else {
            return Err(invalid_base64_error());
        }
    }

    Ok(decoded_bytes)
}

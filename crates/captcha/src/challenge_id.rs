//! Client-supplied challenge identifier validation.

/// The exact byte length of a 128-bit URL-safe base64 challenge id without padding.
pub const ID_LEN: usize = 22;

/// Whether a string has the shape of a challenge id, so malformed keys never reach the store.
#[must_use]
pub fn is_id(key: &str) -> bool {
    key.len() == ID_LEN && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

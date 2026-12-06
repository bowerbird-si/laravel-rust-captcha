#![no_main]

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/captcha/src/challenge_id.rs"]
mod challenge_id;

fuzz_target!(|input: &str| {
    let valid = challenge_id::is_id(input);
    if valid {
        assert_eq!(input.len(), challenge_id::ID_LEN);
        assert_eq!(input.chars().count(), challenge_id::ID_LEN);
        assert!(input.is_ascii());
        assert!(
            input
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
        assert!(!input.contains([':', '/', '\\', '?', '*', '=', '+', '<', '>', '"', '\'', '&']));
        assert!(!input.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control()));
    } else {
        assert!(
            input.len() != challenge_id::ID_LEN
                || !input
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }
});

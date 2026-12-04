#![no_main]

use libfuzzer_sys::fuzz_target;

use laravel_rust_captcha::{MAX_INPUT_BYTES, normalize};

fuzz_target!(|input: &str| {
    for sensitive in [false, true] {
        let result = normalize(input, sensitive);
        assert_eq!(result.is_none(), input.len() > MAX_INPUT_BYTES || input.contains('�'));
    }
});

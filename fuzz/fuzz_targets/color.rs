#![no_main]

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/captcha/src/color.rs"]
mod color;

fuzz_target!(|input: &str| {
    let _ = color::parse(input);
});

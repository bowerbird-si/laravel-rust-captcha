#![no_main]

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/captcha/src/html.rs"]
mod html;

fuzz_target!(|input: &str| {
    let (name, value) = input.split_once('\0').unwrap_or((input, input));
    let tag = html::img_tag("/captcha", [(name, value)]);
    assert_eq!(tag.bytes().filter(|&b| b == b'<').count(), 1);
    assert_eq!(tag.bytes().filter(|&b| b == b'>').count(), 1);
    if html::safe_attribute(name) {
        assert!(name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
        assert_eq!(
            tag.bytes().filter(|&b| b == b'"').count(),
            if name == "alt" { 4 } else { 6 }
        );
    } else {
        assert_eq!(tag, "<img src=\"/captcha\" alt=\"captcha\">");
    }
});

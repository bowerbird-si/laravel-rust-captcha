#![no_main]

use libfuzzer_sys::fuzz_target;

use laravel_rust_captcha::CaptchaConfig;

fuzz_target!(|input: &str| {
    if let Ok(config) = CaptchaConfig::from_php_json(input) {
        let _ = config.validate();
    }
});

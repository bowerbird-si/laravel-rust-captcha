# Fuzzing

The four `cargo-fuzz` targets are in `fuzz/`, outside the package workspace and crate archive.
They cover verifier normalization, Intervention Image colour parsing, the PHP configuration importer
and the image attribute filter.

Run each target from the repository root with AddressSanitizer and the default debug assertions.

```sh
cargo +nightly fuzz run normalize -- -max_total_time=300
cargo +nightly fuzz run color -- -max_total_time=300
cargo +nightly fuzz run php_config -- -max_total_time=300
cargo +nightly fuzz run img_attributes -- -max_total_time=300
```

## 4 December 2026 run

Linux x86_64, rustc 1.102.0-nightly (5f4effd57), cargo-fuzz 0.13.2, AddressSanitizer.
The timed runs used the final parser and filter code. The PHP configuration corpus started with
both pinned PHP export fixtures. The colour and HTML corpora included valid and rejected syntax.

| Target | Duration | Executions | Result |
| --- | ---: | ---: | --- |
| `normalize` | 301 s | 3,509,020 | No crash or sanitizer finding |
| `color` | 301 s | 17,193,062 | No crash or sanitizer finding |
| `php_config` | 301 s | 2,077,728 | No crash or sanitizer finding |
| `img_attributes` | 301 s | 5,274,882 | No crash or sanitizer finding |

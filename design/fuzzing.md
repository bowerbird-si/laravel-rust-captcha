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

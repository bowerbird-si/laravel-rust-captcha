# Fuzzing

The five `cargo-fuzz` targets are in `fuzz/`, outside the package workspace and crate archive.
They cover verifier normalization, Intervention Image colour parsing, the PHP configuration importer,
the image attribute filter and client-supplied challenge-key validation (`challenge::is_id`).
Reproducible seed corpora are committed under `fuzz/corpus/<target>/`.

Run each target from the repository root with AddressSanitizer and the default debug assertions.

```sh
cargo +nightly fuzz run normalize -- -max_total_time=300
cargo +nightly fuzz run color -- -max_total_time=300
cargo +nightly fuzz run php_config -- -max_total_time=300
cargo +nightly fuzz run img_attributes -- -max_total_time=300
cargo +nightly fuzz run challenge_key -- -max_total_time=300
```

## 6 December 2026 run

Linux x86_64, rustc 1.102.0-nightly (5f4effd57), cargo-fuzz 0.13.2, AddressSanitizer.
Each target ran for 10 s (`-max_total_time=10`) seeded from its committed `fuzz/corpus/<target>/`
directory (55 seed files across all five targets), followed by a `-runs=0` replay of every committed
corpus directory.

| Target | Duration | Executions | Result |
| --- | ---: | ---: | --- |
| `normalize` | 11 s | 262,608 | No crash or sanitizer finding |
| `color` | 11 s | 1,252,242 | No crash or sanitizer finding |
| `php_config` | 11 s | 146,187 | No crash or sanitizer finding |
| `img_attributes` | 11 s | 458,574 | No crash or sanitizer finding |
| `challenge_key` | 11 s | 2,068,386 | No crash or sanitizer finding |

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

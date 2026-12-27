# Changelog

## [Unreleased]

## [0.7.0] - 2026-12-27

Requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Migration from 0.6
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
laravel-rust-captcha = "0.6"
```

After:

```toml
[dependencies]
oxblade = "0.9"
laravel-rust = "0.7"
laravel-rust-captcha = "0.7"
```

## [0.6.0] - 2026-12-22

Requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install commands and requirement lines in the README and the guides name the current versions.

### Migration from 0.5

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
laravel-rust-captcha = "0.5"
```

After:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
laravel-rust-captcha = "0.6"
```

## [0.5.0] - 2026-12-17

Requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).
- Framework 0.4 compatibility: fix: migrate InputValue pattern matches to accessor methods.

### Migration from 0.4

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.6"
laravel-rust = "0.3"
laravel-rust-captcha = "0.4"
```

After:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
laravel-rust-captcha = "0.5"
```


## [0.4.0] - 2026-12-11

### Changed

- **Breaking:** the Laravel integration requires `laravel-rust` 0.3 instead of 0.2.
  The optional Blade integration requires `oxblade` and `oxblade-laravel` 0.6 instead of 0.3.

### Migration from 0.3

Before:

```toml
laravel-rust = { version = "0.2", default-features = false }
laravel-rust-captcha = { version = "0.3", features = ["oxblade"] }
oxblade-laravel = ">=0.3.4, <0.4"
```

After:

```toml
laravel-rust = { version = "0.3", default-features = false }
laravel-rust-captcha = { version = "0.4", features = ["oxblade"] }
oxblade-laravel = "0.6"
```

If you do not use Blade, leave out the `oxblade` feature and `oxblade-laravel`
dependency. Update any direct `oxblade` dependency to `0.6` as well.

## [0.3.0] - 2026-12-07

### Added

- `Captcha::fail_closed_when_disabled()` for shared bot-protection rules that must reject submissions
  when `CAPTCHA_DISABLE=true`. Plain session and keyed rules still pass when disabled.

### Documentation

- Add a [cookbook recipe](docs/cookbook.md#switch-bot-protection-providers-without-changing-the-form)
  for choosing a bot-protection provider without changing the form field.

## [0.2.1] - 2026-12-06

### Added

- Optional `oxblade` feature with `captcha_src`, `captcha_img`, `captcha_field`, and
  `<x-captcha />` in Blade views. See [Forms](docs/forms.md) for setup. Default features
  are unchanged.

### Fixed

- Reject invalid Blade profile names with a render error before building an image URL.
- Fail closed if verifier data cannot be encoded, without changing how valid challenges are verified.

### Documentation

- Expand [Troubleshooting](docs/troubleshooting.md) for the 64 MiB decoded background limit,
  SQLite file isolation, and quota resets caused by early cache eviction.

## [0.2.0] - 2026-12-06

### Security

- **Breaking:** Boot now rejects previously valid background sets that exceed 64 MiB of retained
  RGBA8 pixels across global and profile assets.
- Reject hard links to the application's SQLite database on Unix when checking the captcha store.
- Fail boot on Unix if the SQLite file identities needed for that check cannot be read.
- Document that early cache eviction can reset image and wrong-answer quotas. Retain the quota
  counters until the end of their clock-minute windows.

### Migration from 0.1

If the new cap stops your app at boot, resize or remove custom backgrounds until all loaded
backgrounds fit within 64 MiB. Add up `width × height × 4` bytes per loaded image, including
both global and profile backgrounds. Profiles that inherit global backgrounds share the same
images, so count those images once.

Before: five 2048 × 2048 backgrounds use 80 MiB of decoded pixels. After: resize all five to
1536 × 1536 to use 45 MiB, leaving 19 MiB for any other loaded backgrounds.

## [0.1.0] - 2026-12-04

First release, as an alpha: the API may still change before 1.0.

### Added

- A Rust port of mews/captcha 3.5.1 for Laravel for Rust: every PHP ability is covered by a test or listed
  as a deliberate difference in `parity.toml` (54 covered, 33 different).
- Profiles with every PHP key (`length`, sizes, `math`, `expire`, lines, angle, backgrounds, colours,
  `contrast`, `sharpen`, `blur`, `invert`, `sensitive`, padding and margin), the five shipped profiles,
  and `CaptchaConfig::from_php_json` for a PHP config export.
- The image route `GET /captcha/{profile?}` and the keyed JSON route `GET /captcha/api/{profile?}`.
- The `Captcha` validation rule in session and keyed mode, the `CaptchaManager` service, the helpers
  `src`, `img`, `issue`, `check` and `check_keyed`, and the MiniJinja functions `captcha_src`,
  `captcha_img` and `captcha_field`.
- Unicode answers are measured after case mapping, at boot and when generated.
- Colours as PHP's Intervention Image reads them: hex, `rgb()`, `hsl()` and named colours.
- A renderer that follows PHP's GD drawing: filters match GD within one channel unit and glyph bounds
  within two pixels, checked against fixtures from the real package.
- The PHP package's fonts and backgrounds, bundled with their licences (feature `bundled-assets`).
- Test helpers: `testing::fix_answers`, `seed` and `seed_keyed`.

### Setup

- Register `CaptchaServiceProvider`, and call `CaptchaServiceProvider::configure_input` in
  `with_middleware`, so the answer and key fields keep their raw values.
- In production, point `CAPTCHA_STORE` at a shared store and set `CAPTCHA_TRUST_STORE=true` once its
  backend is verified. Laravel for Rust 0.2 can't tell the package which implementation backs a store
  (laravel/rust-framework#869).

### Security

- Each challenge has a random id; answers are verified with a keyed HMAC and never stored, logged,
  flashed as old input or sent.
- At most one pass per challenge under concurrent submissions, with every comparison counted, tested on
  memory, SQLite, PostgreSQL and Redis.
- Image requests and wrong answers are limited per client per clock minute, counted on the challenge store.
  Math profiles allow one to three attempts.
- Store operations run outside the caller's database transaction and fail closed. Production refuses
  stores that can't give one authority: `discard`, failover, process-local, replicated or unverified
  database stores, and untrusted custom drivers.
- `captcha_img` keeps only inert attributes. Input parsers were fuzzed; see `design/fuzzing.md`.

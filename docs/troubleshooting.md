# Troubleshooting

Look up `Error` HTTP status mappings, `Verdict` outcomes and solutions for common boot, normalizer, store, SQLite and validation problems.

## Error reference (`laravel_rust_captcha::Error`)

`Error::into_http()` maps failures from image and API endpoints to HTTP status codes:

| Variant | HTTP status | When it happens | Fix |
| --- | --- | --- | --- |
| `Error::UnknownProfile(name)` | `404` | URL or helper requests a profile not present in `CaptchaConfig.profiles` | Register the profile in `with_config` or use a shipped profile (`default`, `flat`, `mini`, `inverse`, `math`) |
| `Error::TooManyImages` | `429` | Client IP exceeded `CAPTCHA_THROTTLE` image issuances per clock minute | Respect rate limits or adjust `CAPTCHA_THROTTLE` (must be positive) |
| `Error::Busy` / `Error::Timeout(_)` | `503` | All renderer slots busy for 1s, or cache check exceeded the 2s deadline | Raise `CAPTCHA_MAX_RENDERS`, reduce image size/blur, or check Redis/database latency |
| `Error::NoSession` | `500` | Session captcha image or check called outside session middleware | Serve session routes under `routes.web(...)` or switch to `Captcha::keyed()` |
| `Error::Store(_)` | `500` | Cache/store read or write failed | Verify `CAPTCHA_STORE` connectivity and permissions |
| `Error::Background(_)` | `500` | The async store task was refused or dropped before it finished | Check that the Tokio runtime is still running and that the store is reachable |
| `Error::Config(_)` | `500` | A profile is out of bounds or the alphabet is invalid (wraps `ConfigError`) | Fix the profile or alphabet named in the `ConfigError` message |
| `Error::Render(_)` / `Error::Random(_)` | `500` | A custom font or background failed to load, drawing failed, or the OS gave no randomness | Verify `Assets` paths or enable the default `bundled-assets` feature |

Boot failures, such as an untrusted store or a normalizer that would change captcha fields, are not `Error` values. The provider stops boot with a `500` HTTP error that names the problem. See the symptoms below.

## `Verdict` reference

| `Verdict` | Meaning | Recommended UI action |
| --- | --- | --- |
| `Verdict::Passed` | Answer verified and challenge consumed atomically | Proceed with request |
| `Verdict::Wrong { remaining: Some(n) }` (`n > 0`) | Wrong answer; `n` attempts left on the same challenge | Show error, allow retry |
| `Verdict::Wrong { remaining: Some(0) }` | Wrong answer just spent the final attempt | Show error and load a fresh challenge |
| `Verdict::Wrong { remaining: None }` | Wrong answer on an `Attempts::Unlimited` profile | Show error, allow retry |
| `Verdict::Expired` | Challenge exceeded its `expire` deadline | Load a fresh challenge |
| `Verdict::Missing` | No live challenge found (never issued, evicted, or already consumed) | Load a fresh challenge; do not treat `Missing` as proof no challenge was ever issued |
| `Verdict::ProfileMismatch` | Keyed challenge was issued for a different profile than the one checked | Ensure the form submits against the same profile used to issue the key |
| `Verdict::Exhausted` | Challenge had already used all attempts | Load a fresh challenge |
| `Verdict::Throttled` | The client IP hit `CAPTCHA_FAILURE_LIMIT` failed checks for this profile in the current clock minute | Show rate-limit message |

## Common symptoms and fixes

### App refuses to boot in production with an untrusted cache store error

- **Cause:** Every non-memory production backend (including Redis and database caches) requires explicit operator confirmation via `CAPTCHA_TRUST_STORE=true` that the store provides atomic `add`, `increment`, `decrement` and `forget` (returning whether a live entry was removed). Production `memory` stores require `CAPTCHA_SINGLE_PROCESS=true`; `discard` and `failover` stores are always rejected. A production `database` store also fails to boot when the crate is built without its `database` feature.
- **Fix:** Verify your store meets the atomicity requirements in [Deployment](deployment.md), then set `CAPTCHA_TRUST_STORE=true` (or `CAPTCHA_SINGLE_PROCESS=true` for single-process `memory`). For a database store, enable the `database` feature (or `database-sqlite`).

### Boot fails with a middleware normalizer error

- **Cause:** `CaptchaServiceProvider` checks at boot that `TrimStrings` and `ConvertEmptyStringsToNull` do not mutate captcha answer or key fields.
- **Fix:** Call `CaptchaServiceProvider::configure_input(middleware, config, &[])` inside your **final** `with_middleware` callback, passing any renamed or nested fields (including `.key_field(...)` overrides) in the extra slice.

### `"math"` profile draws normal letters instead of an arithmetic problem

- **Cause:** Following `mews/captcha` 3.5.1, the shipped `"math"` profile sets `length = 9`, `width = 120`, `height = 36` and `math = false`. The profile name alone does not enable arithmetic mode.
- **Fix:** Set `profile.math = true` explicitly (and keep `attempts` between `1` and `3`, which arithmetic mode requires).

### A second attempt with the right answer fails after one typo

- **Cause:** Default profiles allow **one** attempt (`Attempts::Limited(1)`). The first wrong answer spends the challenge, so retrying the same image always fails.
- **Fix:** Refresh the captcha image/key after every failed submission, or raise `profile.attempts = Attempts::Limited(3)` if you intentionally allow retries on the same image.

### Setting `CAPTCHA_DISABLE=true` still fails direct `check`, `check_keyed` or `CaptchaManager::check` calls

- **Cause:** `CAPTCHA_DISABLE=true` omits the HTTP routes and makes plain `Captcha::session()` / `Captcha::keyed()` validation rules pass. It does **not** disable the free functions `laravel_rust_captcha::check` and `check_keyed`, or direct `CaptchaManager` checks. Boot still constructs the manager and validates the store.
- **Fix:** Validate through `Captcha` rules (or guard direct checks with `manager.config().disable`), and use `testing::seed` / `testing::fix_answers` in tests instead of disabling captchas.

### `CAPTCHA_DISABLE=true` rejects submissions with a 422 validation error

- **Cause:** The validation rule opts in to `.fail_closed_when_disabled()`. When `CAPTCHA_DISABLE=true`, the rule logs `captcha validation rejected because CAPTCHA_DISABLE is true` and rejects every submission (including blank or missing fields) without touching the session or store.
- **Fix:** Leave `CAPTCHA_DISABLE` unset or `false` when the image provider is selected, and use `testing::fix_answers` or `testing::seed` in tests instead of disabling captchas. If you want `CAPTCHA_DISABLE=true` to bypass validation in a single-provider app, omit `.fail_closed_when_disabled()`. See [Validation](validation.md#reject-submissions-when-captcha-is-disabled) and the [shared bot-protection recipe](cookbook.md#switch-bot-protection-providers-without-changing-the-form).

### Debug logs warn that a captcha field is unregistered

- **Symptom:** In debug mode (`APP_DEBUG=true`), validation logs `captcha field is unregistered; add it to CAPTCHA_ANSWER_FIELDS` (or the matching key-field warning).
- **Cause:** A form validates a renamed or shared field such as `challenge` (or a custom `.key_field(...)`) that is not listed in `CAPTCHA_ANSWER_FIELDS` / `CAPTCHA_KEY_FIELD`, so normalizers and Laravel's old-input filter may trim or flash it.
- **Fix:** Add the field name to `CAPTCHA_ANSWER_FIELDS` (for example `CAPTCHA_ANSWER_FIELDS=challenge`), call `CaptchaServiceProvider::configure_input` in your final `with_middleware` callback, and also list the field in `errors.dont_flash([...])` if a hosted provider shares the same field when captcha is not registered. See [Deployment](deployment.md#input-middleware).

### Boot fails with "uses a database connection with read replicas" or "must use a separate SQLite file"

- **Symptom:** In production, a database captcha store fails to boot with `the captcha store … uses a database connection with read replicas`, `the captcha store … uses the application's SQLite connection`, `the captcha store must use a separate SQLite file`, a Unix hard-link rejection, or an error reading SQLite file metadata. The separate-file error also covers an in-memory SQLite database.
- **Cause:** Captcha cache writes run outside the caller's database transaction. They need a writer-only connection and, for SQLite, a distinct file separate from the application's database, so a rollback cannot undo a consumed challenge. On Unix, boot checks file identity to reject hard links to the application database and fails closed if metadata cannot be read.
- **Fix:** Enable the `database-sqlite` feature (or `database` plus your driver), point `CAPTCHA_STORE` at a dedicated writer-only connection on its own SQLite file (not a symlink or hard link to the app database) with readable permissions, and see [Deployment](deployment.md#the-challenge-store).

### Boot fails because loaded custom backgrounds exceed 64 MiB

- **Cause:** Boot caps total retained decoded RGBA8 pixels across all loaded global and profile backgrounds at **64 MiB** (`width × height × 4` bytes per unique loaded image; profiles that inherit global backgrounds share those images and are counted once). Individual asset files are also capped at 8 MiB each and 32 MiB total on disk.
- **Fix:** Resize or remove custom backgrounds until the decoded pixel total fits within 64 MiB. For example, five 2048 × 2048 backgrounds decode to 80 MiB, while resizing all five to 1536 × 1536 reduces them to 45 MiB (leaving 19 MiB for additional backgrounds). See [Configuration](configuration.md#characters-fonts-and-backgrounds).

### Image or wrong-answer quotas reset before the clock minute ends

- **Cause:** Both `CAPTCHA_THROTTLE` and `CAPTCHA_FAILURE_LIMIT` store counters in the challenge cache for the current clock-minute window. Evicting live keys early (for example under an LRU cache memory cap), flushing the store, or deleting captcha keys starts a fresh count in the same window.
- **Fix:** Size the shared store so live quota counters are never evicted before their clock-minute window expires, avoid flushing the captcha store during operation, and synchronize clocks across application instances. See [Deployment](deployment.md#limits).

### Blade captcha helper or `<x-captcha />` fails with a render error

- **Cause:** With the `oxblade` feature enabled, `captcha_src`, `captcha_img`, `captcha_field`, and `<x-captcha />` fail closed on invalid template inputs:
  - Profile names must be non-empty and contain only ASCII letters, digits, hyphens, and underscores (empty strings, slashes, spaces, or non-ASCII characters return a render error).
  - Passing both `profile` and `config` to `<x-captcha />` fails with `use either profile or config on <x-captcha>, not both`.
  - Non-scalar attribute values on `<x-captcha />` fail with `captcha image attributes must be scalar text`, and `captcha_field(challenge)` requires a challenge object from `captcha::issue` with both `img` and `key`.
- **Fix:** Pass one valid profile name (`profile="flat"` or `config="flat"`, never both), pass plain scalar text for HTML attributes (unsafe attributes such as `src`, `on*`, `style`, and `srcset` are stripped automatically), and pass the challenge returned by `laravel_rust_captcha::issue(...)` to `captcha_field`. See [Forms and views](forms.md#blade-views).

## Next steps

- Review production store checklists in [Deployment](deployment.md).
- Inspect security guarantees in [Security design](security.md).

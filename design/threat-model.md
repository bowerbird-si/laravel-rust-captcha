# Captcha threat model

## Trust boundaries

Browsers and API clients can replay identifiers, submit arbitrary answers and force many requests in
parallel. The application key, settings and challenge store are server-side assets. An image exposes
the drawn challenge to the client and is susceptible to OCR and human solving services. Pair captcha
with application throttling and offer an accessible alternative.

## Controls

- **Offline guessing and disclosure.** Generate answers and opaque challenge identifiers with the OS
  random generator. Keep a challenge-bound HMAC verifier and compare in constant time. Redact answer
  text from debug output. Exclude configured answer and key fields from old input and from the
  middleware that trims or converts strings. Apply the 256-byte limit before answer normalization.
- **Replay and cross-profile use.** Bind each challenge to its mode and profile. In session mode the
  store identifies the current challenge and the session holds a marker. A successful answer removes
  the live record atomically before its deadline. Limited profiles count an attempt before comparing.
  Math profiles allow at most three attempts against 29 possible sums.
- **Store integrity.** Route reads and writes to one authoritative store outside the caller's
  transaction. Refuse failover and discard stores. Production requires explicit trust for shared
  stores, a checked writer-only connection for database stores, and explicit single-process mode for
  memory. Compare canonical paths at boot to detect SQLite aliases. On Unix, also compare device
  and inode to detect hard links, and refuse to boot if the required metadata is unreadable.
  Store faults and deadline expiry fail the check.
  For standalone Redis, Laravel's redis-rs `ConnectionManager` retries connecting up to three
  times and returns a dropped command's error without replaying it. A lost reply to a claim
  (`forget`) or refund (`decrement`) fails the check closed. The reservation is marked returned
  before the decrement, so it is never refunded twice.
  [Laravel Redis connection setup](https://github.com/laravel/rust-framework/blob/9d3d535fdf1b9b3a15ec7de65dffc001a37581f1/crates/redis/src/redis/connection.rs#L573-L606).
- **Quota integrity.** Keep both counters on the challenge store. A fixed window admits at most N
  images per client and N wrong answers per client and profile per clock minute if the store keeps
  the counters until the window ends. Eviction or deletion during a window can restart its count.
  Reserve before reading even the session pointer. Return each reservation at most once. Keep it on a wrong answer
  or an uncertain outcome at or after the attempt increment. A refund error after a pass fails the
  check with the record consumed. A single two-second deadline covers the check.
- **Resource exhaustion and output injection.** Bound retention, render concurrency and render wait
  time. Limit assets to 32 MiB of input across all profiles, with decoder limits of 4096 × 4096
  and 64 MiB per image. Limit retained background pixels to 64 MiB of RGBA8 data across all
  profiles. Escape attribute values and allow only the named presentation and accessibility
  attributes on generated images. The Blade helper and component reuse the same image attribute
  sanitizer as MiniJinja and the Rust API, including its ban on overriding `src`. Blade validates
  dynamic profiles against the config name grammar before inserting them into image URLs. Blade
  `Value::Html` and `AttributeValue::Html` are treated as plain text and escaped again. Only
  markup assembled by captcha is returned as trusted HTML. Send image responses with
  `Cache-Control: no-store`.

## Release evidence

The test suite exercises concurrent submissions, refresh races, expiry and eviction, transaction
rollback, store faults, throttling, input redaction and rendering saturation. See
[Fuzzing](fuzzing.md) for the parser and HTML filter runs. A maintainer reviews the release candidate.

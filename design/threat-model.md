# Captcha threat model

This is the design for the Rust port. The crate is in development. The challenge, rendering and framework controls below need implementation and verification before release.

## Trust boundaries

Browsers and API clients can replay identifiers, submit arbitrary answers and force many requests in parallel. The application key, settings and challenge store are server-side assets. An image necessarily exposes the drawn challenge to the client and is susceptible to OCR and human solving services. Pair captcha with application throttling and offer an accessible alternative.

## Planned controls

- **Offline guessing and disclosure.** Generate answers and opaque challenge identifiers with the OS random generator. Keep a challenge-bound HMAC verifier on the server and compare in constant time. Keep plaintext answers and submitted key fields out of logs and flashed form input. Send image responses with `Cache-Control: no-store`.
- **Replay and cross-profile use.** Bind each challenge to its mode and profile. In session mode the store identifies the current challenge and the session is a marker. A successful answer must remove the live record atomically before its deadline. Count every comparison against the attempt limit when configured. Treat missing records, store faults and timeouts as failure.
- **Store integrity.** Route reads and writes to one authoritative store across app instances, outside the caller's transaction. Reject failover stores, require a separate SQLite file and bound store waits. An attacker must be unable to restore spent attempts through a transaction rollback or an old cookie.
- **Resource exhaustion and output injection.** Bound issuance, wrong answers, input size, retention, render concurrency and render wait time. Validate asset sizes and profile ranges at startup. Escape image attributes and reject unsafe names.

## Release evidence

Exercise concurrent final submissions, refresh races, expired and evicted records, rollback, store faults, throttling and rendering saturation. Run verifier vectors on the supported backends, fuzz parsers that accept untrusted input and have a human maintainer review the release candidate.

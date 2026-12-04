# Changelog

## Unreleased

- Repository, crate skeleton and CI.
- Adopted the package kit and marked verifier design vectors in the PHP fixture manifest.
- **Breaking:** Configure captcha input exceptions in the application's `with_middleware` callback.
  Production non-memory stores now require `CAPTCHA_TRUST_STORE=true`.
- Check generated answer lengths after Unicode case mapping.

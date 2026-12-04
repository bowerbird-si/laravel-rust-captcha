# Contributing to laravel-rust-captcha

Thank you for helping. The general guide is the organisation's
[CONTRIBUTING.md](https://github.com/bowerbird-si/package-kit/blob/438004bc3f8ab3e1395499a4501f2eafda99d001/CONTRIBUTING.md), and the rules
are the [package standards](https://github.com/bowerbird-si/package-kit/blob/438004bc3f8ab3e1395499a4501f2eafda99d001/STANDARDS.md). This
page adds what is specific to this package.

## Run the checks

```sh
scripts/kit ci          # everything CI runs
scripts/kit ci --list   # the steps; run one with scripts/kit ci <step>
```

You need git, Python 3.11 or newer and Rust (with rustup).

## Change behaviour

This package follows mews/captcha, and PHP is the oracle:

1. Add a case to `conformance/cases/` that shows PHP's behaviour.
2. Regenerate the fixtures: `scripts/kit parity regenerate` (needs Docker for the pinned PHP image).
3. Make the Rust change and its tests; mark the ability in `parity.toml`.

Never edit generated fixtures by hand. See [conformance/README.md](conformance/README.md).

## Commits and pull requests

Conventional Commits (`fix: …`, `feat(config): …`, `feat!: …` for a breaking change). Describe what you
changed and how you tested it. A breaking change also adds a **Breaking:** line to `CHANGELOG.md`.

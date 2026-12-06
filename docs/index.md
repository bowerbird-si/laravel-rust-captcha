# laravel-rust-captcha

A self-hosted image captcha for Laravel for Rust, ported from [mews/captcha](https://github.com/mewebstudio/captcha) 3.5.1 across 44 PHP-generated fixtures.

Challenges are rendered and verified on your own server using keyed HMAC-SHA256 verifiers and atomic single-pass store consumption, so nothing is sent to third-party captcha services.

## Start

| If you want to… | Read |
| --- | --- |
| Install the crate, register the provider and protect your first form | [Getting started](getting-started.md) |

## Guides

| If you want to… | Read |
| --- | --- |
| Configure profiles, fonts, backgrounds, deadlines, attempts and PHP JSON import | [Configuration](configuration.md) |
| Put a session captcha in a MiniJinja or Blade form | [Forms and views](forms.md) |
| Issue and validate keyed challenges for Inertia, SPAs, APIs and multi-tab forms | [Keyed challenges](keyed.md) |
| Validate answers with `Captcha::session()` / `Captcha::keyed()`, `fail_closed_when_disabled()` and custom messages | [Validation](validation.md) |
| Test forms using `testing::fix_answers`, `seed` and `seed_keyed` | [Testing](testing.md) |

## Cookbook

| If you want to… | Read |
| --- | --- |
| Copy tested recipes for contact forms, switching bot-protection providers, keyed APIs, server-rendered keyed views, custom PNG profiles, direct `Verdict` checks and tests | [Cookbook](cookbook.md) |

## Operations and security

| If you want to… | Read |
| --- | --- |
| Configure production stores, SQLite separation, transactions and rate limits | [Deployment](deployment.md) |
| Understand HMAC verifiers, atomic consumption and threat boundaries | [Security design](security.md) |
| Look up `Error` HTTP mappings, `Verdict` variants and fixes for common boot or validation problems | [Troubleshooting](troubleshooting.md) |

## Migrating

| If you want to… | Read |
| --- | --- |
| Move an application from PHP `mews/captcha` to Laravel for Rust | [Migrating from PHP](migrating-from-php.md) |

Community package, not affiliated with Laravel.

# Deployment

## The challenge store

Challenges live in a cache store (`CAPTCHA_STORE`, or the default store). Every process that serves your
app must see the same store, or an answer can be checked against a process that never issued it, and
"one pass per challenge" can't hold.

| Store | In production |
| --- | --- |
| `redis` | Recommended. |
| `database` (Postgres, MySQL) | Enable the captcha crate's `database` feature and use a writer-only connection. Checks use another pooled connection, outside your transaction. |
| `database` (SQLite) | Enable `database` if the app already enables Laravel's SQLite driver, or use `database-sqlite` to enable both. Give the captcha store a separate file. Boot compares the effective filenames, including across connection aliases. |
| Custom | Requires `CAPTCHA_TRUST_STORE=true`. The driver must provide atomic `add`, `increment`, `decrement` and `forget`. `forget` must report whether it removed a live value. |
| `memory` | Refused, unless `CAPTCHA_SINGLE_PROCESS=true`: each process has its own memory. |
| `failover` | Refused: it can answer different operations from different stores. |
| `discard` | Refused: it keeps nothing, so every check would fail. |

The app stops at boot with an explanation when the store is refused.

## Transactions

The captcha's reads and writes never join a database transaction you have open. A check inside a
transaction that rolls back still counts the attempt, so a failing form can't hand out free guesses.

## Limits

| Limit | Default | Setting |
| --- | --- | --- |
| Images per client per clock minute (both routes and `issue`) | 30 | `CAPTCHA_THROTTLE` |
| Wrong answers per client and profile per clock minute | 10 | `CAPTCHA_FAILURE_LIMIT` |
| Images drawn at once | CPU count | `CAPTCHA_MAX_RENDERS` |
| Wait for a free renderer | 1 second, then 503 | |
| Wait for the entire check | 2 seconds, then the check fails closed | |

Both limits use the challenge store. Each fixed window admits at most N image requests per client
per clock minute across profiles, and at most N wrong answers per client and profile per clock
minute. Keep clocks synchronized across application processes that share the store.

## Caching and proxies

Both routes send `Cache-Control: no-store`. Don't cache them in a CDN: every request must reach the app
to issue a new challenge.

## Key rotation

Answers are checked against the current `APP_KEY` and every key in `APP_PREVIOUS_KEYS`, so rotating the
key doesn't break challenges that are open.

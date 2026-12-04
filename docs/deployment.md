# Deployment

## The challenge store

Challenges live in a cache store (`CAPTCHA_STORE`, or the default store). Every process that serves your
app must see the same store, or an answer can be checked against a process that never issued it, and
"one pass per challenge" can't hold.

| Store | In production |
| --- | --- |
| `redis` | Recommended. |
| `database` (Postgres, MySQL) | Fine. Checks use another pooled connection, outside your transaction. |
| `database` (SQLite) | Give the captcha store its own SQLite file (a store whose `connection` names a separate database). On the app's own file, a check inside an open write transaction would wait for that transaction and fail after 2 seconds. |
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
| Images per client per minute (both routes and `issue`) | 30 | `CAPTCHA_THROTTLE` |
| Wrong answers per client and profile per minute | 10 | `CAPTCHA_FAILURE_LIMIT` |
| Images drawn at once | CPU count | `CAPTCHA_MAX_RENDERS` |
| Wait for a free renderer | 1 second, then 503 | |
| Wait for the store | 2 seconds, then the check fails closed | |

The image and failure limits use the framework's default cache store. If that is `memory` in production,
the limits count per process; the app logs a warning at boot.

## Caching and proxies

Both routes send `Cache-Control: no-store`. Don't cache them in a CDN: every request must reach the app
to issue a new challenge.

## Key rotation

Answers are checked against the current `APP_KEY` and every key in `APP_PREVIOUS_KEYS`, so rotating the
key doesn't break challenges that are open.

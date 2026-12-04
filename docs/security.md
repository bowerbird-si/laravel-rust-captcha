# Security design

This page explains how challenges are kept safe. The design is shared with the Go port of the same
package.

## What is stored

Each image is a challenge with a random 128-bit id. The store keeps a record with the id, its mode
(session or keyed), its profile, a deadline, the attempt limit, and a verifier. The verifier is an
HMAC-SHA256 of the id, profile and normalized answer, under a key derived from `APP_KEY`. The answer
itself is never stored, logged, flashed or sent.

## One pass per challenge

1. Issuing writes the attempt counter, then the record.
2. A check reads the record and its deadline.
3. It counts the attempt (an atomic increment) before comparing, so every comparison counts.
4. Over the limit, it stops without touching the record.
5. A correct answer passes only if this check is the one that removes the live record. Two simultaneous
   correct submissions can't both pass.

Store failures and timeouts fail the check; they never pass it.

## Sessions

The session only marks which challenge it last saw. The store keeps the current challenge per session
(by a hash of the session id) and profile, and both must agree. An old copy of a session cookie can't
bring back an earlier image.

## Limits

Images per client, wrong answers per client and profile, renders at once, image sizes, and the time a
check may wait are all bounded. See [Deployment](deployment.md).

## What a captcha can't do

An image captcha slows automated submissions down. It doesn't stop a determined attacker with OCR. Pair
it with rate limits on the form itself, and offer people who can't read the image another way in.

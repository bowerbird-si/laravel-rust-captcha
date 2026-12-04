#!/usr/bin/env bash
# Regenerates conformance/fixtures (and conformance/samples) from mews/captcha itself.
# Needs PHP 8.5 with gd and mbstring, and Composer. Takes a few minutes (bcrypt per image).
set -euo pipefail
cd "$(dirname "$0")/php"
composer install --no-interaction --no-progress --quiet
vendor/bin/phpunit --do-not-cache-result

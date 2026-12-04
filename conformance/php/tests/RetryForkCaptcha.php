<?php

declare(strict_types=1);

namespace Conformance;

use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Crypt;
use Mews\Captcha\Captcha;

/**
 * A common fork of mews/captcha, written from its behaviour: the session check forgets the cache entry and
 * ignores whether it existed, so a wrong answer leaves the challenge open and the deadline has no effect.
 * The API check is unchanged and still pulls the expiring cache entry.
 */
final class RetryForkCaptcha extends Captcha
{
    public function check(string $value): bool
    {
        if (! $this->session->has('captcha')) {
            return false;
        }
        $key = $this->session->get('captcha.key');
        $sensitive = $this->session->get('captcha.sensitive');
        $encrypt = $this->session->get('captcha.encrypt');
        Cache::forget($this->get_cache_key($key));
        if (! $sensitive) {
            $value = $this->str->lower($value);
        }
        if ($encrypt) {
            $key = Crypt::decrypt($key);
        }
        $check = $this->hasher->check($value, $key);
        if ($check) {
            $this->session->remove('captcha');
        }

        return $check;
    }
}

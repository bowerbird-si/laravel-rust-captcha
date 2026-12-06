# Validation

Validate session or keyed captcha answers with the `Captcha` rule, customize failure messages, or inspect `Verdict` outcomes directly in Rust.

## The rule

```rust
use laravel_rust_captcha::Captcha;

#[validate(required, Captcha::session())]                 // PHP: 'required|captcha'
#[validate(required, Captcha::session().profile("contact"))]
#[validate(required, Captcha::keyed().profile("math"))]   // PHP: 'required|captcha_api:'.$key.',math'
#[validate(required, Captcha::keyed().key_field("key"))]
```

- Without `profile`, the profile is `default`. A challenge issued for another profile fails, so an
  easier profile can't pass a stricter form. In PHP any challenge passed any form.
- The rule is implicit: a missing or blank answer fails even without `required`. In PHP the rule
  passed an empty field unless `required` came first.
- Session mode needs the route in the `web` middleware group. Without a session, the request fails
  with an error instead of a wrong-answer message.
- With `CAPTCHA_DISABLE=true`, plain `Captcha::session()` and `Captcha::keyed()` pass, as in PHP.

## Reject submissions when captcha is disabled

Use `.fail_closed_when_disabled()` on either rule when captcha is selected by a
[shared bot-protection setting](cookbook.md#switch-bot-protection-providers-without-changing-the-form).
With `CAPTCHA_DISABLE=true` the rule logs a warning and rejects the field, even when the answer is
blank or missing. This does not read the session or check the store. When the custom rule runs, it
uses the standard wrong-answer message or your `.message(...)` override (non-string JSON values on a
typed `Option<String>` field still fail closed with Laravel's decoding error before custom rules
run). With captcha enabled, validation is unchanged.

This option only affects the rule. It does not register captcha routes when disabled or change direct
verification calls.

## Messages

The default message is "The :attribute is incorrect.". PHP showed the raw key `validation.captcha`.
Give `required` its own message to tell a missing answer from a wrong one:

```rust
#[validate(
    required.message("Please enter the security code."),
    Captcha::session().profile("contact").message("The security code is incorrect."),
    label = "security code"
)]
captcha: String,
```

## Checking by hand

```rust
use laravel_rust_captcha::{Verdict, check, check_keyed};

match check(&request, "contact", &answer).await? {
    Verdict::Passed => {}
    Verdict::Wrong { remaining } => { /* remaining: attempts left, None when unlimited */ }
    Verdict::Expired | Verdict::Missing | Verdict::Exhausted | Verdict::Throttled | _ => {}
}
let verdict = check_keyed(request.ip(), &key, "math", &answer).await?;
```

| Verdict | Meaning |
| --- | --- |
| `Passed` | Correct. This check used the challenge up; no other check can pass it. |
| `Wrong { remaining }` | Wrong. `Some(0)` means the challenge is spent. |
| `Expired` | Past the deadline. |
| `Missing` | No open challenge: never issued, used, replaced by a newer image, or gone after its deadline. |
| `ProfileMismatch` | A keyed challenge of another profile. It is not used up. |
| `Exhausted` | The attempt limit was reached before this check. |
| `Throttled` | Too many wrong answers from this client for this profile in the last minute. |

An error (`Err`) means the store failed or timed out. The check fails closed: it never passes on an
error. PHP's `captcha_check` and `captcha_api_check` returned `true` or `false`; `verdict.passed()`
gives the same.

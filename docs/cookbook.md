# Cookbook

Tested recipes for session contact forms, keyed APIs, server-rendered keyed views, PNG and math profiles, direct `Verdict` handling and deterministic tests.

Each recipe is compiled and run in `crates/captcha/tests/cookbook.rs`.

## Protect a session contact form with a custom profile

Register `CaptchaServiceProvider`, preserve captcha fields through string normalizers with `configure_input`, define a `"contact"` profile in `with_config`, and validate with `Captcha::session().profile("contact")`.

```rust
use laravel::Application;
use laravel::validation::{Rules, ValidatesRequest};
use laravel_rust_captcha::{
    Attempts, Captcha, CaptchaConfig, CaptchaServiceProvider, ImageFormat, Profile,
};
use serde::Deserialize;

#[derive(Deserialize, laravel::validation::Validate)]
struct ContactForm {
    message: String,
    captcha: Option<String>,
}

impl ValidatesRequest for ContactForm {
    async fn authorize(_: &laravel::http::Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, _: &laravel::http::Request, rules: Rules) -> laravel::Result<Rules> {
        Ok(rules.field(
            "captcha",
            [Captcha::session()
                .profile("contact")
                .message("Please re-enter the security code.")],
        ))
    }
}

let app = Application::configure()
    .with_config(|config, _| {
        let mut contact = Profile::default();
        contact.length = 5;
        contact.width = 240;
        contact.height = 60;
        contact.attempts = Attempts::Limited(2);
        contact.format = ImageFormat::Png;
        config.section_mut::<CaptchaConfig>().profile("contact", contact);
    })
    .with_providers(|providers| {
        providers.add(CaptchaServiceProvider::new());
    })
    .with_middleware(|middleware, config| {
        CaptchaServiceProvider::configure_input(middleware, config, &[]);
    })
    .create();
```

Make this the last `with_middleware` call: `configure_input` sets the input middleware's exemption lists, and a later callback could replace them. The test builds the same app through a shared test helper instead of `Application::configure()`.

In a MiniJinja view, render `<img src="{{ captcha_src('contact') }}" alt="Security code">` and `<input type="text" name="captcha" autocomplete="off">`. Because `Captcha::session()` is an implicit rule, blank submissions fail without spending an attempt.

## Sessionless keyed captcha for an SPA or JSON API

Clients request `GET /captcha/api/default` (which requires neither session nor CSRF middleware) to receive `{ "sensitive": false, "key": "...", "img": "data:image/jpeg;base64,..." }`, then submit both `captcha` and `captcha_key` to a route validated by `Captcha::keyed()`.

```rust
use laravel::http::{Json, Request};
use laravel::validation::{Rules, ValidatesRequest};
use laravel_rust_captcha::Captcha;
use serde::Deserialize;

#[derive(Deserialize, laravel::validation::Validate)]
struct ApiSubmission {
    captcha: Option<String>,
    captcha_key: Option<String>,
}

impl ValidatesRequest for ApiSubmission {
    async fn authorize(_: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, _: &Request, rules: Rules) -> laravel::Result<Rules> {
        Ok(rules.field("captcha", [Captcha::keyed()]))
    }
}

async fn submit_api(request: Request) -> laravel::Result<Json<bool>> {
    let _form = request.validate::<ApiSubmission>().await?;
    Ok(Json(true))
}
```

Use `.key_field("custom_key")` if your JSON body uses a different key name, and pass `&["custom_key"]` to `CaptchaServiceProvider::configure_input` so trim/empty-to-null middleware leaves the field untouched.

## Server-rendered keyed form with `issue` and `no-store`

Issue a keyed challenge directly inside a GET handler for multi-tab forms or Inertia pages, and attach `Cache-Control: no-store` so proxies never cache a single-use challenge:

```rust
use laravel::http::{Request, Response};
use laravel::view::Html;
use laravel_rust_captcha::issue;

async fn show_form(request: Request) -> laravel::Result<Response> {
    let challenge = issue(&request, "default").await?;
    let body = format!(
        r#"<img src="{}" alt="Security code"><input type="hidden" name="captcha_key" value="{}">"#,
        challenge.img, challenge.key
    );
    Ok(Response::new(Html::raw(body)).with_header("cache-control", "no-store"))
}
```

In MiniJinja templates, pass `challenge` to `{{ captcha_field(challenge) }}` to emit the image and hidden key input automatically.

## Enable arithmetic (math) captchas and import PHP config

The shipped `math` profile copies PHP's values, which leave `math` off. Set `profile.math = true` explicitly (with 1–3 attempts), or import an exported PHP `config('captcha')` JSON blob with `CaptchaConfig::from_php_json`:

```rust
use laravel_rust_captcha::{Attempts, CaptchaConfig, Profile};

let mut math = Profile::default();
math.math = true;
math.attempts = Attempts::Limited(2);

let mut cfg = CaptchaConfig::default();
cfg.profile("quiz", math);
cfg.validate()?;

let imported = CaptchaConfig::from_php_json(r#"{
    "characters": "2346789abcdefghjmnpqrtuxyz",
    "default": { "length": 6, "width": 200, "height": 50, "quality": 90, "math": false }
}"#)?;
imported.validate()?;
```

## Direct verification with `Verdict` for retry counters

Call `laravel_rust_captcha::check` or `check_keyed` directly when you want to inspect the exact `Verdict` (such as how many attempts remain before forcing a fresh image):

```rust
use std::net::IpAddr;
use laravel_rust_captcha::{Verdict, check_keyed};

async fn verify_step(ip: IpAddr, key: &str, answer: &str) -> laravel::Result<&'static str> {
    match check_keyed(ip, key, "contact", answer).await? {
        Verdict::Passed => Ok("ok"),
        Verdict::Wrong { remaining: Some(0) } | Verdict::Exhausted => Ok("refresh_required"),
        Verdict::Wrong { remaining: Some(_) } => Ok("try_again"),
        Verdict::Wrong { remaining: None } => Ok("try_again"),
        Verdict::Expired | Verdict::Missing | Verdict::ProfileMismatch => Ok("refresh_required"),
        Verdict::Throttled => Ok("too_many_failures"),
        // `Verdict` is `#[non_exhaustive]`, so this arm is required.
        _ => Ok("refresh_required"),
    }
}
```

`Verdict::Wrong { remaining: Some(0) }` means the wrong answer just spent the final attempt, so the client must request a fresh challenge.

## Deterministic HTTP tests with `testing::seed` and `seed_keyed`

Use `laravel_rust_captcha::testing` in test apps to seed known answers or fix generated answers on the real HTTP routes without weakening production security:

```rust
use laravel_rust_captcha::testing;

// Seed a keyed challenge directly inside app.scope(...):
let key = app
    .scope(async || testing::seed_keyed("default", "4242").await)
    .await?;

// Or fix the answer emitted by GET /captcha for end-to-end session tests:
app.scope(async || testing::fix_answers("right").await)
    .await?;
```

Don't call `testing::*` outside tests.

## Next steps

- Review production store, SQLite and rate-limit rules in [Deployment](deployment.md).
- Look up `Error` HTTP mappings and common boot errors in [Troubleshooting](troubleshooting.md).

//! Session, keyed, rule and middleware behavior in a consuming Laravel application.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration test helpers fail on invalid setup"
)]

use std::net::Ipv4Addr;

use laravel::container::Registrar;
use laravel::foundation::{ApplicationBuilder, ServiceProvider};
use laravel::http::middleware::{ConvertEmptyStringsToNull, TrimStrings};
use laravel::http::{Json, Method, Request, StatusCode};
use laravel::testing::{TestResponse, prelude::*};
use laravel::validation::{Rule, Rules, ValidatesRequest};
use laravel_rust_captcha::{
    Attempts, Captcha, CaptchaConfig, CaptchaManager, CaptchaServiceProvider, Verdict, testing,
};
use serde_json::json;

mod support;

#[derive(serde::Deserialize, laravel::validation::Validate)]
struct Form {
    captcha: Option<String>,
    human_code: Option<String>,
}

impl ValidatesRequest for Form {
    async fn authorize(_: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let captcha = match request.header("x-captcha-rule") {
            Some("renamed") => return Ok(rules.field("human_code", [Captcha::session()])),
            Some("required") => {
                return Ok(rules.field(
                    "captcha",
                    (Rule::required().message("Enter the code."), Captcha::session()),
                ));
            }
            Some("custom") => return Ok(rules.field("captcha", [Captcha::session().message("Try a new code.")])),
            Some("keyed") => Captcha::keyed(),
            Some("session-fail-closed") => Captcha::session().fail_closed_when_disabled(),
            Some("keyed-fail-closed") => Captcha::keyed().fail_closed_when_disabled(),
            Some(rule @ ("session-fail-closed-message" | "keyed-fail-closed-message")) => {
                let captcha = if rule == "keyed-fail-closed-message" {
                    Captcha::keyed()
                } else {
                    Captcha::session()
                };
                return Ok(rules.field(
                    "captcha",
                    [captcha.fail_closed_when_disabled().message("Try a new code.")],
                ));
            }
            Some("custom-key") => Captcha::keyed().key_field("custom_key"),
            None | Some("") => Captcha::session(),
            rule => panic!("unexpected rule {rule:?}"),
        };
        Ok(rules.field("captcha", [captcha]))
    }
}

struct BotProtection {
    rule: Rule,
    partial: &'static str,
}

fn challenge() -> Rule {
    laravel::config().section::<BotProtection>().rule.clone()
}

#[laravel::input]
#[validate(anyone)]
struct ContactRequest {
    #[validate(challenge())]
    challenge: Option<String>,
}

async fn validate(request: Request) -> laravel::Result<Json<bool>> {
    let form = request.validate::<Form>().await?;
    Ok(Json(form.captcha.is_some() || form.human_code.is_some()))
}

fn app(configure: impl FnOnce(&mut CaptchaConfig) + 'static) -> Application {
    form_app()
        .with_config(move |config, _| configure(config.section_mut::<CaptchaConfig>()))
        .create()
}

fn form_app() -> ApplicationBuilder {
    support::app_builder(CaptchaServiceProvider::new()).with_routing(|routes, _| {
        routes.web(|route| {
            route.get("/form", || async {});
            route.post("/form", validate);
        });
        routes.routes(|route| {
            route.post("/no-session", validate);
            route.get("/issue", |request: Request| async move {
                laravel_rust_captcha::issue(&request, "default").await.map(Json)
            });
        });
    })
}

async fn image(app: &Application, answer: &str, previous: Option<&TestResponse>) -> TestResponse {
    app.scope(async || testing::fix_answers(answer).await.unwrap()).await;
    let request = app.get("/captcha");
    let response = match previous {
        Some(previous) => request.with_cookies_from(previous).await,
        None => request.await,
    };
    response.assert_ok();
    response
}

async fn submit(app: &Application, response: &TestResponse, answer: &str) -> TestResponse {
    app.post("/form")
        .with_cookies_from(response)
        .header("accept", "application/json")
        .form(json!({"captcha": answer}))
        .await
}

#[tokio::test]
async fn session_passes_once_and_a_wrong_answer_spends_the_default_attempt() {
    let app = app(|_| {});
    let issued = image(&app, "right", None).await;
    let passed = submit(&app, &issued, "right").await;
    passed.assert_ok();
    submit(&app, &issued, "right").await.assert_status(422);
    let issued = image(&app, "right", Some(&passed)).await;
    let wrong = submit(&app, &issued, "wrong").await;
    wrong.assert_status(422);
    submit(&app, &wrong, "right").await.assert_status(422);
}

#[tokio::test]
async fn retries_follow_the_profile_policy() {
    for attempts in [Attempts::Limited(3), Attempts::Unlimited] {
        let app = app(move |config| {
            let mut profile = config.profiles.get("default").unwrap().clone();
            profile.attempts = attempts;
            config.profile("default", profile);
        });
        let mut response = image(&app, "right", None).await;
        for _ in 0..2 {
            response = submit(&app, &response, "wrong").await;
            response.assert_status(422);
        }
        submit(&app, &response, "right").await.assert_ok();

        let mut response = image(&app, "right", None).await;
        for _ in 0..4 {
            response = submit(&app, &response, "wrong").await;
            response.assert_status(422);
        }
        let status = if attempts == Attempts::Unlimited { 200 } else { 422 };
        submit(&app, &response, "right").await.assert_status(status);
    }
}

#[tokio::test]
async fn expires_at_the_exact_deadline() {
    for (seconds, status) in [(59, 200), (60, 422), (61, 422)] {
        let app = app(|_| {});
        app.freeze_time();
        let issued = image(&app, "right", None).await;
        app.travel(seconds.seconds());
        submit(&app, &issued, "right").await.assert_status(status);
    }
}

#[tokio::test]
async fn a_request_without_session_middleware_reports_an_error() {
    let app = app(|_| {});
    app.post("/no-session")
        .json(json!({"captcha": "right"}))
        .await
        .assert_status(500)
        .assert_see("the captcha needs a session");
}

#[tokio::test]
async fn an_old_cookie_cannot_revive_a_replaced_challenge() {
    let app = app(|_| {});
    let old = image(&app, "old", None).await;
    let latest = image(&app, "latest", Some(&old)).await;
    submit(&app, &old, "old").await.assert_status(422);
    submit(&app, &latest, "latest").await.assert_ok();
}

#[tokio::test]
async fn keyed_rules_bind_mode_and_profile_without_a_session_cookie() {
    let app = app(|_| {});
    app.scope(async || testing::fix_answers("right").await.unwrap()).await;
    let issued = app.get("/captcha/api/default").await;
    issued.assert_ok().assert_header("cache-control", "no-store");
    assert!(issued.header("set-cookie").is_none());
    let json = issued.json();
    assert_eq!(json["sensitive"], false);
    assert!(json["img"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
    let key = json["key"].as_str().unwrap();
    let manager = app.resolve::<CaptchaManager>().await;
    let verdict = app
        .scope(async || {
            manager
                .check_keyed("127.0.0.1".parse().unwrap(), key, "mini", "right")
                .await
                .unwrap()
        })
        .await;
    assert_eq!(verdict, Verdict::ProfileMismatch);
    app.post("/form")
        .json(json!({"captcha": "right", "captcha_key": key}))
        .await
        .assert_status(422);
    app.post("/no-session")
        .header("x-captcha-rule", "keyed")
        .json(json!({"captcha": "right", "captcha_key": key}))
        .await
        .assert_ok();
    app.post("/no-session")
        .header("x-captcha-rule", "keyed")
        .json(json!({"captcha": "right", "captcha_key": key}))
        .await
        .assert_status(422);

    let issued = image(&app, "session", None).await;
    let mut session_key = String::new();
    issued.assert_session_where("_captcha.default", |key: String| {
        session_key = key;
        true
    });
    app.post("/form")
        .with_cookies_from(&issued)
        .header("x-captcha-rule", "keyed")
        .json(json!({"captcha":"session","captcha_key":session_key}))
        .await
        .assert_status(422);
    submit(&app, &issued, "session").await.assert_ok();

    let response = app.get("/issue").await;
    response.assert_ok();
    let custom = response.json();
    assert_eq!(custom["sensitive"], false);
    assert!(custom["img"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
    app.post("/no-session")
        .header("x-captcha-rule", "custom-key")
        .json(json!({"captcha":"session","custom_key":custom["key"]}))
        .await
        .assert_ok();
}

#[tokio::test]
async fn src_uses_the_profile_and_a_cache_busting_suffix() {
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_env("APP_URL", "https://example.test")
        .create();
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../../conformance/fixtures/helpers.json")).unwrap();
    let pattern = fixtures["src_pattern"].as_str().unwrap();
    let prefix = pattern
        .strip_prefix('^')
        .unwrap()
        .strip_suffix(r"\?[A-Za-z0-9]{8}$")
        .unwrap()
        .replace("{app_url}", "https://example.test")
        .replace("{profile}", "flat");
    let urls = app
        .scope(async || [laravel_rust_captcha::src("flat"), laravel_rust_captcha::src("flat")])
        .await;
    assert_ne!(urls[0], urls[1]);
    for url in &urls {
        let (path, suffix) = url.split_once('?').unwrap();
        assert_eq!(path, prefix);
        assert_eq!(suffix.len(), 8);
        assert!(suffix.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    }
}

#[tokio::test]
async fn container_service_and_helpers_provide_the_facade_operations() {
    let app = app(|_| {});
    app.scope(async || {
        let client = Ipv4Addr::LOCALHOST.into();
        let manager = laravel::resolve::<CaptchaManager>().await.unwrap();

        assert!(laravel_rust_captcha::src("default").contains("/captcha/default?"));
        let img = laravel_rust_captcha::img("default", [("alt", "Enter the code")]);
        assert!(img.starts_with("<img src=\""));
        assert!(img.contains("/captcha/default?"));
        assert!(img.contains("alt=\"Enter the code\""));

        let issued = manager.issue(client, "default").await.unwrap();
        assert!(!issued.key.is_empty());
        assert!(issued.img.starts_with("data:image/jpeg;base64,"));

        let seeded = testing::seed_keyed("default", "example answer").await.unwrap();
        assert_eq!(
            manager
                .check_keyed(client, &seeded, "default", "example answer")
                .await
                .unwrap(),
            Verdict::Passed
        );
        assert_eq!(
            manager
                .check_keyed(client, &seeded, "default", "example answer")
                .await
                .unwrap(),
            Verdict::Missing
        );
    })
    .await;
}

#[tokio::test]
async fn disable_environment_setting_keeps_routes_unregistered() {
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_env("CAPTCHA_DISABLE", "true")
        .create();
    for route in ["/captcha", "/captcha/api"] {
        app.get(route).await.assert_not_found();
    }
}

#[tokio::test]
async fn implicit_required_and_custom_messages() {
    let enabled = app(|_| {});
    for (rule, input, message) in [
        ("", json!({}), "The captcha is incorrect."),
        ("", json!({"captcha": ""}), "The captcha is incorrect."),
        ("required", json!({}), "Enter the code."),
        ("custom", json!({"captcha":"wrong"}), "Try a new code."),
    ] {
        let response = enabled.post("/form").header("x-captcha-rule", rule).json(input).await;
        response.assert_status(422);
        assert_eq!(response.json()["errors"]["captcha"], json!([message]));
    }
    let issued = image(&enabled, "0", None).await;
    submit(&enabled, &issued, "0").await.assert_ok();
}

#[tokio::test]
async fn disabled_captcha_keeps_plain_rule_parity_but_can_fail_closed() {
    let disabled = form_app().with_env("CAPTCHA_DISABLE", "true").create();
    let session = disabled.get("/form").await;
    session.assert_ok();
    assert!(session.header("set-cookie").is_some());

    for route in ["/form", "/no-session"] {
        for input in [
            json!({}),
            json!({"captcha": ""}),
            json!({"captcha": "wrong", "captcha_key": "id"}),
        ] {
            for rule in ["", "keyed"] {
                let mut request = disabled.post(route).header("x-captcha-rule", rule).json(input.clone());
                if route == "/form" {
                    request = request.with_cookies_from(&session);
                }
                request.await.assert_ok();
            }
            for (rule, message) in [
                ("session-fail-closed", "The captcha is incorrect."),
                ("keyed-fail-closed", "The captcha is incorrect."),
                ("session-fail-closed-message", "Try a new code."),
                ("keyed-fail-closed-message", "Try a new code."),
            ] {
                let mut request = disabled.post(route).header("x-captcha-rule", rule).json(input.clone());
                if route == "/form" {
                    request = request.with_cookies_from(&session);
                }
                let response = request.await;
                response.assert_status(422);
                assert_eq!(
                    response.json()["errors"]["captcha"],
                    json!([message]),
                    "{route}, {rule}, {input}",
                );
            }
        }
        // Non-string JSON fails closed during typed decoding before custom rules run.
        for rule in ["session-fail-closed", "keyed-fail-closed"] {
            let mut request = disabled
                .post(route)
                .header("x-captcha-rule", rule)
                .json(json!({"captcha": ["wrong"]}));
            if route == "/form" {
                request = request.with_cookies_from(&session);
            }
            request.await.assert_status(422).assert_invalid(&["captcha"]);
        }
    }
}

#[tokio::test]
async fn enabled_captcha_still_verifies_both_fail_closed_rules() {
    let enabled = form_app().with_env("CAPTCHA_DISABLE", "false").create();

    for (answer, status) in [("right", 200), ("wrong", 422)] {
        let issued = image(&enabled, "right", None).await;
        enabled
            .post("/form")
            .with_cookies_from(&issued)
            .header("x-captcha-rule", "session-fail-closed")
            .json(json!({"captcha": answer}))
            .await
            .assert_status(status);

        let key = enabled
            .scope(async || testing::seed_keyed("default", "right").await.unwrap())
            .await;
        enabled
            .post("/no-session")
            .header("x-captcha-rule", "keyed-fail-closed")
            .json(json!({"captcha": answer, "captcha_key": key}))
            .await
            .assert_status(status);
    }
}

#[tokio::test]
async fn a_shared_challenge_field_validates_without_flashing_its_answer() {
    let builder = form_app()
        .with_env("CAPTCHA_ANSWER_FIELDS", "challenge")
        .with_config(|config, _| {
            config.set(BotProtection {
                rule: Captcha::session().fail_closed_when_disabled().into(),
                partial: "test::image-challenge.html",
            });
        });
    let views = tempfile::tempdir().unwrap();
    std::fs::write(
        views.path().join("contact.html"),
        r#"{% include "test::challenge.html" %}"#,
    )
    .unwrap();
    std::fs::write(
        views.path().join("challenge.html"),
        r#"{% include challenge_partial %}"#,
    )
    .unwrap();
    std::fs::write(
        views.path().join("image-challenge.html"),
        r#"<img src="{{ captcha_src('default') }}" alt="Security code">
<label for="challenge">Security code</label>
<input id="challenge" name="challenge" type="text" autocomplete="off">"#,
    )
    .unwrap();
    let path = views.path().to_owned();
    let app = builder
        .with_views(move |views, _| {
            views.namespace("test", path);
        })
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/contact", || async {
                    let config = laravel::config();
                    let protection = config.section::<BotProtection>();
                    laravel::view::view("test::contact.html", json!({"challenge_partial": protection.partial}))
                });
                route.post("/contact", |request: Request| async move {
                    let form = request.validate::<ContactRequest>().await?;
                    Ok::<_, laravel::Error>(Json(form.challenge.is_some()))
                });
            });
        })
        .create();
    #[cfg(feature = "minijinja")]
    {
        let response = app.get("/contact").await;
        response.assert_ok().assert_see("/captcha/default");
        assert!(response.text().contains(r#"name="challenge""#));
    }
    let issued = image(&app, "right", None).await;
    app.post("/contact")
        .with_cookies_from(&issued)
        .form([("challenge", "right")])
        .await
        .assert_ok()
        .assert_see("true");

    let issued = image(&app, "right", None).await;
    app.post("/contact")
        .from("/contact")
        .with_cookies_from(&issued)
        .form([("challenge", "wrong"), ("title", "keep me")])
        .await
        .assert_redirect_to("/contact")
        .assert_invalid(&["challenge"])
        .assert_session_has_input("title", "keep me")
        .assert_session_missing_input("challenge");
}

#[tokio::test]
async fn head_headers_limits_and_old_input() {
    let app = app(|config| {
        config.throttle_per_minute = 1;
        config.failure_limit_per_minute = 1;
    });
    let form = app.get("/form").await;
    let head = app.request(Method::HEAD, "/captcha").with_cookies_from(&form).await;
    head.assert_ok()
        .assert_header("content-type", "image/jpeg")
        .assert_header("content-disposition", "inline; filename=\"image.jpg\"")
        .assert_header("cache-control", "no-store")
        .assert_session_missing("_captcha.default");
    app.request(Method::HEAD, "/captcha/api").await.assert_ok();
    app.get("/captcha/missing").await.assert_not_found();
    app.request(Method::HEAD, "/captcha/api/missing")
        .await
        .assert_not_found();

    let issued = image(&app, "right", Some(&head)).await;
    issued
        .assert_header("content-type", "image/jpeg")
        .assert_header("content-disposition", "inline; filename=\"image.jpg\"")
        .assert_header("cache-control", "no-store");
    app.get("/captcha/api").await.assert_status(429);
    app.get("/captcha/api").with_ip([192, 0, 2, 1]).await.assert_ok();

    let failed = app
        .post("/form")
        .with_cookies_from(&issued)
        .form(json!({"captcha":"wrong","captcha_key":"old-key","title":"keep me"}))
        .await;
    assert_eq!(failed.status(), StatusCode::FOUND);
    failed
        .assert_redirect_to("/form")
        .assert_session_missing_input("captcha")
        .assert_session_missing_input("captcha_key")
        .assert_session_has_input("title", "keep me");
    app.scope(async || {
        let key = testing::seed_keyed("default", "right").await.unwrap();
        let manager = laravel::resolve::<CaptchaManager>().await.unwrap();
        assert_eq!(
            manager
                .check_keyed("127.0.0.1".parse().unwrap(), &key, "default", "right")
                .await
                .unwrap(),
            Verdict::Throttled
        );
    })
    .await;
}

#[tokio::test]
async fn keyed_failure_quota_uses_the_request_ip() {
    let app = app(|config| config.failure_limit_per_minute = 1);
    let key = app
        .scope(async || testing::seed_keyed("default", "right").await.unwrap())
        .await;
    let other_key = app
        .scope(async || testing::seed_keyed("default", "right").await.unwrap())
        .await;

    app.post("/no-session")
        .with_ip([192, 0, 2, 1])
        .header("x-captcha-rule", "keyed")
        .json(json!({"captcha": "wrong", "captcha_key": key}))
        .await
        .assert_status(422);
    app.post("/no-session")
        .with_ip([192, 0, 2, 1])
        .header("x-captcha-rule", "keyed")
        .json(json!({"captcha": "right", "captcha_key": other_key}))
        .await
        .assert_status(422);
    app.post("/no-session")
        .with_ip([192, 0, 2, 2])
        .header("x-captcha-rule", "keyed")
        .json(json!({"captcha": "right", "captcha_key": other_key}))
        .await
        .assert_ok();
}

#[tokio::test]
async fn malformed_utf8_in_a_form_cannot_match_an_ascii_answer() {
    let app = app(|_| {});
    let issued = image(&app, "right", None).await;
    app.post("/form")
        .with_cookies_from(&issued)
        .header("accept", "application/json")
        .header("content-type", "application/x-www-form-urlencoded")
        .body("captcha=right%FF")
        .await
        .assert_status(422);
    submit(&app, &issued, "right").await.assert_status(422);
}

#[tokio::test]
async fn the_utf8_replacement_character_is_invalid_in_every_alphabet() {
    for profile_override in [false, true] {
        let app = app(move |config| {
            let characters = laravel_rust_captcha::Characters::from_chars("ab\u{fffd}");
            if profile_override {
                let mut profile = config.profiles.get("default").unwrap().clone();
                profile.characters = Some(characters);
                config.profile("default", profile);
            } else {
                config.characters = characters;
            }
        });
        let error = app.boot().await.unwrap_err();
        assert!(error.to_string().contains("U+FFFD"), "{error}");
    }
    let app = app(|_| {});
    app.scope(async || {
        assert!(testing::seed_keyed("default", "right\u{fffd}").await.is_err());
    })
    .await;
}

struct PasswordConfirmationProvider;

impl ServiceProvider for PasswordConfirmationProvider {
    fn register(&self, app: &mut Registrar) {
        app.middleware()
            .replace(TrimStrings::except(["password_confirmation"]))
            .replace(ConvertEmptyStringsToNull::except(["password_confirmation"]));
    }
}

#[tokio::test]
async fn the_final_input_exemptions_are_checked_in_both_provider_orders() {
    for captcha_first in [false, true] {
        let builder = || {
            support::base_builder().with_providers(|providers| {
                if captcha_first {
                    providers.add(CaptchaServiceProvider::new());
                    providers.add(PasswordConfirmationProvider);
                } else {
                    providers.add(PasswordConfirmationProvider);
                    providers.add(CaptchaServiceProvider::new());
                }
            })
        };

        let missing = builder().create();
        let error = missing.boot().await.unwrap_err();
        assert!(
            error.to_string().contains("exempt its answer and key fields"),
            "{error}"
        );

        let composed = builder()
            .with_middleware(|middleware, config| {
                CaptchaServiceProvider::configure_input(middleware, config, &["password_confirmation"]);
            })
            .with_routing(|routes, _| {
                routes.routes(|route| {
                    route.post("/input", |input: Json<serde_json::Value>| async { input });
                });
            })
            .create();

        composed
            .post("/input")
            .json(json!({
                "captcha": "  code  ",
                "captcha_key": "",
                "password_confirmation": "",
                "other": "  trimmed  ",
            }))
            .await
            .assert_ok()
            .assert_exact_json(json!({
                "captcha": "  code  ",
                "captcha_key": "",
                "password_confirmation": "",
                "other": "trimmed",
            }));
    }
}

#[tokio::test]
async fn boot_rejects_an_app_middleware_override_that_drops_the_captcha_exemptions() {
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_middleware(|middleware, _| {
            middleware.replace(ConvertEmptyStringsToNull::except(["password_confirmation"]));
        })
        .create();
    let error = app.boot().await.unwrap_err();
    assert!(
        error.to_string().contains("exempt its answer and key fields"),
        "{error}"
    );
}

#[tokio::test]
async fn registered_fields_keep_raw_lengths_for_form_and_json() {
    let app = app(|_| {});
    let oversized = format!("{}right", " ".repeat(252));
    let max_size = format!("{}right", " ".repeat(251));
    for (use_json, payload, status) in [
        (false, oversized.as_str(), 422),
        (true, oversized.as_str(), 422),
        (false, max_size.as_str(), 200),
        (true, max_size.as_str(), 200),
        (true, "right", 200),
    ] {
        let issued = image(&app, "right", None).await;
        let request = app
            .post("/form")
            .with_cookies_from(&issued)
            .header("accept", "application/json");
        let body = json!({"captcha": payload});
        let response = if use_json {
            request.json(body).await
        } else {
            request.form(body).await
        };
        response.assert_status(status);
    }
}

#[tokio::test]
async fn a_renamed_nested_answer_is_absent_from_redirected_old_input() {
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_env("CAPTCHA_ANSWER_FIELDS", "captcha, human_code, contact.backup_code")
        .with_env("CAPTCHA_KEY_FIELD", "contact.challenge_id")
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/renamed", || async {});
                route.post("/renamed", validate);
            });
        })
        .create();
    let form = app.get("/renamed").await;
    let issued = image(&app, "right", Some(&form)).await;
    app.post("/renamed")
        .from("/renamed")
        .with_cookies_from(&issued)
        .header("x-captcha-rule", "renamed")
        .form([
            ("human_code", "wrong"),
            ("contact[backup_code]", "private-answer"),
            ("contact[challenge_id]", "private-id"),
            ("contact[title]", "keep me"),
        ])
        .await
        .assert_redirect_to("/renamed")
        .assert_session_has_input("contact.title", "keep me")
        .assert_session_missing_input("human_code")
        .assert_session_missing_input("contact.backup_code")
        .assert_session_missing_input("contact.challenge_id");
}

#[tokio::test]
async fn custom_expiry_is_applied_to_the_challenge() {
    for (elapsed, status) in [(6, 200), (7, 422)] {
        let app = app(|config| {
            let profile = config
                .profiles
                .get("default")
                .unwrap()
                .clone()
                .expire(Some(std::time::Duration::from_secs(7)));
            config.profile("default", profile);
        });
        app.freeze_time();
        let issued = image(&app, "right", None).await;
        app.travel(elapsed.seconds());
        submit(&app, &issued, "right").await.assert_status(status);
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn minijinja_helpers_accept_positional_and_named_arguments() {
    let views = tempfile::tempdir().unwrap();
    std::fs::write(
        views.path().join("helpers.html"),
        r#"
        <a href="{{ captcha_src('flat') }}">positional</a>
        <a href="{{ captcha_src(profile='flat') }}">named</a>
        {{ captcha_img('flat', alt='A&B') }}
        {{ captcha_img(profile='flat', class='verify', alt='C&D') }}
        {{ captcha_field(value) }}
        {{ captcha_field(challenge=value) }}
        "#,
    )
    .unwrap();
    let path = views.path().to_owned();
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_views(move |views, _| {
            views.namespace("test", path);
        })
        .with_routing(|routes, _| {
            routes.routes(|routes| {
                routes.get("/helpers", |request: Request| async move {
                    let challenge = laravel_rust_captcha::issue(&request, "flat").await?;
                    Ok::<_, laravel::Error>(laravel::view::view("test::helpers.html", json!({"value": challenge})))
                });
            });
        })
        .create();
    let response = app.get("/helpers").await;
    response.assert_ok();
    let body = response.text();
    assert_eq!(body.matches("/captcha/flat?").count(), 4);
    assert_eq!(body.matches("name=\"captcha_key\"").count(), 2);
    assert!(body.contains("alt=\"A&amp;B\""));
    assert!(body.contains("alt=\"C&amp;D\" class=\"verify\"") || body.contains("class=\"verify\" alt=\"C&amp;D\""));
}

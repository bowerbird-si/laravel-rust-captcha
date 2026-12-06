//! Verified recipes from `docs/cookbook.md`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::{IpAddr, Ipv4Addr};

use laravel::http::{Json, Request, Response};
use laravel::testing::prelude::*;
use laravel::validation::{Rules, ValidatesRequest};
use laravel::view::Html;
use laravel_rust_captcha::{
    Attempts, Captcha, CaptchaConfig, CaptchaServiceProvider, ImageFormat, Profile, Verdict, check_keyed, issue,
    testing,
};
use serde::Deserialize;
use serde_json::json;

mod support;

#[derive(Deserialize, laravel::validation::Validate)]
struct ContactForm {
    #[allow(dead_code)]
    message: String,
    captcha: Option<String>,
}

impl ValidatesRequest for ContactForm {
    async fn authorize(_: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, _: &Request, rules: Rules) -> laravel::Result<Rules> {
        Ok(rules.field(
            "captcha",
            [Captcha::session()
                .profile("contact")
                .message("Please re-enter the security code.")],
        ))
    }
}

#[derive(Deserialize, laravel::validation::Validate)]
struct ApiSubmission {
    #[allow(dead_code)]
    captcha: Option<String>,
    #[allow(dead_code)]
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

async fn submit_contact(request: Request) -> laravel::Result<Json<bool>> {
    let _form = request.validate::<ContactForm>().await?;
    Ok(Json(true))
}

async fn submit_api(request: Request) -> laravel::Result<Json<bool>> {
    let _form = request.validate::<ApiSubmission>().await?;
    Ok(Json(true))
}

async fn show_keyed_form(request: Request) -> laravel::Result<Response> {
    let challenge = issue(&request, "default").await?;
    let body = format!(
        r#"<img src="{}" alt="Security code"><input type="hidden" name="captcha_key" value="{}">"#,
        challenge.img, challenge.key
    );
    Ok(Response::new(Html::raw(body)).with_header("cache-control", "no-store"))
}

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

#[tokio::test]
async fn recipe_session_keyed_server_rendered_and_direct_verdict() {
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_config(|config, _| {
            let mut contact = Profile::default();
            contact.length = 5;
            contact.width = 240;
            contact.height = 60;
            contact.attempts = Attempts::Limited(2);
            contact.format = ImageFormat::Png;
            config.section_mut::<CaptchaConfig>().profile("contact", contact);
        })
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/keyed-form", show_keyed_form);
                route.post("/contact", submit_contact);
            });
            routes.routes(|route| {
                route.post("/api/submit", submit_api);
            });
        })
        .create();

    // Session contact form recipe (PNG profile with 2 attempts)
    app.scope(async || testing::fix_answers("hello").await.unwrap()).await;
    let img = app.get("/captcha/contact").await;
    img.assert_ok().assert_header("content-type", "image/png");

    app.post("/contact")
        .with_cookies_from(&img)
        .header("accept", "application/json")
        .form(json!({ "message": "Hi", "captcha": "wrong" }))
        .await
        .assert_status(422)
        .assert_json_path("errors.captcha.0", "Please re-enter the security code.");

    app.post("/contact")
        .with_cookies_from(&img)
        .header("accept", "application/json")
        .form(json!({ "message": "Hi", "captcha": "hello" }))
        .await
        .assert_ok();

    // Keyed API recipe
    let key = app
        .scope(async || testing::seed_keyed("default", "4242").await.unwrap())
        .await;
    app.post("/api/submit")
        .header("accept", "application/json")
        .json(json!({ "captcha": "4242", "captcha_key": key }))
        .await
        .assert_ok();

    // Server-rendered keyed form with no-store
    let page = app.get("/keyed-form").await;
    page.assert_ok()
        .assert_header("cache-control", "no-store")
        .assert_see_html(r#"name="captcha_key" value=""#);

    // Direct Verdict retry inspection
    let contact_key = app
        .scope(async || testing::seed_keyed("contact", "abcde").await.unwrap())
        .await;
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    app.scope(async || {
        assert_eq!(verify_step(ip, &contact_key, "wrong").await.unwrap(), "try_again");
        assert_eq!(verify_step(ip, &contact_key, "abcde").await.unwrap(), "ok");
        assert_eq!(
            verify_step(ip, &contact_key, "abcde").await.unwrap(),
            "refresh_required"
        );
    })
    .await;
}

#[test]
fn recipe_math_profile_and_php_config_import() {
    let mut math = Profile::default();
    math.math = true;
    math.attempts = Attempts::Limited(2);

    let mut cfg = CaptchaConfig::default();
    cfg.profile("quiz", math);
    cfg.validate().unwrap();

    let imported = CaptchaConfig::from_php_json(
        r#"{
            "characters": "2346789abcdefghjmnpqrtuxyz",
            "default": { "length": 6, "width": 200, "height": 50, "quality": 90, "math": false }
        }"#,
    )
    .unwrap();
    imported.validate().unwrap();
}

//! Exercise the Blade helpers, component and Laravel provider with the public engine.
#![cfg(feature = "oxblade")]
#![allow(clippy::unwrap_used)]

mod support;

use laravel_rust_captcha::{CaptchaConfig, CaptchaServiceProvider, blade};
use oxblade::{
    engine::Environment,
    error::ErrorKind,
    loader::MemoryLoader,
    value::{Value, ValueMap},
};
use serde_json::json;

const KEY: &str = "0123456789abcdefghij-_";

fn environment() -> Environment<MemoryLoader> {
    blade::register(Environment::builder(MemoryLoader::new()), &CaptchaConfig::default()).build()
}

fn assert_url(url: &str, path: &str) {
    let (rendered_path, nonce) = url.split_once('?').unwrap();
    assert_eq!(rendered_path, path);
    assert_eq!(nonce.len(), 8);
    assert!(nonce.bytes().all(|b| b.is_ascii_alphanumeric()));
}

#[test]
fn src_helper_renders_a_fresh_plain_url() {
    let env = environment();
    let body = env
        .render_str(
            "{{ captcha_src() }}|{{ captcha_src('flat') }}|{{ captcha_src('flat') }}|{{ captcha_src('Flat-1_alt') }}",
            ValueMap::new(),
        )
        .unwrap();
    let urls: Vec<_> = body.split('|').collect();
    assert_url(urls[0], "/captcha/default");
    assert_url(urls[1], "/captcha/flat");
    assert_url(urls[2], "/captcha/flat");
    assert_ne!(urls[1], urls[2]);
    assert_url(urls[3], "/captcha/Flat-1_alt");
}

#[test]
fn img_helper_supports_profiles_and_attribute_maps() {
    let env = environment();
    let body = env
        .render_str(
            r#"{{ captcha_img() }}|{{ captcha_img('flat', { class: 'captcha', width: 120, alt: 'A&B' }) }}|{{ captcha_img({ alt: 'Read me' }) }}"#,
            ValueMap::new(),
        )
        .unwrap();
    let tags: Vec<_> = body.split('|').collect();
    assert!(tags[0].starts_with("<img src=\"/captcha/default?"));
    assert!(tags[0].ends_with(" alt=\"captcha\">"));
    assert!(tags[1].starts_with("<img src=\"/captcha/flat?"));
    assert!(tags[1].contains(" class=\"captcha\""));
    assert!(tags[1].contains(" width=\"120\""));
    assert!(tags[1].contains(" alt=\"A&amp;B\""));
    assert!(tags[2].starts_with("<img src=\"/captcha/default?"));
    assert!(tags[2].ends_with(" alt=\"Read me\">"));
}

#[test]
fn component_supports_both_profile_spellings_and_defaults_to_default() {
    let env = environment();
    let body = env
        .render_str(
            r#"<x-captcha />|<x-captcha profile="flat" class="captcha" alt="Type the letters" aria-label="Letters" />|<x-captcha config="math" />"#,
            ValueMap::new(),
        )
        .unwrap();
    let tags: Vec<_> = body.split('|').collect();
    assert!(tags[0].starts_with("<img src=\"/captcha/default?"));
    assert!(tags[0].ends_with(" alt=\"captcha\">"));
    assert!(tags[1].starts_with("<img src=\"/captcha/flat?"));
    for attribute in [
        r#"class="captcha""#,
        r#"alt="Type the letters""#,
        r#"aria-label="Letters""#,
    ] {
        assert!(tags[1].contains(attribute), "{}", tags[1]);
    }
    assert!(tags[2].starts_with("<img src=\"/captcha/math?"));
    assert!(
        env.render_str(r#"<x-captcha profile="flat" config="math" />"#, ValueMap::new())
            .is_err()
    );
}

#[test]
fn blade_html_and_untrusted_attributes_cannot_bypass_the_captcha_sanitizer() {
    let env = environment();
    let payload = r#"a" onfocus="bad"><svg>"#;
    let data = ValueMap::from([
        ("payload".into(), Value::string(payload)),
        ("marked".into(), Value::html(payload)),
    ]);
    for template in [
        r#"{{ captcha_img('flat', { src: 'https://other.invalid/', srcset: 'other', onerror: 'bad', ONLOAD: 'bad', style: 'bad', 'aria-label1': 'bad', alt: marked, title: e(payload) }) }}"#,
        r#"<x-captcha profile="flat" src="https://other.invalid/" srcset="other" onerror="bad" ONLOAD="bad" style="bad" aria-label1="bad" :alt="marked" :title="e(payload)" />"#,
    ] {
        let html = env.render_str(template, data.clone()).unwrap();
        assert!(html.starts_with("<img src=\"/captcha/flat?"), "{html}");
        assert_eq!(html.matches(" src=\"").count(), 1, "{html}");
        for forbidden in [
            "other.invalid",
            "srcset=",
            "onerror=",
            "ONLOAD=",
            "onload=",
            "style=",
            "aria-label1=",
            "<svg>",
            "\" onfocus=",
        ] {
            assert!(!html.contains(forbidden), "{html}");
        }
        assert!(
            html.contains(r#" alt="a&quot; onfocus=&quot;bad&quot;&gt;&lt;svg&gt;""#),
            "{html}"
        );
        assert!(
            html.contains(r#" title="a&amp;quot; onfocus=&amp;quot;bad&amp;quot;&amp;gt;&amp;lt;svg&amp;gt;""#),
            "{html}"
        );
    }
}

#[test]
fn blade_rejects_invalid_profiles_before_building_urls() {
    let env = environment();
    for template in [
        "{{ captcha_src(name) }}",
        "{{ captcha_img(name) }}",
        "{{ captcha_img(name, { alt: 'Captcha' }) }}",
        r#"<x-captcha :profile="name" />"#,
        r#"<x-captcha :config="name" />"#,
    ] {
        for profile in [
            "../admin", "foo/bar", "a?x=1", "a#frag", "", "a b", "a\tb", "café", "%2e", r"a\b", "A&B",
        ] {
            for name in [Value::string(profile), Value::html(profile)] {
                let error = env
                    .render_str(template, ValueMap::from([("name".into(), name)]))
                    .unwrap_err();
                assert_eq!(error.kind, ErrorKind::Render, "{template} with {profile:?}");
                assert!(
                    error.message.contains("captcha profile names must be non-empty"),
                    "{template} with {profile:?}: {error}"
                );
            }
        }
    }
}

#[test]
fn keyed_field_renders_valid_challenges_and_escapes_all_values() {
    let mut config = CaptchaConfig::default();
    config.key_field = "challenge\"<&".into();
    let env = blade::register(Environment::builder(MemoryLoader::new()), &config).build();
    let data = ValueMap::from([(
        "challenge".into(),
        Value::Map(
            [
                (
                    "img".into(),
                    Value::html(r#"data:image/png;base64,abc" onload="bad"><svg>"#),
                ),
                ("key".into(), Value::string(KEY)),
            ]
            .into_iter()
            .collect(),
        ),
    )]);
    let template = "{{ captcha_field(challenge) }}";
    let html = env.render_str(template, data).unwrap();
    assert_eq!(
        html,
        format!(
            r#"<img src="data:image/png;base64,abc&quot; onload=&quot;bad&quot;&gt;&lt;svg&gt;" alt="captcha"><input type="hidden" name="challenge&quot;&lt;&amp;" value="{KEY}">"#
        )
    );
    for challenge in [
        json!({"img": "javascript:alert(1)", "key": KEY}),
        json!({"img": "data:image/png;base64,abc", "key": "\" onload=\"bad"}),
        json!({"key": KEY}),
    ] {
        let data = ValueMap::from([("challenge".into(), Value::Json(&challenge))]);
        assert!(env.render_str(template, data).is_err());
    }
}

#[tokio::test]
async fn provider_registers_against_the_final_laravel_config() {
    use laravel::view::view;
    use oxblade_laravel::{BladeEngine, BladeServiceProvider};

    let views = tempfile::tempdir().unwrap();
    std::fs::write(
        views.path().join("page.blade.html"),
        r#"{{ captcha_src() }}|{{ captcha_img('flat') }}|<x-captcha config="math" />|{{ captcha_field(challenge) }}"#,
    )
    .unwrap();
    let path = views.path().to_owned();
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_providers(|providers| {
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_views(move |views, _| {
            views.namespace("test", path);
        })
        .with_config(|config, _| {
            config.app.url = "https://example.test".into();
            let captcha = config.section_mut::<CaptchaConfig>();
            captcha.path = "/challenge/image/".into();
            captcha.key_field = "human_key".into();
        })
        .create();
    app.boot().await.unwrap();
    let html = app
        .scope(async || {
            view(
                "test::page",
                json!({"challenge": {"img": "data:image/png;base64,abc", "key": KEY}}),
            )
            .render()
            .map(|html| html.into_string())
        })
        .await
        .unwrap();
    let parts: Vec<_> = html.split('|').collect();
    assert_url(parts[0], "https://example.test/challenge/image/default");
    assert!(parts[1].starts_with("<img src=\"https://example.test/challenge/image/flat?"));
    assert!(parts[2].starts_with("<img src=\"https://example.test/challenge/image/math?"));
    assert!(parts[3].contains(&format!(r#"name="human_key" value="{KEY}""#)));
}

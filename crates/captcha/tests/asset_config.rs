//! PHP asset selections exercised through the image route.
#![allow(
    clippy::unwrap_used,
    reason = "assert that the test assets and application are usable"
)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use image::{GrayImage, Rgba, RgbaImage};
use laravel::testing::MakesHttpRequests;
use laravel_rust_captcha::{CaptchaConfig, CaptchaServiceProvider, DefaultRenderer, Image, RenderInput, Renderer};
use serde_json::json;

mod support;

#[derive(Debug, PartialEq, Eq)]
struct AssetSelection {
    fonts: usize,
    backgrounds: Vec<Rgba<u8>>,
}

#[derive(Clone, Default)]
struct AssetRecorder(Arc<Mutex<Option<AssetSelection>>>);

impl Renderer for AssetRecorder {
    fn render(&self, input: &RenderInput<'_>) -> Result<Image, String> {
        *self.0.lock().unwrap() = Some(AssetSelection {
            fonts: input.assets.fonts.len(),
            backgrounds: input
                .assets
                .backgrounds
                .iter()
                .map(|image| *image.get_pixel(0, 0))
                .collect(),
        });
        DefaultRenderer.render(input)
    }
}

#[tokio::test]
async fn global_asset_directories_and_profile_lists_select_files() {
    let scratch = tempfile::tempdir().unwrap();
    let fonts = scratch.path().join("fonts");
    let backgrounds = scratch.path().join("backgrounds");
    fs::create_dir(&fonts).unwrap();
    fs::create_dir(&backgrounds).unwrap();
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    for name in ["Roboto_regular.ttf", "Asap_700.ttf"] {
        fs::copy(bundled.join(name), fonts.join(name)).unwrap();
    }
    let directory_color = Rgba([192, 34, 79, 255]);
    RgbaImage::from_pixel(2, 2, directory_color)
        .save(backgrounds.join("global.png"))
        .unwrap();
    let profile_background = scratch.path().join("profile.png");
    let profile_color = Rgba([43, 107, 197, 255]);
    RgbaImage::from_pixel(2, 2, profile_color)
        .save(&profile_background)
        .unwrap();

    let config = CaptchaConfig::from_php_json(
        &json!({
            "fontsDirectory": fonts,
            "bgsDirectory": backgrounds,
            "default": {
                "fontsDirectory": scratch.path().join("ignored-fonts"),
                "bgsDirectory": scratch.path().join("ignored-backgrounds")
            },
            "custom": {
                "fonts": [fonts.join("Roboto_regular.ttf")],
                "backgrounds": [profile_background]
            }
        })
        .to_string(),
    )
    .unwrap();
    let assets = AssetRecorder::default();
    let app = support::app_builder(CaptchaServiceProvider::new().renderer(assets.clone()))
        .with_config(move |app, _| *app.section_mut::<CaptchaConfig>() = config)
        .create();

    for (profile, fonts, color) in [("default", 2, directory_color), ("custom", 1, profile_color)] {
        app.get(format!("/captcha/{profile}")).await.assert_ok();
        assert_eq!(
            assets.0.lock().unwrap().take(),
            Some(AssetSelection {
                fonts,
                backgrounds: vec![color]
            }),
        );
    }
}

#[tokio::test]
async fn oversized_backgrounds_are_skipped_before_decode() {
    let scratch = tempfile::tempdir().unwrap();
    let background = scratch.path().join("too-wide.png");
    RgbaImage::new(4097, 1).save(&background).unwrap();
    let assets = AssetRecorder::default();
    let app = support::app_builder(CaptchaServiceProvider::new().renderer(assets.clone()))
        .with_config(move |app, _| {
            app.section_mut::<CaptchaConfig>().backgrounds = laravel_rust_captcha::Assets::Files(vec![background]);
        })
        .create();
    app.get("/captcha").await.assert_ok();
    assert!(assets.0.lock().unwrap().take().unwrap().backgrounds.is_empty());
}

#[tokio::test]
async fn asset_budget_is_shared_across_global_and_profile_loads() {
    let scratch = tempfile::tempdir().unwrap();
    let file = scratch.path().join("background.png");
    fs::File::create(&file).unwrap().set_len(8 * 1024 * 1024).unwrap();
    let app = support::app_builder(CaptchaServiceProvider::new())
        .with_config(move |app, _| {
            let config = app.section_mut::<CaptchaConfig>();
            config.backgrounds = laravel_rust_captcha::Assets::Files(vec![file.clone(); 3]);
            let profile = config
                .profiles
                .get("default")
                .unwrap()
                .clone()
                .backgrounds(laravel_rust_captcha::Assets::Files(vec![file]));
            config.profile("extra", profile);
        })
        .create();

    let error = app.boot().await.unwrap_err();
    assert!(
        error.to_string().contains("captcha assets exceed 32 MiB in total"),
        "{error}"
    );
}

#[tokio::test]
async fn decoded_background_budget_is_shared_across_global_and_profile_loads() {
    let scratch = tempfile::tempdir().unwrap();
    let global = scratch.path().join("global.png");
    let custom = scratch.path().join("custom.png");
    let extra = scratch.path().join("extra.png");
    // Both large images fit the per-image limits. Each costs 32 MiB as RGBA8,
    // despite the PNG decoder returning a grayscale image.
    let large = GrayImage::new(4096, 2048);
    large.save(&global).unwrap();
    large.save(&custom).unwrap();
    GrayImage::new(1, 1).save(&extra).unwrap();
    drop(large);

    for over_budget in [false, true] {
        let global = global.clone();
        let mut profile_backgrounds = vec![custom.clone()];
        if over_budget {
            profile_backgrounds.push(extra.clone());
        }
        let app = support::app_builder(CaptchaServiceProvider::new())
            .with_config(move |app, _| {
                let config = app.section_mut::<CaptchaConfig>();
                config.backgrounds = laravel_rust_captcha::Assets::Files(vec![global]);
                let profile = config
                    .profiles
                    .get("default")
                    .unwrap()
                    .clone()
                    .backgrounds(laravel_rust_captcha::Assets::Files(profile_backgrounds));
                config.profile("custom", profile);
            })
            .create();

        let boot = app.boot().await;
        if over_budget {
            let error = boot.unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("captcha decoded backgrounds exceed 64 MiB in total"),
                "{error}"
            );
        } else {
            boot.unwrap();
        }
    }
}

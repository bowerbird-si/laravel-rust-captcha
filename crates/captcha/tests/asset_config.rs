//! PHP asset selections exercised through the image route.
#![allow(
    clippy::unwrap_used,
    reason = "assert that the test assets and application are usable"
)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use image::{Rgba, RgbaImage};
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

//! Fonts and backgrounds, loaded once at boot.

use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use ab_glyph::FontArc;
use image::{ImageReader, Limits, RgbaImage};

use crate::config::{Assets, ConfigError};

/// Larger asset files are refused, so a misconfigured folder can't exhaust memory at boot.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DECODED_BACKGROUND_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) struct AssetLoader {
    remaining_input: u64,
    remaining_backgrounds: u64,
}

impl Default for AssetLoader {
    fn default() -> Self {
        Self {
            remaining_input: MAX_ASSET_BYTES,
            remaining_backgrounds: MAX_DECODED_BACKGROUND_BYTES,
        }
    }
}

/// Decoded fonts and backgrounds.
#[derive(Clone)]
pub struct AssetSet {
    /// The fonts; one is picked per character.
    pub fonts: Arc<Vec<FontArc>>,
    /// The backgrounds; one is picked per image.
    pub backgrounds: Arc<Vec<RgbaImage>>,
}

impl std::fmt::Debug for AssetSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AssetSet")
            .field("fonts", &self.fonts.len())
            .field("backgrounds", &self.backgrounds.len())
            .finish()
    }
}

#[cfg(feature = "bundled-assets")]
macro_rules! bundled {
    ($dir:literal: $($file:literal),* $(,)?) => {
        &[$(($file, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $dir, "/", $file)).as_slice())),*]
    };
}

/// The PHP package's fonts, embedded.
#[cfg(feature = "bundled-assets")]
pub const BUNDLED_FONTS: &[(&str, &[u8])] = bundled!("fonts":
    "ABeeZee_regular.ttf", "Asap_700.ttf", "Khand_500.ttf", "Open_Sans_regular.ttf", "Roboto_regular.ttf", "Ubuntu_regular.ttf",
);

/// The PHP package's backgrounds, embedded.
#[cfg(feature = "bundled-assets")]
pub const BUNDLED_BACKGROUNDS: &[(&str, &[u8])] = bundled!("backgrounds":
    "01.png", "02.png", "03.png", "04.png", "05.png", "06.png", "07.png", "08.png", "09.png", "10.png", "11.png", "12.png",
);

type AssetFiles = Result<Vec<(String, Vec<u8>)>, ConfigError>;

impl AssetLoader {
    fn charge(&mut self, size: u64) -> Result<(), ConfigError> {
        self.remaining_input = self
            .remaining_input
            .checked_sub(size)
            .ok_or_else(|| ConfigError("captcha assets exceed 32 MiB in total".into()))?;
        Ok(())
    }

    fn read(&mut self, path: &Path, what: &str) -> Result<(String, Vec<u8>), ConfigError> {
        let error = |e| ConfigError(format!("captcha {what} `{}`: {e}", path.display()));
        let mut bytes = Vec::new();
        let metadata = std::fs::metadata(path).map_err(error)?;
        if !metadata.is_file() {
            return Err(ConfigError(format!(
                "captcha {what} `{}` is not a regular file",
                path.display()
            )));
        }
        let limit = self.remaining_input.min(MAX_FILE_BYTES);
        if metadata.len() <= limit {
            std::fs::File::open(path)
                .map_err(error)?
                .take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(error)?;
        }
        let size = metadata.len().max(bytes.len() as u64);
        if size > MAX_FILE_BYTES {
            return Err(ConfigError(format!(
                "captcha {what} `{}` is over 8 MiB",
                path.display()
            )));
        }
        self.charge(size)?;
        Ok((path.display().to_string(), bytes))
    }

    fn files(&mut self, source: &Assets, what: &str, bundled: fn() -> AssetFiles) -> AssetFiles {
        match source {
            Assets::Bundled => {
                let files = bundled()?;
                for (_, bytes) in &files {
                    self.charge(bytes.len() as u64)?;
                }
                Ok(files)
            }
            Assets::Files(paths) => paths.iter().map(|path| self.read(path, what)).collect(),
            Assets::Directory(dir) => {
                let mut paths: Vec<_> = std::fs::read_dir(dir)
                    .map_err(|e| ConfigError(format!("captcha {what} folder `{}`: {e}", dir.display())))?
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file())
                    .collect();
                paths.sort();
                paths.iter().map(|path| self.read(path, what)).collect()
            }
        }
    }
}

#[cfg(feature = "bundled-assets")]
fn bundled_fonts() -> AssetFiles {
    Ok(BUNDLED_FONTS
        .iter()
        .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
        .collect())
}

#[cfg(feature = "bundled-assets")]
fn bundled_backgrounds() -> AssetFiles {
    Ok(BUNDLED_BACKGROUNDS
        .iter()
        .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
        .collect())
}

#[cfg(not(feature = "bundled-assets"))]
fn bundled_fonts() -> AssetFiles {
    Err(ConfigError(
        "the captcha has no fonts: enable the `bundled-assets` feature or set `fonts`".into(),
    ))
}

#[cfg(not(feature = "bundled-assets"))]
fn bundled_backgrounds() -> AssetFiles {
    Ok(Vec::new())
}

impl AssetLoader {
    /// Loads and decodes fonts. Files that aren't fonts (such as licence texts) are skipped in a folder.
    ///
    /// # Errors
    ///
    /// A file can't be read, or no font was found.
    pub(crate) fn load_fonts(&mut self, source: &Assets) -> Result<Vec<FontArc>, ConfigError> {
        let fonts: Vec<FontArc> = self
            .files(source, "font", bundled_fonts)?
            .into_iter()
            .filter_map(|(name, bytes)| match FontArc::try_from_vec(bytes) {
                Ok(font) => Some(font),
                Err(_) => {
                    if matches!(source, Assets::Files(_)) {
                        tracing::warn!(file = %name, "not a font; skipped");
                    }
                    None
                }
            })
            .collect();
        if fonts.is_empty() {
            return Err(ConfigError("the captcha has no usable fonts".into()));
        }
        Ok(fonts)
    }

    /// Loads and decodes backgrounds. Files that aren't images are skipped in a folder.
    ///
    /// # Errors
    ///
    /// An asset can't be read or the input or decoded background budget is exceeded.
    pub(crate) fn load_backgrounds(&mut self, source: &Assets) -> Result<Vec<RgbaImage>, ConfigError> {
        let mut backgrounds = Vec::new();
        for (name, bytes) in self.files(source, "background", bundled_backgrounds)? {
            let Ok(mut reader) = ImageReader::new(Cursor::new(bytes)).with_guessed_format() else {
                continue;
            };
            let mut limits = Limits::default();
            limits.max_image_width = Some(4096);
            limits.max_image_height = Some(4096);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            match reader.decode() {
                Ok(image) => {
                    // Charge the retained RGBA8 size, not the decoder's source pixel format.
                    let size = u64::from(image.width()) * u64::from(image.height()) * 4;
                    self.remaining_backgrounds = self
                        .remaining_backgrounds
                        .checked_sub(size)
                        .ok_or_else(|| ConfigError("captcha decoded backgrounds exceed 64 MiB in total".into()))?;
                    backgrounds.push(image.into_rgba8());
                }
                Err(image::ImageError::Limits(error)) => {
                    tracing::warn!(file = %name, %error, "background exceeds decoder limits; skipped");
                }
                Err(_) => {}
            }
        }
        Ok(backgrounds)
    }
}

//! Colour strings accepted by Intervention Image.

#[path = "color_names.rs"]
mod names;

/// An RGBA colour.
pub type Rgba = [u8; 4];

/// Parses a colour, or returns `None` if it is invalid.
#[must_use]
pub fn parse(input: &str) -> Option<Rgba> {
    let lowercase = input.to_ascii_lowercase();
    if let Ok(index) = names::NAMES.binary_search_by_key(&lowercase.as_str(), |&(name, _)| name) {
        return Some(names::NAMES[index].1);
    }
    // Like the PHP patterns, allow a single final LF on hex and functional colours.
    let input = lowercase.strip_suffix('\n').unwrap_or(&lowercase);
    let Some((function, inner)) = input.split_once('(') else {
        return hex(input);
    };
    let function = function.strip_suffix(' ').unwrap_or(function);
    let inner = inner.strip_suffix(')')?;
    if function == "cmyk" {
        let ([c, m, y, k], rest) = components(inner, false)?;
        if !rest.is_empty() {
            return None;
        }
        let ink = |value| Some(1.0 - bounded(decimal(value, "%")?.round(), 0.0, 100.0)? / 100.0);
        let black = ink(k)?;
        return Some([
            byte((255.0 * ink(c)? * black).trunc()),
            byte((255.0 * ink(m)? * black).trunc()),
            byte((255.0 * ink(y)? * black).trunc()),
            255,
        ]);
    }

    let rgb = matches!(function, "rgb" | "rgba" | "srgb" | "srgba");
    let ([first, second, third], rest) = components(inner.strip_prefix(' ').unwrap_or(inner), rgb)?;
    let alpha = alpha(rest.strip_suffix(' ').unwrap_or(rest))?;
    let [red, green, blue] = match function {
        "rgb" | "rgba" | "srgb" | "srgba" => {
            let channel = |s: &str| {
                (s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| s.parse::<u8>().ok())
                    .flatten()
            };
            [channel(first)?, channel(second)?, channel(third)?]
        }
        "hsl" | "hsla" | "hsv" | "hsb" => {
            let hue = bounded(decimal(first, "deg")?.trunc(), 0.0, 360.0)? / 360.0 * 6.0;
            let saturation = bounded(decimal(second, "%")?.trunc(), 0.0, 100.0)? / 100.0;
            let level = bounded(decimal(third, "%")?.trunc(), 0.0, 100.0)? / 100.0;
            let is_hsl = matches!(function, "hsl" | "hsla");
            let chroma = if is_hsl {
                (1.0 - (2.0 * level - 1.0).abs()) * saturation
            } else {
                level * saturation
            };
            let mid = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
            let sectors = [
                [chroma, mid, 0.0],
                [mid, chroma, 0.0],
                [0.0, chroma, mid],
                [0.0, mid, chroma],
                [mid, 0.0, chroma],
                [chroma, 0.0, mid],
            ];
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let sector = (hue as usize).min(sectors.len() - 1);
            sectors[sector].map(|channel| {
                // Keep the conversion's order of operations at 8-bit rounding boundaries.
                let normalized = if is_hsl {
                    channel + (level - chroma / 2.0)
                } else {
                    channel + level - chroma
                };
                byte((255.0 * normalized).round())
            })
        }
        "oklab" | "oklch" => {
            let light = lab_component(first, 1.0, false)?;
            let axis = lab_component(second, 0.4, true)?;
            let (a, b) = if function == "oklab" {
                (axis, lab_component(third, 0.4, true)?)
            } else {
                let radians = bounded(decimal(third, "")?, 0.0, 360.0)?.to_radians();
                (axis * radians.cos(), axis * radians.sin())
            };
            oklab_to_rgb(light, a, b)
        }
        _ => return None,
    };
    Some([red, green, blue, alpha])
}

fn hex(input: &str) -> Option<Rgba> {
    let hex = input.strip_prefix('#').unwrap_or(input);
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let nibble = |i: usize| u8::from_str_radix(&hex[i..=i], 16).ok().map(|n| n * 17);
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match hex.len() {
        3 => Some([nibble(0)?, nibble(1)?, nibble(2)?, 255]),
        4 => Some([nibble(0)?, nibble(1)?, nibble(2)?, nibble(3)?]),
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

/// Read exactly N components, leaving any alpha separator and value. RGB requires matching
/// separators and permits an extra space after a space separator.
fn components<const N: usize>(mut input: &str, rgb: bool) -> Option<([&str; N], &str)> {
    let mut values = [""; N];
    let mut previous = None;
    for (index, value) in values.iter_mut().enumerate() {
        if index != 0 {
            let (separator, next) = separator(input)?;
            if rgb && previous.is_some_and(|previous| previous != separator) {
                return None;
            }
            previous = Some(separator);
            input = next;
            if rgb && separator == ' ' {
                input = input.strip_prefix(' ').unwrap_or(input);
            }
        }
        let end = input.find([' ', ',', '/']).unwrap_or(input.len());
        *value = &input[..end];
        input = &input[end..];
    }
    Some((values, input))
}

fn separator(input: &str) -> Option<(char, &str)> {
    if let Some(after) = input.strip_prefix(',') {
        Some((',', after.strip_prefix(' ').unwrap_or(after)))
    } else {
        Some((' ', input.strip_prefix(' ')?))
    }
}

fn alpha(input: &str) -> Option<u8> {
    if input.is_empty() {
        return Some(255);
    }
    let value = if let Some(after) = input.strip_prefix('/').or_else(|| input.strip_prefix(" /")) {
        after.strip_prefix(' ').unwrap_or(after)
    } else {
        let (kind, after) = separator(input)?;
        if kind == ' ' {
            after.strip_prefix(' ').unwrap_or(after)
        } else {
            after
        }
    };
    let opacity = if let Some(percent) = value.strip_suffix('%') {
        if !(1..=3).contains(&percent.len()) || !percent.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        f64::from(percent.parse::<u16>().ok()?) / 100.0
    } else if matches!(value, "0" | "1" | "1.0") {
        value.parse().ok()?
    } else {
        let fraction = value.strip_prefix("0.").or_else(|| value.strip_prefix('.'))?;
        if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        value.parse().ok()?
    };
    Some(byte((255.0 * bounded(opacity, 0.0, 1.0)?).round()))
}

/// Intervention accepts digit-and-dot tokens and uses PHP's numeric prefix conversion.
fn decimal(token: &str, unit: &str) -> Option<f64> {
    let token = token.strip_suffix(unit).unwrap_or(token);
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    let mut dots = token.match_indices('.');
    if let Some((index, _)) = dots.nth(1) {
        return Some(token[..index].parse().unwrap_or(0.0));
    }
    Some(token.parse().unwrap_or(0.0))
}

fn bounded(value: f64, min: f64, max: f64) -> Option<f64> {
    (min..=max).contains(&value).then_some(value)
}

fn lab_component(token: &str, max: f64, signed: bool) -> Option<f64> {
    let (sign, token) = match token.strip_prefix('-') {
        Some(unsigned) if signed => (-1.0, unsigned),
        _ => (1.0, token),
    };
    let value = if let Some(percent) = token.strip_suffix('%') {
        decimal(percent, "")? * max / 100.0
    } else {
        let fraction = token.strip_prefix("0.").or_else(|| token.strip_prefix('.'));
        if token != "0"
            && !(token == "1" && !signed)
            && !fraction.is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit() || (signed && b == b'.'))
            })
        {
            return None;
        }
        decimal(token, "")?
    };
    bounded(sign * value, if signed { -max } else { 0.0 }, max)
}

/// Convert Oklab to sRGB using the reference Oklab matrices and the sRGB transfer curve.
fn oklab_to_rgb(light: f64, a: f64, b: f64) -> [u8; 3] {
    let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (light - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    let linear = [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ];
    linear.map(|channel| {
        let channel = channel.clamp(0.0, 1.0);
        let srgb = if channel <= 0.0031308 {
            12.92 * channel
        } else {
            1.055 * channel.powf(1.0 / 2.4) - 0.055
        };
        byte((255.0 * srgb).round())
    })
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn byte(value: f64) -> u8 {
    value as u8
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn matches_intervention_image_4_3_2() {
        // Color::parse(input)->toColorspace(Rgb::class) on the pinned PHP package.
        let cases = [
            ("red", Some([255, 0, 0, 255])),
            ("RebeccaPurple", None),
            ("transparent", None),
            (" red ", None),
            ("ReD\n", None),
            ("#aBcD", Some([170, 187, 204, 221])),
            ("Srgba(1 2 3 / 50%)", Some([1, 2, 3, 128])),
            ("rgb(1, 2, 3)", Some([1, 2, 3, 255])),
            ("rgb(1,2 3)", None),
            ("rgb(1  2  3)", Some([1, 2, 3, 255])),
            ("  rgb(1, 2, 3)", None),
            ("rgb(1,  2, 3)", None),
            ("rgb(999, 2, 3)", None),
            ("rgb(1,2,3)\n", Some([1, 2, 3, 255])),
            ("HSL ( 120deg, 100%, 50% )", Some([0, 255, 0, 255])),
            ("hsl(35 70% 42%)", Some([182, 120, 32, 255])),
            ("hsla(300 80% 60% / .25)", Some([235, 71, 235, 64])),
            ("hsl(360,100,50)", Some([255, 0, 0, 255])),
            ("hsl(361,100,50)", None),
            ("hsl(12.9 100.9% 50.9%)", Some([255, 51, 0, 255])),
            ("hsl(120,  100%, 50%)", None),
            ("hsl(120 100% 50% / 100%)", Some([0, 255, 0, 255])),
            ("hsl(120 100% 50% / 105%)", None),
            ("hsl(-120 100% 50%)", None),
            ("hsl(. . .)", Some([0, 0, 0, 255])),
            ("hsl(12..3 100% 50%)", Some([255, 51, 0, 255])),
            ("hsl(1 2 3 /  0.1)", None),
            ("hsv(240, 100%, 100%)", Some([0, 0, 255, 255])),
            ("hsv(102 69% 90% / 66%)", Some([119, 229, 71, 168])),
            ("HSB(35 70% 42% / 50%)", Some([107, 76, 32, 128])),
            ("hsva(240, 100%, 100%, 1)", None),
            ("cmyk(25%, 10%, 0%, 20%)", Some([153, 183, 204, 255])),
            ("cmyk(0 100 100 0)", Some([255, 0, 0, 255])),
            ("cmyk( 0 100 100 0)", None),
            ("oklab(60% .1 -.15 / 50%)", Some([152, 94, 214, 128])),
            ("oklch(60% .2 120deg)", None),
            ("oklch(60% .2 120 / .5)", Some([115, 142, 0, 128])),
            ("oklab(.7 -25% 35%)", Some([133, 176, 20, 255])),
            ("oklab(0.7 0.5 0)", None),
        ];
        for (color, expected) in cases {
            assert_eq!(parse(color), expected, "{color:?}");
        }
    }
}

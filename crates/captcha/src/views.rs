//! MiniJinja functions: `captcha_src`, `captcha_img` and `captcha_field`.

use laravel::view::minijinja::value::{Kwargs, Value};
use laravel::view::minijinja::{Environment, Error, ErrorKind};

use crate::config::CaptchaConfig;

/// Registers the functions.
///
/// - `captcha_src(profile="default")`: the image URL. PHP: `captcha_src($config)`.
/// - `captcha_img(profile="default", **attrs)`: an escaped `<img>` tag. PHP: `captcha_img($config, $attrs)`.
/// - `captcha_field(challenge)`: a keyed challenge's image and hidden key field, for a challenge the handler
///   issued with `captcha::issue`.
pub fn register(env: &mut Environment<'static>, config: &CaptchaConfig) {
    let path = config.path.trim_matches('/').to_owned();
    let src = move |profile: Option<String>| -> String {
        let profile = profile.unwrap_or_else(|| "default".into());
        format!(
            "{}?{}",
            laravel::url::to(&format!("/{path}/{profile}")),
            laravel::str::random(8)
        )
    };
    let src_for_img = src.clone();
    env.add_function(
        "captcha_src",
        move |profile: Option<String>, kwargs: Kwargs| -> Result<String, Error> {
            let profile = optional_profile(profile, &kwargs)?;
            kwargs.assert_all_used()?;
            Ok(src(profile))
        },
    );
    env.add_function(
        "captcha_img",
        move |profile: Option<String>, attrs: Kwargs| -> Result<Value, Error> {
            let profile = optional_profile(profile, &attrs)?;
            let mut pairs = Vec::new();
            for name in attrs.args().filter(|name| *name != "profile") {
                let value: Value = attrs.get(name)?;
                pairs.push((name.to_owned(), value.to_string()));
            }
            let tag = crate::html::img_tag(
                &src_for_img(profile),
                pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())),
            );
            Ok(Value::from_safe_string(tag))
        },
    );
    let key_field = config.key_field.clone();
    env.add_function(
        "captcha_field",
        move |challenge: Option<Value>, kwargs: Kwargs| -> Result<Value, Error> {
            let challenge = match challenge {
                Some(challenge) => challenge,
                None => kwargs.get("challenge")?,
            };
            kwargs.assert_all_used()?;
            let field = |name: &str| -> Result<String, Error> {
                challenge
                    .get_attr(name)
                    .ok()
                    .filter(|v| !v.is_undefined() && !v.is_none())
                    .map(|v| v.to_string())
                    .ok_or_else(|| {
                        Error::new(
                            ErrorKind::InvalidOperation,
                            format!("captcha_field needs a challenge with `{name}`"),
                        )
                    })
            };
            let (key, img) = (field("key")?, field("img")?);
            if !img.starts_with("data:image/") || !crate::challenge::is_id(&key) {
                return Err(Error::new(
                    ErrorKind::InvalidOperation,
                    "captcha_field needs a challenge from captcha::issue",
                ));
            }
            Ok(Value::from_safe_string(format!(
                "<img src=\"{}\" alt=\"captcha\"><input type=\"hidden\" name=\"{}\" value=\"{}\">",
                crate::html::escape(&img),
                crate::html::escape(&key_field),
                crate::html::escape(&key)
            )))
        },
    );
}

fn optional_profile(positional: Option<String>, kwargs: &Kwargs) -> Result<Option<String>, Error> {
    if positional.is_some() && kwargs.has("profile") {
        return Err(Error::new(ErrorKind::TooManyArguments, "profile was supplied twice"));
    }
    Ok(positional.or(kwargs.get("profile")?))
}

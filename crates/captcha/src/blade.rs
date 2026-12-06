//! Oxblade versions of the captcha template helpers and the `<x-captcha />` component.

use std::{borrow::Cow, sync::Arc};

use oxblade::{
    attributes::AttributeValue,
    engine::EnvironmentBuilder,
    error::{Error, ErrorKind, Result},
    extend::{ComponentContext, Output},
    loader::Loader,
    value::Value,
};

use crate::{CaptchaConfig, config::valid_profile_name, html};

/// Registers `captcha_src`, `captcha_img`, `captcha_field`, and `<x-captcha />`.
///
/// The URL and image helpers correspond to mews/captcha's `captcha_src($config)` and
/// `captcha_img($config, $attrs)`. The field helper takes a challenge issued by [`crate::issue`].
/// URLs are absolute in a Laravel context and root-relative outside one.
///
/// ```
/// use laravel_rust_captcha::{CaptchaConfig, blade};
/// use oxblade::{engine::Environment, loader::MemoryLoader};
///
/// let builder = Environment::builder(MemoryLoader::new());
/// let env = blade::register(builder, &CaptchaConfig::default()).build();
/// let html = env.render_str(r#"<x-captcha profile="flat" />"#, Default::default())?;
/// assert!(html.starts_with(r#"<img src="/captcha/flat?"#));
/// # Ok::<(), oxblade::error::Error>(())
/// ```
pub fn register<L: Loader>(builder: EnvironmentBuilder<L>, config: &CaptchaConfig) -> EnvironmentBuilder<L> {
    let path = config.path.trim_matches('/');
    // A standalone engine can be given an unvalidated config. Do not emit a protocol-relative URL.
    let path = CaptchaPath(if path.is_empty() { "captcha" } else { path }.into());
    let src_path = path.clone();
    let img_path = path.clone();
    let key_field = config.key_field.clone();
    builder
        .helper(
            "captcha_src",
            Arc::new(move |args| {
                let profile = match args {
                    [] => None,
                    [value] => profile(value)?,
                    _ => return Err(render_error("captcha_src expects at most one profile")),
                };
                Ok(Value::string(src_path.url(profile)?))
            }),
        )
        .helper(
            "captcha_img",
            Arc::new(move |args| image(&img_path, args).map(Value::html)),
        )
        .helper(
            "captcha_field",
            Arc::new(move |args| field(&key_field, args).map(Value::html)),
        )
        .component_service(path)
        .component(CaptchaImage::OXBLADE_COMPONENT)
}

#[derive(Clone)]
struct CaptchaPath(Arc<str>);

impl CaptchaPath {
    fn url(&self, profile: Option<&str>) -> Result<String> {
        let profile = profile.unwrap_or("default");
        if !valid_profile_name(profile) {
            return Err(render_error(
                "captcha profile names must be non-empty and use only ASCII letters, digits, hyphens and underscores",
            ));
        }
        let path = format!("/{}/{profile}", self.0);
        let url = if laravel::context::Context::current().is_some() {
            laravel::url::to(&path)
        } else {
            path
        };
        Ok(format!("{url}?{}", laravel::str::random(8)))
    }
}

fn render_error(message: &str) -> Error {
    Error::new(ErrorKind::Render, message, None)
}

fn text<'a>(value: &'a Value<'_>) -> Option<&'a str> {
    match value {
        Value::Html(text) => Some(text),
        value => value.as_str(),
    }
}

fn profile<'a>(value: &'a Value<'_>) -> Result<Option<&'a str>> {
    if value.is_null() {
        return Ok(None);
    }
    text(value)
        .map(Some)
        .ok_or_else(|| render_error("captcha profile must be a string"))
}

fn image(path: &CaptchaPath, args: &[Value<'_>]) -> Result<String> {
    let (profile, attrs) = match args {
        [] => (None, None),
        [value] if value.is_null() || text(value).is_some() => (profile(value)?, None),
        [attrs] => (None, Some(attrs)),
        [name, attrs] => (profile(name)?, Some(attrs)),
        _ => {
            return Err(render_error(
                "captcha_img expects an optional profile and attribute map",
            ));
        }
    };
    let pairs = attrs
        .filter(|value| !value.is_null())
        .map(|value| value.entries(256))
        .transpose()?
        .unwrap_or_default()
        .into_iter()
        .map(|(key, value)| Ok((key.display()?, value.display()?)))
        .collect::<Result<Vec<_>>>()?;
    // display() yields text even for Value::Html. Only the completed tag is marked as HTML.
    Ok(html::img_tag(
        &path.url(profile)?,
        pairs.iter().map(|(key, value)| (key.as_str(), value.as_str())),
    ))
}

fn field(key_field: &str, args: &[Value<'_>]) -> Result<String> {
    let [challenge] = args else {
        return Err(render_error("captcha_field expects one challenge"));
    };
    let get = |name| {
        challenge
            .field(name)
            .filter(|value| !value.is_null())
            .ok_or_else(|| render_error(&format!("captcha_field needs a challenge with `{name}`")))?
            .display()
    };
    crate::template::keyed_field(&get("img")?, key_field, &get("key")?)
        .ok_or_else(|| render_error("captcha_field needs a challenge from captcha::issue"))
}

#[derive(serde::Deserialize, oxblade::Shape)]
struct CaptchaImage {
    profile: Option<String>,
    config: Option<String>,
}

#[oxblade::component("captcha")]
impl CaptchaImage {
    fn render(&self, cx: &ComponentContext<'_, '_>, out: &mut Output) -> Result<()> {
        if self.profile.is_some() && self.config.is_some() {
            return Err(render_error("use either profile or config on <x-captcha>, not both"));
        }
        let profile = self.profile.as_deref().or(self.config.as_deref());
        let path = cx.service::<CaptchaPath>()?;
        let pairs = cx
            .attributes()
            .all()
            .iter()
            .filter(|(_, value)| !matches!(value, AttributeValue::Null))
            .map(|(name, value)| Ok((name, attribute_text(value)?)))
            .collect::<Result<Vec<_>>>()?;
        // Never render the attribute bag as markup. Captcha's allowlist and escaping apply here too.
        out.raw(&html::img_tag(
            &path.url(profile)?,
            pairs.iter().map(|(name, value)| (name.as_str(), value.as_ref())),
        ))
    }
}

fn attribute_text(value: &AttributeValue) -> Result<Cow<'_, str>> {
    Ok(match value {
        AttributeValue::Text(text)
        | AttributeValue::Stringable(text)
        | AttributeValue::Html(text)
        | AttributeValue::Escapable { text, .. } => Cow::Borrowed(text),
        AttributeValue::Integer(value) => Cow::Owned(value.to_string()),
        AttributeValue::Float(value) => Cow::Owned(value.to_string()),
        AttributeValue::Bool(value) => Cow::Borrowed(if *value { "true" } else { "false" }),
        AttributeValue::Prepended(value) => return attribute_text(value),
        _ => return Err(render_error("captcha image attributes must be scalar text")),
    })
}

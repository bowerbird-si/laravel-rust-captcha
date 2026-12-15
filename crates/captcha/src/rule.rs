//! The validation rule. PHP: the `captcha` and `captcha_api:{key},{config}` rules.

use laravel::validation::{Field, InputValue, Rule, RuleError, ValidationRule};
use laravel_http::validation::FieldInternals as _;

use crate::challenge::{Error, Verdict};
use crate::manager::CaptchaManager;

/// The captcha validation rule.
///
/// ```
/// use laravel_rust_captcha::Captcha;
///
/// #[laravel::input]
/// #[validate(anyone)]
/// struct ContactRequest {
///     #[validate(required, Captcha::session().profile("contact"))]
///     captcha: String,
/// }
/// ```
///
/// - [`Captcha::session`] checks the session's current challenge, as PHP's `captcha` rule. Its route
///   needs the `web` middleware.
/// - [`Captcha::keyed`] checks the challenge whose id is posted in the key field (`captcha_key`), as
///   PHP's `captcha_api:{key},{config}`.
/// - Without [`profile`](Self::profile), the profile is `default`, in both modes.
///
/// Unlike PHP, the rule is implicit: a missing or blank answer fails even without `required`. Put
/// `required` first to give a missing answer its own message. The default message is "The :attribute is
/// incorrect."; `.message(..)` replaces it. With `CAPTCHA_DISABLE=true`, the rule passes, as in PHP,
/// unless you opt in to [failing closed](Self::fail_closed_when_disabled).
///
/// For fields registered in `CAPTCHA_ANSWER_FIELDS`, the 256-byte limit applies before trimming.
/// A missing or blank value rejected by the rule spends no attempt. The framework may trim
/// unregistered fields before the rule receives them.
#[derive(Debug, Clone)]
pub struct Captcha {
    keyed: bool,
    fail_closed_when_disabled: bool,
    profile: String,
    key_field: Option<String>,
}

impl Default for Captcha {
    fn default() -> Self {
        Self::session()
    }
}

impl Captcha {
    /// Session mode, profile `default`. PHP: `'captcha'`.
    #[must_use]
    pub fn session() -> Self {
        Self {
            keyed: false,
            fail_closed_when_disabled: false,
            profile: "default".into(),
            key_field: None,
        }
    }

    /// Keyed mode, profile `default`. PHP: `'captcha_api:'.$key`.
    #[must_use]
    pub fn keyed() -> Self {
        Self {
            keyed: true,
            ..Self::session()
        }
    }

    /// Rejects the field if `CAPTCHA_DISABLE=true`, without checking a session or the store.
    ///
    /// Use this when application config switches between captcha and another bot-protection
    /// driver, so disabling the selected captcha driver can't let submissions through.
    /// Plain [`Captcha::session`] and [`Captcha::keyed`] still pass when disabled, matching
    /// mews/captcha's `disable` setting. This option has no PHP equivalent.
    ///
    /// ```
    /// use laravel::validation::Rule;
    /// use laravel_rust_captcha::Captcha;
    ///
    /// let challenge: Rule = Captcha::session().fail_closed_when_disabled().into();
    /// ```
    #[must_use]
    pub fn fail_closed_when_disabled(mut self) -> Self {
        self.fail_closed_when_disabled = true;
        self
    }

    /// The profile the challenge must belong to.
    #[must_use]
    pub fn profile(mut self, profile: impl Into<String>) -> Self {
        self.profile = profile.into();
        self
    }

    /// The form field that carries a keyed challenge's id; the config's `key_field` (`captcha_key`) by
    /// default.
    #[must_use]
    pub fn key_field(mut self, field: impl Into<String>) -> Self {
        self.key_field = Some(field.into());
        self
    }

    /// Overrides the validation message for this rule.
    #[must_use]
    pub fn message(self, message: impl Into<String>) -> Rule {
        Rule::custom(self).message(message)
    }
}

impl From<Captcha> for Rule {
    fn from(captcha: Captcha) -> Self {
        Self::custom(captcha)
    }
}

fn text(value: Option<&InputValue>) -> Option<&str> {
    let value = value?;
    if let Some(s) = value.as_str() {
        Some(s)
    } else if let Some(n) = value.as_number() {
        Some(n.as_str())
    } else {
        None
    }
}

impl ValidationRule for Captcha {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let manager = laravel::resolve::<CaptchaManager>().await?;
        let config = manager.config();
        let wrong = || field.reject("The :attribute is incorrect.");
        if config.disable {
            if self.fail_closed_when_disabled {
                tracing::warn!("captcha validation rejected because CAPTCHA_DISABLE is true");
                return Err(wrong());
            }
            return Ok(());
        }
        let key_field = self.key_field.as_deref().unwrap_or(&config.key_field);
        if laravel::config().app.debug {
            let protected = |name| name == config.key_field || config.answer_fields.iter().any(|field| field == name);
            if !protected(field.name) {
                tracing::warn!(
                    field = field.name,
                    "captcha field is unregistered; add it to CAPTCHA_ANSWER_FIELDS"
                );
            }
            if self.keyed && !protected(key_field) {
                tracing::warn!(
                    field = key_field,
                    "captcha key field is unregistered; set CAPTCHA_KEY_FIELD or add it to CAPTCHA_ANSWER_FIELDS"
                );
            }
        }
        let Some(answer) = text(field.value).filter(|answer| crate::normalize(answer, true).as_deref() != Some(""))
        else {
            return Err(wrong());
        };
        let request = field.request("captcha")?;
        let client = request.ip();
        let verdict = if self.keyed {
            let Some(key) = text(field.get(key_field)) else {
                return Err(wrong());
            };
            manager.check_keyed(client, key, &self.profile, answer).await
        } else {
            let session = request.session().map_err(|_| Error::NoSession.into_http())?;
            manager.check(session, client, &self.profile, answer).await
        }
        .map_err(Error::into_http)?;
        if verdict == Verdict::Passed {
            Ok(())
        } else {
            tracing::debug!(?verdict, profile = %self.profile, "captcha answer rejected");
            Err(wrong())
        }
    }

    fn implicit(&self) -> bool {
        true
    }
}

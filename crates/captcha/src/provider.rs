//! The service provider. PHP: `Mews\Captcha\CaptchaServiceProvider`.

use std::sync::Arc;

use laravel::config::cache::StoreConfig;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::{ConvertEmptyStringsToNull, PreventRequestForgery, TrimStrings};
use laravel::http::{MiddlewareConfig, layer};
use laravel::session::StartSession;

use crate::config::CaptchaConfig;
use crate::input::{CheckInput, InputProbe};
use crate::manager::CaptchaManager;
use crate::render::{DefaultRenderer, Renderer};

/// Registers the captcha: its config section, the `CaptchaManager` service, both routes (unless
/// `CAPTCHA_DISABLE`), the enabled MiniJinja or Blade extensions, and the boot checks.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_captcha::CaptchaServiceProvider;
///
/// let _builder = Application::configure()
///     .with_providers(|providers| {
///         providers.add(CaptchaServiceProvider::new());
///     })
///     .with_middleware(|middleware, config| {
///         CaptchaServiceProvider::configure_input(middleware, config, &[]);
///     });
/// ```
#[derive(Clone, Default)]
pub struct CaptchaServiceProvider {
    renderer: Option<Arc<dyn Renderer>>,
}

impl std::fmt::Debug for CaptchaServiceProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CaptchaServiceProvider")
            .field("custom_renderer", &self.renderer.is_some())
            .finish()
    }
}

impl CaptchaServiceProvider {
    /// The provider with the built-in renderer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the application's input middleware exemptions, including configured captcha fields.
    ///
    /// Call from `with_middleware` and include the app's own exceptions in `additional_fields`.
    /// PHP: the input middleware's `except` lists.
    ///
    /// ```
    /// # use laravel_rust_captcha::CaptchaServiceProvider;
    /// laravel::Application::configure().with_middleware(|middleware, config| {
    ///     CaptchaServiceProvider::configure_input(middleware, config, &["password_confirmation"]);
    /// });
    /// ```
    pub fn configure_input(middleware: &mut MiddlewareConfig, config: &Config, additional_fields: &[&str]) {
        let captcha = config.section::<CaptchaConfig>();
        let protected = captcha
            .answer_fields
            .iter()
            .chain([&captcha.key_field])
            .map(String::as_str);
        let fields = protected.chain(additional_fields.iter().copied());
        middleware
            .replace(TrimStrings::except(fields.clone()))
            .replace(ConvertEmptyStringsToNull::except(fields));
    }

    /// Draws images with another renderer. PHP: binding your own `ImageManager`.
    #[must_use]
    pub fn renderer(mut self, renderer: impl Renderer) -> Self {
        self.renderer = Some(Arc::new(renderer));
        self
    }
}

impl ServiceProvider for CaptchaServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
        #[cfg(feature = "oxblade")]
        oxblade_laravel::try_register_blade_extensions(config, |builder, config| {
            Ok(crate::blade::register(builder, config.section::<CaptchaConfig>()))
        });
    }

    fn register(&self, app: &mut Registrar) {
        let renderer: Arc<dyn Renderer> = self.renderer.clone().unwrap_or_else(|| Arc::new(DefaultRenderer));
        app.singleton(move |app: Container| {
            let renderer = Arc::clone(&renderer);
            async move {
                let config = app.config();
                CaptchaManager::new(
                    config.section::<CaptchaConfig>().clone(),
                    config.app.key.as_deref(),
                    &config.app.previous_keys,
                    renderer,
                )
                .map_err(crate::Error::into_http)
            }
        });

        let captcha = app.config().section::<CaptchaConfig>().clone();
        let protected_fields = captcha.answer_fields.iter().chain([&captcha.key_field]);
        app.errors().dont_flash(protected_fields.cloned());
        if !captcha.disable {
            let probe = InputProbe::default();
            app.instance(probe.clone());
            app.middleware().prepend(layer(probe)).append(CheckInput);
            let path = captcha.path.trim_matches('/').to_owned();
            app.routing().web(move |route| {
                route
                    .get(&format!("/{path}/api/{{profile?}}"), crate::http::api)
                    .without_middleware::<StartSession>()
                    .without_middleware::<PreventRequestForgery>();
                route
                    .get(&format!("/{path}/{{profile?}}"), crate::http::image)
                    .without_middleware::<StartSession>()
                    .without_middleware::<PreventRequestForgery>()
                    .middleware(crate::http::ImageSession);
            });
        }

        #[cfg(feature = "minijinja")]
        app.views().minijinja(move |env| crate::views::register(env, &captcha));
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config();
        let captcha = config.section::<CaptchaConfig>();
        app.resolve::<CaptchaManager>().await?;
        check_stores(app, captcha).await?;
        if !captcha.disable {
            app.resolve::<InputProbe>()
                .await?
                .check(captcha, &config.app.url)
                .await?;
        }
        Ok(())
    }
}

/// The challenge store must give one authority to every process: refuse stores that can't.
async fn check_stores(app: &Container, captcha: &CaptchaConfig) -> laravel::Result<()> {
    let config = app.config();
    let name = captcha.store.as_deref().unwrap_or(&config.cache.default);
    let Some(store) = config.cache.stores.get(name) else {
        return Err(laravel::abort_with(
            500,
            format!("the captcha store `{name}` isn't a cache store"),
        ));
    };
    let production = config.app.env.is_production();
    match store {
        StoreConfig::Discard => {
            return Err(laravel::abort_with(
                500,
                format!("the captcha store `{name}` is `discard`, which keeps nothing: every check would fail"),
            ));
        }
        StoreConfig::Failover(_) => {
            return Err(laravel::abort_with(
                500,
                format!(
                    "the captcha store `{name}` is a failover store, which can answer from different stores per \
                 operation; set CAPTCHA_STORE to one shared store"
                ),
            ));
        }
        StoreConfig::Memory if production && !captcha.single_process => {
            return Err(laravel::abort_with(
                500,
                format!(
                    "the captcha store `{name}` keeps challenges in this process's memory; set CAPTCHA_STORE to a shared \
                 store (redis, database), or CAPTCHA_SINGLE_PROCESS=true if the app runs as one process"
                ),
            ));
        }
        #[cfg(feature = "database")]
        StoreConfig::Database(database) if production => {
            check_database_store(app, name, database).await?;
        }
        #[cfg(not(feature = "database"))]
        StoreConfig::Database(_) if production => {
            return Err(laravel::abort_with(
                500,
                format!("enable laravel-rust-captcha's `database` feature to use captcha store `{name}` in production"),
            ));
        }
        _ => {}
    }
    // Laravel 0.2 exposes neither the resolved backend's identity nor registered driver overrides.
    if production && !matches!(store, StoreConfig::Memory) && !captcha.trust_store {
        return Err(laravel::abort_with(
            500,
            format!(
                "the captcha store `{name}` requires CAPTCHA_TRUST_STORE=true in production; verify the resolved store's atomic operations before opting in"
            ),
        ));
    }
    Ok(())
}

/// Require writer reads because Laravel's database cache may use a replica for lookups.
/// See [laravel/rust-framework#847](https://github.com/laravel/rust-framework/issues/847).
#[cfg(feature = "database")]
async fn check_database_store(
    app: &Container,
    store: &str,
    settings: &laravel::config::cache::DatabaseStore,
) -> laravel::Result<()> {
    use laravel::db::{DatabaseManager, Driver};

    let manager = app.resolve::<DatabaseManager>().await?;
    let default = manager.default_connection_name();
    let name = settings.connection.as_deref().unwrap_or(&default);
    let config = manager.configuration(name)?;
    if config.read.is_some() {
        return Err(laravel::abort_with(
            500,
            format!(
                "the captcha store `{store}` uses a database connection with read replicas. Use a writer-only connection for the captcha store, or Redis."
            ),
        ));
    }
    if name == default && manager.connection(name)?.driver() == Driver::Sqlite {
        return Err(laravel::abort_with(
            500,
            format!(
                "the captcha store `{store}` uses the application's SQLite connection. Give the captcha store a separate SQLite file, or use Redis."
            ),
        ));
    }
    let connection = manager.connection(name)?;
    if connection.driver() == Driver::Sqlite {
        let separate_file = || laravel::abort_with(500, "the captcha store must use a separate SQLite file");
        if name == default {
            return Err(separate_file());
        }
        let file = sqlite_file(&connection).await?.ok_or_else(separate_file)?;
        let default_connection = manager.connection(&default)?;
        if default_connection.driver() == Driver::Sqlite
            && let Some(default_file) = sqlite_file(&default_connection).await?
            && same_sqlite_file(&file, &default_file)?
        {
            return Err(separate_file());
        }
    }
    Ok(())
}

/// Paths are canonical. On Unix, require file identities to rule out hard links.
#[cfg(feature = "database")]
fn same_sqlite_file(first: &std::path::Path, second: &std::path::Path) -> laravel::Result<bool> {
    if first == second {
        return Ok(true);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let identity_error = |error| {
            laravel::abort_with(
                500,
                format!("could not verify SQLite database file separation: {error}"),
            )
        };
        let first = std::fs::metadata(first).map_err(identity_error)?;
        let second = std::fs::metadata(second).map_err(identity_error)?;
        Ok(first.dev() == second.dev() && first.ino() == second.ino())
    }

    #[cfg(not(unix))]
    {
        Ok(false)
    }
}

/// Read the writer's actual SQLite filename, including URL decoding, relative paths and overrides
/// resolved by the framework. SQLite returns an empty filename for an in-memory database.
#[cfg(feature = "database")]
async fn sqlite_file(connection: &laravel::db::Connection) -> laravel::Result<Option<std::path::PathBuf>> {
    let bytes = connection
        .query("SELECT CAST(file AS BLOB) FROM pragma_database_list WHERE name = 'main'")
        .use_write_connection()
        .scalar::<Vec<u8>>()
        .await?;
    bytes
        .filter(|bytes| !bytes.is_empty())
        .map(sqlite_path_from_bytes)
        .transpose()?
        .map(|path| {
            std::fs::canonicalize(path).map_err(|error| {
                laravel::abort_with(500, format!("could not resolve a SQLite database filename: {error}"))
            })
        })
        .transpose()
}

#[cfg(feature = "database")]
fn sqlite_path_from_bytes(bytes: Vec<u8>) -> laravel::Result<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }

    #[cfg(not(unix))]
    {
        String::from_utf8(bytes)
            .map(std::path::PathBuf::from)
            .map_err(|error| laravel::abort_with(500, format!("could not decode a SQLite database filename: {error}")))
    }
}

#[cfg(all(test, feature = "database", unix))]
mod tests {
    use super::same_sqlite_file;
    use std::fs::{File, hard_link, remove_file};

    #[test]
    fn sqlite_file_identity_requires_metadata_for_distinct_paths() -> std::io::Result<()> {
        let files = tempfile::tempdir()?;
        let first = files.path().join("app.sqlite");
        let second = files.path().join("cache.sqlite");
        let alias = files.path().join("alias.sqlite");
        File::create(&first)?;
        File::create(&second)?;
        hard_link(&first, &alias)?;
        let first = first.canonicalize()?;
        let second = second.canonicalize()?;
        let alias = alias.canonicalize()?;

        assert!(matches!(same_sqlite_file(&first, &first), Ok(true)));
        assert!(matches!(same_sqlite_file(&first, &alias), Ok(true)));
        assert!(matches!(same_sqlite_file(&first, &second), Ok(false)));

        // The file can disappear after canonicalization but before the identity check.
        remove_file(&second)?;
        assert!(same_sqlite_file(&first, &second).is_err());
        assert!(same_sqlite_file(&second, &first).is_err());
        Ok(())
    }
}

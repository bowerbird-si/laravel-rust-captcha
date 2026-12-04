//! Check the final global input middleware without replacing anyone's exemptions.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use laravel::axum::body::Body;
use laravel::axum::extract::FromRequest;
use laravel::axum::http::{self, StatusCode};
use laravel::axum::routing::Route;
use laravel::http::{Json, Middleware, Next, Request, Response};
use serde_json::{Map, Value};
use tower::{Layer, ServiceExt};

use crate::CaptchaConfig;

// Laravel assembles the global group after provider registration and with_middleware. Capture the
// inner service then, so boot can exercise the actual normalizers with an in-process request.
#[derive(Clone, Default)]
pub(crate) struct InputProbe(Arc<Mutex<Option<Route>>>);

impl Layer<Route> for InputProbe {
    type Service = Route;

    fn layer(&self, inner: Route) -> Route {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(inner.clone());
        inner
    }
}

#[derive(Clone)]
struct ExpectedInput(Map<String, Value>);

pub(crate) struct CheckInput;

impl Middleware for CheckInput {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let Some(expected) = request.extension::<ExpectedInput>().cloned() else {
            return Ok(next.run(request).await);
        };

        // This request stops here. Only the private extension, not an HTTP header, selects it.
        let Json(actual) = Json::<Map<String, Value>>::from_request(request.into_http(), &()).await?;
        let mut response = http::Response::new(Body::empty());
        if actual == expected.0 {
            response.extensions_mut().insert(InputPreserved);
        }
        Ok(Response::from_http(response))
    }
}

#[derive(Clone)]
struct InputPreserved;

impl InputProbe {
    pub(crate) async fn check(&self, config: &CaptchaConfig, app_url: &str) -> laravel::Result<()> {
        let error = || {
            laravel::abort_with(
                500,
                "the captcha could not verify input exemptions; exempt its answer and key fields from \
                 TrimStrings and ConvertEmptyStringsToNull in the application's with_middleware callback",
            )
        };
        let route = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(error)?;

        for sample in [" captcha probe ", ""] {
            // The normalizers compare dot paths literally. A dotted key also tests that exact path.
            let expected: Map<_, _> = config
                .answer_fields
                .iter()
                .chain([&config.key_field])
                .map(|field| (field.clone(), Value::from(sample)))
                .collect();
            let request = http::Request::builder()
                .uri(app_url)
                .header("content-type", "application/json")
                .extension(ExpectedInput(expected.clone()))
                .body(Body::from(Value::Object(expected).to_string()))
                .map_err(|_| error())?;
            let result = tokio::time::timeout(Duration::from_secs(2), route.clone().oneshot(request)).await;
            if !matches!(result, Ok(Ok(response))
                if response.status() == StatusCode::OK && response.extensions().get::<InputPreserved>().is_some())
            {
                return Err(error());
            }
        }
        Ok(())
    }
}

//! Authenticated HTTP gateway primitives for `ForgeServe`.

use std::{
    collections::HashMap,
    fmt,
    future::Future,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{
    Extension, Json, Router,
    body::Body,
    extract::{ConnectInfo, State},
    http::{Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use forgeserve_core::ModelRecord;
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;
use tower_http::limit::RequestBodyLimitLayer;

/// Generates a printable API credential using operating-system randomness.
///
/// # Errors
///
/// Returns an error when the operating system random source is unavailable.
pub fn generate_api_key() -> Result<String, getrandom::Error> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)?;
    let mut key = String::from("fs_");
    for byte in bytes {
        use std::fmt::Write;
        write!(&mut key, "{byte:02x}").expect("writing into a string cannot fail");
    }
    Ok(key)
}

/// A shareable, in-memory snapshot of gateway request admission.
#[derive(Clone, Default)]
pub struct GatewayMetrics {
    state: Arc<GatewayMetricsState>,
}

#[derive(Default)]
struct GatewayMetricsState {
    active: AtomicUsize,
    queued: AtomicUsize,
    completed: AtomicU64,
    rejected: AtomicU64,
    active_clients: Mutex<HashMap<IpAddr, usize>>,
}

/// Counts collected while a local gateway is running.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct GatewayMetricsSnapshot {
    pub active_requests: usize,
    pub active_clients: usize,
    pub queued_requests: usize,
    pub completed_requests: u64,
    pub rejected_requests: u64,
}

impl GatewayMetrics {
    /// Returns the current request-admission counters.
    #[must_use]
    pub fn snapshot(&self) -> GatewayMetricsSnapshot {
        GatewayMetricsSnapshot {
            active_requests: self.state.active.load(Ordering::Relaxed),
            active_clients: self
                .state
                .active_clients
                .lock()
                .map_or(0, |clients| clients.len()),
            queued_requests: self.state.queued.load(Ordering::Relaxed),
            completed_requests: self.state.completed.load(Ordering::Relaxed),
            rejected_requests: self.state.rejected.load(Ordering::Relaxed),
        }
    }

    fn begin_request(
        &self,
        permit: tokio::sync::OwnedSemaphorePermit,
        client: Option<SocketAddr>,
    ) -> ActiveRequest {
        self.state.active.fetch_add(1, Ordering::Relaxed);
        let client = client.map(|client| client.ip());
        if let Some(client) = client
            && let Ok(mut clients) = self.state.active_clients.lock()
        {
            *clients.entry(client).or_default() += 1;
        }
        ActiveRequest {
            metrics: self.clone(),
            permit,
            client,
        }
    }

    fn reject_request(&self) {
        self.state.rejected.fetch_add(1, Ordering::Relaxed);
    }

    fn try_queue(&self, limit: usize) -> Option<QueuedRequest> {
        self.state
            .queued
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |queued| {
                (queued < limit).then_some(queued + 1)
            })
            .is_ok()
            .then(|| QueuedRequest {
                metrics: self.clone(),
            })
    }
}

struct QueuedRequest {
    metrics: GatewayMetrics,
}

impl Drop for QueuedRequest {
    fn drop(&mut self) {
        self.metrics.state.queued.fetch_sub(1, Ordering::Relaxed);
    }
}

struct ActiveRequest {
    metrics: GatewayMetrics,
    permit: tokio::sync::OwnedSemaphorePermit,
    client: Option<IpAddr>,
}

impl Drop for ActiveRequest {
    fn drop(&mut self) {
        let _ = &self.permit;
        self.metrics.state.active.fetch_sub(1, Ordering::Relaxed);
        self.metrics.state.completed.fetch_add(1, Ordering::Relaxed);
        if let Some(client) = self.client
            && let Ok(mut clients) = self.metrics.state.active_clients.lock()
            && let Some(count) = clients.get_mut(&client)
        {
            *count -= 1;
            if *count == 0 {
                clients.remove(&client);
            }
        }
    }
}

/// Safe defaults for the local API gateway.
#[derive(Clone)]
pub struct GatewayConfig {
    api_key: String,
    pub max_request_bytes: usize,
    backend: Option<reqwest::Url>,
    backend_api_key: Option<String>,
    backend_model: Option<String>,
    exposed_models: Option<Vec<String>>,
    max_concurrent_requests: usize,
    max_queued_requests: usize,
    request_timeout: Duration,
}

impl GatewayConfig {
    /// Creates a gateway configuration with the supplied credential.
    ///
    /// # Errors
    ///
    /// Returns an error when the API key is empty or the request limit is zero.
    pub fn new(api_key: impl Into<String>, max_request_bytes: usize) -> Result<Self, GatewayError> {
        let api_key = api_key.into();
        if api_key.trim().is_empty() {
            return Err(GatewayError::MissingApiKey);
        }
        if max_request_bytes == 0 {
            return Err(GatewayError::InvalidRequestLimit);
        }
        Ok(Self {
            api_key,
            max_request_bytes,
            backend: None,
            backend_api_key: None,
            backend_model: None,
            exposed_models: None,
            max_concurrent_requests: 1,
            max_queued_requests: 0,
            request_timeout: Duration::from_secs(120),
        })
    }

    /// Adds an explicitly selected OpenAI-compatible inference backend.
    ///
    /// # Errors
    ///
    /// Returns an error when the address is malformed or embeds credentials.
    pub fn with_backend(mut self, backend: &str) -> Result<Self, GatewayError> {
        let backend = reqwest::Url::parse(backend).map_err(|_| GatewayError::InvalidBackend)?;
        if !backend.username().is_empty() || backend.password().is_some() {
            return Err(GatewayError::InvalidBackend);
        }
        self.backend = Some(backend);
        Ok(self)
    }

    /// Adds a credential for the explicitly selected inference backend.
    ///
    /// # Errors
    ///
    /// Returns an error when the credential is empty or a backend has not been selected.
    pub fn with_backend_api_key(
        mut self,
        api_key: impl Into<String>,
    ) -> Result<Self, GatewayError> {
        let api_key = api_key.into();
        if api_key.trim().is_empty() {
            return Err(GatewayError::MissingBackendApiKey);
        }
        if self.backend.is_none() {
            return Err(GatewayError::BackendNotConfigured);
        }
        self.backend_api_key = Some(api_key);
        Ok(self)
    }

    /// Replaces the client-facing model name before the request reaches the selected backend.
    ///
    /// This is intended for explicitly selected local backends whose native model identifier differs
    /// from the identifier exposed by `ForgeServe`.
    #[must_use]
    pub fn with_backend_model(mut self, model: impl Into<String>) -> Self {
        self.backend_model = Some(model.into());
        self
    }

    /// Replaces the registered-model listing with explicit model identifiers for this gateway.
    #[must_use]
    pub fn with_exposed_models(mut self, models: Vec<String>) -> Self {
        self.exposed_models = Some(models);
        self
    }

    /// Sets the maximum number of chat completions forwarded at once.
    ///
    /// # Errors
    ///
    /// Returns an error when the limit is zero.
    pub fn with_max_concurrent_requests(mut self, limit: usize) -> Result<Self, GatewayError> {
        if limit == 0 {
            return Err(GatewayError::InvalidConcurrencyLimit);
        }
        self.max_concurrent_requests = limit;
        Ok(self)
    }

    /// Sets the number of requests allowed to wait for an inference slot.
    #[must_use]
    pub fn with_max_queued_requests(mut self, limit: usize) -> Self {
        self.max_queued_requests = limit;
        self
    }

    /// Sets the upstream request timeout.
    ///
    /// # Errors
    ///
    /// Returns an error when the timeout is zero.
    pub fn with_request_timeout(mut self, timeout: Duration) -> Result<Self, GatewayError> {
        if timeout.is_zero() {
            return Err(GatewayError::InvalidRequestTimeout);
        }
        self.request_timeout = timeout;
        Ok(self)
    }
}

impl fmt::Debug for GatewayConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GatewayConfig")
            .field("api_key", &"[redacted]")
            .field("max_request_bytes", &self.max_request_bytes)
            .field("backend", &self.backend)
            .field("backend_model", &self.backend_model)
            .field("exposed_models", &self.exposed_models)
            .field("max_concurrent_requests", &self.max_concurrent_requests)
            .field("max_queued_requests", &self.max_queued_requests)
            .field("request_timeout", &self.request_timeout)
            .field(
                "backend_api_key",
                &self.backend_api_key.as_ref().map(|_| "[redacted]"),
            )
            .finish()
    }
}

/// API gateway configuration errors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GatewayError {
    MissingApiKey,
    InvalidRequestLimit,
    InvalidAddress,
    UnrestrictedAddress,
    InvalidBackend,
    MissingBackendApiKey,
    BackendNotConfigured,
    InvalidConcurrencyLimit,
    InvalidRequestTimeout,
}

impl fmt::Display for GatewayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingApiKey => write!(formatter, "an API key is required"),
            Self::InvalidRequestLimit => {
                write!(formatter, "request limit must be greater than zero")
            }
            Self::InvalidAddress => {
                write!(formatter, "listener address must be an IP address and port")
            }
            Self::UnrestrictedAddress => write!(
                formatter,
                "binding all interfaces requires explicit LAN support"
            ),
            Self::InvalidBackend => write!(
                formatter,
                "backend must be a valid URL without embedded credentials"
            ),
            Self::MissingBackendApiKey => write!(formatter, "backend API key cannot be empty"),
            Self::BackendNotConfigured => {
                write!(
                    formatter,
                    "a backend URL is required before setting its API key"
                )
            }
            Self::InvalidConcurrencyLimit => {
                write!(formatter, "concurrency limit must be greater than zero")
            }
            Self::InvalidRequestTimeout => {
                write!(formatter, "request timeout must be greater than zero")
            }
        }
    }
}

impl std::error::Error for GatewayError {}

#[derive(Clone)]
struct GatewayState {
    api_key: String,
    models: Vec<String>,
    backend: Option<reqwest::Url>,
    backend_api_key: Option<String>,
    backend_model: Option<String>,
    client: reqwest::Client,
    requests: Arc<Semaphore>,
    max_queued_requests: usize,
    metrics: GatewayMetrics,
}

/// Builds a local API router. `/health` and `/ready` do not disclose model data; every `/v1`
/// endpoint requires a bearer credential.
///
/// # Panics
///
/// Panics only if `reqwest` rejects the fixed client configuration constructed from a non-zero
/// timeout that `GatewayConfig` has already validated.
pub fn router(config: GatewayConfig, registered_models: Vec<ModelRecord>) -> Router {
    router_with_metrics(config, registered_models, GatewayMetrics::default())
}

/// Builds a local API router and updates the supplied request metrics.
///
/// # Panics
///
/// Panics only if `reqwest` rejects the fixed client configuration constructed from a non-zero
/// timeout that `GatewayConfig` has already validated.
pub fn router_with_metrics(
    config: GatewayConfig,
    registered_models: Vec<ModelRecord>,
    metrics: GatewayMetrics,
) -> Router {
    let request_limit = config.max_request_bytes;
    let model_ids = config.exposed_models.unwrap_or_else(|| {
        registered_models
            .into_iter()
            .map(|model| model.id)
            .collect()
    });
    let state = Arc::new(GatewayState {
        api_key: config.api_key,
        models: model_ids,
        backend: config.backend,
        backend_api_key: config.backend_api_key,
        backend_model: config.backend_model,
        client: reqwest::Client::builder()
            .timeout(config.request_timeout)
            .build()
            .expect("fixed local gateway client configuration is valid"),
        requests: Arc::new(Semaphore::new(config.max_concurrent_requests)),
        max_queued_requests: config.max_queued_requests,
        metrics,
    });
    let protected = Router::new()
        .route("/models", get(models))
        .route("/metrics", get(metrics_endpoint))
        .route("/chat/completions", post(chat_completions))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_bearer_key,
        ));

    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .nest("/v1", protected)
        .layer(RequestBodyLimitLayer::new(request_limit))
        .with_state(state)
}

/// Serves the gateway on an already bound listener until the listener is shut down.
///
/// # Errors
///
/// Returns an error when the HTTP server cannot continue accepting requests.
pub async fn serve(
    listener: tokio::net::TcpListener,
    config: GatewayConfig,
    models: Vec<ModelRecord>,
) -> Result<(), std::io::Error> {
    serve_with_metrics(listener, config, models, GatewayMetrics::default()).await
}

/// Serves the gateway on an already bound listener while updating the supplied metrics.
///
/// # Errors
///
/// Returns an error when the HTTP server cannot continue accepting requests.
pub async fn serve_with_metrics(
    listener: tokio::net::TcpListener,
    config: GatewayConfig,
    models: Vec<ModelRecord>,
    metrics: GatewayMetrics,
) -> Result<(), std::io::Error> {
    axum::serve(
        listener,
        router_with_metrics(config, models, metrics)
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
}

/// Serves the gateway until the supplied shutdown future completes.
///
/// # Errors
///
/// Returns an error when the HTTP server cannot continue accepting requests.
pub async fn serve_until<F>(
    listener: tokio::net::TcpListener,
    config: GatewayConfig,
    models: Vec<ModelRecord>,
    shutdown: F,
) -> Result<(), std::io::Error>
where
    F: Future<Output = ()> + Send + 'static,
{
    serve_until_with_metrics(
        listener,
        config,
        models,
        GatewayMetrics::default(),
        shutdown,
    )
    .await
}

/// Serves the gateway until shutdown while updating the supplied metrics.
///
/// # Errors
///
/// Returns an error when the HTTP server cannot continue accepting requests.
pub async fn serve_until_with_metrics<F>(
    listener: tokio::net::TcpListener,
    config: GatewayConfig,
    models: Vec<ModelRecord>,
    metrics: GatewayMetrics,
    shutdown: F,
) -> Result<(), std::io::Error>
where
    F: Future<Output = ()> + Send + 'static,
{
    axum::serve(
        listener,
        router_with_metrics(config, models, metrics)
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await
}

/// Parses a listener address and requires an explicit LAN opt-in for non-loopback exposure.
///
/// # Errors
///
/// Returns an error when the address is malformed or a non-loopback listener was not explicitly
/// enabled.
pub fn gateway_address(address: &str, allow_lan: bool) -> Result<SocketAddr, GatewayError> {
    let address: SocketAddr = address.parse().map_err(|_| GatewayError::InvalidAddress)?;
    if !allow_lan && !address.ip().is_loopback() {
        return Err(GatewayError::UnrestrictedAddress);
    }
    Ok(address)
}

/// Parses a loopback-only listener address.
///
/// # Errors
///
/// Returns an error when the address is malformed or exposes a non-loopback listener.
pub fn local_address(address: &str) -> Result<SocketAddr, GatewayError> {
    gateway_address(address, false)
}

async fn health() -> &'static str {
    "ok"
}

async fn ready(State(state): State<Arc<GatewayState>>) -> StatusCode {
    if state.backend.is_some() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn models(State(state): State<Arc<GatewayState>>) -> Json<ModelList> {
    Json(ModelList {
        object: "list",
        data: state
            .models
            .iter()
            .map(|model| ModelDescription {
                id: model.clone(),
                object: "model",
                owned_by: "local",
            })
            .collect(),
    })
}

async fn metrics_endpoint(State(state): State<Arc<GatewayState>>) -> Json<GatewayMetricsSnapshot> {
    Json(state.metrics.snapshot())
}

async fn chat_completions(
    State(state): State<Arc<GatewayState>>,
    client: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(mut payload): Json<Value>,
) -> Response {
    let Some(backend) = &state.backend else {
        return unavailable();
    };
    let permit = if let Ok(permit) = Arc::clone(&state.requests).try_acquire_owned() {
        permit
    } else {
        let Some(queued_request) = state.metrics.try_queue(state.max_queued_requests) else {
            state.metrics.reject_request();
            return too_many_requests();
        };
        let permit = Arc::clone(&state.requests).acquire_owned().await;
        drop(queued_request);
        match permit {
            Ok(permit) => permit,
            Err(_) => return unavailable(),
        }
    };
    let active_request = state
        .metrics
        .begin_request(permit, client.map(|Extension(ConnectInfo(client))| client));
    let Ok(url) = backend.join("v1/chat/completions") else {
        return bad_gateway();
    };
    if let Some(model) = &state.backend_model
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("model".to_owned(), Value::String(model.clone()));
    }
    let mut request = state.client.post(url).json(&payload);
    if let Some(api_key) = &state.backend_api_key {
        request = request.bearer_auth(api_key);
    }
    let Ok(response) = request.send().await else {
        return bad_gateway();
    };
    let status =
        StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    if payload
        .get("stream")
        .and_then(Value::as_bool)
        .is_some_and(|stream| stream)
        && status.is_success()
    {
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .cloned()
            .unwrap_or_else(|| header::HeaderValue::from_static("text/event-stream"));
        return Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from_stream(response.bytes_stream().map(
                move |item| {
                    let _ = &active_request;
                    item
                },
            )))
            .unwrap_or_else(|_| bad_gateway());
    }
    let response = match response.json::<Value>().await {
        Ok(payload) => (status, Json(payload)).into_response(),
        Err(_) => bad_gateway(),
    };
    drop(active_request);
    response
}

fn unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(ApiError {
            object: "error",
            message: "No inference engine is ready to serve requests.",
            error_type: "server_unavailable",
        }),
    )
        .into_response()
}

fn bad_gateway() -> Response {
    (
        StatusCode::BAD_GATEWAY,
        Json(ApiError {
            object: "error",
            message: "Configured inference engine could not complete the request.",
            error_type: "engine_unavailable",
        }),
    )
        .into_response()
}

fn too_many_requests() -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(ApiError {
            object: "error",
            message: "The local inference engine is at its configured request limit.",
            error_type: "rate_limit_error",
        }),
    )
        .into_response()
}

async fn require_bearer_key(
    State(state): State<Arc<GatewayState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let authorized = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|token| bool::from(token.as_bytes().ct_eq(state.api_key.as_bytes())));
    if authorized {
        next.run(request).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(ApiError {
                object: "error",
                message: "Missing or invalid API key.",
                error_type: "authentication_error",
            }),
        )
            .into_response()
    }
}

#[derive(Serialize)]
struct ModelList {
    object: &'static str,
    data: Vec<ModelDescription>,
}

#[derive(Serialize)]
struct ModelDescription {
    id: String,
    object: &'static str,
    owned_by: &'static str,
}

#[derive(Serialize)]
struct ApiError {
    object: &'static str,
    message: &'static str,
    #[serde(rename = "type")]
    error_type: &'static str,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{
        Json, Router,
        body::Body,
        extract::State,
        http::{Request, StatusCode},
        routing::post,
    };
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tokio::sync::{Semaphore, mpsc};
    use tower::ServiceExt;

    use super::{GatewayConfig, GatewayError, GatewayMetrics, gateway_address, router};

    #[test]
    fn non_loopback_listener_requires_explicit_lan_access() {
        assert!(matches!(
            gateway_address("0.0.0.0:9931", false),
            Err(GatewayError::UnrestrictedAddress)
        ));
        assert!(gateway_address("0.0.0.0:9931", true).is_ok());
        assert!(gateway_address("127.0.0.1:9931", false).is_ok());
    }

    #[tokio::test]
    async fn health_is_public_but_models_need_a_key() {
        let app = router(
            GatewayConfig::new("test-key", 1024).expect("config"),
            Vec::new(),
        );

        let health = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(health.status(), StatusCode::OK);

        let models = app
            .oneshot(
                Request::builder()
                    .uri("/v1/models")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(models.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn authenticated_models_response_uses_openai_shape() {
        let app = router(
            GatewayConfig::new("test-key", 1024).expect("config"),
            Vec::new(),
        );
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/v1/models")
                    .header("authorization", "Bearer test-key")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        assert_eq!(bytes, r#"{"object":"list","data":[]}"#);
    }

    #[tokio::test]
    async fn metrics_require_authentication_and_start_empty() {
        let app = router(
            GatewayConfig::new("test-key", 1024).expect("config"),
            Vec::new(),
        );
        let unauthorized = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/metrics")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/v1/metrics")
                    .header("authorization", "Bearer test-key")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let metrics: Value = serde_json::from_slice(&bytes).expect("metrics JSON");
        assert_eq!(metrics["active_requests"], 0);
        assert_eq!(metrics["completed_requests"], 0);
        assert_eq!(metrics["rejected_requests"], 0);
    }

    #[tokio::test]
    async fn metrics_follow_admitted_and_rejected_request_lifetimes() {
        let metrics = GatewayMetrics::default();
        let semaphore = Arc::new(Semaphore::new(1));
        let permit = Arc::clone(&semaphore)
            .try_acquire_owned()
            .expect("available permit");
        let active = metrics.begin_request(permit, None);
        assert_eq!(metrics.snapshot().active_requests, 1);

        metrics.reject_request();
        drop(active);

        assert_eq!(metrics.snapshot().active_requests, 0);
        assert_eq!(metrics.snapshot().completed_requests, 1);
        assert_eq!(metrics.snapshot().rejected_requests, 1);
    }

    #[tokio::test]
    async fn metrics_count_distinct_active_client_addresses() {
        let metrics = GatewayMetrics::default();
        let semaphore = Arc::new(Semaphore::new(2));
        let first = metrics.begin_request(
            Arc::clone(&semaphore)
                .try_acquire_owned()
                .expect("first permit"),
            Some("127.0.0.1:40001".parse().expect("first address")),
        );
        let second = metrics.begin_request(
            Arc::clone(&semaphore)
                .try_acquire_owned()
                .expect("second permit"),
            Some("127.0.0.1:40002".parse().expect("second address")),
        );
        assert_eq!(metrics.snapshot().active_clients, 1);

        drop(first);
        assert_eq!(metrics.snapshot().active_clients, 1);
        drop(second);
        assert_eq!(metrics.snapshot().active_clients, 0);
    }

    #[test]
    fn queued_request_slot_is_bounded_and_released_on_drop() {
        let metrics = GatewayMetrics::default();
        let queued = metrics.try_queue(1).expect("queue slot");
        assert_eq!(metrics.snapshot().queued_requests, 1);
        assert!(metrics.try_queue(1).is_none());

        drop(queued);

        assert_eq!(metrics.snapshot().queued_requests, 0);
        assert!(metrics.try_queue(1).is_some());
    }

    #[tokio::test]
    async fn chat_is_not_faked_before_an_engine_is_ready() {
        let app = router(
            GatewayConfig::new("test-key", 1024).expect("config"),
            Vec::new(),
        );
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/chat/completions")
                    .header("authorization", "Bearer test-key")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn readiness_requires_a_configured_backend() {
        let app = router(
            GatewayConfig::new("test-key", 1024)
                .expect("config")
                .with_backend("http://127.0.0.1:9932")
                .expect("backend"),
            Vec::new(),
        );
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/ready")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[test]
    fn gateway_rejects_zero_limits() {
        let config = GatewayConfig::new("test-key", 1024).expect("config");
        assert!(matches!(
            config.clone().with_max_concurrent_requests(0),
            Err(GatewayError::InvalidConcurrencyLimit)
        ));
        assert!(matches!(
            config.with_request_timeout(std::time::Duration::ZERO),
            Err(GatewayError::InvalidRequestTimeout)
        ));
    }

    #[tokio::test]
    async fn proxy_preserves_tool_call_payloads() {
        let (payload_sender, mut payload_receiver) = mpsc::channel(1);
        let backend = Router::new()
            .route("/v1/chat/completions", post(tool_call_backend))
            .with_state(payload_sender);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("backend listener");
        let address = listener.local_addr().expect("backend address");
        tokio::spawn(async move {
            axum::serve(listener, backend)
                .await
                .expect("backend server");
        });
        let app = router(
            GatewayConfig::new("test-key", 1024)
                .expect("config")
                .with_backend(&format!("http://{address}"))
                .expect("backend")
                .with_backend_model("ollama-model"),
            Vec::new(),
        );
        let request_payload = json!({
            "model": "local-tool-model",
            "messages": [{"role": "user", "content": "What is the weather?"}],
            "tools": [{
                "type": "function",
                "function": {
                    "name": "weather",
                    "description": "Read the weather.",
                    "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}
                }
            }]
        });
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/chat/completions")
                    .header("authorization", "Bearer test-key")
                    .header("content-type", "application/json")
                    .body(Body::from(request_payload.to_string()))
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        let mut expected_payload = request_payload;
        expected_payload["model"] = Value::String("ollama-model".to_owned());
        assert_eq!(payload_receiver.recv().await, Some(expected_payload));
        let body = response
            .into_body()
            .collect()
            .await
            .expect("response body")
            .to_bytes();
        let response_payload: Value = serde_json::from_slice(&body).expect("JSON response");
        assert_eq!(
            response_payload["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "weather"
        );
    }

    async fn tool_call_backend(
        State(payload_sender): State<mpsc::Sender<Value>>,
        Json(payload): Json<Value>,
    ) -> Json<Value> {
        payload_sender
            .send(payload)
            .await
            .expect("payload receiver");
        Json(json!({
            "id": "chatcmpl-tool",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "tool_calls": [{
                        "id": "call_weather",
                        "type": "function",
                        "function": {"name": "weather", "arguments": "{\\\"city\\\":\\\"Chennai\\\"}"}
                    }]
                },
                "finish_reason": "tool_calls"
            }]
        }))
    }
}

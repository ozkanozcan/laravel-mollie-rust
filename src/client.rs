//! The Mollie client: authentication, retries, idempotency and request plumbing.

use std::fmt;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::config::{MollieConfig, is_access_token};
use crate::error::{ApiError, Error, Result};
use crate::retry::RetryPolicy;
use crate::transport::{Body, HttpRequest, HttpResponse, ReqwestTransport, Transport};

/// The header carrying the idempotency key.
pub const IDEMPOTENCY_HEADER: &str = "Idempotency-Key";

/// The version sent in the `User-Agent` (`MollieLaravel/x.y.z` in the PHP package).
pub const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");

struct Inner {
    config: MollieConfig,
    transport: Arc<dyn Transport>,
    retry: RetryPolicy,
}

/// Per-handle settings: the `with_*` methods return a new handle carrying them, so concurrent
/// tasks never see each other's token, test mode or headers.
#[derive(Clone)]
pub(crate) struct Scope {
    pub(crate) token: String,
    pub(crate) testmode: Option<bool>,
    pub(crate) headers: Vec<(String, String)>,
}

/// An async Mollie API client, the counterpart of `Mollie\Api\MollieApiClient`.
///
/// Cloning is cheap: clones share the HTTP connection pool and the configuration. Use
/// [`with_token`](Self::with_token) to act for another merchant (Mollie Connect), and
/// [`with_testmode`](Self::with_testmode) for test data with an access token.
///
/// ```no_run
/// # async fn run() -> laravel_mollie::Result<()> {
/// use laravel_mollie::{Amount, CreatePayment, MollieClient, MollieConfig};
///
/// let mollie = MollieClient::new(MollieConfig::new("test_dHar4XY7LxsDOtmnkVtjNVWXLSlXsM"))?;
/// let payment = mollie
///     .create_payment(&CreatePayment::new(Amount::new("EUR", "10.00"), "Order 12345", "https://shop.example/return"))
///     .await?;
/// println!("{}", payment.checkout_url().unwrap_or_default());
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct MollieClient {
    inner: Arc<Inner>,
    pub(crate) scope: Scope,
}

impl fmt::Debug for MollieClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MollieClient")
            .field("config", &self.inner.config)
            .field("testmode", &self.scope.testmode)
            .finish_non_exhaustive()
    }
}

/// Builds a [`MollieClient`] with a custom transport or retry policy.
#[derive(Clone)]
pub struct MollieClientBuilder {
    config: MollieConfig,
    transport: Option<Arc<dyn Transport>>,
    validate: bool,
}

impl fmt::Debug for MollieClientBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MollieClientBuilder")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl MollieClientBuilder {
    /// Use another transport (the SDK's `HttpAdapterContract`).
    #[must_use]
    pub fn transport(mut self, transport: impl Transport) -> Self {
        self.transport = Some(Arc::new(transport));
        self
    }

    /// Use a shared transport.
    #[must_use]
    pub fn shared_transport(mut self, transport: Arc<dyn Transport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// Override the retry policy.
    #[must_use]
    pub fn retry_policy(mut self, policy: RetryPolicy) -> Self {
        self.config.retry = policy;
        self
    }

    /// Allow an empty API key, for clients that set a token per call with
    /// [`MollieClient::with_token`].
    #[must_use]
    pub fn without_key_check(mut self) -> Self {
        self.validate = false;
        self
    }

    /// Build the client.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] for a missing key or when the HTTP client cannot be built.
    pub fn build(self) -> Result<MollieClient> {
        if self.validate && self.config.key.trim().is_empty() {
            return Err(Error::Config(
                "no API key or access token is set (MOLLIE_KEY)".to_owned(),
            ));
        }

        let transport = match self.transport {
            Some(transport) => transport,
            None => Arc::new(ReqwestTransport::new(&self.config)?),
        };

        Ok(MollieClient {
            scope: Scope {
                token: self.config.key.trim().to_owned(),
                testmode: self.config.testmode,
                headers: Vec::new(),
            },
            inner: Arc::new(Inner {
                retry: self.config.retry,
                config: self.config,
                transport,
            }),
        })
    }
}

/// How a request authenticates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Auth {
    /// The handle's API key or access token.
    Bearer,
    /// A ready `Basic ...` header value (OAuth client credentials).
    Basic(String),
}

/// A request before authentication and retries.
#[derive(Debug, Clone)]
pub(crate) struct ApiRequest {
    pub(crate) method: &'static str,
    /// A path like `v2/payments`, or an absolute URL.
    pub(crate) path: String,
    pub(crate) query: Vec<(String, String)>,
    pub(crate) json: Option<Value>,
    pub(crate) form: Option<Vec<(String, String)>>,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) auth: Auth,
}

impl ApiRequest {
    pub(crate) fn new(method: &'static str, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            query: Vec::new(),
            json: None,
            form: None,
            headers: Vec::new(),
            auth: Auth::Bearer,
        }
    }

    pub(crate) fn get(path: impl Into<String>) -> Self {
        Self::new("GET", path)
    }

    pub(crate) fn post(path: impl Into<String>) -> Self {
        Self::new("POST", path)
    }

    pub(crate) fn patch(path: impl Into<String>) -> Self {
        Self::new("PATCH", path)
    }

    pub(crate) fn delete(path: impl Into<String>) -> Self {
        Self::new("DELETE", path)
    }

    /// Attach a JSON body.
    pub(crate) fn json(mut self, body: &impl Serialize) -> Result<Self> {
        self.json = Some(serde_json::to_value(body).map_err(|error| Error::invalid(error.to_string()))?);
        Ok(self)
    }

    pub(crate) fn query(mut self, query: &crate::types::Query) -> Self {
        self.query.extend(query.pairs().iter().cloned());
        self
    }
}

impl MollieClient {
    /// Build a client with the default `reqwest` transport.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] when no key is set or the HTTP client cannot be built.
    pub fn new(config: MollieConfig) -> Result<Self> {
        Self::builder(config).build()
    }

    /// Start a builder for a custom transport or retry policy.
    #[must_use]
    pub fn builder(config: MollieConfig) -> MollieClientBuilder {
        MollieClientBuilder {
            config,
            transport: None,
            validate: true,
        }
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &MollieConfig {
        &self.inner.config
    }

    /// The retry policy.
    #[must_use]
    pub fn retry_policy(&self) -> RetryPolicy {
        self.inner.retry
    }

    // ----------------------------------------------------------------------------------------
    // Handle settings.
    // ----------------------------------------------------------------------------------------

    /// A handle using another API key or access token (`setToken()` / `setAccessToken()`), for
    /// example the merchant's token after Mollie Connect.
    #[must_use]
    pub fn with_token(&self, token: impl Into<String>) -> Self {
        let mut handle = self.clone();
        handle.scope.token = token.into().trim().to_owned();
        handle
    }

    /// A handle sending `testmode` with every request (`test(true)`). Only access tokens need it.
    #[must_use]
    pub fn with_testmode(&self, testmode: bool) -> Self {
        let mut handle = self.clone();
        handle.scope.testmode = Some(testmode);
        handle
    }

    /// A handle that sends an extra header with every request (`setHeader()`).
    #[must_use]
    pub fn with_header(&self, name: &str, value: impl Into<String>) -> Self {
        let mut handle = self.clone();
        handle.scope.headers.retain(|(key, _)| !key.eq_ignore_ascii_case(name));
        handle.scope.headers.push((name.to_owned(), value.into()));
        handle
    }

    /// A handle sending a fixed `Idempotency-Key` (`None` generates a UUID v4). Every `POST`
    /// through the handle sends the same key, so use it for one logical call.
    #[must_use]
    pub fn with_idempotency_key(&self, key: Option<&str>) -> Self {
        self.with_header(
            IDEMPOTENCY_HEADER,
            key.map_or_else(generate_idempotency_key, str::to_owned),
        )
    }

    /// Whether the active token is an OAuth access token.
    #[must_use]
    pub fn uses_access_token(&self) -> bool {
        is_access_token(&self.scope.token)
    }

    fn header_of(&self, name: &str) -> Option<&str> {
        self.scope
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    // ----------------------------------------------------------------------------------------
    // Request execution.
    // ----------------------------------------------------------------------------------------

    fn url(&self, request: &ApiRequest) -> String {
        let mut url = if request.path.starts_with("http://") || request.path.starts_with("https://") {
            request.path.clone()
        } else {
            format!("{}/{}", self.inner.config.api_url, request.path.trim_start_matches('/'))
        };

        if !request.query.is_empty() {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&encode_form(&request.query));
        }

        url
    }

    fn build(&self, request: &ApiRequest, idempotency_key: Option<&str>) -> Result<HttpRequest> {
        let mut request = request.clone();
        let mut headers: Vec<(String, String)> = vec![
            ("Accept".to_owned(), "application/json".to_owned()),
            ("User-Agent".to_owned(), self.user_agent()),
        ];

        match &request.auth {
            Auth::Bearer => {
                if self.scope.token.is_empty() {
                    return Err(Error::Config("no API key or access token is set".to_owned()));
                }

                headers.push(("Authorization".to_owned(), format!("Bearer {}", self.scope.token)));

                // `testmode` is sent as a query parameter for GET and DELETE and in the body
                // otherwise, only when it was asked for and the caller did not set it already.
                if let Some(testmode) = self.scope.testmode {
                    match request.method {
                        "GET" | "DELETE" => {
                            if !request.query.iter().any(|(key, _)| key == "testmode") {
                                request.query.push(("testmode".to_owned(), testmode.to_string()));
                            }
                        }
                        _ => {
                            let body = request
                                .json
                                .get_or_insert_with(|| Value::Object(serde_json::Map::new()));

                            if let Value::Object(map) = body {
                                map.entry("testmode").or_insert(Value::Bool(testmode));
                            }
                        }
                    }
                }
            }
            Auth::Basic(value) => headers.push(("Authorization".to_owned(), value.clone())),
        }

        if let Some(key) = idempotency_key {
            headers.push((IDEMPOTENCY_HEADER.to_owned(), key.to_owned()));
        }

        for (name, value) in self.scope.headers.iter().chain(&request.headers) {
            headers.retain(|(key, _)| !key.eq_ignore_ascii_case(name));
            headers.push((name.clone(), value.clone()));
        }

        let body = match (&request.json, &request.form) {
            (Some(json), _) => Body::Json(serde_json::to_vec(json).map_err(|error| Error::invalid(error.to_string()))?),
            (None, Some(form)) => Body::Form(encode_form(form)),
            (None, None) => Body::Empty,
        };

        Ok(HttpRequest {
            method: request.method.to_owned(),
            url: self.url(&request),
            headers,
            body,
        })
    }

    fn user_agent(&self) -> String {
        let mut agent = format!("MollieLaravelRust/{PACKAGE_VERSION}");

        for token in &self.inner.config.version_strings {
            agent.push(' ');
            agent.push_str(token);
        }

        agent
    }

    /// Send a request with authentication, idempotency, retries and error mapping.
    pub(crate) async fn execute(&self, request: ApiRequest) -> Result<HttpResponse> {
        // One key per logical call, reused by every retry, so Mollie replays instead of
        // creating a second object.
        let own_key = self.header_of(IDEMPOTENCY_HEADER).is_some()
            || request
                .headers
                .iter()
                .any(|(key, _)| key.eq_ignore_ascii_case(IDEMPOTENCY_HEADER));
        let generated =
            (request.method == "POST" && self.inner.config.idempotency && !own_key).then(generate_idempotency_key);
        let safe = RetryPolicy::is_safe_to_retry(request.method, own_key || generated.is_some());
        let policy = self.inner.retry;
        let mut retries = 0;

        loop {
            let http = self.build(&request, generated.as_deref())?;

            match self.inner.transport.send(http).await {
                Err(error) => match policy.after_error(retries, safe, error.kind()) {
                    Some(delay) => {
                        tracing::debug!(retries, ?delay, "[LaravelMollie] retrying after a transport error");
                        tokio::time::sleep(delay).await;
                        retries += 1;
                    }
                    None => return Err(error.into()),
                },
                Ok(response) if response.status < 400 => return Ok(response),
                Ok(response) => {
                    match policy.after_status(retries, safe, response.status, response.header("retry-after")) {
                        Some(delay) => {
                            tracing::debug!(retries, status = response.status, ?delay, "[LaravelMollie] retrying");
                            tokio::time::sleep(delay).await;
                            retries += 1;
                        }
                        None => {
                            return Err(ApiError::from_response(
                                response.status,
                                &response.body,
                                response.header("retry-after"),
                            )
                            .into());
                        }
                    }
                }
            }
        }
    }

    /// Send and decode a JSON body. An empty body decodes as `{}`.
    pub(crate) async fn json<T: DeserializeOwned>(&self, request: ApiRequest) -> Result<T> {
        let response = self.execute(request).await?;

        decode(&response.body)
    }

    /// Send and discard the body (`204 No Content` and `202 Accepted` endpoints).
    pub(crate) async fn unit(&self, request: ApiRequest) -> Result<()> {
        self.execute(request).await.map(|_| ())
    }

    /// Send any request to the Mollie API and decode the JSON answer, for endpoints this crate
    /// does not wrap yet. `path` is relative to the API host, such as `v2/terminals`.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] for Mollie errors, [`Error::Transport`] when Mollie cannot be reached.
    pub async fn send_raw(&self, method: &'static str, path: &str, body: Option<&Value>) -> Result<Value> {
        let mut request = ApiRequest::new(method, path);

        if let Some(body) = body {
            request = request.json(body)?;
        }

        self.json(request).await
    }
}

/// Decode a response body; empty bodies become `{}`.
pub(crate) fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    let body = if body.iter().all(u8::is_ascii_whitespace) {
        b"{}".as_slice()
    } else {
        body
    };

    serde_json::from_slice(body).map_err(|error| Error::Decode(error.to_string()))
}

/// A random UUID v4 for `Idempotency-Key`.
#[must_use]
pub fn generate_idempotency_key() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Percent-encode everything except RFC 3986 unreserved characters (`rawurlencode`).
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());

    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }

    out
}

/// Encode key/value pairs as a query string or form body.
pub(crate) fn encode_form(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// A path segment (an id), percent-encoded.
pub(crate) fn seg(id: &str) -> String {
    encode(id)
}

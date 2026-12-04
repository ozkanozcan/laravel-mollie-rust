//! Typed errors, mirroring the PHP SDK's `ApiException`, `ValidationException` and
//! `TooManyRequestsException`.

use std::time::Duration;

use serde_json::Value;

/// Result type used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong while talking to Mollie.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Mollie answered with a status of 400 or above.
    ///
    /// Boxed to keep `Result` small; use [`Error::api`] to read it.
    #[error(transparent)]
    Api(Box<ApiError>),
    /// The request never produced an answer (connection refused, timeout, TLS).
    #[error("Mollie request failed: {0}")]
    Transport(#[from] TransportError),
    /// Mollie answered with a success status but a body that could not be decoded.
    #[error("Invalid Mollie response: {0}")]
    Decode(String),
    /// The client is not configured correctly (missing API key, invalid base URL).
    #[error("Invalid Mollie configuration: {0}")]
    Config(String),
    /// An argument was rejected before Mollie was called.
    #[error("{0}")]
    InvalidArgument(String),
    /// A webhook signature is missing, malformed or does not match any signing secret.
    #[error("Invalid webhook signature: {0}")]
    InvalidSignature(String),
}

impl From<ApiError> for Error {
    fn from(error: ApiError) -> Self {
        Self::Api(Box::new(error))
    }
}

impl Error {
    /// The API error when this is one.
    #[must_use]
    pub fn api(&self) -> Option<&ApiError> {
        match self {
            Self::Api(error) => Some(error),
            _ => None,
        }
    }

    /// The HTTP status of a failed response, `0` when no response was received.
    #[must_use]
    pub fn http_status(&self) -> u16 {
        self.api().map_or(0, ApiError::status)
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidArgument(message.into())
    }
}

/// An error answered by the Mollie API.
///
/// Mollie's error bodies carry `status`, `title`, `detail`, a `field` for 422 validation errors
/// and `_links.documentation`. See <https://docs.mollie.com/reference/handling-errors>.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("Mollie API error [{status}] {title}: {detail}")]
pub struct ApiError {
    status: u16,
    title: String,
    detail: String,
    field: Option<String>,
    documentation: Option<String>,
    retry_after: Option<Duration>,
    raw: Value,
}

impl ApiError {
    /// Build an error from a status and the raw response body.
    #[must_use]
    pub fn from_response(status: u16, body: &[u8], retry_after: Option<&str>) -> Self {
        let raw = serde_json::from_slice::<Value>(body)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(body).into_owned()));
        let text = |key: &str| raw.get(key).and_then(Value::as_str).map(str::to_owned);

        let title = text("title")
            .or_else(|| text("error"))
            .unwrap_or_else(|| format!("HTTP {status}"));
        let detail = text("detail")
            .or_else(|| text("error_description"))
            .or_else(|| raw.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
            .unwrap_or_else(|| "Mollie returned an error without a detail".to_owned());
        let documentation = raw
            .pointer("/_links/documentation/href")
            .and_then(Value::as_str)
            .map(str::to_owned);

        Self {
            status,
            title,
            detail,
            field: text("field"),
            documentation,
            retry_after: retry_after.and_then(crate::retry::parse_retry_after),
            raw,
        }
    }

    /// The HTTP status (401, 404, 422, 429 ...).
    #[must_use]
    pub fn status(&self) -> u16 {
        self.status
    }

    /// Mollie's `title`, such as `Unprocessable Entity`.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Mollie's human-readable `detail`.
    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }

    /// The request field that caused a 422 (`ValidationException::getField()`).
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        self.field.as_deref()
    }

    /// The documentation link of the error.
    #[must_use]
    pub fn documentation_url(&self) -> Option<&str> {
        self.documentation.as_deref()
    }

    /// How long a 429 asks the client to wait (`getRetryAfterSeconds()`).
    #[must_use]
    pub fn retry_after(&self) -> Option<Duration> {
        self.retry_after
    }

    /// The raw error payload: the decoded JSON body, or a JSON string for non-JSON bodies.
    #[must_use]
    pub fn raw(&self) -> &Value {
        &self.raw
    }

    /// HTTP 401: invalid API key or access token.
    #[must_use]
    pub fn is_unauthorized(&self) -> bool {
        self.status == 401
    }

    /// HTTP 404.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        self.status == 404
    }

    /// HTTP 422: the request was understood but is invalid (`ValidationException`).
    #[must_use]
    pub fn is_validation(&self) -> bool {
        self.status == 422
    }

    /// HTTP 429: rate limited (`TooManyRequestsException`).
    #[must_use]
    pub fn is_rate_limit(&self) -> bool {
        self.status == 429
    }
}

/// The kind of a [`TransportError`], which decides whether a retry is safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportErrorKind {
    /// No connection was made, so the request never reached Mollie. Always safe to retry.
    Connect,
    /// The request timed out; it may have reached Mollie.
    Timeout,
    /// Anything else (TLS, body, protocol).
    Other,
}

/// A failure below HTTP: no response was received.
///
/// The message never contains the request URL, headers or body, so credentials cannot leak
/// through it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct TransportError {
    kind: TransportErrorKind,
    message: String,
}

impl TransportError {
    /// Create a transport error.
    #[must_use]
    pub fn new(kind: TransportErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// The error kind.
    #[must_use]
    pub fn kind(&self) -> TransportErrorKind {
        self.kind
    }
}

impl From<reqwest::Error> for TransportError {
    fn from(error: reqwest::Error) -> Self {
        let kind = if error.is_connect() {
            TransportErrorKind::Connect
        } else if error.is_timeout() {
            TransportErrorKind::Timeout
        } else {
            TransportErrorKind::Other
        };

        Self::new(kind, error.without_url().to_string())
    }
}

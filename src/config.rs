//! Client settings (`MollieConfig`), the counterpart of `config/mollie.php`.

use std::fmt;
use std::time::Duration;

use crate::retry::RetryPolicy;

/// The Mollie API host. Endpoints live under `/v2`, OAuth under `/oauth2`.
pub const API_URL: &str = "https://api.mollie.com";

/// Whether a credential is an OAuth access token (`access_...`) rather than an API key
/// (`test_...`, `live_...`), like the PHP SDK's `TokenValidator::isAccessToken()`.
#[must_use]
pub fn is_access_token(token: &str) -> bool {
    token.starts_with("access_")
}

/// Hide a secret in `Debug` output.
pub(crate) fn redact(secret: &str) -> &'static str {
    if secret.is_empty() { "<empty>" } else { "<redacted>" }
}

/// Everything the client needs. Build it with [`MollieConfig::new`] and the chained setters.
///
/// ```
/// use laravel_mollie::{MollieConfig, RetryPolicy};
/// use std::time::Duration;
///
/// let config = MollieConfig::new("test_dHar4XY7LxsDOtmnkVtjNVWXLSlXsM")
///     .retry(RetryPolicy::exponential(3, Duration::from_millis(500)));
/// assert_eq!(config.api_url, "https://api.mollie.com");
/// ```
#[derive(Clone)]
pub struct MollieConfig {
    /// The API key (`test_...` / `live_...`) or an OAuth access token (`access_...`).
    /// `MOLLIE_KEY`.
    pub key: String,
    /// The API host, [`API_URL`] unless you proxy Mollie or test against a local server.
    pub api_url: String,
    /// Send `testmode` with every request. Only meaningful with an access token: API keys carry
    /// their mode. `None` sends nothing.
    pub testmode: Option<bool>,
    /// Add an `Idempotency-Key` to every `POST` so a retry cannot create a duplicate.
    pub idempotency: bool,
    /// The retry policy (`mollie.retry`).
    pub retry: RetryPolicy,
    /// Total request timeout.
    pub timeout: Duration,
    /// Connect timeout.
    pub connect_timeout: Duration,
    /// Webhook signing secrets (`mollie.webhooks.signing_secrets`).
    pub signing_secrets: Vec<String>,
    /// Extra product tokens for the `User-Agent` (`addVersionString()`).
    pub version_strings: Vec<String>,
}

impl MollieConfig {
    /// A configuration with the PHP defaults for the given API key or access token.
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            api_url: API_URL.to_owned(),
            testmode: None,
            idempotency: true,
            retry: RetryPolicy::default(),
            timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(10),
            signing_secrets: Vec::new(),
            version_strings: Vec::new(),
        }
    }

    /// Override the API host.
    #[must_use]
    pub fn api_url(mut self, url: impl Into<String>) -> Self {
        self.api_url = url.into().trim_end_matches('/').to_owned();
        self
    }

    /// Send `testmode` with every request.
    #[must_use]
    pub fn testmode(mut self, testmode: bool) -> Self {
        self.testmode = Some(testmode);
        self
    }

    /// Turn the automatic `Idempotency-Key` on or off.
    #[must_use]
    pub fn idempotency(mut self, on: bool) -> Self {
        self.idempotency = on;
        self
    }

    /// Set the retry policy.
    #[must_use]
    pub fn retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// Set the request timeouts.
    #[must_use]
    pub fn timeouts(mut self, timeout: Duration, connect_timeout: Duration) -> Self {
        self.timeout = timeout;
        self.connect_timeout = connect_timeout;
        self
    }

    /// Set the webhook signing secrets.
    #[must_use]
    pub fn signing_secrets<S: Into<String>>(mut self, secrets: impl IntoIterator<Item = S>) -> Self {
        self.signing_secrets = secrets.into_iter().map(Into::into).collect();
        self
    }

    /// Add a version string to the `User-Agent`.
    #[must_use]
    pub fn version_string(mut self, token: impl Into<String>) -> Self {
        self.version_strings.push(token.into());
        self
    }

    /// Whether the key is an OAuth access token.
    #[must_use]
    pub fn uses_access_token(&self) -> bool {
        is_access_token(&self.key)
    }
}

impl fmt::Debug for MollieConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MollieConfig")
            .field("key", &redact(&self.key))
            .field("api_url", &self.api_url)
            .field("testmode", &self.testmode)
            .field("idempotency", &self.idempotency)
            .field("retry", &self.retry)
            .field("timeout", &self.timeout)
            .field(
                "signing_secrets",
                &self.signing_secrets.iter().map(|s| redact(s)).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

use std::fmt;
use std::time::Duration;

use ::laravel::config::Section;
use ::laravel::time::ExactDuration;

use crate::MollieConnect;
use crate::config::{MollieConfig, redact};
use crate::retry::{RetryPolicy, RetryStrategy};

/// The `mollie` configuration section, read from the same environment variables as the PHP
/// package's `config/mollie.php` (plus a few Rust-side extras).
///
/// Override single fields in `src/app.rs` with
/// `config.section_mut::<MollieSection>().retry_max_retries = 0`.
#[derive(Clone, Section)]
pub struct MollieSection {
    /// API key (`test_...` / `live_...`) or OAuth access token (`access_...`).
    #[env("MOLLIE_KEY", default = "")]
    pub key: String,
    /// `linear` (default) or `exponential`.
    #[env("MOLLIE_RETRY_STRATEGY", default = "linear")]
    pub retry_strategy: String,
    /// How many times a request is resent (0 disables retries).
    #[env("MOLLIE_RETRY_MAX_RETRIES", default = 5)]
    pub retry_max_retries: u32,
    /// Base delay in milliseconds.
    #[env("MOLLIE_RETRY_DELAY_MS", default = 1000)]
    pub retry_delay_ms: u64,
    /// Growth factor of the exponential strategy.
    #[env("MOLLIE_RETRY_EXPONENTIAL_MULTIPLIER", default = 2.0)]
    pub retry_exponential_multiplier: f64,
    /// Longest delay of the exponential strategy, in milliseconds.
    #[env("MOLLIE_RETRY_EXPONENTIAL_MAX_DELAY_MS", default = 30000)]
    pub retry_exponential_max_delay_ms: u64,
    /// Randomise exponential delays.
    #[env("MOLLIE_RETRY_EXPONENTIAL_JITTER", default = true)]
    pub retry_exponential_jitter: bool,
    /// Whether the application mounts the webhook route (`route.post(path, MollieWebhook::handler)`);
    /// Laravel Rust packages cannot register routes themselves, so this is advisory.
    #[env("MOLLIE_WEBHOOKS_ENABLED", default = false)]
    pub webhooks_enabled: bool,
    /// The path of the webhook route.
    #[env("MOLLIE_WEBHOOKS_PATH", default = "/webhooks/mollie")]
    pub webhooks_path: String,
    /// Webhook signing secrets, comma separated.
    #[env("MOLLIE_WEBHOOK_SIGNING_SECRETS", separator = ",", default = Vec::new())]
    pub webhook_signing_secrets: Vec<String>,
    /// Send `testmode` with every request (access tokens only).
    #[env("MOLLIE_TESTMODE")]
    pub testmode: Option<bool>,
    /// Add an `Idempotency-Key` to every `POST`.
    #[env("MOLLIE_IDEMPOTENCY", default = true)]
    pub idempotency: bool,
    /// API host override, for proxies and tests.
    #[env("MOLLIE_API_URL")]
    pub api_url: Option<String>,
    /// Total request timeout.
    #[env("MOLLIE_TIMEOUT", seconds, default = 30)]
    pub timeout: ExactDuration,
    /// Connect timeout.
    #[env("MOLLIE_CONNECT_TIMEOUT", seconds, default = 10)]
    pub connect_timeout: ExactDuration,
    /// Mollie Connect client id (`services.mollie.client_id`).
    #[env("MOLLIE_CLIENT_ID")]
    pub client_id: Option<String>,
    /// Mollie Connect client secret.
    #[env("MOLLIE_CLIENT_SECRET")]
    pub client_secret: Option<String>,
    /// Mollie Connect redirect URI.
    #[env("MOLLIE_REDIRECT_URI")]
    pub redirect_uri: Option<String>,
}

impl fmt::Debug for MollieSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MollieSection")
            .field("key", &redact(&self.key))
            .field("retry_strategy", &self.retry_strategy)
            .field("retry_max_retries", &self.retry_max_retries)
            .field("retry_delay_ms", &self.retry_delay_ms)
            .field("webhooks_enabled", &self.webhooks_enabled)
            .field("webhooks_path", &self.webhooks_path)
            .field("webhook_signing_secrets", &self.webhook_signing_secrets.len())
            .field("testmode", &self.testmode)
            .field("api_url", &self.api_url)
            .field("client_id", &self.client_id)
            .field("client_secret", &self.client_secret.as_deref().map(redact))
            .finish_non_exhaustive()
    }
}

impl MollieSection {
    /// The retry policy for these settings (`configureRetryStrategy()` in the PHP provider).
    #[must_use]
    pub fn retry_policy(&self) -> RetryPolicy {
        let delay = Duration::from_millis(self.retry_delay_ms);

        if self.retry_strategy.trim().eq_ignore_ascii_case("exponential") {
            let max_delay = Duration::from_millis(self.retry_exponential_max_delay_ms);

            RetryPolicy {
                max_retries: self.retry_max_retries,
                delay,
                strategy: RetryStrategy::Exponential {
                    multiplier: self.retry_exponential_multiplier,
                    max_delay,
                    jitter: self.retry_exponential_jitter,
                },
                max_retry_after: max_delay,
            }
        } else {
            RetryPolicy::linear(self.retry_max_retries, delay)
        }
    }

    /// The framework-independent client settings for this section.
    #[must_use]
    pub fn mollie_config(&self) -> MollieConfig {
        let mut config = MollieConfig::new(self.key.trim())
            .retry(self.retry_policy())
            .idempotency(self.idempotency)
            .timeouts(self.timeout.into(), self.connect_timeout.into())
            .signing_secrets(self.webhook_signing_secrets.iter().cloned());

        config.testmode = self.testmode;

        if let Some(url) = self.api_url.as_deref().filter(|url| !url.is_empty()) {
            config = config.api_url(url);
        }

        config
    }

    /// The Mollie Connect app, when `MOLLIE_CLIENT_ID` and `MOLLIE_CLIENT_SECRET` are set.
    #[must_use]
    pub fn connect(&self) -> Option<MollieConnect> {
        let id = self.client_id.as_deref().filter(|id| !id.is_empty())?;
        let secret = self.client_secret.as_deref().filter(|secret| !secret.is_empty())?;
        let connect = MollieConnect::new(id, secret);

        Some(match self.redirect_uri.as_deref().filter(|uri| !uri.is_empty()) {
            Some(uri) => connect.redirect_uri(uri),
            None => connect,
        })
    }
}

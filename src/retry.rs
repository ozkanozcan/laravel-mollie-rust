//! The retry policy: which failures are retried and how long to wait.
//!
//! Mirrors the PHP SDK's `LinearRetryStrategy` and `ExponentialRetryStrategy`, selected by the
//! `mollie.retry` config keys.

use std::time::{Duration, SystemTime};

use crate::error::TransportErrorKind;

/// How the delay grows between attempts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RetryStrategy {
    /// The delay of attempt `n` is `n * delay` (the PHP default, `delayIncreaseMs`).
    Linear,
    /// The delay of attempt `n` is `delay * multiplier^(n-1)`, capped at `max_delay`.
    Exponential {
        /// Growth factor, `2.0` by default.
        multiplier: f64,
        /// Longest wait; also the longest `Retry-After` worth waiting for.
        max_delay: Duration,
        /// Randomise each delay between 50% and 100% of its value.
        jitter: bool,
    },
}

/// Retry rules.
///
/// - Retried: connection errors and HTTP 429. A timeout is retried only for requests that are
///   safe to resend.
/// - Only when safe: every method except `POST`; `POST` only with an `Idempotency-Key`, so a
///   retry can never create a second payment. The client adds a key to every `POST` by default.
/// - Delay: `Retry-After` for 429 when present, else the strategy's delay. A `Retry-After` above
///   [`max_retry_after`](Self::max_retry_after) is not waited for; the 429 is returned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetryPolicy {
    /// How many times a request is resent; `0` disables retries.
    pub max_retries: u32,
    /// The base delay (`MOLLIE_RETRY_DELAY_MS`).
    pub delay: Duration,
    /// The growth strategy.
    pub strategy: RetryStrategy,
    /// Longest `Retry-After` worth waiting for.
    pub max_retry_after: Duration,
}

impl Default for RetryPolicy {
    /// The PHP defaults: linear, 5 retries, 1 second.
    fn default() -> Self {
        Self {
            max_retries: 5,
            delay: Duration::from_secs(1),
            strategy: RetryStrategy::Linear,
            max_retry_after: Duration::from_secs(30),
        }
    }
}

impl RetryPolicy {
    /// A linear policy.
    #[must_use]
    pub fn linear(max_retries: u32, delay: Duration) -> Self {
        Self {
            max_retries,
            delay,
            ..Self::default()
        }
    }

    /// An exponential policy with the PHP defaults (multiplier 2, 30 s cap, jitter on).
    #[must_use]
    pub fn exponential(max_retries: u32, delay: Duration) -> Self {
        let max_delay = Duration::from_secs(30);

        Self {
            max_retries,
            delay,
            strategy: RetryStrategy::Exponential {
                multiplier: 2.0,
                max_delay,
                jitter: true,
            },
            max_retry_after: max_delay,
        }
    }

    /// No retries.
    #[must_use]
    pub fn none() -> Self {
        Self::linear(0, Duration::ZERO)
    }

    /// Whether a request is safe to resend.
    #[must_use]
    pub fn is_safe_to_retry(method: &str, has_idempotency_key: bool) -> bool {
        !method.eq_ignore_ascii_case("POST") || has_idempotency_key
    }

    /// Decide whether to retry after a response with `status` (`retries` already done).
    ///
    /// Returns the delay before the next attempt, or `None` to give up.
    #[must_use]
    pub fn after_status(&self, retries: u32, safe: bool, status: u16, retry_after: Option<&str>) -> Option<Duration> {
        if retries >= self.max_retries || !safe || status != 429 {
            return None;
        }

        match retry_after.and_then(parse_retry_after) {
            Some(wait) if wait > self.max_retry_after => None,
            Some(wait) => Some(wait),
            None => Some(self.backoff(retries + 1)),
        }
    }

    /// Decide whether to retry after a transport error.
    #[must_use]
    pub fn after_error(&self, retries: u32, safe: bool, kind: TransportErrorKind) -> Option<Duration> {
        if retries >= self.max_retries {
            return None;
        }

        match kind {
            TransportErrorKind::Connect => Some(self.backoff(retries + 1)),
            TransportErrorKind::Timeout if safe => Some(self.backoff(retries + 1)),
            _ => None,
        }
    }

    /// The delay before the `attempt`th retry (1-based).
    #[must_use]
    pub fn backoff(&self, attempt: u32) -> Duration {
        match self.strategy {
            RetryStrategy::Linear => self.delay.saturating_mul(attempt),
            RetryStrategy::Exponential {
                multiplier,
                max_delay,
                jitter,
            } => {
                let exponent = i32::try_from(attempt.saturating_sub(1)).unwrap_or(i32::MAX);
                let seconds = (self.delay.as_secs_f64() * multiplier.max(1.0).powi(exponent))
                    .min(max_delay.as_secs_f64())
                    .max(0.0);
                let seconds = if jitter {
                    seconds * (0.5 + 0.5 * random_unit())
                } else {
                    seconds
                };

                Duration::try_from_secs_f64(seconds).unwrap_or(max_delay)
            }
        }
    }
}

/// A random number in `[0, 1)`, good enough for jitter.
fn random_unit() -> f64 {
    let bits = uuid::Uuid::new_v4().as_u128() >> 75; // 53 random bits
    #[allow(clippy::cast_precision_loss)]
    let value = bits as f64;

    value / 9_007_199_254_740_992.0
}

/// Parse a `Retry-After` header given in seconds or as an HTTP date.
#[must_use]
pub fn parse_retry_after(value: &str) -> Option<Duration> {
    let value = value.trim();

    if value.is_empty() {
        return None;
    }

    if let Ok(seconds) = value.parse::<i64>() {
        return Some(Duration::from_secs(u64::try_from(seconds.max(0)).unwrap_or(0)));
    }

    let at = parse_http_date(value)?;

    Some(at.duration_since(SystemTime::now()).unwrap_or(Duration::ZERO))
}

/// Parse an IMF-fixdate such as `Wed, 21 Oct 2026 07:28:00 GMT`.
fn parse_http_date(value: &str) -> Option<SystemTime> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    let [_, day, month, year, time, _] = parts.as_slice() else {
        return None;
    };
    let day: i64 = day.parse().ok()?;
    let year: i64 = year.parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| name.eq_ignore_ascii_case(month))?;
    let month = i64::try_from(month).ok()? + 1;
    let mut clock = time.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);

    // Days from civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()?;

    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

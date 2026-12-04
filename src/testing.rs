//! Test helpers: a recording transport with queued responses, the counterpart of the PHP SDK's
//! `MockMollieClient` (`Mollie::fake()`).
//!
//! ```
//! # #[tokio::main(flavor = "current_thread")] async fn main() -> laravel_mollie::Result<()> {
//! use laravel_mollie::testing::MockMollieClient;
//! use serde_json::json;
//!
//! let mock = MockMollieClient::new();
//! mock.add_response(json!({ "resource": "payment", "id": "tr_7UhSN1zuXS", "status": "paid" }), 200);
//!
//! let mollie = mock.mock_client()?;
//! let payment = mollie.get_payment("tr_7UhSN1zuXS").await?;
//!
//! assert!(payment.is_paid());
//! mock.assert_sent("GET", "/v2/payments/tr_7UhSN1zuXS");
//! # Ok(()) }
//! ```

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;

use crate::client::MollieClient;
use crate::config::MollieConfig;
use crate::error::{TransportError, TransportErrorKind};
use crate::retry::RetryPolicy;
use crate::transport::{BoxFuture, HttpRequest, HttpResponse, Transport};

#[derive(Default)]
struct State {
    queue: VecDeque<Result<HttpResponse, TransportError>>,
    history: Vec<HttpRequest>,
}

/// A [`Transport`] that answers from a queue and records every request.
///
/// Clones share the same queue and history.
#[derive(Clone, Default)]
pub struct MockTransport {
    state: Arc<Mutex<State>>,
}

impl std::fmt::Debug for MockTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MockTransport")
            .field("requests", &self.request_count())
            .finish_non_exhaustive()
    }
}

impl MockTransport {
    /// An empty mock.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queue a JSON response (`addResponse()`).
    pub fn add_response(&self, body: Value, status: u16) -> &Self {
        self.push(HttpResponse::json(status, &body))
    }

    /// Queue an empty response, such as `204 No Content` (`addResponse(false, 204)`).
    pub fn add_empty_response(&self, status: u16) -> &Self {
        self.push(HttpResponse::empty(status))
    }

    /// Queue any response.
    pub fn push(&self, response: HttpResponse) -> &Self {
        self.state().queue.push_back(Ok(response));
        self
    }

    /// Queue a transport failure (no response), such as a refused connection.
    pub fn push_error(&self, kind: TransportErrorKind, message: &str) -> &Self {
        self.state().queue.push_back(Err(TransportError::new(kind, message)));
        self
    }

    /// Every request, in order (`requests()`).
    #[must_use]
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.state().history.clone()
    }

    /// The last request (`lastRequest()`).
    #[must_use]
    pub fn last_request(&self) -> Option<HttpRequest> {
        self.state().history.last().cloned()
    }

    /// How many requests were sent (`requestCount()`).
    #[must_use]
    pub fn request_count(&self) -> usize {
        self.state().history.len()
    }

    /// How many queued responses are left.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.state().queue.len()
    }
}

impl Transport for MockTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<'_, Result<HttpResponse, TransportError>> {
        let mut state = self.state();
        state.history.push(request);
        let answer = state.queue.pop_front().unwrap_or_else(|| {
            Err(TransportError::new(
                TransportErrorKind::Other,
                "MockMollieClient has no more queued responses.",
            ))
        });

        Box::pin(async move { answer })
    }
}

/// The PHP `MockMollieClient`: a [`MockTransport`] plus a ready-made client.
pub type MockMollieClient = MockTransport;

impl MockTransport {
    /// A client wired to this mock with a fake test key and retries turned off.
    ///
    /// # Errors
    ///
    /// Never with the built-in configuration.
    pub fn mock_client(&self) -> crate::Result<MollieClient> {
        self.mock_client_with(MollieConfig::new("test_mockmockmockmockmockmockmockmock"))
    }

    /// Like [`mock_client`](Self::mock_client) with your own configuration.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Config`] when the configuration has no key.
    pub fn mock_client_with(&self, config: MollieConfig) -> crate::Result<MollieClient> {
        MollieClient::builder(config)
            .transport(self.clone())
            .retry_policy(RetryPolicy::none())
            .build()
    }

    /// Assert that a request with this method and path (no query) was sent.
    ///
    /// # Panics
    ///
    /// When no such request was recorded, like `Mollie::assertSent()`.
    #[track_caller]
    pub fn assert_sent(&self, method: &str, path: &str) {
        assert!(
            self.requests()
                .iter()
                .any(|request| request.method.eq_ignore_ascii_case(method) && request.path() == path),
            "expected a {method} request to {path}, sent: {:?}",
            self.requests()
                .iter()
                .map(|request| format!("{} {}", request.method, request.path()))
                .collect::<Vec<_>>()
        );
    }

    /// Assert how many requests were sent (`assertSentCount()`).
    ///
    /// # Panics
    ///
    /// When the count differs.
    #[track_caller]
    pub fn assert_sent_count(&self, count: usize) {
        assert_eq!(self.request_count(), count, "unexpected number of requests");
    }
}

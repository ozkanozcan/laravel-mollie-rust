use std::sync::Arc;

use ::laravel::http::{IntoResponse, Request, Response, StatusCode, header};

use crate::client::MollieClient;
use crate::error::Error;
use crate::integration::config::MollieSection;
use crate::transport::BoxFuture;
use crate::types::Payment;
use crate::webhook::{LegacyWebhook, SIGNATURE_HEADER, SignatureValidator, WebhookEvent};

/// Largest accepted webhook body by default.
const DEFAULT_MAX_BODY: usize = 1024 * 1024;

/// Decides what happens with a verified webhook event, like the PHP package's
/// `Contracts\WebhookDispatcher` (`mollie.webhooks.dispatcher`).
///
/// The default dispatches the [`WebhookEvent`] as a Laravel Rust event. Implement the trait and
/// pass it to [`MollieWebhook::with_dispatcher`] to queue or route events yourself.
pub trait WebhookDispatcher: Send + Sync + 'static {
    /// Handle one verified event. An error makes the endpoint answer 500, so Mollie retries.
    fn dispatch(&self, event: WebhookEvent) -> BoxFuture<'_, ::laravel::Result<()>>;
}

/// The default dispatcher (`EventWebhookDispatcher`): a Laravel Rust event.
#[derive(Debug, Clone, Copy, Default)]
pub struct EventWebhookDispatcher;

impl WebhookDispatcher for EventWebhookDispatcher {
    fn dispatch(&self, event: WebhookEvent) -> BoxFuture<'_, ::laravel::Result<()>> {
        Box::pin(async move { ::laravel::event::dispatch(event).await })
    }
}

/// The event dispatched for a legacy webhook (`id=tr_...`): the payment, fetched from Mollie.
#[derive(Debug, Clone, PartialEq)]
pub struct LegacyPaymentWebhook {
    /// The payment as Mollie reports it now.
    pub payment: Payment,
}

/// A ready Mollie webhook endpoint for Laravel Rust.
///
/// It checks `X-Mollie-Signature` against `MOLLIE_WEBHOOK_SIGNING_SECRETS`
/// (`ValidatesWebhookSignatures`), parses the [`WebhookEvent`] and hands it to the dispatcher
/// (`HandleIncomingWebhook`). By default listeners take `Event<WebhookEvent>`:
///
/// ```ignore
/// use laravel::event::{Event, listener};
/// use laravel_mollie::WebhookEvent;
///
/// #[listener]
/// async fn on_mollie(event: Event<WebhookEvent>) -> laravel::Result<()> {
///     if event.is("payment.paid") {
///         // mark the order paid with event.entity_id
///     }
///     Ok(())
/// }
///
/// // src/routes/api.rs (outside the `web` group: Mollie sends no CSRF token)
/// route.post("/webhooks/mollie", laravel_mollie::MollieWebhook::handler);
/// ```
///
/// Answers: `405` for another method than `POST`, `413` for a body over the limit, `500` when no
/// signing secret is configured (like the PHP `RuntimeException`) or a listener fails (Mollie
/// then retries, so make listeners idempotent with `event.id`), `401` for a missing or invalid
/// signature, `400` for a body that is not a JSON object, and `200` on success.
///
/// For the older unsigned webhooks use [`MollieWebhook::legacy_handler`].
#[derive(Clone)]
pub struct MollieWebhook {
    validator: SignatureValidator,
    dispatcher: Arc<dyn WebhookDispatcher>,
    max_body_bytes: usize,
}

impl std::fmt::Debug for MollieWebhook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MollieWebhook")
            .field("validator", &self.validator)
            .field("max_body_bytes", &self.max_body_bytes)
            .finish_non_exhaustive()
    }
}

impl MollieWebhook {
    /// A handler for these signing secrets with the event dispatcher.
    #[must_use]
    pub fn new<S: Into<String>>(secrets: impl IntoIterator<Item = S>) -> Self {
        Self {
            validator: SignatureValidator::new(secrets),
            dispatcher: Arc::new(EventWebhookDispatcher),
            max_body_bytes: DEFAULT_MAX_BODY,
        }
    }

    /// A handler using `MOLLIE_WEBHOOK_SIGNING_SECRETS` from the [`MollieSection`].
    ///
    /// # Panics
    ///
    /// Panics when called outside the application's context, like `laravel::config()`.
    #[must_use]
    pub fn from_config() -> Self {
        let config = ::laravel::config();
        let secrets = config
            .get::<MollieSection>()
            .map(|section| section.webhook_signing_secrets.clone())
            .unwrap_or_default();

        Self::new(secrets)
    }

    /// Use your own dispatcher (`mollie.webhooks.dispatcher`).
    #[must_use]
    pub fn with_dispatcher(mut self, dispatcher: impl WebhookDispatcher) -> Self {
        self.dispatcher = Arc::new(dispatcher);
        self
    }

    /// Set the largest accepted body in bytes (default 1 MiB). `0` keeps the default.
    #[must_use]
    pub fn max_body_bytes(mut self, bytes: usize) -> Self {
        if bytes > 0 {
            self.max_body_bytes = bytes;
        }
        self
    }

    /// A route handler: verify the signature and dispatch the [`WebhookEvent`].
    pub async fn handler(request: Request) -> Response {
        Self::from_config().handle(&request).await
    }

    /// A route handler for legacy webhooks: read the `id`, fetch the payment from Mollie and
    /// dispatch a [`LegacyPaymentWebhook`] event. Legacy webhooks are unsigned, which is why the
    /// payment is fetched instead of trusted.
    pub async fn legacy_handler(request: Request) -> Response {
        match ::laravel::resolve::<MollieClient>().await {
            Ok(client) => Self::from_config().handle_legacy(&request, &client).await,
            Err(error) => {
                tracing::error!(error = %error, "[LaravelMollie] Mollie client is not available");

                (StatusCode::INTERNAL_SERVER_ERROR, "mollie is not configured").into_response()
            }
        }
    }

    fn precheck(&self, request: &Request) -> Result<(), Response> {
        if request.method().as_str() != "POST" {
            return Err((
                StatusCode::METHOD_NOT_ALLOWED,
                [(header::ALLOW, "POST")],
                "method not allowed",
            )
                .into_response());
        }

        if request.content().map_or(0, |body| body.len()) > self.max_body_bytes {
            return Err((StatusCode::PAYLOAD_TOO_LARGE, "payload too large").into_response());
        }

        Ok(())
    }

    /// Verify the request and dispatch its [`WebhookEvent`].
    pub async fn handle(&self, request: &Request) -> Response {
        let event = match self.verify(request) {
            Ok(event) => event,
            Err(response) => return response,
        };
        let id = event.id.clone();
        let event_type = event.event_type.clone();

        match self.dispatcher.dispatch(event).await {
            Ok(()) => json_ok(),
            Err(error) => {
                tracing::error!(id, event_type, error = %error, "[LaravelMollie] Webhook dispatch failed");

                (StatusCode::INTERNAL_SERVER_ERROR, "webhook dispatch failed").into_response()
            }
        }
    }

    /// Verify the request and return its event, or the error response to send.
    ///
    /// # Errors
    ///
    /// The rejection response, see the type documentation for the status codes.
    pub fn verify(&self, request: &Request) -> Result<WebhookEvent, Response> {
        self.precheck(request)?;

        if !self.validator.has_secrets() {
            tracing::error!("[LaravelMollie] No signing secrets for Mollie webhooks are set; refusing webhooks");

            return Err((StatusCode::INTERNAL_SERVER_ERROR, "no signing secrets are set").into_response());
        }

        let body = request.content().map_or(&[][..], |bytes| &bytes[..]);
        let signatures = request.header(SIGNATURE_HEADER).unwrap_or_default();

        match self.validator.validate_payload(body, signatures) {
            Ok(()) => {}
            Err(Error::InvalidSignature(reason)) => {
                tracing::warn!(reason, "[LaravelMollie] Rejected a webhook with an invalid signature");

                return Err((StatusCode::UNAUTHORIZED, "invalid webhook signature").into_response());
            }
            Err(error) => {
                tracing::error!(error = %error, "[LaravelMollie] Webhook verification failed");

                return Err((StatusCode::INTERNAL_SERVER_ERROR, "verification failed").into_response());
            }
        }

        WebhookEvent::from_body(body).map_err(|_| (StatusCode::BAD_REQUEST, "bad request").into_response())
    }

    /// Handle a legacy webhook with the given client.
    pub async fn handle_legacy(&self, request: &Request, client: &MollieClient) -> Response {
        if let Err(response) = self.precheck(request) {
            return response;
        }

        let body = request.content().map_or(&[][..], |bytes| &bytes[..]);

        if LegacyWebhook::from_body(body).is_err() {
            return (StatusCode::BAD_REQUEST, "bad request").into_response();
        }

        match client.payment_from_webhook(body).await {
            Ok(payment) => match ::laravel::event::dispatch(LegacyPaymentWebhook { payment }).await {
                Ok(()) => json_ok(),
                Err(error) => {
                    tracing::error!(error = %error, "[LaravelMollie] Webhook listener failed");

                    (StatusCode::INTERNAL_SERVER_ERROR, "webhook listener failed").into_response()
                }
            },
            Err(error) if error.http_status() == 404 => (StatusCode::NOT_FOUND, "unknown payment").into_response(),
            Err(error) => {
                tracing::error!(error = %error, "[LaravelMollie] Could not fetch the payment of a legacy webhook");

                (StatusCode::INTERNAL_SERVER_ERROR, "could not fetch the payment").into_response()
            }
        }
    }
}

fn json_ok() -> Response {
    (StatusCode::OK, [(header::CONTENT_TYPE, "application/json")], "[]").into_response()
}

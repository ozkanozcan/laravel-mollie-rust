//! Webhooks: signature validation, the next-gen event payload and the legacy `id` payload.
//!
//! Mollie signs next-gen webhooks with HMAC-SHA256 over the raw request body and sends the
//! result in `X-Mollie-Signature: sha256=<hex>`. See
//! <https://docs.mollie.com/reference/webhooks-new>. Legacy webhooks carry only an `id`
//! (<https://docs.mollie.com/reference/webhooks>) and are unsigned, so fetch the object by id
//! instead of trusting the request: [`MollieClient::payment_from_webhook`].

use std::fmt;

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::Sha256;

use crate::client::MollieClient;
use crate::config::redact;
use crate::error::{Error, Result};
use crate::types::{Links, Payment, Query, from_value};

/// The header carrying the signature(s).
pub const SIGNATURE_HEADER: &str = "X-Mollie-Signature";

/// Every event type Mollie documents, as subscribed to with `eventTypes`
/// (`WebhookEventType::getAll()` in the PHP SDK).
pub const EVENT_TYPES: &[&str] = &[
    "*",
    "balance-transaction.created",
    "business-account-transfer.blocked",
    "business-account-transfer.failed",
    "business-account-transfer.initiated",
    "business-account-transfer.pending-review",
    "business-account-transfer.processed",
    "business-account-transfer.requested",
    "business-account-transfer.returned",
    "capture.failed",
    "capture.succeeded",
    "chargeback.received",
    "chargeback.reversed",
    "connect-balance-transfer.failed",
    "connect-balance-transfer.succeeded",
    "dispute.created",
    "dispute.resolved",
    "dispute.updated",
    "file.accepted",
    "file.failed",
    "file.rejected",
    "payment.authorized",
    "payment.canceled",
    "payment.expired",
    "payment.failed",
    "payment.paid",
    "payment.pending",
    "payment-link.paid",
    "payout.canceled",
    "payout.completed",
    "payout.failed",
    "payout.initiated",
    "payout.processing-at-bank",
    "profile.blocked",
    "profile.created",
    "profile.deleted",
    "profile.verified",
    "refund.canceled",
    "refund.failed",
    "refund.pending",
    "refund.processing",
    "refund.queued",
    "refund.refunded",
    "sales-invoice.canceled",
    "sales-invoice.created",
    "sales-invoice.issued",
    "sales-invoice.paid",
    "unmatched-credit-transfer.expired",
    "unmatched-credit-transfer.matched",
    "unmatched-credit-transfer.received",
    "unmatched-credit-transfer.returned",
];

/// Validates `X-Mollie-Signature` against one or more signing secrets
/// (`Mollie\Api\Webhooks\SignatureValidator`).
///
/// A request is valid when any signature in the header matches the HMAC-SHA256 of the raw body
/// under any secret; several secrets cover a rotation. Comparison is constant time.
///
/// ```
/// # fn main() -> laravel_mollie::Result<()> {
/// use laravel_mollie::SignatureValidator;
///
/// let validator = SignatureValidator::new(["whsec_example"]);
/// let body = br#"{"resource":"event"}"#;
/// let header = SignatureValidator::sign(body, "whsec_example")?;
///
/// assert!(validator.validate_payload(body, &header).is_ok());
/// assert!(validator.validate_payload(b"tampered", &header).is_err());
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct SignatureValidator {
    secrets: Vec<String>,
}

impl fmt::Debug for SignatureValidator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignatureValidator")
            .field(
                "secrets",
                &self.secrets.iter().map(|secret| redact(secret)).collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl SignatureValidator {
    /// A validator for these signing secrets. Empty secrets are dropped.
    #[must_use]
    pub fn new<S: Into<String>>(secrets: impl IntoIterator<Item = S>) -> Self {
        Self {
            secrets: secrets
                .into_iter()
                .map(Into::into)
                .map(|secret: String| secret.trim().to_owned())
                .filter(|secret| !secret.is_empty())
                .collect(),
        }
    }

    /// A validator from a comma separated list, the format of `MOLLIE_WEBHOOK_SIGNING_SECRETS`.
    #[must_use]
    pub fn from_list(list: &str) -> Self {
        Self::new(list.split(','))
    }

    /// Whether any secret is configured.
    #[must_use]
    pub fn has_secrets(&self) -> bool {
        !self.secrets.is_empty()
    }

    /// The `X-Mollie-Signature` value for a body, as Mollie would send it (useful in tests).
    ///
    /// # Errors
    ///
    /// [`Error::InvalidSignature`] when the secret cannot be used as a key.
    pub fn sign(body: &[u8], secret: &str) -> Result<String> {
        Ok(format!(
            "sha256={}",
            hex(&mac(secret)?.chain_update(body).finalize().into_bytes())
        ))
    }

    /// Check the raw `body` against the header value. The header may hold several signatures
    /// separated by commas.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidSignature`] when no secret is configured, the header is missing or
    /// malformed, or no signature matches.
    pub fn validate_payload(&self, body: &[u8], header: &str) -> Result<()> {
        if self.secrets.is_empty() {
            return Err(Error::InvalidSignature("no signing secrets are set".to_owned()));
        }

        let signatures: Vec<&str> = header
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();

        if signatures.is_empty() {
            return Err(Error::InvalidSignature("the signature header is missing".to_owned()));
        }

        let mut well_formed = false;

        for signature in signatures {
            let Some(digest) = signature.strip_prefix("sha256=").and_then(unhex) else {
                continue;
            };

            well_formed = true;

            for secret in &self.secrets {
                // `verify_slice` compares in constant time.
                if mac(secret)?.chain_update(body).verify_slice(&digest).is_ok() {
                    return Ok(());
                }
            }
        }

        Err(Error::InvalidSignature(
            if well_formed {
                "the signature does not match"
            } else {
                "the signature is not in the sha256=<hex> format"
            }
            .to_owned(),
        ))
    }
}

fn mac(secret: &str) -> Result<Hmac<Sha256>> {
    // HMAC accepts keys of any length, so this does not fail in practice.
    Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .map_err(|_| Error::InvalidSignature("the signing secret cannot be used as an HMAC key".to_owned()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }

    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).ok())
        .collect()
}

/// A next-gen webhook event (`Mollie\Api\Webhooks\Events\BaseEvent`).
///
/// With a full payload `embedded_entity` holds a snapshot of the changed object; read it with
/// [`entity`](Self::entity). With a simple payload only `entity_id` is set: fetch the object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WebhookEvent {
    /// Always `event`.
    pub resource: String,
    /// The event id (`event_...`), unique per event: use it to ignore repeats.
    pub id: String,
    /// The event type, such as `payment.paid`.
    #[serde(rename = "type")]
    pub event_type: String,
    /// The changed object (`tr_...`, `pl_...`).
    pub entity_id: String,
    /// When the event happened.
    pub created_at: Option<String>,
    /// `{ "entity": { ... } }` in full payloads.
    #[serde(rename = "_embedded")]
    pub embedded: Map<String, Value>,
    /// The `_links` object.
    #[serde(rename = "_links")]
    pub links: Links,
    /// Everything else in the payload.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl WebhookEvent {
    /// Parse a JSON payload.
    ///
    /// # Errors
    ///
    /// [`Error::Decode`] when the body is not a JSON object.
    pub fn from_body(body: &[u8]) -> Result<Self> {
        serde_json::from_slice(body).map_err(|error| Error::Decode(format!("webhook event: {error}")))
    }

    /// Whether this is the given event type (`event.is("payment.paid")`).
    #[must_use]
    pub fn is(&self, event_type: &str) -> bool {
        self.event_type == event_type
    }

    /// The part of the type before the dot: `payment`, `refund`, `payment-link` ...
    #[must_use]
    pub fn category(&self) -> &str {
        self.event_type.split('.').next().unwrap_or_default()
    }

    /// The snapshot of the changed object, in full payloads.
    #[must_use]
    pub fn entity_snapshot(&self) -> Option<&Value> {
        self.embedded.get("entity")
    }

    /// The snapshot decoded as a resource, such as [`Payment`].
    ///
    /// # Errors
    ///
    /// [`Error::Decode`] when the payload has no snapshot or it does not fit `T`.
    pub fn entity<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        let value = self
            .entity_snapshot()
            .cloned()
            .ok_or_else(|| Error::Decode("the webhook payload has no embedded entity".to_owned()))?;

        from_value(value)
    }
}

/// A legacy webhook: Mollie posts `id=tr_...` as a form body, or `{ "id": "tr_..." }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyWebhook {
    /// The id of the changed object.
    pub id: String,
}

impl LegacyWebhook {
    /// Read the id from a form body (`id=tr_...`) or a JSON body.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidArgument`] when the body has no id.
    pub fn from_body(body: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(body).map_err(|_| Error::invalid("the webhook body is not UTF-8"))?;
        let from_json = serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|value| value.get("id").and_then(Value::as_str).map(str::to_owned));
        let from_form = text.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;

            (key == "id").then(|| percent_decode(value))
        });

        from_json
            .or(from_form)
            .filter(|id| !id.is_empty())
            .map(|id| Self { id })
            .ok_or_else(|| Error::invalid("the webhook body has no id"))
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        let digits = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());

        match (bytes[index], digits) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 2;
            }
            (b'+', _) => out.push(b' '),
            (byte, _) => out.push(byte),
        }

        index += 1;
    }

    String::from_utf8_lossy(&out).into_owned()
}

impl MollieClient {
    /// Handle a legacy payment webhook: read the `id` from the body and fetch the payment from
    /// Mollie, so nothing in the request is trusted but the id (the documented way of
    /// `docs/webhook.md` in the PHP package).
    ///
    /// # Errors
    ///
    /// [`Error::InvalidArgument`] for a body without an id, [`Error::Api`] when Mollie does not
    /// know the payment.
    pub async fn payment_from_webhook(&self, body: &[u8]) -> Result<Payment> {
        let webhook = LegacyWebhook::from_body(body)?;

        self.get_payment_with(&webhook.id, &Query::new()).await
    }
}

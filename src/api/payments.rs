//! Payments, refunds, captures, chargebacks and methods.
//!
//! <https://docs.mollie.com/reference/payments-api>, <https://docs.mollie.com/reference/refunds-api>,
//! <https://docs.mollie.com/reference/captures-api>, <https://docs.mollie.com/reference/chargebacks-api>,
//! <https://docs.mollie.com/reference/methods-api>

use serde::Serialize;
use serde_json::json;

use crate::client::{MollieClient, seg};
use crate::error::Result;
use crate::types::{Capture, Chargeback, Method, Page, Payment, Query, Refund};

impl MollieClient {
    /// Create a payment: `POST /v2/payments`. Redirect the customer to
    /// [`Payment::checkout_url`].
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] when Mollie rejects the payment (422 names the `field`).
    pub async fn create_payment(&self, body: &impl Serialize) -> Result<Payment> {
        self.create("v2/payments".to_owned(), body).await
    }

    /// Get a payment: `GET /v2/payments/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown payment.
    pub async fn get_payment(&self, id: &str) -> Result<Payment> {
        self.get_payment_with(id, &Query::new()).await
    }

    /// Get a payment with query parameters, such as `Query::new().embed(&["refunds"])`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown payment.
    pub async fn get_payment_with(&self, id: &str, query: &Query) -> Result<Payment> {
        self.fetch(format!("v2/payments/{}", seg(id)), query).await
    }

    /// List payments: `GET /v2/payments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_payments(&self, query: &Query) -> Result<Page<Payment>> {
        self.fetch_page("v2/payments".to_owned(), query).await
    }

    /// Update a payment: `PATCH /v2/payments/{id}` (description, redirect URL, metadata ...).
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] when the payment cannot be updated.
    pub async fn update_payment(&self, id: &str, body: &impl Serialize) -> Result<Payment> {
        self.update(format!("v2/payments/{}", seg(id)), body).await
    }

    /// Cancel a payment: `DELETE /v2/payments/{id}`. Only cancelable payments (see
    /// [`Payment::is_cancelable`]) can be cancelled.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] (422) for a payment that cannot be cancelled.
    pub async fn cancel_payment(&self, id: &str) -> Result<Payment> {
        self.remove_json(format!("v2/payments/{}", seg(id)), &Query::new())
            .await
    }

    /// Release the authorization of a payment: `POST /v2/payments/{id}/release-authorization`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] when the payment has no authorization to release.
    pub async fn release_authorization(&self, id: &str) -> Result<()> {
        self.create::<serde_json::Value>(format!("v2/payments/{}/release-authorization", seg(id)), &json!({}))
            .await
            .map(|_| ())
    }

    // ---- refunds ----

    /// Refund a payment: `POST /v2/payments/{id}/refunds`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] when the payment cannot be refunded.
    pub async fn create_refund(&self, payment_id: &str, body: &impl Serialize) -> Result<Refund> {
        self.create(format!("v2/payments/{}/refunds", seg(payment_id)), body)
            .await
    }

    /// Get a refund: `GET /v2/payments/{paymentId}/refunds/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown refund.
    pub async fn get_refund(&self, payment_id: &str, id: &str) -> Result<Refund> {
        self.fetch(
            format!("v2/payments/{}/refunds/{}", seg(payment_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    /// List the refunds of a payment: `GET /v2/payments/{id}/refunds`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_refunds(&self, payment_id: &str, query: &Query) -> Result<Page<Refund>> {
        self.fetch_page(format!("v2/payments/{}/refunds", seg(payment_id)), query)
            .await
    }

    /// List all refunds of the account: `GET /v2/refunds`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_all_refunds(&self, query: &Query) -> Result<Page<Refund>> {
        self.fetch_page("v2/refunds".to_owned(), query).await
    }

    /// Cancel a queued or pending refund: `DELETE /v2/payments/{paymentId}/refunds/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] (422) for a refund that can no longer be cancelled.
    pub async fn cancel_refund(&self, payment_id: &str, id: &str) -> Result<()> {
        self.remove(
            format!("v2/payments/{}/refunds/{}", seg(payment_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    // ---- captures ----

    /// Capture an authorized payment: `POST /v2/payments/{id}/captures`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] when the payment cannot be captured.
    pub async fn create_capture(&self, payment_id: &str, body: &impl Serialize) -> Result<Capture> {
        self.create(format!("v2/payments/{}/captures", seg(payment_id)), body)
            .await
    }

    /// Get a capture: `GET /v2/payments/{paymentId}/captures/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown capture.
    pub async fn get_capture(&self, payment_id: &str, id: &str) -> Result<Capture> {
        self.fetch(
            format!("v2/payments/{}/captures/{}", seg(payment_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    /// List the captures of a payment: `GET /v2/payments/{id}/captures`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_captures(&self, payment_id: &str, query: &Query) -> Result<Page<Capture>> {
        self.fetch_page(format!("v2/payments/{}/captures", seg(payment_id)), query)
            .await
    }

    // ---- chargebacks ----

    /// Get a chargeback: `GET /v2/payments/{paymentId}/chargebacks/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown chargeback.
    pub async fn get_chargeback(&self, payment_id: &str, id: &str) -> Result<Chargeback> {
        self.fetch(
            format!("v2/payments/{}/chargebacks/{}", seg(payment_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    /// List the chargebacks of a payment: `GET /v2/payments/{id}/chargebacks`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_chargebacks(&self, payment_id: &str, query: &Query) -> Result<Page<Chargeback>> {
        self.fetch_page(format!("v2/payments/{}/chargebacks", seg(payment_id)), query)
            .await
    }

    /// List all chargebacks of the account: `GET /v2/chargebacks`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_all_chargebacks(&self, query: &Query) -> Result<Page<Chargeback>> {
        self.fetch_page("v2/chargebacks".to_owned(), query).await
    }

    // ---- methods ----

    /// List the payment methods active on the profile: `GET /v2/methods`. Filter with
    /// `amount[value]`, `amount[currency]`, `sequenceType`, `locale`, `billingCountry`,
    /// `include=issuers,pricing` and so on through [`Query::with`].
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_methods(&self, query: &Query) -> Result<Page<Method>> {
        self.fetch_page("v2/methods".to_owned(), query).await
    }

    /// List every method Mollie offers, active or not: `GET /v2/methods/all`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_all_methods(&self, query: &Query) -> Result<Page<Method>> {
        self.fetch_page("v2/methods/all".to_owned(), query).await
    }

    /// Get one method: `GET /v2/methods/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown method.
    pub async fn get_method(&self, id: &str, query: &Query) -> Result<Method> {
        self.fetch(format!("v2/methods/{}", seg(id)), query).await
    }
}

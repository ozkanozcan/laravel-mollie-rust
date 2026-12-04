//! Profiles, organizations, permissions, payment links, the Webhooks API and terminals.
//!
//! <https://docs.mollie.com/reference/profiles-api>, <https://docs.mollie.com/reference/organizations-api>,
//! <https://docs.mollie.com/reference/permissions-api>, <https://docs.mollie.com/reference/payment-links-api>,
//! <https://docs.mollie.com/reference/create-webhook>, <https://docs.mollie.com/reference/terminals-api>

use serde::Serialize;
use serde_json::json;

use crate::client::{ApiRequest, MollieClient, seg};
use crate::error::Result;
use crate::types::{
    Method, Organization, Page, Payment, PaymentLink, Permission, Profile, Query, Terminal, WebhookSubscription,
};

impl MollieClient {
    // ---- profiles ----

    /// Create a profile: `POST /v2/profiles` (OAuth `profiles.write`).
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_profile(&self, body: &impl Serialize) -> Result<Profile> {
        self.create("v2/profiles".to_owned(), body).await
    }

    /// Get a profile: `GET /v2/profiles/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown profile.
    pub async fn get_profile(&self, id: &str) -> Result<Profile> {
        self.fetch(format!("v2/profiles/{}", seg(id)), &Query::new()).await
    }

    /// The profile of the API key: `GET /v2/profiles/me`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn get_current_profile(&self) -> Result<Profile> {
        self.fetch("v2/profiles/me".to_owned(), &Query::new()).await
    }

    /// List profiles: `GET /v2/profiles`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_profiles(&self, query: &Query) -> Result<Page<Profile>> {
        self.fetch_page("v2/profiles".to_owned(), query).await
    }

    /// Update a profile: `PATCH /v2/profiles/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_profile(&self, id: &str, body: &impl Serialize) -> Result<Profile> {
        self.update(format!("v2/profiles/{}", seg(id)), body).await
    }

    /// Delete a profile: `DELETE /v2/profiles/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn delete_profile(&self, id: &str) -> Result<()> {
        self.remove(format!("v2/profiles/{}", seg(id)), &Query::new()).await
    }

    /// Enable a payment method on a profile: `POST /v2/profiles/{id}/methods/{method}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn enable_method(&self, profile_id: &str, method: &str) -> Result<Method> {
        self.create(
            format!("v2/profiles/{}/methods/{}", seg(profile_id), seg(method)),
            &json!({}),
        )
        .await
    }

    /// Disable a payment method on a profile: `DELETE /v2/profiles/{id}/methods/{method}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn disable_method(&self, profile_id: &str, method: &str) -> Result<()> {
        self.remove(
            format!("v2/profiles/{}/methods/{}", seg(profile_id), seg(method)),
            &Query::new(),
        )
        .await
    }

    // ---- organizations and permissions ----

    /// The organization of the access token: `GET /v2/organizations/me`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn get_current_organization(&self) -> Result<Organization> {
        self.fetch("v2/organizations/me".to_owned(), &Query::new()).await
    }

    /// Get an organization: `GET /v2/organizations/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown organization.
    pub async fn get_organization(&self, id: &str) -> Result<Organization> {
        self.fetch(format!("v2/organizations/{}", seg(id)), &Query::new()).await
    }

    /// The permissions of the access token: `GET /v2/permissions`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_permissions(&self) -> Result<Page<Permission>> {
        self.fetch_page("v2/permissions".to_owned(), &Query::new()).await
    }

    /// One permission: `GET /v2/permissions/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown permission.
    pub async fn get_permission(&self, id: &str) -> Result<Permission> {
        self.fetch(format!("v2/permissions/{}", seg(id)), &Query::new()).await
    }

    /// Whether the access token holds a permission, such as `webhooks.write`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn has_permission(&self, id: &str) -> Result<bool> {
        Ok(self
            .list_permissions()
            .await?
            .items
            .iter()
            .any(|permission| permission.id == id && permission.granted))
    }

    // ---- payment links ----

    /// Create a payment link: `POST /v2/payment-links`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_payment_link(&self, body: &impl Serialize) -> Result<PaymentLink> {
        self.create("v2/payment-links".to_owned(), body).await
    }

    /// Get a payment link: `GET /v2/payment-links/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown link.
    pub async fn get_payment_link(&self, id: &str) -> Result<PaymentLink> {
        self.fetch(format!("v2/payment-links/{}", seg(id)), &Query::new()).await
    }

    /// List payment links: `GET /v2/payment-links`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_payment_links(&self, query: &Query) -> Result<Page<PaymentLink>> {
        self.fetch_page("v2/payment-links".to_owned(), query).await
    }

    /// Update a payment link: `PATCH /v2/payment-links/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_payment_link(&self, id: &str, body: &impl Serialize) -> Result<PaymentLink> {
        self.update(format!("v2/payment-links/{}", seg(id)), body).await
    }

    /// Delete a payment link: `DELETE /v2/payment-links/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn delete_payment_link(&self, id: &str) -> Result<()> {
        self.remove(format!("v2/payment-links/{}", seg(id)), &Query::new())
            .await
    }

    /// The payments made through a link: `GET /v2/payment-links/{id}/payments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_payment_link_payments(&self, id: &str, query: &Query) -> Result<Page<Payment>> {
        self.fetch_page(format!("v2/payment-links/{}/payments", seg(id)), query)
            .await
    }

    // ---- webhooks API ----

    /// Create a webhook subscription: `POST /v2/webhooks`. The answer carries the signing secret
    /// ([`WebhookSubscription::webhook_secret`]) once; store it as
    /// `MOLLIE_WEBHOOK_SIGNING_SECRETS`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure (422 for an unreachable URL).
    pub async fn create_webhook(&self, body: &impl Serialize) -> Result<WebhookSubscription> {
        self.create("v2/webhooks".to_owned(), body).await
    }

    /// Get a webhook subscription: `GET /v2/webhooks/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown webhook.
    pub async fn get_webhook(&self, id: &str) -> Result<WebhookSubscription> {
        self.fetch(format!("v2/webhooks/{}", seg(id)), &Query::new()).await
    }

    /// List webhook subscriptions: `GET /v2/webhooks`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_webhooks(&self, query: &Query) -> Result<Page<WebhookSubscription>> {
        self.fetch_page("v2/webhooks".to_owned(), query).await
    }

    /// Update a webhook subscription: `PATCH /v2/webhooks/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_webhook(&self, id: &str, body: &impl Serialize) -> Result<WebhookSubscription> {
        self.update(format!("v2/webhooks/{}", seg(id)), body).await
    }

    /// Delete a webhook subscription: `DELETE /v2/webhooks/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn delete_webhook(&self, id: &str) -> Result<()> {
        self.remove(format!("v2/webhooks/{}", seg(id)), &Query::new()).await
    }

    /// Ask Mollie to send a test event to a webhook: `POST /v2/webhooks/{id}/ping` (202).
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] (422) for a deleted webhook.
    pub async fn test_webhook(&self, id: &str) -> Result<()> {
        self.unit(ApiRequest::post(format!("v2/webhooks/{}/ping", seg(id))).json(&json!({}))?)
            .await
    }

    // ---- terminals ----

    /// List terminals: `GET /v2/terminals`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_terminals(&self, query: &Query) -> Result<Page<Terminal>> {
        self.fetch_page("v2/terminals".to_owned(), query).await
    }

    /// Get a terminal: `GET /v2/terminals/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown terminal.
    pub async fn get_terminal(&self, id: &str) -> Result<Terminal> {
        self.fetch(format!("v2/terminals/{}", seg(id)), &Query::new()).await
    }
}

//! Customers, mandates and subscriptions (recurring payments).
//!
//! <https://docs.mollie.com/reference/customers-api>, <https://docs.mollie.com/reference/mandates-api>,
//! <https://docs.mollie.com/reference/subscriptions-api>

use serde::Serialize;

use crate::client::{MollieClient, seg};
use crate::error::Result;
use crate::types::{Customer, Mandate, Page, Payment, Query, Subscription};

impl MollieClient {
    /// Create a customer: `POST /v2/customers`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_customer(&self, body: &impl Serialize) -> Result<Customer> {
        self.create("v2/customers".to_owned(), body).await
    }

    /// Get a customer: `GET /v2/customers/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown customer.
    pub async fn get_customer(&self, id: &str) -> Result<Customer> {
        self.fetch(format!("v2/customers/{}", seg(id)), &Query::new()).await
    }

    /// List customers: `GET /v2/customers`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_customers(&self, query: &Query) -> Result<Page<Customer>> {
        self.fetch_page("v2/customers".to_owned(), query).await
    }

    /// Update a customer: `PATCH /v2/customers/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_customer(&self, id: &str, body: &impl Serialize) -> Result<Customer> {
        self.update(format!("v2/customers/{}", seg(id)), body).await
    }

    /// Delete a customer and its mandates and subscriptions: `DELETE /v2/customers/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn delete_customer(&self, id: &str) -> Result<()> {
        self.remove(format!("v2/customers/{}", seg(id)), &Query::new()).await
    }

    /// Create a payment for a customer: `POST /v2/customers/{id}/payments`. Use it for the first
    /// payment of a mandate (`sequenceType: first`) and for recurring charges.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_customer_payment(&self, customer_id: &str, body: &impl Serialize) -> Result<Payment> {
        self.create(format!("v2/customers/{}/payments", seg(customer_id)), body)
            .await
    }

    /// List the payments of a customer: `GET /v2/customers/{id}/payments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_customer_payments(&self, customer_id: &str, query: &Query) -> Result<Page<Payment>> {
        self.fetch_page(format!("v2/customers/{}/payments", seg(customer_id)), query)
            .await
    }

    // ---- mandates ----

    /// Create a mandate: `POST /v2/customers/{id}/mandates`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_mandate(&self, customer_id: &str, body: &impl Serialize) -> Result<Mandate> {
        self.create(format!("v2/customers/{}/mandates", seg(customer_id)), body)
            .await
    }

    /// Get a mandate: `GET /v2/customers/{customerId}/mandates/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown mandate.
    pub async fn get_mandate(&self, customer_id: &str, id: &str) -> Result<Mandate> {
        self.fetch(
            format!("v2/customers/{}/mandates/{}", seg(customer_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    /// List the mandates of a customer: `GET /v2/customers/{id}/mandates`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_mandates(&self, customer_id: &str, query: &Query) -> Result<Page<Mandate>> {
        self.fetch_page(format!("v2/customers/{}/mandates", seg(customer_id)), query)
            .await
    }

    /// Revoke a mandate: `DELETE /v2/customers/{customerId}/mandates/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn revoke_mandate(&self, customer_id: &str, id: &str) -> Result<()> {
        self.remove(
            format!("v2/customers/{}/mandates/{}", seg(customer_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    // ---- subscriptions ----

    /// Create a subscription: `POST /v2/customers/{id}/subscriptions`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure (422 when the customer has no valid mandate).
    pub async fn create_subscription(&self, customer_id: &str, body: &impl Serialize) -> Result<Subscription> {
        self.create(format!("v2/customers/{}/subscriptions", seg(customer_id)), body)
            .await
    }

    /// Get a subscription: `GET /v2/customers/{customerId}/subscriptions/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown subscription.
    pub async fn get_subscription(&self, customer_id: &str, id: &str) -> Result<Subscription> {
        self.fetch(
            format!("v2/customers/{}/subscriptions/{}", seg(customer_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    /// List the subscriptions of a customer: `GET /v2/customers/{id}/subscriptions`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_subscriptions(&self, customer_id: &str, query: &Query) -> Result<Page<Subscription>> {
        self.fetch_page(format!("v2/customers/{}/subscriptions", seg(customer_id)), query)
            .await
    }

    /// List all subscriptions of the account: `GET /v2/subscriptions`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_all_subscriptions(&self, query: &Query) -> Result<Page<Subscription>> {
        self.fetch_page("v2/subscriptions".to_owned(), query).await
    }

    /// Update a subscription: `PATCH /v2/customers/{customerId}/subscriptions/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_subscription(
        &self,
        customer_id: &str,
        id: &str,
        body: &impl Serialize,
    ) -> Result<Subscription> {
        self.update(
            format!("v2/customers/{}/subscriptions/{}", seg(customer_id), seg(id)),
            body,
        )
        .await
    }

    /// Cancel a subscription: `DELETE /v2/customers/{customerId}/subscriptions/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn cancel_subscription(&self, customer_id: &str, id: &str) -> Result<Subscription> {
        self.remove_json(
            format!("v2/customers/{}/subscriptions/{}", seg(customer_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    /// List the payments of a subscription:
    /// `GET /v2/customers/{customerId}/subscriptions/{id}/payments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_subscription_payments(
        &self,
        customer_id: &str,
        id: &str,
        query: &Query,
    ) -> Result<Page<Payment>> {
        self.fetch_page(
            format!("v2/customers/{}/subscriptions/{}/payments", seg(customer_id), seg(id)),
            query,
        )
        .await
    }
}

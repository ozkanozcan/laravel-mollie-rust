//! The Orders API and its shipments. Mollie no longer recommends the Orders API (use payments
//! with `lines`), but existing integrations still use it.
//!
//! <https://docs.mollie.com/reference/orders-api>, <https://docs.mollie.com/reference/shipments-api>

use serde::Serialize;

use crate::client::{MollieClient, seg};
use crate::error::Result;
use crate::types::{Order, Page, Payment, Query, Refund, Shipment};

impl MollieClient {
    /// Create an order: `POST /v2/orders`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_order(&self, body: &impl Serialize) -> Result<Order> {
        self.create("v2/orders".to_owned(), body).await
    }

    /// Get an order: `GET /v2/orders/{id}` (`Query::new().embed(&["payments"])` embeds payments).
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown order.
    pub async fn get_order(&self, id: &str, query: &Query) -> Result<Order> {
        self.fetch(format!("v2/orders/{}", seg(id)), query).await
    }

    /// List orders: `GET /v2/orders`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_orders(&self, query: &Query) -> Result<Page<Order>> {
        self.fetch_page("v2/orders".to_owned(), query).await
    }

    /// Update an order: `PATCH /v2/orders/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_order(&self, id: &str, body: &impl Serialize) -> Result<Order> {
        self.update(format!("v2/orders/{}", seg(id)), body).await
    }

    /// Cancel an order: `DELETE /v2/orders/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] (422) when the order can no longer be cancelled.
    pub async fn cancel_order(&self, id: &str) -> Result<Order> {
        self.remove_json(format!("v2/orders/{}", seg(id)), &Query::new()).await
    }

    /// Update one order line: `PATCH /v2/orders/{orderId}/lines/{lineId}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_order_line(&self, order_id: &str, line_id: &str, body: &impl Serialize) -> Result<Order> {
        self.update(format!("v2/orders/{}/lines/{}", seg(order_id), seg(line_id)), body)
            .await
    }

    /// Cancel order lines: `DELETE /v2/orders/{id}/lines` with `{ "lines": [{ "id": ... }] }`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn cancel_order_lines(&self, order_id: &str, body: &impl Serialize) -> Result<()> {
        use crate::client::ApiRequest;

        self.unit(ApiRequest::delete(format!("v2/orders/{}/lines", seg(order_id))).json(body)?)
            .await
    }

    /// Pay an order again with another method: `POST /v2/orders/{id}/payments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_order_payment(&self, order_id: &str, body: &impl Serialize) -> Result<Payment> {
        self.create(format!("v2/orders/{}/payments", seg(order_id)), body).await
    }

    /// Refund order lines: `POST /v2/orders/{id}/refunds`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_order_refund(&self, order_id: &str, body: &impl Serialize) -> Result<Refund> {
        self.create(format!("v2/orders/{}/refunds", seg(order_id)), body).await
    }

    /// List the refunds of an order: `GET /v2/orders/{id}/refunds`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_order_refunds(&self, order_id: &str, query: &Query) -> Result<Page<Refund>> {
        self.fetch_page(format!("v2/orders/{}/refunds", seg(order_id)), query)
            .await
    }

    // ---- shipments ----

    /// Ship order lines (this captures authorized payments): `POST /v2/orders/{id}/shipments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn create_shipment(&self, order_id: &str, body: &impl Serialize) -> Result<Shipment> {
        self.create(format!("v2/orders/{}/shipments", seg(order_id)), body)
            .await
    }

    /// Get a shipment: `GET /v2/orders/{orderId}/shipments/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown shipment.
    pub async fn get_shipment(&self, order_id: &str, id: &str) -> Result<Shipment> {
        self.fetch(
            format!("v2/orders/{}/shipments/{}", seg(order_id), seg(id)),
            &Query::new(),
        )
        .await
    }

    /// List the shipments of an order: `GET /v2/orders/{id}/shipments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_shipments(&self, order_id: &str, query: &Query) -> Result<Page<Shipment>> {
        self.fetch_page(format!("v2/orders/{}/shipments", seg(order_id)), query)
            .await
    }

    /// Update the tracking of a shipment: `PATCH /v2/orders/{orderId}/shipments/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn update_shipment(&self, order_id: &str, id: &str, body: &impl Serialize) -> Result<Shipment> {
        self.update(format!("v2/orders/{}/shipments/{}", seg(order_id), seg(id)), body)
            .await
    }
}

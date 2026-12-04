//! Settlements. <https://docs.mollie.com/reference/settlements-api>

use crate::client::{MollieClient, seg};
use crate::error::Result;
use crate::types::{Capture, Chargeback, Page, Payment, Query, Refund, Settlement};

impl MollieClient {
    /// List settlements: `GET /v2/settlements`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_settlements(&self, query: &Query) -> Result<Page<Settlement>> {
        self.fetch_page("v2/settlements".to_owned(), query).await
    }

    /// Get a settlement: `GET /v2/settlements/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown settlement.
    pub async fn get_settlement(&self, id: &str) -> Result<Settlement> {
        self.fetch(format!("v2/settlements/{}", seg(id)), &Query::new()).await
    }

    /// The open settlement, collecting the current payments: `GET /v2/settlements/open`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn get_open_settlement(&self) -> Result<Settlement> {
        self.fetch("v2/settlements/open".to_owned(), &Query::new()).await
    }

    /// The next settlement, to be paid out first: `GET /v2/settlements/next`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn get_next_settlement(&self) -> Result<Settlement> {
        self.fetch("v2/settlements/next".to_owned(), &Query::new()).await
    }

    /// The payments of a settlement: `GET /v2/settlements/{id}/payments`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_settlement_payments(&self, id: &str, query: &Query) -> Result<Page<Payment>> {
        self.fetch_page(format!("v2/settlements/{}/payments", seg(id)), query)
            .await
    }

    /// The refunds of a settlement: `GET /v2/settlements/{id}/refunds`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_settlement_refunds(&self, id: &str, query: &Query) -> Result<Page<Refund>> {
        self.fetch_page(format!("v2/settlements/{}/refunds", seg(id)), query)
            .await
    }

    /// The chargebacks of a settlement: `GET /v2/settlements/{id}/chargebacks`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_settlement_chargebacks(&self, id: &str, query: &Query) -> Result<Page<Chargeback>> {
        self.fetch_page(format!("v2/settlements/{}/chargebacks", seg(id)), query)
            .await
    }

    /// The captures of a settlement: `GET /v2/settlements/{id}/captures`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_settlement_captures(&self, id: &str, query: &Query) -> Result<Page<Capture>> {
        self.fetch_page(format!("v2/settlements/{}/captures", seg(id)), query)
            .await
    }
}

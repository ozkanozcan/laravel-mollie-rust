//! Balances. <https://docs.mollie.com/reference/balances-api>

use serde_json::Value;

use crate::client::{MollieClient, seg};
use crate::error::Result;
use crate::types::{Balance, Page, Query};

impl MollieClient {
    /// List balances: `GET /v2/balances`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_balances(&self, query: &Query) -> Result<Page<Balance>> {
        self.fetch_page("v2/balances".to_owned(), query).await
    }

    /// Get a balance: `GET /v2/balances/{id}`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] for an unknown balance.
    pub async fn get_balance(&self, id: &str) -> Result<Balance> {
        self.fetch(format!("v2/balances/{}", seg(id)), &Query::new()).await
    }

    /// The primary balance: `GET /v2/balances/primary`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn get_primary_balance(&self) -> Result<Balance> {
        self.fetch("v2/balances/primary".to_owned(), &Query::new()).await
    }

    /// A report of a balance: `GET /v2/balances/{id}/report`. Pass `from`, `until` (dates) and
    /// optionally `grouping` through the query.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn get_balance_report(&self, id: &str, query: &Query) -> Result<Value> {
        self.fetch(format!("v2/balances/{}/report", seg(id)), query).await
    }

    /// The movements of a balance: `GET /v2/balances/{id}/transactions`.
    ///
    /// # Errors
    ///
    /// [`crate::Error::Api`] on failure.
    pub async fn list_balance_transactions(&self, id: &str, query: &Query) -> Result<Page<Value>> {
        self.fetch_page(format!("v2/balances/{}/transactions", seg(id)), query)
            .await
    }
}

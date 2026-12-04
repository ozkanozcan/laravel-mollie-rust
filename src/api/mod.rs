//! Every Mollie API group, as `impl MollieClient` blocks.
//!
//! Paths follow the v2 reference at <https://docs.mollie.com/reference/overview>. Methods that
//! create or change something take any `impl Serialize` body: the typed request structs in
//! [`crate::requests`] or a `serde_json::Value`.

mod account;
mod balances;
pub(crate) mod connect;
mod customers;
mod orders;
mod payments;
mod settlements;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::client::{ApiRequest, MollieClient};
use crate::error::Result;
use crate::types::{Page, Query};

impl MollieClient {
    /// `GET path`, decoded as one object.
    pub(crate) async fn fetch<T: DeserializeOwned>(&self, path: String, query: &Query) -> Result<T> {
        self.json(ApiRequest::get(path).query(query)).await
    }

    /// `GET path`, decoded as a page of objects.
    pub(crate) async fn fetch_page<T: DeserializeOwned>(&self, path: String, query: &Query) -> Result<Page<T>> {
        self.json(ApiRequest::get(path).query(query)).await
    }

    /// `POST path` with a body.
    pub(crate) async fn create<T: DeserializeOwned>(&self, path: String, body: &impl Serialize) -> Result<T> {
        self.json(ApiRequest::post(path).json(body)?).await
    }

    /// `PATCH path` with a body.
    pub(crate) async fn update<T: DeserializeOwned>(&self, path: String, body: &impl Serialize) -> Result<T> {
        self.json(ApiRequest::patch(path).json(body)?).await
    }

    /// `DELETE path`, answering nothing (`204 No Content`).
    pub(crate) async fn remove(&self, path: String, query: &Query) -> Result<()> {
        self.unit(ApiRequest::delete(path).query(query)).await
    }

    /// `DELETE path`, answering the cancelled object.
    pub(crate) async fn remove_json<T: DeserializeOwned>(&self, path: String, query: &Query) -> Result<T> {
        self.json(ApiRequest::delete(path).query(query)).await
    }
}

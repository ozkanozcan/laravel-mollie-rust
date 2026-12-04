#![allow(dead_code)]

use std::time::Duration;

use laravel_mollie::{MollieClient, MollieConfig, RetryPolicy};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub const KEY: &str = "test_dHar4XY7LxsDOtmnkVtjNVWXLSlXsM";

/// A client pointed at the mock server, with instant retries.
pub fn client(server: &MockServer) -> MollieClient {
    MollieClient::builder(MollieConfig::new(KEY).api_url(server.uri()))
        .retry_policy(RetryPolicy::linear(2, Duration::ZERO))
        .build()
        .unwrap()
}

pub async fn setup() -> (MockServer, MollieClient) {
    let server = MockServer::start().await;
    let mollie = client(&server);

    (server, mollie)
}

pub fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

pub fn created(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(201).set_body_json(body)
}

pub fn no_content() -> ResponseTemplate {
    ResponseTemplate::new(204)
}

/// A list answer: `{ count, _embedded: { <name>: items }, _links }`.
pub fn list(name: &str, items: Vec<Value>) -> Value {
    json!({
        "count": items.len(),
        "_embedded": { name: items },
        "_links": { "self": { "href": "https://api.mollie.com/v2/x", "type": "application/hal+json" }, "next": null, "previous": null }
    })
}

/// Mount `METHOD path` answering `response`, expecting exactly one call with the API key.
pub async fn expect(server: &MockServer, verb: &str, route: &str, response: ResponseTemplate) {
    Mock::given(method(verb))
        .and(path(route))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

/// Like [`expect`] for a call made `times` times.
pub async fn expect_times(server: &MockServer, times: u64, verb: &str, route: &str, response: ResponseTemplate) {
    Mock::given(method(verb))
        .and(path(route))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(response)
        .expect(times)
        .mount(server)
        .await;
}

/// The JSON body of the last request to `route`.
pub async fn body_of(server: &MockServer, route: &str) -> Value {
    let requests = server.received_requests().await.unwrap();
    let request = requests
        .iter()
        .rev()
        .find(|request| request.url.path() == route)
        .unwrap_or_else(|| panic!("no request to {route}"));

    serde_json::from_slice(&request.body).unwrap_or(Value::Null)
}

/// The query string of the last request to `route`.
pub async fn query_of(server: &MockServer, route: &str) -> String {
    let requests = server.received_requests().await.unwrap();

    requests
        .iter()
        .rev()
        .find(|request| request.url.path() == route)
        .and_then(|request| request.url.query().map(str::to_owned))
        .unwrap_or_default()
}

pub fn payment(id: &str, status: &str) -> Value {
    json!({
        "resource": "payment", "id": id, "mode": "test", "status": status,
        "amount": { "currency": "EUR", "value": "10.00" },
        "description": "Order 12345", "method": "ideal",
        "sequenceType": "oneoff",
        "redirectUrl": "https://shop.example/return",
        "metadata": { "order_id": 12345 },
        "_links": {
            "self": { "href": format!("https://api.mollie.com/v2/payments/{id}"), "type": "application/hal+json" },
            "checkout": { "href": "https://www.mollie.com/checkout/select-method/7UhSN1zuXS", "type": "text/html" }
        }
    })
}

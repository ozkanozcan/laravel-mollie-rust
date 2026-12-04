//! The client core: auth, testmode, idempotency, retries, errors, pagination.

mod common;

use std::time::Duration;

use common::{KEY, body_of, client, created, expect, list, ok, payment, query_of, setup};
use laravel_mollie::{
    Amount, CreatePayment, Error, MollieClient, MollieConfig, Page, Payment, Query, RetryPolicy, RetryStrategy, Sort,
};
use serde_json::json;
use wiremock::matchers::{header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn requests_carry_the_key_a_user_agent_and_an_idempotency_key() {
    let (server, mollie) = setup().await;
    expect(
        &server,
        "POST",
        "/v2/payments",
        created(payment("tr_7UhSN1zuXS", "open")),
    )
    .await;

    let payment = mollie
        .create_payment(&CreatePayment::new(
            Amount::new("EUR", "10.00"),
            "Order 12345",
            "https://shop.example/return",
        ))
        .await
        .unwrap();

    assert_eq!(payment.id, "tr_7UhSN1zuXS");
    assert_eq!(
        payment.checkout_url(),
        Some("https://www.mollie.com/checkout/select-method/7UhSN1zuXS")
    );

    let requests = server.received_requests().await.unwrap();
    let headers = &requests[0].headers;
    assert!(
        headers
            .get("user-agent")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("MollieLaravelRust/")
    );
    assert!(headers.get("idempotency-key").is_some());
    assert_eq!(
        body_of(&server, "/v2/payments").await,
        json!({
            "amount": { "currency": "EUR", "value": "10.00" },
            "description": "Order 12345",
            "redirectUrl": "https://shop.example/return"
        })
    );
}

#[tokio::test]
async fn get_requests_have_no_idempotency_key() {
    let (server, mollie) = setup().await;
    expect(&server, "GET", "/v2/payments/tr_1", ok(payment("tr_1", "paid"))).await;

    assert!(mollie.get_payment("tr_1").await.unwrap().is_paid());
    assert!(
        server.received_requests().await.unwrap()[0]
            .headers
            .get("idempotency-key")
            .is_none()
    );
}

#[tokio::test]
async fn a_chosen_idempotency_key_is_sent_and_idempotency_can_be_turned_off() {
    let (server, mollie) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v2/customers"))
        .respond_with(created(json!({ "id": "cst_1" })))
        .mount(&server)
        .await;

    mollie
        .with_idempotency_key(Some("order-12345"))
        .create_customer(&json!({ "name": "A" }))
        .await
        .unwrap();

    let off = MollieClient::new(MollieConfig::new(KEY).api_url(server.uri()).idempotency(false)).unwrap();
    off.create_customer(&json!({ "name": "B" })).await.unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests[0].headers.get("idempotency-key").unwrap(), "order-12345");
    assert!(requests[1].headers.get("idempotency-key").is_none());
}

#[tokio::test]
async fn testmode_goes_in_the_query_for_gets_and_in_the_body_for_posts() {
    let (server, mollie) = setup().await;
    Mock::given(header_exists("authorization"))
        .respond_with(ok(payment("tr_1", "open")))
        .mount(&server)
        .await;
    let mollie = mollie.with_token("access_token_1").with_testmode(true);

    mollie.get_payment("tr_1").await.unwrap();
    mollie.cancel_payment("tr_1").await.unwrap();
    mollie
        .create_payment(&json!({ "amount": { "currency": "EUR", "value": "1.00" } }))
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests[0].url.query(), Some("testmode=true"));
    assert_eq!(requests[1].method.as_str(), "DELETE");
    assert_eq!(requests[1].url.query(), Some("testmode=true"));
    assert_eq!(
        requests[0].headers.get("authorization").unwrap(),
        "Bearer access_token_1"
    );
    let body: serde_json::Value = serde_json::from_slice(&requests[2].body).unwrap();
    assert_eq!(body["testmode"], true);
    assert!(mollie.uses_access_token());
}

#[tokio::test]
async fn a_rate_limit_is_retried_with_the_retry_after_delay() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/payments/tr_1"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "0")
                .set_body_json(json!({
                    "status": 429, "title": "Too Many Requests", "detail": "slow down"
                })),
        )
        .up_to_n_times(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/payments/tr_1"))
        .respond_with(ok(payment("tr_1", "paid")))
        .mount(&server)
        .await;

    assert!(client(&server).get_payment("tr_1").await.unwrap().is_paid());
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
}

#[tokio::test]
async fn a_long_retry_after_is_returned_instead_of_waited_for() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "120")
                .set_body_json(json!({
                    "status": 429, "title": "Too Many Requests", "detail": "slow down"
                })),
        )
        .mount(&server)
        .await;

    let error = client(&server).get_payment("tr_1").await.unwrap_err();
    let api = error.api().unwrap();

    assert!(api.is_rate_limit());
    assert_eq!(api.retry_after(), Some(Duration::from_secs(120)));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_post_is_retried_with_the_same_idempotency_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({ "status": 429, "title": "x", "detail": "y" })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(created(payment("tr_1", "open")))
        .mount(&server)
        .await;

    client(&server).create_payment(&json!({})).await.unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].headers.get("idempotency-key"),
        requests[1].headers.get("idempotency-key")
    );
}

#[tokio::test]
async fn a_post_without_an_idempotency_key_is_never_retried() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({ "status": 429, "title": "x", "detail": "y" })))
        .mount(&server)
        .await;
    let mollie = MollieClient::new(
        MollieConfig::new(KEY)
            .api_url(server.uri())
            .idempotency(false)
            .retry(RetryPolicy::linear(3, Duration::ZERO)),
    )
    .unwrap();

    assert!(
        mollie
            .create_payment(&json!({}))
            .await
            .unwrap_err()
            .api()
            .unwrap()
            .is_rate_limit()
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn validation_errors_expose_title_detail_field_and_documentation() {
    let (server, mollie) = setup().await;
    expect(
        &server,
        "POST",
        "/v2/payments",
        ResponseTemplate::new(422).set_body_json(json!({
            "status": 422, "title": "Unprocessable Entity",
            "detail": "The amount is higher than the maximum", "field": "amount",
            "_links": { "documentation": { "href": "https://docs.mollie.com/overview/handling-errors", "type": "text/html" } }
        })),
    )
    .await;

    let error = mollie.create_payment(&json!({})).await.unwrap_err();
    let api = error.api().unwrap();

    assert_eq!(error.http_status(), 422);
    assert!(api.is_validation());
    assert_eq!(api.title(), "Unprocessable Entity");
    assert_eq!(api.field(), Some("amount"));
    assert_eq!(
        api.documentation_url(),
        Some("https://docs.mollie.com/overview/handling-errors")
    );
    assert!(error.to_string().contains("higher than the maximum"));
}

#[tokio::test]
async fn unauthorized_and_not_found_are_told_apart() {
    let (server, mollie) = setup().await;
    expect(
        &server,
        "GET",
        "/v2/payments/tr_none",
        ResponseTemplate::new(404).set_body_json(json!({
            "status": 404, "title": "Not Found", "detail": "No payment exists with token tr_none."
        })),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/customers/cst_1",
        ResponseTemplate::new(401).set_body_string("nope"),
    )
    .await;

    assert!(
        mollie
            .get_payment("tr_none")
            .await
            .unwrap_err()
            .api()
            .unwrap()
            .is_not_found()
    );

    let unauthorized = mollie.get_customer("cst_1").await.unwrap_err();
    assert!(unauthorized.api().unwrap().is_unauthorized());
    assert_eq!(unauthorized.api().unwrap().raw(), &json!("nope"));
}

#[tokio::test]
async fn a_missing_key_is_a_config_error() {
    assert!(matches!(
        MollieClient::new(MollieConfig::new("  ")),
        Err(Error::Config(_))
    ));
    assert!(
        MollieClient::builder(MollieConfig::new(""))
            .without_key_check()
            .build()
            .is_ok()
    );
}

#[tokio::test]
async fn debug_output_never_contains_the_key() {
    let config = MollieConfig::new(KEY).signing_secrets(["whsec_secret"]);
    let mollie = MollieClient::new(config.clone()).unwrap();
    let text = format!("{config:?} {mollie:?}");

    assert!(!text.contains(KEY));
    assert!(!text.contains("whsec_secret"));
}

#[tokio::test]
async fn pages_decode_items_count_and_cursors() {
    let (server, mollie) = setup().await;
    let mut body = list("payments", vec![payment("tr_1", "paid"), payment("tr_2", "open")]);
    body["_links"]["next"] =
        json!({ "href": "https://api.mollie.com/v2/payments?from=tr_3&limit=2", "type": "application/hal+json" });
    expect(&server, "GET", "/v2/payments", ok(body)).await;

    let page: Page<Payment> = mollie
        .list_payments(&Query::new().limit(2).sort(Sort::Asc).with("profileId", "pfl_1"))
        .await
        .unwrap();

    assert_eq!(page.count, 2);
    assert_eq!(page.items[1].id, "tr_2");
    assert_eq!(page.next_cursor().as_deref(), Some("tr_3"));
    assert!(page.has_next());
    assert_eq!(page.previous_cursor(), None);
    assert_eq!(
        query_of(&server, "/v2/payments").await,
        "limit=2&sort=asc&profileId=pfl_1"
    );
}

#[test]
fn query_encodes_sorted_and_replaces_duplicates() {
    let query = Query::new()
        .from("tr_1")
        .limit(5)
        .limit(10)
        .embed(&["refunds", "chargebacks"]);

    assert_eq!(query.encode(), "embed=refunds%2Cchargebacks&from=tr_1&limit=10");
}

#[test]
fn amounts_convert_to_and_from_minor_units() {
    assert_eq!(Amount::from_minor("eur", 1000).value, "10.00");
    assert_eq!(Amount::from_minor("EUR", 5).value, "0.05");
    assert_eq!(Amount::from_minor("EUR", -250).value, "-2.50");
    assert_eq!(Amount::from_minor("JPY", 1500).value, "1500");
    assert_eq!(Amount::new("EUR", "10.5").minor_units(), Some(1050));
    assert_eq!(Amount::new("EUR", "10.555").minor_units(), None);
    assert_eq!(Amount::new("EUR", "10.50").minor_units(), Some(1050));
    assert_eq!(Amount::new("JPY", "1500").minor_units(), Some(1500));
    assert_eq!(Amount::new("EUR", "abc").minor_units(), None);
    assert_eq!(Amount::new("EUR", "10.00").to_string(), "10.00 EUR");
}

#[test]
fn the_retry_strategies_compute_their_delays() {
    let linear = RetryPolicy::linear(5, Duration::from_millis(100));
    assert_eq!(linear.backoff(1), Duration::from_millis(100));
    assert_eq!(linear.backoff(3), Duration::from_millis(300));

    let mut exponential = RetryPolicy::exponential(5, Duration::from_millis(100));
    exponential.strategy = RetryStrategy::Exponential {
        multiplier: 2.0,
        max_delay: Duration::from_millis(500),
        jitter: false,
    };
    assert_eq!(exponential.backoff(1), Duration::from_millis(100));
    assert_eq!(exponential.backoff(3), Duration::from_millis(400));
    assert_eq!(exponential.backoff(4), Duration::from_millis(500));

    let jittered = RetryPolicy::exponential(5, Duration::from_millis(100));
    for attempt in 1..6 {
        assert!(jittered.backoff(attempt) <= Duration::from_secs(30));
    }

    assert_eq!(laravel_mollie::parse_retry_after("7"), Some(Duration::from_secs(7)));
    assert_eq!(
        laravel_mollie::parse_retry_after("Wed, 21 Oct 2015 07:28:00 GMT"),
        Some(Duration::ZERO)
    );
    assert_eq!(laravel_mollie::parse_retry_after("soon"), None);
    assert!(!RetryPolicy::is_safe_to_retry("POST", false));
    assert!(RetryPolicy::is_safe_to_retry("POST", true));
    assert!(RetryPolicy::is_safe_to_retry("DELETE", false));
}

#[tokio::test]
async fn send_raw_reaches_unwrapped_endpoints() {
    let (server, mollie) = setup().await;
    expect(&server, "GET", "/v2/something", ok(json!({ "hello": "world" }))).await;

    assert_eq!(
        mollie.send_raw("GET", "v2/something", None).await.unwrap()["hello"],
        "world"
    );
}

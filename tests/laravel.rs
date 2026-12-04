//! The Laravel Rust integration: config section, provider, container, webhook handler, command.
#![cfg(feature = "laravel")]

mod common;

use std::sync::Arc;

use laravel::event;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use laravel_mollie::{
    LegacyPaymentWebhook, MollieClient, MollieSection, MollieServiceProvider, MollieWebhook, RetryStrategy,
    SignatureValidator, WebhookEvent,
};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EVENT: &str = include_str!("fixtures/event.json");
const KEY: &str = "test_dHar4XY7LxsDOtmnkVtjNVWXLSlXsM";

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(MollieServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.any("/webhooks/mollie", MollieWebhook::handler);
                route.any("/webhooks/mollie-legacy", MollieWebhook::legacy_handler);
            });
        })
        .with_envs([("MOLLIE_KEY", KEY), ("MOLLIE_RETRY_MAX_RETRIES", "0")])
}

fn create() -> Application {
    configure()
        .with_env("MOLLIE_WEBHOOK_SIGNING_SECRETS", "old-secret, new-secret")
        .create()
}

fn signed(request: laravel::testing::TestRequest, secret: &str) -> laravel::testing::TestRequest {
    request.header("content-type", "application/json").header(
        "X-Mollie-Signature",
        SignatureValidator::sign(EVENT.as_bytes(), secret).unwrap(),
    )
}

#[laravel::test(app = create)]
async fn the_client_is_a_singleton_built_from_the_config(app: Application) -> laravel::Result<()> {
    let first: Arc<MollieClient> = app.resolve::<MollieClient>().await.into();
    let second: Arc<MollieClient> = app.resolve::<MollieClient>().await.into();

    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(first.config().key, KEY);
    assert_eq!(first.config().api_url, "https://api.mollie.com");
    assert_eq!(first.retry_policy().max_retries, 0);

    let helper = app.scope(async || laravel_mollie::mollie().await).await?;
    assert!(!helper.uses_access_token());

    Ok(())
}

#[laravel::test]
async fn the_section_reads_the_php_environment_variables() {
    let app = configure()
        .with_envs([
            ("MOLLIE_RETRY_STRATEGY", "Exponential"),
            ("MOLLIE_RETRY_MAX_RETRIES", "3"),
            ("MOLLIE_RETRY_DELAY_MS", "250"),
            ("MOLLIE_RETRY_EXPONENTIAL_MULTIPLIER", "3.0"),
            ("MOLLIE_RETRY_EXPONENTIAL_MAX_DELAY_MS", "9000"),
            ("MOLLIE_RETRY_EXPONENTIAL_JITTER", "false"),
            ("MOLLIE_WEBHOOKS_ENABLED", "true"),
            ("MOLLIE_WEBHOOKS_PATH", "/hooks/m"),
            ("MOLLIE_WEBHOOK_SIGNING_SECRETS", "a,b"),
            ("MOLLIE_TESTMODE", "true"),
            ("MOLLIE_IDEMPOTENCY", "false"),
            ("MOLLIE_TIMEOUT", "5"),
            ("MOLLIE_CLIENT_ID", "app_9"),
            ("MOLLIE_CLIENT_SECRET", "client-secret"),
            ("MOLLIE_REDIRECT_URI", "https://example.org/cb"),
        ])
        .create();

    let section = app.config().section::<MollieSection>().clone();
    let config = section.mollie_config();
    let policy = section.retry_policy();

    assert_eq!(config.key, KEY);
    assert_eq!(policy.max_retries, 3);
    assert_eq!(policy.delay.as_millis(), 250);
    assert!(matches!(
        policy.strategy,
        RetryStrategy::Exponential { jitter: false, multiplier, max_delay } if multiplier == 3.0 && max_delay.as_millis() == 9000
    ));
    assert!(section.webhooks_enabled);
    assert_eq!(section.webhooks_path, "/hooks/m");
    assert_eq!(section.webhook_signing_secrets, ["a", "b"]);
    assert_eq!(config.testmode, Some(true));
    assert!(!config.idempotency);
    assert_eq!(config.timeout.as_secs(), 5);
    assert!(
        section
            .connect()
            .unwrap()
            .authorize_url("s")
            .contains("client_id=app_9")
    );
    assert!(!format!("{section:?}").contains("client-secret"));
    assert!(!format!("{section:?}").contains(KEY));
}

#[laravel::test]
async fn the_section_has_the_php_defaults() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(MollieServiceProvider);
        })
        .create();

    let section = app.config().section::<MollieSection>().clone();
    let policy = section.retry_policy();

    assert_eq!(policy.max_retries, 5);
    assert_eq!(policy.delay.as_millis(), 1000);
    assert_eq!(policy.strategy, RetryStrategy::Linear);
    assert!(!section.webhooks_enabled);
    assert_eq!(section.webhooks_path, "/webhooks/mollie");
    assert!(section.webhook_signing_secrets.is_empty());
    assert!(section.connect().is_none());

    // Without a key the client cannot be built.
    assert!(app.scope(async || laravel_mollie::mollie().await).await.is_err());
}

#[laravel::test(app = create)]
async fn a_signed_webhook_dispatches_the_event(app: Application) {
    app.scope(async || {
        let events = event::fake();

        signed(app.post("/webhooks/mollie"), "new-secret")
            .body(EVENT)
            .await
            .assert_status(200);
        signed(app.post("/webhooks/mollie"), "old-secret")
            .body(EVENT)
            .await
            .assert_status(200);

        events.assert_dispatched_where::<WebhookEvent>(|event| {
            event.id == "event_abc" && event.is("payment.paid") && event.entity_id == "tr_7UhSN1zuXS"
        });
    })
    .await;
}

#[laravel::test(app = create)]
async fn missing_and_wrong_signatures_get_401(app: Application) {
    app.scope(async || {
        let events = event::fake();

        app.post("/webhooks/mollie")
            .header("content-type", "application/json")
            .body(EVENT)
            .await
            .assert_status(401);
        signed(app.post("/webhooks/mollie"), "stranger")
            .body(EVENT)
            .await
            .assert_status(401);
        signed(app.post("/webhooks/mollie"), "new-secret")
            .body(EVENT.replace("paid", "failed"))
            .await
            .assert_status(401);

        events.assert_nothing_dispatched();
    })
    .await;
}

#[laravel::test(app = create)]
async fn other_methods_and_non_json_bodies_are_refused(app: Application) {
    app.scope(async || {
        let events = event::fake();

        let response = app.get("/webhooks/mollie").await;
        response.assert_status(405);
        assert_eq!(response.header("allow"), Some("POST"));

        let body = "not json";
        app.post("/webhooks/mollie")
            .header(
                "X-Mollie-Signature",
                SignatureValidator::sign(body.as_bytes(), "new-secret").unwrap(),
            )
            .body(body)
            .await
            .assert_status(400);

        events.assert_nothing_dispatched();
    })
    .await;
}

#[laravel::test]
async fn without_signing_secrets_every_webhook_is_refused() {
    let app = configure().create();

    signed(app.post("/webhooks/mollie"), "anything")
        .body(EVENT)
        .await
        .assert_status(500);
}

#[laravel::test]
async fn a_legacy_webhook_fetches_the_payment_and_dispatches_it() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/payments/tr_7UhSN1zuXS"))
        .respond_with(ResponseTemplate::new(200).set_body_json(common::payment("tr_7UhSN1zuXS", "paid")))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/payments/tr_gone"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({ "status": 404, "title": "Not Found", "detail": "gone" })),
        )
        .mount(&server)
        .await;
    let app = configure().with_env("MOLLIE_API_URL", server.uri()).create();

    app.scope(async || {
        let events = event::fake();

        app.post("/webhooks/mollie-legacy")
            .header("content-type", "application/x-www-form-urlencoded")
            .body("id=tr_7UhSN1zuXS")
            .await
            .assert_status(200);
        events.assert_dispatched_where::<LegacyPaymentWebhook>(|event| event.payment.is_paid());

        app.post("/webhooks/mollie-legacy")
            .body("id=tr_gone")
            .await
            .assert_status(404);
        app.post("/webhooks/mollie-legacy")
            .body("nothing")
            .await
            .assert_status(400);
    })
    .await;
}

#[laravel::test]
async fn the_setup_command_creates_the_webhook_and_prints_the_secret() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/permissions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(common::list(
            "permissions",
            vec![json!({ "id": "webhooks.write", "granted": true })],
        )))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/webhooks"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "resource": "webhook", "id": "hook_1", "webhookSecret": "whsec_fresh"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let app = configure()
        .with_env("MOLLIE_KEY", "access_token_for_tests")
        .with_env("MOLLIE_API_URL", server.uri())
        .with_env("MOLLIE_WEBHOOK_SIGNING_SECRETS", "existing")
        .create();

    app.command("mollie:setup-webhook --url=https://shop.example/webhooks/mollie --events=payment.paid,refund.refunded --testmode=no")
        .await
        .assert_successful()
        .assert_output_contains("MOLLIE_WEBHOOK_SIGNING_SECRETS=existing,whsec_fresh");

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(body["url"], "https://shop.example/webhooks/mollie");
    assert_eq!(body["eventTypes"], json!(["payment.paid", "refund.refunded"]));
    assert_eq!(body["testmode"], false);
}

#[laravel::test]
async fn the_setup_command_explains_when_the_key_is_not_an_access_token() {
    let app = configure().create();

    app.command("mollie:setup-webhook --url=https://shop.example/hook")
        .await
        .assert_successful()
        .assert_error_output_contains("you need to provide an access token");
}

#[laravel::test]
async fn the_setup_command_rejects_unknown_events() {
    let app = configure().create();

    app.command("mollie:setup-webhook --events=bogus.event")
        .await
        .assert_failed();
}

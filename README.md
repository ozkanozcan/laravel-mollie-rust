# laravel-mollie

> Part of **OzSuite**, open-source packages for Laravel Rust by Özkan Özcan. A community package, not an official Laravel package. See [all OzSuite packages](https://github.com/ozkanozcan/laravel-rust-packages).

Mollie payments for [Laravel Rust](https://laravel.com/rust): payments, refunds, customers, mandates, subscriptions,
orders, settlements, signed webhooks and Mollie Connect, with a standalone async client you can use without the
framework.

Laravel Rust counterpart of [`mollie/laravel-mollie`](https://github.com/mollie/laravel-mollie), created by Mollie B.V.
The PHP package wraps `mollie/mollie-api-php`; this crate ports both layers, so the API client is included. The
configuration reads the same `MOLLIE_*` variables. A community package, not an official Laravel package, and not
affiliated with or endorsed by Mollie B.V.

> **Beta notice.** Laravel Rust (`laravel-rust` 0.1.x and 0.2.x) is in beta and its API may change before 1.0. All framework
> code lives in the `integration` module behind the `laravel` feature. The Mollie client does not depend on the framework.

## Installation

```shell
cargo add laravel-mollie
cargo add laravel-mollie --no-default-features   # client only
```

Register the provider in `src/app.rs`:

```rust
use laravel::Application;
use laravel_mollie::MollieServiceProvider;

Application::configure().with_providers(|providers| {
    providers.add(MollieServiceProvider);
})
```

Resolve the client with `laravel_mollie::mollie().await?` (the `Mollie` facade), `Inject<MollieClient>` or
`laravel::resolve::<MollieClient>().await?`.

## Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `MOLLIE_KEY` | | API key (`test_...`, `live_...`) or OAuth access token |
| `MOLLIE_RETRY_STRATEGY` | `linear` | `linear` or `exponential` |
| `MOLLIE_RETRY_MAX_RETRIES` | `5` | Retries (0 disables) |
| `MOLLIE_RETRY_DELAY_MS` | `1000` | Base delay |
| `MOLLIE_RETRY_EXPONENTIAL_MULTIPLIER` | `2.0` | Exponential growth |
| `MOLLIE_RETRY_EXPONENTIAL_MAX_DELAY_MS` | `30000` | Longest delay and longest `Retry-After` waited for |
| `MOLLIE_RETRY_EXPONENTIAL_JITTER` | `true` | Randomise delays |
| `MOLLIE_WEBHOOKS_ENABLED` | `false` | Advisory: you mount the route yourself |
| `MOLLIE_WEBHOOKS_PATH` | `/webhooks/mollie` | Path used by `mollie:setup-webhook` |
| `MOLLIE_WEBHOOK_SIGNING_SECRETS` | | Comma separated signing secrets |
| `MOLLIE_TESTMODE` | | Send `testmode` (access tokens only) |
| `MOLLIE_IDEMPOTENCY` | `true` | `Idempotency-Key` on every `POST` |
| `MOLLIE_API_URL` | | API host override |
| `MOLLIE_TIMEOUT` / `MOLLIE_CONNECT_TIMEOUT` | `30` / `10` | Seconds |
| `MOLLIE_CLIENT_ID`, `MOLLIE_CLIENT_SECRET`, `MOLLIE_REDIRECT_URI` | | Mollie Connect app (`services.mollie`) |

Differences from the PHP config: `MOLLIE_KEY` has no placeholder default (a missing key fails clearly), and Laravel
Rust packages cannot register routes, so you add the webhook route yourself.

## Usage

```rust
use laravel_mollie::{Amount, CreatePayment, Query};

let mollie = laravel_mollie::mollie().await?;

let payment = mollie
    .create_payment(
        &CreatePayment::new(Amount::new("EUR", "10.00"), "Order 12345", "https://shop.example/order/12345")
            .webhook_url("https://shop.example/webhooks/mollie"),
    )
    .await?;
// redirect to payment.checkout_url()

let paid = mollie.get_payment(&payment.id).await?.is_paid();
let page = mollie.list_payments(&Query::new().limit(10)).await?;
```

Plain Rust: `MollieClient::new(MollieConfig::new("test_..."))?`. Act for another merchant with
`mollie.with_token(access_token).with_testmode(true)`.

### Webhooks

Next-gen webhooks are signed (`X-Mollie-Signature: sha256=<hex>`, HMAC-SHA256 of the raw body). Mount the handler
outside the CSRF group and listen for the event:

```rust
// src/routes/api.rs
route.post("/webhooks/mollie", laravel_mollie::MollieWebhook::handler);

// a listener
#[listener]
async fn on_mollie(event: Event<WebhookEvent>) -> laravel::Result<()> {
    if event.is("payment.paid") { /* event.entity_id */ }
    Ok(())
}
```

Without Laravel: `SignatureValidator::new(secrets).validate_payload(body, header)`. Implement `WebhookDispatcher` and
call `MollieWebhook::with_dispatcher` to handle events your own way. Legacy (unsigned, `id=tr_...`) webhooks:
`MollieWebhook::legacy_handler` or `mollie.payment_from_webhook(body)`, which fetches the payment by id.

Create the webhook and its secret with `cargo run -- mollie:setup-webhook --url=... --events=payment.paid --testmode=no`
(needs an access token with `webhooks.write`).

### Mollie Connect

```rust
let connect = MollieConnect::new(client_id, client_secret).redirect_uri(uri).with_scopes(["profiles.read"]);
let url = connect.authorize_url(&state);
let token = connect.exchange_code(&mollie, &code).await?;
let merchant = mollie.with_token(&token.access_token);
```

## Coverage of the PHP package

| Feature | Status |
| --- | --- |
| `config/mollie.php` keys (key, retry, webhooks) | done |
| Service provider, client binding, facade | done (`mollie()`) |
| Linear and exponential retry strategies | done |
| Laravel HTTP client adapter | not applicable (reqwest, replaceable `Transport`) |
| `Mollie::fake()` and assertions | done (`testing::MockMollieClient`) |
| Webhook signature validation, middleware | done (inside `MollieWebhook`) |
| Webhook controller, dispatcher contract, event dispatcher | done |
| Typed per-event classes | partial (one `WebhookEvent` with `is()` and `entity()`) |
| `mollie:setup-webhook` | done, non-interactive (options instead of prompts) |
| Route registration from config | not applicable (framework has no provider routes) |
| Socialite provider `MollieConnectProvider` | done as `MollieConnect` (no Socialite in Rust) |
| API client (`mollie-api-php`) | done for the groups below |

API groups: payments, refunds, captures, chargebacks, customers, mandates, subscriptions, orders, shipments, methods,
settlements, balances, profiles, organizations, permissions, payment links, webhooks, terminals. Not covered: sales
invoices, onboarding, client links, wallets (Apple Pay session), route-splitting helpers beyond raw fields. Estimated
coverage of the PHP package including its integration: about 85 percent.

## Feature flags

`laravel` (default): config section, provider, webhook handler, command.

## Testing

```shell
cargo test
cargo test --no-default-features
```

No test contacts Mollie: wiremock and the framework's test application are used.

## OzSuite packages

OzSuite is a family of open-source packages for Laravel Rust, maintained by Özkan Özcan. The full, up-to-date list lives at [ozkanozcan/laravel-rust-packages](https://github.com/ozkanozcan/laravel-rust-packages).

## Support and custom work

This package is built and maintained by [Özkan Özcan](https://ozkanozcan.com). See it running in the
[live demo](https://rustdemo.ozkanozcan.com).

Need a fix sooner, a custom feature, a port of another Laravel package, or a project moved to Laravel Rust?
[Hire me](https://ozkanozcan.com/laravel-rust/?utm_source=github&utm_medium=readme&utm_campaign=laravel-mollie-rust): I reply within one working day.

## License

MIT. See [LICENSE](LICENSE). The API mirrors `mollie/laravel-mollie` (MIT, Copyright (c) 2024 Mollie); its notice is in
[NOTICE](NOTICE).

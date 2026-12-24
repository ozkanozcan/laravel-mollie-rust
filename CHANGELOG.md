# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/) (0.x releases may change the API between minor versions).

## [0.1.4] - 2026-12-25

### Changed

- Accept Laravel Rust 0.5 as well as 0.1.4 to 0.4 (`laravel-rust = ">=0.1.4, <0.6"`). No code changes; the package builds
  and its tests pass on 0.5.

## [0.1.3] - 2026-12-18

### Changed

- The `laravel` feature now accepts Laravel Rust 0.4 as well as 0.1 to 0.3 (`laravel-rust = ">=0.1.4, <0.5"`). No
  code changes; the package builds and its tests pass on 0.4.

## [0.1.2] - 2026-12-09

### Changed

- The `laravel` feature now accepts Laravel Rust 0.3 as well as 0.1 and 0.2 (`laravel-rust = ">=0.1, <0.4"`). No
  code changes; the package builds and its tests pass on 0.3.

## [0.1.1] - 2026-12-05

### Changed

- The `laravel` feature now accepts Laravel Rust 0.2 as well as 0.1 (`laravel-rust = ">=0.1.4, <0.3"`). No code
  changes; the package builds and its tests pass on both lines.

## [0.1.0] - 2026-12-04

### Added

- `MollieClient`, an async Mollie API client with `MollieConfig` (API key or OAuth access token, API host,
  testmode, idempotency, retry policy, timeouts, signing secrets).
- API groups: payments, refunds, captures, chargebacks, customers, mandates, subscriptions, orders and shipments,
  methods, settlements, balances, profiles, organizations, permissions, payment links, the Webhooks API and
  terminals, plus `send_raw` for anything else.
- Typed resources that keep unknown fields in `extra`, `Page<T>` with cursor helpers, `Query`, `Amount` with
  minor-unit conversion, typed create requests.
- Automatic `Idempotency-Key` on every `POST`, so retries can never create duplicates.
- `RetryPolicy` with the linear and exponential strategies of the PHP SDK, `Retry-After` handling for 429.
- `testmode` handling for access tokens (query for GET and DELETE, body for POST and PATCH).
- Webhooks: `SignatureValidator` (HMAC-SHA256, several secrets and signatures, constant time), `WebhookEvent`,
  `LegacyWebhook` and `payment_from_webhook`.
- Mollie Connect: `MollieConnect` (authorize URL, code exchange, refresh, revoke, organization as user).
- `testing::MockMollieClient` with `assert_sent` and `assert_sent_count`.
- `laravel` feature: `MollieSection` (the `MOLLIE_*` variables of `config/mollie.php`), `MollieServiceProvider`,
  `mollie()`, the signed `MollieWebhook` handler with a pluggable `WebhookDispatcher`, `legacy_handler`, and the
  `mollie:setup-webhook` command.

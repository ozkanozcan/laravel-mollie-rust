//! Mollie API client for [Laravel Rust](https://laravel.com/rust), the counterpart of the PHP
//! package `mollie/laravel-mollie`.
//!
//! The crate has two layers:
//!
//! - The **core** ([`MollieClient`], the resources, [`SignatureValidator`], [`WebhookEvent`],
//!   [`MollieConnect`], [`Error`]) does not depend on any framework and compiles with
//!   `--no-default-features`. The PHP package leans on `mollie/mollie-api-php` for the API, so
//!   the core also ports the API surface: payments, refunds, captures, chargebacks, customers,
//!   mandates, subscriptions, orders and shipments, methods, settlements, balances, profiles,
//!   organizations, permissions, payment links, the Webhooks API and terminals.
//! - The **`laravel` feature** (on by default) adds [`integration`]: the `mollie` config section,
//!   the [`MollieServiceProvider`], the signed [`MollieWebhook`] endpoint that dispatches
//!   [`WebhookEvent`] as a Laravel Rust event, and the `mollie:setup-webhook` command.
//!
//! ```no_run
//! # async fn run() -> laravel_mollie::Result<()> {
//! use laravel_mollie::{Amount, CreatePayment, MollieClient, MollieConfig};
//!
//! let mollie = MollieClient::new(MollieConfig::new("test_dHar4XY7LxsDOtmnkVtjNVWXLSlXsM"))?;
//! let payment = mollie
//!     .create_payment(
//!         &CreatePayment::new(Amount::new("EUR", "10.00"), "Order 12345", "https://shop.example/order/12345")
//!             .webhook_url("https://shop.example/webhooks/mollie"),
//!     )
//!     .await?;
//!
//! // Send the customer to payment.checkout_url()
//! println!("{}", payment.checkout_url().unwrap_or_default());
//! # Ok(()) }
//! ```

mod api;
mod client;
mod config;
mod error;
pub mod requests;
mod retry;
pub mod testing;
mod transport;
mod types;
mod webhook;

pub use api::connect::{ConnectUser, DEFAULT_SCOPES, MollieConnect, OAuthToken, WEB_URL};
pub use client::{IDEMPOTENCY_HEADER, MollieClient, MollieClientBuilder, PACKAGE_VERSION, generate_idempotency_key};
pub use config::{API_URL, MollieConfig, is_access_token};
pub use error::{ApiError, Error, Result, TransportError, TransportErrorKind};
pub use requests::{
    CreateCapture, CreateCustomer, CreateMandate, CreatePayment, CreatePaymentLink, CreateRefund, CreateSubscription,
    CreateWebhook,
};
pub use retry::{RetryPolicy, RetryStrategy, parse_retry_after};
pub use transport::{Body, BoxFuture, HttpRequest, HttpResponse, ReqwestTransport, Transport};
pub use types::{
    Amount, Balance, Capture, Chargeback, Customer, Link, Links, Mandate, Method, Order, Organization, Page, Payment,
    PaymentLink, Permission, Profile, Query, Refund, Settlement, Shipment, Sort, Subscription, Terminal,
    WebhookSubscription, currency_decimals,
};
pub use webhook::{EVENT_TYPES, LegacyWebhook, SIGNATURE_HEADER, SignatureValidator, WebhookEvent};

#[cfg(feature = "laravel")]
pub mod integration;
#[cfg(feature = "laravel")]
pub use integration::{
    LegacyPaymentWebhook, MollieSection, MollieServiceProvider, MollieWebhook, WebhookDispatcher, mollie,
};

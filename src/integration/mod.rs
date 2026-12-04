//! The Laravel Rust integration, behind the `laravel` feature.
//!
//! Everything that touches the framework's API lives in this module so beta changes stay local.
//! The core ([`crate::MollieClient`] and friends) never depends on it.

mod command;
mod config;
mod provider;
mod webhook;

pub use config::MollieSection;
pub use provider::{MollieServiceProvider, mollie};
pub use webhook::{LegacyPaymentWebhook, MollieWebhook, WebhookDispatcher};

//! A Laravel Rust application that receives signed Mollie webhooks and listens for the
//! [`WebhookEvent`] the handler dispatches.
//!
//! ```shell
//! MOLLIE_KEY=test_... MOLLIE_WEBHOOK_SIGNING_SECRETS=... cargo run --example laravel_webhook
//! ```
//!
//! In a real application the provider is registered in `src/app.rs`, the route in
//! `src/routes/api.rs`, and the listener anywhere in the app crate.

use laravel::Application;
use laravel::event::Event;
use laravel_mollie::{MollieServiceProvider, MollieWebhook, WebhookEvent};

async fn on_mollie_event(event: Event<WebhookEvent>) {
    if event.is("payment.paid") {
        tracing::info!(payment = event.entity_id, "Mollie payment paid");
    }
}

fn main() {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(MollieServiceProvider);
        })
        .with_events(|events, _| {
            events.listen(on_mollie_event);
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.post("/webhooks/mollie", MollieWebhook::handler);
            });
        })
        .create();

    let _ = app;
}

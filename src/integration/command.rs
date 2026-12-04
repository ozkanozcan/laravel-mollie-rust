use ::laravel::console::{Console, command};
use ::laravel::container::Inject;

use crate::client::MollieClient;
use crate::config::is_access_token;
use crate::error::Error;
use crate::integration::config::MollieSection;
use crate::requests::CreateWebhook;
use crate::webhook::EVENT_TYPES;

const WEBHOOK_WRITE_PERMISSION: &str = "webhooks.write";

/// Create a webhook in your Mollie account and print its signing secret
/// (the counterpart of `php artisan mollie:setup-webhook`, without the interactive prompts).
#[command("mollie:setup-webhook")]
pub async fn mollie_setup_webhook(
    /// Webhook name (default: the application name).
    #[arg(long)]
    name: Option<String>,
    /// Public webhook URL (default: APP_URL plus MOLLIE_WEBHOOKS_PATH).
    #[arg(long)]
    url: Option<String>,
    /// Comma separated event types, or `*` for all.
    #[arg(long, default_value = "*")]
    events: String,
    /// Create the webhook in test mode: `yes` or `no`.
    #[arg(long, default_value = "yes")]
    testmode: String,
    console: &mut Console,
    mollie: Inject<MollieClient>,
) -> u8 {
    let (app_name, app_url) = {
        let config = ::laravel::config();

        (config.app.name.clone(), config.app.url.clone())
    };
    let section = ::laravel::config().get::<MollieSection>().cloned();
    let path = section
        .as_ref()
        .map_or("/webhooks/mollie", |section| section.webhooks_path.as_str());
    let name = name.filter(|name| !name.is_empty()).unwrap_or(app_name);
    let url = url
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| format!("{}/{}", app_url.trim_end_matches('/'), path.trim_start_matches('/')));
    let events: Vec<String> = events
        .split(',')
        .map(str::trim)
        .filter(|event| !event.is_empty())
        .map(str::to_owned)
        .collect();

    if let Some(unknown) = events.iter().find(|event| !EVENT_TYPES.contains(&event.as_str())) {
        console.error(format!("Unknown event type [{unknown}]."));

        return 1;
    }

    if events.is_empty() {
        console.error("Pass at least one event type with --events.");

        return 1;
    }

    let test = !testmode.eq_ignore_ascii_case("no");

    console.table(
        ["Name", "Url", "Events", "Testmode"],
        [[
            name.clone(),
            url.clone(),
            events.join(", "),
            if test { "yes" } else { "no" }.to_owned(),
        ]],
    );

    if !is_access_token(&mollie.config().key) {
        console.info("To automatically create the webhook, you need to provide an access token.");
        suggest_manual_creation(console, path);

        return 0;
    }

    match mollie.has_permission(WEBHOOK_WRITE_PERMISSION).await {
        Ok(true) => {}
        Ok(false) => {
            console.warn("You do not have permission to create webhooks. You will need to create the webhook manually in the Mollie dashboard.");
            console.warn(format!(
                "Or create an access token with the permission of {WEBHOOK_WRITE_PERMISSION}"
            ));
            suggest_manual_creation(console, path);

            return 0;
        }
        Err(error) => {
            console.error(format!("Could not read the permissions of the access token: {error}"));

            return 1;
        }
    }

    let request = CreateWebhook::new(name, url, events).testmode(test);

    match mollie.create_webhook(&request).await {
        Ok(webhook) => {
            console.success("Webhook created successfully");

            let secret = webhook.webhook_secret.unwrap_or_default();
            let existing = section
                .map(|section| section.webhook_signing_secrets)
                .unwrap_or_default();
            let mut secrets = existing;

            secrets.push(secret);
            console.info("Add this secret to your .env file:");
            console.line(format!("MOLLIE_WEBHOOK_SIGNING_SECRETS={}", secrets.join(",")));

            0
        }
        Err(Error::Api(error)) if error.is_validation() => {
            console.error("Failed to create webhook because Mollie rejected the request.");
            console.line(format!("{}: {}", error.field().unwrap_or("request"), error.detail()));

            1
        }
        Err(Error::Api(error)) if error.is_rate_limit() => {
            console.error("Failed to create webhook because Mollie rate limited the request.");

            if let Some(wait) = error.retry_after() {
                console.line(format!("Try again in {} seconds.", wait.as_secs()));
            }

            1
        }
        Err(error) => {
            console.error(format!("Failed to create webhook: {error}"));

            1
        }
    }
}

fn suggest_manual_creation(console: &mut Console, path: &str) {
    console.line("Otherwise, you can create the webhook manually in the Mollie dashboard.");
    console.line(format!("The webhook path is: {path}"));
    console.note(
        "Signing secret",
        "Make sure to append the webhook secret to the .env file: MOLLIE_WEBHOOK_SIGNING_SECRETS=...",
    );
}

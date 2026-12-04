use ::laravel::config::{Config, Env};
use ::laravel::container::Registrar;
use ::laravel::foundation::ServiceProvider;

use crate::client::MollieClient;
use crate::integration::config::MollieSection;

/// Registers the `mollie` config section, the [`MollieClient`] singleton and the
/// `mollie:setup-webhook` command (`MollieServiceProvider`).
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(laravel_mollie::MollieServiceProvider);
/// })
/// ```
///
/// Resolve the client anywhere with [`mollie()`](crate::mollie), `Inject<MollieClient>`, or
/// `laravel::resolve::<MollieClient>().await?`. The singleton shares one connection pool.
#[derive(Debug, Clone, Copy, Default)]
pub struct MollieServiceProvider;

impl ServiceProvider for MollieServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |app| {
            let settings = app.config().section::<MollieSection>();

            Ok(MollieClient::new(settings.mollie_config())?)
        });

        app.discover(env!("CARGO_CRATE_NAME"));
    }
}

/// The application's [`MollieClient`], the equivalent of the PHP `Mollie` facade
/// (`Mollie::api()`).
///
/// # Errors
///
/// Fails when the provider is not registered or `MOLLIE_KEY` is not set.
pub async fn mollie() -> ::laravel::Result<MollieClient> {
    let client = ::laravel::resolve::<MollieClient>().await?;

    Ok((*client).clone())
}

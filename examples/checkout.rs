//! Create a payment and print the checkout URL.
//!
//! ```shell
//! MOLLIE_KEY=test_... cargo run --example checkout
//! ```

use laravel_mollie::{Amount, CreatePayment, MollieClient, MollieConfig};

#[tokio::main(flavor = "current_thread")]
async fn main() -> laravel_mollie::Result<()> {
    let key = std::env::var("MOLLIE_KEY").unwrap_or_default();
    let mollie = MollieClient::new(MollieConfig::new(key))?;

    let payment = mollie
        .create_payment(
            &CreatePayment::new(
                Amount::new("EUR", "10.00"),
                "My first API payment",
                "https://shop.example/return",
            )
            .webhook_url("https://shop.example/webhooks/mollie"),
        )
        .await?;

    println!(
        "Send the customer to {}",
        payment.checkout_url().unwrap_or("(no checkout link)")
    );

    Ok(())
}

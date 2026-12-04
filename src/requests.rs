//! Typed request bodies for the main create calls.
//!
//! Every field is public and optional fields are left out of the JSON when `None`. Anything
//! Mollie accepts that has no field here goes through `with(key, value)` into `extra`. Every
//! API method also accepts any other `impl Serialize` (such as a `serde_json::Value`).

use serde::Serialize;
use serde_json::{Map, Value};

use crate::types::Amount;

macro_rules! request {
    ($(#[$meta:meta])* $name:ident { $($(#[$fmeta:meta])* $field:ident : $ty:ty,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Serialize, Default)]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $($(#[$fmeta])* #[serde(skip_serializing_if = "Option::is_none")] pub $field: $ty,)*
            /// Any other field Mollie accepts.
            #[serde(flatten)]
            pub extra: Map<String, Value>,
        }

        impl $name {
            /// Set any other field Mollie accepts (`captureDelay`, `lines`, `billingAddress` ...).
            #[must_use]
            pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
                self.extra.insert(key.to_owned(), value.into());
                self
            }
        }
    };
}

macro_rules! setters {
    ($name:ident { $($field:ident : $ty:ty),* $(,)? }) => {
        impl $name {
            $(
                /// Set this field.
                #[must_use]
                pub fn $field(mut self, value: impl Into<$ty>) -> Self {
                    self.$field = Some(value.into());
                    self
                }
            )*
        }
    };
}

request! {
    /// Body of `POST /v2/payments`. <https://docs.mollie.com/reference/create-payment>
    CreatePayment {
        /// The amount to pay.
        amount: Option<Amount>,
        /// The description (max 255 characters).
        description: Option<String>,
        /// Where the customer returns to. Not needed for recurring payments.
        redirect_url: Option<String>,
        /// Where the customer goes after cancelling.
        cancel_url: Option<String>,
        /// The webhook URL for status updates.
        webhook_url: Option<String>,
        /// One method, or a list of methods, to offer.
        method: Option<Value>,
        /// The hosted pages language, such as `nl_NL`.
        locale: Option<String>,
        /// Your own data (about 1 kB).
        metadata: Option<Value>,
        /// The customer (required for `recurring`).
        customer_id: Option<String>,
        /// `oneoff`, `first` or `recurring`.
        sequence_type: Option<String>,
        /// The mandate for a recurring payment.
        mandate_id: Option<String>,
        /// `automatic` or `manual`.
        capture_mode: Option<String>,
        /// The application fee (Mollie Connect).
        application_fee: Option<Value>,
        /// The profile (required with OAuth tokens, never with API keys).
        profile_id: Option<String>,
        /// Create the payment in test mode (access tokens only).
        testmode: Option<bool>,
    }
}

impl CreatePayment {
    /// A payment of `amount` described by `description` that returns to `redirect_url`.
    #[must_use]
    pub fn new(amount: Amount, description: impl Into<String>, redirect_url: impl Into<String>) -> Self {
        Self {
            amount: Some(amount),
            description: Some(description.into()),
            redirect_url: Some(redirect_url.into()),
            ..Self::default()
        }
    }

    /// A recurring payment charged to a customer's mandate (no redirect needed).
    #[must_use]
    pub fn recurring(amount: Amount, description: impl Into<String>, customer_id: impl Into<String>) -> Self {
        Self {
            amount: Some(amount),
            description: Some(description.into()),
            customer_id: Some(customer_id.into()),
            sequence_type: Some("recurring".to_owned()),
            ..Self::default()
        }
    }
}

setters!(CreatePayment {
    cancel_url: String,
    webhook_url: String,
    method: Value,
    locale: String,
    metadata: Value,
    customer_id: String,
    sequence_type: String,
    mandate_id: String,
    capture_mode: String,
    application_fee: Value,
    profile_id: String,
    testmode: bool,
});

request! {
    /// Body of `POST /v2/payments/{id}/refunds`. <https://docs.mollie.com/reference/create-refund>
    CreateRefund {
        /// The amount to refund.
        amount: Option<Amount>,
        /// The description.
        description: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// Whether to reverse routing of a split payment.
        reverse_routing: Option<bool>,
        /// Create the refund in test mode (access tokens only).
        testmode: Option<bool>,
    }
}

impl CreateRefund {
    /// A refund of `amount`.
    #[must_use]
    pub fn new(amount: Amount) -> Self {
        Self {
            amount: Some(amount),
            ..Self::default()
        }
    }
}

setters!(CreateRefund {
    description: String,
    metadata: Value,
    reverse_routing: bool,
    testmode: bool,
});

request! {
    /// Body of `POST /v2/customers`. <https://docs.mollie.com/reference/create-customer>
    CreateCustomer {
        /// The name.
        name: Option<String>,
        /// The email address.
        email: Option<String>,
        /// The hosted pages language.
        locale: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// Create the customer in test mode (access tokens only).
        testmode: Option<bool>,
    }
}

impl CreateCustomer {
    /// A customer with a name and an email address.
    #[must_use]
    pub fn new(name: impl Into<String>, email: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            email: Some(email.into()),
            ..Self::default()
        }
    }
}

setters!(CreateCustomer {
    locale: String,
    metadata: Value,
    testmode: bool,
});

request! {
    /// Body of `POST /v2/customers/{id}/mandates`. <https://docs.mollie.com/reference/create-mandate>
    CreateMandate {
        /// `directdebit`, `creditcard` or `paypal`.
        method: Option<String>,
        /// The account holder.
        consumer_name: Option<String>,
        /// The IBAN for direct debit.
        consumer_account: Option<String>,
        /// The BIC for direct debit.
        consumer_bic: Option<String>,
        /// The date the customer signed (`YYYY-MM-DD`).
        signature_date: Option<String>,
        /// Your mandate reference.
        mandate_reference: Option<String>,
        /// Create the mandate in test mode (access tokens only).
        testmode: Option<bool>,
    }
}

impl CreateMandate {
    /// A SEPA direct debit mandate.
    #[must_use]
    pub fn direct_debit(consumer_name: impl Into<String>, consumer_account: impl Into<String>) -> Self {
        Self {
            method: Some("directdebit".to_owned()),
            consumer_name: Some(consumer_name.into()),
            consumer_account: Some(consumer_account.into()),
            ..Self::default()
        }
    }
}

setters!(CreateMandate {
    consumer_bic: String,
    signature_date: String,
    mandate_reference: String,
    testmode: bool,
});

request! {
    /// Body of `POST /v2/customers/{id}/subscriptions`.
    /// <https://docs.mollie.com/reference/create-subscription>
    CreateSubscription {
        /// The amount of each payment.
        amount: Option<Amount>,
        /// The interval, such as `1 month`, `2 weeks` or `14 days`.
        interval: Option<String>,
        /// The description of each payment.
        description: Option<String>,
        /// How many payments in total (omit for no end).
        times: Option<u32>,
        /// The first payment date (`YYYY-MM-DD`).
        start_date: Option<String>,
        /// The payment method.
        method: Option<String>,
        /// The mandate to charge.
        mandate_id: Option<String>,
        /// The webhook URL.
        webhook_url: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// The application fee (Mollie Connect).
        application_fee: Option<Value>,
        /// The profile (OAuth tokens only).
        profile_id: Option<String>,
        /// Create the subscription in test mode (access tokens only).
        testmode: Option<bool>,
    }
}

impl CreateSubscription {
    /// A subscription charging `amount` every `interval` (`"1 month"`).
    #[must_use]
    pub fn new(amount: Amount, interval: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            amount: Some(amount),
            interval: Some(interval.into()),
            description: Some(description.into()),
            ..Self::default()
        }
    }
}

setters!(CreateSubscription {
    times: u32,
    start_date: String,
    method: String,
    mandate_id: String,
    webhook_url: String,
    metadata: Value,
    application_fee: Value,
    profile_id: String,
    testmode: bool,
});

request! {
    /// Body of `POST /v2/payments/{id}/captures`. <https://docs.mollie.com/reference/create-capture>
    CreateCapture {
        /// The amount to capture; omit to capture the full authorized amount.
        amount: Option<Amount>,
        /// The description.
        description: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// Create the capture in test mode (access tokens only).
        testmode: Option<bool>,
    }
}

setters!(CreateCapture {
    amount: Amount,
    description: String,
    metadata: Value,
    testmode: bool,
});

request! {
    /// Body of `POST /v2/payment-links`. <https://docs.mollie.com/reference/create-payment-link>
    CreatePaymentLink {
        /// The description.
        description: Option<String>,
        /// The amount; omit to let the customer choose.
        amount: Option<Amount>,
        /// Where the customer returns to after paying.
        redirect_url: Option<String>,
        /// The webhook URL.
        webhook_url: Option<String>,
        /// When the link expires (RFC 3339).
        expires_at: Option<String>,
        /// The profile (OAuth tokens only).
        profile_id: Option<String>,
        /// Create the link in test mode (access tokens only).
        testmode: Option<bool>,
    }
}

impl CreatePaymentLink {
    /// A payment link for a fixed amount.
    #[must_use]
    pub fn new(description: impl Into<String>, amount: Amount) -> Self {
        Self {
            description: Some(description.into()),
            amount: Some(amount),
            ..Self::default()
        }
    }
}

setters!(CreatePaymentLink {
    redirect_url: String,
    webhook_url: String,
    expires_at: String,
    profile_id: String,
    testmode: bool,
});

request! {
    /// Body of `POST /v2/webhooks`. <https://docs.mollie.com/reference/create-webhook>
    CreateWebhook {
        /// A name that identifies the webhook.
        name: Option<String>,
        /// The public URL Mollie calls.
        url: Option<String>,
        /// The events to subscribe to; `*` means all events that do not need explicit selection.
        event_types: Option<Vec<String>>,
        /// Create the webhook in test mode.
        testmode: Option<bool>,
    }
}

impl CreateWebhook {
    /// A webhook for the given events.
    #[must_use]
    pub fn new<S: Into<String>>(
        name: impl Into<String>,
        url: impl Into<String>,
        event_types: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            name: Some(name.into()),
            url: Some(url.into()),
            event_types: Some(event_types.into_iter().map(Into::into).collect()),
            ..Self::default()
        }
    }
}

setters!(CreateWebhook { testmode: bool });

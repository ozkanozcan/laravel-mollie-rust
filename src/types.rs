//! Mollie resources: [`Amount`], [`Page`], [`Query`] and one struct per resource.
//!
//! Every resource keeps the fields Mollie documents for it in typed form, and everything else
//! it returns in `extra`, so new API fields are never lost. Dates stay RFC 3339 strings.

use std::collections::HashMap;
use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::error::{Error, Result};

/// A `_links` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Link {
    /// The URL.
    #[serde(default)]
    pub href: String,
    /// The media type, such as `application/hal+json`.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
}

/// The `_links` object. Entries Mollie sets to `null` (such as an absent `next`) are `None`.
pub type Links = HashMap<String, Option<Link>>;

/// A money amount: an ISO 4217 currency and a string with the right number of decimals
/// (`"10.00"`; Mollie requires a string).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Amount {
    /// ISO 4217 currency code.
    pub currency: String,
    /// The value as a decimal string.
    pub value: String,
}

impl Amount {
    /// An amount from a ready decimal string (`Amount::new("EUR", "10.00")`).
    #[must_use]
    pub fn new(currency: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            currency: currency.into().to_ascii_uppercase(),
            value: value.into(),
        }
    }

    /// An amount from minor units, with the right number of decimals for the currency:
    /// `Amount::from_minor("EUR", 1000)` is `10.00`, and `JPY` and `ISK` have none.
    #[must_use]
    pub fn from_minor(currency: &str, minor: i64) -> Self {
        let currency = currency.to_ascii_uppercase();
        let decimals = currency_decimals(&currency);
        let sign = if minor < 0 { "-" } else { "" };
        let minor = minor.unsigned_abs();
        let value = if decimals == 0 {
            format!("{sign}{minor}")
        } else {
            let factor = 10u64.pow(decimals);

            format!(
                "{sign}{}.{:0width$}",
                minor / factor,
                minor % factor,
                width = decimals as usize
            )
        };

        Self { currency, value }
    }

    /// The value in minor units, `None` when the string is not a valid decimal.
    #[must_use]
    pub fn minor_units(&self) -> Option<i64> {
        let decimals = currency_decimals(&self.currency) as usize;
        let (negative, digits) = match self.value.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, self.value.as_str()),
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));

        if fraction.len() > decimals
            || whole.is_empty()
            || !whole.bytes().chain(fraction.bytes()).all(|byte| byte.is_ascii_digit())
        {
            return None;
        }

        let combined: i64 = format!("{whole}{fraction:0<decimals$}").parse().ok()?;

        Some(if negative { -combined } else { combined })
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.value, self.currency)
    }
}

/// Decimals Mollie expects for a currency (`JPY` and `ISK` have none).
#[must_use]
pub fn currency_decimals(currency: &str) -> u32 {
    if currency.eq_ignore_ascii_case("JPY") || currency.eq_ignore_ascii_case("ISK") {
        0
    } else {
        2
    }
}

/// One page of a list endpoint: the items of `_embedded.<name>`, the `count` and the `_links`.
///
/// Follow [`next_cursor`](Self::next_cursor) with [`Query::from`] to read the next page.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    /// The objects on this page.
    pub items: Vec<T>,
    /// The number of objects Mollie says are on this page.
    pub count: u32,
    /// The `_links` (`self`, `next`, `previous`, `documentation`).
    pub links: Links,
}

impl<T> Page<T> {
    /// The `from` cursor of the next page, when there is one.
    #[must_use]
    pub fn next_cursor(&self) -> Option<String> {
        self.cursor("next")
    }

    /// The `from` cursor of the previous page, when there is one.
    #[must_use]
    pub fn previous_cursor(&self) -> Option<String> {
        self.cursor("previous")
    }

    /// Whether a next page exists.
    #[must_use]
    pub fn has_next(&self) -> bool {
        self.next_cursor().is_some()
    }

    fn cursor(&self, name: &str) -> Option<String> {
        let href = &self.links.get(name)?.as_ref()?.href;
        let query = href.split_once('?')?.1;

        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("from="))
            .map(str::to_owned)
    }

    /// Whether the page has no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Page<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            count: Option<u32>,
            #[serde(default, rename = "_embedded")]
            embedded: Map<String, Value>,
            #[serde(default, rename = "_links")]
            links: Links,
        }

        let raw = Raw::deserialize(deserializer)?;
        let list = raw
            .embedded
            .into_iter()
            .find_map(|(_, value)| match value {
                Value::Array(items) => Some(items),
                _ => None,
            })
            .unwrap_or_default();
        let items = list
            .into_iter()
            .map(|item| serde_json::from_value(item).map_err(serde::de::Error::custom))
            .collect::<std::result::Result<Vec<T>, _>>()?;
        let count = raw
            .count
            .unwrap_or_else(|| u32::try_from(items.len()).unwrap_or(u32::MAX));

        Ok(Self {
            items,
            count,
            links: raw.links,
        })
    }
}

/// Sort direction of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Oldest first.
    Asc,
    /// Newest first (Mollie's default).
    Desc,
}

/// Query parameters of a request: pagination (`from`, `limit`, `sort`) and endpoint specific
/// filters such as `profileId`, `embed` or `testmode`.
///
/// ```
/// use laravel_mollie::Query;
///
/// let query = Query::new().limit(10).from("tr_7UhSN1zuXS").with("profileId", "pfl_1");
/// assert_eq!(query.encode(), "from=tr_7UhSN1zuXS&limit=10&profileId=pfl_1");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    pairs: Vec<(String, String)>,
}

impl Query {
    /// An empty query.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Start after this object id (cursor pagination).
    #[must_use]
    pub fn from(self, id: impl ToString) -> Self {
        self.with("from", id)
    }

    /// At most this many objects (Mollie caps it at 250).
    #[must_use]
    pub fn limit(self, limit: u32) -> Self {
        self.with("limit", limit.to_string())
    }

    /// Sort direction.
    #[must_use]
    pub fn sort(self, sort: Sort) -> Self {
        self.with(
            "sort",
            match sort {
                Sort::Asc => "asc",
                Sort::Desc => "desc",
            },
        )
    }

    /// Request test data when authenticating with an access token (`testmode=true`).
    #[must_use]
    pub fn testmode(self, testmode: bool) -> Self {
        self.with("testmode", testmode.to_string())
    }

    /// Embed related resources, such as `refunds` or `chargebacks` (`embed=refunds,chargebacks`).
    #[must_use]
    pub fn embed(self, resources: &[&str]) -> Self {
        self.with("embed", resources.join(","))
    }

    /// Add or replace one parameter.
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: impl ToString) -> Self {
        let key = key.into();

        self.pairs.retain(|(existing, _)| *existing != key);
        self.pairs.push((key, value.to_string()));
        self
    }

    /// The parameters.
    #[must_use]
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// The parameters, percent-encoded and sorted by name.
    #[must_use]
    pub fn encode(&self) -> String {
        let mut pairs = self.pairs.clone();

        pairs.sort();

        crate::client::encode_form(&pairs)
    }
}

macro_rules! resource {
    ($(#[$meta:meta])* $name:ident { $($(#[$fmeta:meta])* $field:ident : $ty:ty,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
        #[serde(rename_all = "camelCase", default)]
        pub struct $name {
            $($(#[$fmeta])* pub $field: $ty,)*
            /// The `_links` object.
            #[serde(rename = "_links", skip_serializing_if = "HashMap::is_empty")]
            pub links: Links,
            /// Everything else Mollie returned for this resource.
            #[serde(flatten)]
            pub extra: Map<String, Value>,
        }

        impl $name {
            /// The `href` of a `_links` entry.
            #[must_use]
            pub fn link(&self, name: &str) -> Option<&str> {
                self.links.get(name)?.as_ref().map(|link| link.href.as_str())
            }
        }
    };
}

resource! {
    /// A payment (`tr_...`). <https://docs.mollie.com/reference/get-payment>
    Payment {
        /// Always `payment`.
        resource: String,
        /// The payment id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// `open`, `pending`, `authorized`, `paid`, `canceled`, `expired` or `failed`.
        status: String,
        /// The amount of the payment.
        amount: Option<Amount>,
        /// The amount refunded so far.
        amount_refunded: Option<Amount>,
        /// The amount still refundable.
        amount_remaining: Option<Amount>,
        /// The amount captured so far.
        amount_captured: Option<Amount>,
        /// The amount charged back.
        amount_charged_back: Option<Amount>,
        /// The amount settled to the merchant.
        settlement_amount: Option<Amount>,
        /// The description.
        description: Option<String>,
        /// The payment method, such as `ideal`.
        method: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// The website profile.
        profile_id: Option<String>,
        /// The customer (`cst_...`).
        customer_id: Option<String>,
        /// `oneoff`, `first` or `recurring`.
        sequence_type: Option<String>,
        /// The mandate (`mdt_...`).
        mandate_id: Option<String>,
        /// The subscription (`sub_...`).
        subscription_id: Option<String>,
        /// The order (`ord_...`).
        order_id: Option<String>,
        /// The settlement (`stl_...`).
        settlement_id: Option<String>,
        /// Where the customer returns to.
        redirect_url: Option<String>,
        /// Where the customer goes after cancelling.
        cancel_url: Option<String>,
        /// The webhook URL of this payment.
        webhook_url: Option<String>,
        /// The hosted pages language.
        locale: Option<String>,
        /// The customer's ISO 3166-1 country.
        country_code: Option<String>,
        /// `automatic` or `manual`.
        capture_mode: Option<String>,
        /// Method specific details.
        details: Option<Value>,
        /// The application fee (Mollie Connect).
        application_fee: Option<Value>,
        /// Why the payment is in its status.
        status_reason: Option<Value>,
        /// Whether the payment can still be cancelled.
        is_cancelable: Option<bool>,
        /// When the payment was created.
        created_at: Option<String>,
        /// When the payment was paid.
        paid_at: Option<String>,
        /// When it was authorized.
        authorized_at: Option<String>,
        /// When it was cancelled.
        canceled_at: Option<String>,
        /// When it expires.
        expires_at: Option<String>,
        /// When it expired.
        expired_at: Option<String>,
        /// When it failed.
        failed_at: Option<String>,
    }
}

impl Payment {
    /// `status == "paid"`.
    #[must_use]
    pub fn is_paid(&self) -> bool {
        self.status == "paid"
    }

    /// `status == "open"`.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.status == "open"
    }

    /// `status == "pending"`.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.status == "pending"
    }

    /// `status == "authorized"`.
    #[must_use]
    pub fn is_authorized(&self) -> bool {
        self.status == "authorized"
    }

    /// `status == "canceled"`.
    #[must_use]
    pub fn is_canceled(&self) -> bool {
        self.status == "canceled"
    }

    /// `status == "expired"`.
    #[must_use]
    pub fn is_expired(&self) -> bool {
        self.status == "expired"
    }

    /// `status == "failed"`.
    #[must_use]
    pub fn is_failed(&self) -> bool {
        self.status == "failed"
    }

    /// Whether part or all of the payment was refunded.
    #[must_use]
    pub fn has_refunds(&self) -> bool {
        self.amount_refunded
            .as_ref()
            .and_then(Amount::minor_units)
            .is_some_and(|minor| minor > 0)
    }

    /// Whether the payment was charged back.
    #[must_use]
    pub fn has_chargebacks(&self) -> bool {
        self.amount_charged_back
            .as_ref()
            .and_then(Amount::minor_units)
            .is_some_and(|minor| minor > 0)
    }

    /// Where to send the customer to pay (`_links.checkout`).
    #[must_use]
    pub fn checkout_url(&self) -> Option<&str> {
        self.link("checkout")
    }

    /// Whether the payment is a recurring one (`sequenceType == "recurring"`).
    #[must_use]
    pub fn is_recurring(&self) -> bool {
        self.sequence_type.as_deref() == Some("recurring")
    }
}

resource! {
    /// A refund (`re_...`). <https://docs.mollie.com/reference/get-refund>
    Refund {
        /// Always `refund`.
        resource: String,
        /// The refund id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// The refunded amount.
        amount: Option<Amount>,
        /// The amount deducted from the settlement.
        settlement_amount: Option<Amount>,
        /// The description.
        description: Option<String>,
        /// `queued`, `pending`, `processing`, `refunded`, `failed` or `canceled`.
        status: String,
        /// The payment that was refunded.
        payment_id: Option<String>,
        /// The settlement.
        settlement_id: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// When the refund was created.
        created_at: Option<String>,
    }
}

resource! {
    /// A capture (`cpt_...`). <https://docs.mollie.com/reference/get-capture>
    Capture {
        /// Always `capture`.
        resource: String,
        /// The capture id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// The captured amount.
        amount: Option<Amount>,
        /// The amount settled.
        settlement_amount: Option<Amount>,
        /// `pending`, `succeeded` or `failed`.
        status: String,
        /// The payment.
        payment_id: Option<String>,
        /// The shipment (Orders API).
        shipment_id: Option<String>,
        /// The settlement.
        settlement_id: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// When the capture was created.
        created_at: Option<String>,
    }
}

resource! {
    /// A chargeback (`chb_...`). <https://docs.mollie.com/reference/get-chargeback>
    Chargeback {
        /// Always `chargeback`.
        resource: String,
        /// The chargeback id.
        id: String,
        /// The charged back amount.
        amount: Option<Amount>,
        /// The amount deducted from the settlement.
        settlement_amount: Option<Amount>,
        /// When it was received.
        created_at: Option<String>,
        /// When it was reversed.
        reversed_at: Option<String>,
        /// The payment.
        payment_id: Option<String>,
        /// The reason given by the bank or card scheme.
        reason: Option<Value>,
    }
}

resource! {
    /// A customer (`cst_...`). <https://docs.mollie.com/reference/get-customer>
    Customer {
        /// Always `customer`.
        resource: String,
        /// The customer id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// The name.
        name: Option<String>,
        /// The email address.
        email: Option<String>,
        /// The locale of hosted pages.
        locale: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// When the customer was created.
        created_at: Option<String>,
    }
}

resource! {
    /// A mandate (`mdt_...`). <https://docs.mollie.com/reference/get-mandate>
    Mandate {
        /// Always `mandate`.
        resource: String,
        /// The mandate id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// `valid`, `pending` or `invalid`.
        status: String,
        /// `directdebit`, `creditcard` or `paypal`.
        method: Option<String>,
        /// Method specific details (consumer name, account, card).
        details: Option<Value>,
        /// The customer.
        customer_id: Option<String>,
        /// Your mandate reference.
        mandate_reference: Option<String>,
        /// The date the customer signed it.
        signature_date: Option<String>,
        /// When the mandate was created.
        created_at: Option<String>,
    }
}

resource! {
    /// A subscription (`sub_...`). <https://docs.mollie.com/reference/get-subscription>
    Subscription {
        /// Always `subscription`.
        resource: String,
        /// The subscription id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// `pending`, `active`, `canceled`, `suspended` or `completed`.
        status: String,
        /// The amount of each payment.
        amount: Option<Amount>,
        /// How many payments in total.
        times: Option<u32>,
        /// How many payments are left.
        times_remaining: Option<u32>,
        /// The interval, such as `1 month`.
        interval: Option<String>,
        /// The first payment date (`YYYY-MM-DD`).
        start_date: Option<String>,
        /// The next payment date.
        next_payment_date: Option<String>,
        /// The description of each payment.
        description: Option<String>,
        /// The payment method.
        method: Option<String>,
        /// The mandate.
        mandate_id: Option<String>,
        /// The customer.
        customer_id: Option<String>,
        /// The webhook URL.
        webhook_url: Option<String>,
        /// Your own data.
        metadata: Option<Value>,
        /// The application fee (Mollie Connect).
        application_fee: Option<Value>,
        /// When it was cancelled.
        canceled_at: Option<String>,
        /// When it was created.
        created_at: Option<String>,
    }
}

resource! {
    /// An order (`ord_...`), part of the deprecated Orders API.
    /// <https://docs.mollie.com/reference/orders-api>
    Order {
        /// Always `order`.
        resource: String,
        /// The order id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// The order status.
        status: String,
        /// The order amount.
        amount: Option<Amount>,
        /// Your order number.
        order_number: Option<String>,
        /// The hosted pages language.
        locale: Option<String>,
        /// The payment method.
        method: Option<String>,
        /// Where the customer returns to.
        redirect_url: Option<String>,
        /// The webhook URL.
        webhook_url: Option<String>,
        /// The billing address.
        billing_address: Option<Value>,
        /// The shipping address.
        shipping_address: Option<Value>,
        /// The order lines.
        lines: Vec<Value>,
        /// Your own data.
        metadata: Option<Value>,
        /// When the order was created.
        created_at: Option<String>,
        /// When it expires.
        expires_at: Option<String>,
    }
}

resource! {
    /// A shipment (`shp_...`) of an order. <https://docs.mollie.com/reference/shipments-api>
    Shipment {
        /// Always `shipment`.
        resource: String,
        /// The shipment id.
        id: String,
        /// The order.
        order_id: Option<String>,
        /// Tracking details.
        tracking: Option<Value>,
        /// The shipped lines.
        lines: Vec<Value>,
        /// When it was created.
        created_at: Option<String>,
    }
}

resource! {
    /// A payment method (`ideal`, `creditcard` ...). <https://docs.mollie.com/reference/get-method>
    Method {
        /// Always `method`.
        resource: String,
        /// The method id.
        id: String,
        /// The display name.
        description: Option<String>,
        /// The smallest amount.
        minimum_amount: Option<Amount>,
        /// The largest amount.
        maximum_amount: Option<Amount>,
        /// Image URLs (`size1x`, `size2x`, `svg`).
        image: Option<Value>,
        /// `activated`, `pending-boarding` ...
        status: Option<String>,
        /// Issuers, when requested with `include=issuers`.
        issuers: Option<Value>,
        /// Pricing, when requested with `include=pricing`.
        pricing: Option<Value>,
    }
}

resource! {
    /// A settlement (`stl_...`). <https://docs.mollie.com/reference/get-settlement>
    Settlement {
        /// Always `settlement`.
        resource: String,
        /// The settlement id.
        id: String,
        /// The bank reference.
        reference: Option<String>,
        /// When it was created.
        created_at: Option<String>,
        /// When it was paid out.
        settled_at: Option<String>,
        /// `open`, `pending`, `paidout` or `failed`.
        status: String,
        /// The settled amount.
        amount: Option<Amount>,
        /// The balance it belongs to.
        balance_id: Option<String>,
        /// The invoice.
        invoice_id: Option<String>,
        /// Revenue and costs per period.
        periods: Option<Value>,
    }
}

resource! {
    /// A website profile (`pfl_...`). <https://docs.mollie.com/reference/get-profile>
    Profile {
        /// Always `profile`.
        resource: String,
        /// The profile id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// The profile name.
        name: Option<String>,
        /// The website.
        website: Option<String>,
        /// The contact email.
        email: Option<String>,
        /// The contact phone.
        phone: Option<String>,
        /// The business description.
        description: Option<String>,
        /// The business category.
        business_category: Option<String>,
        /// `unverified`, `verified` or `blocked`.
        status: Option<String>,
        /// The review state.
        review: Option<Value>,
        /// When it was created.
        created_at: Option<String>,
    }
}

resource! {
    /// An organization (`org_...`). <https://docs.mollie.com/reference/get-organization>
    Organization {
        /// Always `organization`.
        resource: String,
        /// The organization id.
        id: String,
        /// The name.
        name: Option<String>,
        /// The locale.
        locale: Option<String>,
        /// The address.
        address: Option<Value>,
        /// The registration number.
        registration_number: Option<String>,
        /// The VAT number.
        vat_number: Option<String>,
        /// The account owner's email.
        email: Option<String>,
    }
}

resource! {
    /// A permission of an access token. <https://docs.mollie.com/reference/permissions-api>
    Permission {
        /// Always `permission`.
        resource: String,
        /// The permission id, such as `payments.read`.
        id: String,
        /// What it allows.
        description: Option<String>,
        /// Whether the token has it.
        granted: bool,
    }
}

resource! {
    /// A balance (`bal_...`). <https://docs.mollie.com/reference/get-balance>
    Balance {
        /// Always `balance`.
        resource: String,
        /// The balance id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// The currency.
        currency: Option<String>,
        /// The description.
        description: Option<String>,
        /// `active` or `inactive`.
        status: Option<String>,
        /// How often the balance is transferred.
        transfer_frequency: Option<String>,
        /// The transfer threshold.
        transfer_threshold: Option<Amount>,
        /// The bank statement reference.
        transfer_reference: Option<String>,
        /// Where the balance is transferred to.
        transfer_destination: Option<Value>,
        /// The amount available now.
        available_amount: Option<Amount>,
        /// The amount about to arrive.
        incoming_amount: Option<Amount>,
        /// The amount about to leave.
        outgoing_amount: Option<Amount>,
        /// When it was created.
        created_at: Option<String>,
    }
}

resource! {
    /// A payment link (`pl_...`). <https://docs.mollie.com/reference/get-payment-link>
    PaymentLink {
        /// Always `payment-link`.
        resource: String,
        /// The payment link id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// The description.
        description: Option<String>,
        /// The amount, absent for open amounts.
        amount: Option<Amount>,
        /// Whether it is archived.
        archived: Option<bool>,
        /// Where the customer returns to.
        redirect_url: Option<String>,
        /// The webhook URL.
        webhook_url: Option<String>,
        /// The profile.
        profile_id: Option<String>,
        /// When it was created.
        created_at: Option<String>,
        /// When it was paid.
        paid_at: Option<String>,
        /// When it expires.
        expires_at: Option<String>,
    }
}

impl PaymentLink {
    /// The URL to give to the customer (`_links.paymentLink`).
    #[must_use]
    pub fn payment_url(&self) -> Option<&str> {
        self.link("paymentLink")
    }

    /// Whether it has been paid.
    #[must_use]
    pub fn is_paid(&self) -> bool {
        self.paid_at.is_some()
    }
}

resource! {
    /// A point of sale terminal (`term_...`). <https://docs.mollie.com/reference/terminals-api>
    Terminal {
        /// Always `terminal`.
        resource: String,
        /// The terminal id.
        id: String,
        /// `live` or `test`.
        mode: String,
        /// `pending`, `active` or `inactive`.
        status: Option<String>,
        /// The brand.
        brand: Option<String>,
        /// The model.
        model: Option<String>,
        /// The serial number.
        serial_number: Option<String>,
        /// The currency.
        currency: Option<String>,
        /// The description.
        description: Option<String>,
        /// The profile.
        profile_id: Option<String>,
        /// When it was created.
        created_at: Option<String>,
    }
}

/// A webhook subscription (`hook_...`), from the Webhooks API.
/// <https://docs.mollie.com/reference/create-webhook>
///
/// `webhook_secret` is the signing secret, only returned when the webhook is created. `Debug`
/// never prints it.
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WebhookSubscription {
    /// Always `webhook`.
    pub resource: String,
    /// The webhook id.
    pub id: String,
    /// `live` or `test`.
    pub mode: String,
    /// The name.
    pub name: Option<String>,
    /// Where Mollie sends events.
    pub url: Option<String>,
    /// The profile.
    pub profile_id: Option<String>,
    /// The subscribed event types.
    pub event_types: Option<Value>,
    /// `enabled`, `blocked`, `disabled` or `deleted`.
    pub status: Option<String>,
    /// The signing secret.
    pub webhook_secret: Option<String>,
    /// When it was created.
    pub created_at: Option<String>,
    /// The `_links` object.
    #[serde(rename = "_links", skip_serializing_if = "HashMap::is_empty")]
    pub links: Links,
    /// Everything else Mollie returned.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl fmt::Debug for WebhookSubscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookSubscription")
            .field("id", &self.id)
            .field("mode", &self.mode)
            .field("name", &self.name)
            .field("url", &self.url)
            .field("event_types", &self.event_types)
            .field("status", &self.status)
            .field("webhook_secret", &self.webhook_secret.as_ref().map(|_| "<redacted>"))
            .finish_non_exhaustive()
    }
}

/// Decode a JSON value into a resource.
pub(crate) fn from_value<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|error| Error::Decode(error.to_string()))
}

//! One or more wiremock tests per Mollie API group.

mod common;

use common::{body_of, created, expect, expect_times, list, no_content, ok, payment, query_of, setup};
use laravel_mollie::{
    Amount, CreateCapture, CreateCustomer, CreateMandate, CreatePayment, CreatePaymentLink, CreateRefund,
    CreateSubscription, CreateWebhook, Query,
};
use serde_json::json;
use wiremock::ResponseTemplate;

#[tokio::test]
async fn payments_create_get_update_cancel_and_embed() {
    let (server, mollie) = setup().await;
    expect(&server, "POST", "/v2/payments", created(payment("tr_1", "open"))).await;
    expect(&server, "GET", "/v2/payments/tr_1", ok(payment("tr_1", "paid"))).await;
    expect(&server, "PATCH", "/v2/payments/tr_1", ok(payment("tr_1", "open"))).await;
    expect(&server, "DELETE", "/v2/payments/tr_1", ok(payment("tr_1", "canceled"))).await;
    expect(
        &server,
        "POST",
        "/v2/payments/tr_2/release-authorization",
        ResponseTemplate::new(202),
    )
    .await;

    let request = CreatePayment::new(Amount::new("EUR", "10.00"), "Order", "https://shop.example/return")
        .webhook_url("https://shop.example/hook")
        .method(json!(["ideal", "creditcard"]))
        .locale("nl_NL")
        .metadata(json!({ "order_id": 1 }))
        .with("captureDelay", "8 hours");
    mollie.create_payment(&request).await.unwrap();

    let body = body_of(&server, "/v2/payments").await;
    assert_eq!(body["webhookUrl"], "https://shop.example/hook");
    assert_eq!(body["method"], json!(["ideal", "creditcard"]));
    assert_eq!(body["captureDelay"], "8 hours");
    assert!(body.get("customerId").is_none());

    let fetched = mollie
        .get_payment_with("tr_1", &Query::new().embed(&["refunds"]))
        .await
        .unwrap();
    assert!(fetched.is_paid());
    assert_eq!(fetched.amount.as_ref().unwrap().value, "10.00");
    assert_eq!(fetched.metadata.as_ref().unwrap()["order_id"], 12345);
    assert_eq!(query_of(&server, "/v2/payments/tr_1").await, "embed=refunds");

    mollie
        .update_payment("tr_1", &json!({ "description": "New" }))
        .await
        .unwrap();
    assert_eq!(body_of(&server, "/v2/payments/tr_1").await["description"], "New");
    assert!(mollie.cancel_payment("tr_1").await.unwrap().is_canceled());
    mollie.release_authorization("tr_2").await.unwrap();
}

#[tokio::test]
async fn recurring_payments_use_the_customer_and_sequence_type() {
    let (server, mollie) = setup().await;
    expect(&server, "POST", "/v2/payments", created(payment("tr_9", "pending"))).await;

    mollie
        .create_payment(&CreatePayment::recurring(Amount::new("EUR", "5.00"), "Monthly", "cst_1").mandate_id("mdt_1"))
        .await
        .unwrap();

    let body = body_of(&server, "/v2/payments").await;
    assert_eq!(body["sequenceType"], "recurring");
    assert_eq!(body["customerId"], "cst_1");
    assert_eq!(body["mandateId"], "mdt_1");
    assert!(body.get("redirectUrl").is_none());
}

#[tokio::test]
async fn payment_helpers_read_refunds_and_status() {
    let (server, mollie) = setup().await;
    let mut body = payment("tr_1", "paid");
    body["amountRefunded"] = json!({ "currency": "EUR", "value": "2.50" });
    body["isCancelable"] = json!(false);
    body["unknownFutureField"] = json!(1);
    expect(&server, "GET", "/v2/payments/tr_1", ok(body)).await;

    let payment = mollie.get_payment("tr_1").await.unwrap();

    assert!(payment.has_refunds());
    assert!(!payment.has_chargebacks());
    assert!(!payment.is_recurring());
    assert_eq!(payment.is_cancelable, Some(false));
    assert_eq!(payment.extra["unknownFutureField"], 1);
    assert_eq!(payment.link("self"), Some("https://api.mollie.com/v2/payments/tr_1"));
}

#[tokio::test]
async fn refunds_create_get_list_cancel() {
    let (server, mollie) = setup().await;
    let refund = json!({ "resource": "refund", "id": "re_1", "status": "pending", "paymentId": "tr_1",
        "amount": { "currency": "EUR", "value": "2.00" } });
    expect(&server, "POST", "/v2/payments/tr_1/refunds", created(refund.clone())).await;
    expect(&server, "GET", "/v2/payments/tr_1/refunds/re_1", ok(refund.clone())).await;
    expect(
        &server,
        "GET",
        "/v2/payments/tr_1/refunds",
        ok(list("refunds", vec![refund.clone()])),
    )
    .await;
    expect(&server, "GET", "/v2/refunds", ok(list("refunds", vec![refund]))).await;
    expect(&server, "DELETE", "/v2/payments/tr_1/refunds/re_1", no_content()).await;

    let created = mollie
        .create_refund(
            "tr_1",
            &CreateRefund::new(Amount::new("EUR", "2.00")).description("Return"),
        )
        .await
        .unwrap();
    assert_eq!(created.id, "re_1");
    assert_eq!(
        body_of(&server, "/v2/payments/tr_1/refunds").await["description"],
        "Return"
    );
    assert_eq!(
        mollie.get_refund("tr_1", "re_1").await.unwrap().payment_id.as_deref(),
        Some("tr_1")
    );
    assert_eq!(mollie.list_refunds("tr_1", &Query::new()).await.unwrap().items.len(), 1);
    assert_eq!(mollie.list_all_refunds(&Query::new()).await.unwrap().count, 1);
    mollie.cancel_refund("tr_1", "re_1").await.unwrap();
}

#[tokio::test]
async fn captures_and_chargebacks() {
    let (server, mollie) = setup().await;
    let capture = json!({ "resource": "capture", "id": "cpt_1", "status": "succeeded", "paymentId": "tr_1" });
    let chargeback = json!({ "resource": "chargeback", "id": "chb_1", "paymentId": "tr_1",
        "amount": { "currency": "EUR", "value": "10.00" } });
    expect(&server, "POST", "/v2/payments/tr_1/captures", created(capture.clone())).await;
    expect(&server, "GET", "/v2/payments/tr_1/captures/cpt_1", ok(capture.clone())).await;
    expect(
        &server,
        "GET",
        "/v2/payments/tr_1/captures",
        ok(list("captures", vec![capture])),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/payments/tr_1/chargebacks/chb_1",
        ok(chargeback.clone()),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/payments/tr_1/chargebacks",
        ok(list("chargebacks", vec![chargeback.clone()])),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/chargebacks",
        ok(list("chargebacks", vec![chargeback])),
    )
    .await;

    mollie
        .create_capture("tr_1", &CreateCapture::default().amount(Amount::new("EUR", "5.00")))
        .await
        .unwrap();
    assert_eq!(
        body_of(&server, "/v2/payments/tr_1/captures").await["amount"]["value"],
        "5.00"
    );
    assert_eq!(mollie.get_capture("tr_1", "cpt_1").await.unwrap().status, "succeeded");
    assert_eq!(
        mollie.list_captures("tr_1", &Query::new()).await.unwrap().items[0].id,
        "cpt_1"
    );
    assert_eq!(mollie.get_chargeback("tr_1", "chb_1").await.unwrap().id, "chb_1");
    assert_eq!(mollie.list_chargebacks("tr_1", &Query::new()).await.unwrap().count, 1);
    assert_eq!(mollie.list_all_chargebacks(&Query::new()).await.unwrap().count, 1);
}

#[tokio::test]
async fn customers_and_their_payments() {
    let (server, mollie) = setup().await;
    let customer =
        json!({ "resource": "customer", "id": "cst_1", "name": "Ada", "email": "ada@example.com", "mode": "test" });
    expect(&server, "POST", "/v2/customers", created(customer.clone())).await;
    expect(&server, "GET", "/v2/customers/cst_1", ok(customer.clone())).await;
    expect(
        &server,
        "GET",
        "/v2/customers",
        ok(list("customers", vec![customer.clone()])),
    )
    .await;
    expect(&server, "PATCH", "/v2/customers/cst_1", ok(customer)).await;
    expect(&server, "DELETE", "/v2/customers/cst_1", no_content()).await;
    expect(
        &server,
        "POST",
        "/v2/customers/cst_1/payments",
        created(payment("tr_3", "open")),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/customers/cst_1/payments",
        ok(list("payments", vec![payment("tr_3", "open")])),
    )
    .await;

    let customer = mollie
        .create_customer(&CreateCustomer::new("Ada", "ada@example.com").locale("en_US"))
        .await
        .unwrap();
    assert_eq!(customer.email.as_deref(), Some("ada@example.com"));
    assert_eq!(body_of(&server, "/v2/customers").await["locale"], "en_US");
    mollie.get_customer("cst_1").await.unwrap();
    assert_eq!(mollie.list_customers(&Query::new()).await.unwrap().count, 1);
    mollie
        .update_customer("cst_1", &json!({ "name": "Ada L." }))
        .await
        .unwrap();
    mollie.delete_customer("cst_1").await.unwrap();

    let first =
        CreatePayment::new(Amount::new("EUR", "0.01"), "First", "https://shop.example/r").sequence_type("first");
    mollie.create_customer_payment("cst_1", &first).await.unwrap();
    assert_eq!(
        body_of(&server, "/v2/customers/cst_1/payments").await["sequenceType"],
        "first"
    );
    assert_eq!(
        mollie
            .list_customer_payments("cst_1", &Query::new())
            .await
            .unwrap()
            .count,
        1
    );
}

#[tokio::test]
async fn mandates_create_get_list_revoke() {
    let (server, mollie) = setup().await;
    let mandate = json!({ "resource": "mandate", "id": "mdt_1", "status": "valid", "method": "directdebit", "customerId": "cst_1" });
    expect(
        &server,
        "POST",
        "/v2/customers/cst_1/mandates",
        created(mandate.clone()),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/customers/cst_1/mandates/mdt_1",
        ok(mandate.clone()),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/customers/cst_1/mandates",
        ok(list("mandates", vec![mandate])),
    )
    .await;
    expect(&server, "DELETE", "/v2/customers/cst_1/mandates/mdt_1", no_content()).await;

    let request = CreateMandate::direct_debit("Ada", "NL55INGB0000000000").signature_date("2026-12-01");
    assert_eq!(mollie.create_mandate("cst_1", &request).await.unwrap().status, "valid");
    let body = body_of(&server, "/v2/customers/cst_1/mandates").await;
    assert_eq!(body["method"], "directdebit");
    assert_eq!(body["consumerAccount"], "NL55INGB0000000000");
    assert_eq!(body["signatureDate"], "2026-12-01");
    mollie.get_mandate("cst_1", "mdt_1").await.unwrap();
    assert_eq!(mollie.list_mandates("cst_1", &Query::new()).await.unwrap().count, 1);
    mollie.revoke_mandate("cst_1", "mdt_1").await.unwrap();
}

#[tokio::test]
async fn subscriptions_cover_the_whole_lifecycle() {
    let (server, mollie) = setup().await;
    let subscription = json!({ "resource": "subscription", "id": "sub_1", "status": "active", "interval": "1 month",
        "times": 12, "timesRemaining": 11, "nextPaymentDate": "2027-01-01", "amount": { "currency": "EUR", "value": "9.99" } });
    expect(
        &server,
        "POST",
        "/v2/customers/cst_1/subscriptions",
        created(subscription.clone()),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/customers/cst_1/subscriptions/sub_1",
        ok(subscription.clone()),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/customers/cst_1/subscriptions",
        ok(list("subscriptions", vec![subscription.clone()])),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/subscriptions",
        ok(list("subscriptions", vec![subscription.clone()])),
    )
    .await;
    expect(
        &server,
        "PATCH",
        "/v2/customers/cst_1/subscriptions/sub_1",
        ok(subscription.clone()),
    )
    .await;
    expect(
        &server,
        "DELETE",
        "/v2/customers/cst_1/subscriptions/sub_1",
        ok(json!({ "id": "sub_1", "status": "canceled" })),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/customers/cst_1/subscriptions/sub_1/payments",
        ok(list("payments", vec![payment("tr_5", "paid")])),
    )
    .await;

    let request = CreateSubscription::new(Amount::new("EUR", "9.99"), "1 month", "Gold plan")
        .times(12u32)
        .webhook_url("https://shop.example/hook");
    let created = mollie.create_subscription("cst_1", &request).await.unwrap();
    assert_eq!(created.times_remaining, Some(11));
    let body = body_of(&server, "/v2/customers/cst_1/subscriptions").await;
    assert_eq!(body["times"], 12);
    assert_eq!(body["interval"], "1 month");

    mollie.get_subscription("cst_1", "sub_1").await.unwrap();
    assert_eq!(
        mollie.list_subscriptions("cst_1", &Query::new()).await.unwrap().count,
        1
    );
    assert_eq!(mollie.list_all_subscriptions(&Query::new()).await.unwrap().count, 1);
    mollie
        .update_subscription("cst_1", "sub_1", &json!({ "times": 6 }))
        .await
        .unwrap();
    assert_eq!(
        mollie.cancel_subscription("cst_1", "sub_1").await.unwrap().status,
        "canceled"
    );
    let payments = mollie
        .list_subscription_payments("cst_1", "sub_1", &Query::new())
        .await
        .unwrap();
    assert!(payments.items[0].is_paid());
}

#[tokio::test]
async fn orders_and_shipments() {
    let (server, mollie) = setup().await;
    let order = json!({ "resource": "order", "id": "ord_1", "status": "created", "orderNumber": "1001", "lines": [{ "id": "odl_1" }] });
    let shipment = json!({ "resource": "shipment", "id": "shp_1", "orderId": "ord_1" });
    expect(&server, "POST", "/v2/orders", created(order.clone())).await;
    expect(&server, "GET", "/v2/orders/ord_1", ok(order.clone())).await;
    expect(&server, "GET", "/v2/orders", ok(list("orders", vec![order.clone()]))).await;
    expect(&server, "PATCH", "/v2/orders/ord_1", ok(order.clone())).await;
    expect(&server, "DELETE", "/v2/orders/ord_1", ok(order.clone())).await;
    expect(&server, "PATCH", "/v2/orders/ord_1/lines/odl_1", ok(order.clone())).await;
    expect(&server, "DELETE", "/v2/orders/ord_1/lines", no_content()).await;
    expect(
        &server,
        "POST",
        "/v2/orders/ord_1/payments",
        created(payment("tr_7", "open")),
    )
    .await;
    expect(
        &server,
        "POST",
        "/v2/orders/ord_1/refunds",
        created(json!({ "id": "re_9", "status": "pending" })),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/orders/ord_1/refunds",
        ok(list("refunds", vec![json!({ "id": "re_9" })])),
    )
    .await;
    expect(&server, "POST", "/v2/orders/ord_1/shipments", created(shipment.clone())).await;
    expect(&server, "GET", "/v2/orders/ord_1/shipments/shp_1", ok(shipment.clone())).await;
    expect(
        &server,
        "GET",
        "/v2/orders/ord_1/shipments",
        ok(list("shipments", vec![shipment.clone()])),
    )
    .await;
    expect(&server, "PATCH", "/v2/orders/ord_1/shipments/shp_1", ok(shipment)).await;

    assert_eq!(
        mollie
            .create_order(&json!({ "orderNumber": "1001" }))
            .await
            .unwrap()
            .lines
            .len(),
        1
    );
    assert_eq!(
        mollie
            .get_order("ord_1", &Query::new().embed(&["payments"]))
            .await
            .unwrap()
            .order_number
            .as_deref(),
        Some("1001")
    );
    assert_eq!(mollie.list_orders(&Query::new()).await.unwrap().count, 1);
    mollie
        .update_order("ord_1", &json!({ "billingAddress": {} }))
        .await
        .unwrap();
    mollie.cancel_order("ord_1").await.unwrap();
    mollie
        .update_order_line("ord_1", "odl_1", &json!({ "quantity": 2 }))
        .await
        .unwrap();
    mollie
        .cancel_order_lines("ord_1", &json!({ "lines": [{ "id": "odl_1" }] }))
        .await
        .unwrap();
    assert_eq!(
        body_of(&server, "/v2/orders/ord_1/lines").await["lines"][0]["id"],
        "odl_1"
    );
    mollie
        .create_order_payment("ord_1", &json!({ "method": "ideal" }))
        .await
        .unwrap();
    mollie
        .create_order_refund("ord_1", &json!({ "lines": [] }))
        .await
        .unwrap();
    assert_eq!(
        mollie.list_order_refunds("ord_1", &Query::new()).await.unwrap().count,
        1
    );
    assert_eq!(mollie.create_shipment("ord_1", &json!({})).await.unwrap().id, "shp_1");
    mollie.get_shipment("ord_1", "shp_1").await.unwrap();
    assert_eq!(mollie.list_shipments("ord_1", &Query::new()).await.unwrap().count, 1);
    mollie
        .update_shipment("ord_1", "shp_1", &json!({ "tracking": {} }))
        .await
        .unwrap();
}

#[tokio::test]
async fn methods_settlements_and_balances() {
    let (server, mollie) = setup().await;
    let method = json!({ "resource": "method", "id": "ideal", "description": "iDEAL",
        "minimumAmount": { "currency": "EUR", "value": "0.01" } });
    let settlement = json!({ "resource": "settlement", "id": "stl_1", "status": "paidout", "amount": { "currency": "EUR", "value": "99.00" } });
    let balance = json!({ "resource": "balance", "id": "bal_1", "currency": "EUR", "availableAmount": { "currency": "EUR", "value": "5.00" } });
    expect(&server, "GET", "/v2/methods", ok(list("methods", vec![method.clone()]))).await;
    expect(
        &server,
        "GET",
        "/v2/methods/all",
        ok(list("methods", vec![method.clone()])),
    )
    .await;
    expect(&server, "GET", "/v2/methods/ideal", ok(method)).await;
    expect(
        &server,
        "GET",
        "/v2/settlements",
        ok(list("settlements", vec![settlement.clone()])),
    )
    .await;
    expect(&server, "GET", "/v2/settlements/stl_1", ok(settlement.clone())).await;
    expect(&server, "GET", "/v2/settlements/open", ok(settlement.clone())).await;
    expect(&server, "GET", "/v2/settlements/next", ok(settlement)).await;
    for kind in ["payments", "refunds", "chargebacks", "captures"] {
        expect(
            &server,
            "GET",
            &format!("/v2/settlements/stl_1/{kind}"),
            ok(list(kind, vec![json!({ "id": "x_1" })])),
        )
        .await;
    }
    expect(
        &server,
        "GET",
        "/v2/balances",
        ok(list("balances", vec![balance.clone()])),
    )
    .await;
    expect(&server, "GET", "/v2/balances/bal_1", ok(balance.clone())).await;
    expect(&server, "GET", "/v2/balances/primary", ok(balance)).await;
    expect(
        &server,
        "GET",
        "/v2/balances/bal_1/report",
        ok(json!({ "resource": "balance-report", "grouping": "status-balances" })),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/balances/bal_1/transactions",
        ok(list("balance_transactions", vec![json!({ "id": "baltr_1" })])),
    )
    .await;

    let methods = mollie
        .list_methods(
            &Query::new()
                .with("amount[value]", "10.00")
                .with("amount[currency]", "EUR")
                .with("include", "issuers"),
        )
        .await
        .unwrap();
    assert_eq!(methods.items[0].id, "ideal");
    assert_eq!(
        query_of(&server, "/v2/methods").await,
        "amount%5Bvalue%5D=10.00&amount%5Bcurrency%5D=EUR&include=issuers"
    );
    assert_eq!(mollie.list_all_methods(&Query::new()).await.unwrap().count, 1);
    assert_eq!(
        mollie
            .get_method("ideal", &Query::new())
            .await
            .unwrap()
            .minimum_amount
            .unwrap()
            .value,
        "0.01"
    );

    assert_eq!(mollie.list_settlements(&Query::new()).await.unwrap().count, 1);
    assert_eq!(mollie.get_settlement("stl_1").await.unwrap().status, "paidout");
    mollie.get_open_settlement().await.unwrap();
    mollie.get_next_settlement().await.unwrap();
    assert_eq!(
        mollie
            .list_settlement_payments("stl_1", &Query::new())
            .await
            .unwrap()
            .count,
        1
    );
    assert_eq!(
        mollie
            .list_settlement_refunds("stl_1", &Query::new())
            .await
            .unwrap()
            .count,
        1
    );
    assert_eq!(
        mollie
            .list_settlement_chargebacks("stl_1", &Query::new())
            .await
            .unwrap()
            .count,
        1
    );
    assert_eq!(
        mollie
            .list_settlement_captures("stl_1", &Query::new())
            .await
            .unwrap()
            .count,
        1
    );

    assert_eq!(mollie.list_balances(&Query::new()).await.unwrap().count, 1);
    assert_eq!(
        mollie.get_balance("bal_1").await.unwrap().currency.as_deref(),
        Some("EUR")
    );
    mollie.get_primary_balance().await.unwrap();
    let report = mollie
        .get_balance_report(
            "bal_1",
            &Query::new().with("from", "2026-12-01").with("until", "2026-12-02"),
        )
        .await
        .unwrap();
    assert_eq!(report["grouping"], "status-balances");
    assert_eq!(
        mollie
            .list_balance_transactions("bal_1", &Query::new())
            .await
            .unwrap()
            .items[0]["id"],
        "baltr_1"
    );
}

#[tokio::test]
async fn profiles_organizations_and_permissions() {
    let (server, mollie) = setup().await;
    let profile = json!({ "resource": "profile", "id": "pfl_1", "name": "Shop", "mode": "live" });
    expect(&server, "POST", "/v2/profiles", created(profile.clone())).await;
    expect(&server, "GET", "/v2/profiles/pfl_1", ok(profile.clone())).await;
    expect(&server, "GET", "/v2/profiles/me", ok(profile.clone())).await;
    expect(
        &server,
        "GET",
        "/v2/profiles",
        ok(list("profiles", vec![profile.clone()])),
    )
    .await;
    expect(&server, "PATCH", "/v2/profiles/pfl_1", ok(profile)).await;
    expect(&server, "DELETE", "/v2/profiles/pfl_1", no_content()).await;
    expect(
        &server,
        "POST",
        "/v2/profiles/pfl_1/methods/ideal",
        created(json!({ "resource": "method", "id": "ideal" })),
    )
    .await;
    expect(&server, "DELETE", "/v2/profiles/pfl_1/methods/ideal", no_content()).await;
    expect(
        &server,
        "GET",
        "/v2/organizations/me",
        ok(json!({ "resource": "organization", "id": "org_1", "name": "Acme", "email": "a@acme.test" })),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/organizations/org_1",
        ok(json!({ "id": "org_1", "name": "Acme" })),
    )
    .await;
    expect_times(
        &server,
        2,
        "GET",
        "/v2/permissions",
        ok(list(
            "permissions",
            vec![
                json!({ "resource": "permission", "id": "payments.read", "granted": true }),
                json!({ "resource": "permission", "id": "webhooks.write", "granted": false }),
            ],
        )),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/permissions/payments.read",
        ok(json!({ "id": "payments.read", "granted": true })),
    )
    .await;

    assert_eq!(
        mollie.create_profile(&json!({ "name": "Shop" })).await.unwrap().id,
        "pfl_1"
    );
    assert_eq!(mollie.get_profile("pfl_1").await.unwrap().name.as_deref(), Some("Shop"));
    mollie.get_current_profile().await.unwrap();
    assert_eq!(mollie.list_profiles(&Query::new()).await.unwrap().count, 1);
    mollie
        .update_profile("pfl_1", &json!({ "name": "Shop 2" }))
        .await
        .unwrap();
    mollie.delete_profile("pfl_1").await.unwrap();
    assert_eq!(mollie.enable_method("pfl_1", "ideal").await.unwrap().id, "ideal");
    mollie.disable_method("pfl_1", "ideal").await.unwrap();

    assert_eq!(
        mollie.get_current_organization().await.unwrap().email.as_deref(),
        Some("a@acme.test")
    );
    assert_eq!(
        mollie.get_organization("org_1").await.unwrap().name.as_deref(),
        Some("Acme")
    );
    assert!(mollie.has_permission("payments.read").await.unwrap());
    assert!(!mollie.has_permission("webhooks.write").await.unwrap());
    assert!(mollie.get_permission("payments.read").await.unwrap().granted);
}

#[tokio::test]
async fn payment_links_and_terminals() {
    let (server, mollie) = setup().await;
    let link = json!({ "resource": "payment-link", "id": "pl_1", "description": "Invoice 7",
        "_links": { "paymentLink": { "href": "https://payment-links.mollie.com/payment/abc", "type": "text/html" } } });
    expect(&server, "POST", "/v2/payment-links", created(link.clone())).await;
    expect(&server, "GET", "/v2/payment-links/pl_1", ok(link.clone())).await;
    expect(
        &server,
        "GET",
        "/v2/payment-links",
        ok(list("payment_links", vec![link.clone()])),
    )
    .await;
    expect(&server, "PATCH", "/v2/payment-links/pl_1", ok(link)).await;
    expect(&server, "DELETE", "/v2/payment-links/pl_1", no_content()).await;
    expect(
        &server,
        "GET",
        "/v2/payment-links/pl_1/payments",
        ok(list("payments", vec![payment("tr_8", "paid")])),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/terminals",
        ok(list("terminals", vec![json!({ "id": "term_1", "status": "active" })])),
    )
    .await;
    expect(
        &server,
        "GET",
        "/v2/terminals/term_1",
        ok(json!({ "id": "term_1", "brand": "PAX" })),
    )
    .await;

    let created = mollie
        .create_payment_link(
            &CreatePaymentLink::new("Invoice 7", Amount::new("EUR", "7.00"))
                .redirect_url("https://shop.example/thanks"),
        )
        .await
        .unwrap();
    assert_eq!(
        created.payment_url(),
        Some("https://payment-links.mollie.com/payment/abc")
    );
    assert!(!created.is_paid());
    assert_eq!(
        body_of(&server, "/v2/payment-links").await["redirectUrl"],
        "https://shop.example/thanks"
    );
    mollie.get_payment_link("pl_1").await.unwrap();
    assert_eq!(mollie.list_payment_links(&Query::new()).await.unwrap().count, 1);
    mollie
        .update_payment_link("pl_1", &json!({ "archived": true }))
        .await
        .unwrap();
    mollie.delete_payment_link("pl_1").await.unwrap();
    assert!(
        mollie
            .list_payment_link_payments("pl_1", &Query::new())
            .await
            .unwrap()
            .items[0]
            .is_paid()
    );
    assert_eq!(
        mollie.list_terminals(&Query::new()).await.unwrap().items[0]
            .status
            .as_deref(),
        Some("active")
    );
    assert_eq!(
        mollie.get_terminal("term_1").await.unwrap().brand.as_deref(),
        Some("PAX")
    );
}

#[tokio::test]
async fn the_webhooks_api_returns_the_secret_once_and_never_prints_it() {
    let (server, mollie) = setup().await;
    let hook = json!({ "resource": "webhook", "id": "hook_1", "name": "Shop", "url": "https://shop.example/hook",
        "eventTypes": ["payment.paid"], "status": "enabled", "webhookSecret": "whsec_supersecret", "mode": "test" });
    expect(&server, "POST", "/v2/webhooks", created(hook.clone())).await;
    expect(&server, "GET", "/v2/webhooks/hook_1", ok(hook.clone())).await;
    expect(&server, "GET", "/v2/webhooks", ok(list("webhooks", vec![hook.clone()]))).await;
    expect(&server, "PATCH", "/v2/webhooks/hook_1", ok(hook)).await;
    expect(&server, "DELETE", "/v2/webhooks/hook_1", no_content()).await;
    expect(&server, "POST", "/v2/webhooks/hook_1/ping", ResponseTemplate::new(202)).await;

    let webhook = mollie
        .create_webhook(&CreateWebhook::new("Shop", "https://shop.example/hook", ["payment.paid"]).testmode(true))
        .await
        .unwrap();

    assert_eq!(webhook.webhook_secret.as_deref(), Some("whsec_supersecret"));
    assert!(!format!("{webhook:?}").contains("whsec_supersecret"));
    let body = body_of(&server, "/v2/webhooks").await;
    assert_eq!(body["eventTypes"], json!(["payment.paid"]));
    assert_eq!(body["testmode"], true);
    mollie.get_webhook("hook_1").await.unwrap();
    assert_eq!(mollie.list_webhooks(&Query::new()).await.unwrap().count, 1);
    mollie
        .update_webhook("hook_1", &json!({ "name": "New" }))
        .await
        .unwrap();
    mollie.test_webhook("hook_1").await.unwrap();
    mollie.delete_webhook("hook_1").await.unwrap();
}

#[tokio::test]
async fn ids_are_percent_encoded_in_paths() {
    let (server, mollie) = setup().await;
    expect(
        &server,
        "GET",
        "/v2/payments/tr_1%2F..%2Fx",
        ok(payment("tr_1", "open")),
    )
    .await;

    mollie.get_payment("tr_1/../x").await.unwrap();
}

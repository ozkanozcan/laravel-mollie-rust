//! Signature validation, event parsing and the legacy payload (core, no framework).

mod common;

use common::{expect, ok, payment, setup};
use laravel_mollie::{EVENT_TYPES, Error, LegacyWebhook, Payment, SIGNATURE_HEADER, SignatureValidator, WebhookEvent};

const EVENT: &str = include_str!("fixtures/event.json");

#[test]
fn a_valid_signature_passes() {
    let validator = SignatureValidator::new(["secret-1"]);
    let header = SignatureValidator::sign(EVENT.as_bytes(), "secret-1").unwrap();

    assert!(header.starts_with("sha256="));
    assert_eq!(header.len(), "sha256=".len() + 64);
    assert!(validator.validate_payload(EVENT.as_bytes(), &header).is_ok());
    assert_eq!(SIGNATURE_HEADER, "X-Mollie-Signature");
}

#[test]
fn a_known_hmac_vector_matches() {
    // RFC 4231 test case 2: key "Jefe", data "what do ya want for nothing?".
    let header = SignatureValidator::sign(b"what do ya want for nothing?", "Jefe").unwrap();

    assert_eq!(
        header,
        "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn a_tampered_body_or_wrong_secret_fails() {
    let validator = SignatureValidator::new(["secret-1"]);
    let header = SignatureValidator::sign(EVENT.as_bytes(), "secret-1").unwrap();
    let wrong = SignatureValidator::sign(EVENT.as_bytes(), "other").unwrap();

    assert!(matches!(
        validator.validate_payload(b"{}", &header),
        Err(Error::InvalidSignature(message)) if message.contains("does not match")
    ));
    assert!(validator.validate_payload(EVENT.as_bytes(), &wrong).is_err());
}

#[test]
fn several_secrets_and_several_signatures_cover_a_rotation() {
    let validator = SignatureValidator::from_list(" old , new ,, ");
    let by_old = SignatureValidator::sign(EVENT.as_bytes(), "old").unwrap();
    let by_new = SignatureValidator::sign(EVENT.as_bytes(), "new").unwrap();
    let bogus = format!("sha256={}", "0".repeat(64));

    assert!(validator.validate_payload(EVENT.as_bytes(), &by_old).is_ok());
    assert!(validator.validate_payload(EVENT.as_bytes(), &by_new).is_ok());
    assert!(
        validator
            .validate_payload(EVENT.as_bytes(), &format!("{bogus}, {by_new}"))
            .is_ok()
    );
}

#[test]
fn missing_malformed_and_unconfigured_cases_are_rejected() {
    let validator = SignatureValidator::new(["secret-1"]);

    for header in ["", "  ", "abcdef", "sha256=zz", "sha256=abc", "md5=00"] {
        assert!(validator.validate_payload(b"{}", header).is_err(), "{header:?}");
    }

    assert!(matches!(
        SignatureValidator::new(Vec::<String>::new()).validate_payload(b"{}", "sha256=00"),
        Err(Error::InvalidSignature(message)) if message.contains("no signing secrets")
    ));
    assert!(!SignatureValidator::from_list(" , ").has_secrets());
    assert!(!format!("{validator:?}").contains("secret-1"));
}

#[test]
fn a_full_event_exposes_its_entity() {
    let event = WebhookEvent::from_body(EVENT.as_bytes()).unwrap();

    assert_eq!(event.id, "event_abc");
    assert!(event.is("payment.paid"));
    assert_eq!(event.category(), "payment");
    assert_eq!(event.entity_id, "tr_7UhSN1zuXS");
    assert_eq!(event.created_at.as_deref(), Some("2026-12-03T10:00:00+00:00"));

    let payment: Payment = event.entity().unwrap();
    assert!(payment.is_paid());
    assert_eq!(payment.id, "tr_7UhSN1zuXS");
}

#[test]
fn a_simple_event_has_no_entity() {
    let event =
        WebhookEvent::from_body(br#"{"resource":"event","id":"event_1","type":"payment-link.paid","entityId":"pl_1"}"#)
            .unwrap();

    assert_eq!(event.category(), "payment-link");
    assert!(event.entity_snapshot().is_none());
    assert!(matches!(event.entity::<Payment>(), Err(Error::Decode(_))));
    assert!(WebhookEvent::from_body(b"not json").is_err());
}

#[test]
fn every_documented_event_type_is_listed() {
    for expected in [
        "*",
        "payment.paid",
        "payment-link.paid",
        "refund.refunded",
        "profile.verified",
        "sales-invoice.issued",
    ] {
        assert!(EVENT_TYPES.contains(&expected), "{expected}");
    }
}

#[test]
fn legacy_webhooks_carry_an_id_as_a_form_or_json() {
    assert_eq!(
        LegacyWebhook::from_body(b"id=tr_7UhSN1zuXS").unwrap().id,
        "tr_7UhSN1zuXS"
    );
    assert_eq!(LegacyWebhook::from_body(b"foo=1&id=tr_a%2Fb").unwrap().id, "tr_a/b");
    assert_eq!(LegacyWebhook::from_body(br#"{"id":"tr_json"}"#).unwrap().id, "tr_json");
    assert!(LegacyWebhook::from_body(b"").is_err());
    assert!(LegacyWebhook::from_body(b"id=").is_err());
    assert!(LegacyWebhook::from_body(b"other=1").is_err());
}

#[tokio::test]
async fn a_legacy_webhook_fetches_the_payment_by_id() {
    let (server, mollie) = setup().await;
    expect(
        &server,
        "GET",
        "/v2/payments/tr_7UhSN1zuXS",
        ok(payment("tr_7UhSN1zuXS", "paid")),
    )
    .await;

    let payment = mollie.payment_from_webhook(b"id=tr_7UhSN1zuXS").await.unwrap();

    assert!(payment.is_paid());
    assert!(mollie.payment_from_webhook(b"nothing").await.is_err());
}

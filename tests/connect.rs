//! Mollie Connect (OAuth): authorize URL, token exchange, refresh, revoke and the user.

mod common;

use common::{client, ok, setup};
use laravel_mollie::{Error, MollieConnect};
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, ResponseTemplate};

// base64("app_123:secret")
const BASIC: &str = "Basic YXBwXzEyMzpzZWNyZXQ=";

fn connect() -> MollieConnect {
    MollieConnect::new("app_123", "secret").redirect_uri("https://example.org/callback")
}

#[test]
fn the_authorize_url_has_every_parameter() {
    let url = connect()
        .with_scopes(["profiles.read", "organizations.read"])
        .approval_prompt("force")
        .authorize_url("st@te");

    assert_eq!(
        url,
        "https://my.mollie.com/oauth2/authorize?client_id=app_123&redirect_uri=https%3A%2F%2Fexample.org%2Fcallback\
         &scope=organizations.read%20profiles.read&response_type=code&state=st%40te&approval_prompt=force"
    );
}

#[test]
fn scopes_replace_or_extend_and_the_secret_stays_hidden() {
    let replaced = MollieConnect::new("app_1", "s3cr3t").scopes(["payments.read", "payments.write"]);

    assert!(
        replaced
            .authorize_url("x")
            .contains("scope=payments.read%20payments.write")
    );
    assert!(!format!("{replaced:?}").contains("s3cr3t"));
    assert!(
        MollieConnect::new("app_1", "x")
            .web_url("http://localhost:1/")
            .authorize_url("x")
            .starts_with("http://localhost:1/oauth2/authorize?")
    );
}

#[tokio::test]
async fn a_code_is_exchanged_with_basic_auth_and_a_form_body() {
    let (server, mollie) = setup().await;
    Mock::given(method("POST"))
        .and(path("/oauth2/tokens"))
        .and(header("authorization", BASIC))
        .respond_with(ok(json!({
            "access_token": "access_abc", "refresh_token": "refresh_def", "expires_in": 3600,
            "token_type": "bearer", "scope": "organizations.read profiles.read"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let token = connect().exchange_code(&mollie, "auth_code_1").await.unwrap();

    assert_eq!(token.access_token, "access_abc");
    assert_eq!(token.refresh_token.as_deref(), Some("refresh_def"));
    assert_eq!(token.expires_in, Some(3600));
    assert!(!format!("{token:?}").contains("access_abc"));
    assert!(!format!("{token:?}").contains("refresh_def"));

    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        String::from_utf8_lossy(&requests[0].body),
        "grant_type=authorization_code&code=auth_code_1&redirect_uri=https%3A%2F%2Fexample.org%2Fcallback"
    );
    assert_eq!(
        requests[0].headers.get("content-type").unwrap(),
        "application/x-www-form-urlencoded"
    );
}

#[tokio::test]
async fn a_refresh_token_renews_the_access_token() {
    let (server, mollie) = setup().await;
    Mock::given(method("POST"))
        .and(path("/oauth2/tokens"))
        .respond_with(ok(
            json!({ "access_token": "access_new", "expires_in": 3600, "token_type": "bearer" }),
        ))
        .mount(&server)
        .await;

    let token = connect().refresh(&mollie, "refresh_def").await.unwrap();

    assert_eq!(token.access_token, "access_new");
    assert_eq!(token.refresh_token, None);
    assert_eq!(
        String::from_utf8_lossy(&server.received_requests().await.unwrap()[0].body),
        "grant_type=refresh_token&refresh_token=refresh_def"
    );
}

#[tokio::test]
async fn a_rejected_code_is_an_api_error() {
    let (server, mollie) = setup().await;
    Mock::given(method("POST"))
        .and(path("/oauth2/tokens"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": "invalid_grant", "error_description": "The authorization code is invalid"
        })))
        .mount(&server)
        .await;

    let error = connect().exchange_code(&mollie, "bad").await.unwrap_err();

    assert_eq!(error.http_status(), 400);
    assert_eq!(error.api().unwrap().title(), "invalid_grant");
    assert!(error.to_string().contains("authorization code is invalid"));
}

#[tokio::test]
async fn tokens_are_revoked_with_a_hint() {
    let (server, mollie) = setup().await;
    Mock::given(method("DELETE"))
        .and(path("/oauth2/tokens"))
        .and(header("authorization", BASIC))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    connect().revoke(&mollie, "refresh_def", "refresh_token").await.unwrap();

    assert_eq!(
        String::from_utf8_lossy(&server.received_requests().await.unwrap()[0].body),
        "token_type_hint=refresh_token&token=refresh_def"
    );
    assert!(matches!(
        connect().revoke(&mollie, "x", "bearer").await,
        Err(Error::InvalidArgument(_))
    ));
}

#[tokio::test]
async fn the_user_is_the_organization_behind_the_token() {
    let (server, _) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v2/organizations/me"))
        .and(header("authorization", "Bearer access_abc"))
        .respond_with(ok(
            json!({ "resource": "organization", "id": "org_1", "name": "Acme", "email": "owner@acme.test" }),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let user = connect().user(&client(&server), "access_abc").await.unwrap();

    assert_eq!(user.id, "org_1");
    assert_eq!(user.name, "Acme");
    assert_eq!(user.nickname, "Acme");
    assert_eq!(user.email.as_deref(), Some("owner@acme.test"));
    assert_eq!(user.avatar, None);
    assert_eq!(user.raw["resource"], "organization");
}

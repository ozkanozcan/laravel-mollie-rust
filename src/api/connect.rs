//! Mollie Connect (OAuth 2), the counterpart of the PHP package's Socialite provider
//! `MollieConnectProvider`.
//!
//! <https://docs.mollie.com/reference/authorize-endpoint>,
//! <https://docs.mollie.com/reference/oauth-generate-tokens>,
//! <https://docs.mollie.com/reference/oauth-revoke-tokens>

use std::fmt;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::{ApiRequest, Auth, MollieClient, encode_form};
use crate::config::redact;
use crate::error::{Error, Result};

/// The Mollie web application, where merchants approve your app.
pub const WEB_URL: &str = "https://my.mollie.com";

/// The scopes the PHP provider requests by default.
pub const DEFAULT_SCOPES: &[&str] = &["organizations.read"];

/// An OAuth token pair from `POST /oauth2/tokens`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthToken {
    /// Use it with [`MollieClient::with_token`]. Never printed by `Debug`.
    pub access_token: String,
    /// Renews the access token; it does not expire. Absent on a refresh. Never printed by `Debug`.
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Seconds until the access token expires.
    #[serde(default)]
    pub expires_in: Option<u64>,
    /// Always `bearer`.
    #[serde(default)]
    pub token_type: Option<String>,
    /// The granted scopes, space separated.
    #[serde(default)]
    pub scope: Option<String>,
}

impl fmt::Debug for OAuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthToken")
            .field("access_token", &redact(&self.access_token))
            .field("refresh_token", &self.refresh_token.as_deref().map(redact))
            .field("expires_in", &self.expires_in)
            .field("scope", &self.scope)
            .finish()
    }
}

/// The merchant behind an access token, mapped like the PHP provider's `mapUserToObject()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectUser {
    /// The organization id (`org_...`).
    pub id: String,
    /// The organization name.
    pub nickname: String,
    /// The organization name.
    pub name: String,
    /// The account owner's email.
    pub email: Option<String>,
    /// Always `None`; Mollie has no avatars.
    pub avatar: Option<String>,
    /// The raw `organizations/me` answer.
    pub raw: Value,
}

/// A Mollie Connect app: builds the authorization URL and talks to the token endpoint.
///
/// ```
/// use laravel_mollie::MollieConnect;
///
/// let connect = MollieConnect::new("app_j9Pakf56Ajta6Y65AkdTtAv", "secret")
///     .redirect_uri("https://example.org/oauth-redirect")
///     .scopes(["organizations.read", "profiles.read"]);
/// let url = connect.authorize_url("RANDOM_STATE");
///
/// assert!(url.starts_with("https://my.mollie.com/oauth2/authorize?client_id=app_j9Pakf56Ajta6Y65AkdTtAv"));
/// assert!(url.contains("scope=organizations.read%20profiles.read"));
/// assert!(url.contains("response_type=code"));
/// ```
#[derive(Clone)]
pub struct MollieConnect {
    client_id: String,
    client_secret: String,
    redirect_uri: Option<String>,
    scopes: Vec<String>,
    web_url: String,
    approval_prompt: Option<String>,
}

impl fmt::Debug for MollieConnect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MollieConnect")
            .field("client_id", &self.client_id)
            .field("client_secret", &redact(&self.client_secret))
            .field("redirect_uri", &self.redirect_uri)
            .field("scopes", &self.scopes)
            .finish_non_exhaustive()
    }
}

impl MollieConnect {
    /// An app with its client id (`app_...`) and secret, requesting [`DEFAULT_SCOPES`].
    #[must_use]
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            redirect_uri: None,
            scopes: DEFAULT_SCOPES.iter().map(|scope| (*scope).to_owned()).collect(),
            web_url: WEB_URL.to_owned(),
            approval_prompt: None,
        }
    }

    /// The redirect URI registered for the app.
    #[must_use]
    pub fn redirect_uri(mut self, uri: impl Into<String>) -> Self {
        self.redirect_uri = Some(uri.into());
        self
    }

    /// Replace the requested scopes (`Socialite::scopes()` adds; this replaces).
    #[must_use]
    pub fn scopes<S: Into<String>>(mut self, scopes: impl IntoIterator<Item = S>) -> Self {
        self.scopes = scopes.into_iter().map(Into::into).collect();
        self
    }

    /// Request more scopes on top of the current ones.
    #[must_use]
    pub fn with_scopes<S: Into<String>>(mut self, scopes: impl IntoIterator<Item = S>) -> Self {
        for scope in scopes {
            let scope = scope.into();

            if !self.scopes.contains(&scope) {
                self.scopes.push(scope);
            }
        }
        self
    }

    /// `force` shows the consent screen even when it is not needed.
    #[must_use]
    pub fn approval_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.approval_prompt = Some(prompt.into());
        self
    }

    /// Override the web host of the authorize endpoint.
    #[must_use]
    pub fn web_url(mut self, url: impl Into<String>) -> Self {
        self.web_url = url.into().trim_end_matches('/').to_owned();
        self
    }

    /// The URL to send the merchant to. Keep `state` (a random string) in the session and compare
    /// it with the `state` Mollie returns.
    #[must_use]
    pub fn authorize_url(&self, state: &str) -> String {
        let mut pairs = vec![("client_id".to_owned(), self.client_id.clone())];

        if let Some(uri) = &self.redirect_uri {
            pairs.push(("redirect_uri".to_owned(), uri.clone()));
        }

        pairs.push(("scope".to_owned(), self.scopes.join(" ")));
        pairs.push(("response_type".to_owned(), "code".to_owned()));
        pairs.push(("state".to_owned(), state.to_owned()));

        if let Some(prompt) = &self.approval_prompt {
            pairs.push(("approval_prompt".to_owned(), prompt.clone()));
        }

        format!("{}/oauth2/authorize?{}", self.web_url, encode_form(&pairs))
    }

    fn basic(&self) -> Auth {
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", self.client_id, self.client_secret));

        Auth::Basic(format!("Basic {encoded}"))
    }

    /// Exchange the `code` of the redirect for tokens (`grant_type=authorization_code`).
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when Mollie rejects the code (`invalid_grant`).
    pub async fn exchange_code(&self, client: &MollieClient, code: &str) -> Result<OAuthToken> {
        let mut form = vec![
            ("grant_type".to_owned(), "authorization_code".to_owned()),
            ("code".to_owned(), code.to_owned()),
        ];

        if let Some(uri) = &self.redirect_uri {
            form.push(("redirect_uri".to_owned(), uri.clone()));
        }

        self.token_request(client, form).await
    }

    /// Renew an access token (`grant_type=refresh_token`).
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when the refresh token was revoked.
    pub async fn refresh(&self, client: &MollieClient, refresh_token: &str) -> Result<OAuthToken> {
        self.token_request(
            client,
            vec![
                ("grant_type".to_owned(), "refresh_token".to_owned()),
                ("refresh_token".to_owned(), refresh_token.to_owned()),
            ],
        )
        .await
    }

    /// Revoke an access token or refresh token (`DELETE /oauth2/tokens`). Revoking a refresh
    /// token revokes every access token of the authorization. `hint` is `access_token` or
    /// `refresh_token`.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidArgument`] for another hint, [`Error::Api`] on failure.
    pub async fn revoke(&self, client: &MollieClient, token: &str, hint: &str) -> Result<()> {
        if !matches!(hint, "access_token" | "refresh_token") {
            return Err(Error::invalid(
                "the token type hint must be access_token or refresh_token",
            ));
        }

        let mut request = ApiRequest::delete("oauth2/tokens");
        request.auth = self.basic();
        request.form = Some(vec![
            ("token_type_hint".to_owned(), hint.to_owned()),
            ("token".to_owned(), token.to_owned()),
        ]);

        client.unit(request).await
    }

    /// The merchant behind an access token: `GET /v2/organizations/me`.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] when the token is invalid or lacks `organizations.read`.
    pub async fn user(&self, client: &MollieClient, access_token: &str) -> Result<ConnectUser> {
        let raw: Value = client
            .with_token(access_token)
            .fetch("v2/organizations/me".to_owned(), &crate::types::Query::new())
            .await?;
        let text = |key: &str| raw.get(key).and_then(Value::as_str).map(str::to_owned);
        let name = text("name").unwrap_or_default();

        Ok(ConnectUser {
            id: text("id").unwrap_or_default(),
            nickname: name.clone(),
            name,
            email: text("email"),
            avatar: None,
            raw,
        })
    }

    async fn token_request(&self, client: &MollieClient, form: Vec<(String, String)>) -> Result<OAuthToken> {
        let mut request = ApiRequest::post("oauth2/tokens");
        request.auth = self.basic();
        request.form = Some(form);

        client.json(request).await
    }
}

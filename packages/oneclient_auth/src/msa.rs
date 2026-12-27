use std::future::Future;
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use chrono::Utc;
use reqwest::Client;
use serde::Deserialize;
use serde::de::Error as DeError;
use serde_json::json;
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use super::data::{AccountKind, BrowserLogin, MinecraftAccount};
use super::window;
use super::error::{MinecraftAuthError, MinecraftAuthStep, friendly_xbox_error};
use oneclient_common::constants::{MICROSOFT_CLIENT_ID, MINECRAFT_SCOPES};

const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";

const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";

const AUTH_STEPS: u64 = 5;

/// Microsoft's stock address for desktop apps to finish on. Nothing is served there: the sign-in window
/// stops at it and hands the address, with the code on the end, back to the launcher
pub(crate) const REDIRECT_URI: &str = "https://login.microsoftonline.com/common/oauth2/nativeclient";

pub struct PendingBrowserLogin {
    auth_url: String,
    pkce_verifier: String,
    csrf_state: String,
}

#[must_use]
pub fn begin_login() -> (BrowserLogin, PendingBrowserLogin) {
    let pkce_verifier = random_token();
    let code_challenge = pkce_challenge(&pkce_verifier);
    let csrf_state = random_token();

    let mut url = Url::parse(AUTHORIZE_URL).expect("authorize url is valid");
    url.query_pairs_mut()
        .append_pair("client_id", MICROSOFT_CLIENT_ID)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("response_mode", "query")
        .append_pair("scope", MINECRAFT_SCOPES)
        .append_pair("state", &csrf_state)
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");

    let login = BrowserLogin {
        state: csrf_state.clone(),
    };
    let pending = PendingBrowserLogin {
        auth_url: url.to_string(),
        pkce_verifier,
        csrf_state,
    };

    (login, pending)
}

/// Shows Microsoft's page and turns what comes back into an account. `None` means the player closed
/// the window
#[tracing::instrument(level = "debug", skip_all)]
pub async fn finish_login(
    client: &Client,
    pending: PendingBrowserLogin,
    on_progress: impl Fn(&str, u64, u64),
) -> Result<Option<MinecraftAccount>, MinecraftAuthError> {
    tracing::info!("waiting for Microsoft sign-in");
    on_progress("Waiting for sign-in", 0, AUTH_STEPS);

    let Some(redirect) = window::prompt(&pending.auth_url).await? else {
        return Ok(None);
    };
    let code = authorization_code(&redirect, &pending.csrf_state)?;
    let msa = exchange_auth_code(client, &code, &pending).await?;
    account_from_msa_token(client, msa, on_progress)
        .await
        .map(Some)
}

/// The login code from the address Microsoft finished on, if it answers this login and no other
fn authorization_code(redirect: &str, csrf_state: &str) -> Result<String, MinecraftAuthError> {
    let failed = |error: String| MinecraftAuthError::BrowserAuthorizationFailed { error };

    let url = Url::parse(redirect).map_err(|err| failed(err.to_string()))?;
    let field = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };

    if field("state").as_deref() != Some(csrf_state) {
        return Err(failed(
            "Microsoft sent back an answer to a different sign-in. Try again.".to_string(),
        ));
    }
    if let Some(error) = field("error_description").or_else(|| field("error")) {
        tracing::warn!(%error, "Microsoft refused the sign-in");
        return Err(failed(error));
    }
    field("code").ok_or_else(|| failed("Microsoft didn't send a login code.".to_string()))
}

#[tracing::instrument(level = "debug", skip_all)]
async fn exchange_auth_code(
    client: &Client,
    code: &str,
    pending: &PendingBrowserLogin,
) -> Result<MsaToken, MinecraftAuthError> {
    let body = [
        ("client_id", MICROSOFT_CLIENT_ID),
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", REDIRECT_URI),
        ("code_verifier", pending.pkce_verifier.as_str()),
        ("scope", MINECRAFT_SCOPES),
    ];

    let res = auth_retry(|| {
        client
            .post(TOKEN_URL)
            .header("Accept", "application/json")
            .form(&body)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthError::RequestError {
        step: MinecraftAuthStep::AuthCodeExchange,
        source,
    })?;

    parse_json_response(res, MinecraftAuthStep::AuthCodeExchange)
        .await
        .map(MsaToken::from_response)
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    BASE64_URL_SAFE_NO_PAD.encode(digest)
}

#[tracing::instrument(level = "debug", skip_all, fields(username = %creds.username))]
pub async fn refresh_microsoft_account(
    client: &Client,
    creds: &MinecraftAccount,
) -> Result<MinecraftAccount, MinecraftAuthError> {
    tracing::debug!("refreshing Microsoft account token");
    let msa = refresh_msa_token(client, &creds.refresh_token).await?;
    let mut account = account_from_msa_token(client, msa, |_, _, _| {}).await?;
    account.id = creds.id;
    Ok(account)
}

#[tracing::instrument(level = "debug", skip_all)]
async fn refresh_msa_token(
    client: &Client,
    refresh_token: &str,
) -> Result<MsaToken, MinecraftAuthError> {
    let body = [
        ("client_id", MICROSOFT_CLIENT_ID),
        ("refresh_token", refresh_token),
        ("grant_type", "refresh_token"),
        ("scope", MINECRAFT_SCOPES),
    ];

    let res = auth_retry(|| {
        client
            .post(TOKEN_URL)
            .header("Accept", "application/json")
            .form(&body)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthError::RequestError {
        step: MinecraftAuthStep::RefreshToken,
        source,
    })?;

    let status = res.status();
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthError::RequestError {
            step: MinecraftAuthStep::RefreshToken,
            source,
        })?;

    if status.is_client_error()
        && let Ok(err) = serde_json::from_str::<OAuthErrorResponse>(&text)
        && is_revoked_refresh_error(&err.error)
    {
        tracing::warn!(error = %err.error, description = ?err.error_description, "Microsoft rejected the refresh token");
        return Err(MinecraftAuthError::RefreshTokenRevoked { error: err.error });
    }

    parse_json_text(status, text, MinecraftAuthStep::RefreshToken).map(MsaToken::from_response)
}

/// `invalid_grant` covers expired revoked and password-changed tokens
/// `interaction_required` is MFA or consent neither can be answered silently
fn is_revoked_refresh_error(error: &str) -> bool {
    matches!(error, "invalid_grant" | "interaction_required")
}

struct MsaToken {
    access_token: String,
    refresh_token: String,
}

impl MsaToken {
    fn from_response(raw: MsaTokenResponse) -> Self {
        Self {
            access_token: raw.access_token,
            refresh_token: raw.refresh_token,
        }
    }
}

#[tracing::instrument(level = "debug", skip_all)]
async fn account_from_msa_token(
    client: &Client,
    msa: MsaToken,
    on_progress: impl Fn(&str, u64, u64),
) -> Result<MinecraftAccount, MinecraftAuthError> {
    let rps_ticket = format!("d={}", msa.access_token);
    on_progress("Authenticating with Xbox Live", 1, AUTH_STEPS);
    let xbl = xbl_authenticate(client, &rps_ticket).await?;
    on_progress("Authorizing access (XSTS)", 2, AUTH_STEPS);
    let xsts = xsts_authorize(client, &xbl.token).await?;

    let xsts_token = xsts.token.ok_or(MinecraftAuthError::HashError)?;

    let uhs: &str = xsts
        .display_claims
        .as_ref()
        .and_then(|c| c.xui.first())
        .map(|x| x.uhs.as_str())
        .ok_or(MinecraftAuthError::HashError)?;

    on_progress("Requesting Minecraft token", 3, AUTH_STEPS);
    let minecraft_token = minecraft_login(client, uhs, &xsts_token).await?;
    on_progress("Verifying game ownership", 4, AUTH_STEPS);
    minecraft_entitlements(client, &minecraft_token.access_token).await?;
    let profile = minecraft_profile(client, &minecraft_token.access_token).await?;
    on_progress("Loading profile", AUTH_STEPS, AUTH_STEPS);

    Ok(MinecraftAccount {
        id: profile.id.unwrap_or_default(),
        username: profile.name,
        access_token: minecraft_token.access_token,
        refresh_token: msa.refresh_token,
        // The Minecraft token outlives the Microsoft one (24h vs 1h) keying off
        // it means the refresh token is only rotated when the game token lapses
        #[allow(clippy::cast_possible_wrap)]
        expires: Utc::now() + chrono::TimeDelta::seconds(minecraft_token.expires_in as i64),
        kind: AccountKind::Microsoft,
        signed_out: false,
    })
}

#[tracing::instrument(level = "debug", skip_all)]
async fn xbl_authenticate(
    client: &Client,
    rps_ticket: &str,
) -> Result<XblUserToken, MinecraftAuthError> {
    let res = auth_retry(|| {
        client
            .post("https://user.auth.xboxlive.com/user/authenticate")
            .header("Accept", "application/json")
            .header("x-xbl-contract-version", "1")
            .json(&json!({
                "Properties": {
                    "AuthMethod": "RPS",
                    "SiteName": "user.auth.xboxlive.com",
                    "RpsTicket": rps_ticket
                },
                "RelyingParty": "http://auth.xboxlive.com",
                "TokenType": "JWT"
            }))
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthError::RequestError {
        step: MinecraftAuthStep::XblAuthenticate,
        source,
    })?;

    let token: XboxTokenResponse =
        parse_json_response(res, MinecraftAuthStep::XblAuthenticate).await?;
    check_xbox_error(MinecraftAuthStep::XblAuthenticate, &token)?;

    Ok(XblUserToken {
        token: token.token.ok_or(MinecraftAuthError::DeserializeError {
            step: MinecraftAuthStep::XblAuthenticate,
            raw: String::new(),
            source: DeError::custom("missing Token"),
            status_code: reqwest::StatusCode::OK,
        })?,
    })
}

#[tracing::instrument(level = "debug", skip_all)]
async fn xsts_authorize(
    client: &Client,
    user_token: &str,
) -> Result<XboxTokenResponse, MinecraftAuthError> {
    let res = auth_retry(|| {
        client
            .post("https://xsts.auth.xboxlive.com/xsts/authorize")
            .header("Accept", "application/json")
            .header("x-xbl-contract-version", "1")
            .json(&json!({
                "Properties": {
                    "SandboxId": "RETAIL",
                    "UserTokens": [user_token]
                },
                "RelyingParty": "rp://api.minecraftservices.com/",
                "TokenType": "JWT"
            }))
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthError::RequestError {
        step: MinecraftAuthStep::XstsAuthorize,
        source,
    })?;

    let token: XboxTokenResponse =
        parse_json_response(res, MinecraftAuthStep::XstsAuthorize).await?;
    check_xbox_error(MinecraftAuthStep::XstsAuthorize, &token)?;
    Ok(token)
}

#[derive(Deserialize)]
struct MinecraftToken {
    access_token: String,
    expires_in: u64,
}

#[tracing::instrument(level = "debug", skip_all)]
async fn minecraft_login(
    client: &Client,
    uhs: &str,
    xsts_token: &str,
) -> Result<MinecraftToken, MinecraftAuthError> {
    let res = auth_retry(|| {
        client
            .post("https://api.minecraftservices.com/authentication/login_with_xbox")
            .header("Accept", "application/json")
            .json(&json!({
                "identityToken": format!("XBL3.0 x={uhs};{xsts_token}"),
            }))
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthError::RequestError {
        step: MinecraftAuthStep::MinecraftToken,
        source,
    })?;

    parse_json_response(res, MinecraftAuthStep::MinecraftToken).await
}

#[derive(Deserialize)]
struct MinecraftProfile {
    id: Option<Uuid>,
    name: String,
}

#[tracing::instrument(level = "debug", skip_all)]
async fn minecraft_profile(
    client: &Client,
    token: &str,
) -> Result<MinecraftProfile, MinecraftAuthError> {
    let res = auth_retry(|| {
        client
            .get("https://api.minecraftservices.com/minecraft/profile")
            .header("Accept", "application/json")
            .bearer_auth(token)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthError::RequestError {
        step: MinecraftAuthStep::MinecraftProfile,
        source,
    })?;

    parse_json_response(res, MinecraftAuthStep::MinecraftProfile).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftEntitlements {}

#[tracing::instrument(level = "debug", skip_all)]
async fn minecraft_entitlements(
    client: &Client,
    token: &str,
) -> Result<MinecraftEntitlements, MinecraftAuthError> {
    let res = auth_retry(|| {
        client
            .get("https://api.minecraftservices.com/entitlements/mcstore")
            .header("Accept", "application/json")
            .bearer_auth(token)
            .send()
    })
    .await
    .map_err(|source| MinecraftAuthError::RequestError {
        step: MinecraftAuthStep::MinecraftEntitlements,
        source,
    })?;

    parse_json_response(res, MinecraftAuthStep::MinecraftEntitlements).await
}

#[derive(Deserialize)]
struct OAuthErrorResponse {
    error: String,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct MsaTokenResponse {
    access_token: String,
    refresh_token: String,
}

struct XblUserToken {
    token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxTokenResponse {
    #[serde(default)]
    #[serde(rename = "XErr")]
    x_err: u64,
    #[serde(default)]
    #[serde(rename = "Message")]
    message: String,
    #[serde(rename = "Redirect", default)]
    redirect: Option<String>,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    display_claims: Option<DisplayClaims>,
}

#[derive(Debug, Deserialize)]
struct DisplayClaims {
    #[serde(default)]
    xui: Vec<XuiClaim>,
}

#[derive(Debug, Deserialize)]
struct XuiClaim {
    uhs: String,
}

fn check_xbox_error(
    step: MinecraftAuthStep,
    token: &XboxTokenResponse,
) -> Result<(), MinecraftAuthError> {
    if token.x_err == 0 {
        return Ok(());
    }

    let message = friendly_xbox_error(token.x_err)
        .map(String::from)
        .unwrap_or_else(|| {
            if token.message.is_empty() {
                format!("Xbox rejected sign-in (error {}).", token.x_err)
            } else {
                token.message.clone()
            }
        });

    Err(MinecraftAuthError::XboxError {
        step,
        error_code: token.x_err,
        message,
        redirect: token.redirect.clone(),
    })
}

async fn parse_json_response<T: for<'de> Deserialize<'de>>(
    res: reqwest::Response,
    step: MinecraftAuthStep,
) -> Result<T, MinecraftAuthError> {
    let status = res.status();
    let text = res
        .text()
        .await
        .map_err(|source| MinecraftAuthError::RequestError { step, source })?;

    parse_json_text(status, text, step)
}

fn parse_json_text<T: for<'de> Deserialize<'de>>(
    status: reqwest::StatusCode,
    text: String,
    step: MinecraftAuthStep,
) -> Result<T, MinecraftAuthError> {
    if !status.is_success() {
        tracing::error!(sentry = false, ?step, %status, body = %text, "MSA endpoint returned a non-success status");
    }

    serde_json::from_str(&text).map_err(|source| {
        if !status.is_success() {
            MinecraftAuthError::ServiceError {
                step,
                status_code: status,
            }
        } else {
            // The reply holds tokens, so none of it goes into an error that gets shown and logged
            MinecraftAuthError::DeserializeError {
                step,
                raw: String::new(),
                source,
                status_code: status,
            }
        }
    })
}

async fn auth_retry<F>(request_fn: impl Fn() -> F) -> Result<reqwest::Response, reqwest::Error>
where
    F: Future<Output = Result<reqwest::Response, reqwest::Error>>,
{
    const RETRY_COUNT: usize = 5;
    const RETRY_WAIT: Duration = Duration::from_millis(250);
    let mut resp = request_fn().await;

    for i in 0..RETRY_COUNT {
        match &resp {
            Ok(_) => break,
            Err(err) if (err.is_connect() || err.is_timeout()) && i < RETRY_COUNT - 1 => {
                tokio::time::sleep(RETRY_WAIT).await;
                resp = request_fn().await;
            }
            _ => break,
        }
    }

    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redirect(query: &str) -> String {
        format!("{REDIRECT_URI}?{query}")
    }

    #[test]
    fn the_sign_in_page_asks_for_a_code_bound_to_this_login() {
        let (login, pending) = begin_login();
        let url = Url::parse(&pending.auth_url).unwrap();
        let field = |name: &str| {
            url.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default()
        };

        assert_eq!(url.host_str(), Some("login.microsoftonline.com"));
        assert_eq!(field("client_id"), MICROSOFT_CLIENT_ID);
        assert_eq!(field("redirect_uri"), REDIRECT_URI);
        assert_eq!(field("state"), login.state);
        assert_eq!(field("code_challenge"), pkce_challenge(&pending.pkce_verifier));
        assert_eq!(field("code_challenge_method"), "S256");
        assert!(!pending.auth_url.contains(&pending.pkce_verifier));
    }

    #[test]
    fn a_code_is_only_taken_from_the_matching_login() {
        assert_eq!(
            authorization_code(&redirect("code=abc&state=mine"), "mine").unwrap(),
            "abc"
        );
        for query in ["code=abc&state=other", "code=abc", "state=mine", ""] {
            assert!(
                authorization_code(&redirect(query), "mine").is_err(),
                "{query} was accepted"
            );
        }
    }

    #[test]
    fn microsofts_own_reason_is_what_the_player_reads() {
        let url = redirect("error=server_error&error_description=Try+again+later&state=mine");
        let err = authorization_code(&url, "mine").unwrap_err();
        assert!(err.to_string().contains("Try again later"), "{err}");
    }

    #[test]
    fn a_reply_that_makes_no_sense_never_ends_up_in_the_error() {
        let reply = r#"{"access_token":"secret-value"}"#.to_string();
        let err = parse_json_text::<MsaTokenResponse>(
            reqwest::StatusCode::OK,
            reply,
            MinecraftAuthStep::AuthCodeExchange,
        )
        .err()
        .expect("the refresh token is missing");
        assert!(!err.to_string().contains("secret-value"), "{err}");
    }
}

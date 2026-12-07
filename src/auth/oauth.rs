use std::time::Duration;

use base64::Engine;
use oauth2::basic::{BasicErrorResponseType, BasicRevocationErrorResponse, BasicTokenIntrospectionResponse, BasicTokenType};
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, ExtraTokenFields,
    PkceCodeChallenge, RedirectUrl, RefreshToken, Scope, StandardErrorResponse,
    StandardRevocableToken, StandardTokenResponse, TokenResponse, TokenUrl,
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use super::provider::OAuthProvider;
use super::token_store::Tokens;

/// Extra fields returned by OIDC/OAuth token endpoints (such as Microsoft's `id_token`).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct OAuthExtraFields {
    #[serde(default)]
    id_token: Option<String>,
}

impl ExtraTokenFields for OAuthExtraFields {}

type OidcClient = oauth2::Client<
    StandardErrorResponse<BasicErrorResponseType>,
    StandardTokenResponse<OAuthExtraFields, BasicTokenType>,
    BasicTokenIntrospectionResponse,
    StandardRevocableToken,
    BasicRevocationErrorResponse,
    oauth2::EndpointSet,
    oauth2::EndpointNotSet,
    oauth2::EndpointNotSet,
    oauth2::EndpointNotSet,
    oauth2::EndpointSet,
>;

fn build_oauth_client(
    client_id: &str,
    client_secret: &str,
    provider: &OAuthProvider,
    tenant_id: Option<&str>,
    redirect_uri: Option<String>,
) -> Result<OidcClient, String> {
    let auth_url =
        AuthUrl::new(provider.auth_url_for_tenant(tenant_id)).map_err(|e| e.to_string())?;
    let token_url =
        TokenUrl::new(provider.token_url_for_tenant(tenant_id)).map_err(|e| e.to_string())?;

    let mut client = oauth2::Client::new(ClientId::new(client_id.to_string()))
        .set_auth_uri(auth_url)
        .set_token_uri(token_url);

    if !client_secret.trim().is_empty() {
        client = client.set_client_secret(ClientSecret::new(client_secret.trim().to_string()));
    }
    if let Some(uri) = redirect_uri {
        client = client.set_redirect_uri(RedirectUrl::new(uri).map_err(|e| e.to_string())?);
    }
    Ok(client)
}

/// Build a reqwest client with redirects disabled per `oauth2` v5 security guidance.
fn oauth_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

/// Run the full OAuth 2.0 Authorization Code flow with PKCE.
///
/// 1. Bind a temporary loopback TCP listener (`127.0.0.1:0`, or the host/port from `custom_redirect_uri`)
/// 2. Generate PKCE verifier/challenge and CSRF state
/// 3. Open the system browser to the authorization URL
/// 4. Loop until the real callback arrives (ignoring preconnect sockets & `/favicon.ico`)
/// 5. Verify CSRF state and exchange the code + verifier for tokens
pub async fn run_oauth_flow(
    client_id: &str,
    client_secret: &str,
    provider: &OAuthProvider,
    custom_redirect_uri: Option<&str>,
    tenant_id: Option<&str>,
    login_hint: Option<&str>,
    status_tx: &flume::Sender<super::AuthEvent>,
) -> Result<Tokens, String> {
    let client_id = client_id.trim();
    let client_secret = client_secret.trim();
    let missing_secret = provider.requires_client_secret()
        && (client_secret.is_empty() || client_secret.eq_ignore_ascii_case("YOUR_CLIENT_SECRET"));
    if client_id.is_empty() || client_id.eq_ignore_ascii_case("YOUR_CLIENT_ID") || missing_secret {
        return Err(match provider {
            OAuthProvider::Gmail => {
                "Google OAuth is not configured yet. Click \"Import Google OAuth JSON…\" in Settings first."
                    .into()
            }
            OAuthProvider::Microsoft => {
                "Microsoft OAuth requires an Application (Client) ID. Enter your Microsoft Client ID in Settings first."
                    .into()
            }
        });
    }

    // Bind loopback listener: either an explicit loopback redirect_uri (for "web" clients)
    // or an OS-assigned ephemeral port on 127.0.0.1 (standard for Desktop public clients).
    let (listener, redirect_uri) = if let Some(uri) = custom_redirect_uri {
        let parsed = Url::parse(uri).map_err(|e| format!("Invalid redirect_uri `{uri}`: {e}"))?;
        let host = parsed.host_str().unwrap_or("127.0.0.1");
        let port = parsed.port_or_known_default().unwrap_or(80);
        let bind_host = if host.eq_ignore_ascii_case("localhost") {
            "127.0.0.1"
        } else {
            host
        };
        let listener = TcpListener::bind((bind_host, port))
            .await
            .map_err(|e| format!("Failed to bind {bind_host}:{port}: {e}"))?;
        (listener, uri.to_string())
    } else {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("Failed to bind loopback listener: {e}"))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("Failed to get local address: {e}"))?;
        (listener, format!("http://127.0.0.1:{}", local_addr.port()))
    };

    let client = build_oauth_client(
        client_id,
        client_secret,
        provider,
        tenant_id,
        Some(redirect_uri),
    )?;

    // Generate PKCE challenge
    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();

    // Build authorization URL
    let mut auth_request = client.authorize_url(CsrfToken::new_random);

    for scope in provider.scopes() {
        auth_request = auth_request.add_scope(Scope::new(scope.to_string()));
    }

    match provider {
        OAuthProvider::Gmail => {
            // Request offline access for refresh token and always show account picker when switching
            auth_request = auth_request.add_extra_param("access_type", "offline");
            auth_request = auth_request.add_extra_param("prompt", "select_account consent");
        }
        OAuthProvider::Microsoft => {
            // Microsoft v2.0 uses `offline_access` scope for refresh tokens.
            auth_request = auth_request.add_extra_param("prompt", "select_account");
        }
    }

    if let Some(hint) = login_hint.map(str::trim).filter(|s| !s.is_empty() && s.contains('@') && !s.eq_ignore_ascii_case("you@example.com")) {
        auth_request = auth_request.add_extra_param("login_hint", hint);
    }

    let (auth_url, csrf_token) = auth_request.set_pkce_challenge(pkce_challenge).url();

    // Open browser
    let provider_name = provider.display_name();
    let _ = status_tx.send(super::AuthEvent::Status(format!(
        "Opening browser for {provider_name} sign-in…"
    )));

    if let Err(e) = crate::open_external(auth_url.as_str()) {
        return Err(format!("Failed to open browser automatically: {e}"));
    }

    // Wait for the callback (5-minute timeout)
    let _ = status_tx.send(super::AuthEvent::Status(
        "Waiting for sign-in confirmation in your browser…".into(),
    ));
    let auth_code = tokio::time::timeout(
        Duration::from_secs(300),
        accept_callback(&listener, csrf_token.secret()),
    )
    .await
    .map_err(|_| format!("Timed out waiting for {provider_name} sign-in (5 minutes)"))??;

    // Exchange code for tokens
    let _ = status_tx.send(super::AuthEvent::Status("Exchanging authorization code…".into()));

    let http_client = oauth_http_client()?;

    let token_result = client
        .exchange_code(AuthorizationCode::new(auth_code))
        .set_pkce_verifier(pkce_verifier)
        .request_async(&http_client)
        .await
        .map_err(|e| format!("Token exchange failed: {e}"))?;

    let access_token = token_result.access_token().secret().clone();
    let refresh_token = token_result.refresh_token().map(|t| t.secret().clone());
    let id_token = token_result.extra_fields().id_token.as_deref();

    // Determine the authenticated user's email
    let _ = status_tx.send(super::AuthEvent::Status("Fetching account info…".into()));
    let email = id_token
        .and_then(extract_email_from_jwt)
        .or(fetch_user_email(&http_client, provider, &access_token).await.ok());

    Ok(Tokens {
        access_token,
        refresh_token,
        email,
    })
}

/// Refresh an expired OAuth 2.0 access token using a saved refresh token.
pub async fn refresh_access_token(
    client_id: &str,
    client_secret: &str,
    provider: &OAuthProvider,
    refresh_token: &str,
    existing_email: Option<String>,
) -> Result<Tokens, String> {
    refresh_access_token_with_tenant(
        client_id,
        client_secret,
        provider,
        None,
        refresh_token,
        existing_email,
    )
    .await
}

/// Refresh an expired OAuth 2.0 access token with an optional tenant override (for Microsoft 365).
pub async fn refresh_access_token_with_tenant(
    client_id: &str,
    client_secret: &str,
    provider: &OAuthProvider,
    tenant_id: Option<&str>,
    refresh_token: &str,
    existing_email: Option<String>,
) -> Result<Tokens, String> {
    let client = build_oauth_client(client_id.trim(), client_secret.trim(), provider, tenant_id, None)?;

    let http_client = oauth_http_client()?;
    let refresh_tok = RefreshToken::new(refresh_token.to_string());
    let mut refresh_req = client.exchange_refresh_token(&refresh_tok);
    if matches!(provider, OAuthProvider::Microsoft) {
        for scope in provider.scopes() {
            refresh_req = refresh_req.add_scope(Scope::new(scope.to_string()));
        }
    }
    let token_result = refresh_req
        .request_async(&http_client)
        .await
        .map_err(|e| format!("Token refresh failed: {e}"))?;

    let access_token = token_result.access_token().secret().clone();
    let new_refresh = token_result
        .refresh_token()
        .map(|t| t.secret().clone())
        .or_else(|| Some(refresh_token.to_string()));
    let id_token = token_result.extra_fields().id_token.as_deref();

    let email = match existing_email {
        Some(e) if !e.trim().is_empty() && e != "you@example.com" => Some(e),
        _ => id_token
            .and_then(extract_email_from_jwt)
            .or(fetch_user_email(&http_client, provider, &access_token).await.ok()),
    };

    Ok(Tokens {
        access_token,
        refresh_token: new_refresh,
        email,
    })
}

/// Extract an email address from an OIDC `id_token` JWT payload (`preferred_username`, `email`, or `upn`).
pub fn extract_email_from_jwt(jwt: &str) -> Option<String> {
    let payload_b64 = jwt.split('.').nth(1)?;
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload_b64)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload_b64))
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    for key in ["preferred_username", "email", "upn"] {
        if let Some(val) = json.get(key).and_then(|v| v.as_str()) {
            let trimmed = val.trim();
            if trimmed.contains('@') {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// Fetch the authenticated user's email from the provider's userinfo endpoint.
async fn fetch_user_email(
    client: &reqwest::Client,
    provider: &OAuthProvider,
    access_token: &str,
) -> Result<String, String> {
    let url = match provider {
        OAuthProvider::Gmail => "https://www.googleapis.com/oauth2/v2/userinfo",
        OAuthProvider::Microsoft => "https://graph.microsoft.com/oidc/userinfo",
    };

    let resp = client
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| format!("userinfo request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("userinfo HTTP {}", resp.status()));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("userinfo parse failed: {e}"))?;

    for key in ["email", "preferred_username", "upn"] {
        if let Some(val) = json.get(key).and_then(|v| v.as_str()) {
            if val.contains('@') {
                return Ok(val.to_string());
            }
        }
    }
    Err("no email in userinfo response".into())
}

/// Loop accepting HTTP connections on the loopback listener until the real OAuth redirect
/// arrives, safely ignoring speculative browser preconnects and `/favicon.ico` requests.
async fn accept_callback(listener: &TcpListener, expected_state: &str) -> Result<String, String> {
    loop {
        let (mut stream, _addr) = listener
            .accept()
            .await
            .map_err(|e| format!("Failed to accept connection: {e}"))?;

        let mut buf = vec![0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => continue, // Ignore empty/idle browser preconnect sockets
        };

        let request = String::from_utf8_lossy(&buf[..n]);
        let request_line = request.lines().next().unwrap_or("");
        let path = request_line.split_whitespace().nth(1).unwrap_or("/");

        // Ignore favicon or other unrelated browser probe requests
        if path.starts_with("/favicon") || path.starts_with("/robots") {
            send_not_found(&mut stream).await;
            continue;
        }

        let full_url = format!("http://127.0.0.1{path}");
        let parsed = match Url::parse(&full_url) {
            Ok(u) => u,
            Err(_) => {
                send_not_found(&mut stream).await;
                continue;
            }
        };

        // Check for OAuth error query param
        if let Some((_, err)) = parsed.query_pairs().find(|(k, _)| k == "error") {
            let description = parsed
                .query_pairs()
                .find(|(k, _)| k == "error_description")
                .map(|(_, v)| v.to_string())
                .unwrap_or_default();
            send_response(
                &mut stream,
                "Sign-in failed",
                "Authentication was cancelled or denied. You can close this tab and return to Zem.",
            )
            .await;
            return Err(if description.is_empty() {
                format!("OAuth error: {err}")
            } else {
                format!("OAuth error: {err} — {description}")
            });
        }

        // Only handle requests that actually carry an OAuth `code`
        let Some(code) = parsed
            .query_pairs()
            .find(|(k, _)| k == "code")
            .map(|(_, v)| v.to_string())
        else {
            send_not_found(&mut stream).await;
            continue;
        };

        // Validate CSRF state
        let returned_state = parsed
            .query_pairs()
            .find(|(k, _)| k == "state")
            .map(|(_, v)| v.to_string());
        if returned_state.as_deref() != Some(expected_state) {
            send_response(
                &mut stream,
                "Security check failed",
                "OAuth state mismatch. Please close this tab and try signing in again from Zem.",
            )
            .await;
            return Err("OAuth CSRF state mismatch".into());
        }

        send_response(
            &mut stream,
            "Signed in to Zem",
            "Authentication succeeded. You can close this browser tab and return to Zem.",
        )
        .await;

        return Ok(code);
    }
}

async fn send_not_found(stream: &mut tokio::net::TcpStream) {
    let response = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;
}

/// Send a clean Graphite-styled HTML confirmation page and close the connection.
async fn send_response(stream: &mut tokio::net::TcpStream, title: &str, message: &str) {
    let body = format!(
        "<!DOCTYPE html>\
        <html><head><meta charset=\"utf-8\"><title>Zem — {title}</title>\
        <style>body{{font-family:system-ui,-apple-system,sans-serif;background:#0a0c10;color:#eceef2;\
        display:flex;align-items:center;justify-content:center;height:100vh;margin:0}}\
        .card{{background:#121317;border:1px solid #23262e;border-radius:10px;padding:28px 32px;max-width:420px;text-align:center}}\
        h1{{font-size:18px;margin:0 0 10px;color:#eceef2}}\
        p{{font-size:13px;line-height:1.5;margin:0;color:#adb4c2}}\
        </style></head>\
        <body><div class=\"card\"><h1>{title}</h1><p>{message}</p></div></body></html>"
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;
}

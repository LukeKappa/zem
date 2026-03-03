use oauth2::basic::BasicClient;
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, PkceCodeChallenge,
    RedirectUrl, Scope, TokenResponse, TokenUrl,
};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use url::Url;

use super::provider::OAuthProvider;
use super::token_store::Tokens;

/// Run the full OAuth 2.0 Authorization Code flow with PKCE.
///
/// 1. Bind a temporary loopback TCP listener (OS-assigned port)
/// 2. Generate PKCE verifier/challenge
/// 3. Open browser to the authorization URL
/// 4. Capture the redirect callback and extract the `code`
/// 5. Exchange code + verifier for tokens
pub async fn run_oauth_flow(
    client_id: &str,
    client_secret: &str,
    provider: &OAuthProvider,
    status_tx: &flume::Sender<super::AuthEvent>,
) -> Result<Tokens, String> {
    // Bind loopback listener (port 0 = OS assigns a free port)
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind loopback listener: {e}"))?;

    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("Failed to get local address: {e}"))?;

    let redirect_uri = format!("http://127.0.0.1:{}", local_addr.port());

    // Build the OAuth2 client
    let client = BasicClient::new(ClientId::new(client_id.to_string()))
        .set_client_secret(ClientSecret::new(client_secret.to_string()))
        .set_auth_uri(AuthUrl::new(provider.auth_url().to_string()).map_err(|e| e.to_string())?)
        .set_token_uri(
            TokenUrl::new(provider.token_url().to_string()).map_err(|e| e.to_string())?,
        )
        .set_redirect_uri(
            RedirectUrl::new(redirect_uri.clone()).map_err(|e| e.to_string())?,
        );

    // Generate PKCE challenge
    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();

    // Build authorization URL
    let mut auth_request = client.authorize_url(CsrfToken::new_random);

    for scope in provider.scopes() {
        auth_request = auth_request.add_scope(Scope::new(scope.to_string()));
    }

    // Request offline access for refresh token
    auth_request = auth_request.add_extra_param("access_type", "offline");
    auth_request = auth_request.add_extra_param("prompt", "consent");

    let (auth_url, _csrf_token) = auth_request
        .set_pkce_challenge(pkce_challenge)
        .url();

    // Open browser
    let _ = status_tx.send(super::AuthEvent::Status("opening browser…".into()));

    if let Err(e) = open::that(auth_url.as_str()) {
        eprintln!("Warning: Failed to open browser automatically: {}", e);
        eprintln!("Please open this URL manually: {}", auth_url.as_str());
    }

    // Wait for the callback
    let _ = status_tx.send(super::AuthEvent::Status("waiting for browser…".into()));
    let auth_code = accept_callback(&listener).await?;

    // Exchange code for tokens
    let _ = status_tx.send(super::AuthEvent::Status("exchanging token…".into()));

    let http_client = reqwest::Client::builder()
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let token_result = client
        .exchange_code(AuthorizationCode::new(auth_code))
        .set_pkce_verifier(pkce_verifier)
        .request_async(&http_client)
        .await
        .map_err(|e| format!("Token exchange failed: {e}"))?;

    let access_token = token_result.access_token().secret().clone();
    let refresh_token = token_result.refresh_token().map(|t| t.secret().clone());

    // Fetch the user's email from Google's userinfo endpoint
    let _ = status_tx.send(super::AuthEvent::Status("fetching account info…".into()));
    let email = fetch_user_email(&http_client, &access_token).await.ok();

    Ok(Tokens {
        access_token,
        refresh_token,
        email,
    })
}

/// Fetch the authenticated user's email from Google's userinfo endpoint.
async fn fetch_user_email(client: &reqwest::Client, access_token: &str) -> Result<String, String> {
    let resp = client
        .get("https://www.googleapis.com/oauth2/v2/userinfo")
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| format!("userinfo request failed: {e}"))?;

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("userinfo parse failed: {e}"))?;

    json.get("email")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "no email in userinfo response".into())
}

/// Accept a single HTTP GET callback on the loopback listener,
/// extract the `code` query parameter, and return an HTML response.
async fn accept_callback(listener: &TcpListener) -> Result<String, String> {
    let (mut stream, _addr) = listener
        .accept()
        .await
        .map_err(|e| format!("Failed to accept connection: {e}"))?;

    // Read the HTTP request
    let mut buf = vec![0u8; 4096];
    let n = stream
        .read(&mut buf)
        .await
        .map_err(|e| format!("Failed to read request: {e}"))?;

    let request = String::from_utf8_lossy(&buf[..n]);

    // Parse the request line to extract the path
    let request_line = request.lines().next().unwrap_or("");
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/");

    // Parse query parameters from the path
    let full_url = format!("http://localhost{path}");
    let parsed = Url::parse(&full_url).map_err(|e| format!("URL parse error: {e}"))?;

    // Check for error
    if let Some(error) = parsed.query_pairs().find(|(k, _)| k == "error") {
        let description = parsed
            .query_pairs()
            .find(|(k, _)| k == "error_description")
            .map(|(_, v)| v.to_string())
            .unwrap_or_default();
        send_response(
            &mut stream,
            "Authentication failed. You can close this tab.",
        )
        .await;
        return Err(format!("OAuth error: {} — {}", error.1, description));
    }

    // Extract the code
    let code = parsed
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.to_string())
        .ok_or_else(|| "No authorization code in callback".to_string())?;

    send_response(
        &mut stream,
        "Authenticated — you can close this tab.",
    )
    .await;

    Ok(code)
}

/// Send a minimal HTML response and close the connection.
async fn send_response(stream: &mut tokio::net::TcpStream, message: &str) {
    let body = format!(
        "<!DOCTYPE html>\
        <html><head><title>Zem</title>\
        <style>body{{font-family:Inter,sans-serif;background:#101010;color:#fff;\
        display:flex;align-items:center;justify-content:center;height:100vh;margin:0}}\
        </style></head>\
        <body><p>{message}</p></body></html>"
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    use tokio::io::AsyncWriteExt;
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;
}

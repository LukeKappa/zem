use std::sync::Arc;

use email::account::config::{passwd::PasswordConfig, AccountConfig as LibAccountConfig};
use email::account::config::oauth2::{OAuth2Config, OAuth2Method};
use email::backend::{Backend, BackendBuilder};
use email::imap::config::{ImapAuthConfig, ImapConfig as LibImapConfig};
use email::imap::ImapContextBuilder;
use email::smtp::config::{SmtpAuthConfig, SmtpConfig as LibSmtpConfig};
use email::smtp::{SmtpContextBuilder, SmtpContextSync};
use email::tls::{Encryption, Tls};
use secret::Secret;

use crate::auth::token_store::Tokens;
use crate::config::{Config, EncryptionMode};

use super::types::BackendEvent;

/// Maps our config EncryptionMode to the email-lib Encryption enum.
pub fn map_encryption(mode: &EncryptionMode) -> Option<Encryption> {
    match mode {
        EncryptionMode::Tls => Some(Encryption::Tls(Tls::default())),
        EncryptionMode::Starttls => Some(Encryption::StartTls(Tls::default())),
        EncryptionMode::None => Some(Encryption::None),
    }
}

/// Build the email-lib AccountConfig from our application config.
pub fn build_account_config(config: &Config) -> Arc<LibAccountConfig> {
    let mut lib_account = LibAccountConfig::default();
    lib_account.name = config.account.name.clone();
    lib_account.email = config.account.email.clone();
    Arc::new(lib_account)
}

/// Determine the IMAP auth config — OAuth if tokens provided, otherwise keyring password or password_command.
/// Takes pre-loaded tokens to avoid calling keyring inside an async runtime.
fn build_imap_auth(config: &Config, login: &str, tokens: Option<&Tokens>) -> ImapAuthConfig {
    if let (Some(oauth_cfg), Some(tokens)) = (
        config.oauth.as_ref().filter(|o| o.is_configured()),
        tokens,
    ) {
        let client_secret = (!oauth_cfg.client_secret.trim().is_empty())
            .then(|| Secret::new_raw(oauth_cfg.client_secret.clone()));
        return ImapAuthConfig::OAuth2(OAuth2Config {
            method: OAuth2Method::XOAuth2,
            client_id: oauth_cfg.client_id.clone(),
            client_secret,
            auth_url: oauth_cfg.auth_url(),
            token_url: oauth_cfg.token_url(),
            access_token: Secret::new_raw(tokens.access_token.clone()),
            refresh_token: Secret::new_raw(
                tokens.refresh_token.clone().unwrap_or_default(),
            ),
            pkce: true,
            ..Default::default()
        });
    }

    if let Some(pw) = crate::auth::token_store::load_password(login)
        .or_else(|| crate::auth::token_store::load_password(&config.account.email))
    {
        return ImapAuthConfig::Password(PasswordConfig(Secret::new_raw(pw)));
    }

    // Fallback to password_command
    let cmd = config
        .imap
        .password_command
        .clone()
        .unwrap_or_else(|| "echo 'no password configured'".into());
    ImapAuthConfig::Password(PasswordConfig(Secret::new_command(cmd)))
}

/// Determine the SMTP auth config — OAuth if tokens provided, otherwise keyring password or password_command.
/// Takes pre-loaded tokens to avoid calling keyring inside an async runtime.
fn build_smtp_auth(
    config: &Config,
    login: &str,
    smtp_password_cmd: &Option<String>,
    tokens: Option<&Tokens>,
) -> SmtpAuthConfig {
    if let (Some(oauth_cfg), Some(tokens)) = (
        config.oauth.as_ref().filter(|o| o.is_configured()),
        tokens,
    ) {
        let client_secret = (!oauth_cfg.client_secret.trim().is_empty())
            .then(|| Secret::new_raw(oauth_cfg.client_secret.clone()));
        return SmtpAuthConfig::OAuth2(OAuth2Config {
            method: OAuth2Method::XOAuth2,
            client_id: oauth_cfg.client_id.clone(),
            client_secret,
            auth_url: oauth_cfg.auth_url(),
            token_url: oauth_cfg.token_url(),
            access_token: Secret::new_raw(tokens.access_token.clone()),
            refresh_token: Secret::new_raw(
                tokens.refresh_token.clone().unwrap_or_default(),
            ),
            pkce: true,
            ..Default::default()
        });
    }

    if let Some(pw) = crate::auth::token_store::load_password(login)
        .or_else(|| crate::auth::token_store::load_password(&config.account.email))
    {
        return SmtpAuthConfig::Password(PasswordConfig(Secret::new_raw(pw)));
    }

    // Fallback to password_command
    let cmd = smtp_password_cmd
        .clone()
        .unwrap_or_else(|| "echo 'no password configured'".into());
    SmtpAuthConfig::Password(PasswordConfig(Secret::new_command(cmd)))
}

/// Build the IMAP config and context builder.
/// `tokens` should be pre-loaded BEFORE entering the async runtime.
pub fn build_imap_context(
    config: &Config,
    account_config: Arc<LibAccountConfig>,
    tokens: Option<&Tokens>,
) -> (ImapContextBuilder, Arc<LibAccountConfig>) {
    // Use OAuth email for login if OAuth is active and tokens carry an email, otherwise config login
    let login = if config.has_valid_oauth() {
        tokens
            .and_then(|t| t.email.clone())
            .unwrap_or_else(|| config.imap.login.clone())
    } else {
        config.imap.login.clone()
    };

    let imap_config = Arc::new(LibImapConfig {
        host: config.imap.host.clone(),
        port: config.imap.port,
        encryption: map_encryption(&config.imap.encryption),
        login: login.clone(),
        auth: build_imap_auth(config, &login, tokens),
        ..Default::default()
    });

    let imap_ctx = ImapContextBuilder::new(account_config.clone(), imap_config)
        .with_pool_size(3);
    (imap_ctx, account_config)
}

/// Optionally build the SMTP backend from the application config.
/// `tokens` should be pre-loaded BEFORE entering the async runtime.
pub async fn build_smtp_backend(
    config: &Config,
    account_config: Arc<LibAccountConfig>,
    event_tx: &flume::Sender<BackendEvent>,
    tokens: Option<&Tokens>,
) -> Option<Backend<SmtpContextSync>> {
    let smtp_cfg = config.smtp.as_ref()?;

    // Use OAuth email for login if OAuth is active, otherwise config login
    let login = if config.has_valid_oauth() {
        tokens
            .and_then(|t| t.email.clone())
            .unwrap_or_else(|| smtp_cfg.login.clone())
    } else {
        smtp_cfg.login.clone()
    };

    let smtp_config = Arc::new(LibSmtpConfig {
        host: smtp_cfg.host.clone(),
        port: smtp_cfg.port,
        encryption: map_encryption(&smtp_cfg.encryption),
        login: login.clone(),
        auth: build_smtp_auth(config, &login, &smtp_cfg.password_command, tokens),
        ..Default::default()
    });

    let smtp_ctx = SmtpContextBuilder::new(account_config.clone(), smtp_config);
    match BackendBuilder::new(account_config.clone(), smtp_ctx).build().await {
        Ok(b) => Some(b),
        Err(first_err) => {
            // `email-lib` SMTP does not auto-refresh expired OAuth2 access tokens on 535,
            // so refresh once via our OAuth helper and retry if a refresh_token is available.
            if let (Some(oauth_cfg), Some(tok)) = (
                config.oauth.as_ref().filter(|o| o.is_configured()),
                tokens,
            ) {
                if let Some(refresh_tok) = tok.refresh_token.as_deref().filter(|s| !s.is_empty()) {
                    if let Ok(refreshed) = crate::auth::oauth::refresh_access_token_with_tenant(
                        &oauth_cfg.client_id,
                        &oauth_cfg.client_secret,
                        &oauth_cfg.provider,
                        oauth_cfg.tenant_id.as_deref(),
                        refresh_tok,
                        tok.email.clone().or_else(|| Some(login.clone())),
                    )
                    .await
                    {
                        let save_email = refreshed.email.clone().unwrap_or_else(|| login.clone());
                        let save_copy = refreshed.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = crate::auth::token_store::save_tokens(&save_email, &save_copy);
                        })
                        .await;

                        let retry_login = refreshed.email.clone().unwrap_or(login);
                        let retry_cfg = Arc::new(LibSmtpConfig {
                            host: smtp_cfg.host.clone(),
                            port: smtp_cfg.port,
                            encryption: map_encryption(&smtp_cfg.encryption),
                            login: retry_login.clone(),
                            auth: build_smtp_auth(config, &retry_login, &smtp_cfg.password_command, Some(&refreshed)),
                            ..Default::default()
                        });
                        let retry_ctx = SmtpContextBuilder::new(account_config.clone(), retry_cfg);
                        match BackendBuilder::new(account_config, retry_ctx).build().await {
                            Ok(b) => return Some(b),
                            Err(retry_err) => {
                                let _ = event_tx.send(BackendEvent::Error(format!(
                                    "SMTP connect failed (sending disabled): {retry_err:?}"
                                )));
                                return None;
                            }
                        }
                    }
                }
            }

            let _ = event_tx.send(BackendEvent::Error(format!(
                "SMTP connect failed (sending disabled): {first_err:?}"
            )));
            None
        }
    }
}

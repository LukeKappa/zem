use std::path::PathBuf;

use serde::{Deserialize, Serialize};

const SERVICE: &str = "zem-oauth";

/// Execute a synchronous OS keyring operation safely even when called from inside
/// a Tokio runtime (including `spawn_blocking` threads).
///
/// On Linux, `keyring` uses `secret-service` / `zbus::blocking`, which internally calls
/// `block_on` and panics with "Cannot start a runtime from within a runtime" if a Tokio
/// runtime handle is active on the current thread. Spawning a plain OS thread detaches
/// from Tokio's thread-local runtime context.
fn run_keyring_op<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::spawn(f).join().ok()
    } else {
        Some(f())
    }
}

/// Saved OAuth tokens.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// The email address discovered from the OAuth provider (userinfo).
    pub email: Option<String>,
}

fn fallback_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("zem")
        .join("oauth_tokens.json")
}

fn save_fallback(tokens: &Tokens) -> Result<(), String> {
    let path = fallback_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create token dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(tokens).map_err(|e| format!("serialize tokens: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("write token file: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }

    Ok(())
}

fn load_fallback() -> Option<Tokens> {
    let raw = std::fs::read_to_string(fallback_path()).ok()?;
    serde_json::from_str::<Tokens>(&raw).ok()
}

fn clear_fallback() {
    let _ = std::fs::remove_file(fallback_path());
}

/// Save tokens to the OS keyring, with a persistent local fallback file if the keyring
/// is unavailable or rejects long OAuth tokens (e.g., Windows Credential Manager limits).
pub fn save_tokens(email: &str, tokens: &Tokens) -> Result<(), String> {
    let mut normalized = tokens.clone();
    if normalized.email.is_none() {
        normalized.email = Some(email.to_string());
    }

    let fallback_res = save_fallback(&normalized);
    let keyring_res = save_to_keyring(email, &normalized);
    if keyring_res.is_err() {
        // Clean up any partial/stale keyring entries so they cannot shadow `oauth_tokens.json`.
        clear_keyring_entries(email);
    }

    if keyring_res.is_ok() || fallback_res.is_ok() {
        Ok(())
    } else {
        Err(fallback_res.unwrap_err())
    }
}

fn clear_keyring_entries(email: &str) {
    let email = email.to_string();
    let _ = run_keyring_op(move || {
        if let Ok(entry) = keyring::Entry::new(&format!("{SERVICE}-access"), &email) {
            let _ = entry.delete_credential();
        }
        if let Ok(entry) = keyring::Entry::new(&format!("{SERVICE}-refresh"), &email) {
            let _ = entry.delete_credential();
        }
        if let Ok(entry) = keyring::Entry::new(&format!("{SERVICE}-email"), "default") {
            let _ = entry.delete_credential();
        }
    });
}

fn save_to_keyring(email: &str, tokens: &Tokens) -> Result<(), String> {
    let email = email.to_string();
    let tokens = tokens.clone();
    run_keyring_op(move || {
        let email_entry = keyring::Entry::new(&format!("{SERVICE}-email"), "default")
            .map_err(|e| format!("keyring entry error: {e}"))?;
        email_entry
            .set_password(&email)
            .map_err(|e| format!("keyring set email: {e}"))?;

        let access_entry = keyring::Entry::new(&format!("{SERVICE}-access"), &email)
            .map_err(|e| format!("keyring entry error: {e}"))?;
        access_entry
            .set_password(&tokens.access_token)
            .map_err(|e| format!("keyring set access_token: {e}"))?;

        if let Some(ref refresh) = tokens.refresh_token {
            let refresh_entry = keyring::Entry::new(&format!("{SERVICE}-refresh"), &email)
                .map_err(|e| format!("keyring entry error: {e}"))?;
            refresh_entry
                .set_password(refresh)
                .map_err(|e| format!("keyring set refresh_token: {e}"))?;
        }

        Ok(())
    })
    .unwrap_or_else(|| Err("keyring helper thread failed".into()))
}

/// Load the stored account email (the email discovered via OAuth).
pub fn load_stored_email() -> Option<String> {
    let from_keyring = run_keyring_op(|| {
        let entry = keyring::Entry::new(&format!("{SERVICE}-email"), "default").ok()?;
        let email = entry.get_password().ok()?;
        (!email.trim().is_empty()).then_some(email)
    })
    .flatten();
    if from_keyring.is_some() {
        return from_keyring;
    }
    load_fallback().and_then(|t| t.email)
}

/// Load tokens from the OS keyring (or fallback store) for the given email.
pub fn load_tokens(email: &str) -> Option<Tokens> {
    if email.trim().is_empty() {
        return None;
    }

    let email_owned = email.to_string();
    let keyring_tokens = run_keyring_op(move || {
        let access_entry = keyring::Entry::new(&format!("{SERVICE}-access"), &email_owned).ok()?;
        let access_token = access_entry.get_password().ok()?;
        if access_token.trim().is_empty() {
            return None;
        }
        let refresh_token = keyring::Entry::new(&format!("{SERVICE}-refresh"), &email_owned)
            .ok()
            .and_then(|e| e.get_password().ok());
        Some((access_token, refresh_token))
    })
    .flatten();

    if let Some((access_token, keyring_refresh)) = keyring_tokens {
        let refresh_token = keyring_refresh.or_else(|| {
            load_fallback()
                .filter(|t| {
                    t.email
                        .as_deref()
                        .map(|e| e.eq_ignore_ascii_case(email))
                        .unwrap_or(false)
                })
                .and_then(|t| t.refresh_token)
        });

        return Some(Tokens {
            access_token,
            refresh_token,
            email: Some(email.to_string()),
        });
    }

    load_fallback().filter(|t| {
        t.email
            .as_deref()
            .map(|e| e.eq_ignore_ascii_case(email) || email == "you@example.com")
            .unwrap_or(true)
    })
}

/// Delete tokens from both the OS keyring and the local fallback file.
pub fn clear_tokens(email: &str) {
    clear_keyring_entries(email);
    clear_fallback();
}

const PASSWORD_SERVICE: &str = "zem-mail-password";

/// Store an IMAP/SMTP app password in the OS keyring.
pub fn save_password(email: &str, password: &str) -> Result<(), String> {
    if email.trim().is_empty() || password.is_empty() {
        return Err("Email and password must not be empty".into());
    }
    let trimmed = email.trim().to_string();
    let pw = password.to_string();
    run_keyring_op(move || {
        let entry = keyring::Entry::new(PASSWORD_SERVICE, &trimmed)
            .map_err(|e| format!("keyring entry error: {e}"))?;
        entry
            .set_password(&pw)
            .map_err(|e| format!("keyring set password: {e}"))
    })
    .unwrap_or_else(|| Err("keyring helper thread failed".into()))
}

/// Load a stored IMAP/SMTP app password from the OS keyring.
pub fn load_password(email: &str) -> Option<String> {
    let trimmed = email.trim();
    if trimmed.is_empty() {
        return None;
    }
    let trimmed = trimmed.to_string();
    run_keyring_op(move || {
        keyring::Entry::new(PASSWORD_SERVICE, &trimmed)
            .ok()
            .and_then(|e| e.get_password().ok())
            .filter(|p| !p.is_empty())
    })
    .flatten()
}

/// Delete a stored IMAP/SMTP app password from the OS keyring.
pub fn clear_password(email: &str) {
    let trimmed = email.trim();
    if trimmed.is_empty() {
        return;
    }
    let trimmed = trimmed.to_string();
    let _ = run_keyring_op(move || {
        if let Ok(entry) = keyring::Entry::new(PASSWORD_SERVICE, &trimmed) {
            let _ = entry.delete_credential();
        }
    });
}

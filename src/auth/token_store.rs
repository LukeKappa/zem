const SERVICE: &str = "zem-oauth";

/// Saved OAuth tokens.
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// The email address discovered from the OAuth provider (userinfo).
    pub email: Option<String>,
}

/// Save tokens to the OS keyring, keyed by email.
/// Also stores the email itself so we can retrieve it on next startup.
pub fn save_tokens(email: &str, tokens: &Tokens) -> Result<(), String> {
    // Save the account email so we know which account is logged in
    let email_entry = keyring::Entry::new(&format!("{SERVICE}-email"), "default")
        .map_err(|e| format!("keyring entry error: {e}"))?;
    email_entry
        .set_password(email)
        .map_err(|e| format!("keyring set email: {e}"))?;

    let access_entry = keyring::Entry::new(&format!("{SERVICE}-access"), email)
        .map_err(|e| format!("keyring entry error: {e}"))?;
    access_entry
        .set_password(&tokens.access_token)
        .map_err(|e| format!("keyring set access_token: {e}"))?;

    if let Some(ref refresh) = tokens.refresh_token {
        let refresh_entry = keyring::Entry::new(&format!("{SERVICE}-refresh"), email)
            .map_err(|e| format!("keyring entry error: {e}"))?;
        refresh_entry
            .set_password(refresh)
            .map_err(|e| format!("keyring set refresh_token: {e}"))?;
    }

    Ok(())
}

/// Load the stored account email (the email we discovered via OAuth).
pub fn load_stored_email() -> Option<String> {
    let entry = keyring::Entry::new(&format!("{SERVICE}-email"), "default").ok()?;
    entry.get_password().ok()
}

/// Load tokens from the OS keyring for the given email.
pub fn load_tokens(email: &str) -> Option<Tokens> {
    let access_entry = keyring::Entry::new(&format!("{SERVICE}-access"), email).ok()?;
    let access_token = access_entry.get_password().ok()?;

    let refresh_token = keyring::Entry::new(&format!("{SERVICE}-refresh"), email)
        .ok()
        .and_then(|e| e.get_password().ok());

    Some(Tokens {
        access_token,
        refresh_token,
        email: Some(email.to_string()),
    })
}

/// Delete tokens from the OS keyring.
pub fn clear_tokens(email: &str) {
    if let Ok(entry) = keyring::Entry::new(&format!("{SERVICE}-access"), email) {
        let _ = entry.delete_credential();
    }
    if let Ok(entry) = keyring::Entry::new(&format!("{SERVICE}-refresh"), email) {
        let _ = entry.delete_credential();
    }
    if let Ok(entry) = keyring::Entry::new(&format!("{SERVICE}-email"), "default") {
        let _ = entry.delete_credential();
    }
}

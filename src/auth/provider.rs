use serde::{Deserialize, Serialize};

/// Supported OAuth providers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OAuthProvider {
    Gmail,
}

impl OAuthProvider {
    pub fn auth_url(&self) -> &str {
        match self {
            Self::Gmail => "https://accounts.google.com/o/oauth2/auth",
        }
    }

    pub fn token_url(&self) -> &str {
        match self {
            Self::Gmail => "https://oauth2.googleapis.com/token",
        }
    }

    /// OAuth scopes needed for IMAP + SMTP access.
    pub fn scopes(&self) -> Vec<&str> {
        match self {
            Self::Gmail => vec![
                "https://mail.google.com/",
                "https://www.googleapis.com/auth/gmail.send",
                "https://www.googleapis.com/auth/userinfo.email",
            ],
        }
    }
}

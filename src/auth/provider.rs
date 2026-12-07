use serde::{Deserialize, Serialize};

/// Supported OAuth providers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OAuthProvider {
    Gmail,
    #[serde(alias = "outlook", alias = "office365", alias = "microsoft365")]
    Microsoft,
}

impl OAuthProvider {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Gmail => "Google",
            Self::Microsoft => "Microsoft 365",
        }
    }

    /// Google Desktop OAuth clients require a client_secret; Microsoft Entra ID
    /// public-client PKCE desktop apps do not (and must omit it if unset).
    pub fn requires_client_secret(&self) -> bool {
        match self {
            Self::Gmail => true,
            Self::Microsoft => false,
        }
    }

    pub fn auth_url(&self) -> &str {
        match self {
            Self::Gmail => "https://accounts.google.com/o/oauth2/auth",
            Self::Microsoft => "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        }
    }

    pub fn token_url(&self) -> &str {
        match self {
            Self::Gmail => "https://oauth2.googleapis.com/token",
            Self::Microsoft => "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        }
    }

    pub fn auth_url_for_tenant(&self, tenant: Option<&str>) -> String {
        match self {
            Self::Gmail => self.auth_url().to_string(),
            Self::Microsoft => {
                let t = tenant
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("common");
                format!("https://login.microsoftonline.com/{t}/oauth2/v2.0/authorize")
            }
        }
    }

    pub fn token_url_for_tenant(&self, tenant: Option<&str>) -> String {
        match self {
            Self::Gmail => self.token_url().to_string(),
            Self::Microsoft => {
                let t = tenant
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("common");
                format!("https://login.microsoftonline.com/{t}/oauth2/v2.0/token")
            }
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
            Self::Microsoft => vec![
                "https://outlook.office.com/IMAP.AccessAsUser.All",
                "https://outlook.office.com/SMTP.Send",
                "offline_access",
                "openid",
                "email",
                "profile",
            ],
        }
    }
}

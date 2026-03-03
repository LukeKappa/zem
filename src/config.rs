use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::auth::provider::OAuthProvider;

/// Top-level configuration for Zem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub account: AccountSection,
    pub imap: ImapSection,
    pub smtp: Option<SmtpSection>,
    pub oauth: Option<OAuthSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSection {
    pub name: String,
    pub email: String,
    /// Folder aliases: mapping logical names (e.g. "archive") to IMAP folder names.
    #[serde(default)]
    pub folder_aliases: std::collections::HashMap<String, String>,
}

/// Encryption mode for IMAP/SMTP connections.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EncryptionMode {
    Tls,
    Starttls,
    None,
}

impl Default for EncryptionMode {
    fn default() -> Self {
        Self::Tls
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImapSection {
    pub host: String,
    pub port: u16,
    /// Encryption: "tls" (default), "starttls", or "none"
    #[serde(default)]
    pub encryption: EncryptionMode,
    pub login: String,
    /// Shell command that outputs the password to stdout.
    /// Not required if [oauth] is configured.
    pub password_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmtpSection {
    pub host: String,
    pub port: u16,
    /// Encryption: "tls", "starttls" (default for port 587), or "none"
    #[serde(default)]
    pub encryption: EncryptionMode,
    pub login: String,
    /// Shell command that outputs the password to stdout.
    /// Not required if [oauth] is configured.
    pub password_command: Option<String>,
}

/// OAuth 2.0 configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthSection {
    pub client_id: String,
    pub client_secret: String,
    #[serde(default = "default_provider")]
    pub provider: OAuthProvider,
}

fn default_provider() -> OAuthProvider {
    OAuthProvider::Gmail
}

impl Config {
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("zem")
            .join("config.toml")
    }

    pub fn load() -> Result<Self, String> {
        let path = Self::path();

        if !path.exists() {
            // Create directory + default config, then continue running
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Cannot create config dir: {e}"))?;
            }
            std::fs::write(&path, DEFAULT_CONFIG)
                .map_err(|e| format!("Cannot write default config: {e}"))?;

            eprintln!("Config created at: {}", path.display());
        }

        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read config: {e}"))?;

        toml::from_str::<Config>(&content).map_err(|e| format!("Config parse error: {e}"))
    }
}

const DEFAULT_CONFIG: &str = r#"[account]
name = "Your Name"
email = "you@example.com"

# Optoinal folder mapping (defaults to logical names like "archive" -> "Archive")
[account.folder_aliases]
archive = "Archive"
sent = "Sent"
trash = "Trash"

[imap]
host = "imap.gmail.com"
port = 993
encryption = "tls"
login = "you@example.com"

# Optional SMTP section for sending email
[smtp]
host = "smtp.gmail.com"
port = 587
encryption = "starttls"
login = "you@example.com"

# OAuth 2.0 — sign in via browser instead of password
[oauth]
client_id = "YOUR_CLIENT_ID"
client_secret = "YOUR_CLIENT_SECRET"
provider = "gmail"
"#;

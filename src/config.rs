use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    #[serde(default = "default_provider")]
    pub provider: OAuthProvider,
    /// Optional path to a downloaded Google Cloud `client_secret_*.json` file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credentials_file: Option<String>,
    /// Optional explicit loopback redirect URI (useful for Google "web" OAuth clients).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
}

impl OAuthSection {
    pub fn is_configured(&self) -> bool {
        let id = self.client_id.trim();
        let secret = self.client_secret.trim();
        !id.is_empty()
            && !secret.is_empty()
            && !id.eq_ignore_ascii_case("YOUR_CLIENT_ID")
            && !secret.eq_ignore_ascii_case("YOUR_CLIENT_SECRET")
    }
}

/// Parsed fields from a Google Cloud Console OAuth `client_secret_*.json` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleOAuthCredentials {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: Option<String>,
    pub is_web_client: bool,
}

impl GoogleOAuthCredentials {
    /// Parse a Google Cloud OAuth JSON document (`{"installed": {...}}`, `{"web": {...}}`, or flat).
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let val: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| format!("Invalid JSON: {e}"))?;

        let (obj, is_web_client) = if let Some(installed) = val.get("installed") {
            (installed, false)
        } else if let Some(web) = val.get("web") {
            (web, true)
        } else {
            (&val, false)
        };

        let client_id = obj
            .get("client_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "JSON file is missing `client_id`".to_string())?
            .to_string();

        let client_secret = obj
            .get("client_secret")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();

        if client_secret.is_empty() {
            return Err("JSON file is missing `client_secret`".into());
        }

        // For "web" clients, Google requires exact redirect_uri matching, so extract
        // a loopback redirect URI if one is listed. For "installed" (Desktop) clients,
        // Google natively allows any loopback port on http://127.0.0.1:<port>.
        let redirect_uri = if is_web_client {
            obj.get("redirect_uris")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter().filter_map(|u| u.as_str()).find(|u| {
                        u.starts_with("http://127.0.0.1") || u.starts_with("http://localhost")
                    })
                })
                .map(|s| s.to_string())
        } else {
            None
        };

        Ok(Self {
            client_id,
            client_secret,
            redirect_uri,
            is_web_client,
        })
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        Self::from_json_str(&raw)
    }
}

fn default_provider() -> OAuthProvider {
    OAuthProvider::Gmail
}

impl Config {
    pub fn dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("zem")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("config.toml")
    }

    pub fn has_valid_oauth(&self) -> bool {
        self.oauth
            .as_ref()
            .map(|o| o.is_configured())
            .unwrap_or(false)
    }

    /// Persist the current configuration back to `config.toml`.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create config dir: {e}"))?;
        }
        let content =
            toml::to_string_pretty(self).map_err(|e| format!("Cannot serialize config: {e}"))?;
        std::fs::write(&path, content).map_err(|e| format!("Cannot write config: {e}"))?;
        Ok(())
    }

    /// Import a Google Cloud OAuth `client_secret_*.json` file into this config and save it.
    pub fn import_google_oauth_json(&mut self, path: &Path) -> Result<String, String> {
        let creds = GoogleOAuthCredentials::from_file(path)?;

        self.oauth = Some(OAuthSection {
            client_id: creds.client_id.clone(),
            client_secret: creds.client_secret,
            provider: OAuthProvider::Gmail,
            credentials_file: Some(path.display().to_string()),
            redirect_uri: creds.redirect_uri,
        });

        // Ensure Gmail IMAP/SMTP defaults if still empty
        if self.imap.host.trim().is_empty() {
            self.imap.host = "imap.gmail.com".into();
            self.imap.port = 993;
            self.imap.encryption = EncryptionMode::Tls;
        }
        if self.smtp.is_none() {
            self.smtp = Some(SmtpSection {
                host: "smtp.gmail.com".into(),
                port: 587,
                encryption: EncryptionMode::Starttls,
                login: self.account.email.clone(),
                password_command: None,
            });
        }

        self.save()?;

        let short_id = if creds.client_id.len() > 24 {
            format!("{}…", &creds.client_id[..24])
        } else {
            creds.client_id
        };
        Ok(short_id)
    }

    /// Returns true if an actual account email (not blank or the placeholder) is configured.
    pub fn has_account(&self) -> bool {
        let trimmed = self.account.email.trim();
        !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("you@example.com")
    }

    /// Update the configured account email/name/logins in memory without writing to disk.
    pub fn apply_account_email(&mut self, email: &str) {
        let switching = !self.account.email.eq_ignore_ascii_case(email);
        self.account.email = email.to_string();
        if switching || self.account.name.trim().is_empty() || self.account.name == "Your Name" {
            if let Some(local) = email.split('@').next() {
                self.account.name = local.to_string();
            }
        }
        self.imap.login = email.to_string();
        if let Some(ref mut smtp) = self.smtp {
            smtp.login = email.to_string();
        }
    }

    /// Update the configured account email/login after OAuth discovers the user's real address.
    pub fn update_account_email(&mut self, email: &str) {
        self.apply_account_email(email);
        let _ = self.save();
    }

    /// Clear account identity fields in memory while preserving OAuth client and server settings.
    pub fn clear_account_fields(&mut self) {
        self.account.email.clear();
        self.account.name.clear();
        self.imap.login.clear();
        if let Some(ref mut smtp) = self.smtp {
            smtp.login.clear();
        }
    }

    /// Clear account identity fields and persist the updated config.
    pub fn clear_account(&mut self) {
        self.clear_account_fields();
        let _ = self.save();
    }

    pub fn load() -> Result<Self, String> {
        let path = Self::path();

        if !path.exists() {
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

        let mut cfg =
            toml::from_str::<Config>(&content).map_err(|e| format!("Config parse error: {e}"))?;

        // 1. If `credentials_file` is explicitly configured and client_id/secret aren't valid yet, load it.
        if !cfg.has_valid_oauth() {
            let cred_path = cfg
                .oauth
                .as_ref()
                .and_then(|o| o.credentials_file.as_ref())
                .map(PathBuf::from)
                .or_else(find_google_json_in_config_dir);

            if let Some(json_path) = cred_path {
                if let Ok(creds) = GoogleOAuthCredentials::from_file(&json_path) {
                    cfg.oauth = Some(OAuthSection {
                        client_id: creds.client_id,
                        client_secret: creds.client_secret,
                        provider: OAuthProvider::Gmail,
                        credentials_file: Some(json_path.display().to_string()),
                        redirect_uri: creds.redirect_uri,
                    });
                    let _ = cfg.save();
                }
            }
        }

        Ok(cfg)
    }
}

/// Auto-discover a Google `client_secret*.json` placed inside `~/.config/zem/` or `%APPDATA%\zem\`.
fn find_google_json_in_config_dir() -> Option<PathBuf> {
    let dir = Config::dir();
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let lower = name.to_lowercase();
                if lower.starts_with("client_secret") && lower.ends_with(".json") {
                    return Some(path);
                }
            }
        }
    }
    None
}

const DEFAULT_CONFIG: &str = r#"[account]
name = "Your Name"
email = "you@example.com"

# Optional folder mapping (defaults to logical names like "archive" -> "Archive")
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

# OAuth 2.0 — import your Google client_secret_*.json in Settings or fill in below
[oauth]
client_id = "YOUR_CLIENT_ID"
client_secret = "YOUR_CLIENT_SECRET"
provider = "gmail"
"#;

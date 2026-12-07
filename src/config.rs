use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::auth::provider::OAuthProvider;
use crate::backend::types::{DisplayDensity, InboxLayout, ReadingPaneMode, VacationSettings};

/// Top-level configuration for Zem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub account: AccountSection,
    pub imap: ImapSection,
    pub smtp: Option<SmtpSection>,
    pub oauth: Option<OAuthSection>,
    #[serde(default)]
    pub preferences: PreferencesSection,
}

fn default_true() -> bool {
    true
}

fn default_undo_send_secs() -> u64 {
    5
}

/// Persisted user preferences (inbox layout, density, reading pane, signature, vacation, privacy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesSection {
    #[serde(default)]
    pub inbox_layout: InboxLayout,
    #[serde(default)]
    pub display_density: DisplayDensity,
    #[serde(default)]
    pub reading_pane_mode: ReadingPaneMode,
    #[serde(default = "default_true")]
    pub conversation_view: bool,
    #[serde(default)]
    pub block_external_images: bool,
    #[serde(default = "default_undo_send_secs")]
    pub undo_send_secs: u64,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub vacation: VacationSettings,
}

impl Default for PreferencesSection {
    fn default() -> Self {
        Self {
            inbox_layout: InboxLayout::Default,
            display_density: DisplayDensity::Default,
            reading_pane_mode: ReadingPaneMode::Right,
            conversation_view: true,
            block_external_images: false,
            undo_send_secs: 5,
            signature: String::new(),
            vacation: VacationSettings::default(),
        }
    }
}

/// Well-known IMAP/SMTP provider presets for quick multi-user setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailProviderPreset {
    Gmail,
    Outlook,
    ICloud,
    Fastmail,
    ProtonBridge,
    Custom,
}

impl MailProviderPreset {
    pub const ALL: [Self; 6] = [
        Self::Gmail,
        Self::Outlook,
        Self::ICloud,
        Self::Fastmail,
        Self::ProtonBridge,
        Self::Custom,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Gmail => "Gmail",
            Self::Outlook => "Outlook",
            Self::ICloud => "iCloud",
            Self::Fastmail => "Fastmail",
            Self::ProtonBridge => "Proton Bridge",
            Self::Custom => "Custom",
        }
    }

    pub const fn imap_defaults(self) -> (&'static str, u16, EncryptionMode) {
        match self {
            Self::Gmail => ("imap.gmail.com", 993, EncryptionMode::Tls),
            Self::Outlook => ("outlook.office365.com", 993, EncryptionMode::Tls),
            Self::ICloud => ("imap.mail.me.com", 993, EncryptionMode::Tls),
            Self::Fastmail => ("imap.fastmail.com", 993, EncryptionMode::Tls),
            Self::ProtonBridge => ("127.0.0.1", 1143, EncryptionMode::Starttls),
            Self::Custom => ("", 993, EncryptionMode::Tls),
        }
    }

    pub const fn smtp_defaults(self) -> (&'static str, u16, EncryptionMode) {
        match self {
            Self::Gmail => ("smtp.gmail.com", 587, EncryptionMode::Starttls),
            Self::Outlook => ("smtp.office365.com", 587, EncryptionMode::Starttls),
            Self::ICloud => ("smtp.mail.me.com", 587, EncryptionMode::Starttls),
            Self::Fastmail => ("smtp.fastmail.com", 465, EncryptionMode::Tls),
            Self::ProtonBridge => ("127.0.0.1", 1025, EncryptionMode::Starttls),
            Self::Custom => ("", 587, EncryptionMode::Starttls),
        }
    }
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

    /// Resolve Google OAuth credentials from runtime environment variables:
    /// - `ZEM_GOOGLE_CLIENT_ID` + `ZEM_GOOGLE_CLIENT_SECRET` (+ optional `ZEM_GOOGLE_REDIRECT_URI`)
    /// - or `ZEM_GOOGLE_OAUTH_JSON` pointing to a downloaded Google `client_secret_*.json`
    pub fn from_env() -> Option<Self> {
        let env_non_empty = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };

        if let (Some(client_id), Some(client_secret)) = (
            env_non_empty("ZEM_GOOGLE_CLIENT_ID"),
            env_non_empty("ZEM_GOOGLE_CLIENT_SECRET"),
        ) {
            let section = Self {
                client_id,
                client_secret,
                provider: OAuthProvider::Gmail,
                credentials_file: None,
                redirect_uri: env_non_empty("ZEM_GOOGLE_REDIRECT_URI"),
            };
            if section.is_configured() {
                return Some(section);
            }
        }

        if let Some(json_path) = env_non_empty("ZEM_GOOGLE_OAUTH_JSON") {
            let path = PathBuf::from(&json_path);
            if let Ok(creds) = GoogleOAuthCredentials::from_file(&path) {
                let section = Self {
                    client_id: creds.client_id,
                    client_secret: creds.client_secret,
                    provider: OAuthProvider::Gmail,
                    credentials_file: Some(json_path),
                    redirect_uri: creds.redirect_uri,
                };
                if section.is_configured() {
                    return Some(section);
                }
            }
        }

        None
    }

    /// Resolve compile-time built-in Google OAuth credentials embedded by `build.rs`.
    pub fn from_builtin() -> Option<Self> {
        let client_id = option_env!("ZEM_BUILTIN_GOOGLE_CLIENT_ID")?.trim();
        let client_secret = option_env!("ZEM_BUILTIN_GOOGLE_CLIENT_SECRET")?.trim();
        let redirect_uri = option_env!("ZEM_BUILTIN_GOOGLE_REDIRECT_URI")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let section = Self {
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
            provider: OAuthProvider::Gmail,
            credentials_file: None,
            redirect_uri,
        };
        section.is_configured().then_some(section)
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

    /// Apply a mail provider preset + account identity in memory.
    pub fn apply_provider_preset(
        &mut self,
        preset: MailProviderPreset,
        name: &str,
        email: &str,
    ) {
        let trimmed_email = email.trim();
        let trimmed_name = name.trim();
        if !trimmed_name.is_empty() {
            self.account.name = trimmed_name.to_string();
        }
        if !trimmed_email.is_empty() {
            self.account.email = trimmed_email.to_string();
            self.imap.login = trimmed_email.to_string();
        }
        let (imap_host, imap_port, imap_enc) = preset.imap_defaults();
        if !imap_host.is_empty() {
            self.imap.host = imap_host.to_string();
            self.imap.port = imap_port;
            self.imap.encryption = imap_enc;
        }
        let (smtp_host, smtp_port, smtp_enc) = preset.smtp_defaults();
        let login = if !trimmed_email.is_empty() {
            trimmed_email.to_string()
        } else {
            self.account.email.clone()
        };
        if !smtp_host.is_empty() {
            self.smtp = Some(SmtpSection {
                host: smtp_host.to_string(),
                port: smtp_port,
                encryption: smtp_enc,
                login,
                password_command: self.smtp.as_ref().and_then(|s| s.password_command.clone()),
            });
        }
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

        cfg.resolve_oauth_defaults();

        Ok(cfg)
    }

    /// Fill `[oauth]` if not already explicitly configured in `config.toml`.
    ///
    /// Resolution order:
    /// 1. Explicit `[oauth]` already configured in `config.toml`
    /// 2. Runtime env vars (`ZEM_GOOGLE_CLIENT_ID`/`ZEM_GOOGLE_CLIENT_SECRET` or `ZEM_GOOGLE_OAUTH_JSON`)
    /// 3. Explicit `credentials_file` or auto-discovered `client_secret*.json` in `~/.config/zem/`
    /// 4. Compile-time built-in OAuth credentials (from `build.rs` / `.env` / build env)
    pub fn resolve_oauth_defaults(&mut self) {
        if self.has_valid_oauth() {
            return;
        }

        if let Some(env_oauth) = OAuthSection::from_env() {
            self.oauth = Some(env_oauth);
            return;
        }

        let cred_path = self
            .oauth
            .as_ref()
            .and_then(|o| o.credentials_file.as_ref())
            .map(PathBuf::from)
            .or_else(find_google_json_in_config_dir);

        if let Some(json_path) = cred_path {
            if let Ok(creds) = GoogleOAuthCredentials::from_file(&json_path) {
                self.oauth = Some(OAuthSection {
                    client_id: creds.client_id,
                    client_secret: creds.client_secret,
                    provider: OAuthProvider::Gmail,
                    credentials_file: Some(json_path.display().to_string()),
                    redirect_uri: creds.redirect_uri,
                });
                let _ = self.save();
                return;
            }
        }

        if let Some(builtin) = OAuthSection::from_builtin() {
            self.oauth = Some(builtin);
        }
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

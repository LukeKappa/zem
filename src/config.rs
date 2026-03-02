use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Top-level configuration for Zem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub account: AccountSection,
    pub imap: ImapSection,
    pub smtp: Option<SmtpSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSection {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImapSection {
    pub host: String,
    pub port: u16,
    pub login: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmtpSection {
    pub host: String,
    pub port: u16,
    pub login: String,
    pub password: String,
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
            // Create directory + example config
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Cannot create config dir: {e}"))?;
            }
            std::fs::write(&path, DEFAULT_CONFIG)
                .map_err(|e| format!("Cannot write example config: {e}"))?;

            return Err(format!(
                "Config file created at: {}\nPlease fill in your IMAP/SMTP details and restart.",
                path.display()
            ));
        }

        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read config: {e}"))?;

        toml::from_str::<Config>(&content).map_err(|e| format!("Config parse error: {e}"))
    }
}

const DEFAULT_CONFIG: &str = r#"[account]
name = "Your Name"
email = "you@example.com"

[imap]
host = "imap.example.com"
port = 993
login = "you@example.com"
password = "your-password"

# Optional SMTP section for sending email
[smtp]
host = "smtp.example.com"
port = 587
login = "you@example.com"
password = "your-password"
"#;

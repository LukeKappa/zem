use std::collections::HashMap;
use std::path::PathBuf;

/// Available commands in the application.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    ComposeNew,
    SyncRefresh,
    ToggleSidebar,
    MarkAsRead,
    OpenSettings,
    OpenCommandPalette,
}

impl Command {
    /// Human-readable label for display in command palette.
    pub fn label(&self) -> &'static str {
        match self {
            Command::ComposeNew => "Compose New Email",
            Command::SyncRefresh => "Sync: Force IMAP Refresh",
            Command::ToggleSidebar => "View: Toggle Sidebar",
            Command::MarkAsRead => "Label: Mark as Read",
            Command::OpenSettings => "Settings",
            Command::OpenCommandPalette => "Command Palette",
        }
    }

    /// All commands available in the palette (excluding OpenCommandPalette itself).
    pub fn palette_commands() -> Vec<Command> {
        vec![
            Command::ComposeNew,
            Command::SyncRefresh,
            Command::ToggleSidebar,
            Command::MarkAsRead,
            Command::OpenSettings,
        ]
    }
}

/// A key combination: modifier flags + key character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: char,
}

impl KeyCombo {
    pub fn ctrl(key: char) -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: false,
            key,
        }
    }

    /// Display string like "Ctrl+N"
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push("");
        let key_str = self.key.to_uppercase().to_string();
        let mut result = parts[..parts.len() - 1].join("+");
        if !result.is_empty() {
            result.push('+');
        }
        result.push_str(&key_str);
        result
    }
}

/// Manages keybindings: default + user overrides from settings.json.
pub struct KeybindingManager {
    pub bindings: HashMap<Command, KeyCombo>,
}

impl KeybindingManager {
    pub fn new() -> Self {
        let mut bindings = HashMap::new();
        bindings.insert(Command::ComposeNew, KeyCombo::ctrl('n'));
        bindings.insert(Command::SyncRefresh, KeyCombo::ctrl('r'));
        bindings.insert(Command::ToggleSidebar, KeyCombo::ctrl('b'));
        bindings.insert(Command::MarkAsRead, KeyCombo::ctrl('m'));
        bindings.insert(Command::OpenSettings, KeyCombo::ctrl(','));
        bindings.insert(Command::OpenCommandPalette, KeyCombo::ctrl('p'));
        Self { bindings }
    }

    /// Try to load user overrides from settings.json.
    pub fn load_from_settings(&mut self) {
        let path = Self::settings_path();
        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => return,
        };
        let json: serde_json::Value = match serde_json::from_str(&content) {
            Ok(v) => v,
            Err(_) => return,
        };
        if let Some(shortcuts) = json.get("shortcuts").and_then(|v| v.as_object()) {
            for (key, val) in shortcuts {
                if let Some(combo) = Self::parse_combo(val.as_str().unwrap_or("")) {
                    if let Some(cmd) = Self::parse_command(key) {
                        self.bindings.insert(cmd, combo);
                    }
                }
            }
        }
    }

    /// Get the keybinding display string for a command.
    pub fn display_for(&self, cmd: &Command) -> String {
        self.bindings
            .get(cmd)
            .map(|c| c.display())
            .unwrap_or_default()
    }

    /// Check if a keystroke matches any command.
    pub fn match_key(&self, key: char, ctrl: bool, shift: bool, alt: bool) -> Option<Command> {
        for (cmd, combo) in &self.bindings {
            if combo.key == key && combo.ctrl == ctrl && combo.shift == shift && combo.alt == alt {
                return Some(cmd.clone());
            }
        }
        None
    }

    /// Serialize current bindings to a JSON-formatted settings string.
    pub fn to_settings_json(&self) -> String {
        let mut shortcuts = serde_json::Map::new();
        for (cmd, combo) in &self.bindings {
            let cmd_key = match cmd {
                Command::ComposeNew => "compose_new",
                Command::SyncRefresh => "sync_refresh",
                Command::ToggleSidebar => "toggle_sidebar",
                Command::MarkAsRead => "mark_as_read",
                Command::OpenSettings => "open_settings",
                Command::OpenCommandPalette => "open_command_palette",
            };
            shortcuts.insert(cmd_key.to_string(), serde_json::Value::String(combo.display()));
        }
        let root = serde_json::json!({
            "theme": "Vesper",
            "shortcuts": shortcuts,
        });
        serde_json::to_string_pretty(&root).unwrap_or_default()
    }

    pub fn settings_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("zem")
            .join("settings.json")
    }

    fn parse_command(s: &str) -> Option<Command> {
        match s {
            "compose_new" => Some(Command::ComposeNew),
            "sync_refresh" => Some(Command::SyncRefresh),
            "toggle_sidebar" => Some(Command::ToggleSidebar),
            "mark_as_read" => Some(Command::MarkAsRead),
            "open_settings" => Some(Command::OpenSettings),
            "open_command_palette" => Some(Command::OpenCommandPalette),
            _ => None,
        }
    }

    fn parse_combo(s: &str) -> Option<KeyCombo> {
        let parts: Vec<&str> = s.split('+').collect();
        if parts.is_empty() {
            return None;
        }
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key = None;
        for part in &parts {
            match part.trim().to_lowercase().as_str() {
                "ctrl" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                k if k.len() == 1 => key = k.chars().next(),
                _ => {}
            }
        }
        key.map(|k| KeyCombo {
            ctrl,
            shift,
            alt,
            key: k,
        })
    }
}

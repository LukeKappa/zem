use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui::Keystroke;
use serde::{Deserialize, Serialize};

use crate::config::Config;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeybindAction {
    CommandPalette,
    Compose,
    ToggleSidebar,
    Find,
    SearchAll,
    Sync,
    OpenSettings,
    NextMessage,
    PrevMessage,
    Reply,
    ReplyAll,
    Forward,
    Archive,
    Delete,
    ToggleRead,
    ToggleStar,
    SendCompose,
}

impl KeybindAction {
    pub const ALL: [Self; 17] = [
        Self::CommandPalette,
        Self::Compose,
        Self::ToggleSidebar,
        Self::Find,
        Self::SearchAll,
        Self::Sync,
        Self::OpenSettings,
        Self::NextMessage,
        Self::PrevMessage,
        Self::Reply,
        Self::ReplyAll,
        Self::Forward,
        Self::Archive,
        Self::Delete,
        Self::ToggleRead,
        Self::ToggleStar,
        Self::SendCompose,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::CommandPalette => "Command Palette",
            Self::Compose => "New Message",
            Self::ToggleSidebar => "Toggle Sidebar",
            Self::Find => "Find in Email / Search",
            Self::SearchAll => "Search All Mail",
            Self::Sync => "Sync Mailbox",
            Self::OpenSettings => "Open Settings",
            Self::NextMessage => "Next Message",
            Self::PrevMessage => "Previous Message",
            Self::Reply => "Reply",
            Self::ReplyAll => "Reply All",
            Self::Forward => "Forward",
            Self::Archive => "Archive",
            Self::Delete => "Delete",
            Self::ToggleRead => "Toggle Read / Unread",
            Self::ToggleStar => "Toggle Star",
            Self::SendCompose => "Send Message (in Compose)",
        }
    }

    pub const fn category(self) -> &'static str {
        match self {
            Self::CommandPalette
            | Self::ToggleSidebar
            | Self::Find
            | Self::SearchAll
            | Self::Sync
            | Self::OpenSettings => "General",
            Self::NextMessage | Self::PrevMessage => "Navigation",
            Self::Compose
            | Self::Reply
            | Self::ReplyAll
            | Self::Forward
            | Self::Archive
            | Self::Delete
            | Self::ToggleRead
            | Self::ToggleStar
            | Self::SendCompose => "Mail",
        }
    }

    pub const fn default_binding(self) -> &'static str {
        match self {
            Self::CommandPalette => "ctrl+k",
            Self::Compose => "ctrl+n",
            Self::ToggleSidebar => "ctrl+b",
            Self::Find => "ctrl+f",
            Self::SearchAll => "/",
            Self::Sync => "ctrl+r",
            Self::OpenSettings => "ctrl+,",
            Self::NextMessage => "j",
            Self::PrevMessage => "k",
            Self::Reply => "r",
            Self::ReplyAll => "shift+r",
            Self::Forward => "f",
            Self::Archive => "e",
            Self::Delete => "delete",
            Self::ToggleRead => "u",
            Self::ToggleStar => "s",
            Self::SendCompose => "ctrl+enter",
        }
    }

    pub const fn is_global(self) -> bool {
        matches!(
            self,
            Self::CommandPalette
                | Self::Compose
                | Self::ToggleSidebar
                | Self::Find
                | Self::Sync
                | Self::OpenSettings
                | Self::SendCompose
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

impl KeyChord {
    pub fn parse(spec: &str) -> Option<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return None;
        }
        let parts: Vec<&str> = trimmed.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            return None;
        }

        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key_part: Option<String> = None;

        for (idx, part) in parts.iter().enumerate() {
            let lower = part.to_ascii_lowercase();
            let is_last = idx + 1 == parts.len();
            if !is_last {
                match lower.as_str() {
                    "ctrl" | "control" | "cmd" | "meta" | "super" => ctrl = true,
                    "shift" => shift = true,
                    "alt" | "option" => alt = true,
                    _ => return None,
                }
            } else {
                let normalized = match lower.as_str() {
                    "del" => "delete".to_string(),
                    "esc" => "escape".to_string(),
                    "return" => "enter".to_string(),
                    "space" => " ".to_string(),
                    _ => lower,
                };
                key_part = Some(normalized);
            }
        }

        let key = key_part?;
        if key.is_empty() {
            return None;
        }

        Some(Self {
            ctrl,
            shift,
            alt,
            key,
        })
    }

    pub fn from_keystroke(ks: &Keystroke) -> Option<Self> {
        let key = ks.key.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "control" | "ctrl" | "shift" | "alt" | "platform" | "meta" | "super" | ""
        ) {
            return None;
        }
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        let shift = ks.modifiers.shift;

        // If typing a single punctuation symbol like `/` or `?` without ctrl/alt, prefer key_char
        if !ctrl && !alt {
            if let Some(ref ch) = ks.key_char {
                if !ch.is_empty()
                    && !ch.chars().all(|c| c.is_control())
                    && !ch.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    return Some(Self {
                        ctrl: false,
                        shift: false,
                        alt: false,
                        key: ch.to_ascii_lowercase(),
                    });
                }
            }
        }

        Some(Self {
            ctrl,
            shift,
            alt,
            key,
        })
    }

    pub fn matches(&self, ks: &Keystroke) -> bool {
        let ks_ctrl = ks.modifiers.control || ks.modifiers.platform;
        if self.ctrl != ks_ctrl || self.alt != ks.modifiers.alt {
            return false;
        }
        let ks_key = ks.key.to_ascii_lowercase();
        let ks_char = ks.key_char.as_deref().map(str::to_ascii_lowercase);

        // Punctuation keys (like `/` or `,`) may involve shift on some keyboard layouts
        let is_punct = self.key.chars().count() == 1
            && self
                .key
                .chars()
                .next()
                .is_some_and(|c| !c.is_ascii_alphanumeric());

        if !is_punct && self.shift != ks.modifiers.shift {
            return false;
        }

        ks_key == self.key || ks_char.as_deref() == Some(self.key.as_str())
    }

    pub fn to_spec(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("ctrl".to_string());
        }
        if self.shift {
            parts.push("shift".to_string());
        }
        if self.alt {
            parts.push("alt".to_string());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }

    pub fn format_display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        let key_label = match self.key.as_str() {
            "delete" => "Del".to_string(),
            "backspace" => "Bksp".to_string(),
            "enter" => "Enter".to_string(),
            "escape" => "Esc".to_string(),
            "up" => "↑".to_string(),
            "down" => "↓".to_string(),
            "left" => "←".to_string(),
            "right" => "→".to_string(),
            " " => "Space".to_string(),
            other if other.chars().count() == 1 => other.to_uppercase(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        };
        parts.push(key_label);
        parts.join("+")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeybindConfig {
    #[serde(default)]
    pub bindings: BTreeMap<KeybindAction, String>,
}

impl Default for KeybindConfig {
    fn default() -> Self {
        let mut bindings = BTreeMap::new();
        for action in KeybindAction::ALL {
            bindings.insert(action, action.default_binding().to_string());
        }
        Self { bindings }
    }
}

impl KeybindConfig {
    pub fn path() -> PathBuf {
        Config::dir().join("keybinds.json")
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        if let Ok(wrapper) = serde_json::from_str::<KeybindConfig>(raw) {
            if !wrapper.bindings.is_empty() {
                for (k, v) in wrapper.bindings {
                    cfg.bindings.insert(k, v);
                }
                return Ok(cfg);
            }
        }
        let flat = serde_json::from_str::<BTreeMap<KeybindAction, String>>(raw)
            .map_err(|e| format!("Invalid keybinds JSON: {e}"))?;
        for (k, v) in flat {
            cfg.bindings.insert(k, v);
        }
        Ok(cfg)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize keybinds: {e}"))
    }

    pub fn load() -> Self {
        let path = Self::path();
        if !path.exists() {
            let def = Self::default();
            let _ = def.save();
            return def;
        }
        match std::fs::read_to_string(&path) {
            Ok(raw) => Self::from_json_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create config dir: {e}"))?;
        }
        let json = self.to_json_pretty()?;
        std::fs::write(&path, json).map_err(|e| format!("Cannot write keybinds: {e}"))
    }

    pub fn binding_str(&self, action: KeybindAction) -> &str {
        self.bindings
            .get(&action)
            .map(String::as_str)
            .unwrap_or_else(|| action.default_binding())
    }

    pub fn chord(&self, action: KeybindAction) -> Option<KeyChord> {
        KeyChord::parse(self.binding_str(action))
    }

    pub fn display_shortcut(&self, action: KeybindAction) -> String {
        self.chord(action)
            .map(|c| c.format_display())
            .unwrap_or_else(|| self.binding_str(action).to_string())
    }

    pub fn matches(&self, action: KeybindAction, ks: &Keystroke) -> bool {
        self.chord(action).is_some_and(|c| c.matches(ks))
    }

    pub fn set_binding(&mut self, action: KeybindAction, spec: String) {
        self.bindings.insert(action, spec);
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
    }
}

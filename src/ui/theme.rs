use std::path::PathBuf;

use gpui::{Hsla, Pixels, px, rgb};
use serde::{Deserialize, Serialize};

use crate::config::Config;

/// Convert a 24-bit hex color (e.g. `0x3B82F6`) into GPUI `Hsla`.
#[inline]
pub fn hex(value: u32) -> Hsla {
    Hsla::from(rgb(value))
}

/// Convert a 24-bit hex color with explicit alpha (0.0..=1.0) into GPUI `Hsla`.
#[inline]
pub fn hex_alpha(value: u32, alpha: f32) -> Hsla {
    let mut color = Hsla::from(rgb(value));
    color.a = alpha;
    color
}

/// Parse a CSS hex string (`#RGB`, `#RRGGBB`, or `#RRGGBBAA`) into GPUI `Hsla`.
pub fn parse_hex_hsla(raw: &str) -> Option<Hsla> {
    let s = raw.trim().strip_prefix('#')?;
    match s.len() {
        3 => {
            let b = s.as_bytes();
            let r = u32::from_str_radix(std::str::from_utf8(&[b[0], b[0]]).ok()?, 16).ok()?;
            let g = u32::from_str_radix(std::str::from_utf8(&[b[1], b[1]]).ok()?, 16).ok()?;
            let bl = u32::from_str_radix(std::str::from_utf8(&[b[2], b[2]]).ok()?, 16).ok()?;
            Some(hex((r << 16) | (g << 8) | bl))
        }
        6 => {
            let val = u32::from_str_radix(s, 16).ok()?;
            Some(hex(val))
        }
        8 => {
            let rgb_val = u32::from_str_radix(&s[..6], 16).ok()?;
            let alpha = u8::from_str_radix(&s[6..8], 16).ok()? as f32 / 255.0;
            Some(hex_alpha(rgb_val, alpha))
        }
        _ => None,
    }
}

/// Built-in theme presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemePreset {
    /// Pure OLED black monochrome surfaces with crisp neutral contrast.
    Obsidian,
    /// Near-black three-layer neutral console theme with signal blue accent.
    Graphite,
    /// Balanced charcoal neutrals with crisp blue accent.
    DefaultDark,
    /// Crisp white surface over cool gray canvas.
    DefaultLight,
    /// Paper-toned light counterpart to Graphite.
    GraphiteLight,
    /// Deep slate-blue dark theme.
    MidnightBlue,
    /// Arctic Nord palette.
    Nord,
}

impl ThemePreset {
    pub const ALL: [Self; 7] = [
        Self::Obsidian,
        Self::Graphite,
        Self::DefaultDark,
        Self::DefaultLight,
        Self::GraphiteLight,
        Self::MidnightBlue,
        Self::Nord,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Graphite => "Graphite",
            Self::DefaultDark => "Default Dark",
            Self::DefaultLight => "Default Light",
            Self::GraphiteLight => "Graphite Light",
            Self::MidnightBlue => "Midnight Blue",
            Self::Nord => "Nord",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Obsidian => "Pure OLED black monochrome with crisp neutral contrast",
            Self::Graphite => "Near-black three-layer neutral console with signal blue",
            Self::DefaultDark => "Balanced charcoal surfaces with crisp blue accent",
            Self::DefaultLight => "Clean daylight workspace with crisp white surfaces",
            Self::GraphiteLight => "High-density paper surface with crisp hairline borders",
            Self::MidnightBlue => "Deep slate-navy surfaces with soft sky accent",
            Self::Nord => "Arctic bluish-gray palette with frost cyan accent",
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(
            self,
            Self::Obsidian
                | Self::Graphite
                | Self::DefaultDark
                | Self::MidnightBlue
                | Self::Nord
        )
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Obsidian => Self::Graphite,
            Self::Graphite => Self::DefaultDark,
            Self::DefaultDark => Self::DefaultLight,
            Self::DefaultLight => Self::GraphiteLight,
            Self::GraphiteLight => Self::MidnightBlue,
            Self::MidnightBlue => Self::Nord,
            Self::Nord => Self::Obsidian,
        }
    }
}

/// Complete semantic theme tokens for Zem.
#[derive(Clone, Debug)]
pub struct Theme {
    pub preset: ThemePreset,
    pub name: String,
    pub description: String,
    pub is_dark: bool,

    // ── Surface hierarchy (3-layer model) ─────────────────────────
    /// Recessed window chrome: title bar, 48px activity rail, sidebar, status bar.
    pub chrome: Hsla,
    /// Base workspace canvas (email list background).
    pub background: Hsla,
    /// Elevated content surface (email reader, cards, modals, popovers).
    pub surface: Hsla,
    /// Secondary control / pill / input surface.
    pub surface_secondary: Hsla,

    // ── Interactive states ────────────────────────────────────────
    /// Subtle hover fill for list rows.
    pub row_hover: Hsla,
    /// Hover fill on chrome navigation items (rail, sidebar).
    pub nav_hover: Hsla,
    /// Neutral selected fill for navigation items & active list rows.
    pub nav_selected: Hsla,
    /// Modal backdrop overlay.
    pub backdrop: Hsla,

    // ── Typography ────────────────────────────────────────────────
    /// Primary foreground text.
    pub text_primary: Hsla,
    /// Secondary / body-meta text.
    pub text_secondary: Hsla,
    /// Tertiary text: timestamps, counts, section headers, placeholders.
    pub text_tertiary: Hsla,

    // ── Accent & semantic status colors ───────────────────────────
    /// Primary brand/action accent (buttons, active icons, unread dots).
    pub accent: Hsla,
    /// Foreground text on top of `accent` fills.
    pub accent_foreground: Hsla,
    /// Soft translucent accent tint (avatar circles, active pills, selection).
    pub accent_soft: Hsla,
    /// Success / connected / synced indicator.
    pub success: Hsla,
    /// Warning / starred indicator.
    pub warning: Hsla,
    /// Info / highlight indicator.
    pub info: Hsla,
    /// Destructive / error indicator.
    pub danger: Hsla,

    // ── Borders & structure ───────────────────────────────────────
    /// Standard 1px structural border (inputs, cards, modals).
    pub border: Hsla,
    /// Subtle hairline divider between chrome regions and list rows.
    pub hairline: Hsla,

    // ── Geometry & density tokens ─────────────────────────────────
    pub radius_sm: Pixels,
    pub radius_md: Pixels,
    pub radius_lg: Pixels,
    pub title_bar_height: Pixels,
    pub rail_width: Pixels,
    pub sidebar_width: Pixels,
    pub status_bar_height: Pixels,
}

impl Theme {
    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::Obsidian => Self {
                preset,
                name: preset.name().into(),
                description: preset.description().into(),
                is_dark: preset.is_dark(),
                chrome: hex(0x000000),
                background: hex(0x000000),
                surface: hex(0x080809),
                surface_secondary: hex(0x141416),

                row_hover: hex_alpha(0xFFFFFF, 0.045),
                nav_hover: hex(0x141416),
                nav_selected: hex(0x242426),
                backdrop: hex_alpha(0x000000, 0.72),

                text_primary: hex(0xEDEDEF),
                text_secondary: hex(0x9A9AA0),
                text_tertiary: hex(0x626268),

                accent: hex(0xE4E4E7),
                accent_foreground: hex(0x09090B),
                accent_soft: hex_alpha(0xFFFFFF, 0.10),
                success: hex(0x22C55E),
                warning: hex(0xF59E0B),
                info: hex(0x38BDF8),
                danger: hex(0xEF4444),

                border: hex(0x262629),
                hairline: hex(0x1A1A1C),

                radius_sm: px(3.),
                radius_md: px(5.),
                radius_lg: px(8.),
                title_bar_height: px(40.),
                rail_width: px(48.),
                sidebar_width: px(224.),
                status_bar_height: px(26.),
            },
            ThemePreset::Graphite => Self {
                preset,
                name: preset.name().into(),
                description: preset.description().into(),
                is_dark: preset.is_dark(),
                chrome: hex(0x121317),
                background: hex(0x0A0C10),
                surface: hex(0x121317),
                surface_secondary: hex(0x1D2027),

                row_hover: hex_alpha(0xECEEF2, 0.045),
                nav_hover: hex(0x16181D),
                nav_selected: hex(0x1D2027),
                backdrop: hex_alpha(0x000000, 0.55),

                text_primary: hex(0xECEEF2),
                text_secondary: hex(0xADB4C2),
                text_tertiary: hex(0x747B8B),

                accent: hex(0x4E74F8),
                accent_foreground: hex(0xFFFFFF),
                accent_soft: hex_alpha(0x4E74F8, 0.16),
                success: hex(0x25E192),
                warning: hex(0xFFCC56),
                info: hex(0x23C4F8),
                danger: hex(0xE5484D),

                border: hex(0x23262E),
                hairline: hex(0x1A1D24),

                radius_sm: px(3.),
                radius_md: px(5.),
                radius_lg: px(8.),
                title_bar_height: px(40.),
                rail_width: px(48.),
                sidebar_width: px(224.),
                status_bar_height: px(26.),
            },
            ThemePreset::DefaultDark => Self {
                preset,
                name: preset.name().into(),
                description: preset.description().into(),
                is_dark: preset.is_dark(),
                chrome: hex(0x161618),
                background: hex(0x1C1C1E),
                surface: hex(0x242426),
                surface_secondary: hex(0x2C2C2E),

                row_hover: hex_alpha(0xF5F5F7, 0.05),
                nav_hover: hex(0x252528),
                nav_selected: hex(0x2E2E32),
                backdrop: hex_alpha(0x000000, 0.52),

                text_primary: hex(0xF5F5F7),
                text_secondary: hex(0xA1A1A6),
                text_tertiary: hex(0x787880),

                accent: hex(0x3B82F6),
                accent_foreground: hex(0xFFFFFF),
                accent_soft: hex_alpha(0x3B82F6, 0.18),
                success: hex(0x22C55E),
                warning: hex(0xF59E0B),
                info: hex(0x38BDF8),
                danger: hex(0xEF4444),

                border: hex(0x3A3A3C),
                hairline: hex(0x2A2A2D),

                radius_sm: px(4.),
                radius_md: px(6.),
                radius_lg: px(10.),
                title_bar_height: px(40.),
                rail_width: px(48.),
                sidebar_width: px(224.),
                status_bar_height: px(26.),
            },
            ThemePreset::DefaultLight => Self {
                preset,
                name: preset.name().into(),
                description: preset.description().into(),
                is_dark: preset.is_dark(),
                chrome: hex(0xF1F3F5),
                background: hex(0xF8F9FA),
                surface: hex(0xFFFFFF),
                surface_secondary: hex(0xEEF0F3),

                row_hover: hex_alpha(0x09090B, 0.04),
                nav_hover: hex(0xE8EAEE),
                nav_selected: hex(0xE2E5EB),
                backdrop: hex_alpha(0x09090B, 0.28),

                text_primary: hex(0x09090B),
                text_secondary: hex(0x52525B),
                text_tertiary: hex(0x71717A),

                accent: hex(0x2563EB),
                accent_foreground: hex(0xFFFFFF),
                accent_soft: hex_alpha(0x2563EB, 0.12),
                success: hex(0x16A34A),
                warning: hex(0xD97706),
                info: hex(0x0284C7),
                danger: hex(0xDC2626),

                border: hex(0xE4E4E7),
                hairline: hex(0xE8E9EC),

                radius_sm: px(4.),
                radius_md: px(6.),
                radius_lg: px(10.),
                title_bar_height: px(40.),
                rail_width: px(48.),
                sidebar_width: px(224.),
                status_bar_height: px(26.),
            },
            ThemePreset::GraphiteLight => Self {
                preset,
                name: preset.name().into(),
                description: preset.description().into(),
                is_dark: preset.is_dark(),
                chrome: hex(0xF9F9FB),
                background: hex(0xFCFCFD),
                surface: hex(0xFFFFFF),
                surface_secondary: hex(0xEFF0F3),

                row_hover: hex_alpha(0x1E1F24, 0.04),
                nav_hover: hex(0xEFF0F3),
                nav_selected: hex(0xE7E8EC),
                backdrop: hex_alpha(0x1E1F24, 0.25),

                text_primary: hex(0x1E1F24),
                text_secondary: hex(0x62636C),
                text_tertiary: hex(0x80828D),

                accent: hex(0x4E74F8),
                accent_foreground: hex(0xFFFFFF),
                accent_soft: hex_alpha(0x4E74F8, 0.12),
                success: hex(0x1EB475),
                warning: hex(0xD99A00),
                info: hex(0x0EA5D9),
                danger: hex(0xE5484D),

                border: hex(0xE0E1E6),
                hairline: hex(0xEFF0F3),

                radius_sm: px(3.),
                radius_md: px(5.),
                radius_lg: px(8.),
                title_bar_height: px(40.),
                rail_width: px(48.),
                sidebar_width: px(224.),
                status_bar_height: px(26.),
            },
            ThemePreset::MidnightBlue => Self {
                preset,
                name: preset.name().into(),
                description: preset.description().into(),
                is_dark: preset.is_dark(),
                chrome: hex(0x0B1120),
                background: hex(0x0F172A),
                surface: hex(0x162033),
                surface_secondary: hex(0x1E293B),

                row_hover: hex_alpha(0xF1F5F9, 0.05),
                nav_hover: hex(0x162033),
                nav_selected: hex(0x1E293B),
                backdrop: hex_alpha(0x020617, 0.6),

                text_primary: hex(0xF1F5F9),
                text_secondary: hex(0x94A3B8),
                text_tertiary: hex(0x64748B),

                accent: hex(0x60A5FA),
                accent_foreground: hex(0x0F172A),
                accent_soft: hex_alpha(0x60A5FA, 0.16),
                success: hex(0x34D399),
                warning: hex(0xFBBF24),
                info: hex(0x38BDF8),
                danger: hex(0xF87171),

                border: hex(0x334155),
                hairline: hex(0x1E293B),

                radius_sm: px(4.),
                radius_md: px(6.),
                radius_lg: px(10.),
                title_bar_height: px(40.),
                rail_width: px(48.),
                sidebar_width: px(224.),
                status_bar_height: px(26.),
            },
            ThemePreset::Nord => Self {
                preset,
                name: preset.name().into(),
                description: preset.description().into(),
                is_dark: preset.is_dark(),
                chrome: hex(0x272C36),
                background: hex(0x2E3440),
                surface: hex(0x353C4A),
                surface_secondary: hex(0x3B4252),

                row_hover: hex_alpha(0xECEFF4, 0.05),
                nav_hover: hex(0x353C4A),
                nav_selected: hex(0x434C5E),
                backdrop: hex_alpha(0x1D2129, 0.55),

                text_primary: hex(0xECEFF4),
                text_secondary: hex(0xD8DEE9),
                text_tertiary: hex(0x9AA5B8),

                accent: hex(0x88C0D0),
                accent_foreground: hex(0x2E3440),
                accent_soft: hex_alpha(0x88C0D0, 0.18),
                success: hex(0xA3BE8C),
                warning: hex(0xEBCB8B),
                info: hex(0x81A1C1),
                danger: hex(0xBF616A),

                border: hex(0x4C566A),
                hairline: hex(0x3B4252),

                radius_sm: px(4.),
                radius_md: px(6.),
                radius_lg: px(10.),
                title_bar_height: px(40.),
                rail_width: px(48.),
                sidebar_width: px(224.),
                status_bar_height: px(26.),
            },
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_preset(ThemePreset::Obsidian)
    }
}

fn default_true() -> bool {
    true
}

/// JSON-serializable custom theme or preset override stored in `themes.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CustomThemeSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub is_dark: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chrome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_secondary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_hover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav_hover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav_selected: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_primary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_secondary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_tertiary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_foreground: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_soft: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub danger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hairline: Option<String>,
}

impl CustomThemeSpec {
    pub fn apply_to(&self, mut theme: Theme) -> Theme {
        if !self.name.trim().is_empty() {
            theme.name = self.name.trim().to_string();
        }
        if !self.description.trim().is_empty() {
            theme.description = self.description.trim().to_string();
        }
        theme.is_dark = self.is_dark;

        let apply = |slot: &mut Hsla, raw: &Option<String>| {
            if let Some(s) = raw {
                if let Some(c) = parse_hex_hsla(s) {
                    *slot = c;
                }
            }
        };

        apply(&mut theme.chrome, &self.chrome);
        apply(&mut theme.background, &self.background);
        apply(&mut theme.surface, &self.surface);
        apply(&mut theme.surface_secondary, &self.surface_secondary);
        apply(&mut theme.row_hover, &self.row_hover);
        apply(&mut theme.nav_hover, &self.nav_hover);
        apply(&mut theme.nav_selected, &self.nav_selected);
        apply(&mut theme.backdrop, &self.backdrop);
        apply(&mut theme.text_primary, &self.text_primary);
        apply(&mut theme.text_secondary, &self.text_secondary);
        apply(&mut theme.text_tertiary, &self.text_tertiary);
        apply(&mut theme.accent, &self.accent);
        apply(&mut theme.accent_foreground, &self.accent_foreground);
        apply(&mut theme.accent_soft, &self.accent_soft);
        apply(&mut theme.success, &self.success);
        apply(&mut theme.warning, &self.warning);
        apply(&mut theme.info, &self.info);
        apply(&mut theme.danger, &self.danger);
        apply(&mut theme.border, &self.border);
        apply(&mut theme.hairline, &self.hairline);
        theme
    }

    pub fn to_theme(&self) -> Theme {
        let base = if self.is_dark {
            Theme::from_preset(ThemePreset::Obsidian)
        } else {
            Theme::from_preset(ThemePreset::DefaultLight)
        };
        self.apply_to(base)
    }
}

/// User-editable `themes.json` configuration file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemesFile {
    #[serde(default = "default_active_theme")]
    pub active_theme: String,
    #[serde(default)]
    pub custom_themes: Vec<CustomThemeSpec>,
}

fn default_active_theme() -> String {
    ThemePreset::Obsidian.name().to_string()
}

impl Default for ThemesFile {
    fn default() -> Self {
        Self {
            active_theme: default_active_theme(),
            custom_themes: vec![CustomThemeSpec {
                name: "Tokyo Night".into(),
                description: "Custom theme example — edit or duplicate in themes.json".into(),
                is_dark: true,
                chrome: Some("#16161E".into()),
                background: Some("#1A1B26".into()),
                surface: Some("#1F2335".into()),
                surface_secondary: Some("#292E42".into()),
                nav_hover: Some("#24283B".into()),
                nav_selected: Some("#292E42".into()),
                text_primary: Some("#C0CAF5".into()),
                text_secondary: Some("#A9B1D6".into()),
                text_tertiary: Some("#565F89".into()),
                accent: Some("#7AA2F7".into()),
                accent_foreground: Some("#15161E".into()),
                accent_soft: Some("#7AA2F729".into()),
                border: Some("#3B4261".into()),
                hairline: Some("#24283B".into()),
                ..Default::default()
            }],
        }
    }
}

impl ThemesFile {
    pub fn path() -> PathBuf {
        Config::dir().join("themes.json")
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        serde_json::from_str::<Self>(raw).map_err(|e| format!("Invalid themes JSON: {e}"))
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize themes: {e}"))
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
        std::fs::write(&path, json).map_err(|e| format!("Cannot write themes: {e}"))
    }

    pub fn all_themes(&self) -> Vec<Theme> {
        let mut out = Vec::new();
        for preset in ThemePreset::ALL {
            let mut t = Theme::from_preset(preset);
            if let Some(override_spec) = self
                .custom_themes
                .iter()
                .find(|c| c.name.trim().eq_ignore_ascii_case(preset.name()))
            {
                t = override_spec.apply_to(t);
            }
            out.push(t);
        }
        for spec in &self.custom_themes {
            let name = spec.name.trim();
            if name.is_empty()
                || ThemePreset::ALL
                    .iter()
                    .any(|p| p.name().eq_ignore_ascii_case(name))
            {
                continue;
            }
            out.push(spec.to_theme());
        }
        out
    }

    pub fn resolve_active(&self) -> Theme {
        let all = self.all_themes();
        all.iter()
            .find(|t| t.name.eq_ignore_ascii_case(self.active_theme.trim()))
            .cloned()
            .unwrap_or_else(|| all.into_iter().next().unwrap_or_default())
    }
}

/// Synchronize `gpui-component`'s global `Theme` with Zem's active `Theme`.
pub fn sync_gpui_component_theme(theme: &Theme, cx: &mut gpui::App) {
    if !cx.has_global::<gpui_component::Theme>() {
        return;
    }
    let gc = gpui_component::Theme::global_mut(cx);
    gc.mode = if theme.is_dark {
        gpui_component::ThemeMode::Dark
    } else {
        gpui_component::ThemeMode::Light
    };
    gc.colors.background = theme.background;
    gc.colors.foreground = theme.text_primary;
    gc.colors.muted = theme.surface_secondary;
    gc.colors.muted_foreground = theme.text_tertiary;
    gc.colors.border = theme.border;
    gc.colors.input = theme.border;
    gc.colors.ring = theme.accent;
    gc.colors.selection = theme.accent_soft;
    gc.colors.caret = theme.text_primary;
    gc.colors.primary = theme.accent;
    gc.colors.primary_foreground = theme.accent_foreground;
    gc.colors.secondary = theme.surface_secondary;
    gc.colors.secondary_foreground = theme.text_primary;
    gc.colors.accent = theme.nav_selected;
    gc.colors.accent_foreground = theme.text_primary;
    gc.colors.popover = theme.surface;
    gc.colors.popover_foreground = theme.text_primary;
    gc.colors.danger = theme.danger;
    gc.colors.info = theme.info;
    gc.colors.scrollbar = theme.chrome;
    gc.colors.scrollbar_thumb = theme.border;
    gc.colors.scrollbar_thumb_hover = theme.text_tertiary;
}

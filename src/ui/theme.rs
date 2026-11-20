use gpui::{Hsla, Pixels, px, rgb};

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

/// FluxDown-inspired built-in theme presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemePreset {
    /// FluxDown's signature near-black three-layer neutral console theme with signal blue accent.
    Graphite,
    /// FluxDown default dark theme (macOS/Apple-inspired charcoal neutrals + blue).
    DefaultDark,
    /// FluxDown default light theme (crisp white surface over cool gray canvas).
    DefaultLight,
    /// Paper-toned light counterpart to Graphite.
    GraphiteLight,
    /// Deep slate-blue dark theme.
    MidnightBlue,
    /// Arctic Nord palette.
    Nord,
}

impl ThemePreset {
    pub const ALL: [Self; 6] = [
        Self::Graphite,
        Self::DefaultDark,
        Self::DefaultLight,
        Self::GraphiteLight,
        Self::MidnightBlue,
        Self::Nord,
    ];

    pub const fn name(self) -> &'static str {
        match self {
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
            Self::Graphite | Self::DefaultDark | Self::MidnightBlue | Self::Nord
        )
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Graphite => Self::DefaultDark,
            Self::DefaultDark => Self::DefaultLight,
            Self::DefaultLight => Self::GraphiteLight,
            Self::GraphiteLight => Self::MidnightBlue,
            Self::MidnightBlue => Self::Nord,
            Self::Nord => Self::Graphite,
        }
    }
}

/// Complete FluxDown-inspired semantic theme tokens for Zem.
#[derive(Clone, Debug)]
pub struct Theme {
    pub preset: ThemePreset,

    // ── Surface hierarchy (FluxDown 3-layer model) ────────────────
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

    // ── Geometry & density tokens (matching FluxDown) ─────────────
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
            ThemePreset::Graphite => Self {
                preset,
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
        Self::from_preset(ThemePreset::Graphite)
    }
}

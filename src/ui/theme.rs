use gpui::Hsla;

/// Convert a hex color string (e.g., "#282c33") to GPUI's Hsla.
/// This is done at runtime for readability; all conversions go through RGB → HSL.
pub fn hex(hex: &str) -> Hsla {
    let hex = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0) as f32 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0) as f32 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0) as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;

    if (max - min).abs() < f32::EPSILON {
        return Hsla {
            h: 0.0,
            s: 0.0,
            l,
            a: 1.0,
        };
    }

    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };

    let h = if (max - r).abs() < f32::EPSILON {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };

    Hsla {
        h: h / 6.0,
        s,
        l,
        a: 1.0,
    }
}

/// A complete theme definition for the Zem UI.
/// Matches Zed's One Dark palette by default, but all values are configurable.
#[derive(Clone, Debug)]
pub struct Theme {
    /// Main editor/content background
    pub bg_primary: Hsla,
    /// Sidebar and panel backgrounds
    pub bg_secondary: Hsla,
    /// Title bar background
    pub bg_titlebar: Hsla,
    /// Status bar background
    pub bg_statusbar: Hsla,
    /// Tab bar background
    pub bg_tabbar: Hsla,
    /// Hover/selection state background
    pub bg_hover: Hsla,
    /// Active/selected item background
    pub bg_active: Hsla,
    /// Command palette overlay background
    pub bg_overlay: Hsla,

    /// Primary foreground text
    pub fg_primary: Hsla,
    /// Secondary/muted text
    pub fg_muted: Hsla,
    /// Disabled text
    pub fg_disabled: Hsla,

    /// Primary accent color (blue — links, active states)
    pub accent: Hsla,
    /// Success/green accent
    pub accent_green: Hsla,
    /// Warning/purple accent
    pub accent_purple: Hsla,
    /// Info/teal accent
    pub accent_teal: Hsla,
    /// Error/red
    pub accent_red: Hsla,
    /// Warning/yellow
    pub accent_yellow: Hsla,

    /// Border colors
    pub border: Hsla,
    /// Lighter border for separators
    pub border_light: Hsla,

    /// Scrollbar
    pub scrollbar_thumb: Hsla,
    pub scrollbar_track: Hsla,
}

impl Theme {
    /// The default "One Dark" theme matching Zed's default appearance.
    pub fn one_dark() -> Self {
        Self {
            bg_primary: hex("#282c33"),
            bg_secondary: hex("#21252b"),
            bg_titlebar: hex("#21252b"),
            bg_statusbar: hex("#21252b"),
            bg_tabbar: hex("#21252b"),
            bg_hover: hex("#2c313a"),
            bg_active: hex("#2c313a"),
            bg_overlay: hex("#1e2127"),

            fg_primary: hex("#abb2bf"),
            fg_muted: hex("#5d636f"),
            fg_disabled: hex("#3e4451"),

            accent: hex("#73ade9"),
            accent_green: hex("#a1c181"),
            accent_purple: hex("#b477cf"),
            accent_teal: hex("#6eb4bf"),
            accent_red: hex("#e06c75"),
            accent_yellow: hex("#e5c07b"),

            border: hex("#181a1f"),
            border_light: hex("#2c313a"),

            scrollbar_thumb: hex("#3e4451"),
            scrollbar_track: hex("#21252b"),
        }
    }

    /// A lighter theme option.
    pub fn one_light() -> Self {
        Self {
            bg_primary: hex("#fafafa"),
            bg_secondary: hex("#f0f0f0"),
            bg_titlebar: hex("#e8e8e8"),
            bg_statusbar: hex("#e8e8e8"),
            bg_tabbar: hex("#f0f0f0"),
            bg_hover: hex("#e8e8e8"),
            bg_active: hex("#d4d4d4"),
            bg_overlay: hex("#ffffff"),

            fg_primary: hex("#383a42"),
            fg_muted: hex("#a0a1a7"),
            fg_disabled: hex("#c8c8c8"),

            accent: hex("#4078f2"),
            accent_green: hex("#50a14f"),
            accent_purple: hex("#a626a4"),
            accent_teal: hex("#0184bc"),
            accent_red: hex("#e45649"),
            accent_yellow: hex("#c18401"),

            border: hex("#d4d4d4"),
            border_light: hex("#e8e8e8"),

            scrollbar_thumb: hex("#c8c8c8"),
            scrollbar_track: hex("#f0f0f0"),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::one_dark()
    }
}

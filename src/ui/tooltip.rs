use gpui::prelude::*;
use gpui::*;

use super::h_flex;
use super::theme::Theme;

/// Zed-style themed hover tooltip with optional keyboard shortcut badge.
pub struct Tooltip {
    title: SharedString,
    shortcut: Option<SharedString>,
    bg: Hsla,
    border: Hsla,
    text: Hsla,
    muted: Hsla,
    badge_bg: Hsla,
    radius: Pixels,
}

impl Tooltip {
    /// Build a plain text tooltip callback for `.tooltip(...)`.
    pub fn text(
        title: impl Into<SharedString>,
        theme: &Theme,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        Self::build(title.into(), None, theme)
    }

    /// Build a tooltip callback with a trailing keyboard shortcut badge.
    pub fn with_shortcut(
        title: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
        theme: &Theme,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let sc: SharedString = shortcut.into();
        let shortcut_opt = if sc.trim().is_empty() { None } else { Some(sc) };
        Self::build(title.into(), shortcut_opt, theme)
    }

    fn build(
        title: SharedString,
        shortcut: Option<SharedString>,
        theme: &Theme,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let bg = theme.chrome;
        let border = theme.border;
        let text = theme.text_primary;
        let muted = theme.text_tertiary;
        let badge_bg = theme.surface_secondary;
        let radius = theme.radius_md;

        move |_, cx| {
            let title = title.clone();
            let shortcut = shortcut.clone();
            cx.new(move |_| Self {
                title,
                shortcut,
                bg,
                border,
                text,
                muted,
                badge_bg,
                radius,
            })
            .into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .pl(px(10.))
            .pt(px(16.))
            .child(
                h_flex()
                    .px(px(8.))
                    .py(px(4.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(self.radius)
                    .bg(self.bg)
                    .border_1()
                    .border_color(self.border)
                    .shadow_md()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .whitespace_nowrap()
                            .text_color(self.text)
                            .child(self.title.clone()),
                    )
                    .when_some(self.shortcut.clone(), |this, sc| {
                        this.child(
                            div()
                                .px(px(4.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(self.badge_bg)
                                .text_size(px(10.))
                                .whitespace_nowrap()
                                .text_color(self.muted)
                                .child(sc),
                        )
                    }),
            )
    }
}

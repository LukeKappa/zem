use gpui::prelude::*;
use gpui::*;
use crate::ui::workspace::Workspace;
use super::{theme::Theme, h_flex, v_flex};

/// Bottom status bar.
pub struct StatusBar {
    workspace: Model<Workspace>,
    theme: Theme,
    account_name: SharedString,
    is_connected: bool,
    total_emails: usize,
    unread_count: usize,
    last_sync: SharedString,
}

impl StatusBar {
    pub fn new(workspace: Model<Workspace>, theme: Theme) -> Self {
        Self {
            theme,
            account_name: "you@example.com".into(),
            is_connected: true,
            total_emails: 847,
            unread_count: 12,
            last_sync: "Just now".into(),
        }
    }

    #[allow(dead_code)]
    pub fn set_connected(&mut self, connected: bool) {
        self.is_connected = connected;
    }

    fn status_text(&self, text: &str) -> Div {
        div()
            .text_size(px(11.))
            .text_color(self.theme.fg_muted)
            .child(SharedString::from(text.to_string()))
    }

    fn separator(&self) -> Div {
        div()
            .w(px(1.))
            .h(px(12.))
            .bg(self.theme.border_light)
    }
}

impl Render for StatusBar {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let status_color = if self.is_connected { theme.accent_green } else { theme.accent_red };
        let status_text = if self.is_connected { "IMAP Connected" } else { "Disconnected" };

        h_flex()
            .id("statusbar")
            .w_full()
            .h(px(24.))
            .bg(theme.bg_statusbar)
            .border_t_1()
            .border_color(theme.border)
            .px(px(12.))
            .items_center()
            .justify_between()
            // Left
            .child(
                h_flex()
                    .gap(px(12.))
                    .items_center()
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(status_color))
                            .child(self.status_text(status_text)),
                    )
                    .child(self.separator())
                    .child(self.status_text(&self.account_name.to_string())),
            )
            // Right
            .child(
                h_flex()
                    .gap(px(12.))
                    .items_center()
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.accent)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(SharedString::from(self.unread_count.to_string())),
                            )
                            .child(self.status_text("unread")),
                    )
                    .child(self.separator())
                    .child(self.status_text(&format!("{} emails", self.total_emails)))
                    .child(self.separator())
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .child(self.status_text("Synced:"))
                            .child(self.status_text(&self.last_sync.to_string())),
                    ),
            )
    }
}

use gpui::prelude::*;
use gpui::*;

use super::h_flex;
use super::workspace::Workspace;

/// FluxDown-style compact 26px bottom status bar.
/// Shows connection state, active account, live status/error message, unread/total counts,
/// active theme preset, and one-click manual sync.
pub struct StatusBar {
    workspace: Entity<Workspace>,
}

impl StatusBar {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

impl Render for StatusBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let connected = ws.connected;
        let is_demo = ws.is_demo_mode;
        let account: SharedString = ws.config.account.email.clone().into();
        let status_msg: SharedString = ws.status_message.clone().into();
        let last_error = ws.last_error.clone();
        let unread = ws.total_unread();
        let total = ws.total_in_folder();
        let theme_name: SharedString = theme.preset.name().into();

        let ws_sync = self.workspace.clone();
        let ws_theme = self.workspace.clone();

        let dot_color = if connected {
            theme.success
        } else if is_demo {
            theme.info
        } else {
            theme.danger
        };

        let conn_label = if connected {
            "IMAP Connected"
        } else if is_demo {
            "Preview"
        } else {
            "Offline"
        };

        let sep = || div().w(px(1.)).h(px(11.)).bg(theme.border);

        h_flex()
            .id("statusbar")
            .w_full()
            .h(theme.status_bar_height)
            .flex_shrink_0()
            .px(px(12.))
            .items_center()
            .justify_between()
            .bg(theme.chrome)
            .border_t_1()
            .border_color(theme.hairline)
            // Left: connection + account + status/error
            .child(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .overflow_x_hidden()
                    .child(
                        h_flex()
                            .gap(px(5.))
                            .items_center()
                            .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_secondary)
                                    .child(conn_label),
                            ),
                    )
                    .child(sep())
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_tertiary)
                            .child(account),
                    )
                    .child(sep())
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if last_error.is_some() && !is_demo {
                                theme.danger
                            } else {
                                theme.text_tertiary
                            })
                            .whitespace_nowrap()
                            .overflow_x_hidden()
                            .child(if let Some(err) = last_error.filter(|_| !is_demo) {
                                SharedString::from(err)
                            } else {
                                status_msg
                            }),
                    ),
            )
            // Right: counts + theme + sync trigger
            .child(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .flex_shrink_0()
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.accent)
                                    .child(SharedString::from(unread.to_string())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .child("unread"),
                            ),
                    )
                    .child(sep())
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_tertiary)
                            .child(SharedString::from(format!("{total} messages"))),
                    )
                    .child(sep())
                    .child(
                        div()
                            .id("status-theme-cycle")
                            .px(px(5.))
                            .rounded(theme.radius_sm)
                            .cursor_pointer()
                            .text_size(px(11.))
                            .text_color(theme.text_tertiary)
                            .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                            .on_click(move |_, _, cx| {
                                ws_theme.update(cx, |w, cx| w.cycle_theme(cx));
                            })
                            .child(theme_name),
                    )
                    .child(sep())
                    .child(
                        div()
                            .id("status-sync-now")
                            .px(px(5.))
                            .rounded(theme.radius_sm)
                            .cursor_pointer()
                            .text_size(px(11.))
                            .text_color(theme.text_secondary)
                            .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                            .on_click(move |_, _, cx| {
                                ws_sync.update(cx, |w, cx| w.force_sync(cx));
                            })
                            .child("↻ Sync"),
                    ),
            )
    }
}

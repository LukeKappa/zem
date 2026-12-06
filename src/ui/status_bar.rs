use gpui::prelude::*;
use gpui::*;

use super::h_flex;
use super::icons::{IconName, icon};
use super::keybinds::KeybindAction;
use super::tooltip::Tooltip;
use super::workspace::{Workspace, format_sync_status, now_epoch_secs};

/// Compact 26px bottom status bar.
/// Left: connection state, active account, clickable sync state (`Synced (X mins ago)`).
/// Right: unread/total counts and active theme.
pub struct StatusBar {
    workspace: Entity<Workspace>,
}

impl StatusBar {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(30))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self { workspace }
    }
}

impl Render for StatusBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let connected = ws.connected;
        let is_demo = ws.is_demo_mode;
        let account: SharedString = if ws.config.account.email.trim().is_empty() {
            "Not signed in".into()
        } else {
            ws.config.account.email.clone().into()
        };
        let last_error = ws.last_error.clone().filter(|_| !is_demo);
        let secs_ago = ws
            .last_synced_epoch
            .map(|ts| now_epoch_secs().saturating_sub(ts));
        let sync_label: SharedString =
            format_sync_status(ws.syncing, secs_ago, last_error.as_deref()).into();
        let has_err = last_error.is_some();
        let unread = ws.total_unread();
        let total = ws.total_in_folder();
        let theme_name: SharedString = theme.name.clone().into();
        let sync_sc = ws.keybinds.display_shortcut(KeybindAction::Sync);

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
            "Connected"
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
            // Left: connection + account + clickable sync status
            .child(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .overflow_x_hidden()
                    .child(
                        h_flex()
                            .gap(px(5.))
                            .items_center()
                            .flex_shrink_0()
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
                            .whitespace_nowrap()
                            .child(account),
                    )
                    .child(sep())
                    .child(
                        h_flex()
                            .id("status-sync-now")
                            .debug_selector(|| "status-sync-now".into())
                            .px(px(5.))
                            .py(px(1.))
                            .gap(px(4.))
                            .items_center()
                            .rounded(theme.radius_sm)
                            .cursor_pointer()
                            .text_size(px(11.))
                            .text_color(if has_err {
                                theme.danger
                            } else if ws.syncing {
                                theme.accent
                            } else {
                                theme.text_tertiary
                            })
                            .whitespace_nowrap()
                            .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                            .tooltip(Tooltip::with_shortcut(
                                "Sync mailbox now",
                                sync_sc,
                                &theme,
                            ))
                            .on_click(move |_, _, cx| {
                                ws_sync.update(cx, |w, cx| w.force_sync(cx));
                            })
                            .child(icon(
                                IconName::Refresh,
                                px(11.),
                                if has_err {
                                    theme.danger
                                } else if ws.syncing {
                                    theme.accent
                                } else {
                                    theme.text_tertiary
                                },
                            ))
                            .child(sync_label),
                    ),
            )
            // Right: counts + theme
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
                        h_flex()
                            .id("status-theme-cycle")
                            .debug_selector(|| "status-theme-cycle".into())
                            .px(px(5.))
                            .gap(px(4.))
                            .items_center()
                            .rounded(theme.radius_sm)
                            .cursor_pointer()
                            .text_size(px(11.))
                            .text_color(theme.text_tertiary)
                            .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                            .tooltip(Tooltip::text("Click to cycle theme", &theme))
                            .on_click(move |_, _, cx| {
                                ws_theme.update(cx, |w, cx| w.cycle_theme(cx));
                            })
                            .child(icon(IconName::Palette, px(11.), theme.text_tertiary))
                            .child(theme_name),
                    ),
            )
    }
}

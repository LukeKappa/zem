use gpui::prelude::*;
use gpui::*;

use super::workspace::{ActiveRoute, MailFilter, Workspace};
use super::{h_flex, v_flex};

/// FluxDown-style flat collapsible folder sidebar.
/// Flat sections separated by whitespace and 11px tertiary headers (no card borders).
/// Selected navigation rows use neutral `nav_selected` fill with an accent-colored icon.
pub struct Sidebar {
    workspace: Entity<Workspace>,
}

impl Sidebar {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

fn folder_glyph(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if lower == "inbox" {
        "↓"
    } else if lower.contains("sent") {
        "↗"
    } else if lower.contains("draft") {
        "✎"
    } else if lower.contains("archive") || lower.contains("all mail") {
        "▣"
    } else if lower.contains("spam") || lower.contains("junk") {
        "⊘"
    } else if lower.contains("trash") || lower.contains("bin") || lower.contains("deleted") {
        "⌫"
    } else if lower.contains("star") || lower.contains("flag") {
        "★"
    } else {
        "▸"
    }
}

fn folder_display_name(name: &str) -> String {
    if name.eq_ignore_ascii_case("INBOX") {
        "Inbox".into()
    } else {
        name.to_string()
    }
}

impl Render for Sidebar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        if ws.sidebar_collapsed || ws.active_route == ActiveRoute::Settings {
            return div().id("sidebar-collapsed").into_any_element();
        }

        let theme = ws.theme.clone();
        let account_email: SharedString = ws.config.account.email.clone().into();
        let account_name: SharedString = ws.config.account.name.clone().into();
        let connected = ws.connected;
        let is_demo = ws.is_demo_mode;
        let folders = ws.folders.clone();
        let selected_folder = ws.selected_folder.clone();
        let active_route = ws.active_route;
        let filter = ws.filter;

        let folder_counts: Vec<usize> = folders.iter().map(|f| ws.unread_count_for(f)).collect();
        let starred_count = ws.starred_uids.len();

        let mut mailbox_rows = v_flex().gap(px(2.));
        for (idx, folder) in folders.into_iter().enumerate() {
            let is_selected = active_route == ActiveRoute::Mail && folder == selected_folder;
            let unread = folder_counts[idx];
            let glyph = folder_glyph(&folder);
            let label: SharedString = folder_display_name(&folder).into();
            let ws_click = self.workspace.clone();
            let folder_for_click = folder.clone();

            let icon_color = if is_selected {
                theme.accent
            } else {
                theme.text_tertiary
            };
            let text_color = if is_selected {
                theme.text_primary
            } else {
                theme.text_secondary
            };

            let mut row = h_flex()
                .id(SharedString::from(format!("sidebar-folder-{idx}")))
                .w_full()
                .h(px(30.))
                .px(px(8.))
                .gap(px(8.))
                .items_center()
                .rounded(theme.radius_md)
                .cursor_pointer()
                .when(is_selected, |s| s.bg(theme.nav_selected))
                .when(!is_selected, |s| {
                    s.hover(|h| h.bg(theme.nav_hover).text_color(theme.text_primary))
                })
                .on_click(move |_, _, cx| {
                    ws_click.update(cx, |w, cx| w.select_folder(folder_for_click.clone(), cx));
                })
                .child(
                    div()
                        .w(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.5))
                        .text_color(icon_color)
                        .child(glyph),
                )
                .child(
                    div()
                        .flex_1()
                        .overflow_x_hidden()
                        .whitespace_nowrap()
                        .text_size(px(13.))
                        .font_weight(if is_selected {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(text_color)
                        .child(label),
                );

            if unread > 0 {
                row = row.child(
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(theme.radius_sm)
                        .bg(if is_selected {
                            theme.accent_soft
                        } else {
                            theme.surface_secondary
                        })
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_selected {
                            theme.accent
                        } else {
                            theme.text_tertiary
                        })
                        .child(SharedString::from(unread.to_string())),
                );
            }

            mailbox_rows = mailbox_rows.child(row);
        }

        let ws_unread = self.workspace.clone();
        let ws_starred = self.workspace.clone();
        let ws_settings = self.workspace.clone();

        v_flex()
            .id("sidebar")
            .w(theme.sidebar_width)
            .h_full()
            .flex_shrink_0()
            .bg(theme.chrome)
            .border_r_1()
            .border_color(theme.hairline)
            .px(px(8.))
            .py(px(10.))
            .gap(px(14.))
            .overflow_y_scroll()
            // Account block
            .child(
                h_flex()
                    .id("sidebar-account-card")
                    .w_full()
                    .px(px(8.))
                    .py(px(7.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(theme.radius_md)
                    .bg(theme.nav_hover)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.nav_selected))
                    .on_click(move |_, _, cx| {
                        ws_settings.update(cx, |w, cx| w.set_route(ActiveRoute::Settings, cx));
                    })
                    .child(
                        div()
                            .w(px(26.))
                            .h(px(26.))
                            .rounded_full()
                            .bg(theme.accent_soft)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.accent)
                            .child(
                                account_name
                                    .chars()
                                    .next()
                                    .unwrap_or('Z')
                                    .to_uppercase()
                                    .to_string(),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .overflow_x_hidden()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .whitespace_nowrap()
                                            .overflow_x_hidden()
                                            .child(account_name),
                                    )
                                    .child(
                                        div()
                                            .w(px(6.))
                                            .h(px(6.))
                                            .rounded_full()
                                            .flex_shrink_0()
                                            .bg(if connected {
                                                theme.success
                                            } else {
                                                theme.warning
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .whitespace_nowrap()
                                    .overflow_x_hidden()
                                    .child(account_email),
                            ),
                    ),
            )
            // Mailboxes section
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(2.))
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_tertiary)
                            .child("MAILBOXES"),
                    )
                    .child(mailbox_rows),
            )
            // Views / Smart Filters section
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(2.))
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_tertiary)
                            .child("VIEWS"),
                    )
                    .child(
                        h_flex()
                            .id("sidebar-view-unread")
                            .w_full()
                            .h(px(30.))
                            .px(px(8.))
                            .gap(px(8.))
                            .items_center()
                            .rounded(theme.radius_md)
                            .cursor_pointer()
                            .when(filter == MailFilter::Unread, |s| s.bg(theme.nav_selected))
                            .when(filter != MailFilter::Unread, |s| {
                                s.hover(|h| h.bg(theme.nav_hover))
                            })
                            .on_click(move |_, _, cx| {
                                ws_unread.update(cx, |w, cx| {
                                    let next = if w.filter == MailFilter::Unread {
                                        MailFilter::All
                                    } else {
                                        MailFilter::Unread
                                    };
                                    w.set_filter(next, cx);
                                });
                            })
                            .child(
                                div()
                                    .w(px(16.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.))
                                    .text_color(theme.info)
                                    .child("●"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(13.))
                                    .text_color(theme.text_secondary)
                                    .child("Unread Only"),
                            ),
                    )
                    .child(
                        h_flex()
                            .id("sidebar-view-starred")
                            .w_full()
                            .h(px(30.))
                            .px(px(8.))
                            .gap(px(8.))
                            .items_center()
                            .rounded(theme.radius_md)
                            .cursor_pointer()
                            .when(active_route == ActiveRoute::Starred, |s| {
                                s.bg(theme.nav_selected)
                            })
                            .when(active_route != ActiveRoute::Starred, |s| {
                                s.hover(|h| h.bg(theme.nav_hover))
                            })
                            .on_click(move |_, _, cx| {
                                ws_starred.update(cx, |w, cx| {
                                    w.set_route(ActiveRoute::Starred, cx);
                                });
                            })
                            .child(
                                div()
                                    .w(px(16.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.))
                                    .text_color(theme.warning)
                                    .child("★"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(13.))
                                    .text_color(theme.text_secondary)
                                    .child("Starred"),
                            )
                            .when(starred_count > 0, |this| {
                                this.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(theme.text_tertiary)
                                        .child(SharedString::from(starred_count.to_string())),
                                )
                            }),
                    ),
            )
            // Subtle preview-mode callout if using demo data
            .when(is_demo, |this| {
                this.child(
                    v_flex()
                        .mt(px(4.))
                        .p(px(10.))
                        .gap(px(4.))
                        .rounded(theme.radius_md)
                        .bg(theme.surface_secondary)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child("Preview Mode"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.text_tertiary)
                                .child("Configure IMAP/OAuth in Settings to load your real mailbox."),
                        ),
                )
            })
            .with_animation(
                "sidebar-expand-anim",
                Animation::new(std::time::Duration::from_millis(130))
                    .with_easing(ease_in_out),
                move |el, delta| {
                    let w = f32::from(theme.sidebar_width);
                    el.w(px(w * delta)).opacity(delta)
                },
            )
            .into_any_element()
    }
}

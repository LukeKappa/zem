use gpui::prelude::*;
use gpui::*;

use super::workspace::{ActiveRoute, MailFilter, Workspace, sender_display_name};
use super::{h_flex, v_flex};

/// FluxDown-styled email list pane sitting on the base `background` layer.
pub struct EmailList {
    workspace: Entity<Workspace>,
}

impl EmailList {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

impl Render for EmailList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let envelopes = ws.visible_envelopes();
        let selected_uid = ws.selected_email_uid.clone();
        let starred = ws.starred_uids.clone();
        let folder_title: SharedString = if ws.active_route == ActiveRoute::Starred {
            "Starred".into()
        } else if ws.selected_folder.eq_ignore_ascii_case("INBOX") {
            "Inbox".into()
        } else {
            ws.selected_folder.clone().into()
        };
        let filter_label: Option<&'static str> = match ws.filter {
            MailFilter::All => None,
            MailFilter::Unread => Some("Unread"),
            MailFilter::Starred => Some("Starred"),
        };
        let search_active = !ws.search_query.trim().is_empty();
        let count = envelopes.len();

        let mut rows = v_flex().id("email-list-scroll").flex_1().overflow_y_scroll();

        if envelopes.is_empty() {
            rows = rows.child(
                v_flex()
                    .flex_1()
                    .py(px(48.))
                    .px(px(24.))
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(22.))
                            .text_color(theme.text_tertiary)
                            .child("✉"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_secondary)
                            .child(if search_active {
                                "No matching messages"
                            } else {
                                "No messages in this folder"
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_tertiary)
                            .child(if search_active {
                                "Try a different search query or clear filters."
                            } else {
                                "Press Ctrl+R or click Sync to refresh."
                            }),
                    ),
            );
        } else {
            for (idx, env) in envelopes.into_iter().enumerate() {
                let is_selected = selected_uid.as_deref() == Some(env.id.as_str());
                let is_unread = !env.is_read;
                let is_starred = starred.contains(&env.id);

                let sender: SharedString = sender_display_name(&env.from).into();
                let subject: SharedString = if env.subject.trim().is_empty() {
                    "(No Subject)".into()
                } else {
                    env.subject.clone().into()
                };
                let date: SharedString = env.date.clone().into();
                let uid_select = env.id.clone();
                let uid_star = env.id.clone();
                let ws_select = self.workspace.clone();
                let ws_star = self.workspace.clone();

                let mut row = h_flex()
                    .id(SharedString::from(format!("email-row-{idx}")))
                    .relative()
                    .w_full()
                    .px(px(14.))
                    .py(px(10.))
                    .gap(px(10.))
                    .items_start()
                    .cursor_pointer()
                    .border_b_1()
                    .border_color(theme.hairline)
                    .when(is_selected, |s| s.bg(theme.nav_selected))
                    .when(!is_selected, |s| s.hover(|h| h.bg(theme.row_hover)))
                    .on_click(move |_, _, cx| {
                        ws_select.update(cx, |w, cx| w.select_email(uid_select.clone(), cx));
                    });

                // FluxDown crisp 2px left selection accent bar
                if is_selected {
                    row = row.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(6.))
                            .bottom(px(6.))
                            .w(px(2.5))
                            .rounded_r(theme.radius_sm)
                            .bg(theme.accent),
                    );
                }

                row = row
                    // Unread dot + star toggle column
                    .child(
                        v_flex()
                            .pt(px(3.))
                            .gap(px(6.))
                            .items_center()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .w(px(6.))
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(if is_unread {
                                        theme.accent
                                    } else {
                                        transparent_black()
                                    }),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("email-star-{idx}")))
                                    .text_size(px(11.5))
                                    .text_color(if is_starred {
                                        theme.warning
                                    } else {
                                        theme.text_tertiary
                                    })
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(move |_, _, cx| {
                                        ws_star.update(cx, |w, cx| w.toggle_star(&uid_star, cx));
                                    })
                                    .child(if is_starred { "★" } else { "☆" }),
                            ),
                    )
                    // Main text column
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(13.))
                                            .font_weight(if is_unread {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_color(theme.text_primary)
                                            .child(sender),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(11.))
                                            .text_color(if is_unread {
                                                theme.accent
                                            } else {
                                                theme.text_tertiary
                                            })
                                            .child(date),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .overflow_x_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(12.5))
                                    .font_weight(if is_unread {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if is_unread {
                                        theme.text_primary
                                    } else {
                                        theme.text_secondary
                                    })
                                    .child(subject),
                            ),
                    );

                rows = rows.child(row);
            }
        }

        v_flex()
            .id("email-list-pane")
            .w(px(360.))
            .h_full()
            .flex_shrink_0()
            .bg(theme.background)
            .border_r_1()
            .border_color(theme.hairline)
            // Compact FluxDown pane header
            .child(
                h_flex()
                    .w_full()
                    .h(px(40.))
                    .px(px(14.))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme.hairline)
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(folder_title),
                            )
                            .when_some(filter_label, |this, label| {
                                this.child(
                                    div()
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded(theme.radius_sm)
                                        .bg(theme.accent_soft)
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.accent)
                                        .child(label),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_tertiary)
                            .child(SharedString::from(format!("{count}"))),
                    ),
            )
            .child(rows)
    }
}

use gpui::prelude::*;
use gpui::*;

use super::icons::{IconName, icon};
use super::tooltip::Tooltip;
use super::workspace::{
    ActiveRoute, MailFilter, Workspace, current_utc_ymd, folder_display_name, format_display_date,
    sender_display_name, truncate_ellipsis,
};
use super::{h_flex, v_flex};

/// Fixed row height used by GPUI's `uniform_list` for O(1) viewport virtualization.
const EMAIL_ROW_HEIGHT: Pixels = px(58.);

/// Virtualized email list pane sitting on the base `background` layer.
///
/// Uses `gpui::uniform_list` so only the ~12–18 rows currently visible inside the viewport
/// are laid out and painted per frame, keeping RAM flat even on 50,000+ message mailboxes.
pub struct EmailList {
    workspace: Entity<Workspace>,
    scroll_handle: UniformListScrollHandle,
    last_folder: String,
    last_selected_uid: Option<String>,
}

impl EmailList {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        let (last_folder, last_selected_uid) = {
            let ws = workspace.read(cx);
            (ws.selected_folder.clone(), ws.selected_email_uid.clone())
        };
        cx.observe(&workspace, |this, ws, cx| {
            let (folder, selected_uid, selected_vis_ix) = {
                let ws_ref = ws.read(cx);
                (
                    ws_ref.selected_folder.clone(),
                    ws_ref.selected_email_uid.clone(),
                    ws_ref.selected_visible_index(),
                )
            };
            if this.last_folder != folder {
                this.last_folder = folder;
                this.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
            } else if this.last_selected_uid != selected_uid {
                if let Some(vis_ix) = selected_vis_ix {
                    this.scroll_handle
                        .scroll_to_item(vis_ix, ScrollStrategy::Center);
                }
            }
            this.last_selected_uid = selected_uid;
            cx.notify();
        })
        .detach();
        Self {
            workspace,
            scroll_handle: UniformListScrollHandle::new(),
            last_folder,
            last_selected_uid,
        }
    }
}

impl Render for EmailList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let today_ymd = current_utc_ymd();
        let visible_count = ws.visible_count();
        let search_active = !ws.search_query.trim().is_empty();
        let searching = ws.searching;
        let show_load_more = ws.active_route == ActiveRoute::Mail
            && ws.has_more_pages
            && !ws.is_demo_mode
            && !search_active;
        let total_rows = visible_count + usize::from(show_load_more);
        let folder_title: SharedString = if ws.active_route == ActiveRoute::Starred {
            "Starred".into()
        } else {
            folder_display_name(&ws.selected_folder).into()
        };
        let filter_label: Option<&'static str> = match ws.filter {
            MailFilter::All => None,
            MailFilter::Unread => Some("Unread"),
            MailFilter::Starred => Some("Starred"),
        };
        let count_label: SharedString = if search_active {
            if searching {
                "Searching…".into()
            } else if visible_count == 1 {
                "1 result".into()
            } else {
                format!("{visible_count} results").into()
            }
        } else if show_load_more {
            format!("{visible_count}+").into()
        } else {
            format!("{visible_count}").into()
        };

        let list_body: AnyElement = if total_rows == 0 {
            v_flex()
                .flex_1()
                .py(px(48.))
                .px(px(24.))
                .items_center()
                .justify_center()
                .gap(px(6.))
                .child(icon(IconName::Mail, px(24.), theme.text_tertiary))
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
                )
                .into_any_element()
        } else {
            let ws_for_list = self.workspace.clone();
            let list_theme = theme.clone();

            uniform_list(
                "email-list-virtual",
                total_rows,
                move |range, _window, cx| {
                    let should_load_more = {
                        let ws_ref = ws_for_list.read(cx);
                        let visible_len = ws_ref.visible_count();
                        let has_more = ws_ref.active_route == ActiveRoute::Mail
                            && ws_ref.has_more_pages
                            && !ws_ref.is_demo_mode
                            && ws_ref.search_query.trim().is_empty();
                        has_more && !ws_ref.loading_more && range.end + 15 >= visible_len
                    };

                    if should_load_more {
                        let ws_more = ws_for_list.clone();
                        cx.defer(move |cx| {
                            ws_more.update(cx, |w, cx| w.request_next_page(cx));
                        });
                    }

                    let ws_ref = ws_for_list.read(cx);
                    let visible_len = ws_ref.visible_count();
                    let loading_more = ws_ref.loading_more;
                    let selected_uid = ws_ref.selected_email_uid.as_deref();

                    let mut items = Vec::with_capacity(range.len());
                    for ix in range {
                        // Footer row for loading older pages
                        if ix >= visible_len {
                            let ws_click = ws_for_list.clone();
                            items.push(
                                h_flex()
                                    .id("email-load-more-row")
                                    .w_full()
                                    .h(EMAIL_ROW_HEIGHT)
                                    .px(px(14.))
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(12.))
                                    .text_color(list_theme.accent)
                                    .hover(|s| s.bg(list_theme.row_hover))
                                    .on_click(move |_, _, cx| {
                                        ws_click.update(cx, |w, cx| w.request_next_page(cx));
                                    })
                                    .child(if loading_more {
                                        "Loading older messages…"
                                    } else {
                                        "Load older messages"
                                    })
                                    .into_any_element(),
                            );
                            continue;
                        }

                        let Some((row_folder, env)) = ws_ref.visible_envelope_with_folder_at(ix) else {
                            continue;
                        };
                        let row_folder = row_folder.to_string();

                        let is_selected = selected_uid == Some(env.id.as_str());
                        let is_unread = !env.is_read;
                        let is_starred = ws_ref.starred_uids.contains(&env.id);

                        let sender: SharedString =
                            truncate_ellipsis(&sender_display_name(&env.from), 28).into();
                        let subject: SharedString = if env.subject.trim().is_empty() {
                            "(No Subject)".into()
                        } else {
                            truncate_ellipsis(&env.subject, 44).into()
                        };
                        let date: SharedString =
                            format_display_date(&env.raw_date, &env.date, today_ymd).into();
                        let uid_select = env.id.clone();
                        let uid_star = env.id.clone();
                        let ws_select = ws_for_list.clone();
                        let ws_star = ws_for_list.clone();

                        let mut row = h_flex()
                            .id(ix)
                            .relative()
                            .w_full()
                            .h(EMAIL_ROW_HEIGHT)
                            .px(px(14.))
                            .py(px(9.))
                            .gap(px(10.))
                            .items_start()
                            .cursor_pointer()
                            .border_b_1()
                            .border_color(list_theme.hairline)
                            .when(is_selected, |s| s.bg(list_theme.nav_selected))
                            .when(!is_selected, |s| s.hover(|h| h.bg(list_theme.row_hover)))
                            .on_click(move |_, _, cx| {
                                ws_select.update(cx, |w, cx| {
                                    w.select_email_in_folder(row_folder.clone(), uid_select.clone(), cx)
                                });
                            });

                        if is_selected {
                            row = row.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(6.))
                                    .bottom(px(6.))
                                    .w(px(2.5))
                                    .rounded_r(list_theme.radius_sm)
                                    .bg(list_theme.accent),
                            );
                        }

                        row = row
                            .child(
                                v_flex()
                                    .pt(px(3.))
                                    .gap(px(5.))
                                    .items_center()
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .w(px(6.))
                                            .h(px(6.))
                                            .rounded_full()
                                            .bg(if is_unread {
                                                list_theme.accent
                                            } else {
                                                transparent_black()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id(("email-star", ix))
                                            .cursor_pointer()
                                            .tooltip(Tooltip::text(
                                                if is_starred {
                                                    "Remove Star"
                                                } else {
                                                    "Star Message"
                                                },
                                                &list_theme,
                                            ))
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .on_click(move |_, _, cx| {
                                                ws_star.update(cx, |w, cx| {
                                                    w.toggle_star(&uid_star, cx);
                                                });
                                            })
                                            .child(icon(
                                                if is_starred {
                                                    IconName::StarFilled
                                                } else {
                                                    IconName::Star
                                                },
                                                px(12.),
                                                if is_starred {
                                                    list_theme.warning
                                                } else {
                                                    list_theme.text_tertiary
                                                },
                                            )),
                                    ),
                            )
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
                                                    .text_color(list_theme.text_primary)
                                                    .child(sender),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(11.))
                                                    .text_color(if is_unread {
                                                        list_theme.accent
                                                    } else {
                                                        list_theme.text_tertiary
                                                    })
                                                    .child(date),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(12.5))
                                            .font_weight(if is_unread {
                                                FontWeight::MEDIUM
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if is_unread {
                                                list_theme.text_primary
                                            } else {
                                                list_theme.text_secondary
                                            })
                                            .child(subject),
                                    ),
                            );

                        items.push(row.into_any_element());
                    }
                    items
                },
            )
            .track_scroll(self.scroll_handle.clone())
            .flex_1()
            .size_full()
            .into_any_element()
        };

        v_flex()
            .id("email-list-pane")
            .w(px(360.))
            .h_full()
            .flex_shrink_0()
            .bg(theme.background)
            .border_r_1()
            .border_color(theme.hairline)
            // Compact pane header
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
                            .child(count_label),
                    ),
            )
            .child(list_body)
    }
}

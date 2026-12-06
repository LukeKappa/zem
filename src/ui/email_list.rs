use gpui::prelude::*;
use gpui::*;

use crate::backend::types::{DisplayDensity, InboxCategory, InboxLayout};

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
        let is_snoozed_route = ws.active_route == ActiveRoute::Snoozed;
        let is_scheduled_route = ws.active_route == ActiveRoute::Scheduled;
        let visible_count = if is_scheduled_route {
            ws.scheduled_sends.len()
        } else if is_snoozed_route {
            ws.snoozed.len()
        } else {
            ws.visible_count()
        };
        let search_active = !ws.search_query.trim().is_empty();
        let searching = ws.searching;
        let show_load_more = ws.active_route == ActiveRoute::Mail
            && ws.has_more_pages
            && !ws.is_demo_mode
            && !search_active
            && visible_count > 0;
        let total_rows = visible_count + usize::from(show_load_more);
        let folder_title: SharedString = match ws.active_route {
            ActiveRoute::Starred => "Starred".into(),
            ActiveRoute::Snoozed => "Snoozed".into(),
            ActiveRoute::Scheduled => "Scheduled".into(),
            _ => folder_display_name(&ws.selected_folder).into(),
        };
        let show_category_tabs = ws.active_route == ActiveRoute::Mail
            && ws.selected_folder.eq_ignore_ascii_case("INBOX")
            && ws.inbox_layout == InboxLayout::Default
            && ws.filter == MailFilter::All
            && !search_active;
        let active_tab = ws.active_category_tab;
        let density = ws.display_density;
        let selected_count = ws.selected_uids.len();
        let row_height = match density {
            DisplayDensity::Default => EMAIL_ROW_HEIGHT,
            DisplayDensity::Comfortable => px(56.),
            DisplayDensity::Compact => px(46.),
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

        let list_body: AnyElement = if is_scheduled_route {
            let scheduled_items = ws.scheduled_sends.clone();
            if scheduled_items.is_empty() {
                v_flex()
                    .flex_1()
                    .py(px(48.))
                    .px(px(24.))
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .child(icon(IconName::Send, px(24.), theme.text_tertiary))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_secondary)
                            .child("No scheduled sends"),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_tertiary)
                            .child("Use Schedule in Compose to send a message later."),
                    )
                    .into_any_element()
            } else {
                let mut col = v_flex()
                    .id("scheduled-list")
                    .flex_1()
                    .size_full()
                    .overflow_y_scroll();
                for (idx, item) in scheduled_items.into_iter().enumerate() {
                    let ws_cancel = self.workspace.clone();
                    let sid = item.id;
                    let subj: SharedString = if item.subject.trim().is_empty() {
                        "(No Subject)".into()
                    } else {
                        truncate_ellipsis(&item.subject, 36).into()
                    };
                    let to_label: SharedString = format!("To: {}", truncate_ellipsis(&item.to, 26)).into();
                    let when_label: SharedString = format_epoch_relative(item.send_at_epoch).into();
                    col = col.child(
                        h_flex()
                            .id(("scheduled-row", idx))
                            .w_full()
                            .h(EMAIL_ROW_HEIGHT)
                            .px(px(12.))
                            .py(px(8.))
                            .gap(px(8.))
                            .items_center()
                            .justify_between()
                            .border_b_1()
                            .border_color(theme.hairline)
                            .hover(|s| s.bg(theme.row_hover))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .items_center()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_x_hidden()
                                                    .whitespace_nowrap()
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .child(to_label),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(10.5))
                                                    .text_color(theme.accent)
                                                    .child(when_label),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(12.))
                                            .text_color(theme.text_secondary)
                                            .child(subj),
                                    ),
                            )
                            .child(
                                div()
                                    .id(("cancel-scheduled", idx))
                                    .debug_selector(move || format!("cancel-scheduled-{idx}"))
                                    .flex_shrink_0()
                                    .px(px(8.))
                                    .py(px(4.))
                                    .rounded(theme.radius_sm)
                                    .bg(theme.surface_secondary)
                                    .border_1()
                                    .border_color(theme.border)
                                    .text_size(px(11.))
                                    .text_color(theme.text_secondary)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                                    .on_click(move |_, _, cx| {
                                        ws_cancel.update(cx, |w, cx| w.cancel_scheduled_send(sid, cx));
                                    })
                                    .child("Cancel to Draft"),
                            ),
                    );
                }
                col.into_any_element()
            }
        } else if is_snoozed_route {
            let snoozed_items = ws.snoozed.clone();
            if snoozed_items.is_empty() {
                v_flex()
                    .flex_1()
                    .py(px(48.))
                    .px(px(24.))
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .child(icon(IconName::Refresh, px(24.), theme.text_tertiary))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_secondary)
                            .child("No snoozed messages"),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_tertiary)
                            .child("Snooze a message from the viewer toolbar to resurface it later."),
                    )
                    .into_any_element()
            } else {
                let mut col = v_flex()
                    .id("snoozed-list")
                    .flex_1()
                    .size_full()
                    .overflow_y_scroll();
                for (idx, item) in snoozed_items.into_iter().enumerate() {
                    let ws_un = self.workspace.clone();
                    let ws_sel = self.workspace.clone();
                    let env_match = ws
                        .active_envelopes
                        .iter()
                        .find(|e| e.id == item.uid)
                        .cloned();
                    let title: SharedString = env_match
                        .as_ref()
                        .map(|e| truncate_ellipsis(&sender_display_name(&e.from), 24))
                        .unwrap_or_else(|| format!("{} #{}", item.folder, item.uid))
                        .into();
                    let subj: SharedString = env_match
                        .as_ref()
                        .map(|e| {
                            if e.subject.trim().is_empty() {
                                "(No Subject)".into()
                            } else {
                                truncate_ellipsis(&e.subject, 36)
                            }
                        })
                        .unwrap_or_else(|| "Snoozed message".into())
                        .into();
                    let wake_label: SharedString = format_epoch_relative(item.wake_at_epoch).into();
                    let f_sel = item.folder.clone();
                    let u_sel = item.uid.clone();
                    let f_un = item.folder.clone();
                    let u_un = item.uid.clone();
                    col = col.child(
                        h_flex()
                            .id(("snoozed-row", idx))
                            .debug_selector(move || format!("snoozed-row-{idx}"))
                            .w_full()
                            .h(EMAIL_ROW_HEIGHT)
                            .px(px(12.))
                            .py(px(8.))
                            .gap(px(8.))
                            .items_center()
                            .justify_between()
                            .border_b_1()
                            .border_color(theme.hairline)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.row_hover))
                            .on_click(move |_, _, cx| {
                                ws_sel.update(cx, |w, cx| {
                                    w.select_email_in_folder(f_sel.clone(), u_sel.clone(), cx);
                                });
                            })
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .items_center()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_x_hidden()
                                                    .whitespace_nowrap()
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(10.5))
                                                    .text_color(theme.accent)
                                                    .child(wake_label),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(12.))
                                            .text_color(theme.text_secondary)
                                            .child(subj),
                                    ),
                            )
                            .child(
                                div()
                                    .id(("unsnooze-btn", idx))
                                    .debug_selector(move || format!("unsnooze-btn-{idx}"))
                                    .flex_shrink_0()
                                    .px(px(8.))
                                    .py(px(4.))
                                    .rounded(theme.radius_sm)
                                    .bg(theme.surface_secondary)
                                    .border_1()
                                    .border_color(theme.border)
                                    .text_size(px(11.))
                                    .text_color(theme.text_secondary)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(move |_, _, cx| {
                                        ws_un.update(cx, |w, cx| w.unsnooze_email(&f_un, &u_un, cx));
                                    })
                                    .child("Unsnooze"),
                            ),
                    );
                }
                col.into_any_element()
            }
        } else if total_rows == 0 {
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
                        } else if show_category_tabs {
                            "No messages in this tab"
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
                        has_more
                            && !ws_ref.loading_more
                            && visible_len >= 20
                            && range.start > 0
                            && range.end + 6 >= visible_len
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
                                    .debug_selector(|| "email-load-more-row".into())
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
                        let is_checked = ws_ref.selected_uids.contains(&env.id);
                        let is_unread = !env.is_read;
                        let is_starred = ws_ref.starred_uids.contains(&env.id) || env.star_type.is_some();
                        let star_color = env
                            .star_type
                            .map(|s| rgb(s.color_hex()).into())
                            .unwrap_or(list_theme.warning);
                        let is_important = env.is_important;
                        let has_att = env.has_attachment;

                        let sender: SharedString =
                            truncate_ellipsis(&sender_display_name(&env.from), 24).into();
                        let subject: SharedString = if env.subject.trim().is_empty() {
                            "(No Subject)".into()
                        } else {
                            truncate_ellipsis(&env.subject, 40).into()
                        };
                        let date: SharedString =
                            format_display_date(&env.raw_date, &env.date, today_ymd).into();
                        let uid_select = env.id.clone();
                        let uid_check = env.id.clone();
                        let uid_star = env.id.clone();
                        let ws_select = ws_for_list.clone();
                        let ws_check = ws_for_list.clone();
                        let ws_star = ws_for_list.clone();

                        let mut row = h_flex()
                            .id(ix)
                            .debug_selector(move || format!("email-row-{ix}"))
                            .relative()
                            .w_full()
                            .h(row_height)
                            .px(px(12.))
                            .py(if density == DisplayDensity::Compact { px(5.) } else { px(8.) })
                            .gap(px(8.))
                            .items_start()
                            .cursor_pointer()
                            .border_b_1()
                            .border_color(list_theme.hairline)
                            .when(is_selected || is_checked, |s| s.bg(list_theme.nav_selected))
                            .when(!is_selected && !is_checked, |s| s.hover(|h| h.bg(list_theme.row_hover)))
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
                                    .pt(px(2.))
                                    .gap(px(4.))
                                    .items_center()
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id(("email-check", ix))
                                            .debug_selector(move || format!("email-check-{ix}"))
                                            .w(px(13.))
                                            .h(px(13.))
                                            .rounded(px(3.))
                                            .border_1()
                                            .border_color(if is_checked {
                                                list_theme.accent
                                            } else {
                                                list_theme.border
                                            })
                                            .bg(if is_checked {
                                                list_theme.accent
                                            } else {
                                                transparent_black()
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(9.))
                                            .text_color(gpui::white())
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .on_click(move |_, _, cx| {
                                                ws_check.update(cx, |w, cx| {
                                                    w.toggle_select_uid(&uid_check, cx);
                                                });
                                            })
                                            .when(is_checked, |s| s.child("✓")),
                                    )
                                    .child(
                                        div()
                                            .id(("email-star", ix))
                                            .debug_selector(move || format!("email-star-{ix}"))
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
                                                    star_color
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
                                            .when(is_important, |s| {
                                                s.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px(px(4.))
                                                        .rounded(px(3.))
                                                        .bg(list_theme.accent_soft)
                                                        .text_size(px(9.5))
                                                        .text_color(list_theme.accent)
                                                        .child("›"),
                                                )
                                            })
                                            .when(has_att, |s| {
                                                s.child(
                                                    div().flex_shrink_0().child(icon(
                                                        IconName::Attach,
                                                        px(11.),
                                                        list_theme.text_tertiary,
                                                    )),
                                                )
                                            })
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
            // Bulk selection toolbar when 1+ rows checked
            .when(selected_count > 0, |this| {
                let ws_all = self.workspace.clone();
                let ws_none = self.workspace.clone();
                let ws_arch = self.workspace.clone();
                let ws_del = self.workspace.clone();
                let ws_read = self.workspace.clone();
                this.child(
                    h_flex()
                        .id("bulk-selection-bar")
                        .w_full()
                        .h(px(32.))
                        .px(px(12.))
                        .gap(px(6.))
                        .items_center()
                        .bg(theme.surface_secondary)
                        .border_b_1()
                        .border_color(theme.hairline)
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(format!("{selected_count} sel")),
                        )
                        .child(
                            div()
                                .id("bulk-all")
                                .debug_selector(|| "bulk-all".into())
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .text_size(px(10.5))
                                .text_color(theme.text_secondary)
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.nav_hover))
                                .on_click(move |_, _, cx| {
                                    ws_all.update(cx, |w, cx| w.select_all_visible(cx));
                                })
                                .child("All"),
                        )
                        .child(
                            div()
                                .id("bulk-none")
                                .debug_selector(|| "bulk-none".into())
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .text_size(px(10.5))
                                .text_color(theme.text_secondary)
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.nav_hover))
                                .on_click(move |_, _, cx| {
                                    ws_none.update(cx, |w, cx| w.clear_selection(cx));
                                })
                                .child("None"),
                        )
                        .child(
                            div()
                                .id("bulk-archive")
                                .debug_selector(|| "bulk-archive".into())
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .text_size(px(10.5))
                                .text_color(theme.text_secondary)
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.nav_hover))
                                .on_click(move |_, _, cx| {
                                    ws_arch.update(cx, |w, cx| w.bulk_archive(cx));
                                })
                                .child("Archive"),
                        )
                        .child(
                            div()
                                .id("bulk-read")
                                .debug_selector(|| "bulk-read".into())
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .text_size(px(10.5))
                                .text_color(theme.text_secondary)
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.nav_hover))
                                .on_click(move |_, _, cx| {
                                    ws_read.update(cx, |w, cx| w.bulk_mark_read(true, cx));
                                })
                                .child("Read"),
                        )
                        .child(
                            div()
                                .id("bulk-delete")
                                .debug_selector(|| "bulk-delete".into())
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .text_size(px(10.5))
                                .text_color(theme.danger)
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.nav_hover))
                                .on_click(move |_, _, cx| {
                                    ws_del.update(cx, |w, cx| w.bulk_delete(cx));
                                })
                                .child("Delete"),
                        ),
                )
            })
            // Gmail Default Inbox category tabs
            .when(show_category_tabs, |this| {
                let mut tabs = h_flex()
                    .id("inbox-category-tabs")
                    .w_full()
                    .h(px(32.))
                    .px(px(8.))
                    .gap(px(4.))
                    .items_center()
                    .border_b_1()
                    .border_color(theme.hairline);
                for cat in InboxCategory::ALL {
                    let is_act = active_tab == cat;
                    let ws_cat = self.workspace.clone();
                    tabs = tabs.child(
                        div()
                            .id(("cat-tab", cat as usize))
                            .debug_selector(move || format!("cat-tab-{}", cat as usize))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(theme.radius_sm)
                            .cursor_pointer()
                            .text_size(px(11.))
                            .font_weight(if is_act {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .bg(if is_act {
                                theme.nav_selected
                            } else {
                                transparent_black()
                            })
                            .text_color(if is_act {
                                theme.text_primary
                            } else {
                                theme.text_tertiary
                            })
                            .hover(|s| s.bg(theme.nav_hover))
                            .on_click(move |_, _, cx| {
                                ws_cat.update(cx, |w, cx| w.set_category_tab(cat, cx));
                            })
                            .child(cat.label()),
                    );
                }
                this.child(tabs)
            })
            // Interactive Gmail search chips when searching
            .when(search_active, |this| {
                let ws_att = self.workspace.clone();
                let ws_unr = self.workspace.clone();
                let ws_flt = self.workspace.clone();
                this.child(
                    h_flex()
                        .id("search-chips-bar")
                        .w_full()
                        .h(px(32.))
                        .px(px(10.))
                        .gap(px(6.))
                        .items_center()
                        .border_b_1()
                        .border_color(theme.hairline)
                        .child(
                            div()
                                .id("chip-has-att")
                                .debug_selector(|| "chip-has-att".into())
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .bg(theme.surface_secondary)
                                .border_1()
                                .border_color(theme.border)
                                .text_size(px(10.5))
                                .text_color(theme.text_secondary)
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    ws_att.update(cx, |w, cx| {
                                        let q = format!("{} has:attachment", w.search_query.trim());
                                        w.set_search_query(q, cx);
                                    });
                                })
                                .child("Has attachment"),
                        )
                        .child(
                            div()
                                .id("chip-is-unread")
                                .debug_selector(|| "chip-is-unread".into())
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .bg(theme.surface_secondary)
                                .border_1()
                                .border_color(theme.border)
                                .text_size(px(10.5))
                                .text_color(theme.text_secondary)
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    ws_unr.update(cx, |w, cx| {
                                        let q = format!("{} is:unread", w.search_query.trim());
                                        w.set_search_query(q, cx);
                                    });
                                })
                                .child("Unread"),
                        )
                        .child(
                            div()
                                .id("chip-create-filter")
                                .debug_selector(|| "chip-create-filter".into())
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .bg(theme.accent_soft)
                                .text_size(px(10.5))
                                .text_color(theme.accent)
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    ws_flt.update(cx, |w, cx| w.create_filter_from_search(cx));
                                })
                                .child("+ Filter"),
                        ),
                )
            })
            .child(list_body)
    }
}

fn format_epoch_relative(target_epoch: i64) -> String {
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let diff = target_epoch - now_epoch;
    if diff <= 0 {
        "Due now".into()
    } else if diff < 3600 {
        format!("In {}m", (diff / 60).max(1))
    } else if diff < 86_400 {
        format!("In {}h", diff / 3600)
    } else {
        format!("In {}d", diff / 86_400)
    }
}

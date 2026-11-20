use gpui::prelude::*;
use gpui::*;

use super::workspace::{
    Workspace, extract_email_address, sender_display_name, sender_initials,
};
use super::{h_flex, v_flex};

/// FluxDown-styled elevated reading pane (`surface` layer) for viewing & acting on messages.
pub struct EmailViewer {
    workspace: Entity<Workspace>,
}

impl EmailViewer {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

impl Render for EmailViewer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let envelope = ws.selected_envelope();
        let body = ws.selected_body();
        let is_loading = envelope
            .as_ref()
            .and_then(|e| ws.loading_body_uid.as_ref().map(|uid| uid == &e.id))
            .unwrap_or(false);

        let Some(env) = envelope else {
            return v_flex()
                .id("email-viewer-empty")
                .flex_1()
                .h_full()
                .bg(theme.surface)
                .items_center()
                .justify_center()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(44.))
                        .h(px(44.))
                        .rounded(theme.radius_lg)
                        .bg(theme.surface_secondary)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(18.))
                        .text_color(theme.text_tertiary)
                        .child("✉"),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child("Select a message to read"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.text_tertiary)
                        .child("Press Ctrl+N to compose or Ctrl+K for commands"),
                )
                .into_any_element();
        };

        let is_starred = ws.starred_uids.contains(&env.id);
        let subject: SharedString = if env.subject.trim().is_empty() {
            "(No Subject)".into()
        } else {
            env.subject.clone().into()
        };
        let sender_name: SharedString = sender_display_name(&env.from).into();
        let sender_addr: SharedString = extract_email_address(&env.from).into();
        let initials: SharedString = sender_initials(&env.from).into();
        let to_text: SharedString = env.to.clone().into();
        let cc_text: SharedString = env.cc.clone().into();
        let date_text: SharedString = env.date.clone().into();
        let uid_for_star = env.id.clone();

        let ws_reply = self.workspace.clone();
        let ws_reply_all = self.workspace.clone();
        let ws_forward = self.workspace.clone();
        let ws_archive = self.workspace.clone();
        let ws_delete = self.workspace.clone();
        let ws_star = self.workspace.clone();

        let action_btn = |id: &'static str, label: &'static str, destructive: bool| {
            div()
                .id(id)
                .h(px(28.))
                .px(px(10.))
                .rounded(theme.radius_md)
                .bg(theme.surface_secondary)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if destructive {
                    theme.danger
                } else {
                    theme.text_secondary
                })
                .hover(move |s| {
                    s.bg(theme.nav_selected).text_color(if destructive {
                        theme.danger
                    } else {
                        theme.text_primary
                    })
                })
                .child(label)
        };

        // Render formatted message body with paragraph grouping & block cap for low RAM
        const MAX_BODY_BLOCKS: usize = 300;
        let mut body_view = v_flex().gap(px(10.)).w_full();
        if is_loading && body.is_none() {
            body_view = body_view.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_tertiary)
                    .child("Loading message body…"),
            );
        } else if let Some(text) = body {
            let mut blocks = 0usize;
            let mut truncated = false;
            let mut para_buf = String::new();
            let mut quote_buf = String::new();

            let flush_para = |buf: &mut String, view: Div, blocks: &mut usize| -> Div {
                if buf.is_empty() {
                    return view;
                }
                *blocks += 1;
                let content: SharedString = std::mem::take(buf).into();
                view.child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(theme.text_primary)
                        .child(content),
                )
            };

            let flush_quote = |buf: &mut String, view: Div, blocks: &mut usize| -> Div {
                if buf.is_empty() {
                    return view;
                }
                *blocks += 1;
                let content: SharedString = std::mem::take(buf).into();
                view.child(
                    div()
                        .pl(px(12.))
                        .py(px(4.))
                        .border_l_2()
                        .border_color(theme.accent)
                        .text_size(px(12.5))
                        .line_height(px(19.))
                        .text_color(theme.text_tertiary)
                        .child(content),
                )
            };

            for line in text.lines() {
                if blocks >= MAX_BODY_BLOCKS {
                    truncated = true;
                    break;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    body_view = flush_para(&mut para_buf, body_view, &mut blocks);
                    body_view = flush_quote(&mut quote_buf, body_view, &mut blocks);
                } else if line.trim_start().starts_with('>') {
                    body_view = flush_para(&mut para_buf, body_view, &mut blocks);
                    let q = line.trim_start().trim_start_matches('>').trim();
                    if !quote_buf.is_empty() {
                        quote_buf.push('\n');
                    }
                    quote_buf.push_str(q);
                } else {
                    body_view = flush_quote(&mut quote_buf, body_view, &mut blocks);
                    if !para_buf.is_empty() {
                        para_buf.push('\n');
                    }
                    para_buf.push_str(line);
                }
            }

            if !truncated {
                body_view = flush_para(&mut para_buf, body_view, &mut blocks);
                body_view = flush_quote(&mut quote_buf, body_view, &mut blocks);
            } else {
                body_view = body_view.child(
                    div()
                        .pt(px(8.))
                        .text_size(px(12.))
                        .text_color(theme.text_tertiary)
                        .child("… remaining content truncated to keep memory low."),
                );
            }
        } else {
            body_view = body_view.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_tertiary)
                    .child("Message body not cached yet."),
            );
        }

        v_flex()
            .id("email-viewer")
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.surface)
            // Top action toolbar (40px height matching list pane header!)
            .child(
                h_flex()
                    .w_full()
                    .h(px(40.))
                    .px(px(20.))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme.hairline)
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .items_center()
                            .child(action_btn("btn-reply", "↩ Reply", false).on_click(
                                move |_, _, cx| {
                                    ws_reply.update(cx, |w, cx| w.open_reply(false, cx));
                                },
                            ))
                            .child(action_btn("btn-reply-all", "↩ Reply All", false).on_click(
                                move |_, _, cx| {
                                    ws_reply_all.update(cx, |w, cx| w.open_reply(true, cx));
                                },
                            ))
                            .child(action_btn("btn-forward", "↪ Forward", false).on_click(
                                move |_, _, cx| {
                                    ws_forward.update(cx, |w, cx| w.open_forward(cx));
                                },
                            )),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .items_center()
                            .child(
                                div()
                                    .id("btn-viewer-star")
                                    .w(px(28.))
                                    .h(px(28.))
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(13.))
                                    .text_color(if is_starred {
                                        theme.warning
                                    } else {
                                        theme.text_tertiary
                                    })
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .on_click(move |_, _, cx| {
                                        ws_star.update(cx, |w, cx| {
                                            w.toggle_star(&uid_for_star, cx);
                                        });
                                    })
                                    .child(if is_starred { "★" } else { "☆" }),
                            )
                            .child(action_btn("btn-archive", "Archive", false).on_click(
                                move |_, _, cx| {
                                    ws_archive.update(cx, |w, cx| w.archive_selected(cx));
                                },
                            ))
                            .child(action_btn("btn-delete", "Delete", true).on_click(
                                move |_, _, cx| {
                                    ws_delete.update(cx, |w, cx| w.delete_selected(cx));
                                },
                            )),
                    ),
            )
            // Scrollable message content
            .child(
                v_flex()
                    .id("email-viewer-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .px(px(28.))
                    .py(px(22.))
                    .gap(px(18.))
                    // Subject + sender metadata header
                    .child(
                        v_flex()
                            .gap(px(14.))
                            .pb(px(16.))
                            .border_b_1()
                            .border_color(theme.hairline)
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(subject),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(px(10.))
                                            .child(
                                                div()
                                                    .w(px(34.))
                                                    .h(px(34.))
                                                    .rounded_full()
                                                    .bg(theme.accent_soft)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.accent)
                                                    .child(initials),
                                            )
                                            .child(
                                                v_flex()
                                                    .gap(px(2.))
                                                    .child(
                                                        h_flex()
                                                            .gap(px(6.))
                                                            .items_center()
                                                            .child(
                                                                div()
                                                                    .text_size(px(13.))
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(theme.text_primary)
                                                                    .child(sender_name),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.))
                                                                    .text_color(theme.text_tertiary)
                                                                    .child(SharedString::from(format!(
                                                                        "<{sender_addr}>"
                                                                    ))),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .gap(px(8.))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.5))
                                                                    .text_color(theme.text_tertiary)
                                                                    .child(SharedString::from(format!(
                                                                        "To: {to_text}"
                                                                    ))),
                                                            )
                                                            .when(!cc_text.is_empty(), |this| {
                                                                this.child(
                                                                    div()
                                                                        .text_size(px(11.5))
                                                                        .text_color(theme.text_tertiary)
                                                                        .child(SharedString::from(
                                                                            format!("Cc: {cc_text}"),
                                                                        )),
                                                                )
                                                            }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_tertiary)
                                            .child(date_text),
                                    ),
                            ),
                    )
                    // Message body
                    .child(body_view),
            )
            .into_any_element()
    }
}

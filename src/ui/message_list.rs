use gpui::{InteractiveElement, StatefulInteractiveElement, prelude::FluentBuilder, *};

use super::{ZemApp, BG, BG_HOVER, BG_SELECTED, TEXT_PRIMARY, TEXT_SECONDARY};
use super::state::LoadingState;

impl ZemApp {
    /// Message list: two-line rows (sender + time / subject preview), scrollable.
    pub fn render_message_list(&self, cx: &mut Context<ZemApp>) -> impl IntoElement {
        let mut list = div()
            .flex()
            .flex_col()
            .w(px(300.0))
            .flex_shrink_0()
            .id("message-list-scroll")
            .overflow_y_scroll()
            .bg(rgb(BG));

        // Compose button at top
        list = list.child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .px(px(16.0))
                .py(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(TEXT_PRIMARY))
                        .child(
                            self.state
                                .selected_folder
                                .and_then(|i| self.state.folders.get(i))
                                .cloned()
                                .unwrap_or_else(|| "Inbox".into()),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(TEXT_SECONDARY))
                        .cursor(CursorStyle::PointingHand)
                        .id("compose-btn")
                        .hover(|s| s.text_color(rgb(TEXT_PRIMARY)))
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.state.composing = true;
                            cx.notify();
                        }))
                        .child("compose"),
                ),
        );

        if self.state.loading == LoadingState::Loading && self.state.envelopes.is_empty() {
            return list.child(
                div()
                    .px(px(16.0))
                    .py(px(14.0))
                    .text_xs()
                    .text_color(rgb(TEXT_SECONDARY))
                    .child("loading…"),
            );
        }

        let query = self.state.search_query.to_lowercase();
        let filtered_envelopes = self.state.envelopes.iter().enumerate().filter(|(_, env)| {
            if query.is_empty() {
                true
            } else {
                env.subject.to_lowercase().contains(&query) || env.from.to_lowercase().contains(&query)
            }
        });

        let item_count = filtered_envelopes.clone().count();

        // 1. Gather all the matching indices first
        let matching_indices: Vec<usize> = filtered_envelopes.map(|(i, _)| i).collect();
        let view_handle = cx.entity().clone();

        // 2. Render virtualized list
        let messages_list = uniform_list(
            "message-list",
            item_count,
            move |range, _window, cx| {
                let this = view_handle.read(cx);
                let mut rows = Vec::new();
                for &i in &matching_indices[range] {
                    if let Some(env) = this.state.envelopes.get(i) {
                        let is_selected = this.state.selected_envelope == Some(i);
                        let is_read = env.is_read;
                        
                        let view_handle_click = view_handle.clone();
                        let row = div()
                            .flex()
                            .flex_col()
                            .h(px(54.0)) // Enforce uniform height for uniform_list
                            .px(px(16.0))
                            .py(px(8.0))
                            .overflow_hidden()
                            .cursor(CursorStyle::PointingHand)
                            .when(is_selected, |s| s.bg(rgb(BG_SELECTED)))
                            .hover(|s| s.bg(rgb(BG_HOVER)))
                            .id(ElementId::Integer((i + 1000) as u64))
                            .on_click(move |_, _window, app| {
                                view_handle_click.update(app, |this, ctx| {
                                    this.state.select_envelope(i);
                                    ctx.notify();
                                });
                            })
                            // Line 1: sender (bold white) + time (right-aligned)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if is_read {
                                                rgb(TEXT_SECONDARY)
                                            } else {
                                                rgb(TEXT_PRIMARY)
                                            })
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(env.from.clone()),
                                    )
                                    .child(div().flex_1()) // Spacer
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(TEXT_SECONDARY))
                                            .flex_shrink_0()
                                            .child(env.date.clone()),
                                    ),
                            )
                            // Line 2: subject preview
                            .child(
                                div()
                                    .text_xs()
                                    .mt(px(2.0))
                                    .text_color(rgb(TEXT_SECONDARY))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(env.subject.clone()),
                            );

                        rows.push(row);
                    }
                }
                rows
            },
        ).size_full();

        list.child(messages_list)
    }
}

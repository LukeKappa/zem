use gpui::{InteractiveElement, StatefulInteractiveElement, *};

use super::{ZemApp, BG, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_MUTED};
use super::state::LoadingState;

impl ZemApp {
    /// Reading pane: metadata header, scrollable body, bottom action bar.
    pub fn render_reading_pane(&self, cx: &mut Context<ZemApp>) -> Div {
        let pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .bg(rgb(BG))
            .overflow_hidden();

        if let Some(idx) = self.state.selected_envelope {
            if let Some(env) = self.state.envelopes.get(idx) {
                let body = self
                    .state
                    .message_body
                    .clone()
                    .unwrap_or_else(|| {
                        if self.state.loading == LoadingState::Loading {
                            "loading…".into()
                        } else {
                            String::new()
                        }
                    });

                return pane
                    // Metadata header
                    .child(
                        div()
                            .px(px(24.0))
                            .pt(px(20.0))
                            .pb(px(16.0))
                            .flex_shrink_0()
                            // Subject
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child(format!("Subject: {}", env.subject)),
                            )
                            // From
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_xs()
                                    .text_color(rgb(TEXT_SECONDARY))
                                    .child(format!("From: {}", env.from)),
                            )
                            // To
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_xs()
                                    .text_color(rgb(TEXT_SECONDARY))
                                    .child(format!("To: {}", self.state.my_email)),
                            )
                            // Date
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_xs()
                                    .text_color(rgb(TEXT_SECONDARY))
                                    .child(format!("Date: {}", env.date)),
                            ),
                    )
                    // Body — scrollable
                    .child(
                        div()
                            .flex_1()
                            .id("reading-body-scroll")
                            .overflow_y_scroll()
                            .px(px(24.0))
                            .py(px(8.0))
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .line_height(rems(1.8))
                            .child(body),
                    )
                    // Bottom action bar: Reply, Archive, Delete
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(16.0))
                            .px(px(24.0))
                            .py(px(8.0))
                            .flex_shrink_0()
                            .child(
                                action_btn("reply-btn", "[Reply]", cx),
                            )
                            .child(
                                action_btn("archive-btn", "[Archive]", cx),
                            )
                            .child(
                                action_btn("delete-btn", "[Delete]", cx),
                            ),
                    );
            }
        }

        // Empty state
        pane.child(
            div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(rgb(TEXT_MUTED))
                .child("no message selected"),
        )
    }
}

fn action_btn(_id: &str, label: &str, _cx: &mut Context<ZemApp>) -> Div {
    div()
        .text_xs()
        .text_color(rgb(TEXT_SECONDARY))
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.text_color(rgb(TEXT_PRIMARY)))
        .child(label.to_string())
}

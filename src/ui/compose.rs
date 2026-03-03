use gpui::{InteractiveElement, StatefulInteractiveElement, *};

use crate::backend::BackendCommand;

use super::{ZemApp, BG, BG_HOVER, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_MUTED};

impl ZemApp {
    /// Compose view matching wireframe: metadata fields at top, editor body, bottom action bar.
    pub fn render_compose(&self, cx: &mut Context<ZemApp>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .bg(rgb(BG))
            .overflow_hidden()
            // Metadata header
            .child(
                div()
                    .px(px(24.0))
                    .pt(px(20.0))
                    .pb(px(12.0))
                    .flex_shrink_0()
                    .child(field_row("To:", &self.state.compose.to))
                    .child(field_row("Subject:", &self.state.compose.subject))
                    .child(field_row("Attach:", "")),
            )
            // Editor body — scrollable
            .child(
                div()
                    .flex_1()
                    .id("compose-body-scroll")
                    .overflow_y_scroll()
                    .px(px(24.0))
                    .py(px(8.0))
                    .text_xs()
                    .text_color(if self.state.compose.body.is_empty() {
                        rgb(TEXT_MUTED)
                    } else {
                        rgb(TEXT_PRIMARY)
                    })
                    .line_height(rems(1.8))
                    .child(if self.state.compose.body.is_empty() {
                        "Write your email here using markdown...".into()
                    } else {
                        self.state.compose.body.clone()
                    }),
            )
            // Bottom action bar
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .px(px(24.0))
                    .py(px(8.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT_SECONDARY))
                            .cursor(CursorStyle::PointingHand)
                            .id("discard-btn")
                            .hover(|s| s.text_color(rgb(TEXT_PRIMARY)))
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.state.composing = false;
                                cx.notify();
                            }))
                            .child("discard"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .cursor(CursorStyle::PointingHand)
                            .px(px(12.0))
                            .py(px(4.0))
                            .rounded(px(4.0))
                            .hover(|s| s.bg(rgb(BG_HOVER)))
                            .id("send-btn")
                            .on_click(cx.listener(|this, _, _window, cx| {
                                let from = this.state.my_email.clone();
                                let to = this.state.compose.to.clone();
                                let subject = this.state.compose.subject.clone();
                                let body = this.state.compose.body.clone();
                                this.state.send_cmd(BackendCommand::SendEmail {
                                    from,
                                    to,
                                    subject,
                                    body,
                                });
                                cx.notify();
                            }))
                            .child("Send"),
                    ),
            )
    }
}

fn field_row(label: &str, value: &str) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .py(px(3.0))
        .child(
            div()
                .w(px(60.0))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT_SECONDARY))
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .text_xs()
                .text_color(if value.is_empty() {
                    rgb(TEXT_MUTED)
                } else {
                    rgb(TEXT_PRIMARY)
                })
                .child(if value.is_empty() {
                    "Invisible Text Input Area".into()
                } else {
                    value.to_string()
                }),
        )
}

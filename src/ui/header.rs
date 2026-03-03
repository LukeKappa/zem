use gpui::{InteractiveElement, StatefulInteractiveElement, *};

use super::{ZemApp, BG_HOVER, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_MUTED, ACCENT};
use super::state::AuthStatus;

impl ZemApp {
    /// Top bar: "Zem Mail | email" (left) · auth widget (right)
    pub fn render_header(&self, cx: &mut Context<ZemApp>) -> Div {
        let title = if self.state.is_authenticated() {
            format!("Zem Mail | {}", self.state.my_email)
        } else {
            "Zem Mail".to_string()
        };

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(36.0))
            .px(px(16.0))
            .flex_shrink_0()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT_SECONDARY))
                    .child(title),
            )
            .child(self.render_auth_widget(cx))
    }

    fn render_auth_widget(&self, cx: &mut Context<ZemApp>) -> Div {
        match &self.state.auth_status {
            AuthStatus::NeedsLogin | AuthStatus::Failed(_) => {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        if let AuthStatus::Failed(err) = &self.state.auth_status {
                            div()
                                .text_xs()
                                .text_color(rgb(super::DANGER))
                                .child(err.clone())
                        } else {
                            div()
                        },
                    )
                    .child(
                        div()
                            .id("sign-in-btn")
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor(CursorStyle::PointingHand)
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .hover(|s| s.bg(rgb(BG_HOVER)))
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.start_oauth(cx);
                                cx.notify();
                            }))
                            .child("sign in →"),
                    )
            }
            AuthStatus::InProgress(msg) => {
                div()
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED))
                    .child(msg.clone())
            }
            _ => {
                // Authenticated — avatar initial only, no email text
                let initial = self
                    .state
                    .my_email
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();

                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(22.0))
                    .h(px(22.0))
                    .rounded(px(11.0))
                    .bg(rgb(ACCENT))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(TEXT_PRIMARY))
                    .child(initial)
            }
        }
    }
}

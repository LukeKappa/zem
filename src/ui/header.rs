use gpui::{InteractiveElement, StatefulInteractiveElement, *};
use super::{ZemApp, BG_HOVER, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_MUTED, ACCENT};
use super::state::AuthStatus;

impl ZemApp {
    /// Top bar: "Zem Mail | email" (left) · Search (center) · controls (right)
    pub fn render_header(&self, cx: &mut Context<ZemApp>) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(34.0))
            .bg(rgb(super::BG_SURFACE))
            .flex_shrink_0()
            // Draggable spacers
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.start_window_move();
            })
            // Left: Title | Account
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(12.0))
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT_SECONDARY))
                            .child("Zem Mail | "),
                    )
                    .child(
                        div()
                            .id("account-switcher")
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .cursor(CursorStyle::PointingHand)
                            .hover(|s| s.text_color(rgb(ACCENT)))
                            .child(if self.state.is_authenticated() {
                                self.state.my_email.clone()
                            } else {
                                "Not Signed In".to_string()
                            }),
                    ),
            )
            // Center: Search Bar (Omnibox style)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .id("search-bar")
                            .flex()
                            .items_center()
                            .w(px(240.0))
                            .h(px(22.0))
                            .bg(rgb(super::BG))
                            .rounded(px(4.0))
                            .px(px(8.0))
                            .gap(px(6.0))
                            .cursor(CursorStyle::IBeam)
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _window, cx| {
                                this.state.editing_field = Some("search".into());
                                this.state.edit_buffer = this.state.search_query.clone();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT_MUTED))
                                    .child("Q"), // Search icon placeholder
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if self.state.editing_field.as_deref() == Some("search") { rgb(TEXT_PRIMARY) } else { rgb(TEXT_MUTED) })
                                    .overflow_hidden()
                                    .child(if self.state.search_query.is_empty() && self.state.editing_field.as_deref() != Some("search") {
                                        "Search".to_string()
                                    } else if self.state.editing_field.as_deref() == Some("search") {
                                        format!("{}|", self.state.search_query) // cursor indicator
                                    } else {
                                        self.state.search_query.clone()
                                    }),
                            )
                    ),
            )
            // Right: Controls
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(12.0))
                    .gap(px(12.0))
                    .child(self.render_auth_widget(cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(self.window_control(" — ", |_, window, _| window.minimize_window()))
                            .child(self.window_control(" □ ", |_, window, _| window.zoom_window()))
                            .child(self.window_control(" ✕ ", |_, _, app| app.quit())),
                    ),
            )
    }

    fn window_control(
        &self,
        label: &'static str,
        handler: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        div()
            .id(label)
            .flex()
            .items_center()
            .justify_center()
            .w(px(24.0))
            .h(px(24.0))
            .text_xs()
            .text_color(rgb(TEXT_MUTED))
            .cursor(CursorStyle::PointingHand)
            .rounded(px(4.0))
            .hover(|s| s.bg(rgb(super::BG_HOVER)).text_color(rgb(TEXT_PRIMARY)))
            .on_mouse_down(MouseButton::Left, handler)
            .child(label)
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
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _window, cx| {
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

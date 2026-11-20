use gpui::prelude::*;
use gpui::*;

use super::workspace::{ActiveInput, Workspace};
use super::{h_flex, v_flex};

/// FluxDown-styled elevated Compose / Reply / Forward dialog.
pub struct ComposeModal {
    workspace: Entity<Workspace>,
}

impl ComposeModal {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

impl Render for ComposeModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        if !ws.compose.open {
            return div().id("compose-hidden").into_any_element();
        }

        let theme = ws.theme.clone();
        let active_input = ws.active_input;
        let mode_title: SharedString = ws.compose.mode_title.clone().into();
        let from_email: SharedString = ws.config.account.email.clone().into();
        let to_val = ws.compose.to.clone();
        let subject_val = ws.compose.subject.clone();
        let body_val = ws.compose.body.clone();

        let ws_backdrop = self.workspace.clone();
        let ws_close = self.workspace.clone();
        let ws_cancel = self.workspace.clone();
        let ws_send = self.workspace.clone();
        let ws_to = self.workspace.clone();
        let ws_subject = self.workspace.clone();
        let ws_body = self.workspace.clone();

        let render_field = |value: &str, placeholder: &str, focused: bool| -> (SharedString, Hsla) {
            if value.is_empty() {
                if focused {
                    ("|".into(), theme.text_primary)
                } else {
                    (placeholder.to_string().into(), theme.text_tertiary)
                }
            } else if focused {
                (format!("{value}|").into(), theme.text_primary)
            } else {
                (value.to_string().into(), theme.text_primary)
            }
        };

        let (to_text, to_color) =
            render_field(&to_val, "recipient@example.com", active_input == ActiveInput::ComposeTo);
        let (subj_text, subj_color) = render_field(
            &subject_val,
            "Subject",
            active_input == ActiveInput::ComposeSubject,
        );
        let (body_text, body_color) = render_field(
            &body_val,
            "Write your message…",
            active_input == ActiveInput::ComposeBody,
        );

        div()
            .id("compose-backdrop")
            .absolute()
            .inset_0()
            .bg(theme.backdrop)
            .flex()
            .items_center()
            .justify_center()
            .on_click(move |_, _, cx| {
                ws_backdrop.update(cx, |w, cx| w.close_compose(cx));
            })
            .child(
                v_flex()
                    .id("compose-dialog")
                    .w(px(600.))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_lg)
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    // Header
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(44.))
                            .px(px(16.))
                            .items_center()
                            .justify_between()
                            .bg(theme.chrome)
                            .border_b_1()
                            .border_color(theme.hairline)
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(mode_title),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_tertiary)
                                            .child(SharedString::from(format!("from {from_email}"))),
                                    ),
                            )
                            .child(
                                div()
                                    .id("compose-close-x")
                                    .w(px(24.))
                                    .h(px(24.))
                                    .rounded(theme.radius_sm)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(12.))
                                    .text_color(theme.text_tertiary)
                                    .hover(|s| {
                                        s.bg(theme.nav_hover).text_color(theme.text_primary)
                                    })
                                    .on_click(move |_, _, cx| {
                                        ws_close.update(cx, |w, cx| w.close_compose(cx));
                                    })
                                    .child("✕"),
                            ),
                    )
                    // Form fields
                    .child(
                        v_flex()
                            .p(px(16.))
                            .gap(px(10.))
                            // To field
                            .child(
                                h_flex()
                                    .id("compose-to-input")
                                    .h(px(34.))
                                    .px(px(10.))
                                    .gap(px(10.))
                                    .items_center()
                                    .rounded(theme.radius_md)
                                    .bg(theme.background)
                                    .border_1()
                                    .border_color(if active_input == ActiveInput::ComposeTo {
                                        theme.accent
                                    } else {
                                        theme.border
                                    })
                                    .cursor_text()
                                    .on_click(move |_, _, cx| {
                                        ws_to.update(cx, |w, cx| {
                                            w.active_input = ActiveInput::ComposeTo;
                                            cx.notify();
                                        });
                                    })
                                    .child(
                                        div()
                                            .w(px(52.))
                                            .text_size(px(12.))
                                            .text_color(theme.text_tertiary)
                                            .child("To"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(px(13.))
                                            .text_color(to_color)
                                            .child(to_text),
                                    ),
                            )
                            // Subject field
                            .child(
                                h_flex()
                                    .id("compose-subject-input")
                                    .h(px(34.))
                                    .px(px(10.))
                                    .gap(px(10.))
                                    .items_center()
                                    .rounded(theme.radius_md)
                                    .bg(theme.background)
                                    .border_1()
                                    .border_color(if active_input == ActiveInput::ComposeSubject {
                                        theme.accent
                                    } else {
                                        theme.border
                                    })
                                    .cursor_text()
                                    .on_click(move |_, _, cx| {
                                        ws_subject.update(cx, |w, cx| {
                                            w.active_input = ActiveInput::ComposeSubject;
                                            cx.notify();
                                        });
                                    })
                                    .child(
                                        div()
                                            .w(px(52.))
                                            .text_size(px(12.))
                                            .text_color(theme.text_tertiary)
                                            .child("Subject"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(px(13.))
                                            .text_color(subj_color)
                                            .child(subj_text),
                                    ),
                            )
                            // Body field
                            .child(
                                div()
                                    .id("compose-body-input")
                                    .w_full()
                                    .h(px(220.))
                                    .p(px(12.))
                                    .rounded(theme.radius_md)
                                    .bg(theme.background)
                                    .border_1()
                                    .border_color(if active_input == ActiveInput::ComposeBody {
                                        theme.accent
                                    } else {
                                        theme.border
                                    })
                                    .cursor_text()
                                    .overflow_y_scroll()
                                    .on_click(move |_, _, cx| {
                                        ws_body.update(cx, |w, cx| {
                                            w.active_input = ActiveInput::ComposeBody;
                                            cx.notify();
                                        });
                                    })
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .line_height(px(20.))
                                            .text_color(body_color)
                                            .child(body_text),
                                    ),
                            ),
                    )
                    // Footer
                    .child(
                        h_flex()
                            .w_full()
                            .px(px(16.))
                            .py(px(12.))
                            .items_center()
                            .justify_between()
                            .bg(theme.chrome)
                            .border_t_1()
                            .border_color(theme.hairline)
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .child("Tab switches fields · Esc discards"),
                            )
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .id("compose-cancel-btn")
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .text_color(theme.text_secondary)
                                            .hover(|s| {
                                                s.bg(theme.nav_selected)
                                                    .text_color(theme.text_primary)
                                            })
                                            .on_click(move |_, _, cx| {
                                                ws_cancel.update(cx, |w, cx| w.close_compose(cx));
                                            })
                                            .child("Discard"),
                                    )
                                    .child(
                                        div()
                                            .id("compose-send-btn")
                                            .h(px(30.))
                                            .px(px(14.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.accent)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.accent_foreground)
                                            .hover(|s| s.opacity(0.9))
                                            .on_click(move |_, _, cx| {
                                                ws_send.update(cx, |w, cx| w.send_compose(cx));
                                            })
                                            .child("Send Message"),
                                    ),
                            ),
                    )
                    .with_animation(
                        "compose-dialog-anim",
                        Animation::new(std::time::Duration::from_millis(120))
                            .with_easing(ease_in_out),
                        |el, delta| el.opacity(delta).mt(px(12.0 * (1.0 - delta))),
                    ),
            )
            .into_any_element()
    }
}

use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{IndentInline, Input, InputEvent, InputState, OutdentInline};

use super::icons::{IconName, icon};
use super::workspace::{ActiveInput, Workspace};
use super::{h_flex, v_flex};

/// Elevated Compose / Reply / Forward dialog.
pub struct ComposeModal {
    workspace: Entity<Workspace>,
    to_input: Entity<InputState>,
    subject_input: Entity<InputState>,
    body_input: Entity<InputState>,
    last_session_id: u64,
    was_open: bool,
}

impl ComposeModal {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        let to_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("recipient@example.com"));
        let subject_input = cx.new(|cx| InputState::new(window, cx).placeholder("Subject"));
        let body_input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .soft_wrap(true)
                .placeholder("Write your message…")
        });

        let ws_to = workspace.clone();
        cx.subscribe(&to_input, move |_, state, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let val = state.read(cx).value().to_string();
                ws_to.update(cx, |w, cx| {
                    if w.compose.to != val {
                        w.compose.to = val;
                        w.compose.error = None;
                        cx.notify();
                    }
                });
            }
            InputEvent::Focus => {
                ws_to.update(cx, |w, cx| {
                    if w.active_input != ActiveInput::ComposeTo {
                        w.active_input = ActiveInput::ComposeTo;
                        cx.notify();
                    }
                });
            }
            _ => {}
        })
        .detach();

        let ws_subj = workspace.clone();
        cx.subscribe(&subject_input, move |_, state, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let val = state.read(cx).value().to_string();
                ws_subj.update(cx, |w, cx| {
                    if w.compose.subject != val {
                        w.compose.subject = val;
                        cx.notify();
                    }
                });
            }
            InputEvent::Focus => {
                ws_subj.update(cx, |w, cx| {
                    if w.active_input != ActiveInput::ComposeSubject {
                        w.active_input = ActiveInput::ComposeSubject;
                        cx.notify();
                    }
                });
            }
            _ => {}
        })
        .detach();

        let ws_body = workspace.clone();
        cx.subscribe(&body_input, move |_, state, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let val = state.read(cx).value().to_string();
                ws_body.update(cx, |w, cx| {
                    if w.compose.body != val {
                        w.compose.body = val;
                        cx.notify();
                    }
                });
            }
            InputEvent::Focus => {
                ws_body.update(cx, |w, cx| {
                    if w.active_input != ActiveInput::ComposeBody {
                        w.active_input = ActiveInput::ComposeBody;
                        cx.notify();
                    }
                });
            }
            _ => {}
        })
        .detach();

        Self {
            workspace,
            to_input,
            subject_input,
            body_input,
            last_session_id: 0,
            was_open: false,
        }
    }
}

impl Render for ComposeModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_open, session_id, active_input, theme, mode_title, from_email, to_val, subject_val, body_val, compose_error) = {
            let ws = self.workspace.read(cx);
            (
                ws.compose.open,
                ws.compose.session_id,
                ws.active_input,
                ws.theme.clone(),
                SharedString::from(ws.compose.mode_title.clone()),
                SharedString::from(ws.config.account.email.clone()),
                ws.compose.to.clone(),
                ws.compose.subject.clone(),
                ws.compose.body.clone(),
                ws.compose.error.clone(),
            )
        };

        if !is_open {
            self.was_open = false;
            return div().id("compose-hidden").into_any_element();
        }

        let just_opened = !self.was_open || session_id != self.last_session_id;
        if just_opened {
            self.was_open = true;
            self.last_session_id = session_id;
            if self.to_input.read(cx).value().as_str() != to_val.as_str() {
                self.to_input.update(cx, |s, cx| s.set_value(to_val, window, cx));
            }
            if self.subject_input.read(cx).value().as_str() != subject_val.as_str() {
                self.subject_input
                    .update(cx, |s, cx| s.set_value(subject_val, window, cx));
            }
            if self.body_input.read(cx).value().as_str() != body_val.as_str() {
                self.body_input
                    .update(cx, |s, cx| s.set_value(body_val, window, cx));
            }
        }

        if just_opened {
            let target_fh = match active_input {
                ActiveInput::ComposeTo => Some(self.to_input.read(cx).focus_handle(cx)),
                ActiveInput::ComposeSubject => Some(self.subject_input.read(cx).focus_handle(cx)),
                ActiveInput::ComposeBody => Some(self.body_input.read(cx).focus_handle(cx)),
                _ => None,
            };
            if let Some(fh) = target_fh {
                window.defer(cx, move |window, _| {
                    window.focus(&fh);
                });
            }
        }

        let to_fh_next = self.to_input.read(cx).focus_handle(cx);
        let subject_fh_next = self.subject_input.read(cx).focus_handle(cx);
        let body_fh_next = self.body_input.read(cx).focus_handle(cx);
        let ws_next = self.workspace.clone();

        let to_fh_prev = to_fh_next.clone();
        let subject_fh_prev = subject_fh_next.clone();
        let body_fh_prev = body_fh_next.clone();
        let ws_prev = self.workspace.clone();
        let ws_backdrop = self.workspace.clone();
        let ws_close = self.workspace.clone();
        let ws_cancel = self.workspace.clone();
        let ws_send = self.workspace.clone();
        let ws_to = self.workspace.clone();
        let ws_subject = self.workspace.clone();
        let ws_body = self.workspace.clone();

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
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .capture_action(move |_: &IndentInline, window, cx| {
                        let cur = ws_next.read(cx).active_input;
                        let (next_input, next_fh) = match cur {
                            ActiveInput::ComposeTo => (ActiveInput::ComposeSubject, &subject_fh_next),
                            ActiveInput::ComposeSubject => (ActiveInput::ComposeBody, &body_fh_next),
                            _ => (ActiveInput::ComposeTo, &to_fh_next),
                        };
                        window.focus(next_fh);
                        ws_next.update(cx, |w, cx| {
                            w.active_input = next_input;
                            cx.notify();
                        });
                        cx.stop_propagation();
                    })
                    .capture_action(move |_: &OutdentInline, window, cx| {
                        let cur = ws_prev.read(cx).active_input;
                        let (next_input, next_fh) = match cur {
                            ActiveInput::ComposeTo => (ActiveInput::ComposeBody, &body_fh_prev),
                            ActiveInput::ComposeSubject => (ActiveInput::ComposeTo, &to_fh_prev),
                            _ => (ActiveInput::ComposeSubject, &subject_fh_prev),
                        };
                        window.focus(next_fh);
                        ws_prev.update(cx, |w, cx| {
                            w.active_input = next_input;
                            cx.notify();
                        });
                        cx.stop_propagation();
                    })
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
                                    .hover(|s| s.bg(theme.nav_hover))
                                    .on_click(move |_, _, cx| {
                                        ws_close.update(cx, |w, cx| w.close_compose(cx));
                                    })
                                    .child(icon(IconName::Close, px(13.), theme.text_tertiary)),
                            ),
                    )
                    // Form fields
                    .child(
                        v_flex()
                            .p(px(16.))
                            .gap(px(10.))
                            .when_some(compose_error, |this, err| {
                                this.child(
                                    div()
                                        .w_full()
                                        .px(px(10.))
                                        .py(px(7.))
                                        .rounded(theme.radius_md)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.danger)
                                        .text_size(px(12.))
                                        .text_color(theme.danger)
                                        .child(SharedString::from(err)),
                                )
                            })
                            // To field
                            .child(
                                h_flex()
                                    .id("compose-to-input")
                                    .debug_selector(|| "compose-to-input".into())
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
                                            w.input_selected_all = false;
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
                                            .min_w_0()
                                            .text_size(px(13.))
                                            .text_color(theme.text_primary)
                                            .child(Input::new(&self.to_input).appearance(false)),
                                    ),
                            )
                            // Subject field
                            .child(
                                h_flex()
                                    .id("compose-subject-input")
                                    .debug_selector(|| "compose-subject-input".into())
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
                                            w.input_selected_all = false;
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
                                            .min_w_0()
                                            .text_size(px(13.))
                                            .text_color(theme.text_primary)
                                            .child(
                                                Input::new(&self.subject_input).appearance(false),
                                            ),
                                    ),
                            )
                            // Body field
                            .child(
                                div()
                                    .id("compose-body-input")
                                    .debug_selector(|| "compose-body-input".into())
                                    .w_full()
                                    .h(px(220.))
                                    .p(px(6.))
                                    .rounded(theme.radius_md)
                                    .bg(theme.background)
                                    .border_1()
                                    .border_color(if active_input == ActiveInput::ComposeBody {
                                        theme.accent
                                    } else {
                                        theme.border
                                    })
                                    .cursor_text()
                                    .on_click(move |_, _, cx| {
                                        ws_body.update(cx, |w, cx| {
                                            w.input_selected_all = false;
                                            w.active_input = ActiveInput::ComposeBody;
                                            cx.notify();
                                        });
                                    })
                                    .child(
                                        Input::new(&self.body_input)
                                            .appearance(false)
                                            .h_full(),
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
                                    .child("Tab switches fields · Ctrl+Enter sends · Esc discards"),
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

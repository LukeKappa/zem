use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{IndentInline, Input, InputEvent, InputState, OutdentInline};

use super::icons::{IconName, icon};
use super::rich_body::{
    detect_forgotten_attachment, detect_reply_all_outside_recipient, format_file_size,
};
use super::workspace::{ActiveInput, Workspace};
use super::{h_flex, v_flex};

/// Elevated Compose / Reply / Forward dialog.
pub struct ComposeModal {
    workspace: Entity<Workspace>,
    to_input: Entity<InputState>,
    cc_input: Entity<InputState>,
    bcc_input: Entity<InputState>,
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
        let cc_input = cx.new(|cx| InputState::new(window, cx).placeholder("cc@example.com"));
        let bcc_input = cx.new(|cx| InputState::new(window, cx).placeholder("bcc@example.com"));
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

        let ws_cc = workspace.clone();
        cx.subscribe(&cc_input, move |_, state, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let val = state.read(cx).value().to_string();
                ws_cc.update(cx, |w, cx| {
                    if w.compose.cc != val {
                        w.compose.cc = val;
                        cx.notify();
                    }
                });
            }
            InputEvent::Focus => {
                ws_cc.update(cx, |w, cx| {
                    if w.active_input != ActiveInput::ComposeCc {
                        w.active_input = ActiveInput::ComposeCc;
                        cx.notify();
                    }
                });
            }
            _ => {}
        })
        .detach();

        let ws_bcc = workspace.clone();
        cx.subscribe(&bcc_input, move |_, state, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let val = state.read(cx).value().to_string();
                ws_bcc.update(cx, |w, cx| {
                    if w.compose.bcc != val {
                        w.compose.bcc = val;
                        cx.notify();
                    }
                });
            }
            InputEvent::Focus => {
                ws_bcc.update(cx, |w, cx| {
                    if w.active_input != ActiveInput::ComposeBcc {
                        w.active_input = ActiveInput::ComposeBcc;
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
            cc_input,
            bcc_input,
            subject_input,
            body_input,
            last_session_id: 0,
            was_open: false,
        }
    }
}

impl Render for ComposeModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            is_open,
            session_id,
            active_input,
            theme,
            mode_title,
            from_email,
            to_val,
            cc_val,
            bcc_val,
            show_cc_bcc,
            subject_val,
            body_val,
            plain_text_mode,
            reply_all_orig_to,
            reply_all_orig_cc,
            attachments,
            templates,
            compose_error,
        ) = {
            let ws = self.workspace.read(cx);
            (
                ws.compose.open,
                ws.compose.session_id,
                ws.active_input,
                ws.theme.clone(),
                SharedString::from(ws.compose.mode_title.clone()),
                SharedString::from(ws.config.account.email.clone()),
                ws.compose.to.clone(),
                ws.compose.cc.clone(),
                ws.compose.bcc.clone(),
                ws.compose.show_cc_bcc,
                ws.compose.subject.clone(),
                ws.compose.body.clone(),
                ws.compose.plain_text_mode,
                ws.compose.reply_all_orig_to.clone(),
                ws.compose.reply_all_orig_cc.clone(),
                ws.compose.attachments.clone(),
                ws.templates.clone(),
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
            if self.cc_input.read(cx).value().as_str() != cc_val.as_str() {
                self.cc_input.update(cx, |s, cx| s.set_value(cc_val, window, cx));
            }
            if self.bcc_input.read(cx).value().as_str() != bcc_val.as_str() {
                self.bcc_input.update(cx, |s, cx| s.set_value(bcc_val, window, cx));
            }
            if self.subject_input.read(cx).value().as_str() != subject_val.as_str() {
                self.subject_input
                    .update(cx, |s, cx| s.set_value(subject_val, window, cx));
            }
            if self.body_input.read(cx).value().as_str() != body_val.as_str() {
                self.body_input
                    .update(cx, |s, cx| s.set_value(body_val.clone(), window, cx));
            }
        }

        let forgotten_att_warn = detect_forgotten_attachment(&body_val, attachments.len());
        let reply_all_outside_warn = match (&reply_all_orig_to, &reply_all_orig_cc) {
            (Some(t), Some(c)) => detect_reply_all_outside_recipient(&from_email, t, c),
            _ => false,
        };
        let ws_cc_toggle = self.workspace.clone();
        let ws_plain = self.workspace.clone();
        let ws_attach = self.workspace.clone();
        let ws_save_draft = self.workspace.clone();
        let ws_save_tmpl = self.workspace.clone();
        let ws_sched = self.workspace.clone();
        let ws_bold = self.workspace.clone();
        let ws_italic = self.workspace.clone();
        let ws_quote = self.workspace.clone();
        let ws_list = self.workspace.clone();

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
            .debug_selector(|| "compose-backdrop".into())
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
                    .w(px(660.))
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
                                    .debug_selector(|| "compose-close-x".into())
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
                                    )
                                    .child(
                                        div()
                                            .id("compose-cc-bcc-toggle")
                                            .debug_selector(|| "compose-cc-bcc-toggle".into())
                                            .px(px(6.))
                                            .py(px(2.))
                                            .rounded(theme.radius_sm)
                                            .text_size(px(11.))
                                            .text_color(theme.text_tertiary)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                                            .on_click(move |_, _, cx| {
                                                ws_cc_toggle.update(cx, |w, cx| {
                                                    w.compose.show_cc_bcc = !w.compose.show_cc_bcc;
                                                    cx.notify();
                                                });
                                            })
                                            .child(if show_cc_bcc { "Hide Cc/Bcc" } else { "Cc/Bcc" }),
                                    ),
                            )
                            .when(show_cc_bcc, |this| {
                                this.child(
                                    h_flex()
                                        .w_full()
                                        .h(px(34.))
                                        .px(px(10.))
                                        .gap(px(8.))
                                        .items_center()
                                        .rounded(theme.radius_md)
                                        .bg(theme.background)
                                        .border_1()
                                        .border_color(theme.border)
                                        .child(div().w(px(52.)).text_size(px(12.)).text_color(theme.text_tertiary).child("Cc"))
                                        .child(div().flex_1().min_w_0().text_size(px(12.5)).child(Input::new(&self.cc_input).appearance(false))),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .h(px(34.))
                                        .px(px(10.))
                                        .gap(px(8.))
                                        .items_center()
                                        .rounded(theme.radius_md)
                                        .bg(theme.background)
                                        .border_1()
                                        .border_color(theme.border)
                                        .child(div().w(px(52.)).text_size(px(12.)).text_color(theme.text_tertiary).child("Bcc"))
                                        .child(div().flex_1().min_w_0().text_size(px(12.5)).child(Input::new(&self.bcc_input).appearance(false))),
                                )
                            })
                            // Guardrail banners
                            .when(reply_all_outside_warn, |this| {
                                this.child(
                                    div()
                                        .id("compose-reply-all-outside-warn")
                                        .px(px(10.))
                                        .py(px(6.))
                                        .rounded(theme.radius_sm)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.warning)
                                        .text_size(px(11.5))
                                        .text_color(theme.warning)
                                        .child("Heads up: you are replying all from an address not listed in To or Cc."),
                                )
                            })
                            .when(forgotten_att_warn, |this| {
                                this.child(
                                    div()
                                        .id("compose-forgotten-att-warn")
                                        .px(px(10.))
                                        .py(px(6.))
                                        .rounded(theme.radius_sm)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.warning)
                                        .text_size(px(11.5))
                                        .text_color(theme.warning)
                                        .child("Did you mean to attach a file? You mentioned an attachment, but none is attached."),
                                )
                            })
                            // Formatting & Templates toolbar
                            .child({
                                let mut bar = h_flex()
                                    .id("compose-format-bar")
                                    .w_full()
                                    .gap(px(4.))
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .id("fmt-bold")
                                            .debug_selector(|| "fmt-bold".into())
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::BOLD)
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ws_bold.update(cx, |w, cx| {
                                                    w.compose.body.push_str("**bold**");
                                                    w.compose.session_id = w.compose.session_id.wrapping_add(1);
                                                    cx.notify();
                                                });
                                            })
                                            .child("B"),
                                    )
                                    .child(
                                        div()
                                            .id("fmt-italic")
                                            .debug_selector(|| "fmt-italic".into())
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ws_italic.update(cx, |w, cx| {
                                                    w.compose.body.push_str("_italic_");
                                                    w.compose.session_id = w.compose.session_id.wrapping_add(1);
                                                    cx.notify();
                                                });
                                            })
                                            .child("I"),
                                    )
                                    .child(
                                        div()
                                            .id("fmt-quote")
                                            .debug_selector(|| "fmt-quote".into())
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ws_quote.update(cx, |w, cx| {
                                                    w.compose.body.push_str("\n> ");
                                                    w.compose.session_id = w.compose.session_id.wrapping_add(1);
                                                    cx.notify();
                                                });
                                            })
                                            .child("❝"),
                                    )
                                    .child(
                                        div()
                                            .id("fmt-list")
                                            .debug_selector(|| "fmt-list".into())
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ws_list.update(cx, |w, cx| {
                                                    w.compose.body.push_str("\n• ");
                                                    w.compose.session_id = w.compose.session_id.wrapping_add(1);
                                                    cx.notify();
                                                });
                                            })
                                            .child("• List"),
                                    )
                                    .child(
                                        div()
                                            .id("fmt-plain-toggle")
                                            .debug_selector(|| "fmt-plain-toggle".into())
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(if plain_text_mode {
                                                theme.accent_soft
                                            } else {
                                                theme.surface_secondary
                                            })
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .text_color(if plain_text_mode {
                                                theme.accent
                                            } else {
                                                theme.text_secondary
                                            })
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ws_plain.update(cx, |w, cx| {
                                                    w.compose.plain_text_mode = !w.compose.plain_text_mode;
                                                    cx.notify();
                                                });
                                            })
                                            .child(if plain_text_mode { "Plain Text" } else { "Rich Text" }),
                                    )
                                    .child(
                                        div()
                                            .id("compose-attach-btn")
                                            .debug_selector(|| "compose-attach-btn".into())
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .text_color(theme.text_secondary)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                                            .on_click(move |_, _, cx| {
                                                ws_attach.update(cx, |w, cx| w.pick_compose_attachments(cx));
                                            })
                                            .child("Attach"),
                                    )
                                    .child(
                                        div()
                                            .id("compose-save-template")
                                            .debug_selector(|| "compose-save-template".into())
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .text_color(theme.text_secondary)
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ws_save_tmpl.update(cx, |w, cx| w.save_compose_as_template(cx));
                                            })
                                            .child("+ Template"),
                                    );
                                for tmpl in templates.into_iter().take(3) {
                                    let tid = tmpl.id;
                                    let ws_apply = self.workspace.clone();
                                    bar = bar.child(
                                        div()
                                            .id(("compose-tmpl", tid as usize))
                                            .debug_selector(move || format!("compose-tmpl-{tid}"))
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.accent_soft)
                                            .text_size(px(10.5))
                                            .text_color(theme.accent)
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ws_apply.update(cx, |w, cx| w.apply_template(tid, cx));
                                            })
                                            .child(SharedString::from(tmpl.name)),
                                    );
                                }
                                bar
                            })
                            // Attachment chips
                            .when(!attachments.is_empty(), |this| {
                                let mut row = h_flex()
                                    .id("compose-attachments-row")
                                    .w_full()
                                    .flex_wrap()
                                    .gap(px(6.))
                                    .items_center();
                                for (idx, path) in attachments.iter().enumerate() {
                                    let name = path
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("file")
                                        .to_string();
                                    let size_str = std::fs::metadata(path)
                                        .map(|m| format!(" ({})", format_file_size(m.len() as usize)))
                                        .unwrap_or_default();
                                    let ws_rm = self.workspace.clone();
                                    row = row.child(
                                        h_flex()
                                            .id(("compose-att-chip", idx))
                                            .gap(px(5.))
                                            .items_center()
                                            .px(px(8.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .text_color(theme.text_primary)
                                            .child(icon(IconName::Attach, px(11.), theme.text_tertiary))
                                            .child(SharedString::from(format!("{name}{size_str}")))
                                            .child(
                                                div()
                                                    .id(("compose-att-remove", idx))
                                                    .debug_selector(move || format!("compose-att-remove-{idx}"))
                                                    .px(px(3.))
                                                    .cursor_pointer()
                                                    .text_color(theme.text_tertiary)
                                                    .hover(|s| s.text_color(theme.danger))
                                                    .on_click(move |_, _, cx| {
                                                        ws_rm.update(cx, |w, cx| {
                                                            w.remove_compose_attachment(idx, cx);
                                                        });
                                                    })
                                                    .child("×"),
                                            ),
                                    );
                                }
                                this.child(row)
                            })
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
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_x_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .child("Ctrl+Enter sends · Esc discards"),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .id("compose-cancel-btn")
                                            .debug_selector(|| "compose-cancel-btn".into())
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
                                            .id("compose-save-draft-btn")
                                            .debug_selector(|| "compose-save-draft-btn".into())
                                            .h(px(30.))
                                            .px(px(10.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_secondary)
                                            .hover(|s| {
                                                s.bg(theme.nav_selected)
                                                    .text_color(theme.text_primary)
                                            })
                                            .on_click(move |_, _, cx| {
                                                ws_save_draft.update(cx, |w, cx| w.save_compose_draft(cx));
                                            })
                                            .child("Save Draft"),
                                    )
                                    .child(
                                        div()
                                            .id("compose-schedule-btn")
                                            .debug_selector(|| "compose-schedule-btn".into())
                                            .h(px(30.))
                                            .px(px(10.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_secondary)
                                            .hover(|s| {
                                                s.bg(theme.nav_selected)
                                                    .text_color(theme.text_primary)
                                            })
                                            .on_click(move |_, _, cx| {
                                                ws_sched.update(cx, |w, cx| w.schedule_compose_send(86_400, cx));
                                            })
                                            .child("Schedule"),
                                    )
                                    .child(
                                        div()
                                            .id("compose-send-btn")
                                            .debug_selector(|| "compose-send-btn".into())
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

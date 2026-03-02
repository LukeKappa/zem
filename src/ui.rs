use gpui::{InteractiveElement, StatefulInteractiveElement, *};

use crate::backend::{BackendCommand, BackendEvent, BackendService, EnvelopeSummary};

// ---- App State ----

#[derive(Clone, Debug, PartialEq)]
pub enum LoadingState {
    Idle,
    Connecting,
    Loading,
}

#[derive(Clone, Debug, Default)]
pub struct ComposeState {
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// The shared application model state.
pub struct AppState {
    pub service: Option<BackendService>,

    pub folders: Vec<String>,
    pub selected_folder: Option<usize>,

    pub envelopes: Vec<EnvelopeSummary>,
    pub selected_envelope: Option<usize>,

    pub message_body: Option<String>,
    pub current_folder: String,
    pub current_uid: Option<String>,

    pub loading: LoadingState,
    pub status_msg: Option<String>,
    pub error_msg: Option<String>,

    pub composing: bool,
    pub compose: ComposeState,
    pub my_email: String,
}

impl AppState {
    pub fn new(service: BackendService, my_email: String) -> Self {
        Self {
            service: Some(service),
            folders: vec![],
            selected_folder: None,
            envelopes: vec![],
            selected_envelope: None,
            message_body: None,
            current_folder: "INBOX".into(),
            current_uid: None,
            loading: LoadingState::Connecting,
            status_msg: Some("Connecting…".into()),
            error_msg: None,
            composing: false,
            compose: ComposeState::default(),
            my_email,
        }
    }

    fn send_cmd(&self, cmd: BackendCommand) {
        if let Some(svc) = &self.service {
            let _ = svc.cmd_tx.try_send(cmd);
        }
    }

    pub fn select_folder(&mut self, idx: usize) {
        self.selected_folder = Some(idx);
        self.selected_envelope = None;
        self.message_body = None;
        self.envelopes = vec![];
        if let Some(name) = self.folders.get(idx) {
            let folder = name.clone();
            self.current_folder = folder.clone();
            self.loading = LoadingState::Loading;
            self.send_cmd(BackendCommand::ListEnvelopes { folder });
        }
    }

    pub fn select_envelope(&mut self, idx: usize) {
        self.selected_envelope = Some(idx);
        self.message_body = None;
        if let Some(env) = self.envelopes.get(idx) {
            let folder = self.current_folder.clone();
            let uid = env.id.clone();
            self.current_uid = Some(uid.clone());
            self.loading = LoadingState::Loading;
            self.send_cmd(BackendCommand::GetMessage { folder, uid });
        }
    }

    pub fn handle_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::ConnectionReady => {
                self.status_msg = Some("Connected".into());
            }
            BackendEvent::FoldersLoaded(names) => {
                self.folders = names;
                self.loading = LoadingState::Idle;
                self.status_msg = None;
                if !self.folders.is_empty() {
                    self.select_folder(0);
                }
            }
            BackendEvent::EnvelopesLoaded { envelopes, .. } => {
                self.envelopes = envelopes;
                self.loading = LoadingState::Idle;
            }
            BackendEvent::MessageLoaded { body, .. } => {
                self.message_body = Some(body);
                self.loading = LoadingState::Idle;
            }
            BackendEvent::EmailSent => {
                self.composing = false;
                self.compose = ComposeState::default();
                self.status_msg = Some("Email sent!".into());
            }
            BackendEvent::Error(e) => {
                self.error_msg = Some(e);
                self.loading = LoadingState::Idle;
            }
        }
    }
}

// ---- Root View ----

pub struct ZemApp {
    pub state: AppState,
    _event_task: Task<()>,
}

impl ZemApp {
    pub fn new(state: AppState, cx: &mut Context<Self>) -> Self {
        let event_rx = state.service.as_ref().map(|s| s.event_rx.clone());
        let view = cx.weak_entity();
        let mut async_cx = cx.to_async();
        let task = cx.foreground_executor().spawn(async move {
            if let Some(rx) = event_rx {
                loop {
                    let event = match rx.recv_async().await {
                        Ok(e) => e,
                        Err(_) => break,
                    };
                    let ok = view
                        .update(&mut async_cx, |app, cx| {
                            app.state.handle_event(event);
                            cx.notify();
                        })
                        .is_ok();
                    if !ok {
                        break;
                    }
                }
            }
        });

        Self {
            state,
            _event_task: task,
        }
    }
}

impl Render for ZemApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x13131a))
            .text_color(rgb(0xe0e0e8))
            .font_family("monospace")
            // Main 3-pane layout
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .overflow_hidden()
                    .child(self.render_sidebar(cx))
                    .child(self.render_message_list(cx))
                    .child(if self.state.composing {
                        self.render_compose(cx)
                    } else {
                        self.render_reading_pane(cx)
                    }),
            )
            // Status bar
            .child(self.render_statusbar())
    }
}

impl ZemApp {
    fn render_statusbar(&self) -> impl IntoElement {
        let (msg, color) = if let Some(err) = &self.state.error_msg {
            (err.clone(), rgb(0xff6060u32))
        } else if let Some(s) = &self.state.status_msg {
            (s.clone(), rgb(0x8888aau32))
        } else if self.state.loading != LoadingState::Idle {
            ("Loading…".into(), rgb(0xaaaacc))
        } else {
            let folder = &self.state.current_folder;
            let count = self.state.envelopes.len();
            (format!("{folder}  ({count} messages)  [c] compose  [j/k] navigate  [r] refresh"), rgb(0x555566))
        };

        div()
            .h(px(22.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .bg(rgb(0x0a0a12))
            .border_t_1()
            .border_color(rgb(0x2a2a3a))
            .text_xs()
            .text_color(color)
            .child(msg)
    }

    fn render_sidebar(&self, cx: &mut Context<ZemApp>) -> impl IntoElement {
        let mut pane = div()
            .flex()
            .flex_col()
            .w(px(200.0))
            .flex_shrink_0()
            .bg(rgb(0x0d0d14))
            .border_r_1()
            .border_color(rgb(0x2a2a3a))
            // Header
            .child(
                div()
                    .px(px(14.0))
                    .py(px(14.0))
                    .border_b_1()
                    .border_color(rgb(0x2a2a3a))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0x8888ffu32))
                            .child("ZEM"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x5555aa))
                            .mt(px(2.0))
                            .child(self.state.my_email.clone()),
                    ),
            )
            .child(
                div()
                    .px(px(14.0))
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .text_xs()
                    .text_color(rgb(0x444455))
                    .font_weight(FontWeight::BOLD)
                    .child("MAILBOXES"),
            );

        if self.state.loading == LoadingState::Connecting {
            pane = pane.child(
                div()
                    .px(px(14.0))
                    .py(px(8.0))
                    .text_xs()
                    .text_color(rgb(0x5555aa))
                    .child("Connecting…"),
            );
        }

        for (i, name) in self.state.folders.iter().enumerate() {
            let is_selected = self.state.selected_folder == Some(i);
            let name = name.clone();
            let folder_row = div()
                .px(px(12.0))
                .py(px(7.0))
                .mx(px(4.0))
                .rounded(px(4.0))
                .cursor(CursorStyle::PointingHand)
                .bg(if is_selected { rgb(0x1e1e38u32) } else { rgb(0x0d0d14u32) })
                .text_color(if is_selected { rgb(0xa0a0ffu32) } else { rgb(0x888899u32) })
                .text_sm()
                .id(ElementId::Integer(i as u64))
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.state.select_folder(i);
                    cx.notify();
                }))
                .child(name);
            pane = pane.child(folder_row);
        }

        // Compose button at bottom
        pane.child(div().flex_1()) // spacer
            .child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .mx(px(4.0))
                    .mb(px(8.0))
                    .rounded(px(4.0))
                    .bg(rgb(0x1a1a44u32))
                    .text_color(rgb(0x8888ffu32))
                    .text_xs()
                    .cursor(CursorStyle::PointingHand)
                    .id("compose-btn")
                    .on_click(cx.listener(|this, _, _window, cx| {
                        this.state.composing = true;
                        cx.notify();
                    }))
                    .child("[c] Compose"),
            )
    }

    fn render_message_list(&self, cx: &mut Context<ZemApp>) -> impl IntoElement {
        let folder_name = self
            .state
            .selected_folder
            .and_then(|i| self.state.folders.get(i))
            .cloned()
            .unwrap_or_else(|| "Inbox".into());

        let mut pane = div()
            .flex()
            .flex_col()
            .w(px(300.0))
            .flex_shrink_0()
            .bg(rgb(0x10101a))
            .border_r_1()
            .border_color(rgb(0x2a2a3a))
            .child(
                div()
                    .px(px(14.0))
                    .py(px(13.0))
                    .border_b_1()
                    .border_color(rgb(0x2a2a3a))
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xccccdd))
                            .child(folder_name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x444455))
                            .child(format!("{}", self.state.envelopes.len())),
                    ),
            );

        if self.state.loading == LoadingState::Loading && self.state.envelopes.is_empty() {
            pane = pane.child(
                div()
                    .px(px(14.0))
                    .py(px(12.0))
                    .text_xs()
                    .text_color(rgb(0x555566))
                    .child("Loading…"),
            );
        }

        for (i, env) in self.state.envelopes.iter().enumerate() {
            let is_selected = self.state.selected_envelope == Some(i);
            let from = env.from.clone();
            let subject = env.subject.clone();
            let date = env.date.clone();
            let is_read = env.is_read;

            let row = div()
                .flex()
                .flex_col()
                .px(px(14.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(rgb(0x1a1a28))
                .bg(if is_selected { rgb(0x17172a) } else { rgb(0x10101a) })
                .cursor(CursorStyle::PointingHand)
                .id(ElementId::Integer((i + 1000) as u64))
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.state.select_envelope(i);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(if is_read {
                                    FontWeight::NORMAL
                                } else {
                                    FontWeight::BOLD
                                })
                                .text_color(if is_selected {
                                    rgb(0xb0b0ff)
                                } else if !is_read {
                                    rgb(0xddddeeu32)
                                } else {
                                    rgb(0x888899)
                                })
                                .child(from),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x444455))
                                .child(date),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if is_selected {
                            rgb(0x8888cc)
                        } else {
                            rgb(0x666677)
                        })
                        .mt(px(2.0))
                        .child(subject),
                );

            pane = pane.child(row);
        }

        pane
    }

    fn render_reading_pane(&self, _cx: &mut Context<ZemApp>) -> Div {
        let container = div().flex().flex_col().flex_1().bg(rgb(0x13131a));

        if let Some(idx) = self.state.selected_envelope {
            if let Some(env) = self.state.envelopes.get(idx) {
                let body = self
                    .state
                    .message_body
                    .clone()
                    .unwrap_or_else(|| if self.state.loading == LoadingState::Loading {
                        "Loading message…".into()
                    } else {
                        "(empty)".into()
                    });

                let header = div()
                    .flex()
                    .flex_col()
                    .px(px(24.0))
                    .py(px(18.0))
                    .border_b_1()
                    .border_color(rgb(0x2a2a3a))
                    .bg(rgb(0x10101a))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xe0e0f0))
                            .child(env.subject.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .mt(px(8.0))
                            .gap(px(20.0))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0x8888aa))
                                    .child(format!("From: {}", env.from)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0x444455))
                                    .child(env.date.clone()),
                            ),
                    );

                let body_pane = div()
                    .flex_1()
                    .px(px(24.0))
                    .py(px(20.0))
                    .text_sm()
                    .text_color(rgb(0xbbbbcc))
                    .line_height(rems(1.65))
                    .child(body);

                return container.child(header).child(body_pane);
            }
        }

        container.child(
            div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_color(rgb(0x333344))
                        .text_sm()
                        .child("No message selected"),
                )
                .child(
                    div()
                        .text_color(rgb(0x2a2a38))
                        .text_xs()
                        .child("Select a folder and message from the left panels"),
                ),
        )
    }

    fn render_compose(&self, cx: &mut Context<ZemApp>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .bg(rgb(0x13131a))
            .p(px(24.0))
            // Header
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .mb(px(20.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xe0e0f0))
                            .child("New Message"),
                    )
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(4.0))
                            .bg(rgb(0x2a2a3a))
                            .text_xs()
                            .text_color(rgb(0x888899))
                            .cursor(CursorStyle::PointingHand)
                            .id("discard-btn")
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.state.composing = false;
                                cx.notify();
                            }))
                            .child("[Esc] Discard"),
                    ),
            )
            // Form fields (display only - full text input requires more GPUI work)
            .child(compose_field("To:", &self.state.compose.to))
            .child(compose_field("Subject:", &self.state.compose.subject))
            .child(
                div()
                    .mt(px(12.0))
                    .flex_1()
                    .p(px(12.0))
                    .rounded(px(4.0))
                    .bg(rgb(0x0d0d14))
                    .border_1()
                    .border_color(rgb(0x2a2a3a))
                    .text_sm()
                    .text_color(rgb(0x888899))
                    .child(if self.state.compose.body.is_empty() {
                        "Message body…".into()
                    } else {
                        self.state.compose.body.clone()
                    }),
            )
            // Send button
            .child(
                div()
                    .mt(px(12.0))
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .px(px(16.0))
                            .py(px(8.0))
                            .rounded(px(4.0))
                            .bg(rgb(0x2a2a5a))
                            .text_sm()
                            .text_color(rgb(0xa0a0ff))
                            .cursor(CursorStyle::PointingHand)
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
                            .child("Send →"),
                    ),
            )
    }
}

fn compose_field(label: &str, value: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .mb(px(8.0))
        .child(
            div()
                .w(px(60.0))
                .text_xs()
                .text_color(rgb(0x555566))
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .p(px(8.0))
                .rounded(px(4.0))
                .bg(rgb(0x0d0d14))
                .border_1()
                .border_color(rgb(0x2a2a3a))
                .text_sm()
                .text_color(rgb(0xccccdd))
                .child(if value.is_empty() {
                    format!("({label})")
                } else {
                    value.to_string()
                }),
        )
}

pub mod state;
mod sidebar;
mod message_list;
mod reading_pane;
mod compose;
mod statusbar;
mod header;
pub mod keybindings;
mod command_palette;
mod settings;

pub use state::AppState;

use std::time::{Duration, Instant};
use gpui::*;

use crate::auth::AuthService;
use crate::backend::BackendCommand;
use keybindings::Command;

// ── Vesper Palette ─────────────────────────────────────────────────
pub const BG: u32 = 0x101010;
pub const BG_SURFACE: u32 = 0x161616;
pub const BG_HOVER: u32 = 0x1E1E1E;
pub const BG_SELECTED: u32 = 0x252525;
pub const TEXT_PRIMARY: u32 = 0xFFFFFF;
pub const TEXT_SECONDARY: u32 = 0xADADAD;
pub const TEXT_MUTED: u32 = 0x707070;
pub const ACCENT: u32 = 0x6B8AFF;
pub const DANGER: u32 = 0xFF6060;

/// Connection timeout: 20 seconds.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// The root view for the Zem email client.
pub struct ZemApp {
    pub state: AppState,
    focus_handle: FocusHandle,
    _event_task: Task<()>,
    _auth_task: Option<Task<()>>,
    _timeout_task: Option<Task<()>>,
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

        let timeout_task = if state.connecting_since.is_some() {
            Some(Self::spawn_timeout_task(cx))
        } else {
            None
        };

        let focus_handle = cx.focus_handle();

        Self {
            state,
            focus_handle,
            _event_task: task,
            _auth_task: None,
            _timeout_task: timeout_task,
        }
    }

    /// Start the OAuth flow and listen for auth events.
    pub fn start_oauth(&mut self, cx: &mut Context<Self>) {
        let auth_service = match AuthService::start(&self.state.config) {
            Some(s) => s,
            None => return,
        };

        self.state.auth_status = state::AuthStatus::InProgress("starting…".into());

        let event_rx = auth_service.event_rx.clone();
        let view = cx.weak_entity();
        let mut async_cx = cx.to_async();

        let task = cx.foreground_executor().spawn(async move {
            loop {
                let event = match event_rx.recv_async().await {
                    Ok(e) => e,
                    Err(_) => break,
                };
                let ok = view
                    .update(&mut async_cx, |app, cx| {
                        app.state.handle_auth_event(event);
                        if app.state.connecting_since.is_some() && app._timeout_task.is_none() {
                            app._timeout_task = Some(Self::spawn_timeout_task(cx));
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        });

        self._auth_task = Some(task);
    }

    fn spawn_timeout_task(cx: &mut Context<Self>) -> Task<()> {
        let view = cx.weak_entity();
        let mut async_cx = cx.to_async();

        cx.foreground_executor().spawn(async move {
            loop {
                async_cx.background_executor().timer(Duration::from_secs(2)).await;
                let should_continue = view
                    .update(&mut async_cx, |app, cx| {
                        if let Some(since) = app.state.connecting_since {
                            if Instant::now().duration_since(since) > CONNECT_TIMEOUT {
                                app.state.handle_timeout();
                                app._timeout_task = None;
                                cx.notify();
                                return false;
                            }
                        } else {
                            app._timeout_task = None;
                            return false;
                        }
                        true
                    })
                    .unwrap_or(false);

                if !should_continue {
                    break;
                }
            }
        })
    }

    /// Execute a command from the palette or keybinding.
    pub fn execute_command(&mut self, cmd: Command, cx: &mut Context<Self>) {
        // Close the palette first
        self.state.show_command_palette = false;
        self.state.palette_query.clear();
        self.state.palette_selected = 0;

        match cmd {
            Command::ComposeNew => {
                self.state.composing = true;
                self.state.show_settings = false;
            }
            Command::SyncRefresh => {
                self.state.send_cmd(BackendCommand::ForceSync);
            }
            Command::ToggleSidebar => {
                self.state.sidebar_visible = !self.state.sidebar_visible;
            }
            Command::MarkAsRead => {
                // TODO: wire to backend when mark-read is implemented
                self.state.status_msg = Some("mark as read (todo)".into());
            }
            Command::OpenSettings => {
                self.state.show_settings = !self.state.show_settings;
                self.state.composing = false;
            }
            Command::OpenCommandPalette => {
                self.state.show_command_palette = true;
            }
        }
        cx.notify();
    }

    /// Handle a global key event.
    fn handle_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        // Escape closes overlays
        if event.keystroke.key.as_str() == "escape" {
            if self.state.editing_field.is_some() {
                self.state.editing_field = None;
                self.state.edit_buffer.clear();
                cx.notify();
                return;
            }
            if self.state.show_command_palette {
                self.state.show_command_palette = false;
                self.state.palette_query.clear();
                self.state.palette_selected = 0;
                cx.notify();
                return;
            }
            if self.state.show_settings {
                self.state.show_settings = false;
                cx.notify();
                return;
            }
        }

        // When editing a field, capture typing
        if let Some(key_path) = self.state.editing_field.clone() {
            let key = event.keystroke.key.as_str();
            if key == "backspace" {
                self.state.edit_buffer.pop();
                if key_path == "search" {
                    self.state.search_query = self.state.edit_buffer.clone();
                }
                cx.notify();
                return;
            }
            if key == "enter" {
                // Apply edit_buffer to config
                match key_path.as_str() {
                    "account.name" => self.state.config.account.name = self.state.edit_buffer.clone(),
                    "account.email" => self.state.config.account.email = self.state.edit_buffer.clone(),
                    "imap.host" => self.state.config.imap.host = self.state.edit_buffer.clone(),
                    "imap.port" => {
                        if let Ok(p) = self.state.edit_buffer.parse() {
                            self.state.config.imap.port = p;
                        }
                    }
                    "imap.login" => self.state.config.imap.login = self.state.edit_buffer.clone(),
                    "smtp.host" => {
                        if let Some(ref mut s) = self.state.config.smtp {
                            s.host = self.state.edit_buffer.clone();
                        }
                    }
                    "smtp.port" => {
                        if let Some(ref mut s) = self.state.config.smtp {
                            if let Ok(p) = self.state.edit_buffer.parse() {
                                s.port = p;
                            }
                        }
                    }
                    "smtp.login" => {
                        if let Some(ref mut s) = self.state.config.smtp {
                            s.login = self.state.edit_buffer.clone();
                        }
                    }
                    "alias.archive" => {
                        self.state.config.account.folder_aliases.insert("archive".into(), self.state.edit_buffer.clone());
                    }
                    "alias.trash" => {
                        self.state.config.account.folder_aliases.insert("trash".into(), self.state.edit_buffer.clone());
                    }
                    "alias.sent" => {
                        self.state.config.account.folder_aliases.insert("sent".into(), self.state.edit_buffer.clone());
                    }
                    _ => {}
                }
                self.state.editing_field = None;
                if key_path != "search" {
                    self.state.edit_buffer.clear();
                }
                cx.notify();
                return;
            }
            if key.len() == 1 && !event.keystroke.modifiers.control {
                self.state.edit_buffer.push_str(key);
                if key_path == "search" {
                    self.state.search_query = self.state.edit_buffer.clone();
                }
                cx.notify();
                return;
            }
            if key == "space" {
                self.state.edit_buffer.push(' ');
                if key_path == "search" {
                    self.state.search_query = self.state.edit_buffer.clone();
                }
                cx.notify();
                return;
            }
            if key == "dot" || key == "." {
                self.state.edit_buffer.push('.');
                if key_path == "search" {
                    self.state.search_query = self.state.edit_buffer.clone();
                }
                cx.notify();
                return;
            }
            return; // Eat other keys while editing
        }

        // When palette is open, handle typing/navigation
        if self.state.show_command_palette {
            let key = event.keystroke.key.as_str();
            if key == "backspace" {
                self.state.palette_query.pop();
                self.state.palette_selected = 0;
                cx.notify();
                return;
            }
            if key == "up" {
                self.state.palette_selected = self.state.palette_selected.saturating_sub(1);
                cx.notify();
                return;
            }
            if key == "down" {
                self.state.palette_selected += 1;
                cx.notify();
                return;
            }
            if key == "enter" {
                let query = self.state.palette_query.to_lowercase();
                let commands = Command::palette_commands();
                let filtered: Vec<Command> = if query.is_empty() {
                    commands
                } else {
                    commands
                        .into_iter()
                        .filter(|c| c.label().to_lowercase().contains(&query))
                        .collect()
                };
                if let Some(cmd) = filtered.into_iter().nth(self.state.palette_selected) {
                    self.execute_command(cmd, cx);
                }
                return;
            }
            // Type characters into query
            if key.len() == 1 && !event.keystroke.modifiers.control {
                self.state.palette_query.push_str(key);
                self.state.palette_selected = 0;
                cx.notify();
                return;
            }
            if key == "space" {
                self.state.palette_query.push(' ');
                self.state.palette_selected = 0;
                cx.notify();
                return;
            }
        }

        // Global keybinding match
        if event.keystroke.modifiers.control {
            let key_str = event.keystroke.key.as_str();
            if let Some(ch) = key_str.chars().next() {
                if key_str.len() == 1 {
                    if let Some(cmd) = self.state.keybindings.match_key(
                        ch,
                        true,
                        event.keystroke.modifiers.shift,
                        event.keystroke.modifiers.alt,
                    ) {
                        self.execute_command(cmd, cx);
                    }
                }
            }
        }
    }
}

impl Render for ZemApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Ensure the root always has keyboard focus so shortcuts work
        self.focus_handle.focus(window);

        let mut root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT_PRIMARY))
            .font_family("Inter, Helvetica Neue, Arial, sans-serif")
            .id("zem-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                this.handle_key_down(event, cx);
            }))
            // Top bar
            .child(self.render_header(cx))
            .child(if self.state.is_authenticated() {
                // Main content
                let mut main_row = div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .overflow_hidden();

                // Sidebar (toggleable)
                if self.state.sidebar_visible {
                    main_row = main_row.child(self.render_sidebar(cx));
                }

                // Message list
                main_row = main_row.child(self.render_message_list(cx));

                // Right panel: settings, compose, or reading pane
                main_row = main_row.child(if self.state.show_settings {
                    self.render_settings(cx)
                } else if self.state.composing {
                    self.render_compose(cx)
                } else {
                    self.render_reading_pane(cx)
                });

                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .overflow_hidden()
                    .child(main_row)
                    .child(self.render_statusbar())
            } else {
                // Not authenticated
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT_SECONDARY))
                            .child(match &self.state.auth_status {
                                state::AuthStatus::InProgress(msg) => msg.clone(),
                                state::AuthStatus::NeedsLogin => {
                                    "Click \"sign in →\" above to get started.".to_string()
                                }
                                state::AuthStatus::Failed(e) => e.clone(),
                                _ => String::new(),
                            }),
                    )
            });

        // Command palette overlay
        if self.state.show_command_palette {
            root = root.child(self.render_command_palette(cx));
        }

        root
    }
}

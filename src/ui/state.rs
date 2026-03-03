use std::time::Instant;

use crate::auth::AuthEvent;
use crate::backend::{BackendCommand, BackendEvent, BackendService, EnvelopeSummary};
use crate::config::Config;

use super::keybindings::KeybindingManager;

/// Loading state for async operations.
#[derive(Clone, Debug, PartialEq)]
pub enum LoadingState {
    Idle,
    Connecting,
    Loading,
}

/// Authentication status.
#[derive(Clone, Debug, PartialEq)]
pub enum AuthStatus {
    /// No OAuth configured — skip login, use password auth.
    NotRequired,
    /// Tokens already exist in keyring — go straight to inbox.
    Ready,
    /// Waiting for user to click "Sign in".
    NeedsLogin,
    /// OAuth flow in progress.
    InProgress(String),
    /// OAuth flow completed successfully.
    Authenticated,
    /// OAuth flow failed.
    Failed(String),
}

/// State for the compose-email form.
#[derive(Clone, Debug, Default)]
pub struct ComposeState {
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// Settings view mode.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsMode {
    Menu,
    Text,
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

    pub auth_status: AuthStatus,
    pub config: Config,

    /// When the backend started connecting — used for 20s timeout.
    pub connecting_since: Option<Instant>,

    // Command palette / settings state
    pub show_command_palette: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    pub show_settings: bool,
    pub settings_mode: SettingsMode,
    pub sidebar_visible: bool,
    pub keybindings: KeybindingManager,
    pub editing_field: Option<String>,
    pub edit_buffer: String,
    pub search_query: String,
}

impl AppState {
    pub fn new(service: BackendService, config: Config) -> Self {
        let mut my_email = config.account.email.clone();

        // Determine initial auth status.
        // Check if we have a stored email from a previous OAuth login,
        // and use that for token lookup instead of the config email.
        let stored_email = crate::auth::token_store::load_stored_email();
        if let Some(ref real) = stored_email {
            my_email = real.clone();
        }

        let auth_status = if config.oauth.is_none() {
            AuthStatus::NotRequired
        } else if crate::auth::token_store::load_tokens(&my_email).is_some() {
            AuthStatus::Ready
        } else {
            AuthStatus::NeedsLogin
        };

        let connecting = matches!(auth_status, AuthStatus::NotRequired | AuthStatus::Ready);

        Self {
            service: Some(service),
            folders: vec![],
            selected_folder: None,
            envelopes: vec![],
            selected_envelope: None,
            message_body: None,
            current_folder: "INBOX".into(),
            current_uid: None,
            loading: if connecting {
                LoadingState::Connecting
            } else {
                LoadingState::Idle
            },
            status_msg: if connecting {
                Some("connecting…".into())
            } else {
                None
            },
            error_msg: None,
            composing: false,
            compose: ComposeState::default(),
            my_email,
            auth_status,
            config,
            connecting_since: if connecting {
                Some(Instant::now())
            } else {
                None
            },
            show_command_palette: false,
            palette_query: String::new(),
            palette_selected: 0,
            show_settings: false,
            settings_mode: SettingsMode::Menu,
            sidebar_visible: true,
            keybindings: {
                let mut kb = KeybindingManager::new();
                kb.load_from_settings();
                kb
            },
            editing_field: None,
            edit_buffer: String::new(),
            search_query: String::new(),
        }
    }

    pub fn send_cmd(&self, cmd: BackendCommand) {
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
                self.status_msg = Some("connected".into());
                self.connecting_since = None; // connection succeeded, cancel timeout
                self.send_cmd(BackendCommand::ListFolders);
            }
            BackendEvent::Status(msg) => {
                self.status_msg = Some(msg);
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
                self.status_msg = Some("email sent".into());
            }
            BackendEvent::Error(e) => {
                self.error_msg = Some(e);
                self.loading = LoadingState::Idle;
            }
        }
    }

    pub fn handle_auth_event(&mut self, event: AuthEvent) {
        match event {
            AuthEvent::Status(msg) => {
                self.auth_status = AuthStatus::InProgress(msg);
            }
            AuthEvent::Success { email } => {
                self.auth_status = AuthStatus::Authenticated;
                // Update email from OAuth-discovered email
                self.my_email = email;
                self.error_msg = None;
                self.status_msg = Some("reconnecting…".into());
                self.connecting_since = Some(Instant::now());
                self.send_cmd(BackendCommand::Reconnect);
            }
            AuthEvent::Failed(msg) => {
                self.auth_status = AuthStatus::Failed(msg);
            }
        }
    }

    /// Whether the app should show the inbox (vs the login screen).
    pub fn is_authenticated(&self) -> bool {
        matches!(
            self.auth_status,
            AuthStatus::NotRequired | AuthStatus::Ready | AuthStatus::Authenticated
        )
    }

    /// Handle connection timeout — clears tokens and resets to sign-in.
    pub fn handle_timeout(&mut self) {
        crate::auth::token_store::clear_tokens(&self.my_email);
        self.auth_status = AuthStatus::NeedsLogin;
        self.connecting_since = None;
        self.loading = LoadingState::Idle;
        self.status_msg = None;
        self.error_msg = Some("Connection timed out. Please sign in again.".into());
    }

    pub fn save_config(&mut self) {
        let path = crate::config::Config::path();
        if let Ok(toml) = toml::to_string_pretty(&self.config) {
            let _ = std::fs::write(path, toml);
            self.status_msg = Some("Config saved".into());
        }
    }
}

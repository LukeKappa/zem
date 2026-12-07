use std::collections::{HashMap, HashSet, VecDeque};

use gpui::Context;

use crate::auth::{AuthEvent, AuthService};
use crate::backend::types::{
    ComposeDraft, DisplayDensity, EmailTemplate, InboxCategory, InboxLayout, LocalFilter,
    NudgeItem, ReadingPaneMode, ScheduledEmail, SnoozedItem, StarType, UserLabel,
    VacationSettings,
};
use crate::backend::worker::ENVELOPE_PAGE_SIZE;
use crate::backend::{BackendCommand, BackendEvent, BackendService, EnvelopeSummary};
use crate::config::Config;

use super::keybinds::{KeybindAction, KeybindConfig};
use super::rich_body::{compose_text_to_html, compute_nudges};
use super::theme::{Theme, ThemePreset, ThemesFile, sync_gpui_component_theme};

/// Maximum number of full message bodies kept in RAM simultaneously (older ones remain in SQLite).
const MAX_CACHED_BODIES: usize = 16;
/// Maximum displayable raw body size kept in RAM per message (256 KiB).
const MAX_BODY_BYTES: usize = 256 * 1024;

/// Top-level route in the 48px Activity Rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveRoute {
    Mail,
    Starred,
    Snoozed,
    Scheduled,
    Settings,
}

/// Filter applied to the current email list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailFilter {
    All,
    Unread,
    Starred,
}

/// Which text input currently captures keystrokes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveInput {
    None,
    Search,
    FindInEmail,
    CommandPalette,
    ComposeTo,
    ComposeCc,
    ComposeBcc,
    ComposeSubject,
    ComposeBody,
}

/// Undoable action held in the bottom-left Undo toast.
#[derive(Clone, Debug)]
pub enum UndoActionKind {
    SendEmail {
        from: String,
        to: String,
        cc: String,
        bcc: String,
        subject: String,
        body: String,
        plain_text: bool,
        in_reply_to: Option<String>,
        references: Option<String>,
        attachments: Vec<String>,
        send_at_epoch: u64,
    },
    Archive {
        folder: String,
        envelope: EnvelopeSummary,
    },
    Delete {
        folder: String,
        envelope: EnvelopeSummary,
    },
}

#[derive(Clone, Debug)]
pub struct PendingUndoToast {
    pub id: u64,
    pub message: String,
    pub action: UndoActionKind,
    pub is_send_hold: bool,
}

/// State of the Compose / Reply / Forward sheet.
#[derive(Clone, Debug, Default)]
pub struct ComposeState {
    pub open: bool,
    pub session_id: u64,
    pub mode_title: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub show_cc_bcc: bool,
    pub subject: String,
    pub body: String,
    pub plain_text_mode: bool,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub reply_all_orig_to: Option<String>,
    pub reply_all_orig_cc: Option<String>,
    pub attachments: Vec<std::path::PathBuf>,
    pub draft_id: Option<i64>,
    pub error: Option<String>,
}

/// Central application workspace state shared by all GPUI views.
///
/// Memory efficiency invariants:
/// - Only the currently active folder's loaded pages live in RAM (`active_envelopes`);
///   other folders are persisted in SQLite and loaded on demand.
/// - `visible_indices` caches the filtered index slice so rendering never clones envelopes.
/// - Message bodies use a strict LRU cap (`MAX_CACHED_BODIES`) and size cap (`MAX_BODY_BYTES`).
pub struct Workspace {
    pub config: Config,
    pub persist_config: bool,
    pub cmd_tx: flume::Sender<BackendCommand>,
    pub theme: Theme,

    // Navigation & shell chrome
    pub active_route: ActiveRoute,
    pub sidebar_collapsed: bool,
    pub active_input: ActiveInput,
    pub input_selected_all: bool,

    // Connection & sync status
    pub connected: bool,
    pub is_demo_mode: bool,
    pub syncing: bool,
    pub oauth_in_progress: bool,
    pub last_synced_epoch: Option<u64>,
    pub status_message: String,
    pub last_error: Option<String>,
    pub auth_status: Option<String>,

    // Themes & Keybinds
    pub themes_file: ThemesFile,
    pub available_themes: Vec<Theme>,
    pub keybinds: KeybindConfig,
    pub recording_keybind: Option<KeybindAction>,
    pub settings_notice: Option<String>,

    // Mail data (memory-bounded)
    pub folders: Vec<String>,
    pub selected_folder: String,
    /// Envelopes loaded for `selected_folder` only (paginated).
    pub active_envelopes: Vec<EnvelopeSummary>,
    /// Fast UID lookup for deduplicating paginated fetches.
    active_uid_set: HashSet<String>,
    /// Pre-computed filtered indices into `active_envelopes` (or `starred_list` when on Starred route).
    pub visible_indices: Vec<usize>,
    /// Lightweight per-folder unread counts for sidebar badges.
    pub unread_counts: HashMap<String, usize>,
    /// Pagination state for `selected_folder`.
    pub next_page: usize,
    pub has_more_pages: bool,
    pub loading_more: bool,

    /// LRU-bounded in-memory cache of message bodies.
    bodies: HashMap<(String, String), String>,
    body_lru: VecDeque<(String, String)>,
    pub loading_body_uid: Option<String>,
    pub selected_email_uid: Option<String>,

    /// Starred message UIDs and lightweight copies so Starred view works across folders.
    pub starred_uids: HashSet<String>,
    pub starred_envelopes: Vec<EnvelopeSummary>,

    // Search & filtering
    pub search_query: String,
    pub search_results: Vec<(String, EnvelopeSummary)>,
    pub search_results_query: String,
    pub search_merged_envelopes: Vec<(String, EnvelopeSummary)>,
    pub searching: bool,
    search_debounce_gen: u64,
    pub filter: MailFilter,
    pub email_find_open: bool,
    pub email_find_query: String,

    // Overlays
    pub compose: ComposeState,
    pub command_palette_open: bool,
    pub command_palette_query: String,
    pub command_palette_index: usize,
    pub shortcuts_modal_open: bool,
    pub show_original_open: bool,
    pub show_original_raw: Option<String>,
    pub show_quoted_reply: bool,

    // Gmail Parity Preferences & State
    pub inbox_layout: InboxLayout,
    pub active_category_tab: InboxCategory,
    pub display_density: DisplayDensity,
    pub reading_pane_mode: ReadingPaneMode,
    pub conversation_view: bool,
    pub block_external_images: bool,
    pub undo_send_secs: u64,
    pub undo_counter: u64,
    pub pending_undo: Option<PendingUndoToast>,
    pub selected_uids: HashSet<String>,
    pub enabled_stars: Vec<StarType>,
    pub user_labels: Vec<UserLabel>,
    pub snoozed: Vec<SnoozedItem>,
    pub scheduled_sends: Vec<ScheduledEmail>,
    pub templates: Vec<EmailTemplate>,
    pub compose_drafts: Vec<ComposeDraft>,
    pub local_filters: Vec<LocalFilter>,
    pub signature: String,
    pub vacation: VacationSettings,
    pub nudges: Vec<NudgeItem>,
}

impl Workspace {
    pub fn new(config: Config, service: &BackendService) -> Self {
        let themes_file = ThemesFile::load();
        let available_themes = themes_file.all_themes();
        let theme = themes_file.resolve_active();
        let keybinds = KeybindConfig::load();

        let prefs = config.preferences.clone();
        let mut ws = Self {
            config,
            persist_config: true,
            cmd_tx: service.cmd_tx.clone(),
            theme,

            active_route: ActiveRoute::Mail,
            sidebar_collapsed: false,
            active_input: ActiveInput::None,
            input_selected_all: false,

            connected: false,
            is_demo_mode: true,
            syncing: false,
            oauth_in_progress: false,
            last_synced_epoch: None,
            status_message: "Connecting…".into(),
            last_error: None,
            auth_status: None,

            themes_file,
            available_themes,
            keybinds,
            recording_keybind: None,
            settings_notice: None,

            folders: vec![
                "INBOX".into(),
                "Sent".into(),
                "Drafts".into(),
                "Archive".into(),
                "Spam".into(),
                "Trash".into(),
            ],
            selected_folder: "INBOX".into(),
            active_envelopes: Vec::new(),
            active_uid_set: HashSet::new(),
            visible_indices: Vec::new(),
            unread_counts: HashMap::new(),
            next_page: 1,
            has_more_pages: false,
            loading_more: false,

            bodies: HashMap::with_capacity(MAX_CACHED_BODIES),
            body_lru: VecDeque::with_capacity(MAX_CACHED_BODIES),
            loading_body_uid: None,
            selected_email_uid: None,

            starred_uids: HashSet::new(),
            starred_envelopes: Vec::new(),

            search_query: String::new(),
            search_results: Vec::new(),
            search_results_query: String::new(),
            search_merged_envelopes: Vec::new(),
            searching: false,
            search_debounce_gen: 0,
            filter: MailFilter::All,
            email_find_open: false,
            email_find_query: String::new(),

            compose: ComposeState::default(),
            command_palette_open: false,
            command_palette_query: String::new(),
            command_palette_index: 0,
            shortcuts_modal_open: false,
            show_original_open: false,
            show_original_raw: None,
            show_quoted_reply: false,

            inbox_layout: prefs.inbox_layout,
            active_category_tab: InboxCategory::Primary,
            display_density: prefs.display_density,
            reading_pane_mode: prefs.reading_pane_mode,
            conversation_view: prefs.conversation_view,
            block_external_images: prefs.block_external_images,
            undo_send_secs: prefs.undo_send_secs,
            undo_counter: 0,
            pending_undo: None,
            selected_uids: HashSet::new(),
            enabled_stars: vec![
                StarType::YellowStar,
                StarType::BlueStar,
                StarType::RedBang,
                StarType::GreenCheck,
            ],
            user_labels: Vec::new(),
            snoozed: Vec::new(),
            scheduled_sends: Vec::new(),
            templates: Vec::new(),
            compose_drafts: Vec::new(),
            local_filters: Vec::new(),
            signature: prefs.signature,
            vacation: prefs.vacation,
            nudges: Vec::new(),
        };

        ws.seed_demo_data();
        ws
    }

    fn seed_demo_data(&mut self) {
        let inbox = vec![
            EnvelopeSummary {
                id: "demo-1".into(),
                from: "Alice Chen <alice@fluxstudio.dev>".into(),
                to: self.config.account.email.clone(),
                cc: "design@fluxstudio.dev".into(),
                reply_to: "alice@fluxstudio.dev".into(),
                subject: "Re: Zem GPUI shell & Graphite theme review".into(),
                date: "10:24 AM".into(),
                raw_date: "2026-11-20T10:24:00Z".into(),
                message_id: "<demo-1@fluxstudio.dev>".into(),
                is_read: false,
                thread_id: "thr-1".into(),
                labels: vec!["Design".into(), "INBOX".into()],
                star_type: Some(crate::backend::types::StarType::YellowStar),
                is_important: true,
                has_attachment: true,
                category: crate::backend::types::InboxCategory::Primary,
                snippet: "Here is the updated Obsidian palette and component spec.".into(),
                ..Default::default()
            },
            EnvelopeSummary {
                id: "demo-2".into(),
                from: "GitHub <notifications@github.com>".into(),
                to: self.config.account.email.clone(),
                cc: String::new(),
                reply_to: String::new(),
                subject: "[LukeKappa/zem] PR #42: Add IMAP IDLE background sync".into(),
                date: "9:51 AM".into(),
                raw_date: "2026-11-20T09:51:00Z".into(),
                message_id: "<demo-2@github.com>".into(),
                is_read: false,
                thread_id: "thr-2".into(),
                labels: vec!["Engineering".into(), "INBOX".into()],
                category: crate::backend::types::InboxCategory::Updates,
                snippet: "All 68 checks passed on Windows and Linux runners.".into(),
                ..Default::default()
            },
            EnvelopeSummary {
                id: "demo-3".into(),
                from: "Marcus Vance <marcus@buildsystems.io>".into(),
                to: self.config.account.email.clone(),
                cc: String::new(),
                reply_to: "marcus@buildsystems.io".into(),
                subject: "Zero-latency SQLite cache benchmarks".into(),
                date: "Yesterday".into(),
                raw_date: "2026-11-19T17:12:00Z".into(),
                message_id: "<demo-3@buildsystems.io>".into(),
                is_read: true,
                thread_id: "thr-3".into(),
                labels: vec!["INBOX".into()],
                is_important: true,
                category: crate::backend::types::InboxCategory::Primary,
                ..Default::default()
            },
            EnvelopeSummary {
                id: "demo-4".into(),
                from: "Rust Weekly <newsletter@rust-lang.org>".into(),
                to: self.config.account.email.clone(),
                cc: String::new(),
                reply_to: String::new(),
                subject: "This Week in Rust — Native GPU desktop apps with GPUI".into(),
                date: "Nov 18".into(),
                raw_date: "2026-11-18T08:00:00Z".into(),
                message_id: "<demo-4@rust-lang.org>".into(),
                is_read: true,
                thread_id: "thr-4".into(),
                labels: vec!["INBOX".into()],
                category: crate::backend::types::InboxCategory::Forums,
                ..Default::default()
            },
            EnvelopeSummary {
                id: "demo-5".into(),
                from: "Stripe <receipts@stripe.com>".into(),
                to: self.config.account.email.clone(),
                cc: String::new(),
                reply_to: String::new(),
                subject: "Your receipt from Cloud Infra Inc. (#4921)".into(),
                date: "Nov 17".into(),
                raw_date: "2026-11-17T14:30:00Z".into(),
                message_id: "<demo-5@stripe.com>".into(),
                is_read: true,
                thread_id: "thr-5".into(),
                labels: vec!["Finance".into(), "INBOX".into()],
                has_attachment: true,
                category: crate::backend::types::InboxCategory::Promotions,
                ..Default::default()
            },
        ];

        self.starred_uids.insert("demo-1".into());
        self.starred_uids.insert("demo-4".into());
        self.starred_envelopes.push(inbox[0].clone());
        self.starred_envelopes.push(inbox[3].clone());

        self.cache_body(
            "INBOX".into(),
            "demo-1".into(),
            "Hey Luke,\n\nThe new shell looks super crisp. The 48px activity rail, recessed chrome surfaces, and hairline borders make the inbox feel genuinely native and calm.\n\n> Could we also support switching between Graphite, Default Dark, and Default Light right from Settings or themes.json?\n\nYes! Having live theme presets and custom JSON themes works great.\n\nLet me know once you've wired up your IMAP credentials in Settings — real mail will replace these preview messages automatically.\n\nBest,\nAlice".into(),
        );
        self.cache_body(
            "INBOX".into(),
            "demo-2".into(),
            "lukekappa opened pull request #42 in LukeKappa/zem:\n\nSummary:\n- Added persistent IMAP IDLE listener on the active mailbox\n- Automatically refreshes envelopes when new mail arrives\n- Persists offline archive/delete/send actions in SQLite queue\n\nAll cache & worker tests passed.".into(),
        );
        self.cache_body(
            "INBOX".into(),
            "demo-3".into(),
            "Hi,\n\nI ran the virtualized uniform_list + paginated IMAP benchmarks on 25,000 messages in WAL mode.\n\nMemory stays flat even on huge All Mail folders, well inside a single 120Hz GPUI frame budget.\n\nCheers,\nMarcus".into(),
        );
        self.cache_body(
            "INBOX".into(),
            "demo-4".into(),
            "Welcome to This Week in Rust!\n\nFeatured this week:\n- Building GPU-accelerated native desktop apps with GPUI\n- Async IMAP/SMTP architectures with Tokio and SQLite WAL\n- Virtualized O(1) list rendering\n\nHappy hacking!".into(),
        );
        self.cache_body(
            "INBOX".into(),
            "demo-5".into(),
            "Receipt from Cloud Infra Inc.\n\nAmount paid: $12.00\nDate: Nov 17, 2026\nPayment method: Visa ending in 4242\n\nThank you for your business.".into(),
        );

        self.selected_email_uid = Some("demo-1".into());
        self.set_active_envelopes("INBOX", inbox, false);
    }

    fn cache_body(&mut self, folder: String, uid: String, mut body: String) {
        if body.len() > MAX_BODY_BYTES {
            let mut cutoff = MAX_BODY_BYTES;
            while cutoff > 0 && !body.is_char_boundary(cutoff) {
                cutoff -= 1;
            }
            body.truncate(cutoff);
            body.push_str("\n\n[Message truncated at 256 KB to keep memory usage low]");
        }

        let key = (folder, uid);
        if self.bodies.contains_key(&key) {
            self.body_lru.retain(|k| k != &key);
        } else if self.bodies.len() >= MAX_CACHED_BODIES {
            if let Some(evicted) = self.body_lru.pop_front() {
                self.bodies.remove(&evicted);
            }
        }
        self.body_lru.push_back(key.clone());
        self.bodies.insert(key, body);
    }

    fn reset_mailbox_state(&mut self) {
        self.clear_active_envelopes();
        self.bodies.clear();
        self.body_lru.clear();
        self.loading_body_uid = None;
        self.selected_email_uid = None;
        self.starred_uids.clear();
        self.starred_envelopes.clear();
        self.unread_counts.clear();
        self.last_synced_epoch = None;
        self.folders = vec!["INBOX".into()];
        self.selected_folder = "INBOX".into();
        self.email_find_open = false;
        self.email_find_query.clear();
        self.input_selected_all = false;
        self.search_results.clear();
        self.search_results_query.clear();
        self.search_merged_envelopes.clear();
        self.searching = false;
        self.search_debounce_gen = self.search_debounce_gen.wrapping_add(1);
    }

    fn clear_active_envelopes(&mut self) {
        self.active_envelopes.clear();
        self.active_envelopes.shrink_to_fit();
        self.active_uid_set.clear();
        self.active_uid_set.shrink_to_fit();
        self.visible_indices.clear();
        self.visible_indices.shrink_to_fit();
        self.next_page = 1;
        self.has_more_pages = false;
        self.loading_more = false;
    }

    fn set_active_envelopes(
        &mut self,
        folder: &str,
        envelopes: Vec<EnvelopeSummary>,
        has_more: bool,
    ) {
        let unread = envelopes.iter().filter(|e| !e.is_read).count();
        self.unread_counts.insert(folder.to_string(), unread);

        self.active_uid_set.clear();
        self.active_uid_set.reserve(envelopes.len());
        for env in &envelopes {
            self.active_uid_set.insert(env.id.clone());
        }
        self.active_envelopes = envelopes;
        self.next_page = 1;
        self.has_more_pages = has_more;
        self.loading_more = false;
        self.rebuild_visible_indices();
    }

    fn append_active_envelopes(&mut self, folder: &str, envelopes: Vec<EnvelopeSummary>, has_more: bool) {
        for env in envelopes {
            if self.active_uid_set.insert(env.id.clone()) {
                self.active_envelopes.push(env);
            }
        }
        let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
        self.unread_counts.insert(folder.to_string(), unread);
        self.has_more_pages = has_more;
        self.loading_more = false;
        self.rebuild_visible_indices();
    }

    /// Returns true if `query` (full Gmail search grammar) matches
    /// the envelope and optional body text.
    pub fn envelope_matches_query(
        env: &EnvelopeSummary,
        body: Option<&str>,
        query: &str,
    ) -> bool {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return true;
        }
        let expr = crate::backend::search_query::parse_gmail_query(trimmed);
        let msg = crate::backend::search_query::SearchableMessage::new(
            "INBOX",
            env,
            body,
            env.star_type.is_some(),
        );
        expr.matches(&msg)
    }

    /// Recompute `visible_indices` ONLY when data, route, filter, or search query change.
    pub fn rebuild_visible_indices(&mut self) {
        let trimmed_query = self.search_query.trim().to_string();
        let filter = self.filter;
        let starred_uids = &self.starred_uids;

        if trimmed_query.is_empty() {
            self.search_merged_envelopes.clear();
            let source: &[EnvelopeSummary] = if self.active_route == ActiveRoute::Starred {
                &self.starred_envelopes
            } else {
                &self.active_envelopes
            };

            self.visible_indices.clear();
            self.visible_indices.reserve(source.len().min(256));

            let is_inbox_tabbed = self.active_route == ActiveRoute::Mail
                && self.selected_folder.eq_ignore_ascii_case("INBOX")
                && self.inbox_layout == InboxLayout::Default
                && filter == MailFilter::All;
            let active_tab = self.active_category_tab;

            for (idx, env) in source.iter().enumerate() {
                if self.active_route == ActiveRoute::Snoozed && env.snooze_until.is_none() {
                    continue;
                }
                let filter_ok = match filter {
                    MailFilter::All => true,
                    MailFilter::Unread => !env.is_read,
                    MailFilter::Starred => starred_uids.contains(&env.id),
                };
                if !filter_ok {
                    continue;
                }
                if is_inbox_tabbed && env.category != active_tab {
                    continue;
                }
                self.visible_indices.push(idx);
            }

            match self.inbox_layout {
                InboxLayout::ImportantFirst => {
                    self.visible_indices.sort_by_key(|&i| !source[i].is_important);
                }
                InboxLayout::UnreadFirst => {
                    self.visible_indices.sort_by_key(|&i| source[i].is_read);
                }
                InboxLayout::StarredFirst => {
                    self.visible_indices
                        .sort_by_key(|&i| !starred_uids.contains(&source[i].id));
                }
                InboxLayout::PriorityInbox => {
                    self.visible_indices.sort_by_key(|&i| {
                        let e = &source[i];
                        if e.is_important && !e.is_read {
                            0u8
                        } else if starred_uids.contains(&e.id) {
                            1u8
                        } else {
                            2u8
                        }
                    });
                }
                InboxLayout::Default | InboxLayout::MultipleInboxes => {}
            }
            return;
        }

        let default_folder = self.selected_folder.clone();
        let source: &[EnvelopeSummary] = if self.active_route == ActiveRoute::Starred {
            &self.starred_envelopes
        } else {
            &self.active_envelopes
        };

        let mut merged: Vec<(String, EnvelopeSummary)> = Vec::new();
        let mut seen: HashSet<(String, String)> = HashSet::new();

        for env in source {
            let filter_ok = match filter {
                MailFilter::All => true,
                MailFilter::Unread => !env.is_read,
                MailFilter::Starred => starred_uids.contains(&env.id),
            };
            if !filter_ok {
                continue;
            }
            let body = self
                .bodies
                .get(&(default_folder.clone(), env.id.clone()))
                .map(String::as_str);
            if Self::envelope_matches_query(env, body, &trimmed_query)
                && seen.insert((default_folder.clone(), env.id.clone()))
            {
                merged.push((default_folder.clone(), env.clone()));
            }
        }

        if self.search_results_query.eq_ignore_ascii_case(&trimmed_query) {
            for (folder, env) in &self.search_results {
                let filter_ok = match filter {
                    MailFilter::All => true,
                    MailFilter::Unread => !env.is_read,
                    MailFilter::Starred => starred_uids.contains(&env.id),
                };
                if !filter_ok {
                    continue;
                }
                if seen.insert((folder.clone(), env.id.clone())) {
                    merged.push((folder.clone(), env.clone()));
                }
            }
        }

        self.search_merged_envelopes = merged;
        self.visible_indices = (0..self.search_merged_envelopes.len()).collect();
    }

    /// Borrow the underlying slice for the current route without cloning.
    #[inline]
    pub fn current_envelope_slice(&self) -> &[EnvelopeSummary] {
        if self.active_route == ActiveRoute::Starred {
            &self.starred_envelopes
        } else {
            &self.active_envelopes
        }
    }

    /// Borrow the envelope at visible row `visible_ix` in O(1) without cloning.
    #[inline]
    pub fn visible_envelope_at(&self, visible_ix: usize) -> Option<&EnvelopeSummary> {
        if !self.search_query.trim().is_empty() {
            return self
                .search_merged_envelopes
                .get(visible_ix)
                .map(|(_, e)| e);
        }
        let idx = *self.visible_indices.get(visible_ix)?;
        self.current_envelope_slice().get(idx)
    }

    /// Borrow `(folder, envelope)` at visible row `visible_ix`.
    #[inline]
    pub fn visible_envelope_with_folder_at(
        &self,
        visible_ix: usize,
    ) -> Option<(&str, &EnvelopeSummary)> {
        if !self.search_query.trim().is_empty() {
            return self
                .search_merged_envelopes
                .get(visible_ix)
                .map(|(f, e)| (f.as_str(), e));
        }
        let idx = *self.visible_indices.get(visible_ix)?;
        self.current_envelope_slice()
            .get(idx)
            .map(|e| (self.selected_folder.as_str(), e))
    }

    #[inline]
    pub fn visible_count(&self) -> usize {
        if !self.search_query.trim().is_empty() {
            self.search_merged_envelopes.len()
        } else {
            self.visible_indices.len()
        }
    }

    // ── Backend event handling ────────────────────────────────────

    pub fn apply_backend_event(&mut self, event: BackendEvent, cx: &mut Context<Self>) {
        match event {
            BackendEvent::ConnectionReady => {
                if self.is_demo_mode {
                    self.reset_mailbox_state();
                    self.is_demo_mode = false;
                }
                self.connected = true;
                self.last_error = None;
                self.auth_status = None;
                self.status_message = "Connected".into();
                // Worker already emits FoldersLoaded after ConnectionReady; avoid duplicate fetches.
            }
            BackendEvent::SignedOut => {
                self.connected = false;
                self.syncing = false;
                self.oauth_in_progress = false;
                self.last_error = None;
                self.auth_status = Some("Signed out.".into());
                self.status_message = "Signed out".into();
            }
            BackendEvent::FoldersLoaded(folders) => {
                if !folders.is_empty() {
                    if self.is_demo_mode {
                        self.clear_active_envelopes();
                        self.bodies.clear();
                        self.body_lru.clear();
                        self.starred_uids.clear();
                        self.starred_envelopes.clear();
                        self.selected_email_uid = None;
                        self.is_demo_mode = false;
                    }
                    self.folders = folders;
                    let prev_folder = self.selected_folder.clone();
                    if !self.folders.iter().any(|f| f == &self.selected_folder) {
                        self.selected_folder = self
                            .folders
                            .iter()
                            .find(|f| f.eq_ignore_ascii_case("INBOX"))
                            .cloned()
                            .unwrap_or_else(|| self.folders[0].clone());
                    }
                    if !self.connected || self.selected_folder != prev_folder {
                        let _ = self.cmd_tx.send(BackendCommand::ListEnvelopes {
                            folder: self.selected_folder.clone(),
                        });
                    }
                }
            }
            BackendEvent::EnvelopesLoaded { folder, envelopes } => {
                self.syncing = false;
                self.last_synced_epoch = Some(now_epoch_secs());
                if self.is_demo_mode {
                    self.clear_active_envelopes();
                    self.bodies.clear();
                    self.body_lru.clear();
                    self.starred_uids.clear();
                    self.starred_envelopes.clear();
                    self.selected_email_uid = None;
                    self.is_demo_mode = false;
                }
                if folder != self.selected_folder {
                    // Discard stale responses from a previously selected folder to save RAM
                    let unread = envelopes.iter().filter(|e| !e.is_read).count();
                    self.unread_counts.insert(folder, unread);
                    self.status_message = "Synced".into();
                    cx.notify();
                    return;
                }

                let has_more = envelopes.len() >= ENVELOPE_PAGE_SIZE;
                // If user has already loaded multiple pages and periodic sync refreshed page 0,
                // merge page 0 at the front instead of wiping scrolled pages.
                if self.next_page > 1 && !self.active_envelopes.is_empty() {
                    let mut merged = Vec::with_capacity(envelopes.len() + self.active_envelopes.len());
                    let mut seen = HashSet::with_capacity(envelopes.len() + self.active_envelopes.len());
                    for env in envelopes {
                        if seen.insert(env.id.clone()) {
                            merged.push(env);
                        }
                    }
                    for env in std::mem::take(&mut self.active_envelopes) {
                        if seen.insert(env.id.clone()) {
                            merged.push(env);
                        }
                    }
                    let unread = merged.iter().filter(|e| !e.is_read).count();
                    self.unread_counts.insert(folder.clone(), unread);
                    self.active_envelopes = merged;
                    self.active_uid_set = seen;
                    self.rebuild_visible_indices();
                } else {
                    self.set_active_envelopes(&folder, envelopes, has_more);
                }

                if self.selected_email_uid.is_none() {
                    if let Some(first) = self.active_envelopes.first() {
                        let uid = first.id.clone();
                        self.selected_email_uid = Some(uid.clone());
                        self.request_message_body(&folder, &uid);
                    }
                }
                self.syncing = false;
                self.last_synced_epoch = Some(now_epoch_secs());
                self.status_message = "Synced".into();
            }
            BackendEvent::EnvelopesPageLoaded {
                folder,
                page,
                envelopes,
                has_more,
            } => {
                if folder == self.selected_folder {
                    if page >= self.next_page {
                        self.next_page = page + 1;
                    }
                    self.append_active_envelopes(&folder, envelopes, has_more);
                    self.status_message = format!(
                        "Loaded {} messages{}",
                        self.active_envelopes.len(),
                        if has_more { "" } else { " (all)" }
                    );
                }
            }
            BackendEvent::MessageLoaded { folder, uid, body } => {
                self.cache_body(folder, uid.clone(), body);
                if self.loading_body_uid.as_deref() == Some(uid.as_str()) {
                    self.loading_body_uid = None;
                }
            }
            BackendEvent::SearchResults {
                query,
                results,
                from_server,
            } => {
                let active_search = self.search_query.trim();
                let active_palette = self.command_palette_query.trim();
                let matches_search =
                    !active_search.is_empty() && query.eq_ignore_ascii_case(active_search);
                let matches_palette = self.command_palette_open
                    && !active_palette.is_empty()
                    && query.eq_ignore_ascii_case(active_palette);

                if matches_search || matches_palette || query.is_empty() {
                    self.search_results = results;
                    self.search_results_query = query;
                    if from_server {
                        self.searching = false;
                    }
                    if matches_search || active_search.is_empty() {
                        self.rebuild_visible_indices();
                    }
                } else if from_server {
                    self.searching = false;
                }
            }
            BackendEvent::LabelsLoaded(labels) => {
                self.user_labels = labels;
            }
            BackendEvent::RawSourceLoaded { raw, .. } => {
                self.show_original_raw = Some(raw);
                self.show_original_open = true;
            }
            BackendEvent::SnoozedLoaded(items) => {
                self.snoozed = items;
            }
            BackendEvent::SnoozeWoken { folder, uid } => {
                self.snoozed.retain(|s| !(s.folder == folder && s.uid == uid));
                if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
                    env.snooze_until = None;
                    env.is_read = false;
                }
                self.status_message = "Snoozed conversation resurfaced in Inbox".into();
                self.rebuild_visible_indices();
            }
            BackendEvent::ScheduledLoaded(items) => {
                self.scheduled_sends = items;
            }
            BackendEvent::TemplatesLoaded(items) => {
                self.templates = items;
            }
            BackendEvent::ComposeDraftsLoaded(items) => {
                self.compose_drafts = items;
            }
            BackendEvent::FiltersLoaded(items) => {
                self.local_filters = items;
            }
            BackendEvent::VacationLoaded(vac) => {
                self.vacation = vac;
            }
            BackendEvent::AttachmentSaved {
                filename,
                path,
                opened,
            } => {
                self.status_message = if opened {
                    format!("Opened {filename} ({path})")
                } else {
                    format!("Saved {filename} to {path}")
                };
                self.last_error = None;
            }
            BackendEvent::EmailSent => {
                self.status_message = "Email sent".into();
                self.last_error = None;
            }
            BackendEvent::DraftQueued => {
                self.status_message = "Offline — email queued for sending".into();
            }
            BackendEvent::Status(msg) => {
                self.status_message = msg;
            }
            BackendEvent::Error(err) => {
                self.loading_more = false;
                self.syncing = false;
                self.last_error = Some(err);
                if self
                    .auth_status
                    .as_deref()
                    .map(|s| s.contains("connecting"))
                    .unwrap_or(false)
                {
                    self.auth_status = None;
                }
                if !self.connected {
                    self.status_message = if self.is_demo_mode {
                        "Preview mode (configure IMAP in Settings)".into()
                    } else {
                        "Offline (cached)".into()
                    };
                }
            }
        }
        cx.notify();
    }

    pub fn apply_auth_event(&mut self, event: AuthEvent, cx: &mut Context<Self>) {
        match event {
            AuthEvent::Status(msg) => {
                self.auth_status = Some(msg);
            }
            AuthEvent::Success { email, tokens } => {
                self.oauth_in_progress = false;
                let switched = !self.config.account.email.eq_ignore_ascii_case(&email);
                if self.persist_config {
                    self.config.update_account_email(&email);
                } else {
                    self.config.apply_account_email(&email);
                }
                if switched || !self.connected || self.is_demo_mode {
                    self.reset_mailbox_state();
                    self.is_demo_mode = false;
                    self.connected = false;
                }
                self.syncing = true;
                self.last_error = None;
                self.auth_status = Some(format!("Signed in as {email} — connecting…"));
                let _ = self.cmd_tx.send(BackendCommand::SwitchAccount {
                    config: self.config.clone(),
                    tokens,
                });
            }
            AuthEvent::Failed(err) => {
                self.oauth_in_progress = false;
                self.auth_status = Some(format!("OAuth failed: {err}"));
            }
        }
        cx.notify();
    }

    // ── Queries & helpers ─────────────────────────────────────────

    pub fn selected_envelope(&self) -> Option<&EnvelopeSummary> {
        let uid = self.selected_email_uid.as_ref()?;
        self.active_envelopes
            .iter()
            .find(|e| &e.id == uid)
            .or_else(|| self.starred_envelopes.iter().find(|e| &e.id == uid))
            .or_else(|| {
                self.search_merged_envelopes
                    .iter()
                    .find(|(_, e)| &e.id == uid)
                    .map(|(_, e)| e)
            })
            .or_else(|| {
                self.search_results
                    .iter()
                    .find(|(_, e)| &e.id == uid)
                    .map(|(_, e)| e)
            })
    }

    pub fn cached_body(&self, folder: &str, uid: &str) -> Option<&str> {
        self.bodies
            .get(&(folder.to_string(), uid.to_string()))
            .map(String::as_str)
    }

    pub fn cached_body_any_folder(&self, uid: &str) -> Option<&str> {
        self.bodies
            .iter()
            .find(|((_, id), _)| id == uid)
            .map(|(_, b)| b.as_str())
    }

    pub fn selected_body(&self) -> Option<&String> {
        let uid = self.selected_email_uid.as_ref()?;
        self.bodies
            .get(&(self.selected_folder.clone(), uid.clone()))
            .or_else(|| {
                self.bodies
                    .iter()
                    .find(|((_, id), _)| id == uid)
                    .map(|(_, body)| body)
            })
    }

    pub fn selected_email_folder(&self) -> String {
        if let Some(uid) = self.selected_email_uid.as_ref() {
            if self
                .bodies
                .contains_key(&(self.selected_folder.clone(), uid.clone()))
            {
                return self.selected_folder.clone();
            }
            if let Some((folder, _)) = self
                .search_merged_envelopes
                .iter()
                .find(|(_, e)| &e.id == uid)
            {
                return folder.clone();
            }
            if let Some((folder, _)) = self.search_results.iter().find(|(_, e)| &e.id == uid) {
                return folder.clone();
            }
            if let Some(((folder, _), _)) = self.bodies.iter().find(|((_, id), _)| id == uid) {
                return folder.clone();
            }
        }
        self.selected_folder.clone()
    }

    pub fn download_attachment(
        &mut self,
        folder: String,
        uid: String,
        attachment_index: usize,
        filename: String,
        open_after_save: bool,
        cx: &mut Context<Self>,
    ) {
        if self.is_demo_mode {
            self.status_message = format!("Preview mode — \"{filename}\" is a sample attachment");
            cx.notify();
            return;
        }
        self.status_message = if open_after_save {
            format!("Opening {filename}…")
        } else {
            format!("Downloading {filename}…")
        };
        let _ = self.cmd_tx.send(BackendCommand::DownloadAttachment {
            folder,
            uid,
            attachment_index,
            filename,
            open_after_save,
        });
        cx.notify();
    }

    pub fn unread_count_for(&self, folder: &str) -> usize {
        self.unread_counts.get(folder).copied().unwrap_or(0)
    }

    pub fn total_unread(&self) -> usize {
        self.unread_count_for(&self.selected_folder)
    }

    pub fn total_in_folder(&self) -> usize {
        self.active_envelopes.len()
    }

    // ── Actions ───────────────────────────────────────────────────

    pub fn set_route(&mut self, route: ActiveRoute, cx: &mut Context<Self>) {
        if self.active_route != route {
            self.active_route = route;
            self.rebuild_visible_indices();
            cx.notify();
        }
    }

    pub fn set_theme(&mut self, preset: ThemePreset, cx: &mut Context<Self>) {
        self.select_theme_by_name(preset.name(), cx);
    }

    pub fn select_theme_by_name(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(found) = self
            .available_themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .cloned()
        {
            self.theme = found.clone();
            self.themes_file.active_theme = found.name;
            sync_gpui_component_theme(&self.theme, cx);
            if self.persist_config {
                let _ = self.themes_file.save();
            }
            cx.notify();
        }
    }

    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        if self.available_themes.is_empty() {
            return;
        }
        let cur_idx = self
            .available_themes
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(&self.theme.name))
            .unwrap_or(0);
        let next = self.available_themes[(cur_idx + 1) % self.available_themes.len()].clone();
        self.theme = next.clone();
        self.themes_file.active_theme = next.name;
        sync_gpui_component_theme(&self.theme, cx);
        if self.persist_config {
            let _ = self.themes_file.save();
        }
        cx.notify();
    }

    pub fn reload_themes(&mut self, cx: &mut Context<Self>) {
        self.themes_file = ThemesFile::load();
        self.available_themes = self.themes_file.all_themes();
        self.theme = self.themes_file.resolve_active();
        sync_gpui_component_theme(&self.theme, cx);
        self.settings_notice = Some(format!("Reloaded themes ({})", self.theme.name));
        cx.notify();
    }

    pub fn open_themes_file(&mut self, cx: &mut Context<Self>) {
        let path = ThemesFile::path();
        if !path.exists() {
            let _ = self.themes_file.save();
        }
        if let Err(e) = crate::open_external(&path) {
            self.settings_notice = Some(format!("Could not open {}: {e}", path.display()));
        } else {
            self.settings_notice = Some("Opened themes.json — click Reload after editing.".into());
        }
        cx.notify();
    }

    pub fn start_recording_keybind(&mut self, action: KeybindAction, cx: &mut Context<Self>) {
        self.recording_keybind = Some(action);
        self.active_input = ActiveInput::None;
        self.settings_notice = Some(format!(
            "Press a key combination for \"{}\" (Esc to cancel)…",
            action.label()
        ));
        cx.notify();
    }

    pub fn finish_recording_keybind(&mut self, spec: String, cx: &mut Context<Self>) {
        if let Some(action) = self.recording_keybind.take() {
            self.keybinds.set_binding(action, spec);
            let save_res = if self.persist_config {
                self.keybinds.save()
            } else {
                Ok(())
            };
            match save_res {
                Ok(()) => {
                    self.settings_notice = Some(format!(
                        "Saved \"{}\" → {}",
                        action.label(),
                        self.keybinds.display_shortcut(action)
                    ));
                }
                Err(e) => {
                    self.settings_notice = Some(format!("Failed to save keybinds.json: {e}"));
                }
            }
            cx.notify();
        }
    }

    pub fn reload_keybinds(&mut self, cx: &mut Context<Self>) {
        self.keybinds = KeybindConfig::load();
        self.recording_keybind = None;
        self.settings_notice = Some("Reloaded keybinds.json".into());
        cx.notify();
    }

    pub fn reset_keybinds(&mut self, cx: &mut Context<Self>) {
        self.keybinds.reset_defaults();
        self.recording_keybind = None;
        if self.persist_config {
            let _ = self.keybinds.save();
        }
        self.settings_notice = Some("Reset keybinds to defaults".into());
        cx.notify();
    }

    pub fn open_keybinds_file(&mut self, cx: &mut Context<Self>) {
        let path = KeybindConfig::path();
        if !path.exists() {
            let _ = self.keybinds.save();
        }
        if let Err(e) = crate::open_external(&path) {
            self.settings_notice = Some(format!("Could not open {}: {e}", path.display()));
        } else {
            self.settings_notice = Some("Opened keybinds.json — click Reload after editing.".into());
        }
        cx.notify();
    }

    pub fn open_context_find(&mut self, cx: &mut Context<Self>) {
        self.input_selected_all = false;
        if self.active_route != ActiveRoute::Settings && self.selected_email_uid.is_some() {
            self.email_find_open = true;
            self.active_input = ActiveInput::FindInEmail;
        } else {
            self.email_find_open = false;
            self.active_input = ActiveInput::Search;
            if self.active_route == ActiveRoute::Settings {
                self.active_route = ActiveRoute::Mail;
            }
        }
        cx.notify();
    }

    pub fn close_email_find(&mut self, cx: &mut Context<Self>) {
        self.email_find_open = false;
        self.email_find_query.clear();
        self.input_selected_all = false;
        if self.active_input == ActiveInput::FindInEmail {
            self.active_input = ActiveInput::None;
        }
        cx.notify();
    }

    pub fn open_global_search(&mut self, cx: &mut Context<Self>) {
        self.email_find_open = false;
        self.input_selected_all = false;
        self.active_input = ActiveInput::Search;
        if self.active_route == ActiveRoute::Settings {
            self.active_route = ActiveRoute::Mail;
        }
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }

    pub fn select_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        self.active_route = ActiveRoute::Mail;
        self.email_find_open = false;
        self.email_find_query.clear();
        if self.selected_folder != folder {
            self.selected_folder = folder.clone();
            self.selected_email_uid = None;
            // Immediately release the previous folder's envelopes from RAM!
            self.clear_active_envelopes();
            if !self.is_demo_mode {
                self.status_message = format!("Loading {folder}…");
                let _ = self.cmd_tx.send(BackendCommand::ListEnvelopes { folder });
            }
        } else {
            self.rebuild_visible_indices();
        }
        cx.notify();
    }

    pub fn request_next_page(&mut self, cx: &mut Context<Self>) {
        if self.is_demo_mode
            || self.active_route != ActiveRoute::Mail
            || !self.has_more_pages
            || self.loading_more
        {
            return;
        }
        self.loading_more = true;
        let page = self.next_page;
        let folder = self.selected_folder.clone();
        self.status_message = format!("Loading more messages (page {})…", page + 1);
        let _ = self
            .cmd_tx
            .send(BackendCommand::LoadMoreEnvelopes { folder, page });
        cx.notify();
    }

    pub fn select_email(&mut self, uid: String, cx: &mut Context<Self>) {
        let folder = self.selected_folder.clone();
        self.select_email_in_folder(folder, uid, cx);
    }

    pub fn select_email_in_folder(
        &mut self,
        folder: String,
        uid: String,
        cx: &mut Context<Self>,
    ) {
        self.selected_email_uid = Some(uid.clone());
        let mut marked_read = false;
        if folder == self.selected_folder {
            if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
                if !env.is_read {
                    env.is_read = true;
                    marked_read = true;
                }
            }
        }
        for (f, env) in &mut self.search_merged_envelopes {
            if f == &folder && env.id == uid && !env.is_read {
                env.is_read = true;
                marked_read = true;
            }
        }
        for (f, env) in &mut self.search_results {
            if f == &folder && env.id == uid && !env.is_read {
                env.is_read = true;
                marked_read = true;
            }
        }
        if marked_read {
            if folder == self.selected_folder {
                let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
                self.unread_counts.insert(folder.clone(), unread);
            }
            if self.filter == MailFilter::Unread {
                self.rebuild_visible_indices();
            }
            if !self.is_demo_mode {
                let _ = self.cmd_tx.send(BackendCommand::SetRead {
                    folder: folder.clone(),
                    uid: uid.clone(),
                    is_read: true,
                });
            }
        }
        self.request_message_body(&folder, &uid);
        cx.notify();
    }

    pub fn open_search_result_email(
        &mut self,
        folder: String,
        envelope: EnvelopeSummary,
        cx: &mut Context<Self>,
    ) {
        let uid = envelope.id.clone();
        self.active_route = ActiveRoute::Mail;
        self.email_find_open = false;
        self.email_find_query.clear();
        if !self
            .search_results
            .iter()
            .any(|(f, e)| f == &folder && e.id == uid)
        {
            self.search_results.insert(0, (folder.clone(), envelope));
        }
        self.select_email_in_folder(folder, uid, cx);
    }

    pub fn selected_visible_index(&self) -> Option<usize> {
        let uid = self.selected_email_uid.as_deref()?;
        if !self.search_query.trim().is_empty() {
            return self
                .search_merged_envelopes
                .iter()
                .position(|(_, e)| e.id == uid);
        }
        let slice = self.current_envelope_slice();
        self.visible_indices
            .iter()
            .position(|&idx| slice.get(idx).is_some_and(|e| e.id == uid))
    }

    pub fn select_next_email(&mut self, cx: &mut Context<Self>) {
        let len = self.visible_count();
        if len == 0 {
            return;
        }
        let next_ix = match self.selected_visible_index() {
            Some(cur) => (cur + 1).min(len - 1),
            None => 0,
        };
        if let Some(uid) = self.visible_envelope_at(next_ix).map(|e| e.id.clone()) {
            self.select_email(uid, cx);
        }
    }

    pub fn select_prev_email(&mut self, cx: &mut Context<Self>) {
        let len = self.visible_count();
        if len == 0 {
            return;
        }
        let prev_ix = match self.selected_visible_index() {
            Some(cur) => cur.saturating_sub(1),
            None => 0,
        };
        if let Some(uid) = self.visible_envelope_at(prev_ix).map(|e| e.id.clone()) {
            self.select_email(uid, cx);
        }
    }

    pub fn toggle_read_selected(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let mut new_read = None;
        if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
            env.is_read = !env.is_read;
            new_read = Some(env.is_read);
        }
        if let Some(is_read) = new_read {
            if let Some(env) = self.starred_envelopes.iter_mut().find(|e| e.id == uid) {
                env.is_read = is_read;
            }
            let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
            self.unread_counts
                .insert(self.selected_folder.clone(), unread);
            if self.filter == MailFilter::Unread {
                self.rebuild_visible_indices();
            }
            if !self.is_demo_mode {
                let _ = self.cmd_tx.send(BackendCommand::SetRead {
                    folder: self.selected_folder.clone(),
                    uid,
                    is_read,
                });
            }
            self.status_message = if is_read {
                "Marked as read".into()
            } else {
                "Marked as unread".into()
            };
            cx.notify();
        }
    }

    fn request_message_body(&mut self, folder: &str, uid: &str) {
        if !self.is_demo_mode
            && !self
                .bodies
                .contains_key(&(folder.to_string(), uid.to_string()))
        {
            self.loading_body_uid = Some(uid.to_string());
            let _ = self.cmd_tx.send(BackendCommand::GetMessage {
                folder: folder.to_string(),
                uid: uid.to_string(),
            });
        }
    }

    pub fn toggle_star(&mut self, uid: &str, cx: &mut Context<Self>) {
        if self.starred_uids.remove(uid) {
            self.starred_envelopes.retain(|e| e.id != uid);
        } else {
            self.starred_uids.insert(uid.to_string());
            if let Some(env) = self.active_envelopes.iter().find(|e| e.id == uid).cloned() {
                if !self.starred_envelopes.iter().any(|e| e.id == uid) {
                    self.starred_envelopes.push(env);
                }
            }
        }
        if self.active_route == ActiveRoute::Starred || self.filter == MailFilter::Starred {
            self.rebuild_visible_indices();
        }
        cx.notify();
    }

    pub fn set_filter(&mut self, filter: MailFilter, cx: &mut Context<Self>) {
        if self.filter != filter {
            self.filter = filter;
            self.rebuild_visible_indices();
            cx.notify();
        }
    }

    pub fn clear_search(&mut self, cx: &mut Context<Self>) {
        if !self.search_query.is_empty() || !self.search_results.is_empty() || self.searching {
            self.search_query.clear();
            self.search_results.clear();
            self.search_results_query.clear();
            self.search_merged_envelopes.clear();
            self.searching = false;
            if self.active_input == ActiveInput::Search {
                self.input_selected_all = false;
            }
            self.search_debounce_gen = self.search_debounce_gen.wrapping_add(1);
            self.rebuild_visible_indices();
            cx.notify();
        }
    }

    pub fn trigger_backend_search(
        &mut self,
        query: String,
        search_server: bool,
        cx: &mut Context<Self>,
    ) {
        let trimmed = query.trim().to_string();
        if trimmed.is_empty() {
            self.search_results.clear();
            self.search_results_query.clear();
            self.searching = false;
            self.rebuild_visible_indices();
            cx.notify();
            return;
        }
        if self.is_demo_mode {
            return;
        }
        if search_server {
            self.searching = true;
        }
        let _ = self.cmd_tx.send(BackendCommand::SearchEmails {
            folder: self.selected_folder.clone(),
            query: trimmed,
            search_server,
        });
        cx.notify();
    }

    fn schedule_search(&mut self, query: String, cx: &mut Context<Self>) {
        let trimmed = query.trim().to_string();
        self.search_debounce_gen = self.search_debounce_gen.wrapping_add(1);
        let generation = self.search_debounce_gen;

        if trimmed.is_empty() {
            self.search_results.clear();
            self.search_results_query.clear();
            self.searching = false;
            self.rebuild_visible_indices();
            return;
        }
        if self.is_demo_mode {
            return;
        }

        // Immediate SQLite cache search across all cached folders + message bodies
        let _ = self.cmd_tx.send(BackendCommand::SearchEmails {
            folder: self.selected_folder.clone(),
            query: trimmed.clone(),
            search_server: false,
        });

        // Debounced live IMAP search for queries >= 2 chars
        if trimmed.len() >= 2 {
            let folder = self.selected_folder.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(350))
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    if ws.search_debounce_gen == generation && !ws.is_demo_mode {
                        ws.searching = true;
                        let _ = ws.cmd_tx.send(BackendCommand::SearchEmails {
                            folder,
                            query: trimmed,
                            search_server: true,
                        });
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub fn submit_search(&mut self, cx: &mut Context<Self>) {
        self.search_debounce_gen = self.search_debounce_gen.wrapping_add(1);
        let query = self.search_query.clone();
        self.trigger_backend_search(query, true, cx);
        if let Some((folder, uid)) = self
            .visible_envelope_with_folder_at(0)
            .map(|(f, e)| (f.to_string(), e.id.clone()))
        {
            self.select_email_in_folder(folder, uid, cx);
        }
    }

    pub fn force_sync(&mut self, cx: &mut Context<Self>) {
        self.syncing = true;
        self.last_error = None;
        self.status_message = "Syncing…".into();
        let _ = self.cmd_tx.send(BackendCommand::ForceSync);
        cx.notify();
    }

    pub fn reconnect(&mut self, cx: &mut Context<Self>) {
        self.status_message = "Reconnecting…".into();
        let _ = self.cmd_tx.send(BackendCommand::Reconnect);
        cx.notify();
    }

    pub fn archive_selected(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let prev_vis_idx = self.selected_visible_index().unwrap_or(0);
        let folder = self.selected_folder.clone();
        self.active_envelopes.retain(|e| e.id != uid);
        self.active_uid_set.remove(&uid);
        self.starred_envelopes.retain(|e| e.id != uid);
        let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
        self.unread_counts.insert(folder.clone(), unread);
        self.rebuild_visible_indices();
        let next_uid = next_index_after_removal(prev_vis_idx, self.visible_count())
            .and_then(|ix| self.visible_envelope_at(ix))
            .map(|e| e.id.clone());
        self.selected_email_uid = next_uid.clone();
        if let Some(ref next) = next_uid {
            self.request_message_body(&folder, next);
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::Archive { folder, uid });
        }
        self.status_message = "Archived message".into();
        cx.notify();
    }

    pub fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let prev_vis_idx = self.selected_visible_index().unwrap_or(0);
        let folder = self.selected_folder.clone();
        self.active_envelopes.retain(|e| e.id != uid);
        self.active_uid_set.remove(&uid);
        self.starred_envelopes.retain(|e| e.id != uid);
        let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
        self.unread_counts.insert(folder.clone(), unread);
        self.rebuild_visible_indices();
        let next_uid = next_index_after_removal(prev_vis_idx, self.visible_count())
            .and_then(|ix| self.visible_envelope_at(ix))
            .map(|e| e.id.clone());
        self.selected_email_uid = next_uid.clone();
        if let Some(ref next) = next_uid {
            self.request_message_body(&folder, next);
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::Delete { folder, uid });
        }
        self.status_message = "Deleted message".into();
        cx.notify();
    }

    fn initial_body_with_signature(&self) -> String {
        let sig = self.signature.trim();
        if sig.is_empty() {
            String::new()
        } else {
            format!("\n\n-- \n{sig}")
        }
    }

    pub fn open_compose(&mut self, cx: &mut Context<Self>) {
        let next_session = self.compose.session_id.wrapping_add(1);
        let body = self.initial_body_with_signature();
        self.compose = ComposeState {
            open: true,
            session_id: next_session,
            mode_title: "New Message".into(),
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            show_cc_bcc: false,
            subject: String::new(),
            body,
            plain_text_mode: false,
            in_reply_to: None,
            references: None,
            reply_all_orig_to: None,
            reply_all_orig_cc: None,
            attachments: Vec::new(),
            draft_id: None,
            error: None,
        };
        self.command_palette_open = false;
        self.command_palette_query.clear();
        self.input_selected_all = false;
        self.active_input = ActiveInput::ComposeTo;
        cx.notify();
    }

    pub fn open_reply(&mut self, reply_all: bool, cx: &mut Context<Self>) {
        let Some(env) = self.selected_envelope().cloned() else {
            return;
        };
        let target = if !env.reply_to.is_empty() {
            extract_email_address(&env.reply_to)
        } else {
            extract_email_address(&env.from)
        };
        let to = if reply_all {
            let self_addr = self.config.account.email.trim().to_ascii_lowercase();
            let mut seen = HashSet::new();
            let mut addrs = Vec::new();
            if !target.is_empty() && seen.insert(target.to_ascii_lowercase()) {
                addrs.push(target);
            }
            for raw in env.to.split(',').chain(env.cc.split(',')) {
                let addr = extract_email_address(raw);
                let lower = addr.to_ascii_lowercase();
                if !addr.is_empty() && lower != self_addr && seen.insert(lower) {
                    addrs.push(addr);
                }
            }
            addrs.join(", ")
        } else {
            target
        };
        let subject = if env.subject.to_lowercase().starts_with("re:") {
            env.subject.clone()
        } else {
            format!("Re: {}", env.subject)
        };
        let next_session = self.compose.session_id.wrapping_add(1);
        let in_reply_to = (!env.message_id.trim().is_empty()).then(|| env.message_id.clone());
        let body = self.initial_body_with_signature();
        self.compose = ComposeState {
            open: true,
            session_id: next_session,
            mode_title: if reply_all {
                "Reply All".into()
            } else {
                "Reply".into()
            },
            to,
            cc: String::new(),
            bcc: String::new(),
            show_cc_bcc: false,
            subject,
            body,
            plain_text_mode: false,
            in_reply_to: in_reply_to.clone(),
            references: in_reply_to,
            reply_all_orig_to: reply_all.then(|| env.to.clone()),
            reply_all_orig_cc: reply_all.then(|| env.cc.clone()),
            attachments: Vec::new(),
            draft_id: None,
            error: None,
        };
        self.command_palette_open = false;
        self.command_palette_query.clear();
        self.input_selected_all = false;
        self.active_input = ActiveInput::ComposeBody;
        cx.notify();
    }

    pub fn open_forward(&mut self, cx: &mut Context<Self>) {
        let Some(env) = self.selected_envelope().cloned() else {
            return;
        };
        let original = self.selected_body().cloned().unwrap_or_default();
        let subject = if env.subject.to_lowercase().starts_with("fwd:") {
            env.subject.clone()
        } else {
            format!("Fwd: {}", env.subject)
        };
        let next_session = self.compose.session_id.wrapping_add(1);
        let sig = self.initial_body_with_signature();
        let fwd_body = format_forward_body(&env.from, &env.date, &env.subject, &original);
        let body = if sig.is_empty() {
            fwd_body
        } else {
            format!("{sig}\n{fwd_body}")
        };
        self.compose = ComposeState {
            open: true,
            session_id: next_session,
            mode_title: "Forward Message".into(),
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            show_cc_bcc: false,
            subject,
            body,
            plain_text_mode: false,
            in_reply_to: None,
            references: None,
            reply_all_orig_to: None,
            reply_all_orig_cc: None,
            attachments: Vec::new(),
            draft_id: None,
            error: None,
        };
        self.command_palette_open = false;
        self.command_palette_query.clear();
        self.input_selected_all = false;
        self.active_input = ActiveInput::ComposeTo;
        cx.notify();
    }

    pub fn close_compose(&mut self, cx: &mut Context<Self>) {
        self.compose.open = false;
        self.compose.error = None;
        self.input_selected_all = false;
        if matches!(
            self.active_input,
            ActiveInput::ComposeTo
                | ActiveInput::ComposeCc
                | ActiveInput::ComposeBcc
                | ActiveInput::ComposeSubject
                | ActiveInput::ComposeBody
        ) {
            self.active_input = ActiveInput::None;
        }
        cx.notify();
    }

    pub fn send_compose(&mut self, cx: &mut Context<Self>) {
        let to = self.compose.to.trim().to_string();
        if to.is_empty() {
            self.compose.error = Some("Please enter at least one recipient.".into());
            self.active_input = ActiveInput::ComposeTo;
            cx.notify();
            return;
        }
        let from = self.config.account.email.trim().to_string();
        if from.is_empty() {
            self.compose.error = Some("Please sign in before sending.".into());
            cx.notify();
            return;
        }
        self.compose.error = None;
        let cc = self.compose.cc.trim().to_string();
        let bcc = self.compose.bcc.trim().to_string();
        let subject = self.compose.subject.clone();
        let body = self.compose.body.clone();
        let plain_text = self.compose.plain_text_mode;
        let in_reply_to = self.compose.in_reply_to.clone();
        let references = self.compose.references.clone();
        let attachments: Vec<String> = self
            .compose
            .attachments
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        if let Some(draft_id) = self.compose.draft_id.take() {
            self.delete_compose_draft(draft_id, cx);
        }

        if self.undo_send_secs > 0 && !self.is_demo_mode {
            self.undo_counter = self.undo_counter.wrapping_add(1);
            let toast_id = self.undo_counter;
            let now_epoch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            self.pending_undo = Some(PendingUndoToast {
                id: toast_id,
                message: format!("Message sent — Undo ({}s)", self.undo_send_secs),
                action: UndoActionKind::SendEmail {
                    from,
                    to,
                    cc,
                    bcc,
                    subject,
                    body,
                    plain_text,
                    in_reply_to,
                    references,
                    attachments,
                    send_at_epoch: now_epoch + self.undo_send_secs,
                },
                is_send_hold: true,
            });
            self.compose.open = false;
            self.active_input = ActiveInput::None;
            self.status_message = "Sending… (Undo available)".into();
            let delay = std::time::Duration::from_secs(self.undo_send_secs);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |ws, cx| {
                    ws.commit_pending_send_if_matching(toast_id, cx);
                });
            })
            .detach();
            cx.notify();
            return;
        }

        let html_body = (!plain_text).then(|| compose_text_to_html(&body));
        let _ = self.cmd_tx.send(BackendCommand::SendRichEmail {
            from,
            to,
            cc,
            bcc,
            subject,
            text_body: body,
            html_body,
            in_reply_to,
            references,
            attachments,
        });
        self.compose.open = false;
        self.active_input = ActiveInput::None;
        self.status_message = "Sending email…".into();
        cx.notify();
    }

    pub fn pick_compose_attachments(&mut self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let _ = this.update(cx, |ws, cx| {
                for p in paths {
                    ws.add_compose_attachment(p, cx);
                }
            });
        })
        .detach();
    }

    pub fn add_compose_attachment(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        if !self.compose.attachments.contains(&path) {
            self.compose.attachments.push(path);
            cx.notify();
        }
    }

    pub fn remove_compose_attachment(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.compose.attachments.len() {
            self.compose.attachments.remove(idx);
            cx.notify();
        }
    }

    pub fn save_compose_draft(&mut self, cx: &mut Context<Self>) {
        let now_epoch = now_epoch_secs() as i64;
        let id = self.compose.draft_id.unwrap_or_else(|| {
            self.compose_drafts
                .iter()
                .map(|d| d.id)
                .max()
                .unwrap_or(0)
                + 1
        });
        let draft = ComposeDraft {
            id,
            to: self.compose.to.clone(),
            cc: self.compose.cc.clone(),
            bcc: self.compose.bcc.clone(),
            subject: self.compose.subject.clone(),
            body: self.compose.body.clone(),
            plain_text: self.compose.plain_text_mode,
            in_reply_to: self.compose.in_reply_to.clone(),
            references: self.compose.references.clone(),
            attachments: self
                .compose
                .attachments
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            updated_at_epoch: now_epoch,
        };
        if let Some(pos) = self.compose_drafts.iter().position(|d| d.id == id) {
            self.compose_drafts[pos] = draft.clone();
        } else {
            self.compose_drafts.insert(0, draft.clone());
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::SaveComposeDraft(draft));
        }
        self.compose.open = false;
        self.compose.draft_id = None;
        self.active_input = ActiveInput::None;
        self.status_message = "Draft saved".into();
        cx.notify();
    }

    pub fn load_compose_draft(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(draft) = self.compose_drafts.iter().find(|d| d.id == id).cloned() else {
            return;
        };
        let next_session = self.compose.session_id.wrapping_add(1);
        self.compose = ComposeState {
            open: true,
            session_id: next_session,
            mode_title: "Saved Draft".into(),
            to: draft.to,
            cc: draft.cc.clone(),
            bcc: draft.bcc.clone(),
            show_cc_bcc: !draft.cc.is_empty() || !draft.bcc.is_empty(),
            subject: draft.subject,
            body: draft.body,
            plain_text_mode: draft.plain_text,
            in_reply_to: draft.in_reply_to,
            references: draft.references,
            reply_all_orig_to: None,
            reply_all_orig_cc: None,
            attachments: draft
                .attachments
                .into_iter()
                .map(std::path::PathBuf::from)
                .collect(),
            draft_id: Some(draft.id),
            error: None,
        };
        self.active_input = ActiveInput::ComposeBody;
        cx.notify();
    }

    pub fn delete_compose_draft(&mut self, id: i64, cx: &mut Context<Self>) {
        self.compose_drafts.retain(|d| d.id != id);
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::DeleteComposeDraft { id });
        }
        cx.notify();
    }

    pub fn commit_pending_send_if_matching(&mut self, toast_id: u64, cx: &mut Context<Self>) {
        let Some(ref pending) = self.pending_undo else {
            return;
        };
        if pending.id != toast_id || !pending.is_send_hold {
            return;
        }
        let Some(toast) = self.pending_undo.take() else {
            return;
        };
        if let UndoActionKind::SendEmail {
            from,
            to,
            cc,
            bcc,
            subject,
            body,
            plain_text,
            in_reply_to,
            references,
            attachments,
            ..
        } = toast.action
        {
            let html_body = (!plain_text).then(|| compose_text_to_html(&body));
            let _ = self.cmd_tx.send(BackendCommand::SendRichEmail {
                from,
                to,
                cc,
                bcc,
                subject,
                text_body: body,
                html_body,
                in_reply_to,
                references,
                attachments,
            });
            self.status_message = "Sending email…".into();
        }
        cx.notify();
    }

    pub fn trigger_undo(&mut self, cx: &mut Context<Self>) {
        let Some(toast) = self.pending_undo.take() else {
            return;
        };
        match toast.action {
            UndoActionKind::SendEmail {
                to,
                cc,
                bcc,
                subject,
                body,
                plain_text,
                in_reply_to,
                references,
                attachments,
                ..
            } => {
                let next_session = self.compose.session_id.wrapping_add(1);
                self.compose = ComposeState {
                    open: true,
                    session_id: next_session,
                    mode_title: "New Message".into(),
                    to,
                    cc: cc.clone(),
                    bcc: bcc.clone(),
                    show_cc_bcc: !cc.is_empty() || !bcc.is_empty(),
                    subject,
                    body,
                    plain_text_mode: plain_text,
                    in_reply_to,
                    references,
                    reply_all_orig_to: None,
                    reply_all_orig_cc: None,
                    attachments: attachments.into_iter().map(std::path::PathBuf::from).collect(),
                    draft_id: None,
                    error: None,
                };
                self.active_input = ActiveInput::ComposeBody;
                self.status_message = "Send cancelled — restored draft".into();
            }
            UndoActionKind::Archive { envelope, .. } | UndoActionKind::Delete { envelope, .. } => {
                let uid = envelope.id.clone();
                if self.active_uid_set.insert(uid.clone()) {
                    self.active_envelopes.insert(0, envelope);
                    self.selected_email_uid = Some(uid);
                    self.rebuild_visible_indices();
                }
                self.status_message = "Action undone".into();
            }
        }
        cx.notify();
    }

    pub fn rotate_star_selected(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let current = self
            .active_envelopes
            .iter()
            .find(|e| e.id == uid)
            .and_then(|e| e.star_type)
            .or_else(|| {
                if self.starred_uids.contains(&uid) {
                    Some(StarType::YellowStar)
                } else {
                    None
                }
            });
        let next = StarType::next_in_cycle(current, &self.enabled_stars);
        if next.is_some() {
            self.starred_uids.insert(uid.clone());
            if let Some(env) = self.active_envelopes.iter().find(|e| e.id == uid).cloned() {
                if !self.starred_envelopes.iter().any(|e| e.id == uid) {
                    self.starred_envelopes.push(env);
                }
            }
        } else {
            self.starred_uids.remove(&uid);
            self.starred_envelopes.retain(|e| e.id != uid);
        }
        if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
            env.star_type = next;
        }
        if let Some(env) = self.starred_envelopes.iter_mut().find(|e| e.id == uid) {
            env.star_type = next;
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::SetStarType {
                folder: self.selected_email_folder(),
                uid,
                star: next,
            });
        }
        self.status_message = match next {
            Some(s) => format!("Starred ({})", s.slug()),
            None => "Star removed".into(),
        };
        if self.active_route == ActiveRoute::Starred || self.filter == MailFilter::Starred {
            self.rebuild_visible_indices();
        }
        cx.notify();
    }

    pub fn toggle_select_uid(&mut self, uid: &str, cx: &mut Context<Self>) {
        if !self.selected_uids.remove(uid) {
            self.selected_uids.insert(uid.to_string());
        }
        cx.notify();
    }

    pub fn select_all_visible(&mut self, cx: &mut Context<Self>) {
        let len = self.visible_count();
        for i in 0..len {
            if let Some(env) = self.visible_envelope_at(i) {
                self.selected_uids.insert(env.id.clone());
            }
        }
        cx.notify();
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selected_uids.clear();
        cx.notify();
    }

    pub fn bulk_archive(&mut self, cx: &mut Context<Self>) {
        let uids: Vec<String> = self.selected_uids.drain().collect();
        if uids.is_empty() {
            return;
        }
        let folder = self.selected_folder.clone();
        for uid in &uids {
            self.active_envelopes.retain(|e| &e.id != uid);
            self.active_uid_set.remove(uid);
            self.starred_envelopes.retain(|e| &e.id != uid);
            if !self.is_demo_mode {
                let _ = self.cmd_tx.send(BackendCommand::Archive {
                    folder: folder.clone(),
                    uid: uid.clone(),
                });
            }
        }
        self.rebuild_visible_indices();
        self.status_message = format!("Archived {} conversation(s)", uids.len());
        cx.notify();
    }

    pub fn bulk_delete(&mut self, cx: &mut Context<Self>) {
        let uids: Vec<String> = self.selected_uids.drain().collect();
        if uids.is_empty() {
            return;
        }
        let folder = self.selected_folder.clone();
        for uid in &uids {
            self.active_envelopes.retain(|e| &e.id != uid);
            self.active_uid_set.remove(uid);
            self.starred_envelopes.retain(|e| &e.id != uid);
            if !self.is_demo_mode {
                let _ = self.cmd_tx.send(BackendCommand::Delete {
                    folder: folder.clone(),
                    uid: uid.clone(),
                });
            }
        }
        self.rebuild_visible_indices();
        self.status_message = format!("Moved {} conversation(s) to Trash", uids.len());
        cx.notify();
    }

    pub fn bulk_mark_read(&mut self, is_read: bool, cx: &mut Context<Self>) {
        let uids: Vec<String> = self.selected_uids.iter().cloned().collect();
        if uids.is_empty() {
            return;
        }
        let folder = self.selected_folder.clone();
        for env in &mut self.active_envelopes {
            if self.selected_uids.contains(&env.id) {
                env.is_read = is_read;
            }
        }
        if !self.is_demo_mode {
            for uid in &uids {
                let _ = self.cmd_tx.send(BackendCommand::SetRead {
                    folder: folder.clone(),
                    uid: uid.clone(),
                    is_read,
                });
            }
        }
        self.selected_uids.clear();
        self.rebuild_visible_indices();
        self.status_message = if is_read {
            format!("Marked {} as read", uids.len())
        } else {
            format!("Marked {} as unread", uids.len())
        };
        cx.notify();
    }

    pub fn snooze_selected(&mut self, hours: i64, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let now_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let wake_at = now_epoch + hours * 3600;
        let folder = self.selected_email_folder();
        if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
            env.snooze_until = Some(wake_at);
        }
        self.snoozed.push(SnoozedItem {
            folder: folder.clone(),
            uid: uid.clone(),
            wake_at_epoch: wake_at,
        });
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::Snooze {
                folder,
                uid,
                wake_at_epoch: wake_at,
            });
        }
        self.status_message = format!("Snoozed for {hours}h");
        self.rebuild_visible_indices();
        cx.notify();
    }

    pub fn toggle_mute_selected(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let mut now_muted = false;
        if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
            env.is_muted = !env.is_muted;
            now_muted = env.is_muted;
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::SetMute {
                folder: self.selected_email_folder(),
                uid,
                muted: now_muted,
            });
        }
        self.status_message = if now_muted {
            "Conversation muted".into()
        } else {
            "Conversation unmuted".into()
        };
        cx.notify();
    }

    pub fn toggle_important_selected(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let mut now_imp = false;
        if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
            env.is_important = !env.is_important;
            now_imp = env.is_important;
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::SetImportant {
                folder: self.selected_email_folder(),
                uid,
                important: now_imp,
            });
        }
        self.status_message = if now_imp {
            "Marked as Important".into()
        } else {
            "Marked as not important".into()
        };
        cx.notify();
    }

    pub fn report_spam_selected(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let folder = self.selected_email_folder();
        self.active_envelopes.retain(|e| e.id != uid);
        self.active_uid_set.remove(&uid);
        self.starred_envelopes.retain(|e| e.id != uid);
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::ReportSpam { folder, uid });
        }
        self.rebuild_visible_indices();
        self.status_message = "Reported as Spam".into();
        cx.notify();
    }

    pub fn open_show_original(&mut self, cx: &mut Context<Self>) {
        let Some(env) = self.selected_envelope().cloned() else {
            return;
        };
        let folder = self.selected_email_folder();
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::GetRawSource {
                folder,
                uid: env.id.clone(),
            });
            self.status_message = "Loading original RFC 5322 source…".into();
        } else {
            let raw = format!(
                "From: {}\r\nTo: {}\r\nSubject: {}\r\nMessage-ID: {}\r\nAuthentication-Results: spf=pass dkim=pass dmarc=pass\r\n\r\n{}",
                env.from,
                env.to,
                env.subject,
                env.message_id,
                self.selected_body().cloned().unwrap_or_default()
            );
            self.show_original_raw = Some(raw);
            self.show_original_open = true;
        }
        cx.notify();
    }

    pub fn schedule_compose_send(&mut self, delay_secs: i64, cx: &mut Context<Self>) {
        let to = self.compose.to.trim().to_string();
        if to.is_empty() {
            self.compose.error = Some("Please enter at least one recipient.".into());
            cx.notify();
            return;
        }
        let now_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let item = ScheduledEmail {
            id: (self.scheduled_sends.len() + 1) as i64,
            from: self.config.account.email.clone(),
            to,
            cc: self.compose.cc.clone(),
            bcc: self.compose.bcc.clone(),
            subject: self.compose.subject.clone(),
            body: self.compose.body.clone(),
            send_at_epoch: now_epoch + delay_secs,
            in_reply_to: self.compose.in_reply_to.clone(),
            references: self.compose.references.clone(),
        };
        self.scheduled_sends.push(item.clone());
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::ScheduleSend(item));
        }
        self.compose.open = false;
        self.active_input = ActiveInput::None;
        self.status_message = "Email scheduled".into();
        cx.notify();
    }

    pub fn cancel_scheduled_send(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(pos) = self.scheduled_sends.iter().position(|s| s.id == id) else {
            return;
        };
        let item = self.scheduled_sends.remove(pos);
        if !self.is_demo_mode {
            let _ = self
                .cmd_tx
                .send(BackendCommand::CancelScheduledSend { id });
        }
        let next_session = self.compose.session_id.wrapping_add(1);
        self.compose = ComposeState {
            open: true,
            session_id: next_session,
            mode_title: "Scheduled Draft".into(),
            to: item.to,
            cc: item.cc.clone(),
            bcc: item.bcc.clone(),
            show_cc_bcc: !item.cc.is_empty() || !item.bcc.is_empty(),
            subject: item.subject,
            body: item.body,
            plain_text_mode: false,
            in_reply_to: item.in_reply_to,
            references: item.references,
            reply_all_orig_to: None,
            reply_all_orig_cc: None,
            attachments: Vec::new(),
            draft_id: None,
            error: None,
        };
        self.active_input = ActiveInput::ComposeBody;
        self.status_message = "Scheduled send cancelled — moved to draft".into();
        cx.notify();
    }

    pub fn unsnooze_email(&mut self, folder: &str, uid: &str, cx: &mut Context<Self>) {
        self.snoozed
            .retain(|s| !(s.folder == folder && s.uid == uid));
        if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
            env.snooze_until = None;
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::Unsnooze {
                folder: folder.to_string(),
                uid: uid.to_string(),
            });
        }
        self.rebuild_visible_indices();
        self.status_message = "Unsnoozed message".into();
        cx.notify();
    }

    pub fn move_selected_email(&mut self, target_folder: &str, cx: &mut Context<Self>) {
        let Some(uid) = self.selected_email_uid.clone() else {
            return;
        };
        let folder = self.selected_email_folder();
        if folder.eq_ignore_ascii_case(target_folder) {
            return;
        }
        let prev_vis_idx = self.selected_visible_index().unwrap_or(0);
        self.active_envelopes.retain(|e| e.id != uid);
        self.active_uid_set.remove(&uid);
        self.starred_envelopes.retain(|e| e.id != uid);
        let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
        self.unread_counts.insert(folder.clone(), unread);
        self.rebuild_visible_indices();
        let next_uid = next_index_after_removal(prev_vis_idx, self.visible_count())
            .and_then(|ix| self.visible_envelope_at(ix))
            .map(|e| e.id.clone());
        self.selected_email_uid = next_uid.clone();
        if let Some(ref next) = next_uid {
            self.request_message_body(&folder, next);
        }
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::MoveEmail {
                folder,
                uid,
                target_folder: target_folder.to_string(),
            });
        }
        self.status_message = format!("Moved to {}", folder_display_name(target_folder));
        cx.notify();
    }

    pub fn create_user_label(&mut self, name: &str, cx: &mut Context<Self>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if self
            .user_labels
            .iter()
            .any(|l| l.name.eq_ignore_ascii_case(trimmed))
        {
            return;
        }
        let id = format!("lbl_{}", trimmed.to_ascii_lowercase().replace(' ', "_"));
        let label = UserLabel {
            id,
            name: trimmed.to_string(),
            bg_color: Some("#3b82f6".into()),
            text_color: Some("#ffffff".into()),
            is_system: false,
        };
        self.user_labels.push(label.clone());
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::CreateLabel {
                name: label.name,
                bg_color: label.bg_color,
                text_color: label.text_color,
            });
        }
        self.status_message = format!("Created label \"{trimmed}\"");
        cx.notify();
    }

    pub fn delete_user_label(&mut self, id: &str, cx: &mut Context<Self>) {
        self.user_labels.retain(|l| l.id != id);
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::DeleteLabel {
                id: id.to_string(),
            });
        }
        self.status_message = "Deleted label".into();
        cx.notify();
    }

    pub fn delete_template(&mut self, id: i64, cx: &mut Context<Self>) {
        self.templates.retain(|t| t.id != id);
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::DeleteTemplate { id });
        }
        self.status_message = "Deleted template".into();
        cx.notify();
    }

    pub fn delete_local_filter(&mut self, id: i64, cx: &mut Context<Self>) {
        self.local_filters.retain(|f| f.id != id);
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::DeleteFilter { id });
        }
        self.status_message = "Deleted filter".into();
        cx.notify();
    }

    pub fn save_compose_as_template(&mut self, cx: &mut Context<Self>) {
        let name = if self.compose.subject.trim().is_empty() {
            format!("Template {}", self.templates.len() + 1)
        } else {
            self.compose.subject.trim().to_string()
        };
        let tmpl = EmailTemplate {
            id: (self.templates.len() + 1) as i64,
            name: name.clone(),
            subject: self.compose.subject.clone(),
            body: self.compose.body.clone(),
        };
        self.templates.push(tmpl);
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::SaveTemplate {
                name: name.clone(),
                subject: self.compose.subject.clone(),
                body: self.compose.body.clone(),
            });
        }
        self.status_message = format!("Saved template \"{name}\"");
        cx.notify();
    }

    pub fn apply_template(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(tmpl) = self.templates.iter().find(|t| t.id == id).cloned() {
            if self.compose.subject.trim().is_empty() {
                self.compose.subject = tmpl.subject;
            }
            if !self.compose.body.is_empty() && !self.compose.body.ends_with('\n') {
                self.compose.body.push_str("\n\n");
            }
            self.compose.body.push_str(&tmpl.body);
            self.compose.session_id = self.compose.session_id.wrapping_add(1);
            self.status_message = format!("Inserted template \"{}\"", tmpl.name);
            cx.notify();
        }
    }

    pub fn create_filter_from_search(&mut self, cx: &mut Context<Self>) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        let filter = LocalFilter {
            id: (self.local_filters.len() + 1) as i64,
            query: q.clone(),
            add_label: Some("Filtered".into()),
            archive: false,
            mark_read: false,
            star: false,
        };
        self.local_filters.push(filter.clone());
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::SaveFilter(filter));
        }
        self.status_message = format!("Created filter for \"{q}\"");
        cx.notify();
    }

    fn sync_preferences_to_config(&mut self) {
        self.config.preferences = crate::config::PreferencesSection {
            inbox_layout: self.inbox_layout,
            display_density: self.display_density,
            reading_pane_mode: self.reading_pane_mode,
            conversation_view: self.conversation_view,
            block_external_images: self.block_external_images,
            undo_send_secs: self.undo_send_secs,
            signature: self.signature.clone(),
            vacation: self.vacation.clone(),
        };
        if self.persist_config {
            let _ = self.config.save();
        }
    }

    pub fn set_inbox_layout(&mut self, layout: InboxLayout, cx: &mut Context<Self>) {
        self.inbox_layout = layout;
        self.sync_preferences_to_config();
        self.rebuild_visible_indices();
        cx.notify();
    }

    pub fn set_category_tab(&mut self, tab: InboxCategory, cx: &mut Context<Self>) {
        self.active_category_tab = tab;
        self.rebuild_visible_indices();
        cx.notify();
    }

    pub fn set_display_density(&mut self, density: DisplayDensity, cx: &mut Context<Self>) {
        self.display_density = density;
        self.sync_preferences_to_config();
        cx.notify();
    }

    pub fn set_reading_pane_mode(&mut self, mode: ReadingPaneMode, cx: &mut Context<Self>) {
        self.reading_pane_mode = mode;
        self.sync_preferences_to_config();
        cx.notify();
    }

    pub fn set_conversation_view(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.conversation_view = enabled;
        self.sync_preferences_to_config();
        cx.notify();
    }

    pub fn set_block_external_images(&mut self, block: bool, cx: &mut Context<Self>) {
        self.block_external_images = block;
        self.sync_preferences_to_config();
        cx.notify();
    }

    pub fn set_undo_send_secs(&mut self, secs: u64, cx: &mut Context<Self>) {
        self.undo_send_secs = secs;
        self.sync_preferences_to_config();
        cx.notify();
    }

    pub fn set_signature(&mut self, sig: String, cx: &mut Context<Self>) {
        self.signature = sig;
        self.sync_preferences_to_config();
        self.status_message = "Signature saved".into();
        cx.notify();
    }

    pub fn update_vacation(&mut self, vac: VacationSettings, cx: &mut Context<Self>) {
        self.vacation = vac.clone();
        self.sync_preferences_to_config();
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::UpdateVacation(vac));
        }
        self.status_message = if self.vacation.enabled {
            "Vacation responder enabled".into()
        } else {
            "Vacation responder disabled".into()
        };
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn configure_imap_smtp_account(
        &mut self,
        name: String,
        email: String,
        imap_host: String,
        imap_port: u16,
        smtp_host: String,
        smtp_port: u16,
        password: String,
        cx: &mut Context<Self>,
    ) {
        let imap_enc = if imap_port == 993 {
            crate::config::EncryptionMode::Tls
        } else {
            crate::config::EncryptionMode::Starttls
        };
        let smtp_enc = if smtp_port == 465 {
            crate::config::EncryptionMode::Tls
        } else {
            crate::config::EncryptionMode::Starttls
        };
        self.configure_imap_smtp_account_full(
            name,
            email,
            String::new(),
            imap_host,
            imap_port,
            imap_enc,
            smtp_host,
            smtp_port,
            smtp_enc,
            password,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn configure_imap_smtp_account_full(
        &mut self,
        name: String,
        email: String,
        login: String,
        imap_host: String,
        imap_port: u16,
        imap_encryption: crate::config::EncryptionMode,
        smtp_host: String,
        smtp_port: u16,
        smtp_encryption: crate::config::EncryptionMode,
        password: String,
        cx: &mut Context<Self>,
    ) {
        let email_trimmed = email.trim().to_string();
        if email_trimmed.is_empty() || imap_host.trim().is_empty() {
            self.auth_status = Some("Email and IMAP host are required.".into());
            cx.notify();
            return;
        }
        let name_trimmed = if name.trim().is_empty() {
            email_trimmed
                .split('@')
                .next()
                .unwrap_or("Account")
                .to_string()
        } else {
            name.trim().to_string()
        };
        let login_trimmed = if login.trim().is_empty() {
            email_trimmed.clone()
        } else {
            login.trim().to_string()
        };
        // Switching to password-based IMAP/SMTP: clear [oauth] so the backend uses the keyring password.
        self.config.oauth = None;
        self.config.account.name = name_trimmed;
        self.config.account.email = email_trimmed.clone();
        self.config.imap.host = imap_host.trim().to_string();
        self.config.imap.port = imap_port;
        self.config.imap.login = login_trimmed.clone();
        self.config.imap.encryption = imap_encryption;
        if !smtp_host.trim().is_empty() {
            self.config.smtp = Some(crate::config::SmtpSection {
                host: smtp_host.trim().to_string(),
                port: smtp_port,
                encryption: smtp_encryption,
                login: login_trimmed.clone(),
                password_command: None,
            });
        }
        if !password.is_empty() {
            if let Err(err) = crate::auth::token_store::save_password(&login_trimmed, &password) {
                self.auth_status = Some(format!("Failed to save password to keyring: {err}"));
                cx.notify();
                return;
            }
            if !login_trimmed.eq_ignore_ascii_case(&email_trimmed) {
                let _ = crate::auth::token_store::save_password(&email_trimmed, &password);
            }
        }
        if self.persist_config {
            let _ = self.config.save();
        }
        self.last_error = None;
        self.auth_status = Some(format!("Saved account {email_trimmed}; connecting…"));
        self.syncing = true;
        let _ = self
            .cmd_tx
            .send(BackendCommand::UpdateConfig(self.config.clone()));
        let _ = self.cmd_tx.send(BackendCommand::Reconnect);
        cx.notify();
    }

    pub fn compute_inbox_nudges(&mut self) {
        let now_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(1_796_000_000);
        self.nudges = compute_nudges(&self.active_envelopes, &self.config.account.email, now_epoch);
    }

    pub fn toggle_command_palette(&mut self, cx: &mut Context<Self>) {
        self.command_palette_open = !self.command_palette_open;
        self.input_selected_all = false;
        if self.command_palette_open {
            self.command_palette_query.clear();
            self.command_palette_index = 0;
            self.active_input = ActiveInput::CommandPalette;
        } else if self.active_input == ActiveInput::CommandPalette {
            self.active_input = if self.compose.open {
                ActiveInput::ComposeBody
            } else {
                ActiveInput::None
            };
        }
        cx.notify();
    }

    pub fn import_google_oauth_json(&mut self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select Google OAuth client_secret_*.json".into()),
        });

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |ws, cx| match ws.config.import_google_oauth_json(&path) {
                Ok(short_id) => {
                    ws.last_error = None;
                    ws.auth_status = Some(format!(
                        "Imported Google OAuth credentials ({short_id}). Click \"Sign in with Google\" to authenticate."
                    ));
                    let _ = ws
                        .cmd_tx
                        .send(BackendCommand::UpdateConfig(ws.config.clone()));
                    cx.notify();
                }
                Err(err) => {
                    ws.auth_status = Some(format!("Failed to import JSON: {err}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn start_oauth_signin(&mut self, cx: &mut Context<Self>) {
        if !self.config.has_valid_oauth() {
            self.config.resolve_oauth_defaults();
        }
        if !self.config.has_valid_oauth() {
            self.auth_status = Some(
                "OAuth credentials not configured yet. Set ZEM_GOOGLE_CLIENT_ID/ZEM_GOOGLE_CLIENT_SECRET (or ZEM_GOOGLE_OAUTH_JSON), or click \"Import Google OAuth JSON…\"."
                    .into(),
            );
            cx.notify();
            return;
        }
        self.launch_configured_oauth(cx);
    }

    pub fn start_google_oauth_signin(&mut self, cx: &mut Context<Self>) {
        if !self.config.ensure_google_oauth() {
            self.auth_status = Some(
                "Google OAuth credentials not configured yet. Click \"Import Google OAuth JSON…\"."
                    .into(),
            );
            cx.notify();
            return;
        }
        if self.persist_config {
            let _ = self.config.save();
        }
        self.launch_configured_oauth(cx);
    }

    pub fn start_microsoft_oauth_signin(
        &mut self,
        client_id: String,
        tenant_id: String,
        email_hint: String,
        cx: &mut Context<Self>,
    ) {
        let mut resolved_id = client_id.trim().to_string();
        let mut resolved_tenant = tenant_id.trim().to_string();

        if resolved_id.is_empty() {
            if let Some(existing) = self
                .config
                .oauth
                .as_ref()
                .filter(|o| o.provider == crate::auth::provider::OAuthProvider::Microsoft && o.is_configured())
            {
                resolved_id = existing.client_id.clone();
                if resolved_tenant.is_empty() {
                    resolved_tenant = existing.tenant_id.clone().unwrap_or_default();
                }
            } else if let Some(default_ms) = crate::config::OAuthSection::resolve_microsoft_default() {
                resolved_id = default_ms.client_id;
                if resolved_tenant.is_empty() {
                    resolved_tenant = default_ms.tenant_id.unwrap_or_default();
                }
            }
        }

        if let Err(err) = self.config.apply_microsoft_oauth(
            &resolved_id,
            (!resolved_tenant.is_empty()).then_some(resolved_tenant.as_str()),
            (!email_hint.trim().is_empty()).then_some(email_hint.trim()),
        ) {
            self.auth_status = Some(err);
            cx.notify();
            return;
        }

        if self.persist_config {
            let _ = self.config.save();
        }
        self.launch_configured_oauth(cx);
    }

    fn launch_configured_oauth(&mut self, cx: &mut Context<Self>) {
        let provider_name = self
            .config
            .oauth
            .as_ref()
            .map(|o| o.provider.display_name())
            .unwrap_or("OAuth");

        match AuthService::start(&self.config) {
            Some(auth) => {
                self.oauth_in_progress = true;
                self.last_error = None;
                self.auth_status = Some(format!("Opening browser for {provider_name} sign-in…"));
                let rx = auth.event_rx;
                cx.spawn(async move |this, cx| {
                    while let Ok(ev) = rx.recv_async().await {
                        let res = this.update(cx, |ws, cx| {
                            ws.apply_auth_event(ev, cx);
                        });
                        if res.is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            None => {
                self.auth_status =
                    Some("No [oauth] section configured. Configure Google or Microsoft OAuth above.".into());
            }
        }
        cx.notify();
    }

    pub fn sign_out_oauth(&mut self, cx: &mut Context<Self>) {
        let email = self.config.account.email.clone();
        if self.config.has_valid_oauth() {
            if self.persist_config {
                self.config.clear_account();
            } else {
                self.config.clear_account_fields();
            }
        }
        self.connected = false;
        self.is_demo_mode = false;
        self.syncing = false;
        self.oauth_in_progress = false;
        self.last_error = None;
        self.reset_mailbox_state();
        self.auth_status = Some("Signing out…".into());
        self.status_message = "Signed out".into();
        let _ = self.cmd_tx.send(BackendCommand::SignOut { email });
        cx.notify();
    }

    pub fn open_config_file(&mut self, cx: &mut Context<Self>) {
        let path = Config::path();
        if let Err(e) = crate::open_external(&path) {
            self.auth_status = Some(format!("Could not open {}: {e}", path.display()));
            cx.notify();
        }
    }

    pub fn active_input_text(&self) -> Option<&str> {
        match self.active_input {
            ActiveInput::Search => Some(&self.search_query),
            ActiveInput::FindInEmail => Some(&self.email_find_query),
            ActiveInput::CommandPalette => Some(&self.command_palette_query),
            ActiveInput::ComposeTo => Some(&self.compose.to),
            ActiveInput::ComposeCc => Some(&self.compose.cc),
            ActiveInput::ComposeBcc => Some(&self.compose.bcc),
            ActiveInput::ComposeSubject => Some(&self.compose.subject),
            ActiveInput::ComposeBody => Some(&self.compose.body),
            ActiveInput::None => None,
        }
    }

    pub fn handle_select_all(&mut self, cx: &mut Context<Self>) {
        if self.active_input != ActiveInput::None
            && self.active_input_text().is_some_and(|t| !t.is_empty())
        {
            self.input_selected_all = true;
            cx.notify();
        }
    }

    pub fn clear_input_selection(&mut self, cx: &mut Context<Self>) {
        if self.input_selected_all {
            self.input_selected_all = false;
            cx.notify();
        }
    }

    fn clear_active_input_text(&mut self, cx: &mut Context<Self>) -> bool {
        match self.active_input {
            ActiveInput::Search => {
                self.search_query.clear();
                self.rebuild_visible_indices();
                self.schedule_search(String::new(), cx);
                true
            }
            ActiveInput::FindInEmail => {
                self.email_find_query.clear();
                true
            }
            ActiveInput::CommandPalette => {
                self.command_palette_query.clear();
                self.command_palette_index = 0;
                self.schedule_search(String::new(), cx);
                true
            }
            ActiveInput::ComposeTo => {
                self.compose.to.clear();
                self.compose.error = None;
                true
            }
            ActiveInput::ComposeCc => {
                self.compose.cc.clear();
                true
            }
            ActiveInput::ComposeBcc => {
                self.compose.bcc.clear();
                true
            }
            ActiveInput::ComposeSubject => {
                self.compose.subject.clear();
                true
            }
            ActiveInput::ComposeBody => {
                self.compose.body.clear();
                true
            }
            ActiveInput::None => false,
        }
    }

    pub fn handle_delete_key(&mut self, cx: &mut Context<Self>) {
        if self.input_selected_all {
            self.input_selected_all = false;
            if self.clear_active_input_text(cx) {
                cx.notify();
            }
        }
    }

    pub fn handle_cut(&mut self, cx: &mut Context<Self>) -> Option<String> {
        if !self.input_selected_all {
            return None;
        }
        let text = self.active_input_text()?.to_string();
        self.input_selected_all = false;
        self.clear_active_input_text(cx);
        cx.notify();
        Some(text)
    }

    pub fn set_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.search_query == query {
            return;
        }
        self.search_query = query.clone();
        self.rebuild_visible_indices();
        self.schedule_search(query, cx);
        cx.notify();
    }

    pub fn set_command_palette_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.command_palette_query == query {
            return;
        }
        self.command_palette_query = query.clone();
        self.command_palette_index = 0;
        self.schedule_search(query, cx);
        cx.notify();
    }

    pub fn handle_text_input(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.input_selected_all {
            self.input_selected_all = false;
            let _ = self.clear_active_input_text(cx);
        }
        match self.active_input {
            ActiveInput::Search => {
                self.search_query.push_str(text);
                self.rebuild_visible_indices();
                let q = self.search_query.clone();
                self.schedule_search(q, cx);
            }
            ActiveInput::FindInEmail => {
                self.email_find_query.push_str(text);
            }
            ActiveInput::CommandPalette => {
                self.command_palette_query.push_str(text);
                self.command_palette_index = 0;
                let q = self.command_palette_query.clone();
                self.schedule_search(q, cx);
            }
            ActiveInput::ComposeTo => {
                self.compose.to.push_str(text);
                self.compose.error = None;
            }
            ActiveInput::ComposeCc => self.compose.cc.push_str(text),
            ActiveInput::ComposeBcc => self.compose.bcc.push_str(text),
            ActiveInput::ComposeSubject => self.compose.subject.push_str(text),
            ActiveInput::ComposeBody => self.compose.body.push_str(text),
            ActiveInput::None => return,
        }
        cx.notify();
    }

    pub fn handle_backspace(&mut self, cx: &mut Context<Self>) {
        if self.input_selected_all {
            self.input_selected_all = false;
            if self.clear_active_input_text(cx) {
                cx.notify();
            }
            return;
        }
        match self.active_input {
            ActiveInput::Search => {
                self.search_query.pop();
                self.rebuild_visible_indices();
                let q = self.search_query.clone();
                self.schedule_search(q, cx);
            }
            ActiveInput::FindInEmail => {
                self.email_find_query.pop();
            }
            ActiveInput::CommandPalette => {
                self.command_palette_query.pop();
                self.command_palette_index = 0;
                let q = self.command_palette_query.clone();
                self.schedule_search(q, cx);
            }
            ActiveInput::ComposeTo => {
                self.compose.to.pop();
                self.compose.error = None;
            }
            ActiveInput::ComposeCc => {
                self.compose.cc.pop();
            }
            ActiveInput::ComposeBcc => {
                self.compose.bcc.pop();
            }
            ActiveInput::ComposeSubject => {
                self.compose.subject.pop();
            }
            ActiveInput::ComposeBody => {
                self.compose.body.pop();
            }
            ActiveInput::None => return,
        }
        cx.notify();
    }

    pub fn handle_delete_word(&mut self, cx: &mut Context<Self>) {
        if self.input_selected_all {
            self.input_selected_all = false;
            if self.clear_active_input_text(cx) {
                cx.notify();
            }
            return;
        }
        let target = match self.active_input {
            ActiveInput::Search => &mut self.search_query,
            ActiveInput::FindInEmail => &mut self.email_find_query,
            ActiveInput::CommandPalette => &mut self.command_palette_query,
            ActiveInput::ComposeTo => {
                self.compose.error = None;
                &mut self.compose.to
            }
            ActiveInput::ComposeCc => &mut self.compose.cc,
            ActiveInput::ComposeBcc => &mut self.compose.bcc,
            ActiveInput::ComposeSubject => &mut self.compose.subject,
            ActiveInput::ComposeBody => &mut self.compose.body,
            ActiveInput::None => return,
        };
        while target.ends_with(|c: char| c.is_whitespace()) {
            target.pop();
        }
        while target.ends_with(|c: char| !c.is_whitespace()) {
            target.pop();
        }
        match self.active_input {
            ActiveInput::Search => {
                self.rebuild_visible_indices();
                let q = self.search_query.clone();
                self.schedule_search(q, cx);
            }
            ActiveInput::CommandPalette => {
                self.command_palette_index = 0;
                let q = self.command_palette_query.clone();
                self.schedule_search(q, cx);
            }
            _ => {}
        }
        cx.notify();
    }
}

/// Current UNIX epoch timestamp in seconds.
pub fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Format clickable status-bar sync state (`Syncing…`, `Synced (just now)`, `Synced (3 mins ago)`, etc.).
pub fn format_sync_status(
    syncing: bool,
    last_synced_secs_ago: Option<u64>,
    error: Option<&str>,
) -> String {
    if let Some(err) = error {
        return truncate_ellipsis(err, 42);
    }
    if syncing {
        return "Syncing…".to_string();
    }
    match last_synced_secs_ago {
        Some(secs) if secs < 60 => "Synced (just now)".to_string(),
        Some(secs) if secs < 120 => "Synced (1 min ago)".to_string(),
        Some(secs) if secs < 3600 => format!("Synced ({} mins ago)", secs / 60),
        Some(secs) => format!("Synced ({}h ago)", secs / 3600),
        None => "Sync".to_string(),
    }
}

/// Choose the next visible index to select after removing the item at `prev_idx`.
pub fn next_index_after_removal(prev_idx: usize, new_len: usize) -> Option<usize> {
    if new_len == 0 {
        None
    } else {
        Some(prev_idx.min(new_len - 1))
    }
}

/// Clean IMAP folder names for display (e.g. `INBOX` -> `Inbox`, `[Gmail]/Sent Mail` -> `Sent`, `[Notion]` -> `Notion`).
pub fn folder_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("INBOX") {
        return "Inbox".to_string();
    }
    let stripped = trimmed
        .strip_prefix("[Gmail]/")
        .or_else(|| trimmed.strip_prefix("[gmail]/"))
        .or_else(|| trimmed.strip_prefix("[Google Mail]/"))
        .or_else(|| trimmed.strip_prefix("[google mail]/"))
        .unwrap_or(trimmed);

    if stripped.eq_ignore_ascii_case("Sent Mail") {
        return "Sent".to_string();
    }
    if stripped.starts_with('[') && stripped.ends_with(']') && stripped.len() > 2 {
        return stripped[1..stripped.len() - 1].to_string();
    }
    stripped.to_string()
}

/// True if `raw` is a standard system mailbox rather than a user label.
pub fn is_system_mailbox(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower == "inbox"
        || lower.contains("sent")
        || lower.contains("draft")
        || lower.contains("archive")
        || lower.contains("all mail")
        || lower.contains("spam")
        || lower.contains("junk")
        || lower.contains("trash")
        || lower.contains("bin")
        || lower.contains("deleted")
        || lower.contains("starred")
        || lower.contains("important")
}

fn mailbox_sort_rank(raw: &str) -> u8 {
    let lower = folder_display_name(raw).to_ascii_lowercase();
    if lower == "inbox" {
        0
    } else if lower.contains("star") {
        1
    } else if lower.contains("important") {
        2
    } else if lower.contains("sent") {
        3
    } else if lower.contains("draft") {
        4
    } else if lower.contains("all mail") || lower.contains("archive") {
        5
    } else if lower.contains("spam") || lower.contains("junk") {
        6
    } else if lower.contains("bin") || lower.contains("trash") || lower.contains("deleted") {
        7
    } else {
        8
    }
}

/// Partition folders into `(system_mailboxes, custom_labels)` in canonical order.
pub fn partition_and_sort_folders(folders: &[String]) -> (Vec<String>, Vec<String>) {
    let mut mailboxes = Vec::new();
    let mut labels = Vec::new();
    for f in folders {
        if is_system_mailbox(f) {
            mailboxes.push(f.clone());
        } else {
            labels.push(f.clone());
        }
    }
    mailboxes.sort_by(|a, b| {
        mailbox_sort_rank(a)
            .cmp(&mailbox_sort_rank(b))
            .then_with(|| folder_display_name(a).cmp(&folder_display_name(b)))
    });
    labels.sort_by_key(|a| folder_display_name(a).to_ascii_lowercase());
    (mailboxes, labels)
}

/// Current UTC `(year, month, day)` using Howard Hinnant's civil-from-days algorithm.
pub fn current_utc_ymd() -> (i32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    civil_from_days(days)
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Format an ISO `raw_date` (e.g. `2026-11-27T14:30:00Z`) into a concise list timestamp
/// (`14:30`, `Yesterday`, `Oct 18`, or `Oct 18, 2025`), falling back to `fallback_date`.
pub fn format_display_date(raw_date: &str, fallback_date: &str, today: (i32, u32, u32)) -> String {
    let src = if raw_date.len() >= 10 && raw_date.as_bytes()[4] == b'-' && raw_date.as_bytes()[7] == b'-' {
        raw_date
    } else if fallback_date.len() >= 10
        && fallback_date.as_bytes()[4] == b'-'
        && fallback_date.as_bytes()[7] == b'-'
    {
        fallback_date
    } else {
        return fallback_date.to_string();
    };

    let Ok(y) = src[0..4].parse::<i32>() else {
        return fallback_date.to_string();
    };
    let Ok(m) = src[5..7].parse::<u32>() else {
        return fallback_date.to_string();
    };
    let Ok(d) = src[8..10].parse::<u32>() else {
        return fallback_date.to_string();
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return fallback_date.to_string();
    }

    let msg_days = days_from_civil(y, m, d);
    let today_days = days_from_civil(today.0, today.1, today.2);
    if msg_days == today_days {
        if src.len() >= 16 && (src.as_bytes()[10] == b'T' || src.as_bytes()[10] == b' ') {
            return src[11..16].to_string();
        }
        return "Today".to_string();
    }
    if today_days - msg_days == 1 {
        return "Yesterday".to_string();
    }

    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MONTHS[(m - 1) as usize];
    if y == today.0 {
        format!("{mon} {d}")
    } else {
        format!("{mon} {d}, {y}")
    }
}

/// Build clean plain-text forward body, decoding `<!--ZEM_RICH_V1-->` HTML payloads if present.
pub fn format_forward_body(from: &str, date: &str, subject: &str, raw_body: &str) -> String {
    let plain = super::rich_body::RichDocument::parse(raw_body).raw_text;
    format!(
        "\n\n---------- Forwarded message ----------\nFrom: {from}\nDate: {date}\nSubject: {subject}\n\n{plain}"
    )
}

/// Truncate `s` to at most `max_chars` characters, preferring a clean word boundary, and append `…`.
pub fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut prefix: String = s.chars().take(keep).collect();
    if let Some(last_space) = prefix.rfind(' ') {
        if prefix[..last_space].chars().count() >= keep / 2 {
            prefix.truncate(last_space);
        }
    }
    let trimmed = prefix.trim_end_matches(|c: char| c.is_whitespace() || c == ',' || c == '-' || c == ':');
    if trimmed.is_empty() {
        format!("{}…", s.chars().take(keep).collect::<String>())
    } else {
        format!("{trimmed}…")
    }
}

/// Parse display name from `"Alice Chen <alice@example.com>"` -> `"Alice Chen"`.
pub fn sender_display_name(from: &str) -> String {
    if let Some((name, _)) = from.split_once('<') {
        let trimmed = name.trim().trim_matches('"');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    from.trim().to_string()
}

/// Extract email address from `"Alice Chen <alice@example.com>"` -> `"alice@example.com"`.
pub fn extract_email_address(from: &str) -> String {
    if let Some((_, rest)) = from.split_once('<') {
        if let Some((addr, _)) = rest.split_once('>') {
            return addr.trim().to_string();
        }
    }
    from.trim().to_string()
}

/// Compute 1-2 letter uppercase monogram for sender avatar circles.
pub fn sender_initials(from: &str) -> String {
    let name = sender_display_name(from);
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.as_slice() {
        [] => "?".into(),
        [single] => single.chars().take(2).collect::<String>().to_uppercase(),
        [first, .., last] => {
            let mut s = String::new();
            if let Some(c) = first.chars().next() {
                s.push(c);
            }
            if let Some(c) = last.chars().next() {
                s.push(c);
            }
            s.to_uppercase()
        }
    }
}

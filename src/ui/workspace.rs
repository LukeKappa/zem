use std::collections::{HashMap, HashSet, VecDeque};

use gpui::Context;

use crate::auth::{AuthEvent, AuthService};
use crate::backend::worker::ENVELOPE_PAGE_SIZE;
use crate::backend::{BackendCommand, BackendEvent, BackendService, EnvelopeSummary};
use crate::config::Config;

use super::theme::{Theme, ThemePreset};

/// Maximum number of full message bodies kept in RAM simultaneously (older ones remain in SQLite).
const MAX_CACHED_BODIES: usize = 16;
/// Maximum displayable raw body size kept in RAM per message (256 KiB).
const MAX_BODY_BYTES: usize = 256 * 1024;

/// Top-level route in the FluxDown-style 48px Activity Rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveRoute {
    Mail,
    Starred,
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
    CommandPalette,
    ComposeTo,
    ComposeSubject,
    ComposeBody,
}

/// State of the Compose / Reply / Forward sheet.
#[derive(Clone, Debug, Default)]
pub struct ComposeState {
    pub open: bool,
    pub mode_title: String,
    pub to: String,
    pub subject: String,
    pub body: String,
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
    pub cmd_tx: flume::Sender<BackendCommand>,
    pub theme: Theme,

    // Navigation & shell chrome
    pub active_route: ActiveRoute,
    pub sidebar_collapsed: bool,
    pub active_input: ActiveInput,

    // Connection & sync status
    pub connected: bool,
    pub is_demo_mode: bool,
    pub status_message: String,
    pub last_error: Option<String>,
    pub auth_status: Option<String>,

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
    pub filter: MailFilter,

    // Overlays
    pub compose: ComposeState,
    pub command_palette_open: bool,
    pub command_palette_query: String,
    pub command_palette_index: usize,
}

impl Workspace {
    pub fn new(config: Config, service: &BackendService) -> Self {
        let mut ws = Self {
            config,
            cmd_tx: service.cmd_tx.clone(),
            theme: Theme::default(),

            active_route: ActiveRoute::Mail,
            sidebar_collapsed: false,
            active_input: ActiveInput::None,

            connected: false,
            is_demo_mode: true,
            status_message: "Connecting to IMAP…".into(),
            last_error: None,
            auth_status: None,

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
            filter: MailFilter::All,

            compose: ComposeState::default(),
            command_palette_open: false,
            command_palette_query: String::new(),
            command_palette_index: 0,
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
            },
        ];

        self.starred_uids.insert("demo-1".into());
        self.starred_uids.insert("demo-4".into());
        self.starred_envelopes.push(inbox[0].clone());
        self.starred_envelopes.push(inbox[3].clone());

        self.cache_body(
            "INBOX".into(),
            "demo-1".into(),
            "Hey Luke,\n\nThe new FluxDown-inspired shell looks super crisp. The 48px activity rail, recessed chrome surfaces, and hairline borders make the inbox feel genuinely native and calm.\n\n> Could we also support switching between Graphite, Default Dark, and Default Light right from the rail or settings?\n\nYes! Having live theme presets with the same three-layer surface hierarchy works great.\n\nLet me know once you've wired up your IMAP credentials in Settings — real mail will replace these preview messages automatically.\n\nBest,\nAlice".into(),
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

    /// Recompute `visible_indices` ONLY when data, route, filter, or search query change.
    pub fn rebuild_visible_indices(&mut self) {
        let source: &[EnvelopeSummary] = if self.active_route == ActiveRoute::Starred {
            &self.starred_envelopes
        } else {
            &self.active_envelopes
        };
        let query = self.search_query.trim().to_lowercase();
        let filter = self.filter;
        let starred_uids = &self.starred_uids;

        self.visible_indices.clear();
        self.visible_indices.reserve(source.len().min(256));

        for (idx, env) in source.iter().enumerate() {
            let filter_ok = match filter {
                MailFilter::All => true,
                MailFilter::Unread => !env.is_read,
                MailFilter::Starred => starred_uids.contains(&env.id),
            };
            if !filter_ok {
                continue;
            }
            if !query.is_empty() {
                let matched = env.subject.to_lowercase().contains(&query)
                    || env.from.to_lowercase().contains(&query)
                    || env.to.to_lowercase().contains(&query);
                if !matched {
                    continue;
                }
            }
            self.visible_indices.push(idx);
        }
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
        let idx = *self.visible_indices.get(visible_ix)?;
        self.current_envelope_slice().get(idx)
    }

    #[inline]
    pub fn visible_count(&self) -> usize {
        self.visible_indices.len()
    }

    // ── Backend event handling ────────────────────────────────────

    pub fn apply_backend_event(&mut self, event: BackendEvent, cx: &mut Context<Self>) {
        match event {
            BackendEvent::ConnectionReady => {
                self.connected = true;
                self.last_error = None;
                self.status_message = "Connected".into();
                // Worker already emits FoldersLoaded after ConnectionReady; avoid duplicate fetches.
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
                    if !self.folders.iter().any(|f| f == &self.selected_folder) {
                        self.selected_folder = self
                            .folders
                            .iter()
                            .find(|f| f.eq_ignore_ascii_case("INBOX"))
                            .cloned()
                            .unwrap_or_else(|| self.folders[0].clone());
                    }
                    let _ = self.cmd_tx.send(BackendCommand::ListEnvelopes {
                        folder: self.selected_folder.clone(),
                    });
                }
            }
            BackendEvent::EnvelopesLoaded { folder, envelopes } => {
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
                self.last_error = Some(err);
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
            AuthEvent::Success { email } => {
                self.config.update_account_email(&email);
                self.auth_status = Some(format!("Signed in as {email} — connecting to IMAP…"));
                self.last_error = None;
                let _ = self
                    .cmd_tx
                    .send(BackendCommand::UpdateConfig(self.config.clone()));
            }
            AuthEvent::Failed(err) => {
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
        self.theme = Theme::from_preset(preset);
        cx.notify();
    }

    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        self.set_theme(self.theme.preset.next(), cx);
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }

    pub fn select_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        self.active_route = ActiveRoute::Mail;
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
        self.selected_email_uid = Some(uid.clone());
        let mut marked_read = false;
        if let Some(env) = self.active_envelopes.iter_mut().find(|e| e.id == uid) {
            if !env.is_read {
                env.is_read = true;
                marked_read = true;
            }
        }
        if marked_read {
            let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
            self.unread_counts
                .insert(self.selected_folder.clone(), unread);
            if self.filter == MailFilter::Unread {
                self.rebuild_visible_indices();
            }
        }
        let folder = self.selected_folder.clone();
        self.request_message_body(&folder, &uid);
        cx.notify();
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
        if !self.search_query.is_empty() {
            self.search_query.clear();
            self.rebuild_visible_indices();
            cx.notify();
        }
    }

    pub fn force_sync(&mut self, cx: &mut Context<Self>) {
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
        let folder = self.selected_folder.clone();
        self.active_envelopes.retain(|e| e.id != uid);
        self.active_uid_set.remove(&uid);
        self.starred_envelopes.retain(|e| e.id != uid);
        let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
        self.unread_counts.insert(folder.clone(), unread);
        self.rebuild_visible_indices();
        self.selected_email_uid = self
            .visible_envelope_at(0)
            .map(|e| e.id.clone());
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
        let folder = self.selected_folder.clone();
        self.active_envelopes.retain(|e| e.id != uid);
        self.active_uid_set.remove(&uid);
        self.starred_envelopes.retain(|e| e.id != uid);
        let unread = self.active_envelopes.iter().filter(|e| !e.is_read).count();
        self.unread_counts.insert(folder.clone(), unread);
        self.rebuild_visible_indices();
        self.selected_email_uid = self
            .visible_envelope_at(0)
            .map(|e| e.id.clone());
        if !self.is_demo_mode {
            let _ = self.cmd_tx.send(BackendCommand::Delete { folder, uid });
        }
        self.status_message = "Deleted message".into();
        cx.notify();
    }

    pub fn open_compose(&mut self, cx: &mut Context<Self>) {
        self.compose = ComposeState {
            open: true,
            mode_title: "New Message".into(),
            to: String::new(),
            subject: String::new(),
            body: String::new(),
        };
        self.command_palette_open = false;
        self.active_input = ActiveInput::ComposeTo;
        cx.notify();
    }

    pub fn open_reply(&mut self, reply_all: bool, cx: &mut Context<Self>) {
        let Some(env) = self.selected_envelope().cloned() else {
            return;
        };
        let target = if !env.reply_to.is_empty() {
            env.reply_to.clone()
        } else {
            extract_email_address(&env.from)
        };
        let to = if reply_all && !env.cc.is_empty() {
            format!("{target}, {}", env.cc)
        } else {
            target
        };
        let subject = if env.subject.to_lowercase().starts_with("re:") {
            env.subject.clone()
        } else {
            format!("Re: {}", env.subject)
        };
        self.compose = ComposeState {
            open: true,
            mode_title: if reply_all {
                "Reply All".into()
            } else {
                "Reply".into()
            },
            to,
            subject,
            body: String::new(),
        };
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
        self.compose = ComposeState {
            open: true,
            mode_title: "Forward Message".into(),
            to: String::new(),
            subject,
            body: format!(
                "\n\n---------- Forwarded message ----------\nFrom: {}\nDate: {}\nSubject: {}\n\n{}",
                env.from, env.date, env.subject, original
            ),
        };
        self.active_input = ActiveInput::ComposeTo;
        cx.notify();
    }

    pub fn close_compose(&mut self, cx: &mut Context<Self>) {
        self.compose.open = false;
        if matches!(
            self.active_input,
            ActiveInput::ComposeTo | ActiveInput::ComposeSubject | ActiveInput::ComposeBody
        ) {
            self.active_input = ActiveInput::None;
        }
        cx.notify();
    }

    pub fn send_compose(&mut self, cx: &mut Context<Self>) {
        let to = self.compose.to.trim().to_string();
        if to.is_empty() {
            self.last_error = Some("Recipient (To) cannot be empty".into());
            cx.notify();
            return;
        }
        let from = self.config.account.email.clone();
        let subject = self.compose.subject.clone();
        let body = self.compose.body.clone();
        let _ = self.cmd_tx.send(BackendCommand::SendEmail {
            from,
            to,
            subject,
            body,
        });
        self.compose.open = false;
        self.active_input = ActiveInput::None;
        self.status_message = "Sending email…".into();
        cx.notify();
    }

    pub fn toggle_command_palette(&mut self, cx: &mut Context<Self>) {
        self.command_palette_open = !self.command_palette_open;
        if self.command_palette_open {
            self.command_palette_query.clear();
            self.command_palette_index = 0;
            self.active_input = ActiveInput::CommandPalette;
        } else if self.active_input == ActiveInput::CommandPalette {
            self.active_input = ActiveInput::None;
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
            self.auth_status = Some(
                "OAuth credentials not configured yet. Click \"Import Google OAuth JSON…\" to load your client_secret_*.json file."
                    .into(),
            );
            cx.notify();
            return;
        }

        match AuthService::start(&self.config) {
            Some(auth) => {
                self.last_error = None;
                self.auth_status = Some("Opening browser for Google sign-in…".into());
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
                    Some("No [oauth] section configured. Import your Google OAuth JSON above.".into());
            }
        }
        cx.notify();
    }

    pub fn sign_out_oauth(&mut self, cx: &mut Context<Self>) {
        let email = self.config.account.email.clone();
        std::thread::spawn(move || {
            crate::auth::token_store::clear_tokens(&email);
        });
        self.connected = false;
        self.auth_status = Some("Signed out — stored OAuth tokens cleared.".into());
        self.status_message = "Signed out".into();
        cx.notify();
    }

    pub fn open_config_file(&mut self, cx: &mut Context<Self>) {
        let path = Config::path();
        if let Err(e) = open::that(&path) {
            self.auth_status = Some(format!("Could not open {}: {e}", path.display()));
            cx.notify();
        }
    }

    pub fn handle_text_input(&mut self, text: &str, cx: &mut Context<Self>) {
        match self.active_input {
            ActiveInput::Search => {
                self.search_query.push_str(text);
                self.rebuild_visible_indices();
            }
            ActiveInput::CommandPalette => {
                self.command_palette_query.push_str(text);
                self.command_palette_index = 0;
            }
            ActiveInput::ComposeTo => self.compose.to.push_str(text),
            ActiveInput::ComposeSubject => self.compose.subject.push_str(text),
            ActiveInput::ComposeBody => self.compose.body.push_str(text),
            ActiveInput::None => return,
        }
        cx.notify();
    }

    pub fn handle_backspace(&mut self, cx: &mut Context<Self>) {
        match self.active_input {
            ActiveInput::Search => {
                self.search_query.pop();
                self.rebuild_visible_indices();
            }
            ActiveInput::CommandPalette => {
                self.command_palette_query.pop();
                self.command_palette_index = 0;
            }
            ActiveInput::ComposeTo => {
                self.compose.to.pop();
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

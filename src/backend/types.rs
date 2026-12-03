/// Flat version of an email envelope for the UI.
#[derive(Clone, Debug)]
pub struct EnvelopeSummary {
    pub id: String,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub reply_to: String,
    pub subject: String,
    pub date: String,
    pub raw_date: String,
    pub message_id: String,
    pub is_read: bool,
}

/// A draft email saved offline for later sending.
#[derive(Clone, Debug)]
pub struct Draft {
    pub from: String,
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// Actions queued locally when offline or waiting for sync.
#[derive(Clone, Debug)]
pub enum PendingAction {
    Move { uid: String, folder: String, target_folder: String },
    Delete { uid: String, folder: String },
    SendEmail(Draft),
}

/// Commands the UI sends to the backend worker thread.
pub enum BackendCommand {
    UpdateConfig(crate::config::Config),
    SwitchAccount {
        config: crate::config::Config,
        tokens: crate::auth::token_store::Tokens,
    },
    SignOut { email: String },
    Reconnect,
    ListFolders,
    ListEnvelopes { folder: String },
    LoadMoreEnvelopes { folder: String, page: usize },
    GetMessage { folder: String, uid: String },
    SendEmail {
        from: String,
        to: String,
        subject: String,
        body: String,
    },
    Archive { folder: String, uid: String },
    Delete { folder: String, uid: String },
    SetRead {
        folder: String,
        uid: String,
        is_read: bool,
    },
    SearchEmails {
        folder: String,
        query: String,
        search_server: bool,
    },
    ForceSync,
}

/// Events the backend sends back to the UI.
#[derive(Clone, Debug)]
pub enum BackendEvent {
    ConnectionReady,
    SignedOut,
    FoldersLoaded(Vec<String>),
    EnvelopesLoaded { folder: String, envelopes: Vec<EnvelopeSummary> },
    EnvelopesPageLoaded {
        folder: String,
        page: usize,
        envelopes: Vec<EnvelopeSummary>,
        has_more: bool,
    },
    MessageLoaded { folder: String, uid: String, body: String },
    SearchResults {
        query: String,
        results: Vec<(String, EnvelopeSummary)>,
        from_server: bool,
    },
    EmailSent,
    DraftQueued,
    /// Non-error status/progress update (e.g. "Connecting…").
    Status(String),
    Error(String),
}

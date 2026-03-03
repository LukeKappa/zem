/// Flat version of an email envelope for the UI.
#[derive(Clone, Debug)]
pub struct EnvelopeSummary {
    pub id: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub is_read: bool,
}

/// Commands the UI sends to the backend worker thread.
pub enum BackendCommand {
    Reconnect,
    ListFolders,
    ListEnvelopes { folder: String },
    GetMessage { folder: String, uid: String },
    SendEmail {
        from: String,
        to: String,
        subject: String,
        body: String,
    },
}

/// Events the backend sends back to the UI.
#[derive(Clone, Debug)]
pub enum BackendEvent {
    ConnectionReady,
    FoldersLoaded(Vec<String>),
    EnvelopesLoaded { folder: String, envelopes: Vec<EnvelopeSummary> },
    MessageLoaded { folder: String, uid: String, body: String },
    EmailSent,
    /// Non-error status/progress update (e.g. "Connecting…").
    Status(String),
    Error(String),
}

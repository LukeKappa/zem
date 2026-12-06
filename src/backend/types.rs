use serde::{Deserialize, Serialize};

/// All 12 Gmail Superstars (rotatable star/badge icons).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StarType {
    #[default]
    YellowStar,
    OrangeStar,
    RedStar,
    PurpleStar,
    BlueStar,
    GreenStar,
    RedBang,
    OrangeGuillemet,
    YellowBang,
    GreenCheck,
    BlueInfo,
    PurpleQuestion,
}

impl StarType {
    pub const ALL: [Self; 12] = [
        Self::YellowStar,
        Self::OrangeStar,
        Self::RedStar,
        Self::PurpleStar,
        Self::BlueStar,
        Self::GreenStar,
        Self::RedBang,
        Self::OrangeGuillemet,
        Self::YellowBang,
        Self::GreenCheck,
        Self::BlueInfo,
        Self::PurpleQuestion,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::YellowStar => "yellow-star",
            Self::OrangeStar => "orange-star",
            Self::RedStar => "red-star",
            Self::PurpleStar => "purple-star",
            Self::BlueStar => "blue-star",
            Self::GreenStar => "green-star",
            Self::RedBang => "red-bang",
            Self::OrangeGuillemet => "orange-guillemet",
            Self::YellowBang => "yellow-bang",
            Self::GreenCheck => "green-check",
            Self::BlueInfo => "blue-info",
            Self::PurpleQuestion => "purple-question",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        let low = s.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|t| t.slug() == low)
    }

    /// RGB hex color for rendering the Superstar badge.
    pub const fn color_hex(self) -> u32 {
        match self {
            Self::YellowStar | Self::YellowBang => 0xF4B400,
            Self::OrangeStar | Self::OrangeGuillemet => 0xFA903E,
            Self::RedStar | Self::RedBang => 0xEA4335,
            Self::PurpleStar | Self::PurpleQuestion => 0xA142F4,
            Self::BlueStar | Self::BlueInfo => 0x4285F4,
            Self::GreenStar | Self::GreenCheck => 0x34A853,
        }
    }

    /// Short glyph/label for non-star Superstar badges.
    pub const fn badge_text(self) -> Option<&'static str> {
        match self {
            Self::RedBang | Self::YellowBang => Some("!"),
            Self::OrangeGuillemet => Some("»"),
            Self::GreenCheck => Some("✓"),
            Self::BlueInfo => Some("i"),
            Self::PurpleQuestion => Some("?"),
            _ => None,
        }
    }

    /// Rotate through `enabled` star types (None -> enabled[0] -> ... -> None).
    pub fn next_in_cycle(current: Option<Self>, enabled: &[Self]) -> Option<Self> {
        let pool: &[Self] = if enabled.is_empty() {
            &[Self::YellowStar]
        } else {
            enabled
        };
        match current {
            None => Some(pool[0]),
            Some(cur) => match pool.iter().position(|&s| s == cur) {
                Some(idx) if idx + 1 < pool.len() => Some(pool[idx + 1]),
                _ => None,
            },
        }
    }
}

/// Gmail Default Inbox category tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InboxCategory {
    #[default]
    Primary,
    Social,
    Promotions,
    Updates,
    Forums,
}

impl InboxCategory {
    pub const ALL: [Self; 5] = [
        Self::Primary,
        Self::Social,
        Self::Promotions,
        Self::Updates,
        Self::Forums,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Primary => "Primary",
            Self::Social => "Social",
            Self::Promotions => "Promotions",
            Self::Updates => "Updates",
            Self::Forums => "Forums",
        }
    }

    pub const fn gmail_label_id(self) -> &'static str {
        match self {
            Self::Primary => "CATEGORY_PERSONAL",
            Self::Social => "CATEGORY_SOCIAL",
            Self::Promotions => "CATEGORY_PROMOTIONS",
            Self::Updates => "CATEGORY_UPDATES",
            Self::Forums => "CATEGORY_FORUMS",
        }
    }

    pub fn from_label_or_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "primary" | "personal" | "category_personal" => Some(Self::Primary),
            "social" | "category_social" => Some(Self::Social),
            "promotions" | "category_promotions" => Some(Self::Promotions),
            "updates" | "category_updates" => Some(Self::Updates),
            "forums" | "category_forums" => Some(Self::Forums),
            _ => None,
        }
    }
}

/// Six Gmail inbox layouts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InboxLayout {
    #[default]
    Default,
    ImportantFirst,
    UnreadFirst,
    StarredFirst,
    PriorityInbox,
    MultipleInboxes,
}

impl InboxLayout {
    pub const ALL: [Self; 6] = [
        Self::Default,
        Self::ImportantFirst,
        Self::UnreadFirst,
        Self::StarredFirst,
        Self::PriorityInbox,
        Self::MultipleInboxes,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default (Tabbed)",
            Self::ImportantFirst => "Important first",
            Self::UnreadFirst => "Unread first",
            Self::StarredFirst => "Starred first",
            Self::PriorityInbox => "Priority Inbox",
            Self::MultipleInboxes => "Multiple Inboxes",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayDensity {
    #[default]
    Default,
    Comfortable,
    Compact,
}

impl DisplayDensity {
    pub const ALL: [Self; 3] = [Self::Default, Self::Comfortable, Self::Compact];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Comfortable => "Comfortable",
            Self::Compact => "Compact",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadingPaneMode {
    #[default]
    Right,
    Bottom,
    None,
}

impl ReadingPaneMode {
    pub const ALL: [Self; 3] = [Self::Right, Self::Bottom, Self::None];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Right => "Right of inbox",
            Self::Bottom => "Below inbox",
            Self::None => "No split",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserLabel {
    pub id: String,
    pub name: String,
    pub bg_color: Option<String>,
    pub text_color: Option<String>,
    pub is_system: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailTemplate {
    pub id: i64,
    pub name: String,
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledEmail {
    pub id: i64,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub send_at_epoch: i64,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnoozedItem {
    pub folder: String,
    pub uid: String,
    pub wake_at_epoch: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalFilter {
    pub id: i64,
    pub query: String,
    pub add_label: Option<String>,
    pub archive: bool,
    pub mark_read: bool,
    pub star: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VacationSettings {
    pub enabled: bool,
    pub subject: String,
    pub body: String,
    pub restrict_to_contacts: bool,
    pub restrict_to_domain: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NudgeItem {
    pub uid: String,
    pub reason: String,
}

/// Flat version of an email envelope for the UI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub star_type: Option<StarType>,
    #[serde(default)]
    pub is_important: bool,
    #[serde(default)]
    pub is_muted: bool,
    #[serde(default)]
    pub has_attachment: bool,
    #[serde(default)]
    pub size_bytes: usize,
    #[serde(default)]
    pub category: InboxCategory,
    #[serde(default)]
    pub snooze_until: Option<i64>,
    #[serde(default)]
    pub snippet: String,
}

/// A draft email saved offline for later sending.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

/// Saved compose draft persisted locally in SQLite.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposeDraft {
    pub id: i64,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub plain_text: bool,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    #[serde(default)]
    pub attachments: Vec<String>,
    pub updated_at_epoch: i64,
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
    DownloadAttachment {
        folder: String,
        uid: String,
        attachment_index: usize,
        filename: String,
        open_after_save: bool,
    },
    SendEmail {
        from: String,
        to: String,
        subject: String,
        body: String,
    },
    SendRichEmail {
        from: String,
        to: String,
        cc: String,
        bcc: String,
        subject: String,
        text_body: String,
        html_body: Option<String>,
        in_reply_to: Option<String>,
        references: Option<String>,
        attachments: Vec<String>,
    },
    Archive { folder: String, uid: String },
    MoveEmail {
        folder: String,
        uid: String,
        target_folder: String,
    },
    Delete { folder: String, uid: String },
    PermanentDelete { folder: String, uid: String },
    ReportSpam { folder: String, uid: String },
    EmptyFolder { folder: String },
    SetRead {
        folder: String,
        uid: String,
        is_read: bool,
    },
    Snooze {
        folder: String,
        uid: String,
        wake_at_epoch: i64,
    },
    Unsnooze { folder: String, uid: String },
    SetMute {
        folder: String,
        uid: String,
        muted: bool,
    },
    SetImportant {
        folder: String,
        uid: String,
        important: bool,
    },
    SetStarType {
        folder: String,
        uid: String,
        star: Option<StarType>,
    },
    ModifyLabels {
        folder: String,
        uid: String,
        add: Vec<String>,
        remove: Vec<String>,
    },
    CreateLabel {
        name: String,
        bg_color: Option<String>,
        text_color: Option<String>,
    },
    DeleteLabel { id: String },
    ScheduleSend(ScheduledEmail),
    CancelScheduledSend { id: i64 },
    SaveTemplate {
        name: String,
        subject: String,
        body: String,
    },
    DeleteTemplate { id: i64 },
    SaveFilter(LocalFilter),
    DeleteFilter { id: i64 },
    SaveComposeDraft(ComposeDraft),
    DeleteComposeDraft { id: i64 },
    UpdateVacation(VacationSettings),
    GetRawSource { folder: String, uid: String },
    ImportEml { raw_rfc5322: Vec<u8> },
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
    LabelsLoaded(Vec<UserLabel>),
    EnvelopesLoaded { folder: String, envelopes: Vec<EnvelopeSummary> },
    EnvelopesPageLoaded {
        folder: String,
        page: usize,
        envelopes: Vec<EnvelopeSummary>,
        has_more: bool,
    },
    MessageLoaded { folder: String, uid: String, body: String },
    RawSourceLoaded { folder: String, uid: String, raw: String },
    AttachmentSaved {
        filename: String,
        path: String,
        opened: bool,
    },
    SnoozedLoaded(Vec<SnoozedItem>),
    SnoozeWoken { folder: String, uid: String },
    ScheduledLoaded(Vec<ScheduledEmail>),
    TemplatesLoaded(Vec<EmailTemplate>),
    ComposeDraftsLoaded(Vec<ComposeDraft>),
    FiltersLoaded(Vec<LocalFilter>),
    VacationLoaded(VacationSettings),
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

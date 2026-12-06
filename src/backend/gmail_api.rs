//! Gmail REST API v1 client, quota rate limiter, RFC 5322 builder, and email standards parsers.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

pub const GMAIL_API_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
pub const GMAIL_UPLOAD_BASE: &str = "https://gmail.googleapis.com/upload/gmail/v1/users/me";

/// Default per-user Gmail API quota budget (6,000 quota units / minute).
pub const DEFAULT_QUOTA_UNITS_PER_MINUTE: u32 = 6_000;

/// Endpoint quota costs per Google's Gmail API documentation.
pub mod quota_cost {
    pub const PROFILE: u32 = 1;
    pub const LABELS_READ: u32 = 1;
    pub const LABELS_WRITE: u32 = 5;
    pub const MESSAGES_LIST: u32 = 5;
    pub const MESSAGES_GET: u32 = 5;
    pub const MESSAGES_MODIFY: u32 = 5;
    pub const MESSAGES_BATCH_MODIFY: u32 = 50;
    pub const MESSAGES_DELETE: u32 = 10;
    pub const MESSAGES_BATCH_DELETE: u32 = 50;
    pub const MESSAGES_SEND: u32 = 100;
    pub const MESSAGES_IMPORT: u32 = 25;
    pub const THREADS_LIST: u32 = 10;
    pub const THREADS_GET: u32 = 10;
    pub const HISTORY_LIST: u32 = 2;
    pub const DRAFTS_WRITE: u32 = 10;
    pub const DRAFTS_SEND: u32 = 100;
    pub const SETTINGS: u32 = 5;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GmailApiError {
    Unauthorized(String),
    AdminPolicyEnforced(String),
    HistoryExpired,
    RateLimited { retry_after_secs: u64, message: String },
    NotFound(String),
    Http { status: u16, message: String },
    Transport(String),
    Parse(String),
}

impl std::fmt::Display for GmailApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized(m) => write!(f, "Gmail API unauthorized: {m}"),
            Self::AdminPolicyEnforced(m) => {
                write!(f, "Google Workspace admin policy blocks third-party access: {m}")
            }
            Self::HistoryExpired => write!(f, "Gmail historyId expired (404); full sync required"),
            Self::RateLimited {
                retry_after_secs,
                message,
            } => write!(f, "Gmail API rate limited (retry after {retry_after_secs}s): {message}"),
            Self::NotFound(m) => write!(f, "Not found: {m}"),
            Self::Http { status, message } => write!(f, "Gmail API HTTP {status}: {message}"),
            Self::Transport(m) => write!(f, "Gmail API transport error: {m}"),
            Self::Parse(m) => write!(f, "Gmail API parse error: {m}"),
        }
    }
}

impl std::error::Error for GmailApiError {}

impl GmailApiError {
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. }
                | Self::Http {
                    status: 500 | 502 | 503 | 504,
                    ..
                }
                | Self::Transport(_)
        )
    }

    pub fn classify_oauth_error(err_body: &str) -> Self {
        let lower = err_body.to_ascii_lowercase();
        if lower.contains("admin_policy_enforced") {
            Self::AdminPolicyEnforced(err_body.to_string())
        } else if lower.contains("invalid_grant") || lower.contains("unauthorized") {
            Self::Unauthorized(err_body.to_string())
        } else {
            Self::Http {
                status: 400,
                message: err_body.to_string(),
            }
        }
    }
}

/// Client-side token-bucket rate limiter enforcing Gmail's per-user quota units/minute.
#[derive(Clone)]
pub struct QuotaLimiter {
    inner: Arc<Mutex<QuotaBucket>>,
}

struct QuotaBucket {
    capacity: f64,
    tokens: f64,
    refill_per_sec: f64,
    last_refill: Instant,
}

impl QuotaLimiter {
    pub fn new(units_per_minute: u32) -> Self {
        let cap = (units_per_minute.max(1)) as f64;
        Self {
            inner: Arc::new(Mutex::new(QuotaBucket {
                capacity: cap,
                tokens: cap,
                refill_per_sec: cap / 60.0,
                last_refill: Instant::now(),
            })),
        }
    }

    /// Synchronous non-blocking try-acquire (useful for unit tests and burst checks).
    pub async fn try_acquire(&self, cost: u32) -> bool {
        let mut bucket = self.inner.lock().await;
        Self::refill(&mut bucket);
        let needed = cost as f64;
        if bucket.tokens >= needed {
            bucket.tokens -= needed;
            true
        } else {
            false
        }
    }

    /// Remaining quota tokens currently available.
    pub async fn available_tokens(&self) -> f64 {
        let mut bucket = self.inner.lock().await;
        Self::refill(&mut bucket);
        bucket.tokens
    }

    /// Wait until `cost` quota units are available and consume them.
    pub async fn acquire(&self, cost: u32) {
        let needed = (cost as f64).min(DEFAULT_QUOTA_UNITS_PER_MINUTE as f64);
        loop {
            let wait_dur = {
                let mut bucket = self.inner.lock().await;
                Self::refill(&mut bucket);
                if bucket.tokens >= needed {
                    bucket.tokens -= needed;
                    return;
                }
                let deficit = needed - bucket.tokens;
                Duration::from_secs_f64((deficit / bucket.refill_per_sec).max(0.01))
            };
            tokio::time::sleep(wait_dur).await;
        }
    }

    fn refill(bucket: &mut QuotaBucket) {
        let now = Instant::now();
        let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
        if elapsed > 0.0 {
            bucket.tokens = (bucket.tokens + elapsed * bucket.refill_per_sec).min(bucket.capacity);
            bucket.last_refill = now;
        }
    }
}

impl Default for QuotaLimiter {
    fn default() -> Self {
        Self::new(DEFAULT_QUOTA_UNITS_PER_MINUTE)
    }
}

// ── REST API DTOs ──────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailProfile {
    pub email_address: String,
    #[serde(default)]
    pub messages_total: u64,
    #[serde(default)]
    pub threads_total: u64,
    #[serde(default)]
    pub history_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailLabelColor {
    #[serde(default)]
    pub text_color: Option<String>,
    #[serde(default)]
    pub background_color: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailLabel {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", default)]
    pub label_type: Option<String>,
    #[serde(default)]
    pub message_list_visibility: Option<String>,
    #[serde(default)]
    pub label_list_visibility: Option<String>,
    #[serde(default)]
    pub messages_total: Option<u32>,
    #[serde(default)]
    pub messages_unread: Option<u32>,
    #[serde(default)]
    pub color: Option<GmailLabelColor>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailListLabelsResponse {
    #[serde(default)]
    pub labels: Vec<GmailLabel>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailMessageRef {
    pub id: String,
    #[serde(default)]
    pub thread_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailListMessagesResponse {
    #[serde(default)]
    pub messages: Vec<GmailMessageRef>,
    #[serde(default)]
    pub next_page_token: Option<String>,
    #[serde(default)]
    pub result_size_estimate: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailHeader {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailMessagePartBody {
    #[serde(default)]
    pub attachment_id: Option<String>,
    #[serde(default)]
    pub size: Option<usize>,
    #[serde(default)]
    pub data: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailMessagePart {
    #[serde(default)]
    pub part_id: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub headers: Vec<GmailHeader>,
    #[serde(default)]
    pub body: Option<GmailMessagePartBody>,
    #[serde(default)]
    pub parts: Vec<GmailMessagePart>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailMessage {
    pub id: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub label_ids: Vec<String>,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub history_id: Option<String>,
    #[serde(default)]
    pub internal_date: Option<String>,
    #[serde(default)]
    pub size_estimate: Option<usize>,
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub payload: Option<GmailMessagePart>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailThread {
    pub id: String,
    #[serde(default)]
    pub history_id: Option<String>,
    #[serde(default)]
    pub messages: Vec<GmailMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailDraft {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub message: Option<GmailMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryMessageRecord {
    pub message: GmailMessage,
    #[serde(default)]
    pub label_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub id: String,
    #[serde(default)]
    pub messages_added: Vec<HistoryMessageRecord>,
    #[serde(default)]
    pub messages_deleted: Vec<HistoryMessageRecord>,
    #[serde(default)]
    pub labels_added: Vec<HistoryMessageRecord>,
    #[serde(default)]
    pub labels_removed: Vec<HistoryMessageRecord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    #[serde(default)]
    pub history: Vec<HistoryRecord>,
    #[serde(default)]
    pub next_page_token: Option<String>,
    #[serde(default)]
    pub history_id: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailVacationSettings {
    #[serde(default)]
    pub enable_auto_reply: bool,
    #[serde(default)]
    pub response_subject: Option<String>,
    #[serde(default)]
    pub response_body_plain_text: Option<String>,
    #[serde(default)]
    pub response_body_html: Option<String>,
    #[serde(default)]
    pub restrict_to_contacts: Option<bool>,
    #[serde(default)]
    pub restrict_to_domain: Option<bool>,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub end_time: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailFilterCriteria {
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub negated_query: Option<String>,
    #[serde(default)]
    pub has_attachment: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailFilterAction {
    #[serde(default)]
    pub add_label_ids: Vec<String>,
    #[serde(default)]
    pub remove_label_ids: Vec<String>,
    #[serde(default)]
    pub forward: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailFilter {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub criteria: GmailFilterCriteria,
    #[serde(default)]
    pub action: GmailFilterAction,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailSendAs {
    pub send_as_email: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub reply_to_address: Option<String>,
    #[serde(default)]
    pub signature: Option<String>,
    #[serde(default)]
    pub is_default: Option<bool>,
    #[serde(default)]
    pub treat_as_alias: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailForwardingAddress {
    pub forwarding_email: String,
    #[serde(default)]
    pub verification_status: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailAutoForwarding {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub email_address: Option<String>,
    #[serde(default)]
    pub disposition: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailDelegate {
    pub delegate_email: String,
    #[serde(default)]
    pub verification_status: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailImapSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub auto_expunge: Option<bool>,
    #[serde(default)]
    pub expunge_behavior: Option<String>,
    #[serde(default)]
    pub max_folder_size: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmailSmimeInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub issuer_cn: Option<String>,
    #[serde(default)]
    pub is_default: Option<bool>,
    #[serde(default)]
    pub expiration: Option<String>,
}

// ── Gmail REST API v1 Client ───────────────────────────────────────────────

#[derive(Clone)]
pub struct GmailApiClient {
    http: reqwest::Client,
    access_token: String,
    base_url: String,
    limiter: QuotaLimiter,
}

impl GmailApiClient {
    pub fn new(access_token: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            access_token: access_token.into(),
            base_url: GMAIL_API_BASE.to_string(),
            limiter: QuotaLimiter::default(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn set_access_token(&mut self, token: impl Into<String>) {
        self.access_token = token.into();
    }

    async fn send_json<T: serde::de::DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<serde_json::Value>,
        cost: u32,
    ) -> Result<T, GmailApiError> {
        let url = format!("{}{}", self.base_url, path);
        let mut backoff = Duration::from_millis(250);
        for attempt in 0..3 {
            self.limiter.acquire(cost).await;
            let mut req = self
                .http
                .request(method.clone(), &url)
                .bearer_auth(&self.access_token);
            if !query.is_empty() {
                req = req.query(query);
            }
            if let Some(ref payload) = body {
                req = req.json(payload);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| GmailApiError::Transport(e.to_string()))?;
            let status = resp.status().as_u16();
            if status == 200 || status == 201 {
                return resp
                    .json::<T>()
                    .await
                    .map_err(|e| GmailApiError::Parse(e.to_string()));
            }
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(2);
            let text = resp.text().await.unwrap_or_default();
            let err = match status {
                401 => GmailApiError::Unauthorized(text),
                403 if text.to_ascii_lowercase().contains("admin_policy_enforced") => {
                    GmailApiError::AdminPolicyEnforced(text)
                }
                404 if path.starts_with("/history") => GmailApiError::HistoryExpired,
                404 => GmailApiError::NotFound(text),
                429 => GmailApiError::RateLimited {
                    retry_after_secs: retry_after,
                    message: text,
                },
                _ => GmailApiError::Http {
                    status,
                    message: text,
                },
            };
            if attempt < 2 && err.is_retryable() {
                let wait = if let GmailApiError::RateLimited {
                    retry_after_secs, ..
                } = err
                {
                    Duration::from_secs(retry_after_secs.min(10))
                } else {
                    backoff
                };
                tokio::time::sleep(wait).await;
                backoff *= 2;
                continue;
            }
            return Err(err);
        }
        Err(GmailApiError::Transport("Exhausted retries".into()))
    }

    async fn send_empty(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
        cost: u32,
    ) -> Result<(), GmailApiError> {
        self.limiter.acquire(cost).await;
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.http.request(method, &url).bearer_auth(&self.access_token);
        if let Some(payload) = body {
            req = req.json(&payload);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| GmailApiError::Transport(e.to_string()))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let text = resp.text().await.unwrap_or_default();
        Err(match status {
            401 => GmailApiError::Unauthorized(text),
            404 => GmailApiError::NotFound(text),
            429 => GmailApiError::RateLimited {
                retry_after_secs: 2,
                message: text,
            },
            _ => GmailApiError::Http {
                status,
                message: text,
            },
        })
    }

    // ── Profile & Labels ───────────────────────────────────────────

    pub async fn get_profile(&self) -> Result<GmailProfile, GmailApiError> {
        self.send_json(
            reqwest::Method::GET,
            "/profile",
            &[],
            None,
            quota_cost::PROFILE,
        )
        .await
    }

    pub async fn list_labels(&self) -> Result<Vec<GmailLabel>, GmailApiError> {
        let resp: GmailListLabelsResponse = self
            .send_json(
                reqwest::Method::GET,
                "/labels",
                &[],
                None,
                quota_cost::LABELS_READ,
            )
            .await?;
        Ok(resp.labels)
    }

    pub async fn create_label(
        &self,
        name: &str,
        bg_color: Option<&str>,
        text_color: Option<&str>,
    ) -> Result<GmailLabel, GmailApiError> {
        let mut body = serde_json::json!({
            "name": name,
            "labelListVisibility": "labelShow",
            "messageListVisibility": "show",
        });
        if bg_color.is_some() || text_color.is_some() {
            body["color"] = serde_json::json!({
                "backgroundColor": bg_color.unwrap_or("#4a86e8"),
                "textColor": text_color.unwrap_or("#ffffff"),
            });
        }
        self.send_json(
            reqwest::Method::POST,
            "/labels",
            &[],
            Some(body),
            quota_cost::LABELS_WRITE,
        )
        .await
    }

    pub async fn update_label(
        &self,
        label_id: &str,
        name: &str,
        bg_color: Option<&str>,
        text_color: Option<&str>,
    ) -> Result<GmailLabel, GmailApiError> {
        let mut body = serde_json::json!({ "name": name });
        if bg_color.is_some() || text_color.is_some() {
            body["color"] = serde_json::json!({
                "backgroundColor": bg_color.unwrap_or("#4a86e8"),
                "textColor": text_color.unwrap_or("#ffffff"),
            });
        }
        self.send_json(
            reqwest::Method::PATCH,
            &format!("/labels/{label_id}"),
            &[],
            Some(body),
            quota_cost::LABELS_WRITE,
        )
        .await
    }

    pub async fn delete_label(&self, label_id: &str) -> Result<(), GmailApiError> {
        self.send_empty(
            reqwest::Method::DELETE,
            &format!("/labels/{label_id}"),
            None,
            quota_cost::LABELS_WRITE,
        )
        .await
    }

    // ── Messages & Attachments ─────────────────────────────────────

    pub async fn list_messages(
        &self,
        q: Option<&str>,
        label_ids: &[&str],
        max_results: u32,
        page_token: Option<&str>,
    ) -> Result<GmailListMessagesResponse, GmailApiError> {
        let mut query = vec![("maxResults", max_results.to_string())];
        if let Some(q) = q.filter(|s| !s.trim().is_empty()) {
            query.push(("q", q.to_string()));
        }
        for lid in label_ids {
            query.push(("labelIds", (*lid).to_string()));
        }
        if let Some(tok) = page_token {
            query.push(("pageToken", tok.to_string()));
        }
        self.send_json(
            reqwest::Method::GET,
            "/messages",
            &query,
            None,
            quota_cost::MESSAGES_LIST,
        )
        .await
    }

    pub async fn get_message(
        &self,
        id: &str,
        format: &str,
    ) -> Result<GmailMessage, GmailApiError> {
        self.send_json(
            reqwest::Method::GET,
            &format!("/messages/{id}"),
            &[("format", format.to_string())],
            None,
            quota_cost::MESSAGES_GET,
        )
        .await
    }

    pub async fn modify_message(
        &self,
        id: &str,
        add_labels: &[&str],
        remove_labels: &[&str],
    ) -> Result<GmailMessage, GmailApiError> {
        let body = serde_json::json!({
            "addLabelIds": add_labels,
            "removeLabelIds": remove_labels,
        });
        self.send_json(
            reqwest::Method::POST,
            &format!("/messages/{id}/modify"),
            &[],
            Some(body),
            quota_cost::MESSAGES_MODIFY,
        )
        .await
    }

    pub async fn batch_modify(
        &self,
        ids: &[String],
        add_labels: &[&str],
        remove_labels: &[&str],
    ) -> Result<(), GmailApiError> {
        if ids.is_empty() {
            return Ok(());
        }
        let body = serde_json::json!({
            "ids": ids,
            "addLabelIds": add_labels,
            "removeLabelIds": remove_labels,
        });
        self.send_empty(
            reqwest::Method::POST,
            "/messages/batchModify",
            Some(body),
            quota_cost::MESSAGES_BATCH_MODIFY,
        )
        .await
    }

    pub async fn trash_message(&self, id: &str) -> Result<GmailMessage, GmailApiError> {
        self.send_json(
            reqwest::Method::POST,
            &format!("/messages/{id}/trash"),
            &[],
            None,
            quota_cost::MESSAGES_MODIFY,
        )
        .await
    }

    pub async fn untrash_message(&self, id: &str) -> Result<GmailMessage, GmailApiError> {
        self.send_json(
            reqwest::Method::POST,
            &format!("/messages/{id}/untrash"),
            &[],
            None,
            quota_cost::MESSAGES_MODIFY,
        )
        .await
    }

    pub async fn delete_message(&self, id: &str) -> Result<(), GmailApiError> {
        self.send_empty(
            reqwest::Method::DELETE,
            &format!("/messages/{id}"),
            None,
            quota_cost::MESSAGES_DELETE,
        )
        .await
    }

    pub async fn batch_delete(&self, ids: &[String]) -> Result<(), GmailApiError> {
        if ids.is_empty() {
            return Ok(());
        }
        let body = serde_json::json!({ "ids": ids });
        self.send_empty(
            reqwest::Method::POST,
            "/messages/batchDelete",
            Some(body),
            quota_cost::MESSAGES_BATCH_DELETE,
        )
        .await
    }

    pub async fn send_raw_message(
        &self,
        raw_rfc5322: &[u8],
        thread_id: Option<&str>,
    ) -> Result<GmailMessage, GmailApiError> {
        let mut body = serde_json::json!({
            "raw": encode_base64url(raw_rfc5322),
        });
        if let Some(tid) = thread_id.filter(|s| !s.is_empty()) {
            body["threadId"] = serde_json::json!(tid);
        }
        self.send_json(
            reqwest::Method::POST,
            "/messages/send",
            &[],
            Some(body),
            quota_cost::MESSAGES_SEND,
        )
        .await
    }

    pub async fn get_attachment(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, GmailApiError> {
        let body: GmailMessagePartBody = self
            .send_json(
                reqwest::Method::GET,
                &format!("/messages/{message_id}/attachments/{attachment_id}"),
                &[],
                None,
                quota_cost::MESSAGES_GET,
            )
            .await?;
        let raw_b64 = body.data.unwrap_or_default();
        decode_base64url(&raw_b64).map_err(GmailApiError::Parse)
    }

    pub async fn import_message(&self, raw_rfc5322: &[u8]) -> Result<GmailMessage, GmailApiError> {
        let body = serde_json::json!({ "raw": encode_base64url(raw_rfc5322) });
        self.send_json(
            reqwest::Method::POST,
            "/messages/import",
            &[],
            Some(body),
            quota_cost::MESSAGES_IMPORT,
        )
        .await
    }

    pub async fn insert_message(&self, raw_rfc5322: &[u8]) -> Result<GmailMessage, GmailApiError> {
        let body = serde_json::json!({ "raw": encode_base64url(raw_rfc5322) });
        self.send_json(
            reqwest::Method::POST,
            "/messages",
            &[],
            Some(body),
            quota_cost::MESSAGES_IMPORT,
        )
        .await
    }

    // ── Threads, Drafts & History ──────────────────────────────────

    pub async fn get_thread(&self, id: &str) -> Result<GmailThread, GmailApiError> {
        self.send_json(
            reqwest::Method::GET,
            &format!("/threads/{id}"),
            &[("format", "metadata".to_string())],
            None,
            quota_cost::THREADS_GET,
        )
        .await
    }

    pub async fn modify_thread(
        &self,
        id: &str,
        add_labels: &[&str],
        remove_labels: &[&str],
    ) -> Result<GmailThread, GmailApiError> {
        let body = serde_json::json!({
            "addLabelIds": add_labels,
            "removeLabelIds": remove_labels,
        });
        self.send_json(
            reqwest::Method::POST,
            &format!("/threads/{id}/modify"),
            &[],
            Some(body),
            quota_cost::MESSAGES_MODIFY,
        )
        .await
    }

    pub async fn trash_thread(&self, id: &str) -> Result<GmailThread, GmailApiError> {
        self.send_json(
            reqwest::Method::POST,
            &format!("/threads/{id}/trash"),
            &[],
            None,
            quota_cost::MESSAGES_MODIFY,
        )
        .await
    }

    pub async fn untrash_thread(&self, id: &str) -> Result<GmailThread, GmailApiError> {
        self.send_json(
            reqwest::Method::POST,
            &format!("/threads/{id}/untrash"),
            &[],
            None,
            quota_cost::MESSAGES_MODIFY,
        )
        .await
    }

    pub async fn create_draft(&self, raw_rfc5322: &[u8]) -> Result<GmailDraft, GmailApiError> {
        let body = serde_json::json!({
            "message": { "raw": encode_base64url(raw_rfc5322) }
        });
        self.send_json(
            reqwest::Method::POST,
            "/drafts",
            &[],
            Some(body),
            quota_cost::DRAFTS_WRITE,
        )
        .await
    }

    pub async fn update_draft(
        &self,
        draft_id: &str,
        raw_rfc5322: &[u8],
    ) -> Result<GmailDraft, GmailApiError> {
        let body = serde_json::json!({
            "message": { "raw": encode_base64url(raw_rfc5322) }
        });
        self.send_json(
            reqwest::Method::PUT,
            &format!("/drafts/{draft_id}"),
            &[],
            Some(body),
            quota_cost::DRAFTS_WRITE,
        )
        .await
    }

    pub async fn delete_draft(&self, draft_id: &str) -> Result<(), GmailApiError> {
        self.send_empty(
            reqwest::Method::DELETE,
            &format!("/drafts/{draft_id}"),
            None,
            quota_cost::DRAFTS_WRITE,
        )
        .await
    }

    pub async fn send_draft(&self, draft_id: &str) -> Result<GmailMessage, GmailApiError> {
        let body = serde_json::json!({ "id": draft_id });
        self.send_json(
            reqwest::Method::POST,
            "/drafts/send",
            &[],
            Some(body),
            quota_cost::DRAFTS_SEND,
        )
        .await
    }

    pub async fn list_history(
        &self,
        start_history_id: &str,
        page_token: Option<&str>,
    ) -> Result<HistoryPage, GmailApiError> {
        let mut query = vec![("startHistoryId", start_history_id.to_string())];
        if let Some(tok) = page_token {
            query.push(("pageToken", tok.to_string()));
        }
        self.send_json(
            reqwest::Method::GET,
            "/history",
            &query,
            None,
            quota_cost::HISTORY_LIST,
        )
        .await
    }

    // ── Settings (Vacation, Filters, Send-As, Forwarding, Delegates, S/MIME) ──

    pub async fn get_vacation(&self) -> Result<GmailVacationSettings, GmailApiError> {
        self.send_json(
            reqwest::Method::GET,
            "/settings/vacation",
            &[],
            None,
            quota_cost::SETTINGS,
        )
        .await
    }

    pub async fn update_vacation(
        &self,
        settings: &GmailVacationSettings,
    ) -> Result<GmailVacationSettings, GmailApiError> {
        let body = serde_json::to_value(settings).map_err(|e| GmailApiError::Parse(e.to_string()))?;
        self.send_json(
            reqwest::Method::PUT,
            "/settings/vacation",
            &[],
            Some(body),
            quota_cost::SETTINGS,
        )
        .await
    }

    pub async fn list_filters(&self) -> Result<Vec<GmailFilter>, GmailApiError> {
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            filter: Vec<GmailFilter>,
        }
        let r: Resp = self
            .send_json(
                reqwest::Method::GET,
                "/settings/filters",
                &[],
                None,
                quota_cost::SETTINGS,
            )
            .await?;
        Ok(r.filter)
    }

    pub async fn create_filter(&self, filter: &GmailFilter) -> Result<GmailFilter, GmailApiError> {
        let body = serde_json::to_value(filter).map_err(|e| GmailApiError::Parse(e.to_string()))?;
        self.send_json(
            reqwest::Method::POST,
            "/settings/filters",
            &[],
            Some(body),
            quota_cost::SETTINGS,
        )
        .await
    }

    pub async fn delete_filter(&self, id: &str) -> Result<(), GmailApiError> {
        self.send_empty(
            reqwest::Method::DELETE,
            &format!("/settings/filters/{id}"),
            None,
            quota_cost::SETTINGS,
        )
        .await
    }

    pub async fn list_send_as(&self) -> Result<Vec<GmailSendAs>, GmailApiError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Resp {
            #[serde(default)]
            send_as: Vec<GmailSendAs>,
        }
        let r: Resp = self
            .send_json(
                reqwest::Method::GET,
                "/settings/sendAs",
                &[],
                None,
                quota_cost::SETTINGS,
            )
            .await?;
        Ok(r.send_as)
    }

    pub async fn update_send_as_signature(
        &self,
        send_as_email: &str,
        signature: &str,
    ) -> Result<GmailSendAs, GmailApiError> {
        self.send_json(
            reqwest::Method::PATCH,
            &format!("/settings/sendAs/{send_as_email}"),
            &[],
            Some(serde_json::json!({ "signature": signature })),
            quota_cost::SETTINGS,
        )
        .await
    }

    pub async fn list_forwarding_addresses(&self) -> Result<Vec<GmailForwardingAddress>, GmailApiError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Resp {
            #[serde(default)]
            forwarding_addresses: Vec<GmailForwardingAddress>,
        }
        let r: Resp = self
            .send_json(
                reqwest::Method::GET,
                "/settings/forwardingAddresses",
                &[],
                None,
                quota_cost::SETTINGS,
            )
            .await?;
        Ok(r.forwarding_addresses)
    }

    pub async fn get_auto_forwarding(&self) -> Result<GmailAutoForwarding, GmailApiError> {
        self.send_json(
            reqwest::Method::GET,
            "/settings/autoForwarding",
            &[],
            None,
            quota_cost::SETTINGS,
        )
        .await
    }

    pub async fn list_delegates(&self) -> Result<Vec<GmailDelegate>, GmailApiError> {
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            delegates: Vec<GmailDelegate>,
        }
        let r: Resp = self
            .send_json(
                reqwest::Method::GET,
                "/settings/delegates",
                &[],
                None,
                quota_cost::SETTINGS,
            )
            .await?;
        Ok(r.delegates)
    }

    pub async fn get_imap_settings(&self) -> Result<GmailImapSettings, GmailApiError> {
        self.send_json(
            reqwest::Method::GET,
            "/settings/imap",
            &[],
            None,
            quota_cost::SETTINGS,
        )
        .await
    }

    pub async fn list_smime_info(&self, send_as_email: &str) -> Result<Vec<GmailSmimeInfo>, GmailApiError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Resp {
            #[serde(default)]
            smime_info: Vec<GmailSmimeInfo>,
        }
        let r: Resp = self
            .send_json(
                reqwest::Method::GET,
                &format!("/settings/sendAs/{send_as_email}/smimeInfo"),
                &[],
                None,
                quota_cost::SETTINGS,
            )
            .await?;
        Ok(r.smime_info)
    }
}

// ── Base64URL & RFC 5322 Message Builder ───────────────────────────────────

pub fn encode_base64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode_base64url(input: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(&cleaned)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(&cleaned))
        .map_err(|e| format!("base64url decode error: {e}"))
}

#[derive(Clone, Debug, Default)]
pub struct ComposeAttachment {
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct ComposePayload {
    pub from: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub text_body: String,
    pub html_body: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub attachments: Vec<ComposeAttachment>,
}

/// Build an RFC 5322 compliant MIME message with strict threading headers,
/// `multipart/alternative` (plain + HTML), and optional `multipart/mixed` attachments.
pub fn build_rfc5322_message(p: &ComposePayload) -> String {
    let mut out = String::new();
    let san = |s: &str| s.replace(['\r', '\n'], " ");

    if !p.from.trim().is_empty() {
        out.push_str(&format!("From: {}\r\n", san(p.from.trim())));
    }
    if !p.to.trim().is_empty() {
        out.push_str(&format!("To: {}\r\n", san(p.to.trim())));
    }
    if !p.cc.trim().is_empty() {
        out.push_str(&format!("Cc: {}\r\n", san(p.cc.trim())));
    }
    if !p.bcc.trim().is_empty() {
        out.push_str(&format!("Bcc: {}\r\n", san(p.bcc.trim())));
    }
    out.push_str(&format!("Subject: {}\r\n", san(p.subject.trim())));
    if let Some(ref irt) = p.in_reply_to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("In-Reply-To: {}\r\n", san(irt)));
    }
    if let Some(ref refs) = p.references.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("References: {}\r\n", san(refs)));
    }
    out.push_str("MIME-Version: 1.0\r\n");

    let build_alt = |buf: &mut String| {
        if let Some(ref html) = p.html_body {
            let alt_boundary = "----=_ZemAlt_9f3a7b2c";
            buf.push_str(&format!(
                "Content-Type: multipart/alternative; boundary=\"{alt_boundary}\"\r\n\r\n"
            ));
            buf.push_str(&format!(
                "--{alt_boundary}\r\nContent-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{}\r\n",
                p.text_body
            ));
            buf.push_str(&format!(
                "--{alt_boundary}\r\nContent-Type: text/html; charset=\"utf-8\"\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{html}\r\n"
            ));
            buf.push_str(&format!("--{alt_boundary}--\r\n"));
        } else {
            buf.push_str("Content-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: 8bit\r\n\r\n");
            buf.push_str(&p.text_body);
            if !p.text_body.ends_with('\n') {
                buf.push_str("\r\n");
            }
        }
    };

    if p.attachments.is_empty() {
        build_alt(&mut out);
    } else {
        let mix_boundary = "----=_ZemMix_4d8e1a5f";
        out.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=\"{mix_boundary}\"\r\n\r\n"
        ));
        out.push_str(&format!("--{mix_boundary}\r\n"));
        build_alt(&mut out);
        for att in &p.attachments {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&att.bytes);
            let mime = if att.mime.trim().is_empty() {
                "application/octet-stream"
            } else {
                att.mime.trim()
            };
            let fname = san(&att.filename).replace('"', "_");
            out.push_str(&format!(
                "--{mix_boundary}\r\nContent-Type: {mime}; name=\"{fname}\"\r\nContent-Disposition: attachment; filename=\"{fname}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{b64}\r\n"
            ));
        }
        out.push_str(&format!("--{mix_boundary}--\r\n"));
    }

    out
}

// ── Standards Parsers (Authentication-Results, List-Unsubscribe, ICS) ──────

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthResultsSummary {
    pub spf: Option<String>,
    pub dkim: Option<String>,
    pub dmarc: Option<String>,
    #[serde(default)]
    pub raw: String,
}

impl AuthResultsSummary {
    pub fn is_verified(&self) -> bool {
        self.spf.as_deref() == Some("pass")
            || self.dkim.as_deref() == Some("pass")
            || self.dmarc.as_deref() == Some("pass")
    }
}

pub fn parse_authentication_results(header: &str) -> AuthResultsSummary {
    let lower = header.to_ascii_lowercase();
    let extract = |key: &str| -> Option<String> {
        let needle = format!("{key}=");
        let idx = lower.find(&needle)?;
        let rest = &lower[idx + needle.len()..];
        let token: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if token.is_empty() { None } else { Some(token) }
    };
    AuthResultsSummary {
        spf: extract("spf"),
        dkim: extract("dkim"),
        dmarc: extract("dmarc"),
        raw: header.trim().to_string(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsubscribeInfo {
    pub mailto: Option<String>,
    pub http_url: Option<String>,
    pub one_click_post: bool,
}

pub fn parse_list_unsubscribe(
    list_unsub: Option<&str>,
    list_unsub_post: Option<&str>,
) -> Option<UnsubscribeInfo> {
    let raw = list_unsub?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut mailto = None;
    let mut http_url = None;
    for part in raw.split(',') {
        let token = part.trim().trim_start_matches('<').trim_end_matches('>').trim();
        let lower = token.to_ascii_lowercase();
        if lower.starts_with("mailto:") && mailto.is_none() {
            mailto = Some(token.to_string());
        } else if (lower.starts_with("https://") || lower.starts_with("http://"))
            && http_url.is_none()
        {
            http_url = Some(token.to_string());
        }
    }
    if mailto.is_none() && http_url.is_none() {
        return None;
    }
    let one_click_post = list_unsub_post
        .map(|s| s.to_ascii_lowercase().contains("list-unsubscribe=one-click"))
        .unwrap_or(false);
    Some(UnsubscribeInfo {
        mailto,
        http_url,
        one_click_post,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarInvite {
    pub summary: String,
    pub dtstart: String,
    pub dtend: Option<String>,
    pub location: Option<String>,
    pub organizer: Option<String>,
    pub uid: Option<String>,
    pub method: Option<String>,
}

pub fn parse_ics_invite(ics: &str) -> Option<CalendarInvite> {
    // Unfold RFC 5545 folded lines (\r\n followed by space/tab)
    let unfolded = ics.replace("\r\n ", "").replace("\r\n\t", "").replace("\n ", "");
    let mut summary = None;
    let mut dtstart = None;
    let mut dtend = None;
    let mut location = None;
    let mut organizer = None;
    let mut uid = None;
    let mut method = None;

    for line in unfolded.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.split(';').next().unwrap_or(k).trim().to_ascii_uppercase();
            let val = v.trim().to_string();
            match key.as_str() {
                "SUMMARY" if summary.is_none() => summary = Some(val),
                "DTSTART" if dtstart.is_none() => dtstart = Some(val),
                "DTEND" if dtend.is_none() => dtend = Some(val),
                "LOCATION" if location.is_none() && !val.is_empty() => location = Some(val),
                "ORGANIZER" if organizer.is_none() => {
                    organizer = Some(val.strip_prefix("mailto:").unwrap_or(&val).to_string())
                }
                "UID" if uid.is_none() => uid = Some(val),
                "METHOD" if method.is_none() => method = Some(val),
                _ => {}
            }
        }
    }

    let summary = summary?;
    let dtstart = dtstart.unwrap_or_default();
    Some(CalendarInvite {
        summary,
        dtstart,
        dtend,
        location,
        organizer,
        uid,
        method,
    })
}

/// Normalize a Gmail address for identity comparison:
/// lowercases, strips `+tag` subaddressing, and removes `.` dots in the local-part
/// for `@gmail.com` / `@googlemail.com` addresses.
pub fn normalize_gmail_address(email: &str) -> String {
    let trimmed = email.trim().to_ascii_lowercase();
    let Some((local, domain)) = trimmed.split_once('@') else {
        return trimmed;
    };
    let canonical_domain = if domain == "googlemail.com" {
        "gmail.com"
    } else {
        domain
    };
    if canonical_domain == "gmail.com" {
        let without_tag = local.split('+').next().unwrap_or(local);
        let without_dots: String = without_tag.chars().filter(|&c| c != '.').collect();
        format!("{without_dots}@{canonical_domain}")
    } else {
        format!("{local}@{canonical_domain}")
    }
}

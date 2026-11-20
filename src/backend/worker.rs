use email::backend::context::BackendContext;
use email::backend::BackendBuilder;
use email::envelope::list::{ListEnvelopes, ListEnvelopesOptions};
use email::envelope::SingleId;
use email::folder::list::ListFolders;
use email::message::get::GetMessages;
use email::message::send::SendMessage;
use email::message::delete::DeleteMessages;
use email::message::r#move::MoveMessages;
use email::smtp::SmtpContextSync;
use email::backend::Backend;
use email::flag::{Flag, Flags};
use email::flag::add::AddFlags;
use email::imap::ImapContext;
use tokio::sync::oneshot;

use crate::auth::token_store;
use crate::auth::token_store::Tokens;
use crate::config::Config;

use super::cache::EmailCache;
use super::connection::{build_account_config, build_imap_context, build_smtp_backend};
use super::types::{BackendCommand, BackendEvent, EnvelopeSummary, Draft};

const MAX_BACKOFF: u64 = 60;
/// Number of envelopes fetched per IMAP page to keep RAM and network latency bounded.
pub const ENVELOPE_PAGE_SIZE: usize = 100;

struct IdleTask {
    stop_tx: Option<oneshot::Sender<()>>,
}

impl IdleTask {
    fn new() -> Self { Self { stop_tx: None } }

    fn restart(&mut self, imap_ctx: std::sync::Arc<ImapContext>, folder: String, wake_tx: flume::Sender<()>) {
        if let Some(stop) = self.stop_tx.take() {
            let _ = stop.send(());
        }

        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        self.stop_tx = Some(stop_tx);

        tokio::spawn(async move {
            loop {
                if stop_rx.try_recv().is_ok() { break; }
                let mut client = imap_ctx.client().await;
                // email-lib's examine_mailbox takes impl ToString and handles utf7-imap internally or we just pass the string
                if client.examine_mailbox(folder.clone()).await.is_err() { break; }

                let (idle_stop_tx, mut idle_stop_rx) = oneshot::channel();
                
                tokio::select! {
                    res = client.idle(&mut idle_stop_rx) => {
                        let _ = wake_tx.send(());
                        if res.is_err() { break; }
                    }
                    _ = tokio::time::sleep(std::time::Duration::from_secs(1500)) => {
                        let _ = idle_stop_tx.send(());
                        let _ = wake_tx.send(());
                    }
                    _ = &mut stop_rx => {
                        let _ = idle_stop_tx.send(());
                        break;
                    }
                }
            }
        });
    }

    fn stop(&mut self) {
        if let Some(stop) = self.stop_tx.take() {
            let _ = stop.send(());
        }
    }
}

/// Main async worker loop that processes commands from the UI.
/// `initial_tokens` are pre-loaded from the keyring BEFORE the async runtime started.
/// `cache` is the local SQLite email cache (optional — gracefully degrades if None).
pub async fn worker_loop(
    mut config: Config,
    cmd_rx: flume::Receiver<BackendCommand>,
    event_tx: flume::Sender<BackendEvent>,
    mut initial_tokens: Option<Tokens>,
    cache: Option<EmailCache>,
) {
    let mut account_config = build_account_config(&config);

    // ── Initial connection ─────────────────────────────────────────
    let (imap_ctx, account_config_ref) =
        build_imap_context(&config, account_config.clone(), initial_tokens.as_ref());
    let mut imap_backend = BackendBuilder::new(account_config_ref, imap_ctx)
        .build()
        .await
        .ok();

    // If initial IMAP connect failed and we have an OAuth refresh token, refresh and retry once.
    if imap_backend.is_none() {
        if let Some(refreshed) = try_refresh_tokens(&config, initial_tokens.as_ref(), &event_tx).await {
            initial_tokens = Some(refreshed);
            let (imap_ctx, account_config_ref) =
                build_imap_context(&config, account_config.clone(), initial_tokens.as_ref());
            imap_backend = BackendBuilder::new(account_config_ref, imap_ctx)
                .build()
                .await
                .ok();
        }
    }

    let mut smtp_backend = if imap_backend.is_some() {
        build_smtp_backend(&config, account_config.clone(), &event_tx, initial_tokens.as_ref()).await
    } else {
        None
    };

    // Track the currently selected folder for smarter syncing.
    let mut active_folder = String::from("INBOX");

    // Reconnect backoff state.
    let mut backoff_secs: u64 = 1;

    if imap_backend.is_some() {
        let _ = event_tx.send(BackendEvent::ConnectionReady);
        handle_list_folders(imap_backend.as_ref().unwrap(), &event_tx, cache.as_ref()).await;

        // Auto-flush pending actions on initial connect
        sync_state(imap_backend.as_ref().unwrap(), &event_tx, cache.as_ref()).await;
        flush_drafts(&smtp_backend, &event_tx, cache.as_ref()).await;

        backoff_secs = 1; // reset on success
    } else {
        // No IMAP connection yet — serve cached data
        if let Some(c) = cache.as_ref() {
            let cached_folders = c.load_folders();
            if !cached_folders.is_empty() {
                let _ = event_tx.send(BackendEvent::FoldersLoaded(cached_folders));
            }
        }
    }

    // ── Command loop ───────────────────────────────────────────────
    // Sync the active folder every 120 seconds (vs old 600s).
    let mut sync_interval = tokio::time::interval(std::time::Duration::from_secs(120));

    let (idle_tx, idle_rx) = flume::unbounded();
    let mut idle_task = IdleTask::new();

    if let Some(ref imap) = imap_backend {
        idle_task.restart(imap.context.clone(), active_folder.clone(), idle_tx.clone());
    }

    loop {
        tokio::select! {
            _ = idle_rx.recv_async() => {
                if let Some(ref imap) = imap_backend {
                    let _ = event_tx.send(BackendEvent::Status("New mail arrived (IDLE)".into()));
                    handle_list_envelopes(imap, &event_tx, &active_folder, cache.as_ref()).await;
                }
            }
            _ = sync_interval.tick() => {
                if let Some(ref imap) = imap_backend {
                    // Periodic sync: flush pending + refresh active folder
                    sync_state(imap, &event_tx, cache.as_ref()).await;
                    handle_list_envelopes(imap, &event_tx, &active_folder, cache.as_ref()).await;
                    flush_drafts(&smtp_backend, &event_tx, cache.as_ref()).await;
                } else {
                    // Offline — attempt reconnect with backoff
                    attempt_reconnect(
                        &config, &account_config, &event_tx,
                        &mut imap_backend, &mut smtp_backend,
                        cache.as_ref(), &active_folder,
                        &mut backoff_secs,
                        false,
                    ).await;
                }
            }
            cmd_res = cmd_rx.recv_async() => {
                let cmd = match cmd_res {
                    Ok(c) => c,
                    Err(_) => break,
                };
                match cmd {
                    BackendCommand::UpdateConfig(new_config) => {
                        config = new_config;
                        account_config = build_account_config(&config);
                        backoff_secs = 1;
                        idle_task.stop();
                        attempt_reconnect(
                            &config, &account_config, &event_tx,
                            &mut imap_backend, &mut smtp_backend,
                            cache.as_ref(), &active_folder,
                            &mut backoff_secs,
                            true,
                        ).await;
                        if let Some(ref imap) = imap_backend {
                            idle_task.restart(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                        }
                    }
                    BackendCommand::Reconnect => {
                        backoff_secs = 1;
                        attempt_reconnect(
                            &config, &account_config, &event_tx,
                            &mut imap_backend, &mut smtp_backend,
                            cache.as_ref(), &active_folder,
                            &mut backoff_secs,
                            true,
                        ).await;
                        if let Some(ref imap) = imap_backend {
                            idle_task.restart(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                        }
                    }
                    BackendCommand::ListFolders => {
                        // Cache-first
                        if let Some(c) = cache.as_ref() {
                            let cached = c.load_folders();
                            if !cached.is_empty() {
                                let _ = event_tx.send(BackendEvent::FoldersLoaded(cached));
                            }
                        }
                        if let Some(ref imap) = imap_backend {
                            handle_list_folders(imap, &event_tx, cache.as_ref()).await;
                        }
                    }
                    BackendCommand::ListEnvelopes { folder } => {
                        if folder != active_folder {
                            active_folder = folder.clone();
                            if let Some(ref imap) = imap_backend {
                                idle_task.restart(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                            }
                        }

                        // Cache-first: load only the first bounded page from SQLite
                        if let Some(c) = cache.as_ref() {
                            let cached = c.load_envelopes_page(&folder, ENVELOPE_PAGE_SIZE, 0);
                            if !cached.is_empty() {
                                let _ = event_tx.send(BackendEvent::EnvelopesLoaded {
                                    folder: folder.clone(),
                                    envelopes: cached,
                                });
                            }
                        }
                        if let Some(ref imap) = imap_backend {
                            handle_list_envelopes(imap, &event_tx, &folder, cache.as_ref()).await;
                        }
                    }
                    BackendCommand::LoadMoreEnvelopes { folder, page } => {
                        if let Some(ref imap) = imap_backend {
                            handle_list_envelopes_page(imap, &event_tx, &folder, page, cache.as_ref()).await;
                        } else if let Some(c) = cache.as_ref() {
                            let cached = c.load_envelopes_page(
                                &folder,
                                ENVELOPE_PAGE_SIZE,
                                page * ENVELOPE_PAGE_SIZE,
                            );
                            let has_more = cached.len() >= ENVELOPE_PAGE_SIZE;
                            let _ = event_tx.send(BackendEvent::EnvelopesPageLoaded {
                                folder,
                                page,
                                envelopes: cached,
                                has_more,
                            });
                        }
                    }
                    BackendCommand::GetMessage { folder, uid } => {
                        // Cache-first: skip IMAP if body already cached
                        if let Some(c) = cache.as_ref() {
                            if let Some(body) = c.load_message(&folder, &uid) {
                                let _ = event_tx.send(BackendEvent::MessageLoaded {
                                    folder: folder.clone(),
                                    uid: uid.clone(),
                                    body,
                                });
                                continue;
                            }
                        }
                        if let Some(ref imap) = imap_backend {
                            handle_get_message(imap, &event_tx, &folder, &uid, cache.as_ref()).await;
                        }
                    }
                    BackendCommand::SendEmail { from, to, subject, body } => {
                        let draft = Draft { from, to, subject, body };
                        handle_send_or_queue(&smtp_backend, &event_tx, &draft, cache.as_ref()).await;
                    }
                    BackendCommand::Archive { folder, uid } => {
                        handle_archive(&event_tx, &folder, &uid, &config, cache.as_ref()).await;
                    }
                    BackendCommand::Delete { folder, uid } => {
                        handle_delete(&event_tx, &folder, &uid, &config, cache.as_ref()).await;
                    }
                    BackendCommand::ForceSync => {
                        if let Some(ref imap) = imap_backend {
                            sync_state(imap, &event_tx, cache.as_ref()).await;
                            handle_list_envelopes(imap, &event_tx, &active_folder, cache.as_ref()).await;
                            flush_drafts(&smtp_backend, &event_tx, cache.as_ref()).await;
                        } else {
                            let _ = event_tx.send(BackendEvent::Error("Cannot sync: offline".into()));
                        }
                    }
                }
            }
        }
    }
}

// ── Reconnect with exponential backoff ─────────────────────────────

/// Attempt to refresh an expired OAuth access token using the saved refresh token.
async fn try_refresh_tokens(
    config: &Config,
    tokens: Option<&Tokens>,
    event_tx: &flume::Sender<BackendEvent>,
) -> Option<Tokens> {
    let oauth_cfg = config.oauth.as_ref().filter(|o| o.is_configured())?;
    let refresh_token = tokens?.refresh_token.as_deref().filter(|s| !s.is_empty())?;
    let existing_email = tokens
        .and_then(|t| t.email.clone())
        .or_else(|| Some(config.account.email.clone()));

    let _ = event_tx.send(BackendEvent::Status("Refreshing OAuth token…".into()));

    match crate::auth::oauth::refresh_access_token(
        &oauth_cfg.client_id,
        &oauth_cfg.client_secret,
        &oauth_cfg.provider,
        refresh_token,
        existing_email,
    )
    .await
    {
        Ok(refreshed) => {
            let save_email = refreshed
                .email
                .clone()
                .unwrap_or_else(|| config.account.email.clone());
            let save_copy = refreshed.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = token_store::save_tokens(&save_email, &save_copy);
            })
            .await;
            Some(refreshed)
        }
        Err(e) => {
            let _ = event_tx.send(BackendEvent::Error(format!("OAuth refresh failed: {e}")));
            None
        }
    }
}

async fn attempt_reconnect(
    config: &Config,
    account_config: &std::sync::Arc<email::account::config::AccountConfig>,
    event_tx: &flume::Sender<BackendEvent>,
    imap_backend: &mut Option<Backend<ImapContext>>,
    smtp_backend: &mut Option<Backend<SmtpContextSync>>,
    cache: Option<&EmailCache>,
    active_folder: &str,
    backoff_secs: &mut u64,
    immediate: bool,
) {
    if !immediate {
        let _ = event_tx.send(BackendEvent::Status(format!(
            "Reconnecting (backoff {}s)…",
            backoff_secs
        )));
        tokio::time::sleep(std::time::Duration::from_secs(*backoff_secs)).await;
    } else {
        let _ = event_tx.send(BackendEvent::Status("Connecting to IMAP…".into()));
    }

    // Reload tokens — must use spawn_blocking for keyring/zbus
    let config_email = config.account.email.clone();
    let mut fresh_tokens = tokio::task::spawn_blocking(move || {
        let email = token_store::load_stored_email().unwrap_or(config_email);
        token_store::load_tokens(&email)
    })
    .await
    .ok()
    .flatten();

    let (imap_ctx, account_config_ref) =
        build_imap_context(config, account_config.clone(), fresh_tokens.as_ref());
    let mut build_res = BackendBuilder::new(account_config_ref, imap_ctx).build().await;

    // If IMAP connection failed and we have an OAuth refresh token, refresh and retry once.
    if build_res.is_err() {
        if let Some(refreshed) = try_refresh_tokens(config, fresh_tokens.as_ref(), event_tx).await {
            fresh_tokens = Some(refreshed);
            let (imap_ctx, account_config_ref) =
                build_imap_context(config, account_config.clone(), fresh_tokens.as_ref());
            build_res = BackendBuilder::new(account_config_ref, imap_ctx).build().await;
        }
    }

    match build_res {
        Ok(b) => {
            *imap_backend = Some(b);
            *smtp_backend = build_smtp_backend(
                config,
                account_config.clone(),
                event_tx,
                fresh_tokens.as_ref(),
            )
            .await;

            let _ = event_tx.send(BackendEvent::ConnectionReady);
            *backoff_secs = 1; // reset on success

            // Auto-flush pending actions + drafts on reconnect
            if let Some(imap) = imap_backend.as_ref() {
                sync_state(imap, event_tx, cache).await;
                handle_list_folders(imap, event_tx, cache).await;
                handle_list_envelopes(imap, event_tx, active_folder, cache).await;
            }
            flush_drafts(smtp_backend, event_tx, cache).await;
        }
        Err(e) => {
            let _ = event_tx.send(BackendEvent::Error(format!("Reconnect failed: {e}")));
            // Exponential backoff, capped at MAX_BACKOFF
            *backoff_secs = (*backoff_secs * 2).min(MAX_BACKOFF);
        }
    }
}

// ── Send or Queue ──────────────────────────────────────────────────

async fn handle_send_or_queue(
    smtp: &Option<Backend<SmtpContextSync>>,
    tx: &flume::Sender<BackendEvent>,
    draft: &Draft,
    cache: Option<&EmailCache>,
) {
    if let Some(smtp) = smtp {
        let raw = format!(
            "From: {}\r\nTo: {}\r\nSubject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{}",
            draft.from, draft.to, draft.subject, draft.body
        );
        match SendMessage::send_message(smtp, raw.as_bytes()).await {
            Ok(()) => {
                let _ = tx.send(BackendEvent::EmailSent);
            }
            Err(e) => {
                // SMTP failed — queue as draft for later
                let _ = tx.send(BackendEvent::Error(format!("Send failed, queuing draft: {e}")));
                if let Some(c) = cache {
                    let action = super::types::PendingAction::SendEmail(draft.clone());
                    let _ = c.save_pending_action(&action);
                    let _ = tx.send(BackendEvent::DraftQueued);
                }
            }
        }
    } else {
        // No SMTP — queue as draft
        if let Some(c) = cache {
            let action = super::types::PendingAction::SendEmail(draft.clone());
            let _ = c.save_pending_action(&action);
            let _ = tx.send(BackendEvent::DraftQueued);
        } else {
            let _ = tx.send(BackendEvent::Error(
                "SMTP not configured and no cache available.".into(),
            ));
        }
    }
}

/// Flush any queued drafts via SMTP.
async fn flush_drafts(
    smtp: &Option<Backend<SmtpContextSync>>,
    tx: &flume::Sender<BackendEvent>,
    cache: Option<&EmailCache>,
) {
    let smtp = match smtp {
        Some(s) => s,
        None => return,
    };
    let cache = match cache {
        Some(c) => c,
        None => return,
    };

    let drafts = cache.load_drafts();
    if drafts.is_empty() { return; }

    let _ = tx.send(BackendEvent::Status(format!("Sending {} queued draft(s)…", drafts.len())));

    for (id, draft) in drafts {
        let raw = format!(
            "From: {}\r\nTo: {}\r\nSubject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{}",
            draft.from, draft.to, draft.subject, draft.body
        );
        match SendMessage::send_message(smtp, raw.as_bytes()).await {
            Ok(()) => {
                let _ = cache.delete_draft(id);
                let _ = tx.send(BackendEvent::EmailSent);
            }
            Err(e) => {
                let _ = tx.send(BackendEvent::Error(format!("Draft send failed: {e}")));
            }
        }
    }
}

// ── IMAP Operations ────────────────────────────────────────────────

async fn handle_list_folders<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    cache: Option<&EmailCache>,
) where
    Backend<T>: ListFolders,
{
    match ListFolders::list_folders(imap).await {
        Ok(folders) => {
            let names: Vec<String> = folders.iter().map(|f| f.name.clone()).collect();
            if let Some(c) = cache {
                let _ = c.save_folders(&names);
            }
            let _ = tx.send(BackendEvent::FoldersLoaded(names));
        }
        Err(e) => {
            let _ = tx.send(BackendEvent::Error(format!("List folders failed: {e}")));
        }
    }
}

async fn handle_list_envelopes<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    cache: Option<&EmailCache>,
) where
    Backend<T>: ListEnvelopes,
{
    let opts = ListEnvelopesOptions {
        page: 0,
        page_size: ENVELOPE_PAGE_SIZE,
        ..Default::default()
    };
    match ListEnvelopes::list_envelopes(imap, folder, opts).await {
        Ok(envelopes) => {
            let summaries = map_envelopes(&envelopes);
            if let Some(c) = cache {
                let _ = c.upsert_envelopes(folder, &summaries);
            }
            let _ = tx.send(BackendEvent::EnvelopesLoaded {
                folder: folder.to_string(),
                envelopes: summaries,
            });
        }
        Err(e) => {
            let msg = e.to_string();
            // Empty mailbox / out-of-bounds page 0 means 0 messages
            if msg.contains("out of bounds") {
                let _ = tx.send(BackendEvent::EnvelopesLoaded {
                    folder: folder.to_string(),
                    envelopes: Vec::new(),
                });
            } else {
                let _ = tx.send(BackendEvent::Error(msg));
            }
        }
    }
}

async fn handle_list_envelopes_page<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    page: usize,
    cache: Option<&EmailCache>,
) where
    Backend<T>: ListEnvelopes,
{
    let opts = ListEnvelopesOptions {
        page,
        page_size: ENVELOPE_PAGE_SIZE,
        ..Default::default()
    };
    match ListEnvelopes::list_envelopes(imap, folder, opts).await {
        Ok(envelopes) => {
            let summaries = map_envelopes(&envelopes);
            let has_more = summaries.len() >= ENVELOPE_PAGE_SIZE;
            if let Some(c) = cache {
                let _ = c.upsert_envelopes(folder, &summaries);
            }
            let _ = tx.send(BackendEvent::EnvelopesPageLoaded {
                folder: folder.to_string(),
                page,
                envelopes: summaries,
                has_more,
            });
        }
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("out of bounds") {
                // Reached the end of the mailbox cleanly
                let _ = tx.send(BackendEvent::EnvelopesPageLoaded {
                    folder: folder.to_string(),
                    page,
                    envelopes: Vec::new(),
                    has_more: false,
                });
            } else {
                let _ = tx.send(BackendEvent::Error(msg));
            }
        }
    }
}

fn map_envelopes(envelopes: &email::envelope::Envelopes) -> Vec<EnvelopeSummary> {
    envelopes
        .iter()
        .map(|e| EnvelopeSummary {
            id: e.id.clone(),
            from: e.from.to_string(),
            to: e.to.to_string(),
            cc: String::new(),
            reply_to: String::new(),
            subject: e.subject.clone(),
            date: e.date.format("%Y-%m-%d").to_string(),
            raw_date: e.date.to_rfc3339(),
            message_id: e.message_id.clone(),
            is_read: e.flags.contains(&email::flag::Flag::Seen),
        })
        .collect()
}

async fn handle_get_message<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    uid: &str,
    cache: Option<&EmailCache>,
) where
    Backend<T>: GetMessages,
{
    let single_id = SingleId::from(uid.to_string());
    let id = email::envelope::Id::from(&single_id);
    match GetMessages::get_messages(imap, folder, &id).await {
        Ok(messages) => {
            let body = messages
                .first()
                .and_then(|msg| msg.parsed().ok().map(extract_rich_body))
                .unwrap_or_else(|| "(could not parse message body)".into());

            if let Some(c) = cache {
                let _ = c.save_message(folder, uid, &body);
            }

            let _ = tx.send(BackendEvent::MessageLoaded {
                folder: folder.to_string(),
                uid: uid.to_string(),
                body,
            });
        }
        Err(e) => {
            let _ = tx.send(BackendEvent::Error(e.to_string()));
        }
    }
}

fn extract_rich_body(parsed: &mail_parser::Message<'_>) -> String {
    use base64::Engine as _;
    use mail_parser::MimeHeaders as _;

    use crate::ui::rich_body::{
        InlineImageData, MAX_INLINE_IMAGES, MAX_INLINE_IMAGE_BYTES, RichEmailPayload,
        mime_to_image_format, normalize_cid,
    };

    let text = parsed.body_text(0).map(|t| t.into_owned());
    let html = parsed.body_html(0).map(|h| h.into_owned());

    let mut inline_images = Vec::new();
    for part in parsed.attachments() {
        if inline_images.len() >= MAX_INLINE_IMAGES {
            break;
        }
        let Some(ct) = part.content_type() else {
            continue;
        };
        let mime = match ct.subtype() {
            Some(sub) => format!("{}/{}", ct.ctype(), sub).to_ascii_lowercase(),
            None => continue,
        };
        if mime_to_image_format(&mime).is_none() {
            continue;
        }
        let raw_bytes = part.contents();
        if raw_bytes.is_empty() || raw_bytes.len() > MAX_INLINE_IMAGE_BYTES {
            continue;
        }
        let cid = part
            .content_id()
            .map(normalize_cid)
            .filter(|s| !s.is_empty())
            .or_else(|| part.attachment_name().map(|n| n.to_lowercase()))
            .unwrap_or_else(|| format!("att-{}", inline_images.len()));

        let b64 = base64::engine::general_purpose::STANDARD.encode(raw_bytes);
        inline_images.push(InlineImageData {
            cid,
            mime,
            base64: b64,
            filename: part.attachment_name().map(|s| s.to_string()),
        });
    }

    if html.is_some() || !inline_images.is_empty() {
        RichEmailPayload {
            html,
            text,
            inline_images,
        }
        .encode()
    } else {
        text.unwrap_or_else(|| "(empty message)".into())
    }
}

async fn handle_archive(
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    uid: &str,
    config: &Config,
    cache: Option<&EmailCache>,
) {
    let mut archive_folder = config.account.folder_aliases.get("archive")
        .cloned()
        .unwrap_or_else(|| "Archive".to_string());

    if let Some(c) = cache {
        if let Some(real_folder) = c.load_folders().into_iter().find(|f| f.eq_ignore_ascii_case(&archive_folder)) {
            archive_folder = real_folder;
        }

        let _ = c.delete_message(folder, uid);
        let action = super::types::PendingAction::Move {
            uid: uid.to_string(),
            folder: folder.to_string(),
            target_folder: archive_folder.clone(),
        };
        if let Err(e) = c.save_pending_action(&action) {
            let _ = tx.send(BackendEvent::Error(format!("Failed to queue archive: {e}")));
        } else {
            let cached = c.load_envelopes(folder);
            let _ = tx.send(BackendEvent::EnvelopesLoaded {
                folder: folder.to_string(),
                envelopes: cached,
            });
            let _ = tx.send(BackendEvent::Status(format!("Archived to {} (pending sync)", archive_folder)));
        }
    } else {
        let _ = tx.send(BackendEvent::Error("Cannot archive: offline and no SQLite cache".into()));
    }
}

async fn handle_delete(
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    uid: &str,
    config: &Config,
    cache: Option<&EmailCache>,
) {
    let mut trash_folder = config.account.folder_aliases.get("trash")
        .cloned()
        .unwrap_or_else(|| "Trash".to_string());

    if let Some(c) = cache {
        if let Some(real_folder) = c.load_folders().into_iter().find(|f| f.eq_ignore_ascii_case(&trash_folder)) {
            trash_folder = real_folder;
        }

        let _ = c.delete_message(folder, uid);
        let action = if folder == trash_folder {
            super::types::PendingAction::Delete {
                uid: uid.to_string(),
                folder: folder.to_string(),
            }
        } else {
            super::types::PendingAction::Move {
                uid: uid.to_string(),
                folder: folder.to_string(),
                target_folder: trash_folder,
            }
        };
        if let Err(e) = c.save_pending_action(&action) {
            let _ = tx.send(BackendEvent::Error(format!("Failed to queue delete: {e}")));
        } else {
            let cached = c.load_envelopes(folder);
            let _ = tx.send(BackendEvent::EnvelopesLoaded {
                folder: folder.to_string(),
                envelopes: cached,
            });
            let _ = tx.send(BackendEvent::Status("Deleted (pending sync)".into()));
        }
    } else {
        let _ = tx.send(BackendEvent::Error("Cannot delete: offline and no SQLite cache".into()));
    }
}

// ── Sync: Flush Pending Actions ────────────────────────────────────

async fn sync_state<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    cache: Option<&EmailCache>,
) where
    Backend<T>: AddFlags + DeleteMessages + MoveMessages + ListFolders,
{
    if let Some(c) = cache {
        let actions = c.load_pending_actions();
        if actions.is_empty() { return; }

        let _ = tx.send(BackendEvent::Status(format!("Syncing {} pending action(s)…", actions.len())));

        let mut any_errors = false;
        for (id, action) in actions {
            match action {
                super::types::PendingAction::Move { ref uid, ref folder, ref target_folder } => {
                    let mut actual_target = target_folder.clone();
                    if let Some(real_folder) = c.load_folders().into_iter().find(|f| f.eq_ignore_ascii_case(&actual_target)) {
                        actual_target = real_folder;
                    }

                    let env_id = email::envelope::Id::from(&SingleId::from(uid.as_str()));
                    match MoveMessages::move_messages(imap, folder, &actual_target, &env_id).await {
                        Ok(()) => {
                            let _ = c.delete_pending_action(id);
                        }
                        Err(e) => {
                            let _ = tx.send(BackendEvent::Error(format!("Sync failed (Move to {actual_target}): {e}")));
                            any_errors = true;
                        }
                    }
                }
                super::types::PendingAction::Delete { ref uid, ref folder } => {
                    let env_id = email::envelope::Id::from(&SingleId::from(uid.as_str()));
                    let flags = Flags::from_iter(vec![Flag::Deleted]);
                    if AddFlags::add_flags(imap, folder, &env_id, &flags).await.is_ok() {
                        if DeleteMessages::delete_messages(imap, folder, &env_id).await.is_ok() {
                            let _ = c.delete_pending_action(id);
                        } else {
                            any_errors = true;
                        }
                    } else {
                        any_errors = true;
                    }
                }
                super::types::PendingAction::SendEmail(_) => {
                    // Drafts are flushed separately via flush_drafts()
                }
            }
        }

        if any_errors {
            let _ = tx.send(BackendEvent::Status("Sync completed with errors".into()));
        } else {
            let _ = tx.send(BackendEvent::Status("Sync complete".into()));
        }
    }
}

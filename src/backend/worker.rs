use email::backend::context::BackendContext;
use email::backend::BackendBuilder;
use email::envelope::list::{ListEnvelopes, ListEnvelopesOptions};
use email::envelope::SingleId;
use email::search_query::{SearchEmailsQuery, filter::SearchEmailsFilterQuery};
use email::folder::list::ListFolders;
use email::message::get::GetMessages;
use email::message::send::SendMessage;
use email::message::delete::DeleteMessages;
use email::message::r#move::MoveMessages;
use email::smtp::SmtpContextSync;
use email::backend::Backend;
use email::flag::{Flag, Flags};
use email::flag::add::AddFlags;
use email::flag::remove::RemoveFlags;
use email::imap::ImapContext;
use tokio::sync::oneshot;

use crate::auth::token_store;
use crate::auth::token_store::Tokens;
use crate::config::Config;

use super::cache::EmailCache;
use super::connection::{build_account_config, build_imap_context, build_smtp_backend};
use super::types::{BackendCommand, BackendEvent, EnvelopeSummary, Draft};

const MAX_BACKOFF: u64 = 60;
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const OP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
/// Number of envelopes fetched per IMAP page to keep RAM and network latency bounded.
pub const ENVELOPE_PAGE_SIZE: usize = 50;

struct IdleTask {
    watch_tx: Option<tokio::sync::watch::Sender<Option<String>>>,
    active_ctx: Option<std::sync::Arc<ImapContext>>,
}

impl IdleTask {
    fn new() -> Self {
        Self {
            watch_tx: None,
            active_ctx: None,
        }
    }

    fn set_folder(
        &mut self,
        imap_ctx: std::sync::Arc<ImapContext>,
        folder: String,
        wake_tx: flume::Sender<()>,
    ) {
        if let (Some(prev_ctx), Some(tx)) = (&self.active_ctx, &self.watch_tx) {
            if std::sync::Arc::ptr_eq(prev_ctx, &imap_ctx) {
                let _ = tx.send(Some(folder));
                return;
            }
        }

        self.stop();

        let (watch_tx, mut watch_rx) = tokio::sync::watch::channel(Some(folder));
        self.watch_tx = Some(watch_tx);
        self.active_ctx = Some(imap_ctx.clone());

        tokio::spawn(async move {
            loop {
                let target = watch_rx.borrow_and_update().clone();
                let Some(folder) = target else {
                    break;
                };

                let mut client = imap_ctx.client().await;
                let examine_ok = tokio::time::timeout(
                    OP_TIMEOUT,
                    client.examine_mailbox(folder.clone()),
                )
                .await
                .map(|r| r.is_ok())
                .unwrap_or(false);
                if !examine_ok {
                    break;
                }

                let (idle_stop_tx, mut idle_stop_rx) = oneshot::channel();
                let mut rx_trigger = watch_rx.clone();
                let trigger = tokio::spawn(async move {
                    tokio::select! {
                        _ = rx_trigger.changed() => {}
                        _ = tokio::time::sleep(std::time::Duration::from_secs(1500)) => {}
                    }
                    let _ = idle_stop_tx.send(());
                });

                // Await `client.idle` to completion so `email-lib` always sends IMAP `DONE`
                // before the pooled `MutexGuard<ImapClient>` is dropped.
                let res = client.idle(&mut idle_stop_rx).await;
                trigger.abort();

                if res.is_ok() {
                    let _ = wake_tx.send(());
                }
                if watch_rx.borrow().is_none() {
                    break;
                }
            }
        });
    }

    fn stop(&mut self) {
        if let Some(tx) = self.watch_tx.take() {
            let _ = tx.send(None);
        }
        self.active_ctx = None;
    }
}

fn spawn_smtp_connect(
    generation: u64,
    config: Config,
    account_config: std::sync::Arc<email::account::config::AccountConfig>,
    event_tx: flume::Sender<BackendEvent>,
    tokens: Option<Tokens>,
    smtp_tx: flume::Sender<(u64, Option<Backend<SmtpContextSync>>)>,
) {
    tokio::spawn(async move {
        let smtp = tokio::time::timeout(
            CONNECT_TIMEOUT,
            build_smtp_backend(&config, account_config, &event_tx, tokens.as_ref()),
        )
        .await
        .ok()
        .flatten();
        let _ = smtp_tx.send((generation, smtp));
    });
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
    let mut signed_out = !config.has_account() && initial_tokens.is_none();

    // ── Initial connection ─────────────────────────────────────────
    let mut imap_backend = if !signed_out {
        let (imap_ctx, account_config_ref) =
            build_imap_context(&config, account_config.clone(), initial_tokens.as_ref());
        let mut backend = tokio::time::timeout(
            CONNECT_TIMEOUT,
            BackendBuilder::new(account_config_ref, imap_ctx).build(),
        )
        .await
        .ok()
        .and_then(|res| res.ok());

        // If initial IMAP connect failed and we have an OAuth refresh token, refresh and retry once.
        if backend.is_none() {
            if let Some(refreshed) =
                try_refresh_tokens(&config, initial_tokens.as_ref(), &event_tx).await
            {
                initial_tokens = Some(refreshed);
                let (imap_ctx, account_config_ref) =
                    build_imap_context(&config, account_config.clone(), initial_tokens.as_ref());
                backend = tokio::time::timeout(
                    CONNECT_TIMEOUT,
                    BackendBuilder::new(account_config_ref, imap_ctx).build(),
                )
                .await
                .ok()
                .and_then(|res| res.ok());
            }
        }
        backend
    } else {
        None
    };

    // Track the currently selected folder for smarter syncing.
    let mut active_folder = String::from("INBOX");

    // Reconnect backoff & async SMTP state.
    let mut backoff_secs: u64 = 1;
    let mut next_reconnect_at: Option<tokio::time::Instant> = None;
    let (smtp_tx, smtp_rx) = flume::unbounded::<(u64, Option<Backend<SmtpContextSync>>)>();
    let mut conn_generation: u64 = 0;
    let mut smtp_backend: Option<Backend<SmtpContextSync>> = None;

    if imap_backend.is_some() {
        let _ = event_tx.send(BackendEvent::ConnectionReady);
        let imap = imap_backend.as_ref().unwrap();
        handle_list_folders(imap, &event_tx, cache.as_ref()).await;
        handle_list_envelopes(imap, &event_tx, &active_folder, cache.as_ref()).await;

        conn_generation += 1;
        spawn_smtp_connect(
            conn_generation,
            config.clone(),
            account_config.clone(),
            event_tx.clone(),
            initial_tokens.clone(),
            smtp_tx.clone(),
        );

        sync_state(imap, &event_tx, cache.as_ref(), &config).await;
        backoff_secs = 1; // reset on success
    } else if !signed_out {
        // No IMAP connection yet — serve cached data
        if let Some(c) = cache.as_ref() {
            let cached_folders = c.load_folders();
            if !cached_folders.is_empty() {
                let _ = event_tx.send(BackendEvent::FoldersLoaded(cached_folders));
            }
        }
    }

    // ── Command loop ───────────────────────────────────────────────
    // Sync the active folder every 120 seconds (start after 120s so startup doesn't double-tick).
    let mut sync_interval = tokio::time::interval_at(
        tokio::time::Instant::now() + std::time::Duration::from_secs(120),
        std::time::Duration::from_secs(120),
    );
    let mut parity_interval = tokio::time::interval_at(
        tokio::time::Instant::now() + std::time::Duration::from_secs(15),
        std::time::Duration::from_secs(15),
    );

    if let Some(c) = cache.as_ref() {
        let labels = c.load_labels();
        if !labels.is_empty() {
            let _ = event_tx.send(BackendEvent::LabelsLoaded(labels));
        }
        let snoozed = c.load_snoozed();
        if !snoozed.is_empty() {
            let _ = event_tx.send(BackendEvent::SnoozedLoaded(snoozed));
        }
        let scheduled = c.load_scheduled_sends();
        if !scheduled.is_empty() {
            let _ = event_tx.send(BackendEvent::ScheduledLoaded(scheduled));
        }
        let templates = c.load_templates();
        if !templates.is_empty() {
            let _ = event_tx.send(BackendEvent::TemplatesLoaded(templates));
        }
        let filters = c.load_local_filters();
        if !filters.is_empty() {
            let _ = event_tx.send(BackendEvent::FiltersLoaded(filters));
        }
        let compose_drafts = c.load_compose_drafts();
        if !compose_drafts.is_empty() {
            let _ = event_tx.send(BackendEvent::ComposeDraftsLoaded(compose_drafts));
        }
    }

    let (idle_tx, idle_rx) = flume::unbounded();
    let mut idle_task = IdleTask::new();

    if let Some(ref imap) = imap_backend {
        idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
    }

    loop {
        tokio::select! {
            Ok((generation, smtp)) = smtp_rx.recv_async() => {
                if generation == conn_generation && !signed_out {
                    smtp_backend = smtp;
                    flush_drafts(&smtp_backend, &event_tx, cache.as_ref()).await;
                }
            }
            _ = idle_rx.recv_async() => {
                if let Some(ref imap) = imap_backend {
                    let _ = event_tx.send(BackendEvent::Status("New mail arrived (IDLE)".into()));
                    handle_list_envelopes(imap, &event_tx, &active_folder, cache.as_ref()).await;
                }
            }
            _ = parity_interval.tick() => {
                process_due_snoozes_and_scheduled(&smtp_backend, &event_tx, cache.as_ref()).await;
            }
            _ = sync_interval.tick() => {
                if let Some(ref imap) = imap_backend {
                    // Periodic sync: refresh active folder first, then flush pending actions
                    handle_list_envelopes(imap, &event_tx, &active_folder, cache.as_ref()).await;
                    sync_state(imap, &event_tx, cache.as_ref(), &config).await;
                    flush_drafts(&smtp_backend, &event_tx, cache.as_ref()).await;
                } else if !signed_out
                    && next_reconnect_at.map_or(true, |t| tokio::time::Instant::now() >= t)
                {
                    attempt_reconnect(
                        &config, &account_config, &event_tx,
                        &mut imap_backend, &mut smtp_backend,
                        &mut conn_generation, &smtp_tx,
                        cache.as_ref(), &active_folder,
                        &mut backoff_secs,
                        None,
                    ).await;
                    if imap_backend.is_some() {
                        next_reconnect_at = None;
                        if let Some(ref imap) = imap_backend {
                            idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                        }
                    } else {
                        next_reconnect_at = Some(
                            tokio::time::Instant::now()
                                + std::time::Duration::from_secs(backoff_secs),
                        );
                    }
                }
            }
            cmd_res = cmd_rx.recv_async() => {
                let cmd = match cmd_res {
                    Ok(c) => c,
                    Err(_) => break,
                };
                match cmd {
                    BackendCommand::SwitchAccount { config: new_config, tokens } => {
                        idle_task.stop();
                        imap_backend = None;
                        smtp_backend = None;
                        if !new_config.account.email.eq_ignore_ascii_case(&config.account.email) {
                            if let Some(c) = cache.as_ref() {
                                let _ = c.clear_all();
                            }
                            active_folder = String::from("INBOX");
                        }
                        config = new_config;
                        account_config = build_account_config(&config);
                        signed_out = false;
                        backoff_secs = 1;
                        next_reconnect_at = None;
                        attempt_reconnect(
                            &config, &account_config, &event_tx,
                            &mut imap_backend, &mut smtp_backend,
                            &mut conn_generation, &smtp_tx,
                            cache.as_ref(), &active_folder,
                            &mut backoff_secs,
                            Some(tokens),
                        ).await;
                        if let Some(ref imap) = imap_backend {
                            idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                        } else {
                            next_reconnect_at = Some(
                                tokio::time::Instant::now()
                                    + std::time::Duration::from_secs(backoff_secs),
                            );
                        }
                    }
                    BackendCommand::UpdateConfig(new_config) => {
                        idle_task.stop();
                        if !new_config.account.email.eq_ignore_ascii_case(&config.account.email) {
                            if let Some(c) = cache.as_ref() {
                                let _ = c.clear_all();
                            }
                            active_folder = String::from("INBOX");
                        }
                        config = new_config;
                        account_config = build_account_config(&config);
                        signed_out = false;
                        backoff_secs = 1;
                        next_reconnect_at = None;
                        attempt_reconnect(
                            &config, &account_config, &event_tx,
                            &mut imap_backend, &mut smtp_backend,
                            &mut conn_generation, &smtp_tx,
                            cache.as_ref(), &active_folder,
                            &mut backoff_secs,
                            None,
                        ).await;
                        if let Some(ref imap) = imap_backend {
                            idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                        }
                    }
                    BackendCommand::SignOut { email } => {
                        idle_task.stop();
                        conn_generation += 1;
                        imap_backend = None;
                        smtp_backend = None;
                        signed_out = true;
                        active_folder = String::from("INBOX");
                        backoff_secs = 1;
                        next_reconnect_at = None;
                        if let Some(c) = cache.as_ref() {
                            let _ = c.clear_all();
                        }
                        let _ = tokio::task::spawn_blocking(move || {
                            token_store::clear_tokens(&email);
                        })
                        .await;
                        let _ = event_tx.send(BackendEvent::SignedOut);
                    }
                    BackendCommand::Reconnect => {
                        idle_task.stop();
                        signed_out = false;
                        backoff_secs = 1;
                        next_reconnect_at = None;
                        attempt_reconnect(
                            &config, &account_config, &event_tx,
                            &mut imap_backend, &mut smtp_backend,
                            &mut conn_generation, &smtp_tx,
                            cache.as_ref(), &active_folder,
                            &mut backoff_secs,
                            None,
                        ).await;
                        if let Some(ref imap) = imap_backend {
                            idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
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
                                idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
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
                        // Cache-first: serve immediately if cached. If the cached body predates
                        // attachment extraction and we are online, refresh from IMAP in place.
                        let mut skip_imap = false;
                        if let Some(c) = cache.as_ref() {
                            if let Some(body) = c.load_message(&folder, &uid) {
                                let has_current_attachments =
                                    crate::ui::rich_body::RichEmailPayload::decode(&body)
                                        .is_some_and(|p| p.attachments_parsed);
                                let _ = event_tx.send(BackendEvent::MessageLoaded {
                                    folder: folder.clone(),
                                    uid: uid.clone(),
                                    body,
                                });
                                if has_current_attachments || imap_backend.is_none() {
                                    skip_imap = true;
                                }
                            }
                        }
                        if !skip_imap {
                            if let Some(ref imap) = imap_backend {
                                handle_get_message(imap, &event_tx, &folder, &uid, cache.as_ref())
                                    .await;
                            }
                        }
                    }
                    BackendCommand::DownloadAttachment {
                        folder,
                        uid,
                        attachment_index,
                        filename,
                        open_after_save,
                    } => {
                        if let Some(ref imap) = imap_backend {
                            handle_download_attachment(
                                imap,
                                &event_tx,
                                &folder,
                                &uid,
                                attachment_index,
                                &filename,
                                open_after_save,
                            )
                            .await;
                        } else {
                            let _ = event_tx.send(BackendEvent::Error(
                                "Cannot download attachment while offline".into(),
                            ));
                        }
                    }
                    BackendCommand::SendEmail { from, to, subject, body } => {
                        let draft = Draft { from, to, subject, body };
                        handle_send_or_queue(&smtp_backend, &event_tx, &draft, cache.as_ref()).await;
                    }
                    BackendCommand::Archive { folder, uid } => {
                        handle_archive(&event_tx, &folder, &uid, &config, cache.as_ref()).await;
                    }
                    BackendCommand::MoveEmail {
                        folder,
                        uid,
                        target_folder,
                    } => {
                        handle_archive_or_move(
                            &event_tx,
                            &folder,
                            &uid,
                            &target_folder,
                            cache.as_ref(),
                        )
                        .await;
                    }
                    BackendCommand::Delete { folder, uid } => {
                        handle_delete(&event_tx, &folder, &uid, &config, cache.as_ref()).await;
                    }
                    BackendCommand::SetRead {
                        folder,
                        uid,
                        is_read,
                    } => {
                        handle_set_read(
                            imap_backend.as_ref(),
                            cache.as_ref(),
                            &event_tx,
                            &folder,
                            &uid,
                            is_read,
                        )
                        .await;
                    }
                    BackendCommand::SearchEmails {
                        folder,
                        query,
                        search_server,
                    } => {
                        let trimmed = query.trim().to_string();
                        if trimmed.is_empty() {
                            let _ = event_tx.send(BackendEvent::SearchResults {
                                query: String::new(),
                                results: Vec::new(),
                                from_server: true,
                            });
                            continue;
                        }

                        let cached = cache
                            .as_ref()
                            .map(|c| c.search_envelopes(&trimmed, 100))
                            .unwrap_or_default();

                        let _ = event_tx.send(BackendEvent::SearchResults {
                            query: trimmed.clone(),
                            results: cached.clone(),
                            from_server: !search_server || imap_backend.is_none(),
                        });

                        if search_server {
                            if let Some(ref imap) = imap_backend {
                                handle_search_envelopes(
                                    imap,
                                    &event_tx,
                                    &folder,
                                    &trimmed,
                                    cache.as_ref(),
                                    cached,
                                )
                                .await;
                            }
                        }
                    }
                    BackendCommand::ForceSync => {
                        if let Some(ref imap) = imap_backend {
                            let ok = handle_list_envelopes(imap, &event_tx, &active_folder, cache.as_ref()).await;
                            if ok {
                                sync_state(imap, &event_tx, cache.as_ref(), &config).await;
                                flush_drafts(&smtp_backend, &event_tx, cache.as_ref()).await;
                            } else {
                                // Connection went stale or token expired — reconnect & refresh automatically
                                idle_task.stop();
                                imap_backend = None;
                                smtp_backend = None;
                                backoff_secs = 1;
                                next_reconnect_at = None;
                                attempt_reconnect(
                                    &config, &account_config, &event_tx,
                                    &mut imap_backend, &mut smtp_backend,
                                    &mut conn_generation, &smtp_tx,
                                    cache.as_ref(), &active_folder,
                                    &mut backoff_secs,
                                    None,
                                ).await;
                                if let Some(ref imap) = imap_backend {
                                    idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                                }
                            }
                        } else if !signed_out {
                            attempt_reconnect(
                                &config, &account_config, &event_tx,
                                &mut imap_backend, &mut smtp_backend,
                                &mut conn_generation, &smtp_tx,
                                cache.as_ref(), &active_folder,
                                &mut backoff_secs,
                                None,
                            ).await;
                            if let Some(ref imap) = imap_backend {
                                idle_task.set_folder(imap.context.clone(), active_folder.clone(), idle_tx.clone());
                            }
                        } else {
                            let _ = event_tx.send(BackendEvent::Error("Cannot sync: signed out".into()));
                        }
                    }
                    BackendCommand::SendRichEmail {
                        from,
                        to,
                        cc,
                        bcc,
                        subject,
                        text_body,
                        html_body,
                        in_reply_to,
                        references,
                        attachments,
                    } => {
                        let draft = Draft {
                            from: from.clone(),
                            to: to.clone(),
                            subject: subject.clone(),
                            body: text_body.clone(),
                        };
                        let mut loaded_attachments = Vec::new();
                        for path_str in &attachments {
                            let path = std::path::Path::new(path_str);
                            match std::fs::read(path) {
                                Ok(bytes) => {
                                    let filename = path
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("attachment")
                                        .to_string();
                                    let mime = guess_mime_from_filename(&filename).to_string();
                                    loaded_attachments.push(super::gmail_api::ComposeAttachment {
                                        filename,
                                        mime,
                                        bytes,
                                    });
                                }
                                Err(err) => {
                                    let _ = event_tx.send(BackendEvent::Error(format!(
                                        "Failed to read attachment {path_str}: {err}"
                                    )));
                                }
                            }
                        }
                        let raw = super::gmail_api::build_rfc5322_message(
                            &super::gmail_api::ComposePayload {
                                from,
                                to,
                                cc,
                                bcc,
                                subject,
                                text_body,
                                html_body,
                                in_reply_to,
                                references,
                                attachments: loaded_attachments,
                            },
                        );
                        if let Some(api) = gmail_api_for_config(&config) {
                            match api.send_raw_message(raw.as_bytes(), None).await {
                                Ok(_) => {
                                    let _ = event_tx.send(BackendEvent::EmailSent);
                                }
                                Err(_) => {
                                    send_raw_smtp_or_queue(
                                        &smtp_backend,
                                        &event_tx,
                                        raw.as_bytes(),
                                        &draft,
                                        cache.as_ref(),
                                    )
                                    .await;
                                }
                            }
                        } else {
                            send_raw_smtp_or_queue(
                                &smtp_backend,
                                &event_tx,
                                raw.as_bytes(),
                                &draft,
                                cache.as_ref(),
                            )
                            .await;
                        }
                    }
                    BackendCommand::PermanentDelete { folder, uid } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.delete_message(&folder, &uid);
                        }
                        if let Some(api) = gmail_api_for_config(&config) {
                            let _ = api.delete_message(&uid).await;
                        }
                        let _ = event_tx.send(BackendEvent::Status("Permanently deleted message".into()));
                    }
                    BackendCommand::ReportSpam { folder, uid } => {
                        let folders = cache
                            .as_ref()
                            .map(|c| c.load_folders())
                            .unwrap_or_default();
                        let spam_folder =
                            resolve_special_folder("spam", &config.account.folder_aliases, &folders);
                        handle_archive_or_move(&event_tx, &folder, &uid, &spam_folder, cache.as_ref()).await;
                        if let Some(api) = gmail_api_for_config(&config) {
                            let _ = api.modify_message(&uid, &["SPAM"], &["INBOX"]).await;
                        }
                    }
                    BackendCommand::EmptyFolder { folder } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.save_envelopes(&folder, &[]);
                        }
                        let _ = event_tx.send(BackendEvent::EnvelopesLoaded {
                            folder,
                            envelopes: Vec::new(),
                        });
                    }
                    BackendCommand::Snooze {
                        folder,
                        uid,
                        wake_at_epoch,
                    } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.save_snoozed(&super::types::SnoozedItem {
                                folder: folder.clone(),
                                uid: uid.clone(),
                                wake_at_epoch,
                            });
                            let _ = event_tx.send(BackendEvent::SnoozedLoaded(c.load_snoozed()));
                        }
                        handle_archive(&event_tx, &folder, &uid, &config, cache.as_ref()).await;
                    }
                    BackendCommand::Unsnooze { folder, uid } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.delete_snoozed(&folder, &uid);
                            let _ = event_tx.send(BackendEvent::SnoozedLoaded(c.load_snoozed()));
                        }
                        let _ = event_tx.send(BackendEvent::SnoozeWoken { folder, uid });
                    }
                    BackendCommand::SetMute { uid, muted, .. } => {
                        if muted {
                            if let Some(api) = gmail_api_for_config(&config) {
                                let _ = api.modify_message(&uid, &[], &["INBOX"]).await;
                            }
                        }
                    }
                    BackendCommand::SetImportant { uid, important, .. } => {
                        if let Some(api) = gmail_api_for_config(&config) {
                            if important {
                                let _ = api.modify_message(&uid, &["IMPORTANT"], &[]).await;
                            } else {
                                let _ = api.modify_message(&uid, &[], &["IMPORTANT"]).await;
                            }
                        }
                    }
                    BackendCommand::SetStarType { uid, star, .. } => {
                        if let Some(api) = gmail_api_for_config(&config) {
                            if star.is_some() {
                                let _ = api.modify_message(&uid, &["STARRED"], &[]).await;
                            } else {
                                let _ = api.modify_message(&uid, &[], &["STARRED"]).await;
                            }
                        }
                    }
                    BackendCommand::ModifyLabels {
                        uid,
                        add,
                        remove,
                        ..
                    } => {
                        if let Some(api) = gmail_api_for_config(&config) {
                            let add_refs: Vec<&str> = add.iter().map(String::as_str).collect();
                            let rem_refs: Vec<&str> = remove.iter().map(String::as_str).collect();
                            let _ = api.modify_message(&uid, &add_refs, &rem_refs).await;
                        }
                    }
                    BackendCommand::CreateLabel {
                        name,
                        bg_color,
                        text_color,
                    } => {
                        let mut label = super::types::UserLabel {
                            id: name.to_lowercase().replace(' ', "_"),
                            name: name.clone(),
                            bg_color: bg_color.clone(),
                            text_color: text_color.clone(),
                            is_system: false,
                        };
                        if let Some(api) = gmail_api_for_config(&config) {
                            if let Ok(remote) = api
                                .create_label(&name, bg_color.as_deref(), text_color.as_deref())
                                .await
                            {
                                label.id = remote.id;
                            }
                        }
                        if let Some(c) = cache.as_ref() {
                            let _ = c.save_label(&label);
                            let _ = event_tx.send(BackendEvent::LabelsLoaded(c.load_labels()));
                        }
                    }
                    BackendCommand::DeleteLabel { id } => {
                        if let Some(api) = gmail_api_for_config(&config) {
                            let _ = api.delete_label(&id).await;
                        }
                        if let Some(c) = cache.as_ref() {
                            let _ = c.delete_label(&id);
                            let _ = event_tx.send(BackendEvent::LabelsLoaded(c.load_labels()));
                        }
                    }
                    BackendCommand::ScheduleSend(item) => {
                        if let Some(c) = cache.as_ref() {
                            let existing = c.load_scheduled_sends();
                            if existing.len() >= 100 {
                                let _ = event_tx.send(BackendEvent::Error(
                                    "Gmail limit reached: max 100 scheduled emails".into(),
                                ));
                            } else {
                                let _ = c.save_scheduled_send(&item);
                                let _ = event_tx.send(BackendEvent::ScheduledLoaded(
                                    c.load_scheduled_sends(),
                                ));
                                let _ = event_tx.send(BackendEvent::Status("Send scheduled".into()));
                            }
                        }
                    }
                    BackendCommand::CancelScheduledSend { id } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.delete_scheduled_send(id);
                            let _ = event_tx.send(BackendEvent::ScheduledLoaded(
                                c.load_scheduled_sends(),
                            ));
                        }
                    }
                    BackendCommand::SaveTemplate {
                        name,
                        subject,
                        body,
                    } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.save_template(&name, &subject, &body);
                            let _ = event_tx.send(BackendEvent::TemplatesLoaded(c.load_templates()));
                        }
                    }
                    BackendCommand::DeleteTemplate { id } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.delete_template(id);
                            let _ = event_tx.send(BackendEvent::TemplatesLoaded(c.load_templates()));
                        }
                    }
                    BackendCommand::SaveFilter(filter) => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.save_local_filter(&filter);
                            let _ = event_tx.send(BackendEvent::FiltersLoaded(
                                c.load_local_filters(),
                            ));
                        }
                    }
                    BackendCommand::DeleteFilter { id } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.delete_local_filter(id);
                            let _ = event_tx.send(BackendEvent::FiltersLoaded(
                                c.load_local_filters(),
                            ));
                        }
                    }
                    BackendCommand::SaveComposeDraft(draft) => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.save_compose_draft(&draft);
                            let _ = event_tx.send(BackendEvent::ComposeDraftsLoaded(
                                c.load_compose_drafts(),
                            ));
                        }
                    }
                    BackendCommand::DeleteComposeDraft { id } => {
                        if let Some(c) = cache.as_ref() {
                            let _ = c.delete_compose_draft(id);
                            let _ = event_tx.send(BackendEvent::ComposeDraftsLoaded(
                                c.load_compose_drafts(),
                            ));
                        }
                    }
                    BackendCommand::UpdateVacation(vac) => {
                        if let Some(api) = gmail_api_for_config(&config) {
                            let payload = super::gmail_api::GmailVacationSettings {
                                enable_auto_reply: vac.enabled,
                                response_subject: Some(vac.subject.clone()),
                                response_body_plain_text: Some(vac.body.clone()),
                                restrict_to_contacts: Some(vac.restrict_to_contacts),
                                restrict_to_domain: Some(vac.restrict_to_domain),
                                ..Default::default()
                            };
                            let _ = api.update_vacation(&payload).await;
                        }
                        let _ = event_tx.send(BackendEvent::VacationLoaded(vac));
                    }
                    BackendCommand::GetRawSource { folder, uid } => {
                        if let Some(c) = cache.as_ref() {
                            if let Some(raw) = c.load_raw_source(&folder, &uid) {
                                let _ = event_tx.send(BackendEvent::RawSourceLoaded {
                                    folder,
                                    uid,
                                    raw,
                                });
                                continue;
                            }
                        }
                        if let Some(ref imap) = imap_backend {
                            let single_id = SingleId::from(uid.clone());
                            let id = email::envelope::Id::from(&single_id);
                            if let Ok(Ok(msgs)) = tokio::time::timeout(
                                OP_TIMEOUT,
                                GetMessages::get_messages(imap, &folder, &id),
                            )
                            .await
                            {
                                if let Some(msg) = msgs.first() {
                                    if let Ok(raw_bytes) = msg.raw() {
                                        let raw = String::from_utf8_lossy(raw_bytes).into_owned();
                                        if let Some(c) = cache.as_ref() {
                                            let _ = c.save_raw_source(&folder, &uid, &raw);
                                        }
                                        let _ = event_tx.send(BackendEvent::RawSourceLoaded {
                                            folder,
                                            uid,
                                            raw,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    BackendCommand::ImportEml { raw_rfc5322 } => {
                        if let Some(api) = gmail_api_for_config(&config) {
                            match api.import_message(&raw_rfc5322).await {
                                Ok(_) => {
                                    let _ = event_tx.send(BackendEvent::Status("Imported .eml message".into()));
                                }
                                Err(e) => {
                                    let _ = event_tx.send(BackendEvent::Error(e.to_string()));
                                }
                            }
                        } else {
                            let _ = event_tx.send(BackendEvent::Error(
                                "Import requires an authenticated Gmail OAuth session".into(),
                            ));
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

    match crate::auth::oauth::refresh_access_token_with_tenant(
        &oauth_cfg.client_id,
        &oauth_cfg.client_secret,
        &oauth_cfg.provider,
        oauth_cfg.tenant_id.as_deref(),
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

#[allow(clippy::too_many_arguments)]
async fn attempt_reconnect(
    config: &Config,
    account_config: &std::sync::Arc<email::account::config::AccountConfig>,
    event_tx: &flume::Sender<BackendEvent>,
    imap_backend: &mut Option<Backend<ImapContext>>,
    smtp_backend: &mut Option<Backend<SmtpContextSync>>,
    conn_generation: &mut u64,
    smtp_tx: &flume::Sender<(u64, Option<Backend<SmtpContextSync>>)>,
    cache: Option<&EmailCache>,
    active_folder: &str,
    backoff_secs: &mut u64,
    explicit_tokens: Option<Tokens>,
) {
    let _ = event_tx.send(BackendEvent::Status("Connecting to IMAP…".into()));

    // Drop any previous account's connections before connecting the new one.
    *conn_generation += 1;
    *imap_backend = None;
    *smtp_backend = None;

    // Reload OAuth tokens only when OAuth is configured — never hijack password-based IMAP/SMTP accounts.
    let mut fresh_tokens = if !config.has_valid_oauth() {
        None
    } else if explicit_tokens.is_some() {
        explicit_tokens
    } else {
        let has_account = config.has_account();
        let config_email = config.account.email.clone();
        tokio::task::spawn_blocking(move || {
            if has_account {
                token_store::load_tokens(&config_email)
            } else {
                token_store::load_stored_email().and_then(|e| token_store::load_tokens(&e))
            }
        })
        .await
        .ok()
        .flatten()
    };

    let (imap_ctx, account_config_ref) =
        build_imap_context(config, account_config.clone(), fresh_tokens.as_ref());
    let mut build_res = match tokio::time::timeout(
        CONNECT_TIMEOUT,
        BackendBuilder::new(account_config_ref, imap_ctx).build(),
    )
    .await
    {
        Ok(res) => res.map_err(|e| e.to_string()),
        Err(_) => Err("IMAP connection timed out".to_string()),
    };

    // If IMAP connection failed and we have an OAuth refresh token, refresh and retry once.
    if build_res.is_err() {
        if let Some(refreshed) = try_refresh_tokens(config, fresh_tokens.as_ref(), event_tx).await {
            fresh_tokens = Some(refreshed);
            let (imap_ctx, account_config_ref) =
                build_imap_context(config, account_config.clone(), fresh_tokens.as_ref());
            build_res = match tokio::time::timeout(
                CONNECT_TIMEOUT,
                BackendBuilder::new(account_config_ref, imap_ctx).build(),
            )
            .await
            {
                Ok(res) => res.map_err(|e| e.to_string()),
                Err(_) => Err("IMAP connection timed out".to_string()),
            };
        }
    }

    match build_res {
        Ok(b) => {
            *imap_backend = Some(b);
            let _ = event_tx.send(BackendEvent::ConnectionReady);
            *backoff_secs = 1; // reset on success

            // Load folders & envelopes immediately; connect SMTP in the background.
            if let Some(imap) = imap_backend.as_ref() {
                handle_list_folders(imap, event_tx, cache).await;
                handle_list_envelopes(imap, event_tx, active_folder, cache).await;
            }

            let generation = *conn_generation;
            spawn_smtp_connect(
                generation,
                config.clone(),
                account_config.clone(),
                event_tx.clone(),
                fresh_tokens,
                smtp_tx.clone(),
            );

            if let Some(imap) = imap_backend.as_ref() {
                sync_state(imap, event_tx, cache, config).await;
            }
        }
        Err(e) => {
            let _ = event_tx.send(BackendEvent::Error(format!("IMAP connect failed: {e}")));
            // Exponential backoff, capped at MAX_BACKOFF
            *backoff_secs = (*backoff_secs * 2).min(MAX_BACKOFF);
        }
    }
}

// ── Send or Queue ──────────────────────────────────────────────────

async fn send_raw_smtp_or_queue(
    smtp: &Option<Backend<SmtpContextSync>>,
    tx: &flume::Sender<BackendEvent>,
    raw: &[u8],
    draft: &Draft,
    cache: Option<&EmailCache>,
) {
    if let Some(smtp) = smtp {
        match SendMessage::send_message(smtp, raw).await {
            Ok(()) => {
                let _ = tx.send(BackendEvent::EmailSent);
            }
            Err(e) => {
                let _ = tx.send(BackendEvent::Error(format!("Send failed, queuing draft: {e}")));
                if let Some(c) = cache {
                    let action = super::types::PendingAction::SendEmail(draft.clone());
                    let _ = c.save_pending_action(&action);
                    let _ = tx.send(BackendEvent::DraftQueued);
                }
            }
        }
    } else if let Some(c) = cache {
        let action = super::types::PendingAction::SendEmail(draft.clone());
        let _ = c.save_pending_action(&action);
        let _ = tx.send(BackendEvent::DraftQueued);
    } else {
        let _ = tx.send(BackendEvent::Error(
            "SMTP not configured and no cache available.".into(),
        ));
    }
}

fn guess_mime_from_filename(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".pdf") {
        "application/pdf"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".txt") || lower.ends_with(".log") {
        "text/plain"
    } else if lower.ends_with(".html") || lower.ends_with(".htm") {
        "text/html"
    } else if lower.ends_with(".csv") {
        "text/csv"
    } else if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".zip") {
        "application/zip"
    } else {
        "application/octet-stream"
    }
}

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
    match tokio::time::timeout(OP_TIMEOUT, ListFolders::list_folders(imap)).await {
        Ok(Ok(folders)) => {
            let names: Vec<String> = folders.iter().map(|f| f.name.clone()).collect();
            if let Some(c) = cache {
                let _ = c.save_folders(&names);
            }
            let _ = tx.send(BackendEvent::FoldersLoaded(names));
        }
        Ok(Err(e)) => {
            let _ = tx.send(BackendEvent::Error(format!("List folders failed: {e}")));
        }
        Err(_) => {
            let _ = tx.send(BackendEvent::Error("List folders timed out".into()));
        }
    }
}

async fn handle_list_envelopes<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    cache: Option<&EmailCache>,
) -> bool
where
    Backend<T>: ListEnvelopes,
{
    let opts = ListEnvelopesOptions {
        page: 0,
        page_size: ENVELOPE_PAGE_SIZE,
        ..Default::default()
    };
    match tokio::time::timeout(OP_TIMEOUT, ListEnvelopes::list_envelopes(imap, folder, opts)).await {
        Ok(Ok(envelopes)) => {
            let summaries = map_envelopes(&envelopes);
            if let Some(c) = cache {
                let _ = c.upsert_envelopes(folder, &summaries);
            }
            let _ = tx.send(BackendEvent::EnvelopesLoaded {
                folder: folder.to_string(),
                envelopes: summaries,
            });
            true
        }
        Ok(Err(e)) => {
            let msg = e.to_string();
            // Empty mailbox / out-of-bounds page 0 means 0 messages
            if msg.contains("out of bounds") {
                let _ = tx.send(BackendEvent::EnvelopesLoaded {
                    folder: folder.to_string(),
                    envelopes: Vec::new(),
                });
                true
            } else {
                let _ = tx.send(BackendEvent::Error(msg));
                false
            }
        }
        Err(_) => {
            let _ = tx.send(BackendEvent::Error("Sync timed out".into()));
            false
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
    match tokio::time::timeout(OP_TIMEOUT, ListEnvelopes::list_envelopes(imap, folder, opts)).await {
        Ok(Ok(envelopes)) => {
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
        Ok(Err(e)) => {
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
        Err(_) => {
            let _ = tx.send(BackendEvent::Error("Load older messages timed out".into()));
        }
    }
}

pub fn build_imap_search_query(query: &str) -> Option<SearchEmailsQuery> {
    let mut filter: Option<SearchEmailsFilterQuery> = None;
    for term in query
        .split_whitespace()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .take(6)
    {
        let term_filter = SearchEmailsFilterQuery::Or(
            Box::new(SearchEmailsFilterQuery::Subject(term.to_string())),
            Box::new(SearchEmailsFilterQuery::Or(
                Box::new(SearchEmailsFilterQuery::From(term.to_string())),
                Box::new(SearchEmailsFilterQuery::Or(
                    Box::new(SearchEmailsFilterQuery::To(term.to_string())),
                    Box::new(SearchEmailsFilterQuery::Body(term.to_string())),
                )),
            )),
        );
        filter = Some(match filter {
            Some(prev) => SearchEmailsFilterQuery::And(Box::new(prev), Box::new(term_filter)),
            None => term_filter,
        });
    }
    filter.map(|f| SearchEmailsQuery {
        filter: Some(f),
        sort: None,
    })
}

async fn handle_search_envelopes<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    query: &str,
    cache: Option<&EmailCache>,
    cached: Vec<(String, EnvelopeSummary)>,
) where
    Backend<T>: ListEnvelopes,
{
    let Some(search_query) = build_imap_search_query(query) else {
        let _ = tx.send(BackendEvent::SearchResults {
            query: query.to_string(),
            results: cached,
            from_server: true,
        });
        return;
    };

    let opts = ListEnvelopesOptions {
        page: 0,
        page_size: ENVELOPE_PAGE_SIZE,
        query: Some(search_query),
    };

    match tokio::time::timeout(OP_TIMEOUT, ListEnvelopes::list_envelopes(imap, folder, opts)).await {
        Ok(Ok(envelopes)) => {
            let summaries = map_envelopes(&envelopes);
            if let Some(c) = cache {
                let _ = c.upsert_envelopes(folder, &summaries);
            }

            let mut merged: Vec<(String, EnvelopeSummary)> =
                Vec::with_capacity(summaries.len() + cached.len());
            let mut seen = std::collections::HashSet::with_capacity(summaries.len() + cached.len());

            for env in summaries {
                if seen.insert((folder.to_string(), env.id.clone())) {
                    merged.push((folder.to_string(), env));
                }
            }
            for (f, env) in cached {
                if seen.insert((f.clone(), env.id.clone())) {
                    merged.push((f, env));
                }
            }

            merged.sort_by(|a, b| b.1.raw_date.cmp(&a.1.raw_date));

            let _ = tx.send(BackendEvent::SearchResults {
                query: query.to_string(),
                results: merged,
                from_server: true,
            });
        }
        Ok(Err(e)) => {
            let msg = e.to_string();
            if !msg.contains("out of bounds") {
                let _ = tx.send(BackendEvent::Error(format!("Search failed: {msg}")));
            }
            let _ = tx.send(BackendEvent::SearchResults {
                query: query.to_string(),
                results: cached,
                from_server: true,
            });
        }
        Err(_) => {
            let _ = tx.send(BackendEvent::Error("Search timed out".into()));
            let _ = tx.send(BackendEvent::SearchResults {
                query: query.to_string(),
                results: cached,
                from_server: true,
            });
        }
    }
}

/// Classify an envelope into a Gmail Inbox category tab using explicit labels first,
/// then sender/subject heuristics for standard IMAP folders.
pub fn classify_inbox_category(
    from: &str,
    subject: &str,
    labels: &[String],
) -> super::types::InboxCategory {
    use super::types::InboxCategory;
    for lbl in labels {
        if let Some(cat) = InboxCategory::from_label_or_name(lbl) {
            return cat;
        }
    }
    let from_l = from.to_ascii_lowercase();
    let subj_l = subject.to_ascii_lowercase();

    const SOCIAL_DOMAINS: &[&str] = &[
        "linkedin", "instagram", "facebook", "twitter", "x.com", "reddit", "discord", "twitch",
        "youtube", "tiktok", "pinterest", "snapchat",
    ];
    if SOCIAL_DOMAINS.iter().any(|d| from_l.contains(d)) {
        return InboxCategory::Social;
    }

    const FORUM_MARKERS: &[&str] = &[
        "groups.google.com",
        "discourse",
        "rust-lang.org",
        "mailing list",
        "forum",
        "listserv",
    ];
    if FORUM_MARKERS
        .iter()
        .any(|m| from_l.contains(m) || subj_l.contains(m))
    {
        return InboxCategory::Forums;
    }

    const PROMO_MARKERS: &[&str] = &[
        "sale",
        "promo",
        "discount",
        "% off",
        "newsletter",
        "deals",
        "offer",
        "indeed",
        "marketing",
        "special",
        "limited time",
        "countdown",
        "invited",
    ];
    if PROMO_MARKERS
        .iter()
        .any(|m| from_l.contains(m) || subj_l.contains(m))
    {
        return InboxCategory::Promotions;
    }

    const UPDATE_MARKERS: &[&str] = &[
        "receipt",
        "invoice",
        "order",
        "security alert",
        "verification",
        "login",
        "sign-in",
        "pin",
        "code",
        "github.com",
        "google play",
        "statement",
        "results",
        "supplementary",
        "noreply",
        "no-reply",
    ];
    if UPDATE_MARKERS
        .iter()
        .any(|m| from_l.contains(m) || subj_l.contains(m))
    {
        return InboxCategory::Updates;
    }

    InboxCategory::Primary
}

fn map_envelopes(envelopes: &email::envelope::Envelopes) -> Vec<EnvelopeSummary> {
    envelopes
        .iter()
        .map(|e| {
            let from = e.from.to_string();
            let category = classify_inbox_category(&from, &e.subject, &[]);
            EnvelopeSummary {
                id: e.id.clone(),
                from,
                to: e.to.to_string(),
                cc: String::new(),
                reply_to: String::new(),
                subject: e.subject.clone(),
                date: e.date.format("%Y-%m-%d").to_string(),
                raw_date: e.date.to_rfc3339(),
                message_id: e.message_id.clone(),
                is_read: e.flags.contains(&email::flag::Flag::Seen),
                category,
                ..Default::default()
            }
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
    match tokio::time::timeout(OP_TIMEOUT, GetMessages::get_messages(imap, folder, &id)).await {
        Ok(Ok(messages)) => {
            if let Some(msg) = messages.first() {
                if let (Some(c), Ok(raw_bytes)) = (cache, msg.raw()) {
                    let raw = String::from_utf8_lossy(raw_bytes);
                    let _ = c.save_raw_source(folder, uid, &raw);
                }
            }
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
        Ok(Err(e)) => {
            let _ = tx.send(BackendEvent::Error(e.to_string()));
        }
        Err(_) => {
            let _ = tx.send(BackendEvent::Error("Loading message timed out".into()));
        }
    }
}

pub fn extract_rich_body(parsed: &mail_parser::Message<'_>) -> String {
    use base64::Engine as _;
    use mail_parser::MimeHeaders as _;

    use crate::ui::rich_body::{
        AttachmentMeta, InlineImageData, MAX_INLINE_IMAGES, MAX_INLINE_IMAGE_BYTES,
        RichEmailPayload, mime_to_image_format, normalize_cid,
    };

    let text = parsed.body_text(0).map(|t| t.into_owned());
    let html = parsed.body_html(0).map(|h| h.into_owned());
    let html_lower = html.as_deref().map(|h| h.to_ascii_lowercase());

    let mut inline_images = Vec::new();
    let mut attachments = Vec::new();
    for (idx, part) in parsed.attachments().enumerate() {
        let mime = part
            .content_type()
            .map(|ct| match ct.subtype() {
                Some(sub) => format!("{}/{}", ct.ctype(), sub).to_ascii_lowercase(),
                None => ct.ctype().to_ascii_lowercase(),
            })
            .unwrap_or_else(|| "application/octet-stream".to_string());
        let raw_bytes = part.contents();
        let size_bytes = raw_bytes.len();
        let is_supported_image = mime_to_image_format(&mime).is_some();

        let cid_opt = part
            .content_id()
            .map(normalize_cid)
            .filter(|s| !s.is_empty());

        let mut stored_inline = false;
        if is_supported_image
            && !raw_bytes.is_empty()
            && size_bytes <= MAX_INLINE_IMAGE_BYTES
            && inline_images.len() < MAX_INLINE_IMAGES
        {
            let cid = cid_opt
                .clone()
                .or_else(|| part.attachment_name().map(|n| n.to_lowercase()))
                .unwrap_or_else(|| format!("att-{}", inline_images.len()));
            let b64 = base64::engine::general_purpose::STANDARD.encode(raw_bytes);
            inline_images.push(InlineImageData {
                cid,
                mime: mime.clone(),
                base64: b64,
                filename: part.attachment_name().map(|s| s.to_string()),
            });
            stored_inline = true;
        }

        let is_explicit_attachment = part
            .content_disposition()
            .is_some_and(|d| d.is_attachment());
        let referenced_in_html = cid_opt.as_ref().is_some_and(|cid| {
            html_lower
                .as_deref()
                .is_some_and(|h| h.contains(&format!("cid:{cid}")))
        });

        // Include every explicit attachment, every non-HTML-referenced part (e.g. inline PDFs or
        // attached photos), and any oversized inline image that couldn't be embedded inline.
        let include_in_attachment_list =
            is_explicit_attachment || !referenced_in_html || (is_supported_image && !stored_inline);

        if include_in_attachment_list {
            let filename = part
                .attachment_name()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_attachment_filename(idx + 1, &mime));
            attachments.push(AttachmentMeta {
                index: idx,
                filename,
                mime,
                size_bytes,
                content_id: cid_opt,
            });
        }
    }

    let auth_results = parsed
        .header_raw("Authentication-Results")
        .map(super::gmail_api::parse_authentication_results);
    let unsubscribe = super::gmail_api::parse_list_unsubscribe(
        parsed.header_raw("List-Unsubscribe"),
        parsed.header_raw("List-Unsubscribe-Post"),
    );
    let mut calendar_invite = None;
    for part in parsed.parts.iter() {
        let is_ics = part
            .content_type()
            .is_some_and(|ct| ct.ctype().eq_ignore_ascii_case("text") && ct.subtype().is_some_and(|s| s.eq_ignore_ascii_case("calendar")))
            || part
                .attachment_name()
                .is_some_and(|n| n.to_ascii_lowercase().ends_with(".ics"));
        if is_ics {
            let txt = String::from_utf8_lossy(part.contents());
            if let Some(inv) = super::gmail_api::parse_ics_invite(&txt) {
                calendar_invite = Some(inv);
                break;
            }
        }
    }

    RichEmailPayload {
        html,
        text: text.or_else(|| {
            if attachments.is_empty() && inline_images.is_empty() {
                Some("(empty message)".into())
            } else {
                None
            }
        }),
        inline_images,
        attachments,
        attachments_parsed: true,
        auth_results,
        unsubscribe,
        calendar_invite,
    }
    .encode()
}

fn gmail_api_for_config(config: &Config) -> Option<super::gmail_api::GmailApiClient> {
    if !config.has_account() {
        return None;
    }
    let tokens = token_store::load_tokens(&config.account.email)?;
    if tokens.access_token.trim().is_empty() {
        return None;
    }
    Some(super::gmail_api::GmailApiClient::new(tokens.access_token))
}

async fn handle_archive_or_move(
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    uid: &str,
    target_folder: &str,
    cache: Option<&EmailCache>,
) {
    if let Some(c) = cache {
        let _ = c.save_pending_action(&super::types::PendingAction::Move {
            uid: uid.to_string(),
            folder: folder.to_string(),
            target_folder: target_folder.to_string(),
        });
        let _ = c.delete_message(folder, uid);
    }
    let _ = tx.send(BackendEvent::Status(format!("Moved to {target_folder}")));
}

async fn process_due_snoozes_and_scheduled(
    smtp_backend: &Option<Backend<SmtpContextSync>>,
    tx: &flume::Sender<BackendEvent>,
    cache: Option<&EmailCache>,
) {
    let Some(c) = cache else {
        return;
    };
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let snoozed = c.load_snoozed();
    let mut snooze_changed = false;
    for item in snoozed {
        if item.wake_at_epoch <= now_epoch {
            let _ = c.delete_snoozed(&item.folder, &item.uid);
            let _ = tx.send(BackendEvent::SnoozeWoken {
                folder: item.folder,
                uid: item.uid,
            });
            snooze_changed = true;
        }
    }
    if snooze_changed {
        let _ = tx.send(BackendEvent::SnoozedLoaded(c.load_snoozed()));
    }

    let scheduled = c.load_scheduled_sends();
    let mut sched_changed = false;
    for item in scheduled {
        if item.send_at_epoch <= now_epoch {
            let draft = Draft {
                from: item.from.clone(),
                to: item.to.clone(),
                subject: item.subject.clone(),
                body: item.body.clone(),
            };
            handle_send_or_queue(smtp_backend, tx, &draft, Some(c)).await;
            let _ = c.delete_scheduled_send(item.id);
            sched_changed = true;
        }
    }
    if sched_changed {
        let _ = tx.send(BackendEvent::ScheduledLoaded(c.load_scheduled_sends()));
    }
}

fn default_attachment_filename(one_based_index: usize, mime: &str) -> String {
    let ext = match mime {
        "application/pdf" => "pdf",
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "text/html" => "html",
        "application/zip" => "zip",
        "application/json" => "json",
        _ => "bin",
    };
    format!("attachment-{one_based_index}.{ext}")
}

pub fn sanitize_attachment_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', ' ']);
    if trimmed.is_empty() {
        "attachment.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

fn unique_download_path(dir: &std::path::Path, filename: &str) -> std::path::PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = std::path::Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("attachment");
    let ext = path.extension().and_then(|e| e.to_str());
    for n in 1..10_000 {
        let numbered = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        let p = dir.join(numbered);
        if !p.exists() {
            return p;
        }
    }
    dir.join(filename)
}

async fn handle_download_attachment<T: BackendContext>(
    imap: &Backend<T>,
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    uid: &str,
    attachment_index: usize,
    filename: &str,
    open_after_save: bool,
) where
    Backend<T>: GetMessages,
{
    use mail_parser::MimeHeaders as _;

    let single_id = SingleId::from(uid.to_string());
    let id = email::envelope::Id::from(&single_id);
    let messages = match tokio::time::timeout(OP_TIMEOUT, GetMessages::get_messages(imap, folder, &id)).await {
        Ok(Ok(msgs)) => msgs,
        Ok(Err(e)) => {
            let _ = tx.send(BackendEvent::Error(format!("Attachment download failed: {e}")));
            return;
        }
        Err(_) => {
            let _ = tx.send(BackendEvent::Error("Attachment download timed out".into()));
            return;
        }
    };

    let Some(msg) = messages.first() else {
        let _ = tx.send(BackendEvent::Error("Message not found on server".into()));
        return;
    };
    let Ok(parsed) = msg.parsed() else {
        let _ = tx.send(BackendEvent::Error("Could not parse message for attachment".into()));
        return;
    };

    let part = parsed.attachments().nth(attachment_index).or_else(|| {
        parsed
            .attachments()
            .find(|p| p.attachment_name() == Some(filename))
    });
    let Some(part) = part else {
        let _ = tx.send(BackendEvent::Error(format!(
            "Attachment \"{filename}\" not found in message"
        )));
        return;
    };

    let safe_name = sanitize_attachment_filename(
        part.attachment_name()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(filename),
    );
    let download_dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir);
    let _ = std::fs::create_dir_all(&download_dir);
    let dest = unique_download_path(&download_dir, &safe_name);

    if let Err(e) = std::fs::write(&dest, part.contents()) {
        let _ = tx.send(BackendEvent::Error(format!(
            "Could not save \"{safe_name}\": {e}"
        )));
        return;
    }

    let mut opened = false;
    if open_after_save {
        if crate::open_external(&dest).is_ok() {
            opened = true;
        }
    }

    let _ = tx.send(BackendEvent::AttachmentSaved {
        filename: safe_name,
        path: dest.to_string_lossy().to_string(),
        opened,
    });
}

async fn handle_set_read(
    imap: Option<&Backend<ImapContext>>,
    cache: Option<&EmailCache>,
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    uid: &str,
    is_read: bool,
) {
    if let Some(c) = cache {
        let _ = c.set_envelope_read(folder, uid, is_read);
    }
    let Some(imap) = imap else {
        return;
    };
    let env_id = email::envelope::Id::from(&SingleId::from(uid));
    let flags = Flags::from_iter(vec![Flag::Seen]);
    let res = if is_read {
        tokio::time::timeout(OP_TIMEOUT, AddFlags::add_flags(imap, folder, &env_id, &flags)).await
    } else {
        tokio::time::timeout(
            OP_TIMEOUT,
            RemoveFlags::remove_flags(imap, folder, &env_id, &flags),
        )
        .await
    };
    match res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            let _ = tx.send(BackendEvent::Error(format!("Update read flag failed: {e}")));
        }
        Err(_) => {
            let _ = tx.send(BackendEvent::Error("Update read flag timed out".into()));
        }
    }
}

/// Resolve a logical special folder (`"archive"` or `"trash"`) against explicit aliases and known IMAP folders.
pub fn resolve_special_folder(
    logical: &str,
    aliases: &std::collections::HashMap<String, String>,
    folders: &[String],
) -> String {
    if let Some(alias) = aliases.get(logical) {
        if let Some(real) = folders.iter().find(|f| f.eq_ignore_ascii_case(alias)) {
            return real.clone();
        }
        return alias.clone();
    }

    let candidates: &[&str] = match logical {
        "archive" => &["Archive", "[Gmail]/All Mail", "[Google Mail]/All Mail", "All Mail"],
        "sent" => &[
            "Sent",
            "Sent Items",
            "[Gmail]/Sent Mail",
            "[Google Mail]/Sent Mail",
            "Sent Messages",
        ],
        "spam" => &[
            "Spam",
            "Junk",
            "Junk Email",
            "[Gmail]/Spam",
            "[Google Mail]/Spam",
        ],
        "trash" => &[
            "Trash",
            "[Gmail]/Trash",
            "[Gmail]/Bin",
            "[Google Mail]/Trash",
            "[Google Mail]/Bin",
            "Deleted Items",
            "Bin",
        ],
        _ => &[],
    };

    for candidate in candidates {
        if let Some(real) = folders.iter().find(|f| f.eq_ignore_ascii_case(candidate)) {
            return real.clone();
        }
    }

    candidates.first().copied().unwrap_or(logical).to_string()
}

async fn handle_archive(
    tx: &flume::Sender<BackendEvent>,
    folder: &str,
    uid: &str,
    config: &Config,
    cache: Option<&EmailCache>,
) {
    if let Some(c) = cache {
        let folders = c.load_folders();
        let archive_folder =
            resolve_special_folder("archive", &config.account.folder_aliases, &folders);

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
            let _ = tx.send(BackendEvent::Status(format!(
                "Archived to {} (pending sync)",
                archive_folder
            )));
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
    if let Some(c) = cache {
        let folders = c.load_folders();
        let trash_folder =
            resolve_special_folder("trash", &config.account.folder_aliases, &folders);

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
    config: &Config,
) where
    Backend<T>: AddFlags + DeleteMessages + MoveMessages + ListFolders,
{
    if let Some(c) = cache {
        let actions = c.load_pending_actions();
        if actions.is_empty() { return; }

        let _ = tx.send(BackendEvent::Status(format!("Syncing {} pending action(s)…", actions.len())));
        let cached_folders = c.load_folders();

        let mut any_errors = false;
        for (id, action) in actions {
            match action {
                super::types::PendingAction::Move { ref uid, ref folder, ref target_folder } => {
                    let actual_target = if let Some(real_folder) =
                        cached_folders.iter().find(|f| f.eq_ignore_ascii_case(target_folder))
                    {
                        real_folder.clone()
                    } else if target_folder.eq_ignore_ascii_case("Archive") {
                        resolve_special_folder(
                            "archive",
                            &config.account.folder_aliases,
                            &cached_folders,
                        )
                    } else if target_folder.eq_ignore_ascii_case("Trash") {
                        resolve_special_folder(
                            "trash",
                            &config.account.folder_aliases,
                            &cached_folders,
                        )
                    } else {
                        target_folder.clone()
                    };

                    let env_id = email::envelope::Id::from(&SingleId::from(uid.as_str()));
                    match tokio::time::timeout(
                        OP_TIMEOUT,
                        MoveMessages::move_messages(imap, folder, &actual_target, &env_id),
                    )
                    .await
                    {
                        Ok(Ok(())) => {
                            let _ = c.delete_pending_action(id);
                        }
                        Ok(Err(e)) => {
                            let _ = tx.send(BackendEvent::Error(format!("Sync failed (Move to {actual_target}): {e}")));
                            any_errors = true;
                        }
                        Err(_) => {
                            let _ = tx.send(BackendEvent::Error(format!("Sync timed out (Move to {actual_target})")));
                            any_errors = true;
                        }
                    }
                }
                super::types::PendingAction::Delete { ref uid, ref folder } => {
                    let env_id = email::envelope::Id::from(&SingleId::from(uid.as_str()));
                    let flags = Flags::from_iter(vec![Flag::Deleted]);
                    let flagged = matches!(
                        tokio::time::timeout(OP_TIMEOUT, AddFlags::add_flags(imap, folder, &env_id, &flags)).await,
                        Ok(Ok(()))
                    );
                    if flagged {
                        let deleted = matches!(
                            tokio::time::timeout(OP_TIMEOUT, DeleteMessages::delete_messages(imap, folder, &env_id)).await,
                            Ok(Ok(()))
                        );
                        if deleted {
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

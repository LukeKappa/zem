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

use crate::auth::token_store;
use crate::auth::token_store::Tokens;
use crate::config::Config;

use super::cache::EmailCache;
use super::connection::{build_account_config, build_imap_context, build_smtp_backend};
use super::types::{BackendCommand, BackendEvent, EnvelopeSummary};

/// Main async worker loop that processes commands from the UI.
/// `initial_tokens` are pre-loaded from the keyring BEFORE the async runtime started.
/// `cache` is the local SQLite email cache (optional — gracefully degrades if None).
pub async fn worker_loop(
    config: Config,
    cmd_rx: flume::Receiver<BackendCommand>,
    event_tx: flume::Sender<BackendEvent>,
    initial_tokens: Option<Tokens>,
    cache: Option<EmailCache>,
) {
    let account_config = build_account_config(&config);

    // Initial connection attempt (may fail if no tokens yet)
    let (imap_ctx, account_config_ref) =
        build_imap_context(&config, account_config.clone(), initial_tokens.as_ref());
    let mut imap_backend = BackendBuilder::new(account_config_ref, imap_ctx)
        .build()
        .await
        .ok(); // ignore error on initial startup, will reconnect later

    let mut smtp_backend =
        build_smtp_backend(&config, account_config.clone(), &event_tx, initial_tokens.as_ref())
            .await;

    if imap_backend.is_some() {
        let _ = event_tx.send(BackendEvent::ConnectionReady);
        handle_list_folders(imap_backend.as_ref().unwrap(), &event_tx, cache.as_ref()).await;
    } else {
        // No IMAP connection yet — serve cached data if available
        if let Some(c) = cache.as_ref() {
            let cached_folders = c.load_folders();
            if !cached_folders.is_empty() {
                let _ = event_tx.send(BackendEvent::FoldersLoaded(cached_folders));
            }
        }
    }

    // Process commands
    let mut sync_interval = tokio::time::interval(std::time::Duration::from_secs(600));

    loop {
        tokio::select! {
            _ = sync_interval.tick() => {
                if let Some(ref imap) = imap_backend {
                    sync_state(imap, &event_tx, cache.as_ref()).await;
                }
            }
            cmd_res = cmd_rx.recv_async() => {
                let cmd = match cmd_res {
                    Ok(c) => c,
                    Err(_) => break, // channel closed
                };
                match cmd {
                    BackendCommand::Reconnect => {
                        let _ = event_tx.send(BackendEvent::Status("connecting…".into()));

                        // Reload tokens from keyring — must use spawn_blocking
                        // because keyring/zbus cannot run inside an async runtime.
                        let config_email = config.account.email.clone();
                        let fresh_tokens = tokio::task::spawn_blocking(move || {
                            let email = token_store::load_stored_email()
                                .unwrap_or(config_email);
                            token_store::load_tokens(&email)
                        })
                        .await
                        .ok()
                        .flatten();

                        let (imap_ctx, account_config_ref) =
                            build_imap_context(&config, account_config.clone(), fresh_tokens.as_ref());
                        match BackendBuilder::new(account_config_ref, imap_ctx)
                            .build()
                            .await
                        {
                            Ok(b) => {
                                imap_backend = Some(b);
                                smtp_backend = build_smtp_backend(
                                    &config,
                                    account_config.clone(),
                                    &event_tx,
                                    fresh_tokens.as_ref(),
                                )
                                .await;
                                let _ = event_tx.send(BackendEvent::ConnectionReady);
                                handle_list_folders(
                                    imap_backend.as_ref().unwrap(),
                                    &event_tx,
                                    cache.as_ref(),
                                )
                                .await;
                            }
                            Err(e) => {
                                let _ = event_tx.send(BackendEvent::Error(format!(
                                    "IMAP reconnect failed: {e}"
                                )));
                            }
                        }
                    }
                    BackendCommand::ListFolders => {
                        // Cache-first: serve cached immediately, then refresh from IMAP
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
                        // Cache-first: serve cached immediately, then refresh from IMAP
                        if let Some(c) = cache.as_ref() {
                            let cached = c.load_envelopes(&folder);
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
                    BackendCommand::GetMessage { folder, uid } => {
                        // Cache-first: serve cached body if available, skip IMAP
                        if let Some(c) = cache.as_ref() {
                            if let Some(body) = c.load_message(&folder, &uid) {
                                let _ = event_tx.send(BackendEvent::MessageLoaded {
                                    folder: folder.clone(),
                                    uid: uid.clone(),
                                    body,
                                });
                                continue; // message bodies don't change — skip IMAP
                            }
                        }
                        if let Some(ref imap) = imap_backend {
                            handle_get_message(imap, &event_tx, &folder, &uid, cache.as_ref()).await;
                        }
                    }
                    BackendCommand::SendEmail {
                        from,
                        to,
                        subject,
                        body,
                    } => {
                        handle_send_email(&smtp_backend, &event_tx, &from, &to, &subject, &body).await;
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
                        } else {
                            let _ = event_tx.send(BackendEvent::Error("Cannot sync: offline".into()));
                        }
                    }
                }
            }
        }
    }
}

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
        page_size: usize::MAX,
        ..Default::default()
    };
    match ListEnvelopes::list_envelopes(imap, folder, opts).await {
        Ok(envelopes) => {
            let summaries: Vec<EnvelopeSummary> = envelopes
                .iter()
                .map(|e| EnvelopeSummary {
                    id: e.id.clone(),
                    from: e.from.to_string(),
                    subject: e.subject.clone(),
                    date: e.date.format("%Y-%m-%d").to_string(),
                    is_read: e.flags.contains(&email::flag::Flag::Seen),
                })
                .collect();
            if let Some(c) = cache {
                let _ = c.save_envelopes(folder, &summaries);
            }
            let _ = tx.send(BackendEvent::EnvelopesLoaded {
                folder: folder.to_string(),
                envelopes: summaries,
            });
        }
        Err(e) => {
            let _ = tx.send(BackendEvent::Error(e.to_string()));
        }
    }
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
                .and_then(|msg| {
                    msg.parsed()
                        .ok()
                        .and_then(|p: &_| p.body_text(0).map(|t| t.into_owned()))
                })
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

async fn handle_send_email(
    smtp: &Option<Backend<SmtpContextSync>>,
    tx: &flume::Sender<BackendEvent>,
    from: &str,
    to: &str,
    subject: &str,
    body: &str,
) {
    if let Some(smtp) = smtp {
        let raw = format!(
            "From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{body}"
        );
        match SendMessage::send_message(smtp, raw.as_bytes()).await {
            Ok(()) => {
                let _ = tx.send(BackendEvent::EmailSent);
            }
            Err(e) => {
                let _ = tx.send(BackendEvent::Error(format!("Send failed: {e}")));
            }
        }
    } else {
        let _ = tx.send(BackendEvent::Error(
            "SMTP not configured. Add [smtp] section to config.".into(),
        ));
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
        let action = crate::backend::types::PendingAction::Move {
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
            crate::backend::types::PendingAction::Delete {
                uid: uid.to_string(),
                folder: folder.to_string(),
            }
        } else {
            crate::backend::types::PendingAction::Move {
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

        let _ = tx.send(BackendEvent::Status("Syncing pending actions...".into()));

        let mut any_errors = false;
        for (id, action) in actions {
            match action {
                crate::backend::types::PendingAction::Move { ref uid, ref folder, ref target_folder } => {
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
                crate::backend::types::PendingAction::Delete { ref uid, ref folder } => {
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
            }
        }
        
        if any_errors {
            let _ = tx.send(BackendEvent::Status("Sync completed with errors".into()));
        } else {
            let _ = tx.send(BackendEvent::Status("Sync complete".into()));
        }
    }
}

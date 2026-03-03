use email::backend::context::BackendContext;
use email::backend::BackendBuilder;
use email::envelope::list::{ListEnvelopes, ListEnvelopesOptions};
use email::envelope::SingleId;
use email::folder::list::ListFolders;
use email::message::get::GetMessages;
use email::message::send::SendMessage;
use email::smtp::SmtpContextSync;
use email::backend::Backend;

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
    while let Ok(cmd) = cmd_rx.recv_async().await {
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
        page_size: 50,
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

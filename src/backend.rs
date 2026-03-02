use std::sync::Arc;

use email::account::config::{passwd::PasswordConfig, AccountConfig as LibAccountConfig};
use email::backend::{Backend, BackendBuilder};
use email::envelope::list::ListEnvelopes;
use email::envelope::list::ListEnvelopesOptions;
use email::envelope::SingleId;
use email::folder::list::ListFolders;
use email::imap::config::{ImapAuthConfig, ImapConfig as LibImapConfig};
use email::imap::ImapContextBuilder;
use email::message::get::GetMessages;
use email::message::send::SendMessage;
use email::smtp::config::{SmtpAuthConfig, SmtpConfig as LibSmtpConfig};
use email::smtp::{SmtpContextBuilder, SmtpContextSync};
use secret::Secret;

use crate::config::Config;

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
    Error(String),
}

/// Channel-based async backend service.
/// Runs a dedicated tokio runtime in a background thread.
pub struct BackendService {
    pub cmd_tx: flume::Sender<BackendCommand>,
    pub event_rx: flume::Receiver<BackendEvent>,
}

impl BackendService {
    pub fn start(config: Config) -> Self {
        let (cmd_tx, cmd_rx) = flume::unbounded::<BackendCommand>();
        let (event_tx, event_rx) = flume::unbounded::<BackendEvent>();

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");

            rt.block_on(async move {
                worker_loop(config, cmd_rx, event_tx).await;
            });
        });

        Self { cmd_tx, event_rx }
    }
}

// ---- Internal worker ----

async fn worker_loop(
    config: Config,
    cmd_rx: flume::Receiver<BackendCommand>,
    event_tx: flume::Sender<BackendEvent>,
) {
    // Build email-lib AccountConfig
    let mut lib_account = LibAccountConfig::default();
    lib_account.name = config.account.name.clone();
    lib_account.email = config.account.email.clone();
    let account_config = Arc::new(lib_account);

    // Build IMAP config
    let imap_config = Arc::new(LibImapConfig {
        host: config.imap.host.clone(),
        port: config.imap.port,
        login: config.imap.login.clone(),
        auth: ImapAuthConfig::Password(PasswordConfig(Secret::new_raw(
            config.imap.password.clone(),
        ))),
        ..Default::default()
    });

    // Build IMAP backend
    let imap_ctx = ImapContextBuilder::new(account_config.clone(), imap_config);
    let imap_backend = match BackendBuilder::new(account_config.clone(), imap_ctx)
        .build()
        .await
    {
        Ok(b) => b,
        Err(e) => {
            let _ = event_tx.send(BackendEvent::Error(format!("IMAP connect failed: {e}")));
            return;
        }
    };

    // Optionally build SMTP backend
    let smtp_backend: Option<Backend<SmtpContextSync>> = if let Some(smtp_cfg) = &config.smtp
    {
        let smtp_config = Arc::new(LibSmtpConfig {
            host: smtp_cfg.host.clone(),
            port: smtp_cfg.port,
            login: smtp_cfg.login.clone(),
            auth: SmtpAuthConfig::Password(PasswordConfig(Secret::new_raw(
                smtp_cfg.password.clone(),
            ))),
            ..Default::default()
        });

        let smtp_ctx = SmtpContextBuilder::new(account_config.clone(), smtp_config);
        match BackendBuilder::new(account_config.clone(), smtp_ctx)
            .build()
            .await
        {
            Ok(b) => Some(b),
            Err(e) => {
                // Non-fatal: log but continue without SMTP
                let _ = event_tx.send(BackendEvent::Error(format!(
                    "SMTP connect failed (sending disabled): {e}"
                )));
                None
            }
        }
    } else {
        None
    };

    let _ = event_tx.send(BackendEvent::ConnectionReady);

    // Auto-load folders on startup
    match ListFolders::list_folders(&imap_backend).await {
        Ok(folders) => {
            let names: Vec<String> = folders.iter().map(|f| f.name.clone()).collect();
            let _ = event_tx.send(BackendEvent::FoldersLoaded(names));
        }
        Err(e) => {
            let _ = event_tx.send(BackendEvent::Error(format!("List folders failed: {e}")));
        }
    }

    // Process commands
    while let Ok(cmd) = cmd_rx.recv_async().await {
        match cmd {
            BackendCommand::ListFolders => {
                match ListFolders::list_folders(&imap_backend).await {
                    Ok(folders) => {
                        let names: Vec<String> = folders.iter().map(|f| f.name.clone()).collect();
                        let _ = event_tx.send(BackendEvent::FoldersLoaded(names));
                    }
                    Err(e) => {
                        let _ = event_tx.send(BackendEvent::Error(e.to_string()));
                    }
                }
            }

            BackendCommand::ListEnvelopes { folder } => {
                let opts = ListEnvelopesOptions {
                    page: 0,
                    page_size: 50,
                    ..Default::default()
                };
                match ListEnvelopes::list_envelopes(&imap_backend, &folder, opts).await {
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
                        let _ = event_tx.send(BackendEvent::EnvelopesLoaded {
                            folder,
                            envelopes: summaries,
                        });
                    }
                    Err(e) => {
                        let _ = event_tx.send(BackendEvent::Error(e.to_string()));
                    }
                }
            }

            BackendCommand::GetMessage { folder, uid } => {
                let single_id = SingleId::from(uid.clone());
                let id = email::envelope::Id::from(&single_id);
                match GetMessages::get_messages(&imap_backend, &folder, &id).await {
                    Ok(messages) => {
                        let body = messages
                            .first()
                            .and_then(|msg| {
                                msg.parsed()
                                    .ok()
                                    .and_then(|p: &_| {
                                        p.body_text(0).map(|t| t.into_owned())
                                    })
                            })
                            .unwrap_or_else(|| "(could not parse message body)".into());

                        let _ = event_tx.send(BackendEvent::MessageLoaded { folder, uid, body });
                    }
                    Err(e) => {
                        let _ = event_tx.send(BackendEvent::Error(e.to_string()));
                    }
                }
            }

            BackendCommand::SendEmail { from, to, subject, body } => {
                if let Some(smtp) = &smtp_backend {
                    // Build a minimal RFC 5322 message
                    let raw = format!(
                        "From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{body}"
                    );
                    match SendMessage::send_message(smtp, raw.as_bytes()).await {
                        Ok(()) => {
                            let _ = event_tx.send(BackendEvent::EmailSent);
                        }
                        Err(e) => {
                            let _ = event_tx.send(BackendEvent::Error(format!("Send failed: {e}")));
                        }
                    }
                } else {
                    let _ = event_tx.send(BackendEvent::Error(
                        "SMTP not configured. Add [smtp] section to config.".into(),
                    ));
                }
            }
        }
    }
}

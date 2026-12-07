use flume::{Receiver, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use zem::backend::cache::EmailCache;
use zem::backend::types::{BackendCommand, BackendEvent, EnvelopeSummary, PendingAction};
use zem::backend::worker::worker_loop;
use zem::config::{AccountSection, Config, ImapSection, SmtpSection};

static DB_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Helper to set up a headless worker loop in offline/invalid config mode
async fn setup_worker_offline() -> (Sender<BackendCommand>, Receiver<BackendEvent>, EmailCache) {
    let seq = DB_COUNTER.fetch_add(1, Ordering::Relaxed);
    let db_name = format!(
        "zem_test_{}_{}_{}.db",
        std::process::id(),
        seq,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let db_path = std::env::temp_dir().join(db_name);
    
    // We open two connections to the same file. One for the test runner, one for the worker.
    let cache_for_test = EmailCache::open_path(&db_path).unwrap();
    let cache_for_worker = EmailCache::open_path(&db_path).unwrap();

    let (cmd_tx, cmd_rx) = flume::unbounded();
    let (event_tx, event_rx) = flume::unbounded();

    let config = Config {
        account: AccountSection {
            name: "Test".into(),
            email: "test@example.com".into(),
            folder_aliases: Default::default(),
        },
        imap: ImapSection {
            host: "invalid.domain.that.doesnt.exist".into(), // guarantees offline
            port: 993,
            encryption: zem::config::EncryptionMode::Tls,
            login: "test".into(),
            password_command: Some("echo pass".into()),
        },
        smtp: Some(SmtpSection {
            host: "invalid.domain".into(),
            port: 465,
            encryption: zem::config::EncryptionMode::Tls,
            login: "test".into(),
            password_command: Some("echo pass".into()),
        }),
        oauth: None,
        preferences: Default::default(),
    };

    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            worker_loop(config, cmd_rx, event_tx, None, Some(cache_for_worker)).await;
        });
    });

    (cmd_tx, event_rx, cache_for_test)
}

#[tokio::test]
async fn test_list_folders_serves_cache_first() {
    let (cmd_tx, event_rx, cache) = setup_worker_offline().await;
    cache.save_folders(&["INBOX".into(), "Sent".into()]).unwrap();

    cmd_tx.send(BackendCommand::ListFolders).unwrap();

    // The worker should emit FoldersLoaded from cache. Ignore Error events.
    let mut found = false;
    while let Ok(Ok(event)) = tokio::time::timeout(Duration::from_millis(500), event_rx.recv_async()).await {
        match event {
            BackendEvent::FoldersLoaded(folders) => {
                assert_eq!(folders.len(), 2);
                assert!(folders.contains(&"INBOX".into()));
                found = true;
                break;
            }
            BackendEvent::Error(_) => continue,
            _ => panic!("Expected FoldersLoaded, got {:?}", event),
        }
    }
    assert!(found, "Did not receive FoldersLoaded event");
}

#[tokio::test]
async fn test_list_envelopes_serves_cache_first() {
    let (cmd_tx, event_rx, cache) = setup_worker_offline().await;
    let env = EnvelopeSummary {
        id: "1".into(),
        from: "A".into(),
        to: "B".into(),
        cc: "".into(),
        reply_to: "".into(),
        subject: "S".into(),
        date: "D".into(),
        raw_date: "0".into(),
        message_id: "".into(),
        is_read: false,
        ..Default::default()
    };
    cache.save_envelopes("INBOX", &[env]).unwrap();

    cmd_tx.send(BackendCommand::ListEnvelopes { folder: "INBOX".into() }).unwrap();

    // Should emit EnvelopesLoaded immediately
    let mut found = false;
    while let Ok(Ok(event)) = tokio::time::timeout(Duration::from_millis(500), event_rx.recv_async()).await {
        match event {
            BackendEvent::EnvelopesLoaded { folder, envelopes } => {
                assert_eq!(folder, "INBOX");
                assert_eq!(envelopes.len(), 1);
                assert_eq!(envelopes[0].id, "1");
                found = true;
                break;
            }
            BackendEvent::Error(_) | BackendEvent::FoldersLoaded(_) => continue,
            _ => panic!("Expected EnvelopesLoaded, got {:?}", event),
        }
    }
    assert!(found, "Did not receive EnvelopesLoaded event");
}

#[tokio::test]
async fn test_get_message_cache_hit_skips_imap() {
    let (cmd_tx, event_rx, cache) = setup_worker_offline().await;
    cache.save_message("INBOX", "1", "body-content").unwrap();

    cmd_tx.send(BackendCommand::GetMessage { folder: "INBOX".into(), uid: "1".into() }).unwrap();

    let mut found = false;
    while let Ok(Ok(event)) = tokio::time::timeout(Duration::from_millis(500), event_rx.recv_async()).await {
        match event {
            BackendEvent::MessageLoaded { folder, uid, body } => {
                assert_eq!(folder, "INBOX");
                assert_eq!(uid, "1");
                assert_eq!(body, "body-content");
                found = true;
                break;
            }
            BackendEvent::Error(_) | BackendEvent::FoldersLoaded(_) => continue,
            _ => panic!("Expected MessageLoaded, got {:?}", event),
        }
    }
    assert!(found, "Did not receive MessageLoaded event");
}

#[tokio::test]
async fn test_archive_saves_pending_action() {
    let (cmd_tx, _event_rx, cache) = setup_worker_offline().await;
    
    // Send Archive command
    cmd_tx.send(BackendCommand::Archive { folder: "INBOX".into(), uid: "100".into() }).unwrap();

    // Wait up to 3s for worker to finish initial offline check and process the command
    let mut pending = Vec::new();
    for _ in 0..120 {
        pending = cache.load_pending_actions();
        if !pending.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    assert_eq!(pending.len(), 1, "Should have 1 pending action");
    
    match &pending[0].1 {
        PendingAction::Move { uid, folder, target_folder } => {
            assert_eq!(uid, "100");
            assert_eq!(folder, "INBOX");
            assert_eq!(target_folder, "Archive");
        }
        _ => panic!("Expected Move action"),
    }
}

#[tokio::test]
async fn test_delete_saves_pending_action() {
    let (cmd_tx, _event_rx, cache) = setup_worker_offline().await;
    
    cmd_tx.send(BackendCommand::Delete { folder: "INBOX".into(), uid: "200".into() }).unwrap();

    let mut pending = Vec::new();
    for _ in 0..120 {
        pending = cache.load_pending_actions();
        if !pending.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    assert_eq!(pending.len(), 1);
    
    match &pending[0].1 {
        PendingAction::Move { uid, folder, target_folder } => {
            assert_eq!(uid, "200");
            assert_eq!(folder, "INBOX");
            assert_eq!(target_folder, "Trash");
        }
        _ => panic!("Expected Move action to Trash"),
    }
}

#[tokio::test]
async fn test_send_email_queues_draft_when_offline() {
    let (cmd_tx, _event_rx, cache) = setup_worker_offline().await;
    
    cmd_tx.send(BackendCommand::SendEmail { 
        from: "me@a.com".into(), 
        to: "you@a.com".into(), 
        subject: "Hello".into(), 
        body: "World".into() 
    }).unwrap();

    let mut drafts = Vec::new();
    for _ in 0..120 {
        drafts = cache.load_drafts();
        if !drafts.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    assert_eq!(drafts.len(), 1, "Draft should be queued because offline");
    assert_eq!(drafts[0].1.subject, "Hello");
}

#[tokio::test]
async fn test_sign_out_clears_cache_and_emits_signed_out() {
    let (cmd_tx, event_rx, cache) = setup_worker_offline().await;
    cache.save_folders(&["INBOX".into(), "Sent".into()]).unwrap();
    cache.save_message("INBOX", "1", "secret-body").unwrap();

    cmd_tx
        .send(BackendCommand::SignOut {
            email: "test-signout-nonexistent@example.com".into(),
        })
        .unwrap();

    let mut got_signed_out = false;
    while let Ok(Ok(event)) =
        tokio::time::timeout(Duration::from_millis(5000), event_rx.recv_async()).await
    {
        match event {
            BackendEvent::SignedOut => {
                got_signed_out = true;
                break;
            }
            BackendEvent::FoldersLoaded(_) | BackendEvent::Status(_) | BackendEvent::Error(_) => {
                continue;
            }
            other => panic!("Unexpected event during sign out: {:?}", other),
        }
    }

    assert!(got_signed_out, "Did not receive SignedOut event");
    assert!(cache.load_folders().is_empty(), "Folders cache should be cleared on sign out");
    assert!(
        cache.load_message("INBOX", "1").is_none(),
        "Message cache should be cleared on sign out"
    );
}

#[tokio::test]
async fn test_switch_account_clears_previous_account_cache() {
    let (cmd_tx, event_rx, cache) = setup_worker_offline().await;
    cache.save_folders(&["INBOX".into(), "OldAccountLabel".into()]).unwrap();
    cache.save_message("INBOX", "42", "old-account-body").unwrap();

    let new_cfg = Config {
        account: AccountSection {
            name: "other".into(),
            email: "other@example.com".into(),
            folder_aliases: Default::default(),
        },
        imap: ImapSection {
            host: "127.0.0.1".into(),
            port: 1, // fails fast locally
            encryption: zem::config::EncryptionMode::None,
            login: "other@example.com".into(),
            password_command: None,
        },
        smtp: None,
        oauth: None,
        preferences: Default::default(),
    };

    let tokens = zem::auth::token_store::Tokens {
        access_token: "dummy-access".into(),
        refresh_token: None,
        email: Some("other@example.com".into()),
    };

    cmd_tx
        .send(BackendCommand::SwitchAccount {
            config: new_cfg,
            tokens,
        })
        .unwrap();

    let mut saw_error_or_ready = false;
    while let Ok(Ok(event)) =
        tokio::time::timeout(Duration::from_millis(5000), event_rx.recv_async()).await
    {
        match event {
            BackendEvent::Error(_) | BackendEvent::ConnectionReady => {
                saw_error_or_ready = true;
                break;
            }
            _ => continue,
        }
    }

    assert!(saw_error_or_ready, "Expected worker to process SwitchAccount");
    assert!(
        cache.load_folders().is_empty(),
        "Old account folders should be cleared when switching accounts"
    );
    assert!(
        cache.load_message("INBOX", "42").is_none(),
        "Old account messages should be cleared when switching accounts"
    );
}

#[tokio::test]
async fn test_search_emails_serves_cache_matches() {
    let (cmd_tx, event_rx, cache) = setup_worker_offline().await;
    cache
        .save_envelopes(
            "INBOX",
            &[EnvelopeSummary {
                id: "501".into(),
                from: "Reddit <noreply@reddit.com>".into(),
                to: "me@example.com".into(),
                cc: String::new(),
                reply_to: String::new(),
                subject: "Here's your Reddit login link".into(),
                date: "2026-12-03".into(),
                raw_date: "2026-12-03T10:00:00Z".into(),
                message_id: "<501@reddit.com>".into(),
                is_read: false,
                ..Default::default()
            }],
        )
        .unwrap();

    cmd_tx
        .send(BackendCommand::SearchEmails {
            folder: "INBOX".into(),
            query: "reddit".into(),
            search_server: false,
        })
        .unwrap();

    let mut found = None;
    while let Ok(Ok(event)) =
        tokio::time::timeout(Duration::from_millis(3000), event_rx.recv_async()).await
    {
        if let BackendEvent::SearchResults {
            query,
            results,
            from_server,
        } = event
        {
            found = Some((query, results, from_server));
            break;
        }
    }

    let (query, results, from_server) = found.expect("Did not receive SearchResults event");
    assert_eq!(query, "reddit");
    assert!(from_server);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1.id, "501");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_token_store_safe_inside_tokio_runtime() {
    // Regression test for Linux keyring/zbus panic ("Cannot start a runtime from within a runtime")
    // when token_store functions are invoked directly inside Tokio async tasks or spawn_blocking.
    let probe = "nonexistent-tokio-probe@example.invalid";
    let _ = zem::auth::token_store::load_tokens(probe);
    let _ = zem::auth::token_store::load_password(probe);
    let _ = zem::auth::token_store::load_stored_email();

    tokio::task::spawn_blocking(move || {
        let _ = zem::auth::token_store::load_tokens(probe);
        let _ = zem::auth::token_store::load_password(probe);
    })
    .await
    .expect("spawn_blocking keyring probe must not panic");
}

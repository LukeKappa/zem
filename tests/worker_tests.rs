use flume::{Receiver, Sender};
use std::time::Duration;
use zem::backend::cache::EmailCache;
use zem::backend::types::{BackendCommand, BackendEvent, EnvelopeSummary, PendingAction};
use zem::backend::worker::worker_loop;
use zem::config::{AccountSection, Config, ImapSection, SmtpSection};

/// Helper to set up a headless worker loop in offline/invalid config mode
async fn setup_worker_offline() -> (Sender<BackendCommand>, Receiver<BackendEvent>, EmailCache) {
    let db_name = format!("zem_test_{}.db", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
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
            BackendEvent::Error(_) => continue,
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
            BackendEvent::Error(_) => continue,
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

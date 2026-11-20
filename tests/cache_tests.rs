use zem::backend::cache::EmailCache;
use zem::backend::types::{EnvelopeSummary, PendingAction, Draft};

fn setup_cache() -> EmailCache {
    EmailCache::open_in_memory().expect("Failed to open in-memory cache")
}

// ── Folders ────────────────────────────────────────────────────

#[test]
fn test_save_and_load_folders() {
    let cache = setup_cache();
    let folders: Vec<String> = vec!["INBOX".into(), "Archive".into(), "Sent".into()];
    cache.save_folders(&folders).unwrap();

    let loaded = cache.load_folders();
    let expected: Vec<String> = vec!["Archive".into(), "INBOX".into(), "Sent".into()];
    assert_eq!(loaded, expected);
}

#[test]
fn test_save_folders_replaces_existing() {
    let cache = setup_cache();
    cache.save_folders(&["A".into(), "B".into()]).unwrap();
    cache.save_folders(&["C".into(), "D".into()]).unwrap(); // Overwrites

    let loaded = cache.load_folders();
    assert_eq!(loaded, vec!["C", "D"]);
}

#[test]
fn test_load_folders_empty_db() {
    let cache = setup_cache();
    let loaded = cache.load_folders();
    assert!(loaded.is_empty());
}

// ── Envelopes ─────────────────────────────────────────────────

#[test]
fn test_save_and_load_envelopes() {
    let cache = setup_cache();
    let env = EnvelopeSummary {
        id: "1".into(),
        from: "a@b.com".into(),
        to: "me@b.com".into(),
        cc: "".into(),
        reply_to: "".into(),
        subject: "Test".into(),
        date: "2023-01-01".into(),
        raw_date: "2023-01-01T00:00:00Z".into(),
        message_id: "<abc>".into(),
        is_read: false,
    };
    cache.save_envelopes("INBOX", &[env]).unwrap();

    let loaded = cache.load_envelopes("INBOX");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, "1");
}

#[test]
fn test_envelopes_scoped_to_folder() {
    let cache = setup_cache();
    let env1 = EnvelopeSummary {
        id: "1".into(),
        from: "A".into(),
        to: "".into(),
        cc: "".into(),
        reply_to: "".into(),
        subject: "S".into(),
        date: "D".into(),
        raw_date: "0".into(),
        message_id: "".into(),
        is_read: false,
    };
    let mut env2 = env1.clone();
    env2.id = "2".into();

    cache.save_envelopes("INBOX", &[env1]).unwrap();
    cache.save_envelopes("Sent", &[env2]).unwrap();

    let loaded_inbox = cache.load_envelopes("INBOX");
    assert_eq!(loaded_inbox.len(), 1);
    assert_eq!(loaded_inbox[0].id, "1");
}

#[test]
fn test_load_envelopes_empty() {
    let cache = setup_cache();
    assert!(cache.load_envelopes("INBOX").is_empty());
}

// ── Message Body ──────────────────────────────────────────────

#[test]
fn test_save_and_load_message() {
    let cache = setup_cache();
    cache.save_message("INBOX", "1", "Hello World!").unwrap();

    let loaded = cache.load_message("INBOX", "1");
    assert_eq!(loaded, Some("Hello World!".into()));
}

#[test]
fn test_load_message_missing() {
    let cache = setup_cache();
    assert_eq!(cache.load_message("INBOX", "999"), None);
}

#[test]
fn test_delete_message() {
    let cache = setup_cache();
    cache.save_message("INBOX", "1", "content").unwrap();
    cache.delete_message("INBOX", "1").unwrap();
    assert_eq!(cache.load_message("INBOX", "1"), None);
}

// ── Pending Actions ───────────────────────────────────────────

#[test]
fn test_save_and_load_pending_move() {
    let cache = setup_cache();
    let action = PendingAction::Move {
        uid: "10".into(),
        folder: "INBOX".into(),
        target_folder: "Trash".into(),
    };
    cache.save_pending_action(&action).unwrap();

    let loaded = cache.load_pending_actions();
    assert_eq!(loaded.len(), 1);
    match &loaded[0].1 {
        PendingAction::Move { uid, folder, target_folder } => {
            assert_eq!(uid, "10");
            assert_eq!(folder, "INBOX");
            assert_eq!(target_folder, "Trash");
        }
        _ => panic!("Wrong action type"),
    }
}

#[test]
fn test_save_and_load_pending_delete() {
    let cache = setup_cache();
    cache.save_pending_action(&PendingAction::Delete {
        uid: "5".into(),
        folder: "Sent".into(),
    }).unwrap();

    let loaded = cache.load_pending_actions();
    assert_eq!(loaded.len(), 1);
    match &loaded[0].1 {
        PendingAction::Delete { uid, folder } => {
            assert_eq!(uid, "5");
            assert_eq!(folder, "Sent");
        }
        _ => panic!("Wrong action type"),
    }
}

#[test]
fn test_delete_pending_action() {
    let cache = setup_cache();
    cache.save_pending_action(&PendingAction::Delete { uid: "1".into(), folder: "I".into() }).unwrap();
    cache.save_pending_action(&PendingAction::Delete { uid: "2".into(), folder: "I".into() }).unwrap();

    let loaded = cache.load_pending_actions();
    cache.delete_pending_action(loaded[0].0).unwrap();

    let remain = cache.load_pending_actions();
    assert_eq!(remain.len(), 1);
    match &remain[0].1 {
        PendingAction::Delete { uid, .. } => assert_eq!(uid, "2"),
        _ => panic!(),
    }
}

// ── Drafts ────────────────────────────────────────────────────

#[test]
fn test_save_and_load_draft() {
    let cache = setup_cache();
    let draft = Draft {
        from: "me".into(),
        to: "you".into(),
        subject: "sub".into(),
        body: "body".into(),
    };
    cache.save_pending_action(&PendingAction::SendEmail(draft)).unwrap();

    let loaded = cache.load_drafts();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].1.to, "you");
    assert_eq!(loaded[0].1.body, "body");
}

#[test]
fn test_delete_draft() {
    let cache = setup_cache();
    let draft = Draft { from: "".into(), to: "".into(), subject: "".into(), body: "".into() };
    cache.save_pending_action(&PendingAction::SendEmail(draft)).unwrap();

    let loaded = cache.load_drafts();
    cache.delete_draft(loaded[0].0).unwrap();

    assert!(cache.load_drafts().is_empty());
}

// ── Maintenance ───────────────────────────────────────────────

#[test]
fn test_clear_all() {
    let cache = setup_cache();
    cache.save_folders(&["INBOX".into()]).unwrap();
    cache.save_message("INBOX", "1", "msg").unwrap();
    cache.save_pending_action(&PendingAction::Delete { uid: "1".into(), folder: "a".into() }).unwrap();

    cache.clear_all().unwrap();

    assert!(cache.load_folders().is_empty());
    assert!(cache.load_message("INBOX", "1").is_none());
    assert!(cache.load_pending_actions().is_empty());
}

#[test]
fn test_upsert_and_paginated_envelopes() {
    let cache = setup_cache();
    let page1: Vec<EnvelopeSummary> = (1..=5)
        .map(|i| EnvelopeSummary {
            id: format!("uid-{i}"),
            from: format!("user{i}@example.com"),
            to: "me@example.com".into(),
            cc: String::new(),
            reply_to: String::new(),
            subject: format!("Subject {i}"),
            date: format!("2026-11-{i:02}"),
            raw_date: format!("2026-11-{i:02}T10:00:00Z"),
            message_id: format!("<{i}@example.com>"),
            is_read: i % 2 == 0,
        })
        .collect();
    let page2: Vec<EnvelopeSummary> = (6..=10)
        .map(|i| EnvelopeSummary {
            id: format!("uid-{i}"),
            from: format!("user{i}@example.com"),
            to: "me@example.com".into(),
            cc: String::new(),
            reply_to: String::new(),
            subject: format!("Subject {i}"),
            date: format!("2026-11-{i:02}"),
            raw_date: format!("2026-11-{i:02}T10:00:00Z"),
            message_id: format!("<{i}@example.com>"),
            is_read: true,
        })
        .collect();

    cache.upsert_envelopes("All Mail", &page1).unwrap();
    cache.upsert_envelopes("All Mail", &page2).unwrap();

    // Newest-first pagination
    let first_3 = cache.load_envelopes_page("All Mail", 3, 0);
    assert_eq!(first_3.len(), 3);
    assert_eq!(first_3[0].id, "uid-10");
    assert_eq!(first_3[2].id, "uid-8");

    let next_3 = cache.load_envelopes_page("All Mail", 3, 3);
    assert_eq!(next_3.len(), 3);
    assert_eq!(next_3[0].id, "uid-7");
    assert_eq!(next_3[2].id, "uid-5");
}

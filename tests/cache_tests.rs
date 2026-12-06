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
        ..Default::default()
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
        ..Default::default()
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

#[test]
fn test_compose_drafts_save_update_load_and_delete() {
    use zem::backend::types::ComposeDraft;

    let cache = EmailCache::open_in_memory().unwrap();
    let draft = ComposeDraft {
        id: 0,
        to: "alice@example.com".into(),
        cc: "bob@example.com".into(),
        bcc: String::new(),
        subject: "Draft Subject".into(),
        body: "Hello **Alice**".into(),
        plain_text: false,
        in_reply_to: Some("<msg1@example.com>".into()),
        references: None,
        attachments: vec!["/tmp/a.pdf".into()],
        updated_at_epoch: 1000,
    };
    let id = cache.save_compose_draft(&draft).unwrap();
    assert!(id > 0);
    let loaded = cache.load_compose_drafts();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, id);
    assert_eq!(loaded[0].to, "alice@example.com");
    assert_eq!(loaded[0].attachments, vec!["/tmp/a.pdf".to_string()]);

    let mut updated = loaded[0].clone();
    updated.subject = "Updated Draft".into();
    updated.updated_at_epoch = 2000;
    cache.save_compose_draft(&updated).unwrap();
    let loaded2 = cache.load_compose_drafts();
    assert_eq!(loaded2.len(), 1);
    assert_eq!(loaded2[0].subject, "Updated Draft");

    cache.delete_compose_draft(id).unwrap();
    assert!(cache.load_compose_drafts().is_empty());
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
            ..Default::default()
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
            ..Default::default()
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

#[test]
fn test_search_envelopes_matches_subject_sender_and_body_multiword() {
    let cache = EmailCache::open_in_memory().unwrap();
    cache
        .save_envelopes(
            "INBOX",
            &[
                EnvelopeSummary {
                    id: "101".into(),
                    from: "Reddit <noreply@reddit.com>".into(),
                    to: "me@example.com".into(),
                    cc: String::new(),
                    reply_to: String::new(),
                    subject: "Here's your Reddit login link".into(),
                    date: "2026-12-03".into(),
                    raw_date: "2026-12-03T10:00:00Z".into(),
                    message_id: "<101@reddit.com>".into(),
                    is_read: false,
                    ..Default::default()
                },
                EnvelopeSummary {
                    id: "102".into(),
                    from: "Alice <alice@example.com>".into(),
                    to: "me@example.com".into(),
                    cc: String::new(),
                    reply_to: String::new(),
                    subject: "Weekly sync".into(),
                    date: "2026-12-02".into(),
                    raw_date: "2026-12-02T10:00:00Z".into(),
                    message_id: "<102@example.com>".into(),
                    is_read: true,
                    ..Default::default()
                },
            ],
        )
        .unwrap();
    cache
        .save_envelopes(
            "Archive",
            &[EnvelopeSummary {
                id: "201".into(),
                from: "Billing <billing@acme.io>".into(),
                to: "me@example.com".into(),
                cc: String::new(),
                reply_to: String::new(),
                subject: "Receipt".into(),
                date: "2026-12-01".into(),
                raw_date: "2026-12-01T10:00:00Z".into(),
                message_id: "<201@acme.io>".into(),
                is_read: true,
                ..Default::default()
            }],
        )
        .unwrap();
    cache
        .save_message("Archive", "201", "Invoice #9941 paid in full via card.")
        .unwrap();

    // Multi-word across subject + sender
    let reddit_hits = cache.search_envelopes("reddit login", 20);
    assert_eq!(reddit_hits.len(), 1);
    assert_eq!(reddit_hits[0].0, "INBOX");
    assert_eq!(reddit_hits[0].1.id, "101");

    // Multi-word across sender + cached body in another folder
    let body_hits = cache.search_envelopes("billing 9941", 20);
    assert_eq!(body_hits.len(), 1);
    assert_eq!(body_hits[0].0, "Archive");
    assert_eq!(body_hits[0].1.id, "201");

    // Empty / whitespace returns nothing
    assert!(cache.search_envelopes("   ", 20).is_empty());
}

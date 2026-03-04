use zem::backend::types::{EnvelopeSummary, PendingAction, Draft};

#[test]
fn test_envelope_summary_clone() {
    let env = EnvelopeSummary {
        id: "123".into(),
        from: "a@b.com".into(),
        to: "c@d.com".into(),
        cc: "".into(),
        reply_to: "".into(),
        subject: "Test".into(),
        date: "2023-01-01".into(),
        raw_date: "2023-01-01T00:00:00Z".into(),
        message_id: "<123@mac>".into(),
        is_read: true,
    };
    
    let cloned = env.clone();
    assert_eq!(env.id, cloned.id);
    assert_eq!(env.from, cloned.from);
    assert_eq!(env.is_read, cloned.is_read);
}

#[test]
fn test_envelope_summary_debug_format() {
    let env = EnvelopeSummary {
        id: "123".into(),
        from: "a@b.com".into(),
        to: "c@d.com".into(),
        cc: "".into(),
        reply_to: "".into(),
        subject: "Test".into(),
        date: "2023-01-01".into(),
        raw_date: "2023-01-01T00:00:00Z".into(),
        message_id: "<123@mac>".into(),
        is_read: true,
    };
    
    let formatted = format!("{:?}", env);
    assert!(formatted.contains("123"));
    assert!(formatted.contains("a@b.com"));
    assert!(formatted.contains("is_read: true"));
}

#[test]
fn test_pending_action_move_fields() {
    let action = PendingAction::Move {
        uid: "100".into(),
        folder: "INBOX".into(),
        target_folder: "Archive".into(),
    };
    
    match action {
        PendingAction::Move { uid, folder, target_folder } => {
            assert_eq!(uid, "100");
            assert_eq!(folder, "INBOX");
            assert_eq!(target_folder, "Archive");
        }
        _ => panic!("Expected Move action"),
    }
}

#[test]
fn test_pending_action_delete_fields() {
    let action = PendingAction::Delete {
        uid: "200".into(),
        folder: "Sent".into(),
    };
    
    match action {
        PendingAction::Delete { uid, folder } => {
            assert_eq!(uid, "200");
            assert_eq!(folder, "Sent");
        }
        _ => panic!("Expected Delete action"),
    }
}

#[test]
fn test_pending_action_send_email_fields() {
    let draft = Draft {
        from: "me@example.com".into(),
        to: "you@example.com".into(),
        subject: "Hello".into(),
        body: "World".into(),
    };
    let action = PendingAction::SendEmail(draft);
    
    match action {
        PendingAction::SendEmail(d) => {
            assert_eq!(d.to, "you@example.com");
            assert_eq!(d.subject, "Hello");
        }
        _ => panic!("Expected SendEmail action"),
    }
}

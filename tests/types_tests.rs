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

#[test]
fn test_config_apply_account_email_updates_name_and_logins_on_switch() {
    use zem::auth::provider::OAuthProvider;
    use zem::config::{AccountSection, Config, EncryptionMode, ImapSection, OAuthSection, SmtpSection};

    let mut cfg = Config {
        account: AccountSection {
            name: "luke.s.esterhuizen".into(),
            email: "luke.s.esterhuizen@gmail.com".into(),
            folder_aliases: Default::default(),
        },
        imap: ImapSection {
            host: "imap.gmail.com".into(),
            port: 993,
            encryption: EncryptionMode::Tls,
            login: "luke.s.esterhuizen@gmail.com".into(),
            password_command: None,
        },
        smtp: Some(SmtpSection {
            host: "smtp.gmail.com".into(),
            port: 587,
            encryption: EncryptionMode::Starttls,
            login: "luke.s.esterhuizen@gmail.com".into(),
            password_command: None,
        }),
        oauth: Some(OAuthSection {
            client_id: "client-id".into(),
            client_secret: "client-secret".into(),
            provider: OAuthProvider::Gmail,
            credentials_file: None,
            redirect_uri: None,
        }),
    };

    cfg.apply_account_email("luke3esterhuizen@gmail.com");

    assert_eq!(cfg.account.email, "luke3esterhuizen@gmail.com");
    assert_eq!(cfg.account.name, "luke3esterhuizen");
    assert_eq!(cfg.imap.login, "luke3esterhuizen@gmail.com");
    assert_eq!(cfg.smtp.as_ref().unwrap().login, "luke3esterhuizen@gmail.com");
    assert!(cfg.has_account());
}

#[test]
fn test_config_clear_account_fields_preserves_oauth_and_servers() {
    use zem::auth::provider::OAuthProvider;
    use zem::config::{AccountSection, Config, EncryptionMode, ImapSection, OAuthSection, SmtpSection};

    let mut cfg = Config {
        account: AccountSection {
            name: "luke3esterhuizen".into(),
            email: "luke3esterhuizen@gmail.com".into(),
            folder_aliases: Default::default(),
        },
        imap: ImapSection {
            host: "imap.gmail.com".into(),
            port: 993,
            encryption: EncryptionMode::Tls,
            login: "luke3esterhuizen@gmail.com".into(),
            password_command: None,
        },
        smtp: Some(SmtpSection {
            host: "smtp.gmail.com".into(),
            port: 587,
            encryption: EncryptionMode::Starttls,
            login: "luke3esterhuizen@gmail.com".into(),
            password_command: None,
        }),
        oauth: Some(OAuthSection {
            client_id: "client-id".into(),
            client_secret: "client-secret".into(),
            provider: OAuthProvider::Gmail,
            credentials_file: None,
            redirect_uri: None,
        }),
    };

    cfg.clear_account_fields();

    assert!(!cfg.has_account());
    assert!(cfg.account.name.is_empty());
    assert!(cfg.account.email.is_empty());
    assert!(cfg.imap.login.is_empty());
    assert!(cfg.smtp.as_ref().unwrap().login.is_empty());
    assert_eq!(cfg.imap.host, "imap.gmail.com");
    assert_eq!(cfg.smtp.as_ref().unwrap().host, "smtp.gmail.com");
    assert!(cfg.has_valid_oauth());
}

#[test]
fn test_account_actions_state_never_shows_signin_and_signout_together() {
    use zem::ui::settings::AccountActionsState;

    // 1. OAuth not configured, no account
    let unconfigured = AccountActionsState::compute(false, false, false, false);
    assert!(unconfigured.show_import_oauth);
    assert!(!unconfigured.show_sign_in);
    assert!(!unconfigured.show_sign_out);
    assert!(!unconfigured.show_switch_account);
    assert!(!unconfigured.show_reconnect);

    // 2. OAuth configured, signed out (no account)
    let signed_out = AccountActionsState::compute(true, false, false, false);
    assert!(!signed_out.show_import_oauth);
    assert!(signed_out.show_change_oauth);
    assert!(signed_out.show_sign_in);
    assert!(!signed_out.show_sign_out);
    assert!(!signed_out.show_switch_account);
    assert!(!signed_out.show_reconnect);

    // 3. OAuth configured, disconnected with saved account
    let disconnected = AccountActionsState::compute(true, false, true, false);
    assert!(disconnected.show_sign_in);
    assert!(disconnected.show_reconnect);
    assert!(!disconnected.show_sign_out);

    // 4. OAuth in progress
    let signing_in = AccountActionsState::compute(true, false, true, true);
    assert!(signing_in.show_sign_in);
    assert!(!signing_in.show_reconnect);
    assert!(!signing_in.show_sign_out);

    // 5. Connected with OAuth
    let connected = AccountActionsState::compute(true, true, true, false);
    assert!(!connected.show_sign_in);
    assert!(!connected.show_change_oauth);
    assert!(!connected.show_reconnect);
    assert!(connected.show_switch_account);
    assert!(connected.show_sign_out);
}

#[test]
fn test_resolve_special_folder_gmail_and_aliases() {
    use std::collections::HashMap;
    use zem::backend::worker::resolve_special_folder;

    let gmail_folders = vec![
        "INBOX".to_string(),
        "[Gmail]/All Mail".to_string(),
        "[Gmail]/Bin".to_string(),
        "[Gmail]/Sent Mail".to_string(),
    ];
    let empty_aliases = HashMap::new();

    assert_eq!(
        resolve_special_folder("archive", &empty_aliases, &gmail_folders),
        "[Gmail]/All Mail"
    );
    assert_eq!(
        resolve_special_folder("trash", &empty_aliases, &gmail_folders),
        "[Gmail]/Bin"
    );

    let standard_folders = vec![
        "INBOX".to_string(),
        "Archive".to_string(),
        "Trash".to_string(),
    ];
    assert_eq!(
        resolve_special_folder("archive", &empty_aliases, &standard_folders),
        "Archive"
    );
    assert_eq!(
        resolve_special_folder("trash", &empty_aliases, &standard_folders),
        "Trash"
    );

    let mut aliases = HashMap::new();
    aliases.insert("archive".into(), "custom archive".into());
    let custom_folders = vec!["INBOX".to_string(), "Custom Archive".to_string()];
    assert_eq!(
        resolve_special_folder("archive", &aliases, &custom_folders),
        "Custom Archive"
    );
}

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
        ..Default::default()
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
        ..Default::default()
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
            tenant_id: None,
        }),
        preferences: Default::default(),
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
            tenant_id: None,
        }),
        preferences: Default::default(),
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

#[test]
fn test_config_preferences_backwards_compat_and_roundtrip() {
    use zem::backend::types::{DisplayDensity, InboxLayout, ReadingPaneMode};
    use zem::config::Config;

    let legacy_toml = r#"
[account]
name = "Alice"
email = "alice@example.com"

[imap]
host = "imap.example.com"
port = 993
encryption = "tls"
login = "alice@example.com"
"#;
    let mut cfg: Config = toml::from_str(legacy_toml).expect("legacy config without [preferences] must parse");
    assert_eq!(cfg.preferences.inbox_layout, InboxLayout::Default);
    assert_eq!(cfg.preferences.display_density, DisplayDensity::Default);
    assert_eq!(cfg.preferences.reading_pane_mode, ReadingPaneMode::Right);
    assert!(cfg.preferences.conversation_view);
    assert!(!cfg.preferences.block_external_images);
    assert_eq!(cfg.preferences.undo_send_secs, 5);

    cfg.preferences.inbox_layout = InboxLayout::UnreadFirst;
    cfg.preferences.display_density = DisplayDensity::Compact;
    cfg.preferences.reading_pane_mode = ReadingPaneMode::Bottom;
    cfg.preferences.conversation_view = false;
    cfg.preferences.block_external_images = true;
    cfg.preferences.undo_send_secs = 20;
    cfg.preferences.signature = "Best,\nAlice".into();
    cfg.preferences.vacation.enabled = true;
    cfg.preferences.vacation.subject = "OOO".into();

    let encoded = toml::to_string_pretty(&cfg).unwrap();
    let decoded: Config = toml::from_str(&encoded).unwrap();
    assert_eq!(decoded.preferences, cfg.preferences);
}

#[test]
fn test_mail_provider_presets_all_six() {
    use zem::config::{
        AccountSection, Config, EncryptionMode, ImapSection, MailProviderPreset,
    };

    for preset in MailProviderPreset::ALL {
        let mut cfg = Config {
            account: AccountSection {
                name: String::new(),
                email: String::new(),
                folder_aliases: Default::default(),
            },
            imap: ImapSection {
                host: "custom.imap.local".into(),
                port: 993,
                encryption: EncryptionMode::Tls,
                login: String::new(),
                password_command: None,
            },
            smtp: None,
            oauth: None,
            preferences: Default::default(),
        };
        cfg.apply_provider_preset(preset, "Bob", "bob@example.com");
        assert_eq!(cfg.account.name, "Bob");
        assert_eq!(cfg.account.email, "bob@example.com");
        assert_eq!(cfg.imap.login, "bob@example.com");
        if preset != MailProviderPreset::Custom {
            let (ih, ip, _) = preset.imap_defaults();
            let (sh, sp, _) = preset.smtp_defaults();
            assert_eq!(cfg.imap.host, ih);
            assert_eq!(cfg.imap.port, ip);
            assert_eq!(cfg.smtp.as_ref().unwrap().host, sh);
            assert_eq!(cfg.smtp.as_ref().unwrap().port, sp);
        }
    }
}

#[test]
fn test_oauth_env_and_json_resolution_and_precedence() {
    use zem::auth::provider::OAuthProvider;
    use zem::config::{AccountSection, Config, EncryptionMode, ImapSection, OAuthSection};

    let make_cfg = |oauth: Option<OAuthSection>| Config {
        account: AccountSection {
            name: "Luke".into(),
            email: "luke@example.com".into(),
            folder_aliases: Default::default(),
        },
        imap: ImapSection {
            host: "imap.gmail.com".into(),
            port: 993,
            encryption: EncryptionMode::Tls,
            login: "luke@example.com".into(),
            password_command: None,
        },
        smtp: None,
        oauth,
        preferences: Default::default(),
    };

    // 1. Direct runtime env vars populate unconfigured OAuth
    unsafe {
        std::env::set_var("ZEM_GOOGLE_CLIENT_ID", "env-client-id.apps.googleusercontent.com");
        std::env::set_var("ZEM_GOOGLE_CLIENT_SECRET", "env-client-secret");
        std::env::set_var("ZEM_GOOGLE_REDIRECT_URI", "http://127.0.0.1:43210");
        std::env::remove_var("ZEM_GOOGLE_OAUTH_JSON");
    }

    let mut cfg = make_cfg(Some(OAuthSection {
        client_id: "YOUR_CLIENT_ID".into(),
        client_secret: "YOUR_CLIENT_SECRET".into(),
        provider: OAuthProvider::Gmail,
        credentials_file: None,
        redirect_uri: None,
        tenant_id: None,
    }));
    cfg.resolve_oauth_defaults();
    let oauth = cfg.oauth.as_ref().expect("env oauth should populate");
    assert_eq!(oauth.client_id, "env-client-id.apps.googleusercontent.com");
    assert_eq!(oauth.client_secret, "env-client-secret");
    assert_eq!(oauth.redirect_uri.as_deref(), Some("http://127.0.0.1:43210"));

    // 2. Explicit config.toml OAuth takes precedence over env vars
    let mut explicit_cfg = make_cfg(Some(OAuthSection {
        client_id: "explicit-id".into(),
        client_secret: "explicit-secret".into(),
        provider: OAuthProvider::Gmail,
        credentials_file: None,
        redirect_uri: None,
        tenant_id: None,
    }));
    explicit_cfg.resolve_oauth_defaults();
    assert_eq!(explicit_cfg.oauth.as_ref().unwrap().client_id, "explicit-id");

    // 3. ZEM_GOOGLE_OAUTH_JSON resolves from a JSON file path
    let tmp_json = std::env::temp_dir().join(format!(
        "zem-oauth-env-test-{}.json",
        std::process::id()
    ));
    std::fs::write(
        &tmp_json,
        r#"{"installed":{"client_id":"json-id.apps.googleusercontent.com","client_secret":"json-secret"}}"#,
    )
    .unwrap();

    unsafe {
        std::env::remove_var("ZEM_GOOGLE_CLIENT_ID");
        std::env::remove_var("ZEM_GOOGLE_CLIENT_SECRET");
        std::env::remove_var("ZEM_GOOGLE_REDIRECT_URI");
        std::env::set_var("ZEM_GOOGLE_OAUTH_JSON", &tmp_json);
    }

    let mut json_cfg = make_cfg(None);
    json_cfg.resolve_oauth_defaults();
    let oauth = json_cfg.oauth.as_ref().expect("json env oauth should populate");
    assert_eq!(oauth.client_id, "json-id.apps.googleusercontent.com");
    assert_eq!(oauth.client_secret, "json-secret");

    // Clean up
    let _ = std::fs::remove_file(&tmp_json);
    unsafe {
        std::env::remove_var("ZEM_GOOGLE_OAUTH_JSON");
    }
}

#[test]
fn test_microsoft_oauth_public_client_and_tenant_urls() {
    use zem::auth::oauth::extract_email_from_jwt;
    use zem::auth::provider::OAuthProvider;
    use zem::config::{AccountSection, Config, EncryptionMode, ImapSection, OAuthSection};

    // Public-client Microsoft OAuth is valid without a client_secret
    let ms = OAuthSection {
        client_id: "11111111-2222-3333-4444-555555555555".into(),
        client_secret: String::new(),
        provider: OAuthProvider::Microsoft,
        credentials_file: None,
        redirect_uri: None,
        tenant_id: Some("vossie.net".into()),
    };
    assert!(ms.is_configured());
    assert_eq!(
        ms.auth_url(),
        "https://login.microsoftonline.com/vossie.net/oauth2/v2.0/authorize"
    );
    assert_eq!(
        ms.token_url(),
        "https://login.microsoftonline.com/vossie.net/oauth2/v2.0/token"
    );

    // Config::apply_microsoft_oauth sets Outlook IMAP/SMTP defaults and email hint
    let mut cfg = Config {
        account: AccountSection {
            name: "Your Name".into(),
            email: "you@example.com".into(),
            folder_aliases: Default::default(),
        },
        imap: ImapSection {
            host: "imap.gmail.com".into(),
            port: 993,
            encryption: EncryptionMode::Tls,
            login: "you@example.com".into(),
            password_command: None,
        },
        smtp: None,
        oauth: None,
        preferences: Default::default(),
    };
    cfg.apply_microsoft_oauth(
        "11111111-2222-3333-4444-555555555555",
        None,
        Some("EDUV4938538@vossie.net"),
    )
    .expect("apply_microsoft_oauth should succeed");
    assert_eq!(cfg.imap.host, "outlook.office365.com");
    assert_eq!(cfg.imap.port, 993);
    assert_eq!(cfg.smtp.as_ref().unwrap().host, "smtp.office365.com");
    assert_eq!(cfg.smtp.as_ref().unwrap().port, 587);
    assert_eq!(cfg.account.email, "EDUV4938538@vossie.net");
    assert_eq!(cfg.oauth.as_ref().unwrap().provider, OAuthProvider::Microsoft);
    assert_eq!(
        cfg.oauth.as_ref().unwrap().auth_url(),
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize"
    );

    // JWT id_token email extraction (Microsoft preferred_username)
    use base64::Engine;
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(r#"{"preferred_username":"EDUV4938538@vossie.net","name":"Luke"}"#);
    let fake_jwt = format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig");
    assert_eq!(
        extract_email_from_jwt(&fake_jwt).as_deref(),
        Some("EDUV4938538@vossie.net")
    );
}

#[test]
fn test_detect_email_provider_custom_domains_via_mx() {
    use zem::auth::provider::OAuthProvider;
    use zem::config::{detect_email_provider_from_domain, MailProviderPreset};

    // Custom domain hosted on Microsoft 365 (like vossie.net)
    let vossie = detect_email_provider_from_domain(
        "vossie.net",
        &["vossie-net.mail.protection.outlook.com.".into()],
    );
    assert_eq!(vossie.preset, MailProviderPreset::Outlook);
    assert_eq!(vossie.imap_host, "outlook.office365.com");
    assert_eq!(vossie.smtp_host, "smtp.office365.com");
    assert_eq!(vossie.recommends_oauth, Some(OAuthProvider::Microsoft));

    // Custom domain hosted on Google Workspace
    let gsuite = detect_email_provider_from_domain(
        "acme.dev",
        &["aspmx.l.google.com".into()],
    );
    assert_eq!(gsuite.preset, MailProviderPreset::Gmail);
    assert_eq!(gsuite.imap_host, "imap.gmail.com");
    assert_eq!(gsuite.recommends_oauth, Some(OAuthProvider::Gmail));

    // Custom domain with self-hosted mail server
    let self_hosted = detect_email_provider_from_domain(
        "myserver.org",
        &["mail.myserver.org".into()],
    );
    assert_eq!(self_hosted.preset, MailProviderPreset::Custom);
    assert_eq!(self_hosted.imap_host, "mail.myserver.org");
    assert_eq!(self_hosted.recommends_oauth, None);
}

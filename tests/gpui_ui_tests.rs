use gpui::{AppContext, TestAppContext};
use zem::auth::provider::OAuthProvider;
use zem::auth::token_store::Tokens;
use zem::auth::AuthEvent;
use zem::backend::types::{BackendCommand, BackendEvent, EnvelopeSummary};
use zem::backend::BackendService;
use zem::config::{AccountSection, Config, EncryptionMode, ImapSection, OAuthSection, SmtpSection};
use zem::ui::command_palette::{execute_palette_action, PaletteAction};
use zem::ui::keybinds::KeybindAction;
use zem::ui::workspace::{ActiveInput, ActiveRoute, MailFilter, Workspace};
use zem::ui::ZemApp;

fn test_config() -> Config {
    Config {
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
            client_id: "test-client-id".into(),
            client_secret: "test-client-secret".into(),
            provider: OAuthProvider::Gmail,
            credentials_file: None,
            redirect_uri: None,
            tenant_id: None,
        }),
        preferences: Default::default(),
    }
}

fn mock_service() -> (
    BackendService,
    flume::Receiver<BackendCommand>,
    flume::Sender<BackendEvent>,
) {
    let (cmd_tx, cmd_rx) = flume::unbounded();
    let (event_tx, event_rx) = flume::unbounded();
    (BackendService { cmd_tx, event_rx }, cmd_rx, event_tx)
}

fn sample_envelope(id: &str, subject: &str, is_read: bool) -> EnvelopeSummary {
    EnvelopeSummary {
        id: id.into(),
        from: "Sender <sender@example.com>".into(),
        to: "luke3esterhuizen@gmail.com".into(),
        cc: String::new(),
        reply_to: String::new(),
        subject: subject.into(),
        date: "2026-12-03".into(),
        raw_date: "2026-12-03T10:00:00Z".into(),
        message_id: format!("<{id}@example.com>"),
        is_read,
        ..Default::default()
    }
}

#[gpui::test]
fn test_connection_ready_clears_demo_data_and_selects_real_message(cx: &mut TestAppContext) {
    let (service, cmd_rx, _event_tx) = mock_service();
    let ws = cx.new(|_| {
        let mut w = Workspace::new(test_config(), &service);
        w.persist_config = false;
        w
    });

    // Starts in demo mode with demo-1 selected and 2 starred demo items
    ws.read_with(cx, |w, _| {
        assert!(w.is_demo_mode);
        assert_eq!(w.selected_email_uid.as_deref(), Some("demo-1"));
        assert_eq!(w.starred_uids.len(), 2);
    });

    // ConnectionReady wipes demo data immediately
    ws.update(cx, |w, cx| {
        w.apply_backend_event(BackendEvent::ConnectionReady, cx);
    });

    ws.read_with(cx, |w, _| {
        assert!(w.connected);
        assert!(!w.is_demo_mode);
        assert!(w.starred_uids.is_empty());
        assert!(w.starred_envelopes.is_empty());
        assert!(w.selected_email_uid.is_none());
        assert!(w.active_envelopes.is_empty());
    });

    // FoldersLoaded on INBOX when already connected must NOT emit duplicate ListEnvelopes
    ws.update(cx, |w, cx| {
        w.apply_backend_event(
            BackendEvent::FoldersLoaded(vec!["INBOX".into(), "[Gmail]/Sent Mail".into()]),
            cx,
        );
    });
    assert!(
        cmd_rx.try_recv().is_err(),
        "FoldersLoaded should not trigger duplicate ListEnvelopes when already on INBOX"
    );

    // EnvelopesLoaded selects the first real email and requests its body
    ws.update(cx, |w, cx| {
        w.apply_backend_event(
            BackendEvent::EnvelopesLoaded {
                folder: "INBOX".into(),
                envelopes: vec![
                    sample_envelope("101", "Real First Email", false),
                    sample_envelope("102", "Real Second Email", true),
                ],
            },
            cx,
        );
    });

    ws.read_with(cx, |w, _| {
        assert_eq!(w.selected_email_uid.as_deref(), Some("101"));
        assert!(!w.syncing);
        assert_eq!(w.active_envelopes.len(), 2);
    });

    match cmd_rx.try_recv() {
        Ok(BackendCommand::GetMessage { folder, uid }) => {
            assert_eq!(folder, "INBOX");
            assert_eq!(uid, "101");
        }
        _ => panic!("Expected GetMessage for uid 101"),
    }
}

#[gpui::test]
fn test_account_switch_and_sign_out_workspace_flow(cx: &mut TestAppContext) {
    let (service, cmd_rx, _event_tx) = mock_service();
    let ws = cx.new(|_| {
        let mut w = Workspace::new(test_config(), &service);
        w.persist_config = false;
        w
    });

    let new_tokens = Tokens {
        access_token: "new-access".into(),
        refresh_token: Some("new-refresh".into()),
        email: Some("luke3esterhuizen@gmail.com".into()),
    };

    ws.update(cx, |w, cx| {
        w.apply_auth_event(
            AuthEvent::Success {
                email: "luke3esterhuizen@gmail.com".into(),
                tokens: new_tokens,
            },
            cx,
        );
    });

    ws.read_with(cx, |w, _| {
        assert_eq!(w.config.account.email, "luke3esterhuizen@gmail.com");
        assert_eq!(w.config.account.name, "luke3esterhuizen");
        assert!(!w.is_demo_mode);
        assert!(w.syncing);
        assert!(w.starred_uids.is_empty());
    });

    let switched_cmd = cmd_rx.try_recv().expect("expected SwitchAccount command");
    assert!(matches!(switched_cmd, BackendCommand::SwitchAccount { .. }));

    // Sign out clears account fields without touching disk and sends SignOut
    ws.update(cx, |w, cx| {
        w.sign_out_oauth(cx);
    });

    ws.read_with(cx, |w, _| {
        assert!(!w.connected);
        assert!(!w.config.has_account());
        assert!(w.config.account.name.is_empty());
        assert!(w.active_envelopes.is_empty());
    });

    let signout_cmd = cmd_rx.try_recv().expect("expected SignOut command");
    assert!(matches!(signout_cmd, BackendCommand::SignOut { .. }));

    ws.update(cx, |w, cx| {
        w.apply_backend_event(BackendEvent::SignedOut, cx);
    });
    ws.read_with(cx, |w, _| {
        assert_eq!(w.auth_status.as_deref(), Some("Signed out."));
    });
}

#[gpui::test]
fn test_keyboard_search_find_palette_and_navigation(cx: &mut TestAppContext) {
    let (service, _cmd_rx, _event_tx) = mock_service();
    let ws = cx.new(|_| {
        let mut w = Workspace::new(test_config(), &service);
        w.persist_config = false;
        w
    });

    // Reading an email: Ctrl+F opens inline FindInEmail
    ws.update(cx, |w, cx| {
        w.open_context_find(cx);
    });
    ws.read_with(cx, |w, _| {
        assert!(w.email_find_open);
        assert_eq!(w.active_input, ActiveInput::FindInEmail);
    });

    // In Settings: Ctrl+F opens global Search instead
    ws.update(cx, |w, cx| {
        w.set_route(ActiveRoute::Settings, cx);
        w.open_context_find(cx);
    });
    ws.read_with(cx, |w, _| {
        assert_eq!(w.active_input, ActiveInput::Search);
    });

    // Next / Prev email navigation
    ws.update(cx, |w, cx| {
        w.set_route(ActiveRoute::Mail, cx);
        w.select_next_email(cx);
    });
    ws.read_with(cx, |w, _| {
        assert_eq!(w.selected_email_uid.as_deref(), Some("demo-2"));
    });

    ws.update(cx, |w, cx| {
        w.select_prev_email(cx);
    });
    ws.read_with(cx, |w, _| {
        assert_eq!(w.selected_email_uid.as_deref(), Some("demo-1"));
    });

    // Command palette toggle
    ws.update(cx, |w, cx| {
        w.toggle_command_palette(cx);
    });
    ws.read_with(cx, |w, _| {
        assert!(w.command_palette_open);
        assert_eq!(w.active_input, ActiveInput::CommandPalette);
    });
}

#[gpui::test]
fn test_full_app_views_settings_unread_triage_and_buttons(cx: &mut TestAppContext) {
    cx.update(zem::ui::init_ui);
    let (service, cmd_rx, _event_tx) = mock_service();
    let mut app_entity = None;
    let (_root, vcx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| ZemApp::new(test_config(), service, window, cx));
        let ws = app.read(cx).workspace().clone();
        ws.update(cx, |w, _| {
            w.persist_config = false;
        });
        app_entity = Some(app.clone());
        gpui_component::Root::new(app, window, cx)
    });
    let app = app_entity.unwrap();

    vcx.run_until_parked();

    let ws = app.read_with(vcx, |app, _| app.workspace().clone());

    // Load real connection + envelopes
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(BackendEvent::ConnectionReady, cx);
        w.apply_backend_event(
            BackendEvent::FoldersLoaded(vec![
                "INBOX".into(),
                "[Gmail]/Sent Mail".into(),
                "[Gmail]/All Mail".into(),
            ]),
            cx,
        );
        w.apply_backend_event(
            BackendEvent::EnvelopesLoaded {
                folder: "INBOX".into(),
                envelopes: vec![
                    sample_envelope("201", "Unread Message", false),
                    sample_envelope("202", "Read Message", true),
                ],
            },
            cx,
        );
    });
    vcx.run_until_parked();

    // Drain initial GetMessage
    while cmd_rx.try_recv().is_ok() {}

    // 1. Unread filter shows only unread message(s), and toggling read emits SetRead
    ws.update(vcx, |w, cx| {
        w.set_filter(MailFilter::Unread, cx);
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.filter, MailFilter::Unread);
        assert_eq!(w.visible_count(), 1);
    });
    vcx.run_until_parked();

    ws.update(vcx, |w, cx| {
        w.toggle_read_selected(cx);
    });
    match cmd_rx.try_recv() {
        Ok(BackendCommand::SetRead {
            folder,
            uid,
            is_read,
        }) => {
            assert_eq!(folder, "INBOX");
            assert_eq!(uid, "201");
            assert!(is_read);
        }
        _ => panic!("Expected SetRead command after toggle_read_selected"),
    }

    // Back to All filter, toggle star, visit Starred route
    ws.update(vcx, |w, cx| {
        w.set_filter(MailFilter::All, cx);
        w.toggle_star("201", cx);
        w.set_route(ActiveRoute::Starred, cx);
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_route, ActiveRoute::Starred);
        assert_eq!(w.visible_count(), 1);
    });

    // 2. Settings route: themes, keybind recording/cancel/reset, and back to Mail
    ws.update(vcx, |w, cx| {
        w.set_route(ActiveRoute::Settings, cx);
        w.select_theme_by_name("Nord", cx);
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_route, ActiveRoute::Settings);
        assert_eq!(w.theme.name, "Nord");
    });

    ws.update(vcx, |w, cx| {
        w.cycle_theme(cx);
        w.start_recording_keybind(KeybindAction::Sync, cx);
        w.finish_recording_keybind("ctrl-shift-r".into(), cx);
        w.reset_keybinds(cx);
    });
    vcx.run_until_parked();

    // 3. Sidebar toggle, ForceSync, Archive, Delete
    ws.update(vcx, |w, cx| {
        w.set_route(ActiveRoute::Mail, cx);
        w.toggle_sidebar(cx);
        w.force_sync(cx);
    });
    vcx.run_until_parked();
    assert!(matches!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::ForceSync)
    ));

    ws.update(vcx, |w, cx| {
        w.select_email("202".into(), cx);
        w.archive_selected(cx);
    });
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, BackendCommand::Archive { .. }) {
            break;
        }
    }

    ws.update(vcx, |w, cx| {
        w.delete_selected(cx);
    });
    assert!(matches!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::Delete { .. })
    ));
}

#[gpui::test]
fn test_compose_reply_reply_all_forward_and_send_flow(cx: &mut TestAppContext) {
    cx.update(zem::ui::init_ui);
    let (service, cmd_rx, _event_tx) = mock_service();
    let mut app_entity = None;
    let (_root, vcx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| ZemApp::new(test_config(), service, window, cx));
        let ws = app.read(cx).workspace().clone();
        ws.update(cx, |w, _| {
            w.persist_config = false;
        });
        app_entity = Some(app.clone());
        gpui_component::Root::new(app, window, cx)
    });
    let app = app_entity.unwrap();

    vcx.run_until_parked();

    let ws = app.read_with(vcx, |app, _| app.workspace().clone());

    // Seed a real message with To + Cc
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(BackendEvent::ConnectionReady, cx);
        let mut env = sample_envelope("301", "Project Kickoff", false);
        env.from = "Alice <alice@example.com>".into();
        env.to = "luke.s.esterhuizen@gmail.com, Bob <bob@example.com>".into();
        env.cc = "carol@example.com".into();
        w.apply_backend_event(
            BackendEvent::EnvelopesLoaded {
                folder: "INBOX".into(),
                envelopes: vec![env],
            },
            cx,
        );
        w.apply_backend_event(
            BackendEvent::MessageLoaded {
                folder: "INBOX".into(),
                uid: "301".into(),
                body: "Hello team, let's ship Zem!".into(),
            },
            cx,
        );
    });
    while cmd_rx.try_recv().is_ok() {}

    // 1. New Compose: empty To shows compose.error without polluting global last_error
    ws.update(vcx, |w, cx| {
        w.open_compose(cx);
        w.send_compose(cx);
        if let Some(pending) = w.pending_undo.as_ref().map(|p| p.id) {
            w.commit_pending_send_if_matching(pending, cx);
        }
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert!(w.compose.open);
        assert!(w.compose.error.is_some());
        assert!(w.last_error.is_none());
    });

    // Type To, Subject, Body and send
    ws.update(vcx, |w, cx| {
        w.handle_text_input("luke.s.esterhuizen@gmail.com", cx);
        w.active_input = ActiveInput::ComposeSubject;
        w.handle_text_input("Self Testt", cx);
        w.handle_backspace(cx);
        w.active_input = ActiveInput::ComposeBody;
        w.handle_text_input("Body line", cx);
        w.send_compose(cx);
        if let Some(pending) = w.pending_undo.as_ref().map(|p| p.id) {
            w.commit_pending_send_if_matching(pending, cx);
        }
    });
    vcx.run_until_parked();
    match cmd_rx.try_recv() {
        Ok(BackendCommand::SendEmail {
            from,
            to,
            subject,
            body,
        }) => {
            assert_eq!(from, "luke.s.esterhuizen@gmail.com");
            assert_eq!(to, "luke.s.esterhuizen@gmail.com");
            assert_eq!(subject, "Self Test");
            assert_eq!(body, "Body line");
        }
        Ok(BackendCommand::SendRichEmail {
            from,
            to,
            subject,
            text_body,
            html_body,
            ..
        }) => {
            assert_eq!(from, "luke.s.esterhuizen@gmail.com");
            assert_eq!(to, "luke.s.esterhuizen@gmail.com");
            assert_eq!(subject, "Self Test");
            assert_eq!(text_body, "Body line");
            assert!(html_body.is_some());
        }
        _ => panic!("Expected SendEmail/SendRichEmail from Compose"),
    }

    // 2. Reply & Reply All
    ws.update(vcx, |w, cx| {
        w.open_reply(false, cx);
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.compose.to, "alice@example.com");
        assert_eq!(w.compose.subject, "Re: Project Kickoff");
    });

    ws.update(vcx, |w, cx| {
        w.open_reply(true, cx);
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(
            w.compose.to,
            "alice@example.com, bob@example.com, carol@example.com"
        );
        assert_eq!(w.compose.subject, "Re: Project Kickoff");
    });

    ws.update(vcx, |w, cx| {
        w.handle_text_input("Sounds good!", cx);
        w.send_compose(cx);
        if let Some(pending) = w.pending_undo.as_ref().map(|p| p.id) {
            w.commit_pending_send_if_matching(pending, cx);
        }
    });
    assert!(matches!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SendEmail { .. } | BackendCommand::SendRichEmail { .. })
    ));

    // 3. Forward
    ws.update(vcx, |w, cx| {
        w.open_forward(cx);
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.compose.subject, "Fwd: Project Kickoff");
        assert!(w.compose.body.contains("Forwarded message"));
        assert!(w.compose.body.contains("let's ship Zem!"));
    });
    ws.update(vcx, |w, cx| {
        w.handle_text_input("luke.s.esterhuizen@gmail.com", cx);
        w.send_compose(cx);
        if let Some(pending) = w.pending_undo.as_ref().map(|p| p.id) {
            w.commit_pending_send_if_matching(pending, cx);
        }
    });
    assert!(matches!(
        cmd_rx.try_recv(),
        Ok(BackendCommand::SendEmail { .. } | BackendCommand::SendRichEmail { .. })
    ));

    // 4. Command Palette execution
    ws.update(vcx, |w, cx| {
        w.toggle_command_palette(cx);
    });
    vcx.run_until_parked();
    ws.update(vcx, |w, cx| {
        execute_palette_action(PaletteAction::OpenSettings, w, cx);
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_route, ActiveRoute::Settings);
        assert!(!w.command_palette_open);
    });
}

#[gpui::test]
fn test_search_bar_and_ctrl_k_email_search_flow(cx: &mut TestAppContext) {
    use zem::ui::command_palette::{PaletteEntry, build_palette_entries, execute_palette_entry};

    cx.update(zem::ui::init_ui);
    let (service, cmd_rx, _event_tx) = mock_service();
    let mut app_entity = None;
    let (_root, vcx) = cx.add_window_view(|window, cx| {
        let app = cx.new(|cx| ZemApp::new(test_config(), service, window, cx));
        let ws = app.read(cx).workspace().clone();
        ws.update(cx, |w, _| {
            w.persist_config = false;
        });
        app_entity = Some(app.clone());
        gpui_component::Root::new(app, window, cx)
    });
    let app = app_entity.unwrap();
    vcx.run_until_parked();
    let ws = app.read_with(vcx, |app, _| app.workspace().clone());

    // Switch out of demo mode with a real Inbox message
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(BackendEvent::ConnectionReady, cx);
        w.apply_backend_event(
            BackendEvent::FoldersLoaded(vec!["INBOX".into(), "Archive".into()]),
            cx,
        );
        w.apply_backend_event(
            BackendEvent::EnvelopesLoaded {
                folder: "INBOX".into(),
                envelopes: vec![EnvelopeSummary {
                    id: "10".into(),
                    from: "Spotify <no-reply@spotify.com>".into(),
                    to: "luke@example.com".into(),
                    cc: String::new(),
                    reply_to: String::new(),
                    subject: "Your Spotify login code".into(),
                    date: "2026-12-03".into(),
                    raw_date: "2026-12-03T12:00:00Z".into(),
                    message_id: "<10@spotify.com>".into(),
                    is_read: true,
                    ..Default::default()
                }],
            },
            cx,
        );
    });
    vcx.run_until_parked();
    while cmd_rx.try_recv().is_ok() {}

    // 1. Ctrl+K finds matching email and SearchMail entry
    ws.update(vcx, |w, cx| {
        w.toggle_command_palette(cx);
        w.handle_text_input("spotify", cx);
    });
    let entries = ws.read_with(vcx, |w, _| build_palette_entries(w));
    let email_entry = entries
        .iter()
        .find(|e| matches!(e, PaletteEntry::Email { envelope, .. } if envelope.id == "10"))
        .cloned()
        .expect("Ctrl+K should find Spotify email");

    // 2. Executing SearchMail populates search_query and triggers server search
    let search_mail_entry = entries
        .iter()
        .find(|e| matches!(e, PaletteEntry::SearchMail { .. }))
        .cloned()
        .expect("Ctrl+K should offer SearchMail");
    ws.update(vcx, |w, cx| {
        execute_palette_entry(search_mail_entry, w, cx);
    });
    ws.read_with(vcx, |w, _| {
        assert!(!w.command_palette_open);
        assert_eq!(w.search_query, "spotify");
        assert_eq!(w.active_input, ActiveInput::Search);
    });
    let mut saw_server_search = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(
            cmd,
            BackendCommand::SearchEmails {
                search_server: true,
                ..
            }
        ) {
            saw_server_search = true;
        }
    }
    assert!(saw_server_search, "Expected BackendCommand::SearchEmails with search_server=true");

    // 3. Receiving SearchResults from another folder merges it and clicking/opening requests GetMessage
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(
            BackendEvent::SearchResults {
                query: "spotify".into(),
                results: vec![(
                    "Archive".into(),
                    EnvelopeSummary {
                        id: "99".into(),
                        from: "Spotify <no-reply@spotify.com>".into(),
                        to: "luke@example.com".into(),
                        cc: String::new(),
                        reply_to: String::new(),
                        subject: "Archived Spotify receipt".into(),
                        date: "2026-11-01".into(),
                        raw_date: "2026-11-01T12:00:00Z".into(),
                        message_id: "<99@spotify.com>".into(),
                        is_read: true,
                        ..Default::default()
                    },
                )],
                from_server: true,
            },
            cx,
        );
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.visible_count(), 2);
        assert!(!w.searching);
    });

    // Execute direct email entry from Ctrl+K
    ws.update(vcx, |w, cx| {
        execute_palette_entry(email_entry, w, cx);
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.selected_email_uid.as_deref(), Some("10"));
    });
}

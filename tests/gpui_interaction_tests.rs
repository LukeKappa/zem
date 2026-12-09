use gpui::{
    AnyWindowHandle, AppContext, ClipboardItem, Entity, Keystroke, Modifiers, MouseButton,
    TestAppContext, VisualTestContext, point, px,
};
use zem::auth::provider::OAuthProvider;
use zem::backend::types::{BackendCommand, BackendEvent, EnvelopeSummary};
use zem::backend::BackendService;
use zem::config::{AccountSection, Config, EncryptionMode, ImapSection, OAuthSection, SmtpSection};
use zem::ui::command_palette::{PaletteEntry, build_palette_entries};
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

fn sample_envelopes() -> Vec<EnvelopeSummary> {
    vec![
        EnvelopeSummary {
            id: "10".into(),
            from: "Spotify <no-reply@spotify.com>".into(),
            to: "luke@example.com".into(),
            cc: String::new(),
            reply_to: String::new(),
            subject: "Your Spotify login code".into(),
            date: "2026-12-03".into(),
            raw_date: "2026-12-03T12:00:00Z".into(),
            message_id: "<10@spotify.com>".into(),
            is_read: false,
            ..Default::default()
        },
        EnvelopeSummary {
            id: "11".into(),
            from: "Reddit <noreply@reddit.com>".into(),
            to: "luke@example.com".into(),
            cc: String::new(),
            reply_to: String::new(),
            subject: "Here's your Reddit login link".into(),
            date: "2026-12-02".into(),
            raw_date: "2026-12-02T12:00:00Z".into(),
            message_id: "<11@reddit.com>".into(),
            is_read: true,
            ..Default::default()
        },
        EnvelopeSummary {
            id: "12".into(),
            from: "GitHub <notifications@github.com>".into(),
            to: "luke@example.com".into(),
            cc: String::new(),
            reply_to: String::new(),
            subject: "Run failed: pages build".into(),
            date: "2026-12-01".into(),
            raw_date: "2026-12-01T12:00:00Z".into(),
            message_id: "<12@github.com>".into(),
            is_read: true,
            ..Default::default()
        },
    ]
}

fn setup_real_mailbox_window<'a>(
    cx: &'a mut TestAppContext,
) -> (
    Entity<Workspace>,
    flume::Receiver<BackendCommand>,
    &'a mut VisualTestContext,
    AnyWindowHandle,
) {
    zem::set_external_open_disabled(true);
    cx.update(zem::ui::init_ui);
    let (cmd_tx, cmd_rx) = flume::unbounded();
    let (_event_tx, event_rx) = flume::unbounded();
    let service = BackendService { cmd_tx, event_rx };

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

    let win_handle = vcx.update(|window, _| window.window_handle());
    let ws = app.read_with(vcx, |app, _| app.workspace().clone());
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(BackendEvent::ConnectionReady, cx);
        w.apply_backend_event(
            BackendEvent::FoldersLoaded(vec!["INBOX".into(), "Archive".into()]),
            cx,
        );
        w.apply_backend_event(
            BackendEvent::EnvelopesLoaded {
                folder: "INBOX".into(),
                envelopes: sample_envelopes(),
            },
            cx,
        );
        w.apply_backend_event(
            BackendEvent::MessageLoaded {
                folder: "INBOX".into(),
                uid: "10".into(),
                body: "Use this Spotify login code: 559588".into(),
            },
            cx,
        );
    });
    vcx.run_until_parked();
    while cmd_rx.try_recv().is_ok() {}
    (ws, cmd_rx, vcx, win_handle)
}

fn type_text(vcx: &mut VisualTestContext, win: AnyWindowHandle, text: &str) {
    for ch in text.chars() {
        let ks = if ch == ' ' {
            Keystroke {
                modifiers: Modifiers::none(),
                key: "space".into(),
                key_char: Some(" ".into()),
            }
        } else {
            let s = ch.to_string();
            Keystroke {
                modifiers: Modifiers::none(),
                key: s.to_lowercase(),
                key_char: Some(s),
            }
        };
        vcx.dispatch_keystroke(win, ks);
    }
    vcx.run_until_parked();
}

fn click_selector(vcx: &mut VisualTestContext, selector: &'static str) {
    vcx.run_until_parked();
    let bounds = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("Missing debug_bounds for `{selector}`"));
    vcx.simulate_click(bounds.center(), Modifiers::none());
    vcx.run_until_parked();
}

#[gpui::test]
fn test_ctrl_k_search_ctrl_a_select_replace_delete_copy_cut_paste(cx: &mut TestAppContext) {
    let (ws, cmd_rx, vcx, win) = setup_real_mailbox_window(cx);

    // Open Ctrl+K via real keystroke
    vcx.simulate_keystrokes("ctrl-k");
    ws.read_with(vcx, |w, _| {
        assert!(w.command_palette_open);
        assert_eq!(w.active_input, ActiveInput::CommandPalette);
    });

    // Type "spotify" and verify email hit + BackendCommand::SearchEmails
    type_text(vcx, win, "spotify");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "spotify");
        let entries = build_palette_entries(w);
        assert!(
            entries
                .iter()
                .any(|e| matches!(e, PaletteEntry::Email { envelope, .. } if envelope.id == "10"))
        );
    });
    let mut saw_search = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, BackendCommand::SearchEmails { ref query, .. } if query == "spotify") {
            saw_search = true;
        }
    }
    assert!(saw_search, "Typing in Ctrl+K should dispatch BackendCommand::SearchEmails");

    // Ctrl+A selects all, Ctrl+C copies "spotify", typing "r" replaces entire selection
    vcx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(
        vcx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("spotify")
    );

    type_text(vcx, win, "r");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "r");
    });
    type_text(vcx, win, "eddit");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "reddit");
    });

    // Ctrl+A + Backspace clears all, Ctrl+V pastes "spotify", Ctrl+A + Delete clears all
    vcx.simulate_keystrokes("ctrl-a backspace");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "");
    });
    vcx.simulate_keystrokes("ctrl-v");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "spotify");
    });
    vcx.simulate_keystrokes("ctrl-a delete");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "");
    });

    // Type "github", Ctrl+A + Ctrl+X cuts it to clipboard, Ctrl+V pastes it back, Enter opens it
    type_text(vcx, win, "github");
    vcx.simulate_keystrokes("ctrl-a ctrl-x");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "");
    });
    assert_eq!(
        vcx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("github")
    );
    vcx.simulate_keystrokes("ctrl-v enter");
    ws.read_with(vcx, |w, _| {
        assert!(!w.command_palette_open);
        assert_eq!(w.selected_email_uid.as_deref(), Some("12"));
    });
}

#[gpui::test]
fn test_ctrl_k_down_arrow_search_all_mail_and_search_bar_ctrl_a_edge_cases(
    cx: &mut TestAppContext,
) {
    let (ws, cmd_rx, vcx, win) = setup_real_mailbox_window(cx);

    // Ctrl+K -> type "spotify" -> Down arrow selects "Search all mail" -> Enter runs it
    vcx.simulate_keystrokes("ctrl-k");
    type_text(vcx, win, "spotify");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.command_palette_query, "spotify", "palette_query should be spotify before down enter");
    });
    vcx.simulate_keystrokes("down enter");

    ws.read_with(vcx, |w, _| {
        assert!(!w.command_palette_open, "palette still open");
        assert_eq!(
            w.active_input,
            ActiveInput::Search,
            "unexpected active_input; compose_open={}, palette_idx={}, search_query={:?}",
            w.compose.open,
            w.command_palette_index,
            w.search_query
        );
        assert_eq!(w.search_query, "spotify");
        assert_eq!(w.visible_count(), 1);
    });

    // Server returns an archived hit for "spotify"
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
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.visible_count(), 2);
    });

    // In Search bar: Ctrl+A selects "spotify", typing "reddit login" (with space!) replaces it completely
    vcx.simulate_keystrokes("ctrl-a");
    type_text(vcx, win, "reddit login");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "reddit login");
        assert_eq!(w.visible_count(), 1);
        assert_eq!(w.visible_envelope_at(0).map(|e| e.id.as_str()), Some("11"));
    });

    // Mid-word cursor editing with Left arrow + Undo (Ctrl+Z) powered by gpui-component InputState
    vcx.simulate_keystrokes("left left left left left");
    type_text(vcx, win, "X");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "reddit Xlogin");
    });
    vcx.simulate_keystrokes("backspace");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "reddit login");
    });

    // Enter submits server search and selects first result
    while cmd_rx.try_recv().is_ok() {}
    vcx.simulate_keystrokes("enter");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.selected_email_uid.as_deref(), Some("11"));
    });

    // First Escape blurs search input; second Escape clears search query and restores all 3 emails
    vcx.simulate_keystrokes("escape");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_input, ActiveInput::None);
        assert_eq!(w.search_query, "reddit login");
    });
    vcx.simulate_keystrokes("escape");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "");
        assert_eq!(w.visible_count(), 3);
    });
}

#[gpui::test]
fn test_real_mouse_clicks_title_bar_search_clear_palette_and_unread_filter(
    cx: &mut TestAppContext,
) {
    let (ws, _cmd_rx, vcx, win) = setup_real_mailbox_window(cx);

    // Click Search box -> type "github" -> click Clear button
    click_selector(vcx, "title-search-box");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_input, ActiveInput::Search);
    });

    type_text(vcx, win, "github");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "github");
        assert_eq!(w.visible_count(), 1);
    });

    click_selector(vcx, "search-clear-btn");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "");
        assert_eq!(w.visible_count(), 3);
    });

    // Click Ctrl+K pill inside search box -> opens Command Palette (not stolen by search box)
    click_selector(vcx, "title-palette-btn");
    ws.read_with(vcx, |w, _| {
        assert!(w.command_palette_open);
        assert_eq!(w.active_input, ActiveInput::CommandPalette);
    });

    // Click first item in Command Palette ("New Message" -> opens Compose)
    click_selector(vcx, "cmd-item-0");
    ws.read_with(vcx, |w, _| {
        assert!(!w.command_palette_open);
        assert!(w.compose.open);
    });
    vcx.simulate_keystrokes("escape");

    // Click Unread / All segmented filter buttons
    click_selector(vcx, "filter-unread");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.filter, MailFilter::Unread);
        assert_eq!(w.visible_count(), 1);
    });
    click_selector(vcx, "filter-all");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.filter, MailFilter::All);
        assert_eq!(w.visible_count(), 3);
    });
}

#[gpui::test]
fn test_find_in_email_and_compose_ctrl_a_tab_shift_tab_and_overlay_switching(
    cx: &mut TestAppContext,
) {
    let (ws, _cmd_rx, vcx, win) = setup_real_mailbox_window(cx);

    // Ctrl+F opens Find in Email -> type -> Ctrl+A + Backspace -> type -> Esc
    vcx.simulate_keystrokes("ctrl-f");
    type_text(vcx, win, "login");
    ws.read_with(vcx, |w, _| {
        assert!(w.email_find_open);
        assert_eq!(w.active_input, ActiveInput::FindInEmail);
        assert_eq!(w.email_find_query, "login");
    });
    vcx.simulate_keystrokes("ctrl-a backspace");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.email_find_query, "");
    });
    type_text(vcx, win, "559588");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.email_find_query, "559588");
    });
    vcx.simulate_keystrokes("escape");
    ws.read_with(vcx, |w, _| {
        assert!(!w.email_find_open);
        assert_eq!(w.active_input, ActiveInput::None);
    });

    // Ctrl+N opens Compose -> Ctrl+A replace To -> Tab -> Subject -> Tab -> Body -> Shift+Tab -> Ctrl+A Delete
    vcx.simulate_keystrokes("ctrl-n");
    type_text(vcx, win, "alice@test.com");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.compose.to, "alice@test.com", "compose.to after first type_text");
    });
    vcx.simulate_keystrokes("ctrl-a");
    type_text(vcx, win, "bob@test.com");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.compose.to, "bob@test.com", "compose.to after ctrl-a + bob");
    });
    vcx.simulate_keystrokes("tab");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_input, ActiveInput::ComposeSubject, "after first tab");
    });
    type_text(vcx, win, "Hello");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.compose.subject, "Hello", "after typing Hello");
    });
    vcx.simulate_keystrokes("tab");
    type_text(vcx, win, "Line 1");
    vcx.simulate_keystrokes("enter");
    type_text(vcx, win, "Line 2");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_input, ActiveInput::ComposeBody, "before shift-tab");
        assert_eq!(w.compose.body, "Line 1\nLine 2", "body before shift-tab");
    });
    vcx.simulate_keystrokes("shift-tab");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_input, ActiveInput::ComposeSubject, "after shift-tab");
    });
    vcx.simulate_keystrokes("ctrl-a delete");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.compose.to, "bob@test.com");
        assert_eq!(w.compose.subject, "");
        assert_eq!(w.compose.body, "Line 1\nLine 2");
        assert_eq!(w.active_input, ActiveInput::ComposeSubject);
    });
    vcx.simulate_keystrokes("escape");

    // Overlay mutual exclusion: Ctrl+K then Ctrl+N closes palette and opens Compose cleanly
    vcx.simulate_keystrokes("ctrl-k ctrl-n");
    ws.read_with(vcx, |w, _| {
        assert!(!w.command_palette_open);
        assert!(w.compose.open);
        assert_eq!(w.active_input, ActiveInput::ComposeTo);
    });
    vcx.simulate_keystrokes("escape");

    // '/' opens search bar, Ctrl+Backspace deletes last word, Ctrl+A + Backspace clears all
    vcx.write_to_clipboard(ClipboardItem::new_string("unused".into()));
    vcx.simulate_keystrokes("/");
    type_text(vcx, win, "reddit login");
    vcx.simulate_keystrokes("ctrl-backspace");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "reddit ");
    });
    vcx.simulate_keystrokes("ctrl-a backspace");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.search_query, "");
        assert_eq!(w.active_route, ActiveRoute::Mail);
    });
}

#[gpui::test]
fn test_title_bar_drag_and_window_controls_do_not_swallow_mouse_down(cx: &mut TestAppContext) {
    let (ws, _cmd_rx, vcx, _win) = setup_real_mailbox_window(cx);
    vcx.run_until_parked();

    let drag_bounds = vcx
        .debug_bounds("titlebar-drag-region")
        .expect("Missing debug_bounds for titlebar-drag-region");

    let draws_window_controls = cfg!(target_os = "windows")
        || (cfg!(target_os = "linux")
            && matches!(
                vcx.update(|w, _| w.window_decorations()),
                gpui::Decorations::Client { .. }
            ));

    // Drag region & window control buttons sit outside `zem-workspace-body`'s `track_focus`,
    // so clicking them must NEVER trigger focus-transfer `prevent_default()` that would swallow
    // Windows `WM_NCLBUTTONDOWN` (HTCAPTION / HTMINBUTTON / HTMAXBUTTON / HTCLOSE) or Linux drag.
    let mut non_client_points = vec![(
        "titlebar-drag-region",
        point(drag_bounds.left() + px(24.), drag_bounds.center().y),
    )];

    if draws_window_controls {
        let min_bounds = vcx
            .debug_bounds("win-btn-min")
            .expect("Missing debug_bounds for win-btn-min");
        let max_bounds = vcx
            .debug_bounds("win-btn-max")
            .expect("Missing debug_bounds for win-btn-max");
        let close_bounds = vcx
            .debug_bounds("win-btn-close")
            .expect("Missing debug_bounds for win-btn-close");
        non_client_points.push(("win-btn-min", min_bounds.center()));
        non_client_points.push(("win-btn-max", max_bounds.center()));
        non_client_points.push(("win-btn-close", close_bounds.center()));
    }

    for (label, pos) in non_client_points {
        vcx.simulate_mouse_down(pos, MouseButton::Left, Modifiers::none());
        let prevented = vcx.update(|window, _| window.default_prevented());
        assert!(
            !prevented,
            "{label} MouseDown must not call window.prevent_default()"
        );
        vcx.simulate_mouse_up(pos, MouseButton::Left, Modifiers::none());
    }

    // Interactive title bar controls (like title-search-box) still handle clicks properly
    click_selector(vcx, "title-search-box");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_input, ActiveInput::Search);
    });
}

#[gpui::test]
fn test_gmail_parity_chords_shortcuts_category_tabs_bulk_select_and_compose_guardrails(
    cx: &mut TestAppContext,
) {
    let (ws, _cmd_rx, vcx, win) = setup_real_mailbox_window(cx);
    vcx.run_until_parked();

    // 1. `g` + `s` navigates to Starred; `g` + `i` navigates back to INBOX
    vcx.simulate_keystrokes("g s");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_route, ActiveRoute::Starred);
    });
    vcx.simulate_keystrokes("g i");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.active_route, ActiveRoute::Mail);
        assert_eq!(w.selected_folder, "INBOX");
    });

    // 2. `?` opens Keyboard Shortcuts cheat-sheet, Escape closes it
    vcx.dispatch_keystroke(win, Keystroke::parse("shift-/").unwrap());
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| assert!(w.shortcuts_modal_open));
    vcx.simulate_keystrokes("escape");
    ws.read_with(vcx, |w, _| assert!(!w.shortcuts_modal_open));

    // 3. `x` selects row, `s` rotates Superstar, `+` marks Important, `m` mutes
    vcx.simulate_keystrokes("x");
    ws.read_with(vcx, |w, _| assert_eq!(w.selected_uids.len(), 1));
    vcx.simulate_keystrokes("s");
    ws.read_with(vcx, |w, _| {
        let env = w.selected_envelope().unwrap();
        assert!(env.star_type.is_some());
    });
    vcx.dispatch_keystroke(win, Keystroke::parse("=").unwrap());
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert!(w.selected_envelope().unwrap().is_important);
    });
    vcx.simulate_keystrokes("m");
    ws.read_with(vcx, |w, _| {
        assert!(w.selected_envelope().unwrap().is_muted);
    });

    // 4. Category tabs filter Inbox rows AND never trigger eager LoadMoreEnvelopes when empty
    while _cmd_rx.try_recv().is_ok() {}
    ws.update(vcx, |w, cx| {
        w.has_more_pages = true;
        w.set_category_tab(zem::backend::types::InboxCategory::Social, cx);
    });
    vcx.run_until_parked();
    let mut fired_load_more = false;
    while let Ok(cmd) = _cmd_rx.try_recv() {
        if matches!(cmd, zem::backend::BackendCommand::LoadMoreEnvelopes { .. }) {
            fired_load_more = true;
        }
    }
    assert!(
        !fired_load_more,
        "Empty category tab with has_more_pages=true must NOT eagerly trigger LoadMoreEnvelopes"
    );
    ws.update(vcx, |w, cx| {
        w.set_category_tab(zem::backend::types::InboxCategory::Updates, cx);
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(
            w.active_category_tab,
            zem::backend::types::InboxCategory::Updates
        );
    });
    ws.update(vcx, |w, cx| {
        w.has_more_pages = false;
        w.set_category_tab(zem::backend::types::InboxCategory::Primary, cx);
    });

    // 5. Show Original modal opens & closes with Escape
    ws.update(vcx, |w, cx| {
        w.is_demo_mode = true;
        w.open_show_original(cx);
    });
    ws.read_with(vcx, |w, _| assert!(w.show_original_open));
    vcx.simulate_keystrokes("escape");
    ws.read_with(vcx, |w, _| assert!(!w.show_original_open));

    // 6. Compose guardrails, Templates, and Schedule Send
    ws.update(vcx, |w, cx| w.open_compose(cx));
    vcx.run_until_parked();
    ws.update(vcx, |w, cx| {
        w.compose.to = "alice@example.com".into();
        w.compose.subject = "Contract".into();
        w.compose.body = "Please see attached PDF.".into();
        w.save_compose_as_template(cx);
    });
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.templates.len(), 1);
        assert!(zem::ui::rich_body::detect_forgotten_attachment(
            &w.compose.body,
            0
        ));
    });
    ws.update(vcx, |w, cx| {
        w.schedule_compose_send(3600, cx);
    });
    ws.read_with(vcx, |w, _| {
        assert!(!w.compose.open);
        assert_eq!(w.scheduled_sends.len(), 1);
    });

    // 7. Scheduled & Snoozed routes render and support Cancel-to-Draft & Unsnooze
    ws.update(vcx, |w, cx| {
        w.set_route(ActiveRoute::Scheduled, cx);
    });
    vcx.run_until_parked();
    let sched_id = ws.read_with(vcx, |w, _| w.scheduled_sends[0].id);
    ws.update(vcx, |w, cx| {
        w.cancel_scheduled_send(sched_id, cx);
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert!(w.scheduled_sends.is_empty());
        assert!(w.compose.open);
        assert_eq!(w.compose.to, "alice@example.com");
    });
    ws.update(vcx, |w, cx| w.close_compose(cx));

    ws.update(vcx, |w, cx| {
        w.snooze_selected(24, cx);
        w.set_route(ActiveRoute::Snoozed, cx);
    });
    vcx.run_until_parked();
    let snoozed_pair = ws.read_with(vcx, |w, _| {
        assert_eq!(w.snoozed.len(), 1);
        (w.snoozed[0].folder.clone(), w.snoozed[0].uid.clone())
    });
    ws.update(vcx, |w, cx| {
        w.unsnooze_email(&snoozed_pair.0, &snoozed_pair.1, cx);
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert!(w.snoozed.is_empty());
    });

    // 8. Signature auto-append, Compose attachments, Draft save/load & SendRichEmail
    ws.update(vcx, |w, cx| {
        w.set_route(ActiveRoute::Mail, cx);
        w.set_signature("Best,\nLuke".into(), cx);
        w.open_compose(cx);
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert!(w.compose.body.contains("Best,\nLuke"));
    });
    ws.update(vcx, |w, cx| {
        w.compose.to = "bob@example.com".into();
        w.compose.subject = "With Attachment".into();
        w.compose.body = "Please see attached report.".into();
        w.add_compose_attachment(std::path::PathBuf::from("report.pdf"), cx);
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.compose.attachments.len(), 1);
        assert!(!zem::ui::rich_body::detect_forgotten_attachment(
            &w.compose.body,
            w.compose.attachments.len()
        ));
    });
    ws.update(vcx, |w, cx| w.save_compose_draft(cx));
    vcx.run_until_parked();
    let draft_id = ws.read_with(vcx, |w, _| {
        assert!(!w.compose.open);
        assert_eq!(w.compose_drafts.len(), 1);
        w.compose_drafts[0].id
    });
    ws.update(vcx, |w, cx| w.load_compose_draft(draft_id, cx));
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert!(w.compose.open);
        assert_eq!(w.compose.attachments.len(), 1);
    });
    while _cmd_rx.try_recv().is_ok() {}
    ws.update(vcx, |w, cx| {
        w.set_undo_send_secs(0, cx);
        w.send_compose(cx);
    });
    vcx.run_until_parked();
    let mut saw_rich_with_att = false;
    while let Ok(cmd) = _cmd_rx.try_recv() {
        if let zem::backend::BackendCommand::SendRichEmail {
            html_body,
            attachments,
            ..
        } = cmd
        {
            if html_body.is_some() && attachments == vec!["report.pdf".to_string()] {
                saw_rich_with_att = true;
            }
        }
    }
    assert!(saw_rich_with_att, "Expected SendRichEmail with html_body and attachment");

    // 9. EmailList densities & Move-to-Folder
    for density in zem::backend::types::DisplayDensity::ALL {
        ws.update(vcx, |w, cx| w.set_display_density(density, cx));
        vcx.run_until_parked();
    }
    ws.update(vcx, |w, cx| {
        w.move_selected_email("Archive", cx);
    });
    vcx.run_until_parked();

    // 10. SettingsView route, labels/templates/filters management, and IMAP/SMTP config
    ws.update(vcx, |w, cx| {
        w.create_user_label("Work", cx);
        w.set_route(ActiveRoute::Settings, cx);
    });
    vcx.run_until_parked();
    let label_id = ws.read_with(vcx, |w, _| w.user_labels[0].id.clone());
    ws.update(vcx, |w, cx| {
        w.delete_user_label(&label_id, cx);
        w.configure_imap_smtp_account(
            "Alice".into(),
            "alice@fastmail.com".into(),
            "imap.fastmail.com".into(),
            993,
            "smtp.fastmail.com".into(),
            465,
            String::new(),
            cx,
        );
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.config.account.email, "alice@fastmail.com");
        assert_eq!(w.config.imap.host, "imap.fastmail.com");
        assert_eq!(w.config.smtp.as_ref().unwrap().host, "smtp.fastmail.com");
    });
}

#[gpui::test]
fn test_email_viewer_drag_select_and_copy(cx: &mut TestAppContext) {
    let (_ws, _cmd_rx, vcx, win) = setup_real_mailbox_window(cx);
    vcx.run_until_parked();
    let bounds = vcx
        .debug_bounds("viewer-subject-wrap")
        .expect("viewer-subject-wrap bounds");
    let start = point(bounds.left() + px(2.), bounds.center().y);
    let end = point(bounds.right() - px(2.), bounds.center().y);

    vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    vcx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();

    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();

    let copied = vcx.read_from_clipboard().and_then(|c| c.text());
    assert!(
        copied.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
        "Expected Ctrl+C after dragging across subject to copy text, got: {copied:?}"
    );

    // Also test dragging across the email body ("Use this Spotify login code: 559588")
    let body_bounds = vcx
        .debug_bounds("viewer-body-wrap")
        .expect("viewer-body-wrap bounds");
    let b_start = point(body_bounds.left() + px(2.), body_bounds.top() + px(10.));
    let b_end = point(body_bounds.right() - px(2.), body_bounds.top() + px(10.));
    vcx.simulate_mouse_down(b_start, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(b_end, Some(MouseButton::Left), Modifiers::none());
    vcx.simulate_mouse_up(b_end, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();

    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();

    let copied_body = vcx.read_from_clipboard().and_then(|c| c.text());
    assert!(
        copied_body
            .as_deref()
            .map(|s| s.contains("559588"))
            .unwrap_or(false),
        "Expected Ctrl+C after dragging across body to contain 559588, got: {copied_body:?}"
    );

    // Load a multi-paragraph HTML card email (like a login code email) and test drag + double-click
    _ws.update(vcx, |w, cx| {
        w.apply_backend_event(
            BackendEvent::MessageLoaded {
                folder: "INBOX".into(),
                uid: "10".into(),
                body: concat!(
                    "<html><body><div style=\"border:1px solid #333;padding:16px;\">",
                    "<p>708153</p>",
                    "<p>Enter this code in the app to sign in. It expires in 5 minutes.</p>",
                    "</div></body></html>"
                )
                .into(),
            },
            cx,
        );
    });
    vcx.run_until_parked();

    let card_body = vcx
        .debug_bounds("viewer-body-wrap")
        .expect("viewer-body-wrap bounds for html card");
    // Multi-paragraph drag across the card
    let c_start = point(card_body.left() + px(4.), card_body.top() + px(18.));
    let c_end = point(card_body.right() - px(4.), card_body.bottom() - px(12.));
    vcx.simulate_mouse_down(c_start, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(c_end, Some(MouseButton::Left), Modifiers::none());
    vcx.simulate_mouse_up(c_end, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();

    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();

    let copied_card = vcx.read_from_clipboard().and_then(|c| c.text());
    assert!(
        copied_card
            .as_deref()
            .map(|s| s.contains("708153") && s.contains("Enter this code"))
            .unwrap_or(false),
        "Expected multi-paragraph card selection to contain 708153 and body text, got: {copied_card:?}"
    );

    // 4. Right-to-left drag across subject + toolbar Copy button
    let subj_bounds = vcx
        .debug_bounds("viewer-subject-wrap")
        .expect("viewer-subject-wrap bounds");
    let rtl_start = point(subj_bounds.right() - px(2.), subj_bounds.center().y);
    let rtl_end = point(subj_bounds.left() + px(2.), subj_bounds.center().y);
    vcx.simulate_mouse_down(rtl_start, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(rtl_end, Some(MouseButton::Left), Modifiers::none());
    vcx.simulate_mouse_up(rtl_end, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();

    let copy_btn = vcx
        .debug_bounds("btn-copy-selection")
        .expect("Copy toolbar button should appear when text is selected");
    vcx.write_to_clipboard(ClipboardItem::new_string("__CLEARED__".into()));
    vcx.simulate_mouse_down(copy_btn.center(), MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_up(copy_btn.center(), MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();

    let copied_via_btn = vcx.read_from_clipboard().and_then(|c| c.text());
    assert!(
        copied_via_btn
            .as_deref()
            .map(|s| s.contains("Spotify"))
            .unwrap_or(false),
        "Expected toolbar Copy button to copy RTL-selected subject, got: {copied_via_btn:?}"
    );
    _ws.read_with(vcx, |w, _| {
        assert_eq!(w.status_message, "Copied to clipboard");
    });

    // 5. Escape clears selection and hides toolbar Copy button
    vcx.simulate_mouse_down(rtl_start, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(rtl_end, Some(MouseButton::Left), Modifiers::none());
    vcx.simulate_mouse_up(rtl_end, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("btn-copy-selection").is_some());

    vcx.simulate_keystrokes("escape");
    let _ = vcx.refresh();
    vcx.run_until_parked();
    vcx.write_to_clipboard(ClipboardItem::new_string("__CLEARED__".into()));
    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();
    let after_esc_clip = vcx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(
        after_esc_clip.as_deref(),
        Some("__CLEARED__"),
        "Escape should clear text selection so Ctrl+C does not copy"
    );

    // 6. Double-click (click_count = 2) selects a single word ("Spotify") and Ctrl+C copies it
    let word_pt = point(subj_bounds.left() + px(72.), subj_bounds.center().y);
    vcx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: word_pt,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    vcx.simulate_mouse_up(word_pt, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    vcx.write_to_clipboard(ClipboardItem::new_string("__CLEARED__".into()));
    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();
    let dbl_copied = vcx.read_from_clipboard().and_then(|c| c.text());
    assert!(
        dbl_copied
            .as_deref()
            .map(|s| !s.is_empty() && !s.contains(' ') && s != "__CLEARED__")
            .unwrap_or(false),
        "Expected double-click to select a single word, got: {dbl_copied:?}"
    );

    // 6b. Triple-click (click_count = 3) selects the entire subject line
    vcx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: word_pt,
        modifiers: Modifiers::none(),
        click_count: 3,
        first_mouse: false,
    });
    vcx.simulate_mouse_up(word_pt, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    vcx.write_to_clipboard(ClipboardItem::new_string("__CLEARED__".into()));
    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();
    let triple_copied = vcx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(
        triple_copied.as_deref(),
        Some("Your Spotify login code"),
        "Expected triple-click to select the full subject block"
    );

    // 7. Standalone RichBlock::Link is selectable on drag
    _ws.update(vcx, |w, cx| {
        w.apply_backend_event(
            BackendEvent::MessageLoaded {
                folder: "INBOX".into(),
                uid: "10".into(),
                body: "<html><body><a href=\"https://example.com/job\">Junior Software Engineer Johannesburg</a></body></html>".into(),
            },
            cx,
        );
    });
    vcx.run_until_parked();
    let link_body = vcx
        .debug_bounds("viewer-body-wrap")
        .expect("viewer-body-wrap bounds for link");
    let l_start = point(link_body.left() + px(2.), link_body.top() + px(10.));
    let l_end = point(link_body.right() - px(2.), link_body.top() + px(10.));
    vcx.simulate_mouse_down(l_start, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(l_end, Some(MouseButton::Left), Modifiers::none());
    vcx.simulate_mouse_up(l_end, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    vcx.write_to_clipboard(ClipboardItem::new_string("__CLEARED__".into()));
    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();
    let copied_link = vcx.read_from_clipboard().and_then(|c| c.text());
    assert!(
        copied_link
            .as_deref()
            .map(|s| s.contains("Junior Software Engineer"))
            .unwrap_or(false),
        "Expected standalone link text to be drag-selectable, got: {copied_link:?}"
    );

    // 8. Switching emails clears selection so Ctrl+C does not copy stale text
    _ws.update(vcx, |w, cx| {
        w.select_next_email(cx);
    });
    vcx.run_until_parked();
    vcx.write_to_clipboard(ClipboardItem::new_string("__CLEARED__".into()));
    vcx.dispatch_keystroke(
        win,
        Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::none()
            },
            key: "c".into(),
            key_char: None,
        },
    );
    vcx.run_until_parked();
    assert_eq!(
        vcx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("__CLEARED__"),
        "Switching emails should clear text selection"
    );
}

use gpui::{AppContext, Modifiers, VisualTestContext, px, size};
use zem::auth::provider::OAuthProvider;
use zem::ui::rich_body::RichEmailPayload;
use zem::backend::types::{
    DisplayDensity, InboxCategory, InboxLayout, LocalFilter, ReadingPaneMode, ScheduledEmail,
    SnoozedItem, UserLabel,
};
use zem::backend::{BackendCommand, BackendEvent, BackendService, EnvelopeSummary};
use zem::config::{AccountSection, Config, EncryptionMode, ImapSection, OAuthSection, SmtpSection};
use zem::ui::ZemApp;
use zem::ui::workspace::{ActiveInput, ActiveRoute, MailFilter, Workspace};

fn test_config() -> Config {
    Config {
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
        smtp: Some(SmtpSection {
            host: "smtp.gmail.com".into(),
            port: 587,
            encryption: EncryptionMode::Starttls,
            login: "luke@example.com".into(),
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
            id: "101".into(),
            from: "Alice Chen <alice@example.com>".into(),
            to: "luke@example.com".into(),
            cc: "bob@example.com".into(),
            reply_to: String::new(),
            subject: "Quarterly Review".into(),
            date: "2026-12-06".into(),
            raw_date: "2026-12-06T10:00:00Z".into(),
            message_id: "<101@example.com>".into(),
            is_read: false,
            is_important: true,
            has_attachment: true,
            category: InboxCategory::Primary,
            ..Default::default()
        },
        EnvelopeSummary {
            id: "102".into(),
            from: "LinkedIn <messages-noreply@linkedin.com>".into(),
            to: "luke@example.com".into(),
            cc: String::new(),
            reply_to: String::new(),
            subject: "New connection request".into(),
            date: "2026-12-05".into(),
            raw_date: "2026-12-05T10:00:00Z".into(),
            message_id: "<102@linkedin.com>".into(),
            is_read: true,
            category: InboxCategory::Social,
            ..Default::default()
        },
        EnvelopeSummary {
            id: "103".into(),
            from: "Store <deals@store.com>".into(),
            to: "luke@example.com".into(),
            cc: String::new(),
            reply_to: String::new(),
            subject: "Weekend Promo".into(),
            date: "2026-12-04".into(),
            raw_date: "2026-12-04T10:00:00Z".into(),
            message_id: "<103@store.com>".into(),
            is_read: true,
            category: InboxCategory::Promotions,
            ..Default::default()
        },
    ]
}

fn setup_app(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::Entity<ZemApp>,
    gpui::Entity<Workspace>,
    flume::Receiver<BackendCommand>,
    &mut VisualTestContext,
) {
    zem::set_external_open_disabled(true);
    cx.update(zem::ui::init_ui);
    let (cmd_tx, cmd_rx) = flume::unbounded();
    let (_event_tx, event_rx) = flume::unbounded();
    let service = BackendService { cmd_tx, event_rx };

    let mut app_out = None;
    let mut ws_out = None;
    let (_root, vcx) = cx.add_window_view(|window, cx| {
        window.resize(size(px(1400.), px(960.)));
        let app = cx.new(|cx| ZemApp::new(test_config(), service, window, cx));
        let ws = app.read(cx).workspace().clone();
        ws.update(cx, |w, _| {
            w.persist_config = false;
        });
        app_out = Some(app.clone());
        ws_out = Some(ws);
        gpui_component::Root::new(app, window, cx)
    });
    vcx.run_until_parked();

    let app = app_out.unwrap();
    let ws = ws_out.unwrap();
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(BackendEvent::ConnectionReady, cx);
        w.apply_backend_event(
            BackendEvent::FoldersLoaded(vec![
                "INBOX".into(),
                "Sent".into(),
                "Archive".into(),
                "Trash".into(),
            ]),
            cx,
        );
        w.apply_backend_event(
            BackendEvent::EnvelopesLoaded {
                folder: "INBOX".into(),
                envelopes: sample_envelopes(),
            },
            cx,
        );
    });
    vcx.run_until_parked();
    (app, ws, cmd_rx, vcx)
}

fn assert_bounds(
    vcx: &mut VisualTestContext,
    selector: &'static str,
) -> gpui::Bounds<gpui::Pixels> {
    let b = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("Missing debug_bounds for `{selector}`"));
    assert!(
        b.size.width > px(0.) && b.size.height > px(0.),
        "Empty bounds for `{selector}`: {b:?}"
    );
    b
}

fn click_selector(vcx: &mut VisualTestContext, selector: &'static str) {
    let b = assert_bounds(vcx, selector);
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
}

fn click_backdrop_corner(vcx: &mut VisualTestContext, selector: &'static str) {
    let b = assert_bounds(vcx, selector);
    vcx.simulate_click(gpui::point(b.left() + px(12.), b.top() + px(60.)), Modifiers::none());
    vcx.run_until_parked();
}

#[gpui::test]
fn interact_title_bar_activity_rail_sidebar_and_status_bar(cx: &mut gpui::TestAppContext) {
    let (_app, ws, cmd_rx, vcx) = setup_app(cx);

    // Seed a custom user label so Sidebar renders LABELS + delete button
    ws.update(vcx, |w, cx| {
        w.user_labels.push(UserLabel {
            id: "lbl_work".into(),
            name: "Work".into(),
            bg_color: Some("#3b82f6".into()),
            text_color: Some("#ffffff".into()),
            is_system: false,
        });
        cx.notify();
    });
    vcx.run_until_parked();

    // Title bar: filter-unread -> filter-all -> title-search-box -> search-clear-btn -> title-palette-btn -> title-compose-btn
    click_selector(vcx, "filter-unread");
    ws.read_with(vcx, |w, _| assert_eq!(w.filter, MailFilter::Unread));
    click_selector(vcx, "filter-all");
    ws.read_with(vcx, |w, _| assert_eq!(w.filter, MailFilter::All));

    click_selector(vcx, "title-search-box");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_input, ActiveInput::Search));
    vcx.simulate_keystrokes("quarterly");
    vcx.run_until_parked();
    click_selector(vcx, "search-clear-btn");
    ws.read_with(vcx, |w, _| assert!(w.search_query.is_empty()));

    click_selector(vcx, "title-palette-btn");
    ws.read_with(vcx, |w, _| assert!(w.command_palette_open));
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| assert!(!w.command_palette_open));

    click_selector(vcx, "title-compose-btn");
    ws.read_with(vcx, |w, _| assert!(w.compose.open));
    click_selector(vcx, "compose-close-x");
    ws.read_with(vcx, |w, _| assert!(!w.compose.open));

    // Activity Rail: Starred -> Mail -> Compose -> Settings -> Back
    click_selector(vcx, "rail-starred");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Starred));
    click_selector(vcx, "rail-mail");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Mail));
    click_selector(vcx, "rail-compose");
    ws.read_with(vcx, |w, _| assert!(w.compose.open));
    click_selector(vcx, "compose-close-x");
    click_selector(vcx, "rail-settings");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Settings));
    click_selector(vcx, "settings-back-btn");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Mail));

    // Sidebar: folder row -> user label filter -> user label delete -> views -> account card -> sidebar toggle
    click_selector(vcx, "sidebar-folder-1");
    ws.read_with(vcx, |w, _| assert_eq!(w.selected_folder, "Sent"));
    click_selector(vcx, "sidebar-folder-0");
    ws.read_with(vcx, |w, _| assert_eq!(w.selected_folder, "INBOX"));

    click_selector(vcx, "sidebar-user-label-0");
    ws.read_with(vcx, |w, _| assert_eq!(w.search_query, "label:Work"));
    click_selector(vcx, "search-clear-btn");
    click_selector(vcx, "sidebar-user-label-del-0");
    ws.read_with(vcx, |w, _| assert!(w.user_labels.is_empty()));

    click_selector(vcx, "sidebar-view-unread");
    ws.read_with(vcx, |w, _| assert_eq!(w.filter, MailFilter::Unread));
    click_selector(vcx, "sidebar-view-unread");
    click_selector(vcx, "sidebar-view-starred");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Starred));
    click_selector(vcx, "view-snoozed");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Snoozed));
    click_selector(vcx, "view-scheduled");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Scheduled));
    click_selector(vcx, "rail-mail");

    click_selector(vcx, "sidebar-account-card");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Settings));
    click_selector(vcx, "settings-back-btn");

    click_selector(vcx, "title-sidebar-toggle");
    ws.read_with(vcx, |w, _| assert!(w.sidebar_collapsed));
    click_selector(vcx, "title-sidebar-toggle");
    ws.read_with(vcx, |w, _| assert!(!w.sidebar_collapsed));

    // Status bar: Sync & Theme cycle
    while cmd_rx.try_recv().is_ok() {}
    click_selector(vcx, "status-sync-now");
    let mut saw_sync = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, BackendCommand::ForceSync) {
            saw_sync = true;
        }
    }
    assert!(saw_sync, "Expected ForceSync from status-sync-now");

    let initial_theme = ws.read_with(vcx, |w, _| w.theme.name.clone());
    click_selector(vcx, "status-theme-cycle");
    let next_theme = ws.read_with(vcx, |w, _| w.theme.name.clone());
    assert_ne!(initial_theme, next_theme);

    // Draggable title bar region always renders; custom window controls render on Windows
    // and Linux client-side-decorated windows (omitted on macOS and Linux SSD windows).
    assert_bounds(vcx, "titlebar-drag-region");
    let draws_window_controls = cfg!(target_os = "windows")
        || (cfg!(target_os = "linux")
            && matches!(
                vcx.update(|w, _| w.window_decorations()),
                gpui::Decorations::Client { .. }
            ));
    if draws_window_controls {
        assert_bounds(vcx, "win-btn-min");
        assert_bounds(vcx, "win-btn-max");
        assert_bounds(vcx, "win-btn-close");
    }
}

#[gpui::test]
fn interact_email_list_tabs_chips_bulk_actions_snoozed_and_scheduled(cx: &mut gpui::TestAppContext) {
    let (_app, ws, _cmd_rx, vcx) = setup_app(cx);

    // Category tabs
    click_selector(vcx, "cat-tab-1");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_category_tab, InboxCategory::Social));
    click_selector(vcx, "cat-tab-2");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_category_tab, InboxCategory::Promotions));
    click_selector(vcx, "cat-tab-0");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_category_tab, InboxCategory::Primary));

    // Row star & checkbox & bulk actions
    click_selector(vcx, "email-star-0");
    ws.read_with(vcx, |w, _| assert!(w.starred_uids.contains("101")));
    click_selector(vcx, "email-check-0");
    ws.read_with(vcx, |w, _| assert!(w.selected_uids.contains("101")));

    click_selector(vcx, "bulk-all");
    click_selector(vcx, "bulk-read");
    click_selector(vcx, "bulk-none");
    ws.read_with(vcx, |w, _| assert!(w.selected_uids.is_empty()));

    click_selector(vcx, "email-check-0");
    click_selector(vcx, "bulk-archive");
    ws.read_with(vcx, |w, _| assert_eq!(w.visible_count(), 0));

    // Restore envelope & test search chips + Snoozed/Scheduled row buttons
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(
            BackendEvent::EnvelopesLoaded {
                folder: "INBOX".into(),
                envelopes: sample_envelopes(),
            },
            cx,
        );
        w.set_search_query("Quarterly".into(), cx);
    });
    vcx.run_until_parked();
    click_selector(vcx, "chip-has-att");
    ws.read_with(vcx, |w, _| assert!(w.search_query.contains("has:attachment")));
    click_selector(vcx, "chip-is-unread");
    ws.read_with(vcx, |w, _| assert!(w.search_query.contains("is:unread")));
    click_selector(vcx, "chip-create-filter");
    ws.read_with(vcx, |w, _| assert_eq!(w.local_filters.len(), 1));
    click_selector(vcx, "search-clear-btn");

    // Snoozed & Scheduled routes
    ws.update(vcx, |w, cx| {
        w.snoozed.push(SnoozedItem {
            folder: "INBOX".into(),
            uid: "101".into(),
            wake_at_epoch: 1_900_000_000,
        });
        w.scheduled_sends.push(ScheduledEmail {
            id: 1,
            from: "luke@example.com".into(),
            to: "alice@example.com".into(),
            cc: String::new(),
            bcc: String::new(),
            subject: "Scheduled Msg".into(),
            body: "Hi".into(),
            send_at_epoch: 1_900_000_000,
            in_reply_to: None,
            references: None,
        });
        w.set_route(ActiveRoute::Snoozed, cx);
    });
    vcx.run_until_parked();
    click_selector(vcx, "unsnooze-btn-0");
    ws.read_with(vcx, |w, _| assert!(w.snoozed.is_empty()));

    click_selector(vcx, "view-scheduled");
    click_selector(vcx, "cancel-scheduled-0");
    ws.read_with(vcx, |w, _| {
        assert!(w.scheduled_sends.is_empty());
        assert!(w.compose.open);
    });
    click_selector(vcx, "compose-close-x");
}

#[gpui::test]
fn interact_email_viewer_toolbar_move_find_attachments_ics_and_quoted(
    cx: &mut gpui::TestAppContext,
) {
    let (_app, ws, cmd_rx, vcx) = setup_app(cx);

    let payload = RichEmailPayload {
        html: Some(
            "<p>Meeting invite with <img src=\"https://example.com/pic.png\"> and quote:</p>\
             <div class=\"gmail_quote\">Previous thread line</div>"
                .into(),
        ),
        text: Some("Meeting invite".into()),
        attachments: vec![zem::ui::rich_body::AttachmentMeta {
            filename: "agenda.pdf".into(),
            mime: "application/pdf".into(),
            size_bytes: 2048,
            index: 0,
            content_id: None,
        }],
        unsubscribe: zem::backend::gmail_api::parse_list_unsubscribe(
            Some("<https://example.com/unsub>"),
            Some("List-Unsubscribe=One-Click"),
        ),
        calendar_invite: zem::backend::gmail_api::parse_ics_invite(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Sync Call\nDTSTART:20261210T100000Z\nEND:VEVENT\nEND:VCALENDAR",
        ),
        ..Default::default()
    };

    ws.update(vcx, |w, cx| {
        w.set_block_external_images(true, cx);
        w.apply_backend_event(
            BackendEvent::MessageLoaded {
                folder: "INBOX".into(),
                uid: "101".into(),
                body: payload.encode(),
            },
            cx,
        );
    });
    vcx.run_until_parked();

    // Reply, Reply All, Forward
    click_selector(vcx, "btn-reply");
    ws.read_with(vcx, |w, _| assert!(w.compose.open && w.compose.mode_title == "Reply"));
    click_selector(vcx, "compose-close-x");

    click_selector(vcx, "btn-reply-all");
    ws.read_with(vcx, |w, _| assert!(w.compose.open && w.compose.mode_title == "Reply All"));
    click_selector(vcx, "compose-close-x");

    click_selector(vcx, "btn-forward");
    ws.read_with(vcx, |w, _| assert!(w.compose.open && w.compose.mode_title == "Forward Message"));
    click_selector(vcx, "compose-close-x");

    // Viewer toggles: images, raw text, read, star, snooze, show-original, move, archive, delete
    click_selector(vcx, "btn-display-remote-images");
    click_selector(vcx, "btn-toggle-images");
    click_selector(vcx, "btn-toggle-raw");
    click_selector(vcx, "btn-toggle-raw");
    assert_bounds(vcx, "btn-open-browser");

    click_selector(vcx, "btn-viewer-read");
    click_selector(vcx, "btn-viewer-star");
    while cmd_rx.try_recv().is_ok() {}
    click_selector(vcx, "btn-show-original");
    let mut saw_raw = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, BackendCommand::GetRawSource { .. }) {
            saw_raw = true;
        }
    }
    assert!(saw_raw, "Expected GetRawSource from btn-show-original");
    ws.update(vcx, |w, cx| {
        w.apply_backend_event(
            BackendEvent::RawSourceLoaded {
                folder: "INBOX".into(),
                uid: "101".into(),
                raw: "From: alice@example.com\r\nSubject: Quarterly Review\r\n\r\nHi".into(),
            },
            cx,
        );
    });
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| assert!(w.show_original_open));
    click_backdrop_corner(vcx, "show-original-backdrop");
    ws.read_with(vcx, |w, _| assert!(!w.show_original_open));

    // Attachment save, ICS RSVP, Unsubscribe, Quoted toggle
    while cmd_rx.try_recv().is_ok() {}
    click_selector(vcx, "email-attachment-save-0");
    let mut saw_att_dl = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, BackendCommand::DownloadAttachment { .. }) {
            saw_att_dl = true;
        }
    }
    assert!(saw_att_dl, "Expected DownloadAttachment click");

    click_selector(vcx, "ics-accept");
    click_selector(vcx, "ics-maybe");
    click_selector(vcx, "ics-decline");
    click_selector(vcx, "btn-unsubscribe");
    click_selector(vcx, "btn-toggle-quoted");
    ws.read_with(vcx, |w, _| assert!(w.show_quoted_reply));

    // Find in email
    vcx.simulate_keystrokes("ctrl-f");
    vcx.run_until_parked();
    click_selector(vcx, "email-find-close");
    ws.read_with(vcx, |w, _| assert!(!w.email_find_open));

    // Move-to-folder strip
    click_selector(vcx, "viewer-move-btn");
    click_selector(vcx, "viewer-move-target-0");
    ws.read_with(vcx, |w, _| assert_eq!(w.visible_count(), 0));
}

#[gpui::test]
fn interact_compose_all_toolbar_buttons_templates_attachments_draft_schedule_and_send(
    cx: &mut gpui::TestAppContext,
) {
    let (_app, ws, cmd_rx, vcx) = setup_app(cx);

    click_selector(vcx, "title-compose-btn");
    click_selector(vcx, "compose-cc-bcc-toggle");
    click_selector(vcx, "fmt-bold");
    click_selector(vcx, "fmt-italic");
    click_selector(vcx, "fmt-quote");
    click_selector(vcx, "fmt-list");
    click_selector(vcx, "fmt-plain-toggle");
    click_selector(vcx, "fmt-plain-toggle");

    ws.update(vcx, |w, cx| {
        w.compose.to = "alice@example.com".into();
        w.compose.subject = "Spec".into();
        w.add_compose_attachment(std::path::PathBuf::from("spec.pdf"), cx);
        cx.notify();
    });
    vcx.run_until_parked();

    assert_bounds(vcx, "compose-attach-btn");
    click_selector(vcx, "compose-save-template");
    ws.read_with(vcx, |w, _| assert_eq!(w.templates.len(), 1));
    click_selector(vcx, "compose-tmpl-1");
    click_selector(vcx, "compose-att-remove-0");
    ws.read_with(vcx, |w, _| assert!(w.compose.attachments.is_empty()));

    click_selector(vcx, "compose-save-draft-btn");
    ws.read_with(vcx, |w, _| {
        assert!(!w.compose.open);
        assert_eq!(w.compose_drafts.len(), 1);
    });

    let did = ws.read_with(vcx, |w, _| w.compose_drafts[0].id);
    ws.update(vcx, |w, cx| w.load_compose_draft(did, cx));
    vcx.run_until_parked();
    click_selector(vcx, "compose-schedule-btn");
    ws.read_with(vcx, |w, _| assert_eq!(w.scheduled_sends.len(), 1));

    click_selector(vcx, "title-compose-btn");
    ws.update(vcx, |w, cx| {
        w.set_undo_send_secs(0, cx);
        w.compose.to = "bob@example.com".into();
        w.compose.subject = "Hello".into();
        w.compose.body = "Body".into();
        cx.notify();
    });
    vcx.run_until_parked();
    while cmd_rx.try_recv().is_ok() {}
    click_selector(vcx, "compose-send-btn");
    let mut sent = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, BackendCommand::SendRichEmail { .. }) {
            sent = true;
        }
    }
    assert!(sent, "Expected SendRichEmail when clicking compose-send-btn");
}

#[gpui::test]
fn interact_command_palette_shortcuts_show_original_and_undo_toast(cx: &mut gpui::TestAppContext) {
    let (_app, ws, _cmd_rx, vcx) = setup_app(cx);

    // Command palette click
    click_selector(vcx, "title-palette-btn");
    click_selector(vcx, "cmd-item-0");
    ws.read_with(vcx, |w, _| assert!(!w.command_palette_open));
    if ws.read_with(vcx, |w, _| w.compose.open) {
        click_selector(vcx, "compose-close-x");
    }

    // Shortcuts modal open + backdrop close (click viewer first so workspace body has focus)
    click_selector(vcx, "email-row-0");
    vcx.simulate_keystrokes("?");
    vcx.run_until_parked();
    ws.read_with(vcx, |w, _| assert!(w.shortcuts_modal_open));
    click_backdrop_corner(vcx, "shortcuts-modal-backdrop");
    ws.read_with(vcx, |w, _| assert!(!w.shortcuts_modal_open));

    // Show Original copy & download buttons
    ws.update(vcx, |w, cx| {
        w.is_demo_mode = true;
        w.open_show_original(cx);
    });
    vcx.run_until_parked();
    click_selector(vcx, "show-orig-copy");
    assert_bounds(vcx, "show-orig-download");
    click_backdrop_corner(vcx, "show-original-backdrop");

    // Undo toast Undo button & Dismiss button
    ws.update(vcx, |w, cx| {
        w.is_demo_mode = false;
        w.set_undo_send_secs(10, cx);
        w.open_compose(cx);
        w.compose.to = "alice@example.com".into();
        w.compose.subject = "Undo Me".into();
        w.compose.body = "Wait".into();
        w.send_compose(cx);
    });
    vcx.run_until_parked();
    click_selector(vcx, "undo-toast-btn");
    ws.read_with(vcx, |w, _| assert!(w.compose.open && w.pending_undo.is_none()));
    ws.update(vcx, |w, cx| w.send_compose(cx));
    vcx.run_until_parked();
    click_selector(vcx, "undo-toast-dismiss");
    ws.read_with(vcx, |w, _| assert!(w.pending_undo.is_none()));
}

#[gpui::test]
fn interact_settings_all_themes_keybinds_preferences_labels_filters_templates_and_imap_form(
    cx: &mut gpui::TestAppContext,
) {
    let (app, ws, _cmd_rx, vcx) = setup_app(cx);

    ws.update(vcx, |w, cx| {
        w.create_user_label("Receipts", cx);
        w.templates.push(zem::backend::types::EmailTemplate {
            id: 1,
            name: "Intro".into(),
            subject: "Hi".into(),
            body: "Hello".into(),
        });
        w.local_filters.push(LocalFilter {
            id: 1,
            query: "from:store".into(),
            add_label: None,
            archive: true,
            mark_read: false,
            star: false,
        });
        w.set_route(ActiveRoute::Settings, cx);
    });
    vcx.run_until_parked();

    // Theme cards & buttons
    click_selector(vcx, "theme-card-1");
    click_selector(vcx, "theme-card-0");
    assert_bounds(vcx, "settings-edit-themes");
    click_selector(vcx, "settings-reload-themes");

    // Keybinds
    click_selector(vcx, "kb-bind-0");
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_bounds(vcx, "settings-edit-kb");
    click_selector(vcx, "settings-reload-kb");
    click_selector(vcx, "settings-reset-kb");

    // Scroll down to Preferences, Signature, Vacation, Labels/Templates/Filters
    app.update(vcx, |a, cx| {
        a.scroll_settings_to(px(-700.), cx);
        cx.notify();
    });
    vcx.run_until_parked();

    // Preferences pills & toggles
    click_selector(vcx, "pref-layout-1");
    ws.read_with(vcx, |w, _| assert_eq!(w.inbox_layout, InboxLayout::ImportantFirst));
    click_selector(vcx, "pref-density-2");
    ws.read_with(vcx, |w, _| assert_eq!(w.display_density, DisplayDensity::Compact));
    click_selector(vcx, "pref-pane-1");
    ws.read_with(vcx, |w, _| assert_eq!(w.reading_pane_mode, ReadingPaneMode::Bottom));
    click_selector(vcx, "pref-undo-20");
    ws.read_with(vcx, |w, _| assert_eq!(w.undo_send_secs, 20));
    click_selector(vcx, "pref-conv-view");
    ws.read_with(vcx, |w, _| assert!(!w.conversation_view));
    click_selector(vcx, "pref-block-imgs");
    ws.read_with(vcx, |w, _| assert!(w.block_external_images));
    click_selector(vcx, "pref-vacation");
    ws.read_with(vcx, |w, _| assert!(w.vacation.enabled));

    app.update(vcx, |a, cx| {
        a.scroll_settings_to(px(-1400.), cx);
        cx.notify();
    });
    vcx.run_until_parked();

    // Signature, Vacation, Labels/Templates/Filters delete
    click_selector(vcx, "settings-save-signature-btn");
    click_selector(vcx, "settings-save-vacation-btn");
    assert_bounds(vcx, "settings-add-label-btn");
    click_selector(vcx, "settings-del-label-0");
    click_selector(vcx, "settings-del-tmpl-0");
    click_selector(vcx, "settings-del-filter-0");
    ws.read_with(vcx, |w, _| {
        assert!(w.user_labels.is_empty());
        assert!(w.templates.is_empty());
        assert!(w.local_filters.is_empty());
    });

    app.update(vcx, |a, cx| {
        a.scroll_settings_to(px(-2000.), cx);
        cx.notify();
    });
    vcx.run_until_parked();

    // Account & IMAP/SMTP setup form (connected with OAuth shows Switch Account, Sign Out, IMAP setup, Open config)
    assert_bounds(vcx, "settings-switch-account-btn");
    assert_bounds(vcx, "settings-signout-btn");
    assert_bounds(vcx, "settings-open-config-btn");
    click_selector(vcx, "settings-toggle-imap-form");
    app.update(vcx, |a, cx| {
        a.scroll_settings_to(px(-2400.), cx);
        cx.notify();
    });
    vcx.run_until_parked();
    click_selector(vcx, "settings-preset-3"); // Fastmail
    click_selector(vcx, "settings-save-imap-btn");
    ws.read_with(vcx, |w, _| {
        assert_eq!(w.config.imap.host, "imap.fastmail.com");
        assert_eq!(w.config.smtp.as_ref().unwrap().host, "smtp.fastmail.com");
    });

    app.update(vcx, |a, cx| {
        a.scroll_settings_to(px(0.), cx);
        cx.notify();
    });
    vcx.run_until_parked();
    click_selector(vcx, "settings-back-btn");
    ws.read_with(vcx, |w, _| assert_eq!(w.active_route, ActiveRoute::Mail));
}

use zem::backend::cache::EmailCache;
use zem::backend::gmail_api::{
    ComposeAttachment, ComposePayload, GmailApiError, QuotaLimiter, build_rfc5322_message,
    decode_base64url, encode_base64url, normalize_gmail_address, parse_authentication_results,
    parse_ics_invite, parse_list_unsubscribe,
};
use zem::backend::search_query::{SearchableMessage, parse_gmail_query};
use zem::backend::types::{
    EnvelopeSummary, InboxCategory, LocalFilter, ScheduledEmail, SnoozedItem, StarType, UserLabel,
};
use zem::ui::rich_body::{
    RichBlock, RichDocument, RichEmailPayload, compute_nudges, detect_forgotten_attachment,
    detect_reply_all_outside_recipient,
};

fn sample_msg(
    id: &str,
    from: &str,
    subject: &str,
    category: InboxCategory,
    is_read: bool,
    star_type: Option<StarType>,
    has_attachment: bool,
    size_bytes: usize,
    raw_date: &str,
) -> EnvelopeSummary {
    EnvelopeSummary {
        id: id.into(),
        from: from.into(),
        to: "luke@gmail.com".into(),
        cc: "team@example.com".into(),
        reply_to: String::new(),
        subject: subject.into(),
        date: raw_date.chars().take(10).collect(),
        raw_date: raw_date.into(),
        message_id: format!("<{id}@example.com>"),
        is_read,
        thread_id: format!("thr-{id}"),
        labels: vec!["INBOX".into(), "Work".into()],
        star_type,
        is_important: true,
        is_muted: false,
        has_attachment,
        size_bytes,
        category,
        snooze_until: None,
        snippet: String::new(),
    }
}

#[test]
fn search_query_covers_all_six_operator_categories() {
    let env = sample_msg(
        "m1",
        "Alice <alice@example.com>",
        "Quarterly budget review",
        InboxCategory::Primary,
        false,
        Some(StarType::BlueStar),
        true,
        2_500_000,
        "2026-12-01T10:00:00Z",
    );
    let body = "Please review the quarterly financial report on https://drive.google.com/file/d/123";
    let attachments = vec!["budget.pdf".to_string()];
    let mut msg = SearchableMessage::new("INBOX", &env, Some(body), true);
    msg.attachment_names = &attachments;
    msg.now_epoch = 1_796_256_000; // ~2026-12-03

    assert!(parse_gmail_query("from:alice subject:budget").matches(&msg));
    assert!(parse_gmail_query("to:luke cc:team rfc822msgid:m1@example.com").matches(&msg));
    assert!(parse_gmail_query("from:bob OR from:alice").matches(&msg));
    assert!(parse_gmail_query("{ from:bob from:alice }").matches(&msg));
    assert!(parse_gmail_query("-from:bob (budget OR invoice)").matches(&msg));
    assert!(!parse_gmail_query("-from:alice").matches(&msg));
    assert!(parse_gmail_query("\"quarterly financial report\"").matches(&msg));
    assert!(parse_gmail_query("+budget").matches(&msg));
    assert!(parse_gmail_query("quarterly AROUND 3 report").matches(&msg));
    assert!(parse_gmail_query("after:2026/11/30 before:2026/12/05").matches(&msg));
    assert!(parse_gmail_query("newer_than:7d older_than:1d").matches(&msg));
    assert!(parse_gmail_query("label:Work category:primary in:inbox").matches(&msg));
    assert!(parse_gmail_query("is:unread is:starred is:important has:userlabels").matches(&msg));
    assert!(parse_gmail_query("has:blue-star").matches(&msg));
    assert!(!parse_gmail_query("has:red-bang").matches(&msg));
    assert!(parse_gmail_query("has:attachment has:drive filename:budget.pdf larger:1M smaller:5M").matches(&msg));
    // Malformed query never panics
    let _ = parse_gmail_query("((from:alice OR - \"unclosed");
}

#[test]
fn gmail_api_standards_rfc5322_and_normalization() {
    let raw = build_rfc5322_message(&ComposePayload {
        from: "Luke <luke@gmail.com>".into(),
        to: "alice@example.com".into(),
        cc: "bob@example.com".into(),
        bcc: String::new(),
        subject: "Re: Test".into(),
        text_body: "Plain body".into(),
        html_body: Some("<p>HTML body</p>".into()),
        in_reply_to: Some("<orig@example.com>".into()),
        references: Some("<orig@example.com>".into()),
        attachments: vec![ComposeAttachment {
            filename: "note.txt".into(),
            mime: "text/plain".into(),
            bytes: b"hello".to_vec(),
        }],
    });
    assert!(raw.contains("In-Reply-To: <orig@example.com>"));
    assert!(raw.contains("multipart/mixed"));
    assert!(raw.contains("multipart/alternative"));
    assert!(raw.contains("filename=\"note.txt\""));

    let b64u = encode_base64url(b"hello+world/test");
    assert!(!b64u.contains('+') && !b64u.contains('/'));
    assert_eq!(decode_base64url(&b64u).unwrap(), b"hello+world/test");

    let auth = parse_authentication_results(
        "mx.google.com; dkim=pass header.i=@github.com; spf=pass; dmarc=pass",
    );
    assert!(auth.is_verified());
    assert_eq!(auth.spf.as_deref(), Some("pass"));
    assert_eq!(auth.dkim.as_deref(), Some("pass"));
    assert_eq!(auth.dmarc.as_deref(), Some("pass"));

    let unsub = parse_list_unsubscribe(
        Some("<mailto:unsub@list.example.com>, <https://list.example.com/u/1>"),
        Some("List-Unsubscribe=One-Click"),
    )
    .unwrap();
    assert!(unsub.one_click_post);
    assert_eq!(
        unsub.http_url.as_deref(),
        Some("https://list.example.com/u/1")
    );

    let ics = "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nSUMMARY:Design Sync\r\nDTSTART:20261205T150000Z\r\nLOCATION:Meet\r\nORGANIZER:mailto:alice@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR";
    let inv = parse_ics_invite(ics).unwrap();
    assert_eq!(inv.summary, "Design Sync");
    assert_eq!(inv.location.as_deref(), Some("Meet"));
    assert_eq!(inv.organizer.as_deref(), Some("alice@example.com"));

    assert_eq!(
        normalize_gmail_address("L.u.k.e+work@googlemail.com"),
        "luke@gmail.com"
    );
    assert!(matches!(
        GmailApiError::classify_oauth_error("error=admin_policy_enforced"),
        GmailApiError::AdminPolicyEnforced(_)
    ));
}

#[tokio::test]
async fn quota_limiter_enforces_token_budget() {
    let limiter = QuotaLimiter::new(100);
    assert!(limiter.try_acquire(60).await);
    assert!(!limiter.try_acquire(60).await);
    assert!(limiter.try_acquire(40).await);
}

#[test]
fn cache_persists_all_gmail_parity_tables() {
    let cache = EmailCache::open_in_memory().unwrap();
    cache.set_sync_state("history_id", "987654").unwrap();
    assert_eq!(cache.get_sync_state("history_id").as_deref(), Some("987654"));

    cache
        .save_label(&UserLabel {
            id: "lbl_1".into(),
            name: "Projects/Zem".into(),
            bg_color: Some("#4285f4".into()),
            text_color: Some("#ffffff".into()),
            is_system: false,
        })
        .unwrap();
    assert_eq!(cache.load_labels().len(), 1);

    cache
        .save_snoozed(&SnoozedItem {
            folder: "INBOX".into(),
            uid: "42".into(),
            wake_at_epoch: 1_800_000_000,
        })
        .unwrap();
    assert_eq!(cache.load_snoozed().len(), 1);

    let sid = cache
        .save_scheduled_send(&ScheduledEmail {
            id: 0,
            from: "luke@gmail.com".into(),
            to: "alice@example.com".into(),
            cc: String::new(),
            bcc: String::new(),
            subject: "Scheduled".into(),
            body: "Later".into(),
            send_at_epoch: 1_800_000_000,
            in_reply_to: None,
            references: None,
        })
        .unwrap();
    assert_eq!(cache.load_scheduled_sends().len(), 1);
    cache.delete_scheduled_send(sid).unwrap();

    cache.save_template("Standup", "Daily", "Status:").unwrap();
    assert_eq!(cache.load_templates().len(), 1);

    cache
        .save_local_filter(&LocalFilter {
            id: 0,
            query: "from:github".into(),
            add_label: Some("Dev".into()),
            archive: false,
            mark_read: false,
            star: false,
        })
        .unwrap();
    assert_eq!(cache.load_local_filters().len(), 1);

    cache.save_raw_source("INBOX", "42", "From: a@b.com\r\n\r\nhi").unwrap();
    assert!(cache.load_raw_source("INBOX", "42").unwrap().contains("From: a@b.com"));
}

#[test]
fn guardrails_nudges_superstars_and_quoted_collapse() {
    assert!(detect_forgotten_attachment("Please see the attached PDF.", 0));
    assert!(!detect_forgotten_attachment("Please see the attached PDF.", 1));
    assert!(!detect_forgotten_attachment("See you tomorrow!", 0));

    assert!(detect_reply_all_outside_recipient(
        "luke.s@gmail.com",
        "alice@example.com",
        "bob@example.com"
    ));
    assert!(!detect_reply_all_outside_recipient(
        "luke.s@gmail.com",
        "Lukes <lukes+tag@googlemail.com>",
        ""
    ));

    let pool = vec![StarType::YellowStar, StarType::BlueStar, StarType::RedBang];
    assert_eq!(StarType::next_in_cycle(None, &pool), Some(StarType::YellowStar));
    assert_eq!(
        StarType::next_in_cycle(Some(StarType::YellowStar), &pool),
        Some(StarType::BlueStar)
    );
    assert_eq!(StarType::next_in_cycle(Some(StarType::RedBang), &pool), None);

    let old_unread = sample_msg(
        "n1",
        "boss@example.com",
        "Need review",
        InboxCategory::Primary,
        false,
        None,
        false,
        100,
        "2026-11-28T10:00:00Z",
    );
    let nudges = compute_nudges(&[old_unread], "luke@gmail.com", 1_796_256_000);
    assert_eq!(nudges.len(), 1);
    assert!(nudges[0].reason.contains("Reply?"));

    let payload = RichEmailPayload {
        html: Some("<p>Sounds good!</p><div class=\"gmail_quote\">On Mon Alice wrote: hi</div>".into()),
        text: None,
        ..Default::default()
    };
    let doc = RichDocument::parse(&payload.encode());
    assert_eq!(doc.blocks.len(), 1);
    assert_eq!(doc.quoted_blocks.len(), 1);
    assert!(matches!(doc.quoted_blocks[0], RichBlock::Quote { .. }));
}

#[test]
fn classify_inbox_category_covers_labels_and_heuristics() {
    use zem::backend::worker::classify_inbox_category;

    assert_eq!(
        classify_inbox_category("Someone <a@b.com>", "Hello", &["CATEGORY_PROMOTIONS".into()]),
        InboxCategory::Promotions
    );
    assert_eq!(
        classify_inbox_category("LinkedIn <security-noreply@linkedin.com>", "PIN", &[]),
        InboxCategory::Social
    );
    assert_eq!(
        classify_inbox_category("Indeed <donotreply@match.indeed.com>", "Jobs", &[]),
        InboxCategory::Promotions
    );
    assert_eq!(
        classify_inbox_category("Google <no-reply@accounts.google.com>", "Security alert", &[]),
        InboxCategory::Updates
    );
    assert_eq!(
        classify_inbox_category("Rust Weekly <newsletter@rust-lang.org>", "Issue 500", &[]),
        InboxCategory::Forums
    );
    assert_eq!(
        classify_inbox_category("Alice <alice@company.com>", "Lunch tomorrow?", &[]),
        InboxCategory::Primary
    );
}

#[test]
fn compose_text_to_html_escapes_and_formats_safely() {
    use zem::ui::rich_body::compose_text_to_html;

    let html = compose_text_to_html("Hello **world** and _team_\n> quoted <script>alert(1)</script>\n- item one");
    assert!(html.contains("<strong>world</strong>"));
    assert!(html.contains("<em>team</em>"));
    assert!(html.contains("<blockquote"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!html.contains("<script>"));
    assert!(html.contains("<ul"));
    assert!(html.contains("<li>item one</li>"));
}

#[test]
fn build_rfc5322_message_includes_cc_bcc_threading_html_and_attachments() {
    use zem::backend::gmail_api::{build_rfc5322_message, ComposeAttachment, ComposePayload};

    let raw = build_rfc5322_message(&ComposePayload {
        from: "sender@example.com".into(),
        to: "to@example.com".into(),
        cc: "cc@example.com".into(),
        bcc: "bcc@example.com".into(),
        subject: "Quarterly Report".into(),
        text_body: "Please see attached.".into(),
        html_body: Some("<p>Please see <strong>attached</strong>.</p>".into()),
        in_reply_to: Some("<parent@example.com>".into()),
        references: Some("<root@example.com> <parent@example.com>".into()),
        attachments: vec![ComposeAttachment {
            filename: "report.pdf".into(),
            mime: "application/pdf".into(),
            bytes: b"%PDF-1.4\n".to_vec(),
        }],
    });
    assert!(raw.contains("From: sender@example.com\r\n"));
    assert!(raw.contains("Cc: cc@example.com\r\n"));
    assert!(raw.contains("Bcc: bcc@example.com\r\n"));
    assert!(raw.contains("In-Reply-To: <parent@example.com>\r\n"));
    assert!(raw.contains("References: <root@example.com> <parent@example.com>\r\n"));
    assert!(raw.contains("multipart/mixed"));
    assert!(raw.contains("multipart/alternative"));
    assert!(raw.contains("filename=\"report.pdf\""));
    assert!(raw.contains("Content-Transfer-Encoding: base64"));
}

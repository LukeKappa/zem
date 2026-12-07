use std::collections::HashSet;
use std::path::PathBuf;

use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};
use gpui_component::Root;
use rusqlite::{Connection, OpenFlags};
use zem::backend::types::{BackendCommand, BackendEvent, EnvelopeSummary};
use zem::backend::BackendService;
use zem::config::{AccountSection, Config, EncryptionMode, ImapSection};
use zem::ui::rich_body::{RichBlock, RichDocument};
use zem::ui::workspace::Workspace;
use zem::ui::ZemApp;

#[derive(Default)]
struct BlockStats {
    total_blocks: usize,
    images: usize,
    links: usize,
    cards: usize,
    rows: usize,
    lists: usize,
    text_chars: usize,
    rendered_text: String,
}

fn collect_stats(blocks: &[RichBlock], out: &mut BlockStats) {
    for b in blocks {
        out.total_blocks += 1;
        match b {
            RichBlock::Heading { text, .. } => {
                out.text_chars += text.chars().count();
                out.rendered_text.push_str(text);
                out.rendered_text.push(' ');
            }
            RichBlock::Paragraph { text, .. } => {
                out.text_chars += text.chars().count();
                out.rendered_text.push_str(text);
                out.rendered_text.push(' ');
            }
            RichBlock::Quote { text } | RichBlock::CodeBlock { text } => {
                out.text_chars += text.chars().count();
                out.rendered_text.push_str(text);
                out.rendered_text.push(' ');
            }
            RichBlock::ListItem { text, .. } => {
                out.lists += 1;
                out.text_chars += text.chars().count();
                out.rendered_text.push_str(text);
                out.rendered_text.push(' ');
            }
            RichBlock::Link { label, .. } => {
                out.links += 1;
                out.text_chars += label.chars().count();
                out.rendered_text.push_str(label);
                out.rendered_text.push(' ');
            }
            RichBlock::Image { .. } => {
                out.images += 1;
            }
            RichBlock::Row { cells, .. } => {
                out.rows += 1;
                for c in cells {
                    collect_stats(c, out);
                }
            }
            RichBlock::Card { children, .. } => {
                out.cards += 1;
                collect_stats(children, out);
            }
            RichBlock::Divider => {}
        }
    }
}

fn sender_template_key(sender: &str) -> (String, String) {
    let addr = sender
        .split('<')
        .nth(1)
        .and_then(|s| s.split('>').next())
        .unwrap_or(sender)
        .trim()
        .to_ascii_lowercase();
    let (local, dom) = addr.split_once('@').unwrap_or((addr.as_str(), ""));
    let prefix: String = local.chars().take(12).collect();
    (dom.to_string(), prefix)
}

fn cache_db_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("zem")
        .join("cache.db")
}

fn audit_test_config() -> Config {
    Config {
        account: AccountSection {
            name: "Audit".into(),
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
        smtp: None,
        oauth: None,
        preferences: Default::default(),
    }
}

#[gpui::test]
fn audit_all_distinct_cached_templates_and_gpui_render(cx: &mut TestAppContext) {
    let db_path = cache_db_path();
    if !db_path.exists() {
        eprintln!("Skipping audit_cached_templates: {:?} not present", db_path);
        return;
    }

    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .expect("open cache.db read-only");

    let mut stmt = conn
        .prepare(
            "SELECT e.folder, e.uid, e.sender, e.subject, e.date, e.raw_date, m.body
             FROM envelopes e
             JOIN messages m ON m.uid = e.uid AND m.folder = e.folder
             ORDER BY e.raw_date DESC",
        )
        .expect("prepare query");

    let mut seen_keys: HashSet<(String, String)> = HashSet::new();
    let mut distinct: Vec<(String, String, String, String, String, String, String)> = Vec::new();
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
            ))
        })
        .expect("query_map");

    for row in rows.flatten() {
        let key = sender_template_key(&row.2);
        if seen_keys.insert(key) {
            distinct.push(row);
        }
    }

    if distinct.is_empty() {
        eprintln!(
            "Skipping audit_cached_templates: no cached emails in {:?}",
            db_path
        );
        return;
    }

    // Mount real GPUI Root + ZemApp so every template is laid out & rendered in GPUI
    cx.update(zem::ui::init_ui);
    let (cmd_tx, _cmd_rx) = flume::unbounded::<BackendCommand>();
    let (_event_tx, event_rx) = flume::unbounded::<BackendEvent>();
    let service = BackendService { cmd_tx, event_rx };

    let mut app_entity: Option<Entity<ZemApp>> = None;
    let window_handle = cx.add_window(|window, cx| {
        let app = cx.new(|cx| ZemApp::new(audit_test_config(), service, window, cx));
        app_entity = Some(app.clone());
        Root::new(app, window, cx)
    });
    let app = app_entity.unwrap();
    let ws: Entity<Workspace> = cx.read_entity(&app, |a, _| a.workspace().clone());
    let mut vcx = VisualTestContext::from_window(window_handle.into(), cx);
    vcx.run_until_parked();

    let mut all_issues: Vec<String> = Vec::new();

    println!(
        "\n=== Exhaustive Distinct Email Template Audit ({} templates) ===",
        distinct.len()
    );
    for (idx, (folder, uid, sender, subject, date, raw_date, body)) in distinct.iter().enumerate() {
        let doc = RichDocument::parse(body);
        let mut stats = BlockStats::default();
        collect_stats(&doc.blocks, &mut stats);

        let mut issues: Vec<String> = Vec::new();

        if doc.blocks.is_empty() && doc.attachments.is_empty() {
            issues.push("empty blocks & no attachments".into());
        }
        for leak in ["@media", "mso-", "<!--", "{color:", "font-family:"] {
            if stats.rendered_text.contains(leak) {
                issues.push(format!("CSS/HTML leak: {leak}"));
            }
        }
        for invis in ['\u{00AD}', '\u{200B}', '\u{200C}', '\u{FEFF}'] {
            if stats.rendered_text.contains(invis) {
                issues.push(format!("invisible char U+{:04X}", invis as u32));
            }
        }
        if stats.rendered_text.contains("sent to .") {
            issues.push("broken inline <a> ordering ('sent to .')".into());
        }

        // Coverage check for non-empty raw_text
        let raw_words: Vec<&str> = doc
            .raw_text
            .split_whitespace()
            .filter(|w| w.len() >= 4 && w.chars().all(|c| c.is_alphanumeric()))
            .take(30)
            .collect();
        if raw_words.len() >= 6 && !doc.truncated {
            let rendered_low = stats.rendered_text.to_ascii_lowercase();
            let hits = raw_words
                .iter()
                .filter(|w| rendered_low.contains(&w.to_ascii_lowercase()))
                .count();
            let pct = (hits * 100) / raw_words.len();
            if pct < 40 {
                issues.push(format!("low text coverage vs raw_text ({pct}%)"));
            }
        }

        // Load & render this email inside GPUI EmailViewer
        let env = EnvelopeSummary {
            id: uid.clone(),
            from: sender.clone(),
            to: "luke.s.esterhuizen@gmail.com".into(),
            subject: subject.clone(),
            date: date.clone(),
            raw_date: raw_date.clone(),
            is_read: true,
            ..Default::default()
        };
        ws.update(&mut vcx, |w, cx| {
            w.apply_backend_event(
                BackendEvent::EnvelopesLoaded {
                    folder: folder.clone(),
                    envelopes: vec![env],
                },
                cx,
            );
            w.apply_backend_event(
                BackendEvent::MessageLoaded {
                    folder: folder.clone(),
                    uid: uid.clone(),
                    body: body.clone(),
                },
                cx,
            );
        });
        vcx.run_until_parked();

        println!(
            "{:2}: [{}] uid={} | {} | {} | blocks={} quoted={} imgs={} links={} cards={} rows={} lists={} att={} bg={:?} | issues={:?}",
            idx,
            folder,
            uid,
            sender.chars().take(28).collect::<String>(),
            subject.chars().take(36).collect::<String>(),
            stats.total_blocks,
            doc.quoted_blocks.len(),
            stats.images,
            stats.links,
            stats.cards,
            stats.rows,
            stats.lists,
            doc.attachments.len(),
            doc.body_bg.map(|c| format!("#{c:06X}")),
            issues
        );

        if !issues.is_empty() {
            all_issues.push(format!("#{idx} ({sender} / {subject}): {}", issues.join(", ")));
        }
    }

    assert!(
        all_issues.is_empty(),
        "Rendering audit found issues:\n{}",
        all_issues.join("\n")
    );
}

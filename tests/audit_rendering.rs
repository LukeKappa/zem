use std::collections::HashSet;
use std::time::Duration;

use email::backend::BackendBuilder;
use email::envelope::list::{ListEnvelopes, ListEnvelopesOptions};
use email::envelope::SingleId;
use email::message::get::GetMessages;

use zem::auth::oauth::refresh_access_token;
use zem::auth::token_store;
use zem::backend::connection::{build_account_config, build_imap_context};
use zem::backend::worker::extract_rich_body;
use zem::config::Config;
use zem::ui::rich_body::{RichBlock, RichDocument};

fn count_block_stats(blocks: &[RichBlock]) -> (usize, usize, usize, usize, usize) {
    let mut text_chars = 0usize;
    let mut links = 0usize;
    let mut buttons = 0usize;
    let mut images = 0usize;
    let mut containers = 0usize;

    for b in blocks {
        match b {
            RichBlock::Heading { text, .. } => text_chars += text.chars().count(),
            RichBlock::Paragraph { text, spans, .. } => {
                text_chars += text.chars().count();
                links += spans.iter().filter(|s| s.link_url.is_some()).count();
            }
            RichBlock::Quote { text } | RichBlock::CodeBlock { text } => {
                text_chars += text.chars().count();
            }
            RichBlock::ListItem { text, spans, .. } => {
                text_chars += text.chars().count();
                links += spans.iter().filter(|s| s.link_url.is_some()).count();
            }
            RichBlock::Link {
                label, is_button, ..
            } => {
                text_chars += label.chars().count();
                if *is_button {
                    buttons += 1;
                } else {
                    links += 1;
                }
            }
            RichBlock::Image { alt, .. } => {
                images += 1;
                text_chars += alt.chars().count();
            }
            RichBlock::Row { cells, .. } => {
                containers += 1;
                for c in cells {
                    let (tc, l, bt, im, co) = count_block_stats(c);
                    text_chars += tc;
                    links += l;
                    buttons += bt;
                    images += im;
                    containers += co;
                }
            }
            RichBlock::Card { children, .. } => {
                containers += 1;
                let (tc, l, bt, im, co) = count_block_stats(children);
                text_chars += tc;
                links += l;
                buttons += bt;
                images += im;
                containers += co;
            }
            RichBlock::Divider => {}
        }
    }
    (text_chars, links, buttons, images, containers)
}

fn summarize_hidden_reasons(html: &str) -> Vec<String> {
    let doc = scraper::Html::parse_document(html);
    let mut reasons = Vec::new();
    for node in doc.tree.nodes() {
        if let scraper::Node::Element(el) = node.value() {
            let tag = el.name().to_ascii_lowercase();
            if let Some(style) = el.attr("style") {
                let compact: String = style
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .map(|c| c.to_ascii_lowercase())
                    .collect();
                let mut matched = Vec::new();
                for pat in [
                    "display:none",
                    "visibility:hidden",
                    "mso-hide:all",
                    "opacity:0",
                    "max-height:0",
                    "font-size:0",
                    "height:0",
                ] {
                    if compact.contains(pat) {
                        matched.push(pat);
                    }
                }
                if !matched.is_empty() {
                    let child_elems = node
                        .children()
                        .filter(|c| matches!(c.value(), scraper::Node::Element(_)))
                        .count();
                    let text_len = node
                        .descendants()
                        .filter_map(|d| match d.value() {
                            scraper::Node::Text(t) => Some(t.trim().len()),
                            _ => None,
                        })
                        .sum::<usize>();
                    if child_elems > 0 || text_len > 30 {
                        reasons.push(format!(
                            "<{tag} [{}]> (child_elems={child_elems}, desc_text_len={text_len})",
                            matched.join(",")
                        ));
                    }
                }
            }
        }
    }
    reasons.truncate(6);
    reasons
}

#[tokio::test]
#[ignore = "read-only audit against real Gmail IMAP; run with --ignored --nocapture"]
async fn audit_all_inbox_emails_rendering() {
    let base_cfg = Config::load().expect("Config::load");

    // Try current configured email + known secondary email if tokens exist (read-only, no disk writes)
    let mut candidate_emails = Vec::new();
    if base_cfg.has_account() {
        candidate_emails.push(base_cfg.account.email.clone());
    }
    for extra in [
        token_store::load_stored_email(),
        Some("luke3esterhuizen@gmail.com".to_string()),
        Some("luke.s.esterhuizen@gmail.com".to_string()),
    ]
    .into_iter()
    .flatten()
    {
        if !candidate_emails.iter().any(|e| e.eq_ignore_ascii_case(&extra)) {
            candidate_emails.push(extra);
        }
    }

    let mut all_failures = Vec::new();
    for email_addr in candidate_emails {
        let Some(mut tokens) = token_store::load_tokens(&email_addr) else {
            println!("Skipping {email_addr}: no saved tokens");
            continue;
        };

        let mut cfg = base_cfg.clone();
        cfg.apply_account_email(&email_addr);

        let account_cfg = build_account_config(&cfg);
        let (imap_ctx, acc_ref) = build_imap_context(&cfg, account_cfg.clone(), Some(&tokens));
        let mut imap_res = tokio::time::timeout(
            Duration::from_secs(20),
            BackendBuilder::new(acc_ref, imap_ctx).build(),
        )
        .await;

        let needs_refresh = match &imap_res {
            Ok(Ok(_)) => false,
            _ => true,
        };
        if needs_refresh {
            if let (Some(oauth), Some(rt)) = (&cfg.oauth, tokens.refresh_token.as_deref()) {
                if let Ok(refreshed) = refresh_access_token(
                    &oauth.client_id,
                    &oauth.client_secret,
                    &oauth.provider,
                    rt,
                    Some(email_addr.clone()),
                )
                .await
                {
                    tokens = refreshed;
                    let (imap_ctx, acc_ref) =
                        build_imap_context(&cfg, account_cfg.clone(), Some(&tokens));
                    imap_res = tokio::time::timeout(
                        Duration::from_secs(20),
                        BackendBuilder::new(acc_ref, imap_ctx).build(),
                    )
                    .await;
                }
            }
        }

        let Ok(Ok(imap)) = imap_res else {
            println!("Could not connect to IMAP for {email_addr}");
            continue;
        };

        println!("\n=== AUDITING ACCOUNT: {email_addr} ===");
        let opts = ListEnvelopesOptions {
            page: 0,
            page_size: 50,
            ..Default::default()
        };
        let envelopes = ListEnvelopes::list_envelopes(&imap, "INBOX", opts)
            .await
            .expect("list_envelopes");
        println!("Fetched {} INBOX envelopes", envelopes.len());

        // Deduplicate by sender domain/address + normalized subject prefix to audit all unique templates
        let mut seen_templates = HashSet::new();
        let mut audited = 0usize;
        let mut failures = Vec::new();

        for env in envelopes.iter() {
            let sender_key = env.from.to_string().to_lowercase();
            let subj_prefix: String = env.subject.chars().take(18).collect();
            let key = format!("{sender_key}::{subj_prefix}");
            if !seen_templates.insert(key) {
                continue;
            }
            audited += 1;

            let single = SingleId::from(env.id.clone());
            let id = email::envelope::Id::from(&single);
            let msgs = match tokio::time::timeout(
                Duration::from_secs(15),
                GetMessages::get_messages(&imap, "INBOX", &id),
            )
            .await
            {
                Ok(Ok(m)) => m,
                _ => {
                    failures.push(format!("uid={} | {} | FETCH_FAILED", env.id, sender_key));
                    continue;
                }
            };

            let raw_body = msgs
                .first()
                .and_then(|m| m.parsed().ok().map(|p| extract_rich_body(&p)))
                .unwrap_or_default();

            let doc = RichDocument::parse(&raw_body);
            let (rendered_chars, links, buttons, images, containers) =
                count_block_stats(&doc.blocks);
            let raw_chars = doc.raw_text.trim().chars().count();
            let coverage = if raw_chars > 0 {
                (rendered_chars * 100) / raw_chars
            } else {
                100
            };

            let html_has_http = doc
                .raw_html
                .as_deref()
                .map(|h| h.contains("<a ") && h.contains("http"))
                .unwrap_or(false);

            let mut issues = Vec::new();
            if doc.blocks.is_empty() {
                issues.push("EMPTY_BLOCKS");
            } else if raw_chars > 60 && coverage < 15 && images == 0 {
                issues.push("LOW_COVERAGE");
            }
            if html_has_http && links == 0 && buttons == 0 && images == 0 {
                issues.push("NO_LINKS_OR_BUTTONS");
            }

            let status = if issues.is_empty() { "OK" } else { "FAIL" };
            println!(
                "[{status}] uid={:>6} | blocks={:>3} (txt={:>4}/{:>4} {coverage:>3}%, lnk={links}, btn={buttons}, img={images}, box={containers}) | {} | {}",
                env.id,
                doc.blocks.len(),
                rendered_chars,
                raw_chars,
                sender_key,
                env.subject.chars().take(40).collect::<String>(),
            );

            if !issues.is_empty() {
                let hidden_info = doc
                    .raw_html
                    .as_deref()
                    .map(summarize_hidden_reasons)
                    .unwrap_or_default();
                let html_len = doc.raw_html.as_ref().map(|h| h.len()).unwrap_or(0);
                failures.push(format!(
                    "uid={} | {} | issues={:?} | html_len={html_len} | hidden_triggers={:?}",
                    env.id, sender_key, issues, hidden_info
                ));
            }
        }

        println!("\nSummary for {email_addr}: audited {audited} unique templates, {} failures:", failures.len());
        for f in &failures {
            println!("  -> {f}");
        }
        all_failures.extend(failures);
    }

    assert!(
        all_failures.is_empty(),
        "Found {} rendering failures across accounts",
        all_failures.len()
    );
}

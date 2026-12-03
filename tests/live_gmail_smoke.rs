use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use zem::backend::types::{BackendCommand, BackendEvent};
use zem::backend::BackendService;
use zem::config::Config;
use zem::ui::workspace::format_forward_body;

fn wait_for_event<F>(
    rx: &flume::Receiver<BackendEvent>,
    timeout: Duration,
    mut pred: F,
) -> Result<BackendEvent, String>
where
    F: FnMut(&BackendEvent) -> bool,
{
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remaining.min(Duration::from_millis(250))) {
            Ok(ev) => {
                if let BackendEvent::Error(ref err) = ev {
                    eprintln!("  [backend error] {err}");
                }
                if pred(&ev) {
                    return Ok(ev);
                }
            }
            Err(flume::RecvTimeoutError::Timeout) => continue,
            Err(flume::RecvTimeoutError::Disconnected) => {
                return Err("backend event channel disconnected".into());
            }
        }
    }
    Err("timed out waiting for backend event".into())
}

#[test]
#[ignore = "hits live Gmail IMAP/SMTP using logged-in credentials; run with --ignored --nocapture"]
fn live_gmail_end_to_end_send_receive_reply_forward_read_unread() {
    let config = Config::load().expect("Config::load");
    let email = config.account.email.clone();
    assert!(
        config.has_account(),
        "No logged-in account configured in config.toml"
    );
    println!("Live Gmail E2E starting for account: {email}");

    let t0 = Instant::now();
    let service = BackendService::start(config);

    // 1. ConnectionReady + FoldersLoaded + initial EnvelopesLoaded
    wait_for_event(&service.event_rx, Duration::from_secs(20), |ev| {
        matches!(ev, BackendEvent::ConnectionReady)
    })
    .expect("ConnectionReady");
    println!("[{:.2}s] PASS: ConnectionReady", t0.elapsed().as_secs_f32());

    let folders_ev = wait_for_event(&service.event_rx, Duration::from_secs(15), |ev| {
        matches!(ev, BackendEvent::FoldersLoaded(f) if !f.is_empty())
    })
    .expect("FoldersLoaded");
    if let BackendEvent::FoldersLoaded(folders) = folders_ev {
        println!(
            "[{:.2}s] PASS: FoldersLoaded ({} folders)",
            t0.elapsed().as_secs_f32(),
            folders.len()
        );
    }

    let first_env_id = match wait_for_event(&service.event_rx, Duration::from_secs(20), |ev| {
        matches!(ev, BackendEvent::EnvelopesLoaded { folder, .. } if folder == "INBOX")
    })
    .expect("initial EnvelopesLoaded")
    {
        BackendEvent::EnvelopesLoaded { envelopes, .. } => {
            println!(
                "[{:.2}s] PASS: EnvelopesLoaded INBOX ({} messages)",
                t0.elapsed().as_secs_f32(),
                envelopes.len()
            );
            envelopes.first().map(|e| e.id.clone())
        }
        _ => unreachable!(),
    };

    // 2. Fetch body of existing message if present
    if let Some(uid) = first_env_id {
        service
            .cmd_tx
            .send(BackendCommand::GetMessage {
                folder: "INBOX".into(),
                uid: uid.clone(),
            })
            .unwrap();
        let msg_ev = wait_for_event(&service.event_rx, Duration::from_secs(15), |ev| {
            matches!(ev, BackendEvent::MessageLoaded { uid: u, .. } if u == &uid)
        })
        .expect("MessageLoaded");
        if let BackendEvent::MessageLoaded { body, .. } = msg_ev {
            assert!(!body.is_empty());
            println!(
                "[{:.2}s] PASS: GetMessage uid={uid} ({} bytes)",
                t0.elapsed().as_secs_f32(),
                body.len()
            );
        }
    }

    // Give background SMTP connect a moment to finish before sending
    std::thread::sleep(Duration::from_secs(2));

    let tag = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let send_subject = format!("[Zem E2E] Self Test {tag}");
    let send_body = format!("Automated Zem live SMTP+IMAP verification #{tag}.");

    // 3. Send email to self
    service
        .cmd_tx
        .send(BackendCommand::SendEmail {
            from: email.clone(),
            to: email.clone(),
            subject: send_subject.clone(),
            body: send_body.clone(),
        })
        .unwrap();
    wait_for_event(&service.event_rx, Duration::from_secs(25), |ev| {
        matches!(ev, BackendEvent::EmailSent)
    })
    .expect("EmailSent for self-test");
    println!("[{:.2}s] PASS: EmailSent ({send_subject})", t0.elapsed().as_secs_f32());

    // 4. Poll ForceSync until the self-sent email arrives in INBOX
    let mut sent_uid = None;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_secs(2));
        service.cmd_tx.send(BackendCommand::ForceSync).unwrap();
        if let Ok(BackendEvent::EnvelopesLoaded { envelopes, .. }) =
            wait_for_event(&service.event_rx, Duration::from_secs(15), |ev| {
                matches!(ev, BackendEvent::EnvelopesLoaded { folder, .. } if folder == "INBOX")
            })
        {
            if let Some(found) = envelopes.iter().find(|e| e.subject == send_subject) {
                sent_uid = Some(found.id.clone());
                break;
            }
        }
    }
    let sent_uid = sent_uid.expect("Self-sent email should arrive in INBOX");
    println!(
        "[{:.2}s] PASS: Received self-sent email in INBOX (uid={sent_uid})",
        t0.elapsed().as_secs_f32()
    );

    // Fetch its body
    service
        .cmd_tx
        .send(BackendCommand::GetMessage {
            folder: "INBOX".into(),
            uid: sent_uid.clone(),
        })
        .unwrap();
    let fetched = wait_for_event(&service.event_rx, Duration::from_secs(15), |ev| {
        matches!(ev, BackendEvent::MessageLoaded { uid, .. } if uid == &sent_uid)
    })
    .expect("MessageLoaded for self-sent email");
    if let BackendEvent::MessageLoaded { body, .. } = fetched {
        assert!(
            body.contains(&tag.to_string()),
            "Body did not contain expected tag {tag}: {body}"
        );
        println!("[{:.2}s] PASS: Verified self-sent body content", t0.elapsed().as_secs_f32());
    }

    // 5. Test live SetRead (mark read -> mark unread -> mark read)
    for is_read in [true, false, true] {
        service
            .cmd_tx
            .send(BackendCommand::SetRead {
                folder: "INBOX".into(),
                uid: sent_uid.clone(),
                is_read,
            })
            .unwrap();
    }
    std::thread::sleep(Duration::from_secs(1));
    println!("[{:.2}s] PASS: SetRead (read/unread/read) sent cleanly", t0.elapsed().as_secs_f32());

    // 6. Send Reply to self
    let reply_subject = format!("Re: {send_subject}");
    service
        .cmd_tx
        .send(BackendCommand::SendEmail {
            from: email.clone(),
            to: email.clone(),
            subject: reply_subject.clone(),
            body: format!("Live reply verification #{tag}."),
        })
        .unwrap();
    wait_for_event(&service.event_rx, Duration::from_secs(25), |ev| {
        matches!(ev, BackendEvent::EmailSent)
    })
    .expect("EmailSent for Reply");
    println!("[{:.2}s] PASS: Reply EmailSent ({reply_subject})", t0.elapsed().as_secs_f32());

    // 7. Send Forward to self
    let fwd_subject = format!("Fwd: {send_subject}");
    let fwd_body = format_forward_body(&email, "2026-12-03", &send_subject, &send_body);
    service
        .cmd_tx
        .send(BackendCommand::SendEmail {
            from: email.clone(),
            to: email.clone(),
            subject: fwd_subject.clone(),
            body: fwd_body,
        })
        .unwrap();
    wait_for_event(&service.event_rx, Duration::from_secs(25), |ev| {
        matches!(ev, BackendEvent::EmailSent)
    })
    .expect("EmailSent for Forward");
    println!("[{:.2}s] PASS: Forward EmailSent ({fwd_subject})", t0.elapsed().as_secs_f32());

    // Final sync check
    std::thread::sleep(Duration::from_secs(2));
    service.cmd_tx.send(BackendCommand::ForceSync).unwrap();
    wait_for_event(&service.event_rx, Duration::from_secs(15), |ev| {
        matches!(ev, BackendEvent::EnvelopesLoaded { folder, .. } if folder == "INBOX")
    })
    .expect("Final EnvelopesLoaded");
    println!("[{:.2}s] PASS: Final ForceSync completed", t0.elapsed().as_secs_f32());
}

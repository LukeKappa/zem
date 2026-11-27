use zem::ui::command_palette::{all_commands, filtered_commands};
use zem::ui::theme::{Theme, ThemePreset};
use zem::ui::workspace::{extract_email_address, sender_display_name, sender_initials};

#[test]
fn theme_presets_cycle_and_build() {
    let mut current = ThemePreset::Graphite;
    let mut visited = Vec::new();
    for _ in 0..ThemePreset::ALL.len() {
        let theme = Theme::from_preset(current);
        assert_eq!(theme.preset, current);
        assert!(!current.name().is_empty());
        assert!(!current.description().is_empty());
        visited.push(current);
        current = current.next();
    }
    assert_eq!(current, ThemePreset::Graphite);
    assert_eq!(visited.len(), ThemePreset::ALL.len());
}

#[test]
fn sender_parsing_helpers() {
    assert_eq!(
        sender_display_name("Alice Chen <alice@fluxstudio.dev>"),
        "Alice Chen"
    );
    assert_eq!(
        sender_display_name("\"Bob\" <bob@example.com>"),
        "Bob"
    );
    assert_eq!(
        sender_display_name("solo@example.com"),
        "solo@example.com"
    );

    assert_eq!(
        extract_email_address("Alice Chen <alice@fluxstudio.dev>"),
        "alice@fluxstudio.dev"
    );
    assert_eq!(
        extract_email_address("plain@example.com"),
        "plain@example.com"
    );

    assert_eq!(sender_initials("Alice Chen <alice@fluxstudio.dev>"), "AC");
    assert_eq!(sender_initials("GitHub <noreply@github.com>"), "GI");
    assert_eq!(sender_initials(""), "?");
}

#[test]
fn command_palette_filtering() {
    let all = all_commands();
    assert!(!all.is_empty());
    assert_eq!(filtered_commands("").len(), all.len());

    let graphite = filtered_commands("graphite");
    assert!(graphite.iter().any(|c| c.label.contains("Graphite")));

    let theme_cmds = filtered_commands("theme");
    assert!(theme_cmds.len() >= 6);

    assert!(filtered_commands("nonexistent_xyz_command").is_empty());
}

#[test]
fn google_oauth_json_parsing_installed_and_web() {
    use zem::auth::provider::OAuthProvider;
    use zem::config::{GoogleOAuthCredentials, OAuthSection};

    let installed_json = r#"{
        "installed": {
            "client_id": "123456-abc.apps.googleusercontent.com",
            "client_secret": "GOCSPX-secret-value",
            "auth_uri": "https://accounts.google.com/o/oauth2/auth",
            "token_uri": "https://oauth2.googleapis.com/token",
            "redirect_uris": ["http://localhost"]
        }
    }"#;
    let creds = GoogleOAuthCredentials::from_json_str(installed_json).unwrap();
    assert_eq!(creds.client_id, "123456-abc.apps.googleusercontent.com");
    assert_eq!(creds.client_secret, "GOCSPX-secret-value");
    assert!(!creds.is_web_client);
    assert_eq!(creds.redirect_uri, None);

    let web_json = r#"{
        "web": {
            "client_id": "999-web.apps.googleusercontent.com",
            "client_secret": "GOCSPX-web-secret",
            "redirect_uris": ["https://example.com/cb", "http://localhost:8080/callback"]
        }
    }"#;
    let web_creds = GoogleOAuthCredentials::from_json_str(web_json).unwrap();
    assert!(web_creds.is_web_client);
    assert_eq!(
        web_creds.redirect_uri.as_deref(),
        Some("http://localhost:8080/callback")
    );

    let placeholder = OAuthSection {
        client_id: "YOUR_CLIENT_ID".into(),
        client_secret: "YOUR_CLIENT_SECRET".into(),
        provider: OAuthProvider::Gmail,
        credentials_file: None,
        redirect_uri: None,
    };
    assert!(!placeholder.is_configured());

    let valid = OAuthSection {
        client_id: creds.client_id,
        client_secret: creds.client_secret,
        provider: OAuthProvider::Gmail,
        credentials_file: None,
        redirect_uri: None,
    };
    assert!(valid.is_configured());
}

#[test]
fn rich_email_html_and_cid_parsing() {
    use zem::ui::rich_body::{InlineImageData, RichBlock, RichDocument, RichEmailPayload, RichImageSource};

    // 1x1 transparent PNG
    let tiny_png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    let payload = RichEmailPayload {
        html: Some(
            "<h1>Hello &amp; Welcome</h1><p>Check <a href=\"https://example.com\">this link</a></p><img src=\"cid:logo123\" alt=\"Logo\"><img src=\"https://cdn.example.com/banner.png\" alt=\"Banner\">".into(),
        ),
        text: Some("Hello & Welcome".into()),
        inline_images: vec![InlineImageData {
            cid: "logo123".into(),
            mime: "image/png".into(),
            base64: tiny_png_b64.into(),
            filename: Some("logo.png".into()),
        }],
    };

    let encoded = payload.encode();
    let doc = RichDocument::parse(&encoded);
    assert_eq!(doc.inline_image_count, 1);
    assert_eq!(doc.remote_image_count, 1);
    assert!(doc.blocks.iter().any(|b| matches!(b, RichBlock::Heading { text, .. } if text == "Hello & Welcome")));
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Paragraph { text, spans, .. }
            if text == "Check this link"
                && spans.iter().any(|s| s.link_url.as_deref() == Some("https://example.com") && &text[s.start..s.end] == "this link")
    )));
    assert!(doc.blocks.iter().any(|b| matches!(b, RichBlock::Image { source: RichImageSource::Embedded(_), .. })));
    assert!(doc.blocks.iter().any(|b| matches!(b, RichBlock::Image { source: RichImageSource::Remote(_), .. })));

    // Regression: <style> with CSS comments/selectors must not leak and <a> label must not duplicate
    let google_html = RichEmailPayload {
        html: Some(
            "<html><head><style type=\"text/css\"><!-- .awl a { color: #fff; } td > table { padding: 0; } --></style></head><body><style>.abml a { color: #000; }</style><p>A new sign-in</p><a href=\"https://myaccount.google.com\">Check activity</a></body></html>".into(),
        ),
        text: None,
        inline_images: vec![],
    };
    let google_doc = RichDocument::parse(&google_html.encode());
    assert!(!google_doc.blocks.iter().any(|b| matches!(b, RichBlock::Paragraph { text, .. } if text.contains(".awl") || text.contains(".abml"))));
    let check_activity_paras = google_doc
        .blocks
        .iter()
        .filter(|b| matches!(b, RichBlock::Paragraph { text, .. } if text == "Check activity"))
        .count();
    assert_eq!(check_activity_paras, 0);

    // Regression: Indeed-style hidden preheader + &shy; spam + linked icon image + colored CTA button
    let indeed_html = RichEmailPayload {
        html: Some(
            "<div style=\"display:none;max-height:0;overflow:hidden\">Preheader text &shy; &shy; &shy;</div>\
             <p>Hi Luke&shy; Shane</p>\
             <a href=\"https://cts.indeed.com/v1/super-long-tracking-url\"><img src=\"https://cdn.indeed.com/pencil.png\" width=\"16\" height=\"16\"></a>\
             <a href=\"https://indeed.com/job\" style=\"background-color:#2557a7;color:#ffffff;border-radius:8px\">View job</a>".into(),
        ),
        text: None,
        inline_images: vec![],
    };
    let indeed_doc = RichDocument::parse(&indeed_html.encode());
    assert!(!indeed_doc.blocks.iter().any(|b| matches!(b, RichBlock::Paragraph { text, .. } if text.contains("Preheader") || text.contains("shy"))));
    assert!(indeed_doc.blocks.iter().any(|b| matches!(b, RichBlock::Paragraph { text, .. } if text == "Hi Luke Shane")));
    // Linked icon should attach href to the Image (16x16) and NOT emit a raw tracking URL Link
    assert!(indeed_doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Image { width: Some(w), height: Some(h), href: Some(u), .. }
            if (*w - 16.0).abs() < 0.1 && (*h - 16.0).abs() < 0.1 && u.contains("cts.indeed.com")
    )));
    assert!(!indeed_doc.blocks.iter().any(|b| matches!(b, RichBlock::Link { url, .. } if url.contains("cts.indeed.com"))));
    assert!(indeed_doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Link { label, is_button: true, bg_color: Some(0x2557A7), text_color: Some(0xFFFFFF), .. }
            if label == "View job"
    )));

    // Compact table row -> RichBlock::Row, and bordered/shaded div -> RichBlock::Card
    let layout_html = RichEmailPayload {
        html: Some(
            "<div style=\"border:1px solid #d4d2d0;background-color:#f3f2f1;border-radius:10px\">\
               <table><tr>\
                 <td><img src=\"https://cdn.example.com/icon.png\" width=\"20\" height=\"20\"></td>\
                 <td><p>Software Engineer</p></td>\
               </tr></table>\
             </div>".into(),
        ),
        text: None,
        inline_images: vec![],
    };
    let layout_doc = RichDocument::parse(&layout_html.encode());
    assert!(layout_doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Card {
            bg_color: Some(0xF3F2F1),
            border_color: Some(0xD4D2D0),
            children,
            ..
        } if matches!(children.first(), Some(RichBlock::Row { cells }) if cells.len() == 2)
    )));

    // Regression: Google Play-style <table align="center">, inline links in sentences, and fake bullet table rows
    use zem::ui::rich_body::TextAlign;
    let gplay_html = RichEmailPayload {
        html: Some(
            "<table align=\"center\" width=\"600\"><tr><td>\
               <p>You can review the new terms <a href=\"https://play.google.com/terms\">here</a>. At a glance:</p>\
               <table><tr><td>•</td><td><b>Applicable Terms:</b> Provided by <a href=\"https://play.google.com\">Google Play services</a>).</td></tr></table>\
             </td></tr></table>".into(),
        ),
        text: None,
        inline_images: vec![],
    };
    let gplay_doc = RichDocument::parse(&gplay_html.encode());
    assert!(gplay_doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Paragraph { text, spans, align: TextAlign::Left, .. }
            if text == "You can review the new terms here. At a glance:"
                && spans.iter().any(|s| s.link_url.as_deref() == Some("https://play.google.com/terms") && &text[s.start..s.end] == "here")
    )));
    assert!(gplay_doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::ListItem { text, spans }
            if text == "Applicable Terms: Provided by Google Play services)."
                && spans.iter().any(|s| s.bold && &text[s.start..s.end] == "Applicable Terms:")
                && spans.iter().any(|s| s.link_url.as_deref() == Some("https://play.google.com") && &text[s.start..s.end] == "Google Play services")
    )));
}

#[test]
fn css_color_parsing() {
    use zem::ui::rich_body::parse_css_color;

    assert_eq!(parse_css_color("#2557a7"), Some(0x2557A7));
    assert_eq!(parse_css_color("#fff"), Some(0xFFFFFF));
    assert_eq!(parse_css_color("rgb(37, 87, 167)"), Some(0x2557A7));
    assert_eq!(parse_css_color("rgba(0, 0, 0, 0)"), None);
    assert_eq!(parse_css_color("transparent"), None);
}

#[test]
fn twitch_live_notification_layout_parsing() {
    use zem::ui::rich_body::{RichBlock, RichDocument, RichEmailPayload, TextAlign};

    let twitch_html = RichEmailPayload {
        html: Some(
            r#"<body style="background-color: #f6f6f6;">
              <div role="article" aria-roledescription="email" style="background-color: #f6f6f6; text-align: center;">
                <table width="100%" style="background-color: #ffffff; max-width: 600px;">
                  <tbody>
                    <tr>
                      <td>
                        <table style="background-color: #F0F0FF;" width="100%">
                          <tbody>
                            <tr>
                              <td width="50%" style="text-align: left;" align="left">
                                <a href="https://www.twitch.tv/kyl0_l"><img src="https://static-cdn.jtvnw.net/dartapi-assets/NGT-logoHeader.png" width="115" alt="Twitch"></a>
                              </td>
                              <td width="50%" style="text-align: right;" align="right">
                                <p><a href="https://www.twitch.tv/settings" style="color: #1C1C23; text-decoration: underline;">My Account</a></p>
                              </td>
                            </tr>
                          </tbody>
                        </table>
                      </td>
                    </tr>
                    <tr>
                      <td>
                        <table style="background-color: #F0F0FF; border-radius: 16px;" width="100%">
                          <tbody>
                            <tr>
                              <td width="88" align="center" style="text-align: center;">
                                <img src="https://static-cdn.jtvnw.net/jtv_user_pictures/avatar.png" width="88" style="border-radius: 100px;" alt="Kyl0_l">
                              </td>
                              <td align="left" style="text-align: left;">
                                <p><a href="https://www.twitch.tv/kyl0_l" style="color: #1C1C23; display: block; text-decoration: none;"><span style="font-weight: 700;">Kyl0_l</span> <span>is live!</span></a></p>
                                <p style="color: #4E4E61;"><a href="https://www.twitch.tv/kyl0_l" style="display: block; text-decoration: none; color: #4E4E61;">🔴 LIVE NOW: I am officially on your screen. You can either click this link or live with the FOMO.</a></p>
                                <p style="color: #9146FF;"><a href="https://www.twitch.tv/kyl0_l" style="color: #9146FF; display: block; text-decoration: none;">Streaming <span style="font-weight: 700;">WARDOGS</span></a></p>
                              </td>
                            </tr>
                          </tbody>
                        </table>
                      </td>
                    </tr>
                    <tr>
                      <td align="center" style="text-align: center;">
                        <table>
                          <tbody>
                            <tr>
                              <td style="border-radius: 30px; background-color: #9146FF; border-color: #9146FF;" align="center">
                                <a href="https://www.twitch.tv/kyl0_l" style="border-radius: 30px; color: #ffffff; background-color: #9146FF; border-color: #9146FF;"><span>Watch now <img src="https://static-cdn.jtvnw.net/dartapi-assets/NGT-icon-arrow-white-ltr.png" width="12"></span></a>
                              </td>
                            </tr>
                          </tbody>
                        </table>
                      </td>
                    </tr>
                    <tr>
                      <td align="center">
                        <table style="background-color: #000000; border-radius: 16px;" width="100%">
                          <tbody>
                            <tr>
                              <td align="center"><p style="color: #ffffff;">This email was sent by:</p></td>
                            </tr>
                            <tr>
                              <td align="center"><a href="https://www.twitch.tv"><img src="https://static-cdn.jtvnw.net/dartapi-assets/NGT-logoFooterBlack.png" width="130" alt="Twitch"></a></td>
                            </tr>
                          </tbody>
                        </table>
                      </td>
                    </tr>
                    <tr>
                      <td style="background-color: #F0F0FF;" align="center">
                        <table width="100%">
                          <tbody>
                            <tr>
                              <td width="33.3%" align="center" style="text-align: center;"><a href="https://x.com/Twitch"><img src="https://static-cdn.jtvnw.net/dartapi-assets/NGT-socialX-ice.png" width="34" alt="X"></a></td>
                              <td width="33.3%" align="center" style="text-align: center;"><a href="https://facebook.com/Twitch"><img src="https://static-cdn.jtvnw.net/dartapi-assets/NGT-socialFacebook-ice.png" width="34" alt="Facebook"></a></td>
                              <td width="33.3%" align="center" style="text-align: center;"><a href="https://instagram.com/twitch"><img src="https://static-cdn.jtvnw.net/dartapi-assets/NGT-socialInstagram-ice.png" width="34" alt="Instagram"></a></td>
                            </tr>
                          </tbody>
                        </table>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </body>"#.into(),
        ),
        text: None,
        inline_images: vec![],
    };

    let doc = RichDocument::parse(&twitch_html.encode());

    // Outer #f6f6f6 wrapper must NOT swallow the email as a single Card
    assert!(!doc.blocks.iter().any(|b| matches!(b, RichBlock::Card { bg_color: Some(0xF6F6F6), .. })));

    // Header #F0F0FF card: left-aligned logo + right-aligned My Account
    let header_card = doc.blocks.iter().find_map(|b| match b {
        RichBlock::Card { bg_color: Some(0xF0F0FF), children, .. }
            if matches!(children.first(), Some(RichBlock::Row { cells }) if cells.len() == 2 && matches!(cells[0].first(), Some(RichBlock::Image { align: TextAlign::Left, .. }))) =>
        {
            Some(children)
        }
        _ => None,
    }).expect("expected header #F0F0FF card with left-aligned logo");
    if let RichBlock::Row { cells } = &header_card[0] {
        assert!(matches!(cells[1].first(), Some(RichBlock::Paragraph { align: TextAlign::Right, .. })));
    }

    // Streamer #F0F0FF rounded card: 88px rounded avatar + 3 left-aligned inline-link Paragraphs
    let streamer_card = doc.blocks.iter().find_map(|b| match b {
        RichBlock::Card { bg_color: Some(0xF0F0FF), radius, children, .. } if (*radius - 16.0).abs() < 0.1 => Some(children),
        _ => None,
    }).expect("expected #F0F0FF streamer card with radius 16");
    let RichBlock::Row { cells: streamer_cells } = &streamer_card[0] else {
        panic!("expected Row inside streamer card");
    };
    assert_eq!(streamer_cells.len(), 2);
    assert!(matches!(
        streamer_cells[0].first(),
        Some(RichBlock::Image { width: Some(w), border_radius: Some(r), .. }) if (*w - 88.0).abs() < 0.1 && (*r - 100.0).abs() < 0.1
    ));
    assert_eq!(streamer_cells[1].len(), 3);
    assert!(matches!(
        &streamer_cells[1][0],
        RichBlock::Paragraph { text, spans, align: TextAlign::Left, .. }
            if text == "Kyl0_l is live!"
                && spans.iter().any(|s| s.bold && s.no_underline && s.link_url.is_some() && &text[s.start..s.end] == "Kyl0_l")
    ));
    assert!(matches!(
        &streamer_cells[1][1],
        RichBlock::Paragraph { text, spans, align: TextAlign::Left, .. }
            if text.starts_with("🔴 LIVE NOW:")
                && spans.iter().any(|s| s.no_underline && s.color == Some(0x4E4E61) && s.link_url.is_some())
    ));
    assert!(matches!(
        &streamer_cells[1][2],
        RichBlock::Paragraph { text, spans, align: TextAlign::Left, .. }
            if text == "Streaming WARDOGS"
                && spans.iter().any(|s| s.bold && s.no_underline && s.color == Some(0x9146FF) && &text[s.start..s.end] == "WARDOGS")
    ));

    // CTA button "Watch now" must NOT emit an orphaned 12px arrow Image
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Link { label, is_button: true, bg_color: Some(0x9146FF), .. } if label == "Watch now"
    )));
    assert!(!doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Image { width: Some(w), .. } if (*w - 12.0).abs() < 0.1
    )));

    // Black #000000 rounded footer card must be preserved
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Card { bg_color: Some(0x000000), radius, .. } if (*radius - 16.0).abs() < 0.1
    )));

    // Social bar #F0F0FF card with 3 centered 34px icons
    assert!(doc.blocks.iter().any(|b| match b {
        RichBlock::Card { bg_color: Some(0xF0F0FF), children, .. } => {
            matches!(children.first(), Some(RichBlock::Row { cells }) if cells.len() == 3 && cells.iter().all(|c| matches!(c.first(), Some(RichBlock::Image { width: Some(w), align: TextAlign::Center, .. }) if (*w - 34.0).abs() < 0.1)))
        }
        _ => false,
    }));
}


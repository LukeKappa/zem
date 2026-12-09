use zem::ui::command_palette::{all_commands, filtered_commands};
use zem::ui::theme::{Theme, ThemePreset};
use zem::ui::workspace::{extract_email_address, sender_display_name, sender_initials};

#[test]
fn theme_presets_cycle_and_build() {
    let mut current = ThemePreset::Obsidian;
    let mut visited = Vec::new();
    for _ in 0..ThemePreset::ALL.len() {
        let theme = Theme::from_preset(current);
        assert_eq!(theme.preset, current);
        assert!(!current.name().is_empty());
        assert!(!current.description().is_empty());
        visited.push(current);
        current = current.next();
    }
    assert_eq!(current, ThemePreset::Obsidian);
    assert_eq!(visited.len(), ThemePreset::ALL.len());
    assert_eq!(Theme::default().preset, ThemePreset::Obsidian);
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

    let obsidian = filtered_commands("obsidian");
    assert!(obsidian.iter().any(|c| c.label.contains("Obsidian")));

    let graphite = filtered_commands("graphite");
    assert!(graphite.iter().any(|c| c.label.contains("Graphite")));

    let theme_cmds = filtered_commands("theme");
    assert!(theme_cmds.len() >= 7);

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
        tenant_id: None,
    };
    assert!(!placeholder.is_configured());

    let valid = OAuthSection {
        client_id: creds.client_id,
        client_secret: creds.client_secret,
        provider: OAuthProvider::Gmail,
        credentials_file: None,
        redirect_uri: None,
        tenant_id: None,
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
        ..Default::default()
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
        ..Default::default()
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
        ..Default::default()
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
        ..Default::default()
    };
    let layout_doc = RichDocument::parse(&layout_html.encode());
    assert!(layout_doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Card {
            bg_color: Some(0xF3F2F1),
            border_color: Some(0xD4D2D0),
            children,
            ..
        } if matches!(children.first(), Some(RichBlock::Row { cells, .. }) if cells.len() == 2)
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
        ..Default::default()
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
        RichBlock::ListItem { text, spans, .. }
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
        ..Default::default()
    };

    let doc = RichDocument::parse(&twitch_html.encode());

    // Outer #f6f6f6 wrapper must NOT swallow the email as a single Card
    assert!(!doc.blocks.iter().any(|b| matches!(b, RichBlock::Card { bg_color: Some(0xF6F6F6), .. })));

    // Header #F0F0FF card: left-aligned logo + right-aligned My Account
    let header_card = doc.blocks.iter().find_map(|b| match b {
        RichBlock::Card { bg_color: Some(0xF0F0FF), children, .. }
            if matches!(children.first(), Some(RichBlock::Row { cells, .. }) if cells.len() == 2 && matches!(cells[0].first(), Some(RichBlock::Image { align: TextAlign::Left, .. }))) =>
        {
            Some(children)
        }
        _ => None,
    }).expect("expected header #F0F0FF card with left-aligned logo");
    if let RichBlock::Row { cells, .. } = &header_card[0] {
        assert!(matches!(cells[1].first(), Some(RichBlock::Paragraph { align: TextAlign::Right, .. })));
    }

    // Streamer #F0F0FF rounded card: 88px rounded avatar + 3 left-aligned inline-link Paragraphs
    let streamer_card = doc.blocks.iter().find_map(|b| match b {
        RichBlock::Card { bg_color: Some(0xF0F0FF), radius, children, .. } if (*radius - 16.0).abs() < 0.1 => Some(children),
        _ => None,
    }).expect("expected #F0F0FF streamer card with radius 16");
    let RichBlock::Row { cells: streamer_cells, .. } = &streamer_card[0] else {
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
            matches!(children.first(), Some(RichBlock::Row { cells, .. }) if cells.len() == 3 && cells.iter().all(|c| matches!(c.first(), Some(RichBlock::Image { width: Some(w), align: TextAlign::Center, .. }) if (*w - 34.0).abs() < 0.1)))
        }
        _ => false,
    }));
}

#[test]
fn indeed_job_match_layout_parsing() {
    use zem::ui::rich_body::{RichBlock, RichDocument, RichEmailPayload};

    let indeed_html = RichEmailPayload {
        html: Some(
            r##"<body bgcolor="#f3f2f1">
              <table style="background-color:#f3f2f1" width="100%">
                <tr><td align="center">
                  <table style="max-width:600px;background-color:#ffffff" width="100%">
                    <tr><td><p>Hi Luke Shane,</p></td></tr>
                    <tr><td>
                      <table style="max-width:600px;border-top:1px solid #e4e2e0" width="100%">
                        <tr><td>
                          <h2><a href="https://indeed.com/job/1" style="color:#2d2d2d;display:block;text-decoration:underline">Experienced Barista / Coffee Shop Assistant</a></h2>
                          <p><span>Marvellous Maids · Roodepoort, Gauteng</span></p>
                          <p><span>R5 000 - R6 000 a month</span></p>
                        </td></tr>
                      </table>
                    </td></tr>
                    <tr><td>
                      <table width="100%">
                        <tr>
                          <td align="center" style="background-color:#004fcb;border-radius:12px;text-align:center">
                            <a href="https://indeed.com/job/1" style="display:block;color:#ffffff"><span>View job</span></a>
                          </td>
                        </tr>
                      </table>
                    </td></tr>
                    <tr><td>
                      <table width="100%">
                        <tr>
                          <td align="center" style="background-color:#ffffff;border:1px solid #e4e2e0;border-radius:12px;text-align:center">
                            <a href="https://indeed.com/bad-match" style="display:block;color:#004fcb"><span>This is a bad match</span></a>
                          </td>
                        </tr>
                      </table>
                    </td></tr>
                    <tr><td>
                      <table style="max-width:600px;border:0;border-top:1px solid #e4e2e0" width="100%">
                        <tr><td><h2>Keep your profile up to date</h2></td></tr>
                        <tr><td>
                          <table width="100%">
                            <tr>
                              <td width="36"><img src="https://prod.statics.indeed.com/profile.png" width="24" height="24"></td>
                              <td>
                                <a href="https://indeed.com/profile" style="color:#2d2d2d">Recent work experience</a>
                                <p>Barista</p>
                                <table width="100%">
                                  <tr><td style="background-color:#fdefe9;border-radius:8px">
                                    <table><tr>
                                      <td><img src="https://prod.statics.indeed.com/warn.png" width="18" height="18"></td>
                                      <td><span>Has not been updated in over a year</span></td>
                                    </tr></table>
                                  </td></tr>
                                </table>
                              </td>
                              <td width="44"><a href="https://indeed.com/edit"><img src="https://prod.statics.indeed.com/edit.png" width="24" height="24"></a></td>
                            </tr>
                          </table>
                        </td></tr>
                      </table>
                    </td></tr>
                  </table>
                </td></tr>
              </table>
            </body>"##.into(),
        ),
        text: None,
        inline_images: vec![],
        ..Default::default()
    };

    let doc = RichDocument::parse(&indeed_html.encode());

    // border-top:1px solid #e4e2e0 should emit Dividers, NOT wrap sections in Cards
    assert!(doc.blocks.iter().any(|b| matches!(b, RichBlock::Divider)));
    assert!(!doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Card { children, .. }
            if children.iter().any(|c| matches!(c, RichBlock::Heading { text, .. } if text.contains("Experienced Barista") || text.contains("Keep your profile")))
    )));

    // Both table-cell CTA buttons must be promoted to Link { is_button: true } with td bg_color
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Link { label, is_button: true, bg_color: Some(0x004FCB), text_color: Some(0xFFFFFF), .. }
            if label == "View job"
    )));
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Link { label, is_button: true, bg_color: Some(0xFFFFFF), text_color: Some(0x004FCB), .. }
            if label == "This is a bad match"
    )));
    assert!(!doc.blocks.iter().any(|b| matches!(
        b,
        RichBlock::Card { children, .. }
            if children.iter().any(|c| matches!(c, RichBlock::Link { label, .. } if label == "View job" || label == "This is a bad match"))
    )));

    // Profile row with 24px icons + nested #fdefe9 warning badge Card must remain a 3-cell Row
    assert!(doc.blocks.iter().any(|b| match b {
        RichBlock::Row { cells, .. } if cells.len() == 3 => {
            cells[1].iter().any(|inner| matches!(inner, RichBlock::Card { bg_color: Some(0xFDEFE9), .. }))
        }
        _ => false,
    }));
}

#[test]
fn folder_display_and_grouping() {
    use zem::ui::workspace::{folder_display_name, is_system_mailbox, partition_and_sort_folders};

    assert_eq!(folder_display_name("INBOX"), "Inbox");
    assert_eq!(folder_display_name("[Gmail]/All Mail"), "All Mail");
    assert_eq!(folder_display_name("[Gmail]/Sent Mail"), "Sent");
    assert_eq!(folder_display_name("[Gmail]/Bin"), "Bin");
    assert_eq!(folder_display_name("[Notion]"), "Notion");
    assert_eq!(folder_display_name("Security Alerts"), "Security Alerts");

    assert!(is_system_mailbox("INBOX"));
    assert!(is_system_mailbox("[Gmail]/Sent Mail"));
    assert!(is_system_mailbox("[Gmail]/Bin"));
    assert!(!is_system_mailbox("Security Alerts"));
    assert!(!is_system_mailbox("[Notion]"));

    let raw = vec![
        "[Notion]".to_string(),
        "[Gmail]/Bin".to_string(),
        "[Gmail]/Sent Mail".to_string(),
        "Security Alerts".to_string(),
        "INBOX".to_string(),
        "[Gmail]/Drafts".to_string(),
        "[Gmail]/Starred".to_string(),
    ];
    let (mailboxes, labels) = partition_and_sort_folders(&raw);
    assert_eq!(
        mailboxes,
        vec![
            "INBOX",
            "[Gmail]/Starred",
            "[Gmail]/Sent Mail",
            "[Gmail]/Drafts",
            "[Gmail]/Bin",
        ]
    );
    assert_eq!(labels, vec!["[Notion]", "Security Alerts"]);
}

#[test]
fn friendly_date_formatting() {
    use zem::ui::workspace::format_display_date;

    let today = (2026, 11, 27);
    assert_eq!(
        format_display_date("2026-11-27T14:35:00Z", "2026-11-27", today),
        "14:35"
    );
    assert_eq!(
        format_display_date("2026-11-26T09:10:00Z", "2026-11-26", today),
        "Yesterday"
    );
    assert_eq!(
        format_display_date("2026-10-18T12:00:00Z", "2026-10-18", today),
        "Oct 18"
    );
    assert_eq!(
        format_display_date("2025-12-03T08:00:00Z", "2025-12-03", today),
        "Dec 3, 2025"
    );
    assert_eq!(format_display_date("", "10:24 AM", today), "10:24 AM");
}

#[test]
fn forward_body_decodes_rich_html_payload() {
    use zem::ui::rich_body::RichEmailPayload;
    use zem::ui::workspace::format_forward_body;

    let payload = RichEmailPayload {
        html: Some("<p>Hello <b>Luke</b>, check <a href=\"https://example.com\">this</a>.</p>".into()),
        text: Some("Hello Luke, check this.".into()),
        inline_images: vec![],
        ..Default::default()
    };
    let fwd = format_forward_body(
        "Alice <alice@example.com>",
        "Nov 27",
        "Test Subject",
        &payload.encode(),
    );
    assert!(fwd.contains("Forwarded message"));
    assert!(fwd.contains("Hello Luke, check this."));
    assert!(!fwd.contains("ZEM_RICH_V1"));
    assert!(!fwd.contains("<p>"));
}

#[test]
fn triage_next_index_selection() {
    use zem::ui::workspace::next_index_after_removal;

    assert_eq!(next_index_after_removal(0, 5), Some(0));
    assert_eq!(next_index_after_removal(2, 5), Some(2));
    assert_eq!(next_index_after_removal(5, 5), Some(4));
    assert_eq!(next_index_after_removal(0, 0), None);
}

#[test]
fn command_palette_includes_navigation_and_triage() {
    use zem::ui::command_palette::filtered_commands;

    assert!(filtered_commands("reply all").iter().any(|c| c.shortcut == "Shift+R"));
    assert!(filtered_commands("forward").iter().any(|c| c.shortcut == "F"));
    assert!(filtered_commands("toggle read").iter().any(|c| c.shortcut == "U"));
    assert!(filtered_commands("toggle star").iter().any(|c| c.shortcut == "S"));
}

#[test]
fn truncate_ellipsis_word_boundaries() {
    use zem::ui::workspace::truncate_ellipsis;

    assert_eq!(truncate_ellipsis("Short subject", 44), "Short subject");
    assert_eq!(
        truncate_ellipsis("ResHub Reservationist @ The Capital Hotels and Apartments", 44),
        "ResHub Reservationist @ The Capital Hotels…"
    );
    assert_eq!(
        truncate_ellipsis("🔴 LIVE NOW: I am officially on your screen today!", 25),
        "🔴 LIVE NOW: I am…"
    );
    assert_eq!(truncate_ellipsis("SuperLongSingleWordWithoutAnySpacesAtAll", 12), "SuperLongSi…");
}

#[test]
fn sync_status_formatting() {
    use zem::ui::workspace::format_sync_status;

    assert_eq!(format_sync_status(true, Some(120), None), "Syncing…");
    assert_eq!(format_sync_status(false, Some(12), None), "Synced (just now)");
    assert_eq!(format_sync_status(false, Some(75), None), "Synced (1 min ago)");
    assert_eq!(format_sync_status(false, Some(300), None), "Synced (5 mins ago)");
    assert_eq!(format_sync_status(false, Some(7200), None), "Synced (2h ago)");
    assert_eq!(format_sync_status(false, None, None), "Sync");
    assert_eq!(
        format_sync_status(false, Some(10), Some("Auth error")),
        "Auth error"
    );
}

#[test]
fn custom_theme_json_parsing_and_partial_override() {
    use zem::ui::theme::{ThemesFile, parse_hex_hsla};

    assert!(parse_hex_hsla("#4E74F8").is_some());
    assert!(parse_hex_hsla("#fff").is_some());
    assert!(parse_hex_hsla("#7AA2F729").is_some());
    assert!(parse_hex_hsla("not-a-color").is_none());

    let raw = r##"{
        "active_theme": "Solar",
        "custom_themes": [
            {
                "name": "Graphite",
                "accent": "#FF00AA"
            },
            {
                "name": "Solar",
                "description": "Warm light",
                "is_dark": false,
                "background": "#FDF6E3",
                "accent": "#268BD2"
            }
        ]
    }"##;

    let tf = ThemesFile::from_json_str(raw).unwrap();
    let themes = tf.all_themes();
    assert_eq!(themes.len(), 8);
    let active = tf.resolve_active();
    assert_eq!(active.name, "Solar");
    assert!(!active.is_dark);

    let pretty = tf.to_json_pretty().unwrap();
    let roundtrip = ThemesFile::from_json_str(&pretty).unwrap();
    assert_eq!(roundtrip.active_theme, "Solar");
}

#[test]
fn keybinds_json_parse_match_and_roundtrip() {
    use zem::ui::keybinds::{KeyChord, KeybindAction, KeybindConfig};

    let chord = KeyChord::parse("Ctrl+Shift+K").unwrap();
    assert!(chord.ctrl && chord.shift && !chord.alt && chord.key == "k");
    assert_eq!(chord.to_spec(), "ctrl+shift+k");
    assert_eq!(chord.format_display(), "Ctrl+Shift+K");

    let del = KeyChord::parse("del").unwrap();
    assert_eq!(del.key, "delete");
    assert_eq!(del.format_display(), "Del");

    // Partial JSON fills missing actions with defaults
    let partial = r#"{ "archive": "x", "command_palette": "ctrl+p" }"#;
    let cfg = KeybindConfig::from_json_str(partial).unwrap();
    assert_eq!(cfg.binding_str(KeybindAction::Archive), "x");
    assert_eq!(cfg.display_shortcut(KeybindAction::CommandPalette), "Ctrl+P");
    assert_eq!(cfg.binding_str(KeybindAction::Compose), "ctrl+n");

    let pretty = cfg.to_json_pretty().unwrap();
    let roundtrip = KeybindConfig::from_json_str(&pretty).unwrap();
    assert_eq!(roundtrip.binding_str(KeybindAction::Archive), "x");
}

#[test]
fn in_email_search_ranges_and_span_merge() {
    use gpui::{HighlightStyle, rgb};
    use zem::ui::email_viewer::merge_search_highlights;
    use zem::ui::rich_body::{RichDocument, RichEmailPayload, find_case_insensitive_ranges};

    let ranges = find_case_insensitive_ranges("Hello Twitch, twitch is live!", "TWITCH");
    assert_eq!(ranges, vec![6..12, 14..20]);

    let payload = RichEmailPayload {
        html: Some("<p>Hello <b>Twitch</b>!</p><p>Watch twitch now</p>".into()),
        text: None,
        inline_images: vec![],
        ..Default::default()
    };
    let doc = RichDocument::parse(&payload.encode());
    assert_eq!(doc.count_matches("twitch"), 2);

    // Overlapping bold span (6..16) and search match (10..15) must split into 3 sorted non-overlapping ranges
    let text = "Hello BoldWorld!";
    let base = vec![(
        6..16,
        HighlightStyle {
            color: Some(rgb(0x4E74F8).into()),
            ..Default::default()
        },
    )];
    let merged = merge_search_highlights(
        text,
        &base,
        "world",
        rgb(0xFFCC56).into(),
        rgb(0x111111).into(),
    );
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0].0, 6..10);
    assert_eq!(merged[1].0, 10..15);
    assert_eq!(merged[2].0, 15..16);
    assert!(merged[1].1.background_color.is_some());
}

#[test]
fn svg_icon_assets_all_load_valid_svg() {
    use gpui::AssetSource;
    use zem::ui::icons::{IconName, ZemAssets};

    let assets = ZemAssets;
    let listed = assets.list("icons").unwrap();
    assert_eq!(listed.len(), IconName::ALL.len());

    for name in IconName::ALL {
        let bytes = assets
            .load(name.path())
            .unwrap()
            .unwrap_or_else(|| panic!("missing icon asset {}", name.path()));
        let svg_str = std::str::from_utf8(&bytes).unwrap();
        assert!(svg_str.contains("<svg "));
        assert!(svg_str.contains("viewBox=\"0 0 512 512\""));
        assert!(!svg_str.contains("currentColor"));
        assert!(svg_str.contains("</svg>"));
    }
}

#[test]
fn mjml_reddit_font_size_zero_wrapper_and_fallback_parsing() {
    use zem::ui::rich_body::{RichBlock, RichDocument, RichEmailPayload};

    // 1. MJML layout (like Reddit login link): outer <td> and <div class="mj-column-per-100">
    // have `font-size:0px`, while inner content has `font-size:14px` and a leaf preheader has `font-size:0px`.
    let html = r##"<!doctype html>
<html>
<body>
  <div style="display:none;font-size:1px;max-height:0px;overflow:hidden;">Hidden preheader</div>
  <span style="font-size:0px">Invisible leaf spacer</span>
  <table role="presentation" width="100%">
    <tr>
      <td style="direction:ltr;font-size:0px;padding:20px 0;text-align:center;">
        <div class="mj-column-per-100" style="font-size:0px;text-align:left;display:inline-block;width:100%;">
          <table role="presentation" width="100%">
            <tr>
              <td style="font-size:0px;padding:10px 25px;word-break:break-word;">
                <div style="font-size:16px;line-height:24px;color:#1c1c1c;">
                  Here is your one-click Reddit login link.
                </div>
              </td>
            </tr>
            <tr>
              <td align="center" style="font-size:0px;padding:10px 25px;">
                <a href="https://www.reddit.com/login/token" style="background:#ff4500;color:#ffffff;font-size:14px;border-radius:9999px;padding:12px 24px;text-decoration:none;">
                  Log in to Reddit
                </a>
              </td>
            </tr>
          </table>
        </div>
      </td>
    </tr>
  </table>
</body>
</html>"##;

    let payload = RichEmailPayload {
        html: Some(html.into()),
        text: Some("Here is your one-click Reddit login link: https://www.reddit.com/login/token".into()),
        inline_images: vec![],
        ..Default::default()
    };
    let doc = RichDocument::parse(&payload.encode());

    assert!(!doc.blocks.is_empty(), "MJML email must not render empty");

    let mut all_text = String::new();
    let mut found_cta = false;
    for b in &doc.blocks {
        match b {
            RichBlock::Paragraph { text, .. } => {
                all_text.push_str(text);
                all_text.push(' ');
            }
            RichBlock::Link {
                label, is_button, ..
            } => {
                all_text.push_str(label);
                if label.contains("Log in to Reddit") && *is_button {
                    found_cta = true;
                }
            }
            _ => {}
        }
    }
    assert!(
        all_text.contains("one-click Reddit login link"),
        "Missing main body text: {all_text}"
    );
    assert!(found_cta, "Missing Log in to Reddit CTA button");
    assert!(
        !all_text.contains("Hidden preheader") && !all_text.contains("Invisible leaf spacer"),
        "Hidden preheader/leaf spacer should remain stripped: {all_text}"
    );

    // 2. Fallback to plain text if HTML produces zero blocks
    let empty_html_payload = RichEmailPayload {
        html: Some("<html><body><div style=\"display:none\">only hidden</div></body></html>".into()),
        text: Some("Fallback readable text".into()),
        inline_images: vec![],
        ..Default::default()
    };
    let fallback_doc = RichDocument::parse(&empty_html_payload.encode());
    assert!(
        matches!(
            fallback_doc.blocks.first(),
            Some(RichBlock::Paragraph { text, .. }) if text.contains("Fallback readable text")
        ),
        "Expected plain-text fallback when HTML yields 0 blocks"
    );
}

#[test]
fn envelope_matches_query_and_palette_searches_emails() {
    use zem::backend::{BackendService, types::EnvelopeSummary};
    use zem::config::{AccountSection, Config, EncryptionMode, ImapSection};
    use zem::ui::command_palette::{PaletteEntry, build_palette_entries};
    use zem::ui::workspace::Workspace;

    let env = EnvelopeSummary {
        id: "e-1".into(),
        from: "GitHub <notifications@github.com>".into(),
        to: "luke@example.com".into(),
        cc: String::new(),
        reply_to: String::new(),
        subject: "Run failed: pages build".into(),
        date: "2026-12-03".into(),
        raw_date: "2026-12-03T10:00:00Z".into(),
        message_id: "<e1@github.com>".into(),
        is_read: false,
        ..Default::default()
    };

    assert!(Workspace::envelope_matches_query(&env, None, "github pages"));
    assert!(Workspace::envelope_matches_query(
        &env,
        Some("Deployment artifact #42 failed"),
        "github artifact"
    ));
    assert!(!Workspace::envelope_matches_query(&env, None, "github nonexistent"));

    let (cmd_tx, _cmd_rx) = flume::unbounded();
    let (_event_tx, event_rx) = flume::unbounded();
    let service = BackendService { cmd_tx, event_rx };
    let cfg = Config {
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
        oauth: None,
        preferences: Default::default(),
    };
    let mut ws = Workspace::new(cfg, &service);
    ws.persist_config = false;
    ws.command_palette_query = "alice".into();

    let entries = build_palette_entries(&ws);
    assert!(
        entries
            .iter()
            .any(|e| matches!(e, PaletteEntry::Email { envelope, .. } if envelope.from.contains("Alice"))),
        "Ctrl+K palette should include matching emails"
    );
    assert!(
        entries
            .iter()
            .any(|e| matches!(e, PaletteEntry::SearchMail { query } if query == "alice")),
        "Ctrl+K palette should include Search all mail entry"
    );
}

#[test]
fn extract_rich_body_extracts_attachments_and_skips_cid_inline_images() {
    use zem::backend::worker::{extract_rich_body, sanitize_attachment_filename};
    use zem::ui::rich_body::{RichDocument, RichEmailPayload, format_file_size};

    let tiny_png_b64 =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    let raw_mime = format!(
        concat!(
            "From: Alice <alice@example.com>\r\n",
            "To: Luke <luke@example.com>\r\n",
            "Subject: Starred docs\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"MIX\"\r\n\r\n",
            "--MIX\r\n",
            "Content-Type: multipart/related; boundary=\"REL\"\r\n\r\n",
            "--REL\r\n",
            "Content-Type: text/html; charset=\"utf-8\"\r\n\r\n",
            "<p>See attached files.</p><img src=\"cid:logo@zem\">\r\n",
            "--REL\r\n",
            "Content-Type: image/png; name=\"logo.png\"\r\n",
            "Content-ID: <logo@zem>\r\n",
            "Content-Disposition: inline; filename=\"logo.png\"\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\n",
            "{png}\r\n",
            "--REL--\r\n",
            "--MIX\r\n",
            "Content-Type: application/pdf; name=\"invoice.pdf\"\r\n",
            "Content-Disposition: attachment; filename=\"invoice.pdf\"\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\n",
            "JVBERi0xLjQKJSB0ZXN0\r\n",
            "--MIX\r\n",
            "Content-Type: application/pdf; name=\"boarding-pass.pdf\"\r\n",
            "Content-Disposition: inline; filename=\"boarding-pass.pdf\"\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\n",
            "JVBERi0xLjQKaW5saW5l\r\n",
            "--MIX\r\n",
            "Content-Type: image/png; name=\"receipt.png\"\r\n",
            "Content-Disposition: attachment; filename=\"receipt.png\"\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\n",
            "{png}\r\n",
            "--MIX--\r\n"
        ),
        png = tiny_png_b64
    );

    let parsed = mail_parser::MessageParser::default()
        .parse(raw_mime.as_bytes())
        .expect("parse MIME");
    let encoded = extract_rich_body(&parsed);
    let payload = RichEmailPayload::decode(&encoded).expect("decode RichEmailPayload");
    assert!(payload.attachments_parsed);
    assert_eq!(payload.inline_images.len(), 2); // logo.png + receipt.png
    assert_eq!(payload.attachments.len(), 3); // invoice.pdf, boarding-pass.pdf, receipt.png (NOT logo.png)

    let names: Vec<&str> = payload
        .attachments
        .iter()
        .map(|a| a.filename.as_str())
        .collect();
    assert_eq!(names, vec!["invoice.pdf", "boarding-pass.pdf", "receipt.png"]);
    assert_eq!(payload.attachments[0].mime, "application/pdf");
    assert!(payload.attachments[0].size_bytes > 0);

    let doc = RichDocument::parse(&encoded);
    assert_eq!(doc.attachments.len(), 3);
    assert_eq!(doc.attachments[0].filename, "invoice.pdf");

    assert_eq!(format_file_size(512), "512 B");
    assert_eq!(format_file_size(2048), "2.0 KB");
    assert_eq!(format_file_size(3 * 1024 * 1024), "3.0 MB");
    assert_eq!(
        sanitize_attachment_filename("../../evil:file?.pdf"),
        "evil_file_.pdf"
    );
}

#[test]
fn google_security_alert_inline_anchors_logo_divider_and_ordered_lists() {
    use zem::ui::rich_body::{RichBlock, RichDocument, RichEmailPayload};

    let html = r##"
      <body bgcolor="#FFFFFF">
        <div style="background-color:#F5F5F5;padding:16px">
          <table><tr>
            <td><img height="20" src="https://www.gstatic.com/accountalerts/email/Icon_recovery_x2_20_20.png"></td>
            <td><span>This is a copy of a security alert sent to <a>luke3esterhuizen@gmail.com</a>. <a>luke.s.esterhuizen@gmail.com</a> is the recovery email for this account.</span></td>
          </tr></table>
        </div>
        <div style="border:1px solid #dadce0;border-radius:8px;padding:40px" align="center">
          <img src="https://www.gstatic.com/images/branding/googlelogo/2x/googlelogo_color_74x24dp.png" width="74" height="24" aria-hidden="true" alt="Google">
          <div style="border-bottom: thin solid #dadce0; padding-bottom: 24px;">
            <div style="font-size:24px">A new sign-in on 2201123G</div>
          </div>
          <a href="https://accounts.google.com/alert" style="display:inline-block;padding:12px 24px;background-color:#0b57d0;color:#ffffff;border-radius:9999px">Check activity</a>
        </div>
        <ol><li>First step</li><li>Second step</li></ol>
      </body>
    "##;

    let payload = RichEmailPayload {
        html: Some(html.into()),
        text: None,
        ..Default::default()
    };
    let doc = RichDocument::parse(&payload.encode());

    assert_eq!(doc.body_bg, Some(0xFFFFFF));

    let flat = {
        fn collect(blocks: &[RichBlock], out: &mut Vec<RichBlock>) {
            for b in blocks {
                out.push(b.clone());
                match b {
                    RichBlock::Card { children, .. } => collect(children, out),
                    RichBlock::Row { cells, .. } => {
                        for c in cells {
                            collect(c, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut v = Vec::new();
        collect(&doc.blocks, &mut v);
        v
    };

    assert!(
        flat.iter().any(|b| matches!(b, RichBlock::Paragraph { text, .. } if text.contains("sent to luke3esterhuizen@gmail.com. luke.s.esterhuizen@gmail.com is the recovery email"))),
        "Inline <a> without href must stay in-order inside its sentence"
    );
    assert!(
        flat.iter().any(|b| matches!(b, RichBlock::Image { alt, .. } if alt == "Google")),
        "aria-hidden=true <img> logo must not be stripped"
    );
    assert!(
        flat.iter().any(|b| matches!(b, RichBlock::Heading { text, .. } if text.contains("A new sign-in"))),
        "24px div should promote to Heading"
    );
    assert!(
        flat.iter().any(|b| matches!(b, RichBlock::Divider)),
        "border-bottom: thin solid #dadce0 must emit Divider"
    );
    assert!(
        flat.iter().any(|b| matches!(b, RichBlock::Link { label, is_button: true, border_radius: Some(r), .. } if label == "Check activity" && *r >= 9000.0)),
        "Pill CTA button should preserve border-radius: 9999px"
    );
    assert!(
        flat.iter().any(|b| matches!(b, RichBlock::ListItem { text, ordered_index: Some(1), .. } if text == "First step")),
        "<ol><li>First step</li></ol> should have ordered_index Some(1)"
    );
    assert!(
        flat.iter().any(|b| matches!(b, RichBlock::ListItem { text, ordered_index: Some(2), .. } if text == "Second step")),
        "<ol><li>Second step</li></ol> should have ordered_index Some(2)"
    );
}

#[test]
fn consecutive_social_icons_and_five_column_icon_table_group_into_row() {
    use zem::ui::rich_body::{RichBlock, RichDocument, RichEmailPayload, TextAlign};

    let html = r##"
      <div align="center">
        <a href="https://facebook.com"><img src="https://cdn.example.com/fb.png" width="32" height="32"></a>
        <a href="https://instagram.com"><img src="https://cdn.example.com/ig.png" width="32" height="32"></a>
        <a href="https://x.com"><img src="https://cdn.example.com/x.png" width="32" height="32"></a>
        <a href="https://bsky.app"><img src="https://cdn.example.com/bs.png" width="32" height="32"></a>
        <a href="https://youtube.com"><img src="https://cdn.example.com/yt.png" width="32" height="32"></a>
      </div>
      <table><tr>
        <td><img src="https://cdn.example.com/1.png" width="28" height="28"></td>
        <td><img src="https://cdn.example.com/2.png" width="28" height="28"></td>
        <td><img src="https://cdn.example.com/3.png" width="28" height="28"></td>
        <td><img src="https://cdn.example.com/4.png" width="28" height="28"></td>
        <td><img src="https://cdn.example.com/5.png" width="28" height="28"></td>
      </tr></table>
      <img src="https://cdn.example.com/banner1.png" width="600" height="200">
      <img src="https://cdn.example.com/banner2.png" width="600" height="200">
    "##;

    let payload = RichEmailPayload {
        html: Some(html.into()),
        text: None,
        ..Default::default()
    };
    let doc = RichDocument::parse(&payload.encode());

    assert!(
        matches!(
            &doc.blocks[0],
            RichBlock::Row {
                cells,
                align: TextAlign::Center
            } if cells.len() == 5
        ),
        "Expected 5 consecutive social icons to group into a centered Row, got: {:?}",
        doc.blocks.get(0)
    );
    assert!(
        matches!(&doc.blocks[1], RichBlock::Row { cells, .. } if cells.len() == 5),
        "Expected 5-column icon table to stay a single Row, got: {:?}",
        doc.blocks.get(1)
    );
    assert!(
        matches!(&doc.blocks[2], RichBlock::Image { .. })
            && matches!(&doc.blocks[3], RichBlock::Image { .. }),
        "Large banner images should remain stacked vertically"
    );
}

#[test]
fn dark_mode_inverts_light_email_cards_and_dark_text_while_preserving_brand_accents() {
    use zem::ui::email_viewer::{adapt_email_card_colors, pick_legible_text_color};
    use zem::ui::theme::{Theme, ThemePreset};

    let dark = Theme::from_preset(ThemePreset::Obsidian);
    let light = Theme::from_preset(ThemePreset::DefaultLight);

    // 1. Dark mode: white/light-gray cards & light borders invert to dark surfaces
    let (bg_white, lum_white, border_light) =
        adapt_email_card_colors(Some(0xFFFFFF), Some(0xDADCE0), dark.surface.l, &dark);
    assert!(lum_white < 0.25, "Expected white card to invert in dark mode, got lum={lum_white}");
    assert_eq!(bg_white, dark.surface_secondary);
    assert_eq!(border_light, dark.border);

    let (bg_gray, lum_gray, _) =
        adapt_email_card_colors(Some(0xF5F5F5), None, dark.surface.l, &dark);
    assert!(lum_gray < 0.25);
    assert_eq!(bg_gray, dark.surface_secondary);

    // Saturated brand card background stays intact
    let (bg_brand, _, _) =
        adapt_email_card_colors(Some(0x0B57D0), None, dark.surface.l, &dark);
    assert_eq!(bg_brand, gpui::rgb(0x0B57D0).into());

    // 2. Dark & medium gray text on dark surface lifts to legible light text
    let lifted_black = pick_legible_text_color(Some(0x000000), dark.surface.l, dark.text_primary);
    assert!(lifted_black.l > 0.70, "Expected black text to lift on dark surface, got l={}", lifted_black.l);

    let lifted_gray = pick_legible_text_color(Some(0x5F6368), dark.surface.l, dark.text_primary);
    assert!(lifted_gray.l > 0.55, "Expected #5F6368 text to lift on dark surface, got l={}", lifted_gray.l);

    // Saturated blue link stays blue on dark surface
    let link_blue = pick_legible_text_color(Some(0x4285F4), dark.surface.l, dark.accent);
    assert!(link_blue.s > 0.4, "Expected saturated blue link to keep its color");

    // 3. Light mode preserves white/light-gray cards natively
    let (_, light_lum, _) =
        adapt_email_card_colors(Some(0xFFFFFF), Some(0xDADCE0), 0.99, &light);
    assert!(light_lum > 0.95);
}

#[test]
fn selectable_text_word_and_drag_selection() {
    use gpui::{point, px};
    use zem::ui::selectable_text::{TextSelectionState, char_in_drag_selection, word_range_at};

    // Double-click word selection picks up login codes and emails cleanly
    let s = "708153 is your login code";
    let r = word_range_at(s, 2);
    assert_eq!(&s[r], "708153");

    let email_line = "Contact hello@taketaketake.com for help";
    let r2 = word_range_at(email_line, 12);
    assert_eq!(&email_line[r2], "hello@taketaketake.com");

    // Same-line drag selection (left-to-right and right-to-left)
    let lh = px(20.);
    let cw = px(8.);
    assert!(char_in_drag_selection(
        point(px(100.), px(50.)),
        cw,
        lh,
        point(px(90.), px(58.)),
        point(px(140.), px(60.)),
    ));
    assert!(char_in_drag_selection(
        point(px(100.), px(50.)),
        cw,
        lh,
        point(px(140.), px(60.)),
        point(px(90.), px(58.)),
    ));
    assert!(!char_in_drag_selection(
        point(px(60.), px(50.)),
        cw,
        lh,
        point(px(90.), px(58.)),
        point(px(140.), px(60.)),
    ));

    // Multi-line drag selection joins fragments in reading order
    let mut st = TextSelectionState::new();
    st.record_fragment(120.0, 20.0, "Enter this code".into());
    st.record_fragment(90.0, 20.0, "708153".into());
    assert_eq!(st.selected_text().as_deref(), Some("708153\nEnter this code"));
}





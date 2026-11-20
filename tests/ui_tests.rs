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

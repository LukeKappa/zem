use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{Input, InputState};

use crate::auth::provider::OAuthProvider;
use crate::config::{Config, EncryptionMode, MailProviderPreset, OAuthSection};

use crate::backend::types::{DisplayDensity, InboxLayout, ReadingPaneMode};

use super::icons::{IconName, icon};
use super::keybinds::{KeybindAction, KeybindConfig};
use super::theme::ThemesFile;
use super::workspace::{ActiveRoute, Workspace};
use super::{h_flex, v_flex};

/// State-aware visibility of Account & Connection action buttons in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountActionsState {
    pub show_import_oauth: bool,
    pub show_change_oauth: bool,
    pub show_sign_in: bool,
    pub show_switch_account: bool,
    pub show_reconnect: bool,
    pub show_sign_out: bool,
}

impl AccountActionsState {
    pub fn compute(
        oauth_configured: bool,
        connected: bool,
        has_account: bool,
        oauth_in_progress: bool,
    ) -> Self {
        Self {
            show_import_oauth: !oauth_configured,
            show_change_oauth: oauth_configured && !connected,
            show_sign_in: oauth_configured && !connected,
            show_switch_account: oauth_configured && connected,
            show_reconnect: !connected && has_account && !oauth_in_progress,
            show_sign_out: connected && oauth_configured,
        }
    }
}

/// Settings view: theme preset & JSON theme picker, interactive keybinds editor, and account / IMAP / SMTP / OAuth panel.
pub struct SettingsView {
    workspace: Entity<Workspace>,
    scroll_handle: ScrollHandle,
    imap_form_open: bool,
    ms_form_open: bool,
    detecting_email: bool,
    detect_status: Option<String>,
    imap_encryption: EncryptionMode,
    smtp_encryption: EncryptionMode,
    sig_input: Entity<InputState>,
    vac_subject_input: Entity<InputState>,
    vac_body_input: Entity<InputState>,
    new_label_input: Entity<InputState>,
    acct_name_input: Entity<InputState>,
    acct_email_input: Entity<InputState>,
    acct_login_input: Entity<InputState>,
    imap_host_input: Entity<InputState>,
    imap_port_input: Entity<InputState>,
    smtp_host_input: Entity<InputState>,
    smtp_port_input: Entity<InputState>,
    acct_password_input: Entity<InputState>,
    ms_client_id_input: Entity<InputState>,
    ms_tenant_input: Entity<InputState>,
    ms_email_hint_input: Entity<InputState>,
}

impl SettingsView {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        let (sig, vac_sub, vac_body, cfg) = {
            let ws = workspace.read(cx);
            (
                ws.signature.clone(),
                ws.vacation.subject.clone(),
                ws.vacation.body.clone(),
                ws.config.clone(),
            )
        };
        let sig_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .multi_line(true)
                .soft_wrap(true)
                .placeholder("Email signature (auto-appended to new messages)…");
            if !sig.is_empty() {
                s.set_value(sig, window, cx);
            }
            s
        });
        let vac_subject_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("Out of Office");
            if !vac_sub.is_empty() {
                s.set_value(vac_sub, window, cx);
            }
            s
        });
        let vac_body_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .multi_line(true)
                .soft_wrap(true)
                .placeholder("Auto-reply message body…");
            if !vac_body.is_empty() {
                s.set_value(vac_body, window, cx);
            }
            s
        });
        let new_label_input = cx.new(|cx| InputState::new(window, cx).placeholder("New label name…"));
        let acct_name_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("Display Name");
            if !cfg.account.name.is_empty() {
                s.set_value(cfg.account.name.clone(), window, cx);
            }
            s
        });
        let acct_email_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("you@example.com");
            if !cfg.account.email.is_empty() {
                s.set_value(cfg.account.email.clone(), window, cx);
            }
            s
        });
        let imap_host_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("imap.example.com");
            if !cfg.imap.host.is_empty() {
                s.set_value(cfg.imap.host.clone(), window, cx);
            }
            s
        });
        let imap_port_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("993");
            s.set_value(cfg.imap.port.to_string(), window, cx);
            s
        });
        let smtp_host_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("smtp.example.com");
            if let Some(ref smtp) = cfg.smtp {
                s.set_value(smtp.host.clone(), window, cx);
            }
            s
        });
        let smtp_port_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("587");
            let port = cfg.smtp.as_ref().map(|s| s.port).unwrap_or(587);
            s.set_value(port.to_string(), window, cx);
            s
        });
        let acct_login_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder("Username / Login (optional, defaults to email)");
            if !cfg.imap.login.is_empty() && !cfg.imap.login.eq_ignore_ascii_case(&cfg.account.email)
            {
                s.set_value(cfg.imap.login.clone(), window, cx);
            }
            s
        });
        let acct_password_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Password or App Password (stored in OS keyring)")
        });
        let existing_ms = cfg
            .oauth
            .as_ref()
            .filter(|o| o.provider == OAuthProvider::Microsoft && o.is_configured())
            .cloned()
            .or_else(OAuthSection::resolve_microsoft_default);
        let ms_client_id_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder("Microsoft Application (Client) ID (or set ZEM_MICROSOFT_CLIENT_ID)");
            if let Some(ref ms) = existing_ms {
                s.set_value(ms.client_id.clone(), window, cx);
            }
            s
        });
        let ms_tenant_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder("Tenant ID or domain (optional, default: common)");
            if let Some(ref ms) = existing_ms {
                if let Some(ref tenant) = ms.tenant_id {
                    s.set_value(tenant.clone(), window, cx);
                }
            }
            s
        });
        let ms_email_hint_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder("Microsoft 365 email (e.g. user@vossie.net)");
            if cfg.has_account() {
                s.set_value(cfg.account.email.clone(), window, cx);
            }
            s
        });
        let imap_encryption = cfg.imap.encryption.clone();
        let smtp_encryption = cfg
            .smtp
            .as_ref()
            .map(|s| s.encryption.clone())
            .unwrap_or(EncryptionMode::Starttls);
        Self {
            workspace,
            scroll_handle: ScrollHandle::new(),
            imap_form_open: false,
            ms_form_open: false,
            detecting_email: false,
            detect_status: None,
            imap_encryption,
            smtp_encryption,
            sig_input,
            vac_subject_input,
            vac_body_input,
            new_label_input,
            acct_name_input,
            acct_email_input,
            acct_login_input,
            imap_host_input,
            imap_port_input,
            smtp_host_input,
            smtp_port_input,
            acct_password_input,
            ms_client_id_input,
            ms_tenant_input,
            ms_email_hint_input,
        }
    }

    pub fn scroll_to_bottom(&self) {
        self.scroll_handle.set_offset(point(px(0.), px(-2000.)));
    }

    pub fn scroll_to_y(&self, y: Pixels) {
        self.scroll_handle.set_offset(point(px(0.), y));
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let active_theme_name = theme.name.clone();
        let available_themes = ws.available_themes.clone();
        let recording_action = ws.recording_keybind;
        let settings_notice = ws.settings_notice.clone();
        let themes_path: SharedString = ThemesFile::path().display().to_string().into();
        let keybinds_path: SharedString = KeybindConfig::path().display().to_string().into();
        let config = ws.config.clone();
        let connected = ws.connected;
        let is_demo = ws.is_demo_mode;
        let syncing = ws.syncing;
        let oauth_in_progress = ws.oauth_in_progress;
        let auth_status = ws.auth_status.clone();
        let last_error = ws.last_error.clone();
        let oauth_configured = config.has_valid_oauth();
        let has_account = config.has_account();
        let actions = AccountActionsState::compute(
            oauth_configured,
            connected,
            has_account,
            oauth_in_progress,
        );
        let config_path: SharedString = Config::path().display().to_string().into();

        let ws_back = self.workspace.clone();
        let ws_edit_themes = self.workspace.clone();
        let ws_reload_themes = self.workspace.clone();
        let ws_edit_kb = self.workspace.clone();
        let ws_reload_kb = self.workspace.clone();
        let ws_reset_kb = self.workspace.clone();
        let ws_import = self.workspace.clone();
        let ws_reconnect = self.workspace.clone();
        let ws_oauth = self.workspace.clone();
        let ws_signout = self.workspace.clone();
        let ws_open_cfg = self.workspace.clone();

        let mut theme_cards = h_flex().flex_wrap().gap(px(12.));
        for (idx, preview) in available_themes.into_iter().enumerate() {
            let t_name = preview.name.clone();
            let t_desc = preview.description.clone();
            let is_active = t_name.eq_ignore_ascii_case(&active_theme_name);
            let ws_pick = self.workspace.clone();
            let pick_name = t_name.clone();

            theme_cards = theme_cards.child(
                v_flex()
                    .id(SharedString::from(format!("theme-card-{idx}")))
                    .debug_selector(move || format!("theme-card-{idx}"))
                    .w(px(210.))
                    .p(px(12.))
                    .gap(px(10.))
                    .rounded(theme.radius_lg)
                    .bg(theme.surface)
                    .border_1()
                    .border_color(if is_active {
                        theme.accent
                    } else {
                        theme.border
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.nav_hover))
                    .on_click(move |_, _, cx| {
                        ws_pick.update(cx, |w, cx| w.select_theme_by_name(&pick_name, cx));
                    })
                    // Mini shell preview swatch
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(46.))
                            .rounded(theme.radius_md)
                            .overflow_hidden()
                            .border_1()
                            .border_color(preview.border)
                            .child(
                                div()
                                    .w(px(14.))
                                    .h_full()
                                    .bg(preview.chrome)
                                    .border_r_1()
                                    .border_color(preview.hairline)
                                    .flex()
                                    .items_start()
                                    .justify_center()
                                    .pt(px(8.))
                                    .child(
                                        div()
                                            .w(px(6.))
                                            .h(px(6.))
                                            .rounded_full()
                                            .bg(preview.accent),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .w(px(64.))
                                    .h_full()
                                    .p(px(6.))
                                    .gap(px(4.))
                                    .bg(preview.background)
                                    .border_r_1()
                                    .border_color(preview.hairline)
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(6.))
                                            .rounded(px(2.))
                                            .bg(preview.nav_selected),
                                    )
                                    .child(
                                        div()
                                            .w(px(40.))
                                            .h(px(5.))
                                            .rounded(px(2.))
                                            .bg(preview.surface_secondary),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .h_full()
                                    .p(px(6.))
                                    .gap(px(4.))
                                    .bg(preview.surface)
                                    .child(
                                        div()
                                            .w(px(48.))
                                            .h(px(6.))
                                            .rounded(px(2.))
                                            .bg(preview.text_primary),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(4.))
                                            .rounded(px(2.))
                                            .bg(preview.text_tertiary),
                                    )
                                    .child(
                                        div()
                                            .w(px(60.))
                                            .h(px(4.))
                                            .rounded(px(2.))
                                            .bg(preview.text_tertiary),
                                    ),
                            ),
                    )
                    // Label + active badge
                    .child(
                        v_flex()
                            .gap(px(2.))
                            .child(
                                h_flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(SharedString::from(t_name)),
                                    )
                                    .when(is_active, |this| {
                                        this.child(
                                            div()
                                                .px(px(6.))
                                                .py(px(1.))
                                                .rounded(theme.radius_sm)
                                                .bg(theme.accent_soft)
                                                .text_size(px(10.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.accent)
                                                .child("Active"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .child(SharedString::from(t_desc)),
                            ),
                    ),
            );
        }

        let small_btn = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .h(px(26.))
                .px(px(10.))
                .rounded(theme.radius_md)
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(11.5))
                .text_color(theme.text_secondary)
                .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                .child(label)
        };

        let mut keybind_rows = v_flex();
        for (idx, action) in KeybindAction::ALL.into_iter().enumerate() {
            let is_recording = recording_action == Some(action);
            let shortcut_label: SharedString = if is_recording {
                "Press keys…".into()
            } else {
                ws.keybinds.display_shortcut(action).into()
            };
            let ws_rec = self.workspace.clone();

            keybind_rows = keybind_rows.child(
                h_flex()
                    .w_full()
                    .py(px(7.))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme.hairline)
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(theme.radius_sm)
                                    .bg(theme.surface_secondary)
                                    .text_size(px(10.))
                                    .text_color(theme.text_tertiary)
                                    .child(action.category()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_primary)
                                    .child(action.label()),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("kb-bind-{idx}")))
                            .debug_selector(move || format!("kb-bind-{idx}"))
                            .h(px(24.))
                            .px(px(9.))
                            .rounded(theme.radius_sm)
                            .bg(if is_recording {
                                theme.accent_soft
                            } else {
                                theme.surface_secondary
                            })
                            .border_1()
                            .border_color(if is_recording {
                                theme.accent
                            } else {
                                theme.border
                            })
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_recording {
                                theme.accent
                            } else {
                                theme.text_primary
                            })
                            .hover(|s| s.bg(theme.nav_hover))
                            .on_click(move |_, _, cx| {
                                ws_rec.update(cx, |w, cx| w.start_recording_keybind(action, cx));
                            })
                            .child(shortcut_label),
                    ),
            );
        }

        let info_row = |label: &'static str, value: String| {
            h_flex()
                .w_full()
                .py(px(8.))
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(theme.hairline)
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_secondary)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_primary)
                        .child(SharedString::from(value)),
                )
        };

        let smtp_summary = match &config.smtp {
            Some(s) => format!("{}:{} ({:?})", s.host, s.port, s.encryption),
            None => "Not configured".into(),
        };
        let oauth_summary = match &config.oauth {
            Some(o) if o.is_configured() => {
                let short_id = if o.client_id.len() > 28 {
                    format!("{}…", &o.client_id[..28])
                } else {
                    o.client_id.clone()
                };
                format!("{} OAuth ({short_id})", o.provider.display_name())
            }
            Some(_) => "Not configured — sign in with Google, Microsoft 365, or configure IMAP/SMTP below".into(),
            None => "IMAP / SMTP Password (OS keyring)".into(),
        };

        v_flex()
            .id("settings-view")
            .track_scroll(&self.scroll_handle)
            .flex_1()
            .h_full()
            .bg(theme.background)
            .overflow_y_scroll()
            .px(px(32.))
            .py(px(24.))
            .gap(px(24.))
            // Header
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Settings"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_tertiary)
                                    .child("Appearance, JSON themes, keybinds, and mail server configuration."),
                            ),
                    )
                    .child(
                        h_flex()
                            .id("settings-back-btn")
                            .debug_selector(|| "settings-back-btn".into())
                            .h(px(30.))
                            .px(px(12.))
                            .gap(px(6.))
                            .rounded(theme.radius_md)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(12.))
                            .text_color(theme.text_primary)
                            .hover(|s| s.bg(theme.nav_hover))
                            .on_click(move |_, _, cx| {
                                ws_back.update(cx, |w, cx| w.set_route(ActiveRoute::Mail, cx));
                            })
                            .child(icon(IconName::ArrowLeft, px(13.), theme.text_primary))
                            .child("Back to Mail"),
                    ),
            )
            .when_some(settings_notice, |this, notice| {
                this.child(
                    div()
                        .max_w(px(700.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(theme.radius_md)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.accent)
                        .text_size(px(12.))
                        .text_color(theme.text_primary)
                        .child(SharedString::from(notice)),
                )
            })
            // Appearance / Themes section
            .child(
                v_flex()
                    .gap(px(10.))
                    .child(
                        h_flex()
                            .w_full()
                            .max_w(px(880.))
                            .items_center()
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .items_center()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_tertiary)
                                    .child(icon(IconName::Palette, px(13.), theme.text_tertiary))
                                    .child("APPEARANCE · THEMES"),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(
                                        small_btn("settings-edit-themes", "Edit themes.json")
                                            .on_click(move |_, _, cx| {
                                                ws_edit_themes
                                                    .update(cx, |w, cx| w.open_themes_file(cx));
                                            }),
                                    )
                                    .child(
                                        small_btn("settings-reload-themes", "Reload Themes")
                                            .on_click(move |_, _, cx| {
                                                ws_reload_themes
                                                    .update(cx, |w, cx| w.reload_themes(cx));
                                            }),
                                    ),
                            ),
                    )
                    .child(theme_cards)
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_tertiary)
                            .child(SharedString::from(format!("Custom themes file: {themes_path}"))),
                    ),
            )
            // Keybinds section
            .child(
                v_flex()
                    .gap(px(10.))
                    .max_w(px(700.))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .items_center()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_tertiary)
                                    .child(icon(IconName::Keyboard, px(13.), theme.text_tertiary))
                                    .child("KEYBINDS"),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(
                                        small_btn("settings-edit-kb", "Edit keybinds.json")
                                            .on_click(move |_, _, cx| {
                                                ws_edit_kb
                                                    .update(cx, |w, cx| w.open_keybinds_file(cx));
                                            }),
                                    )
                                    .child(
                                        small_btn("settings-reload-kb", "Reload").on_click(
                                            move |_, _, cx| {
                                                ws_reload_kb
                                                    .update(cx, |w, cx| w.reload_keybinds(cx));
                                            },
                                        ),
                                    )
                                    .child(
                                        small_btn("settings-reset-kb", "Reset Defaults").on_click(
                                            move |_, _, cx| {
                                                ws_reset_kb
                                                    .update(cx, |w, cx| w.reset_keybinds(cx));
                                            },
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .p(px(16.))
                            .rounded(theme.radius_lg)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(keybind_rows)
                            .child(
                                div()
                                    .pt(px(10.))
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .child(SharedString::from(format!(
                                        "Click any shortcut to rebind, or edit {keybinds_path}"
                                    ))),
                            ),
                    ),
            )
            // Gmail Parity Preferences section
            .child({
                let ws_read = self.workspace.read(cx);
                let cur_layout = ws_read.inbox_layout;
                let cur_density = ws_read.display_density;
                let cur_pane = ws_read.reading_pane_mode;
                let conv_view = ws_read.conversation_view;
                let block_imgs = ws_read.block_external_images;
                let undo_secs = ws_read.undo_send_secs;
                let vac_enabled = ws_read.vacation.enabled;
                let vac_copy = ws_read.vacation.clone();

                let mut layout_row = h_flex().gap(px(6.)).flex_wrap();
                for layout in InboxLayout::ALL {
                    let active = cur_layout == layout;
                    let ws_l = self.workspace.clone();
                    layout_row = layout_row.child(
                        div()
                            .id(("pref-layout", layout as usize))
                            .debug_selector(move || format!("pref-layout-{}", layout as usize))
                            .px(px(9.))
                            .py(px(4.))
                            .rounded(theme.radius_sm)
                            .bg(if active { theme.accent_soft } else { theme.surface_secondary })
                            .border_1()
                            .border_color(if active { theme.accent } else { theme.border })
                            .text_size(px(11.))
                            .text_color(if active { theme.accent } else { theme.text_secondary })
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                ws_l.update(cx, |w, cx| w.set_inbox_layout(layout, cx));
                            })
                            .child(layout.label()),
                    );
                }

                let mut density_row = h_flex().gap(px(6.));
                for d in DisplayDensity::ALL {
                    let active = cur_density == d;
                    let ws_d = self.workspace.clone();
                    density_row = density_row.child(
                        div()
                            .id(("pref-density", d as usize))
                            .debug_selector(move || format!("pref-density-{}", d as usize))
                            .px(px(9.))
                            .py(px(4.))
                            .rounded(theme.radius_sm)
                            .bg(if active { theme.accent_soft } else { theme.surface_secondary })
                            .border_1()
                            .border_color(if active { theme.accent } else { theme.border })
                            .text_size(px(11.))
                            .text_color(if active { theme.accent } else { theme.text_secondary })
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                ws_d.update(cx, |w, cx| w.set_display_density(d, cx));
                            })
                            .child(d.label()),
                    );
                }

                let mut pane_row = h_flex().gap(px(6.));
                for p in ReadingPaneMode::ALL {
                    let active = cur_pane == p;
                    let ws_p = self.workspace.clone();
                    pane_row = pane_row.child(
                        div()
                            .id(("pref-pane", p as usize))
                            .debug_selector(move || format!("pref-pane-{}", p as usize))
                            .px(px(9.))
                            .py(px(4.))
                            .rounded(theme.radius_sm)
                            .bg(if active { theme.accent_soft } else { theme.surface_secondary })
                            .border_1()
                            .border_color(if active { theme.accent } else { theme.border })
                            .text_size(px(11.))
                            .text_color(if active { theme.accent } else { theme.text_secondary })
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                ws_p.update(cx, |w, cx| w.set_reading_pane_mode(p, cx));
                            })
                            .child(p.label()),
                    );
                }

                let mut undo_row = h_flex().gap(px(6.));
                for secs in [5u64, 10, 20, 30] {
                    let active = undo_secs == secs;
                    let ws_u = self.workspace.clone();
                    undo_row = undo_row.child(
                        div()
                            .id(("pref-undo", secs as usize))
                            .debug_selector(move || format!("pref-undo-{secs}"))
                            .px(px(9.))
                            .py(px(4.))
                            .rounded(theme.radius_sm)
                            .bg(if active { theme.accent_soft } else { theme.surface_secondary })
                            .border_1()
                            .border_color(if active { theme.accent } else { theme.border })
                            .text_size(px(11.))
                            .text_color(if active { theme.accent } else { theme.text_secondary })
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                ws_u.update(cx, |w, cx| w.set_undo_send_secs(secs, cx));
                            })
                            .child(format!("{secs}s")),
                    );
                }

                let ws_conv = self.workspace.clone();
                let ws_imgs = self.workspace.clone();
                let ws_vac = self.workspace.clone();

                v_flex()
                    .gap(px(10.))
                    .max_w(px(700.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_tertiary)
                            .child("GMAIL WORKSPACE & PARITY"),
                    )
                    .child(
                        v_flex()
                            .p(px(16.))
                            .gap(px(12.))
                            .rounded(theme.radius_lg)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(v_flex().gap(px(6.)).child(div().text_size(px(12.)).text_color(theme.text_secondary).child("Inbox Layout")).child(layout_row))
                            .child(v_flex().gap(px(6.)).child(div().text_size(px(12.)).text_color(theme.text_secondary).child("Display Density")).child(density_row))
                            .child(v_flex().gap(px(6.)).child(div().text_size(px(12.)).text_color(theme.text_secondary).child("Reading Pane")).child(pane_row))
                            .child(v_flex().gap(px(6.)).child(div().text_size(px(12.)).text_color(theme.text_secondary).child("Undo Send Delay")).child(undo_row))
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .flex_wrap()
                                    .child(
                                        small_btn("pref-conv-view", if conv_view { "Conversation View: On" } else { "Conversation View: Off" })
                                            .on_click(move |_, _, cx| {
                                                ws_conv.update(cx, |w, cx| w.set_conversation_view(!conv_view, cx));
                                            }),
                                    )
                                    .child(
                                        small_btn("pref-block-imgs", if block_imgs { "External Images: Ask First" } else { "External Images: Always Show" })
                                            .on_click(move |_, _, cx| {
                                                ws_imgs.update(cx, |w, cx| w.set_block_external_images(!block_imgs, cx));
                                            }),
                                    )
                                    .child(
                                        small_btn("pref-vacation", if vac_enabled { "Vacation Responder: On" } else { "Vacation Responder: Off" })
                                            .on_click(move |_, _, cx| {
                                                let mut next = vac_copy.clone();
                                                next.enabled = !vac_enabled;
                                                if next.subject.is_empty() {
                                                    next.subject = "Out of Office".into();
                                                }
                                                ws_vac.update(cx, |w, cx| w.update_vacation(next, cx));
                                            }),
                                    ),
                            )
                            // Signature editor
                            .child({
                                let sig_input = self.sig_input.clone();
                                let ws_sig = self.workspace.clone();
                                v_flex()
                                    .gap(px(6.))
                                    .pt(px(6.))
                                    .border_t_1()
                                    .border_color(theme.hairline)
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .child(div().text_size(px(12.)).text_color(theme.text_secondary).child("Email Signature"))
                                            .child(
                                                div()
                                                    .id("settings-save-signature-btn")
                                                    .debug_selector(|| "settings-save-signature-btn".into())
                                                    .px(px(10.))
                                                    .py(px(3.))
                                                    .rounded(theme.radius_sm)
                                                    .bg(theme.accent)
                                                    .text_size(px(11.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(theme.accent_foreground)
                                                    .cursor_pointer()
                                                    .hover(|s| s.opacity(0.9))
                                                    .on_click(move |_, _, cx| {
                                                        let val = sig_input.read(cx).value().to_string();
                                                        ws_sig.update(cx, |w, cx| w.set_signature(val, cx));
                                                    })
                                                    .child("Save Signature"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(64.))
                                            .p(px(6.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.background)
                                            .border_1()
                                            .border_color(theme.border)
                                            .child(Input::new(&self.sig_input).appearance(false).h_full()),
                                    )
                            })
                            // Vacation responder editor
                            .child({
                                let vac_sub = self.vac_subject_input.clone();
                                let vac_body = self.vac_body_input.clone();
                                let ws_vac_save = self.workspace.clone();
                                v_flex()
                                    .gap(px(6.))
                                    .pt(px(6.))
                                    .border_t_1()
                                    .border_color(theme.hairline)
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .child(div().text_size(px(12.)).text_color(theme.text_secondary).child("Vacation Responder"))
                                            .child(
                                                div()
                                                    .id("settings-save-vacation-btn")
                                                    .debug_selector(|| "settings-save-vacation-btn".into())
                                                    .px(px(10.))
                                                    .py(px(3.))
                                                    .rounded(theme.radius_sm)
                                                    .bg(theme.surface_secondary)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_size(px(11.))
                                                    .text_color(theme.text_primary)
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(theme.nav_selected))
                                                    .on_click(move |_, _, cx| {
                                                        let subject = vac_sub.read(cx).value().to_string();
                                                        let body = vac_body.read(cx).value().to_string();
                                                        ws_vac_save.update(cx, |w, cx| {
                                                            let mut next = w.vacation.clone();
                                                            next.subject = if subject.trim().is_empty() { "Out of Office".into() } else { subject };
                                                            next.body = body;
                                                            w.update_vacation(next, cx);
                                                        });
                                                    })
                                                    .child("Save Responder"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(30.))
                                            .px(px(8.))
                                            .flex()
                                            .items_center()
                                            .rounded(theme.radius_md)
                                            .bg(theme.background)
                                            .border_1()
                                            .border_color(theme.border)
                                            .child(Input::new(&self.vac_subject_input).appearance(false)),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(54.))
                                            .p(px(6.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.background)
                                            .border_1()
                                            .border_color(theme.border)
                                            .child(Input::new(&self.vac_body_input).appearance(false).h_full()),
                                    )
                            })
                            // Custom Labels, Templates & Local Filters
                            .child({
                                let new_lbl = self.new_label_input.clone();
                                let ws_add_lbl = self.workspace.clone();
                                let labels_list: Vec<_> = ws.user_labels.iter().filter(|l| !l.is_system).cloned().collect();
                                let templates_list = ws.templates.clone();
                                let filters_list = ws.local_filters.clone();
                                let mut sec = v_flex()
                                    .gap(px(8.))
                                    .pt(px(6.))
                                    .border_t_1()
                                    .border_color(theme.hairline)
                                    .child(div().text_size(px(12.)).text_color(theme.text_secondary).child("Custom Labels, Templates & Filters"))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .items_center()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .h(px(28.))
                                                    .px(px(8.))
                                                    .flex()
                                                    .items_center()
                                                    .rounded(theme.radius_md)
                                                    .bg(theme.background)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .child(Input::new(&self.new_label_input).appearance(false)),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-add-label-btn")
                                                    .debug_selector(|| "settings-add-label-btn".into())
                                                    .h(px(28.))
                                                    .px(px(10.))
                                                    .flex()
                                                    .items_center()
                                                    .rounded(theme.radius_md)
                                                    .bg(theme.surface_secondary)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_size(px(11.5))
                                                    .text_color(theme.text_primary)
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(theme.nav_selected))
                                                    .on_click(move |_, window, cx| {
                                                        let val = new_lbl.read(cx).value().to_string();
                                                        if !val.trim().is_empty() {
                                                            ws_add_lbl.update(cx, |w, cx| w.create_user_label(&val, cx));
                                                            new_lbl.update(cx, |s, cx| s.set_value("", window, cx));
                                                        }
                                                    })
                                                    .child("Add Label"),
                                            ),
                                    );
                                if !labels_list.is_empty() {
                                    let mut row = h_flex().flex_wrap().gap(px(6.));
                                    for (idx, lbl) in labels_list.into_iter().enumerate() {
                                        let lid = lbl.id.clone();
                                        let ws_del = self.workspace.clone();
                                        row = row.child(
                                            h_flex()
                                                .id(("settings-label-chip", idx))
                                                .gap(px(4.))
                                                .px(px(8.))
                                                .py(px(2.))
                                                .rounded(theme.radius_sm)
                                                .bg(theme.surface_secondary)
                                                .border_1()
                                                .border_color(theme.border)
                                                .text_size(px(11.))
                                                .text_color(theme.text_primary)
                                                .child(SharedString::from(lbl.name))
                                                .child(
                                                    div()
                                                        .id(("settings-del-label", idx))
                                                        .debug_selector(move || format!("settings-del-label-{idx}"))
                                                        .cursor_pointer()
                                                        .text_color(theme.text_tertiary)
                                                        .hover(|s| s.text_color(theme.danger))
                                                        .on_click(move |_, _, cx| {
                                                            ws_del.update(cx, |w, cx| w.delete_user_label(&lid, cx));
                                                        })
                                                        .child("×"),
                                                ),
                                        );
                                    }
                                    sec = sec.child(row);
                                }
                                if !templates_list.is_empty() {
                                    let mut row = h_flex().flex_wrap().gap(px(6.)).items_center().child(
                                        div().text_size(px(11.)).text_color(theme.text_tertiary).child("Templates:"),
                                    );
                                    for (idx, t) in templates_list.into_iter().enumerate() {
                                        let tid = t.id;
                                        let ws_del = self.workspace.clone();
                                        row = row.child(
                                            h_flex()
                                                .id(("settings-tmpl-chip", idx))
                                                .gap(px(4.))
                                                .px(px(7.))
                                                .py(px(2.))
                                                .rounded(theme.radius_sm)
                                                .bg(theme.accent_soft)
                                                .text_size(px(11.))
                                                .text_color(theme.accent)
                                                .child(SharedString::from(t.name))
                                                .child(
                                                    div()
                                                        .id(("settings-del-tmpl", idx))
                                                        .debug_selector(move || format!("settings-del-tmpl-{idx}"))
                                                        .cursor_pointer()
                                                        .on_click(move |_, _, cx| {
                                                            ws_del.update(cx, |w, cx| w.delete_template(tid, cx));
                                                        })
                                                        .child("×"),
                                                ),
                                        );
                                    }
                                    sec = sec.child(row);
                                }
                                if !filters_list.is_empty() {
                                    let mut col = v_flex().gap(px(4.));
                                    for (idx, f) in filters_list.into_iter().enumerate() {
                                        let fid = f.id;
                                        let ws_del = self.workspace.clone();
                                        col = col.child(
                                            h_flex()
                                                .id(("settings-filter-row", idx))
                                                .justify_between()
                                                .px(px(8.))
                                                .py(px(4.))
                                                .rounded(theme.radius_sm)
                                                .bg(theme.background)
                                                .border_1()
                                                .border_color(theme.hairline)
                                                .text_size(px(11.))
                                                .text_color(theme.text_secondary)
                                                .child(SharedString::from(format!("Filter: {}", f.query)))
                                                .child(
                                                    div()
                                                        .id(("settings-del-filter", idx))
                                                        .debug_selector(move || format!("settings-del-filter-{idx}"))
                                                        .cursor_pointer()
                                                        .text_color(theme.danger)
                                                        .on_click(move |_, _, cx| {
                                                            ws_del.update(cx, |w, cx| w.delete_local_filter(fid, cx));
                                                        })
                                                        .child("Delete"),
                                                ),
                                        );
                                    }
                                    sec = sec.child(col);
                                }
                                sec
                            }),
                    )
            })
            // Account & Connection section
            .child(
                v_flex()
                    .gap(px(10.))
                    .max_w(px(700.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_tertiary)
                            .child("ACCOUNT & CONNECTION"),
                    )
                    .child(
                        v_flex()
                            .p(px(16.))
                            .rounded(theme.radius_lg)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(info_row(
                                "Account Name",
                                if config.account.name.trim().is_empty() {
                                    "Not signed in".into()
                                } else {
                                    config.account.name.clone()
                                },
                            ))
                            .child(info_row(
                                "Email Address",
                                if config.account.email.trim().is_empty() {
                                    "—".into()
                                } else {
                                    config.account.email.clone()
                                },
                            ))
                            .child(info_row(
                                "IMAP Server",
                                format!(
                                    "{}:{} ({:?})",
                                    config.imap.host, config.imap.port, config.imap.encryption
                                ),
                            ))
                            .child(info_row("SMTP Server", smtp_summary))
                            .child(info_row("Authentication", oauth_summary))
                            .child(info_row(
                                "Connection Status",
                                if connected {
                                    "Connected".into()
                                } else if oauth_in_progress {
                                    "Signing in…".into()
                                } else if syncing && has_account {
                                    "Connecting…".into()
                                } else if is_demo {
                                    "Preview Mode".into()
                                } else {
                                    "Disconnected".into()
                                },
                            ))
                            .child({
                                let mut row = h_flex()
                                    .flex_wrap()
                                    .pt(px(14.))
                                    .gap(px(8.))
                                    .items_center();

                                if actions.show_import_oauth {
                                    let ws_import = ws_import.clone();
                                    row = row.child(
                                        div()
                                            .id("settings-import-oauth-btn")
                                            .debug_selector(|| "settings-import-oauth-btn".into())
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.accent)
                                            .border_1()
                                            .border_color(theme.accent)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.accent_foreground)
                                            .hover(|s| s.opacity(0.9))
                                            .on_click(move |_, _, cx| {
                                                ws_import.update(cx, |w, cx| {
                                                    w.import_google_oauth_json(cx);
                                                });
                                            })
                                            .child("Import Google OAuth JSON…"),
                                    );
                                }

                                if actions.show_sign_in {
                                    let ws_oauth = ws_oauth.clone();
                                    row = row.child(
                                        div()
                                            .id("settings-oauth-btn")
                                            .debug_selector(|| "settings-oauth-btn".into())
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.accent)
                                            .border_1()
                                            .border_color(theme.accent)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.accent_foreground)
                                            .hover(|s| s.opacity(0.9))
                                            .on_click(move |_, _, cx| {
                                                ws_oauth.update(cx, |w, cx| {
                                                    w.start_google_oauth_signin(cx);
                                                });
                                            })
                                            .child(if oauth_in_progress {
                                                "Signing in…"
                                            } else {
                                                "Sign in with Google"
                                            }),
                                    );
                                }

                                if actions.show_switch_account {
                                    let ws_oauth = ws_oauth.clone();
                                    row = row.child(
                                        div()
                                            .id("settings-switch-account-btn")
                                            .debug_selector(|| "settings-switch-account-btn".into())
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .hover(|s| s.bg(theme.nav_selected))
                                            .on_click(move |_, _, cx| {
                                                ws_oauth.update(cx, |w, cx| {
                                                    w.start_oauth_signin(cx);
                                                });
                                            })
                                            .child(if oauth_in_progress {
                                                "Switching…"
                                            } else {
                                                "Switch Account"
                                            }),
                                    );
                                }

                                if actions.show_reconnect {
                                    let ws_reconnect = ws_reconnect.clone();
                                    row = row.child(
                                        div()
                                            .id("settings-reconnect-btn")
                                            .debug_selector(|| "settings-reconnect-btn".into())
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .text_color(theme.text_primary)
                                            .hover(|s| s.bg(theme.nav_selected))
                                            .on_click(move |_, _, cx| {
                                                ws_reconnect.update(cx, |w, cx| w.reconnect(cx));
                                            })
                                            .child("Reconnect"),
                                    );
                                }

                                if actions.show_change_oauth {
                                    let ws_import = ws_import.clone();
                                    row = row.child(
                                        div()
                                            .id("settings-change-oauth-btn")
                                            .debug_selector(|| "settings-change-oauth-btn".into())
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .text_color(theme.text_secondary)
                                            .hover(|s| {
                                                s.bg(theme.nav_selected)
                                                    .text_color(theme.text_primary)
                                            })
                                            .on_click(move |_, _, cx| {
                                                ws_import.update(cx, |w, cx| {
                                                    w.import_google_oauth_json(cx);
                                                });
                                            })
                                            .child("Change OAuth JSON…"),
                                    );
                                }

                                if actions.show_sign_out {
                                    let ws_signout = ws_signout.clone();
                                    row = row.child(
                                        div()
                                            .id("settings-signout-btn")
                                            .debug_selector(|| "settings-signout-btn".into())
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded(theme.radius_md)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .text_color(theme.danger)
                                            .hover(|s| s.bg(theme.nav_selected))
                                            .on_click(move |_, _, cx| {
                                                ws_signout
                                                    .update(cx, |w, cx| w.sign_out_oauth(cx));
                                            })
                                            .child("Sign Out"),
                                    );
                                }

                                row.child(
                                    div()
                                        .id("settings-toggle-ms-form")
                                        .debug_selector(|| "settings-toggle-ms-form".into())
                                        .h(px(30.))
                                        .px(px(12.))
                                        .rounded(theme.radius_md)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .text_size(px(12.))
                                        .text_color(theme.text_primary)
                                        .hover(|s| s.bg(theme.nav_selected))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.ms_form_open = !this.ms_form_open;
                                            cx.notify();
                                        }))
                                        .child(if self.ms_form_open {
                                            "Hide Microsoft 365"
                                        } else {
                                            "Sign in with Microsoft"
                                        }),
                                )
                                .child(
                                    div()
                                        .id("settings-toggle-imap-form")
                                        .debug_selector(|| "settings-toggle-imap-form".into())
                                        .h(px(30.))
                                        .px(px(12.))
                                        .rounded(theme.radius_md)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .text_size(px(12.))
                                        .text_color(theme.text_primary)
                                        .hover(|s| s.bg(theme.nav_selected))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.imap_form_open = !this.imap_form_open;
                                            cx.notify();
                                        }))
                                        .child(if self.imap_form_open {
                                            "Hide IMAP / SMTP Setup"
                                        } else {
                                            "Configure IMAP / SMTP"
                                        }),
                                )
                                .child(
                                    div()
                                        .id("settings-open-config-btn")
                                        .debug_selector(|| "settings-open-config-btn".into())
                                        .h(px(30.))
                                        .px(px(12.))
                                        .rounded(theme.radius_md)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .text_size(px(12.))
                                        .text_color(theme.text_secondary)
                                        .hover(|s| {
                                            s.bg(theme.nav_selected)
                                                .text_color(theme.text_primary)
                                        })
                                        .on_click(move |_, _, cx| {
                                            ws_open_cfg
                                                .update(cx, |w, cx| w.open_config_file(cx));
                                        })
                                        .child("Open config.toml"),
                                )
                            })
                            .when(self.ms_form_open, |this| {
                                let field_box = |input_el: AnyElement| {
                                    div()
                                        .flex_1()
                                        .min_w(px(160.))
                                        .h(px(30.))
                                        .px(px(8.))
                                        .flex()
                                        .items_center()
                                        .rounded(theme.radius_md)
                                        .bg(theme.background)
                                        .border_1()
                                        .border_color(theme.border)
                                        .child(input_el)
                                };
                                let ms_id = self.ms_client_id_input.clone();
                                let ms_tenant = self.ms_tenant_input.clone();
                                let ms_hint = self.ms_email_hint_input.clone();
                                let ws_ms = self.workspace.clone();
                                this.child(
                                    v_flex()
                                        .id("settings-ms-form")
                                        .mt(px(12.))
                                        .pt(px(12.))
                                        .gap(px(8.))
                                        .border_t_1()
                                        .border_color(theme.hairline)
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child("Microsoft 365 / Outlook OAuth 2.0"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(theme.text_secondary)
                                                .child("Works with Outlook.com and custom-domain Microsoft 365 accounts (e.g. university or work emails). Uses public-client PKCE (no client secret needed) with redirect URI http://localhost."),
                                        )
                                        .child(
                                            h_flex()
                                                .gap(px(8.))
                                                .child(field_box(Input::new(&self.ms_email_hint_input).appearance(false).into_any_element()))
                                                .child(field_box(Input::new(&self.ms_tenant_input).appearance(false).into_any_element())),
                                        )
                                        .child(field_box(Input::new(&self.ms_client_id_input).appearance(false).into_any_element()))
                                        .child(
                                            h_flex()
                                                .justify_end()
                                                .child(
                                                    div()
                                                        .id("settings-ms-signin-btn")
                                                        .debug_selector(|| "settings-ms-signin-btn".into())
                                                        .h(px(30.))
                                                        .px(px(14.))
                                                        .rounded(theme.radius_md)
                                                        .bg(theme.accent)
                                                        .flex()
                                                        .items_center()
                                                        .cursor_pointer()
                                                        .text_size(px(12.))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(theme.accent_foreground)
                                                        .hover(|s| s.opacity(0.9))
                                                        .on_click(move |_, _, cx| {
                                                            let client_id = ms_id.read(cx).value().to_string();
                                                            let tenant_id = ms_tenant.read(cx).value().to_string();
                                                            let email_hint = ms_hint.read(cx).value().to_string();
                                                            ws_ms.update(cx, |w, cx| {
                                                                w.start_microsoft_oauth_signin(
                                                                    client_id,
                                                                    tenant_id,
                                                                    email_hint,
                                                                    cx,
                                                                );
                                                            });
                                                        })
                                                        .child(if oauth_in_progress {
                                                            "Signing in…"
                                                        } else {
                                                            "Continue with Microsoft"
                                                        }),
                                                ),
                                        ),
                                )
                            })
                            .when(self.imap_form_open, |this| {
                                let enc_label = |m: &EncryptionMode| match m {
                                    EncryptionMode::Tls => "TLS",
                                    EncryptionMode::Starttls => "STARTTLS",
                                    EncryptionMode::None => "None",
                                };
                                let next_enc = |m: &EncryptionMode| match m {
                                    EncryptionMode::Tls => EncryptionMode::Starttls,
                                    EncryptionMode::Starttls => EncryptionMode::None,
                                    EncryptionMode::None => EncryptionMode::Tls,
                                };
                                let mut presets_row = h_flex().flex_wrap().gap(px(6.));
                                for (idx, preset) in MailProviderPreset::ALL.iter().copied().enumerate() {
                                    let ih = self.imap_host_input.clone();
                                    let ip = self.imap_port_input.clone();
                                    let sh = self.smtp_host_input.clone();
                                    let sp = self.smtp_port_input.clone();
                                    presets_row = presets_row.child(
                                        div()
                                            .id(("settings-preset", idx))
                                            .debug_selector(move || format!("settings-preset-{idx}"))
                                            .px(px(8.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.surface_secondary)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_size(px(11.))
                                            .text_color(theme.text_primary)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.nav_selected))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let (im_h, im_p, im_e) = preset.imap_defaults();
                                                let (sm_h, sm_p, sm_e) = preset.smtp_defaults();
                                                ih.update(cx, |s, cx| s.set_value(im_h, window, cx));
                                                ip.update(cx, |s, cx| s.set_value(im_p.to_string(), window, cx));
                                                sh.update(cx, |s, cx| s.set_value(sm_h, window, cx));
                                                sp.update(cx, |s, cx| s.set_value(sm_p.to_string(), window, cx));
                                                this.imap_encryption = im_e;
                                                this.smtp_encryption = sm_e;
                                                this.detect_status = None;
                                                cx.notify();
                                            }))
                                            .child(preset.label()),
                                    );
                                }
                                let field_box = |input_el: AnyElement| {
                                    div()
                                        .flex_1()
                                        .min_w(px(160.))
                                        .h(px(30.))
                                        .px(px(8.))
                                        .flex()
                                        .items_center()
                                        .rounded(theme.radius_md)
                                        .bg(theme.background)
                                        .border_1()
                                        .border_color(theme.border)
                                        .child(input_el)
                                };
                                let n_in = self.acct_name_input.clone();
                                let e_in = self.acct_email_input.clone();
                                let l_in = self.acct_login_input.clone();
                                let ih_in = self.imap_host_input.clone();
                                let ip_in = self.imap_port_input.clone();
                                let sh_in = self.smtp_host_input.clone();
                                let sp_in = self.smtp_port_input.clone();
                                let pw_in = self.acct_password_input.clone();
                                let ws_save_acct = self.workspace.clone();
                                let imap_enc_cur = self.imap_encryption.clone();
                                let smtp_enc_cur = self.smtp_encryption.clone();
                                let detect_status = self.detect_status.clone();
                                let detecting_email = self.detecting_email;
                                this.child(
                                    v_flex()
                                        .id("settings-imap-form")
                                        .mt(px(12.))
                                        .pt(px(12.))
                                        .gap(px(8.))
                                        .border_t_1()
                                        .border_color(theme.hairline)
                                        .child(div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(theme.text_secondary).child("Provider Presets"))
                                        .child(presets_row)
                                        .child(
                                            h_flex()
                                                .gap(px(8.))
                                                .child(field_box(Input::new(&self.acct_name_input).appearance(false).into_any_element()))
                                                .child(field_box(Input::new(&self.acct_email_input).appearance(false).into_any_element()))
                                                .child(
                                                    div()
                                                        .id("settings-autodetect-btn")
                                                        .debug_selector(|| "settings-autodetect-btn".into())
                                                        .h(px(30.))
                                                        .px(px(10.))
                                                        .rounded(theme.radius_md)
                                                        .bg(theme.surface_secondary)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .flex()
                                                        .items_center()
                                                        .cursor_pointer()
                                                        .text_size(px(11.5))
                                                        .text_color(theme.text_primary)
                                                        .hover(|s| s.bg(theme.nav_selected))
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            let email = this.acct_email_input.read(cx).value().to_string();
                                                            this.detecting_email = true;
                                                            this.detect_status = Some("Detecting server settings via DNS…".into());
                                                            cx.notify();
                                                            let (tx, rx) = flume::bounded(1);
                                                            let email_for_thread = email.clone();
                                                            std::thread::spawn(move || {
                                                                let rt = tokio::runtime::Builder::new_current_thread()
                                                                    .enable_all()
                                                                    .build();
                                                                let res = match rt {
                                                                    Ok(rt) => rt.block_on(crate::config::detect_email_provider(&email_for_thread)),
                                                                    Err(e) => Err(format!("Runtime error: {e}")),
                                                                };
                                                                let _ = tx.send(res);
                                                            });
                                                            cx.spawn_in(window, async move |view, cx| {
                                                                if let Ok(res) = rx.recv_async().await {
                                                                    let _ = view.update_in(cx, |this, window, cx| {
                                                                        this.detecting_email = false;
                                                                        match res {
                                                                            Ok(detected) => {
                                                                                this.imap_host_input.update(cx, |s, cx| s.set_value(detected.imap_host.clone(), window, cx));
                                                                                this.imap_port_input.update(cx, |s, cx| s.set_value(detected.imap_port.to_string(), window, cx));
                                                                                this.smtp_host_input.update(cx, |s, cx| s.set_value(detected.smtp_host.clone(), window, cx));
                                                                                this.smtp_port_input.update(cx, |s, cx| s.set_value(detected.smtp_port.to_string(), window, cx));
                                                                                this.imap_encryption = detected.imap_encryption;
                                                                                this.smtp_encryption = detected.smtp_encryption;
                                                                                this.detect_status = Some(detected.note);
                                                                                if detected.recommends_oauth == Some(OAuthProvider::Microsoft) {
                                                                                    this.ms_email_hint_input.update(cx, |s, cx| s.set_value(email.trim().to_string(), window, cx));
                                                                                    this.ms_form_open = true;
                                                                                }
                                                                            }
                                                                            Err(err) => {
                                                                                this.detect_status = Some(err);
                                                                            }
                                                                        }
                                                                        cx.notify();
                                                                    });
                                                                }
                                                            })
                                                            .detach();
                                                        }))
                                                        .child(if detecting_email { "Detecting…" } else { "Auto-detect" }),
                                                ),
                                        )
                                        .when_some(detect_status, |el, msg| {
                                            el.child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(theme.info)
                                                    .child(SharedString::from(msg)),
                                            )
                                        })
                                        .child(
                                            h_flex()
                                                .gap(px(8.))
                                                .child(field_box(Input::new(&self.imap_host_input).appearance(false).into_any_element()))
                                                .child(div().w(px(72.)).h(px(30.)).px(px(8.)).flex().items_center().rounded(theme.radius_md).bg(theme.background).border_1().border_color(theme.border).child(Input::new(&self.imap_port_input).appearance(false)))
                                                .child(
                                                    div()
                                                        .id("settings-imap-enc-btn")
                                                        .h(px(30.))
                                                        .px(px(10.))
                                                        .rounded(theme.radius_md)
                                                        .bg(theme.surface_secondary)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .flex()
                                                        .items_center()
                                                        .cursor_pointer()
                                                        .text_size(px(11.))
                                                        .text_color(theme.text_primary)
                                                        .hover(|s| s.bg(theme.nav_selected))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.imap_encryption = next_enc(&this.imap_encryption);
                                                            cx.notify();
                                                        }))
                                                        .child(enc_label(&imap_enc_cur)),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .gap(px(8.))
                                                .child(field_box(Input::new(&self.smtp_host_input).appearance(false).into_any_element()))
                                                .child(div().w(px(72.)).h(px(30.)).px(px(8.)).flex().items_center().rounded(theme.radius_md).bg(theme.background).border_1().border_color(theme.border).child(Input::new(&self.smtp_port_input).appearance(false)))
                                                .child(
                                                    div()
                                                        .id("settings-smtp-enc-btn")
                                                        .h(px(30.))
                                                        .px(px(10.))
                                                        .rounded(theme.radius_md)
                                                        .bg(theme.surface_secondary)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .flex()
                                                        .items_center()
                                                        .cursor_pointer()
                                                        .text_size(px(11.))
                                                        .text_color(theme.text_primary)
                                                        .hover(|s| s.bg(theme.nav_selected))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.smtp_encryption = next_enc(&this.smtp_encryption);
                                                            cx.notify();
                                                        }))
                                                        .child(enc_label(&smtp_enc_cur)),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .gap(px(8.))
                                                .child(field_box(Input::new(&self.acct_login_input).appearance(false).into_any_element()))
                                                .child(field_box(Input::new(&self.acct_password_input).appearance(false).into_any_element())),
                                        )
                                        .child(
                                            h_flex()
                                                .justify_end()
                                                .child(
                                                    div()
                                                        .id("settings-save-imap-btn")
                                                        .debug_selector(|| "settings-save-imap-btn".into())
                                                        .h(px(30.))
                                                        .px(px(14.))
                                                        .rounded(theme.radius_md)
                                                        .bg(theme.accent)
                                                        .flex()
                                                        .items_center()
                                                        .cursor_pointer()
                                                        .text_size(px(12.))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(theme.accent_foreground)
                                                        .hover(|s| s.opacity(0.9))
                                                        .on_click(move |_, _, cx| {
                                                            let name = n_in.read(cx).value().to_string();
                                                            let email = e_in.read(cx).value().to_string();
                                                            let login = l_in.read(cx).value().to_string();
                                                            let imap_host = ih_in.read(cx).value().to_string();
                                                            let imap_port = ip_in.read(cx).value().trim().parse::<u16>().unwrap_or(993);
                                                            let smtp_host = sh_in.read(cx).value().to_string();
                                                            let smtp_port = sp_in.read(cx).value().trim().parse::<u16>().unwrap_or(587);
                                                            let password = pw_in.read(cx).value().to_string();
                                                            let imap_enc = imap_enc_cur.clone();
                                                            let smtp_enc = smtp_enc_cur.clone();
                                                            ws_save_acct.update(cx, |w, cx| {
                                                                w.configure_imap_smtp_account_full(
                                                                    name,
                                                                    email,
                                                                    login,
                                                                    imap_host,
                                                                    imap_port,
                                                                    imap_enc,
                                                                    smtp_host,
                                                                    smtp_port,
                                                                    smtp_enc,
                                                                    password,
                                                                    cx,
                                                                );
                                                            });
                                                        })
                                                        .child("Save & Connect"),
                                                ),
                                        ),
                                )
                            })
                            .when_some(auth_status, |this, status| {
                                let is_err = status.to_lowercase().contains("fail")
                                    || status.to_lowercase().contains("not configured");
                                this.child(
                                    div()
                                        .pt(px(10.))
                                        .text_size(px(12.))
                                        .text_color(if is_err { theme.danger } else { theme.info })
                                        .child(SharedString::from(status)),
                                )
                            })
                            .when_some(last_error, |this, err| {
                                this.child(
                                    div()
                                        .pt(px(6.))
                                        .text_size(px(11.5))
                                        .text_color(theme.danger)
                                        .child(SharedString::from(format!("Last error: {err}"))),
                                )
                            })
                            .child(
                                div()
                                    .pt(px(12.))
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .child(SharedString::from(format!(
                                        "Config file: {config_path}  (or drop client_secret_*.json into this folder)"
                                    ))),
                            ),
                    ),
            )
    }
}

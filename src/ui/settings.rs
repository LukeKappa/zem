use gpui::prelude::*;
use gpui::*;

use crate::config::Config;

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
}

impl SettingsView {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self {
            workspace,
            scroll_handle: ScrollHandle::new(),
        }
    }

    pub fn scroll_to_bottom(&self) {
        self.scroll_handle.set_offset(point(px(0.), px(-2000.)));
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
                format!("{:?} OAuth ({short_id})", o.provider)
            }
            Some(_) => "Not configured — click \"Import Google OAuth JSON…\" below".into(),
            None => "Not configured (using password command)".into(),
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
                                                    w.start_oauth_signin(cx);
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
                                        .id("settings-open-config-btn")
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

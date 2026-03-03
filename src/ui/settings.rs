use gpui::{InteractiveElement, StatefulInteractiveElement, prelude::FluentBuilder, *};

use super::{ZemApp, BG, BG_HOVER, BG_SELECTED, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_MUTED, ACCENT};
use super::state::SettingsMode;

impl ZemApp {
    /// Settings view: menu mode or text mode, with toggle.
    pub fn render_settings(&self, cx: &mut Context<ZemApp>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .bg(rgb(BG))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .px(px(24.0))
                    .pt(px(20.0))
                    .pb(px(12.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child("Zem"))
                            .child(div().text_xs().text_color(rgb(TEXT_MUTED)).child(">"))
                            .child(div().text_sm().font_weight(FontWeight::BOLD).text_color(rgb(TEXT_PRIMARY)).child("Settings")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("settings-mode-menu")
                                    .text_xs()
                                    .cursor(CursorStyle::PointingHand)
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .text_color(if self.state.settings_mode == SettingsMode::Menu { rgb(TEXT_PRIMARY) } else { rgb(TEXT_MUTED) })
                                    .when(self.state.settings_mode == SettingsMode::Menu, |s| s.bg(rgb(BG_SELECTED)))
                                    .hover(|s| s.bg(rgb(BG_HOVER)))
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        this.state.settings_mode = SettingsMode::Menu;
                                        cx.notify();
                                    }))
                                    .child("Menu"),
                            )
                            .child(
                                div()
                                    .id("settings-mode-text")
                                    .text_xs()
                                    .cursor(CursorStyle::PointingHand)
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .text_color(if self.state.settings_mode == SettingsMode::Text { rgb(TEXT_PRIMARY) } else { rgb(TEXT_MUTED) })
                                    .when(self.state.settings_mode == SettingsMode::Text, |s| s.bg(rgb(BG_SELECTED)))
                                    .hover(|s| s.bg(rgb(BG_HOVER)))
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        this.state.settings_mode = SettingsMode::Text;
                                        cx.notify();
                                    }))
                                    .child("JSON"),
                            ),
                    ),
            )
            .child(if self.state.settings_mode == SettingsMode::Menu {
                self.render_settings_menu(cx).into_any_element()
            } else {
                self.render_settings_text(cx).into_any_element()
            })
    }

    fn render_settings_menu(&self, cx: &mut Context<ZemApp>) -> impl IntoElement {
        let config = &self.state.config;

        div()
            .flex_1()
            .id("settings-menu-scroll")
            .overflow_y_scroll()
            .px(px(24.0))
            .py(px(8.0))
            .child(section_header("Account"))
            .child(self.setting_click_row("Account Name", "account.name", &config.account.name, cx))
            .child(self.setting_click_row("Email", "account.email", &config.account.email, cx))
            .child(section_header("IMAP Settings"))
            .child(self.setting_click_row("IMAP Host", "imap.host", &config.imap.host, cx))
            .child(self.setting_click_row("IMAP Port", "imap.port", &config.imap.port.to_string(), cx))
            .child(self.setting_click_row("IMAP Login", "imap.login", &config.imap.login, cx))
            .child(section_header("SMTP Settings"))
            .child(if let Some(smtp) = &config.smtp {
                div()
                    .flex()
                    .flex_col()
                    .child(self.setting_click_row("SMTP Host", "smtp.host", &smtp.host, cx))
                    .child(self.setting_click_row("SMTP Port", "smtp.port", &smtp.port.to_string(), cx))
                    .child(self.setting_click_row("SMTP Login", "smtp.login", &smtp.login, cx))
            } else {
                div().text_xs().text_color(rgb(TEXT_MUTED)).py(px(4.0)).child("(no SMTP)")
            })
            .child(section_header("Folder Aliases"))
            .child(self.setting_click_row("Archive Folder", "alias.archive", config.account.folder_aliases.get("archive").map(|s| s.as_str()).unwrap_or("Archive"), cx))
            .child(self.setting_click_row("Trash Folder", "alias.trash", config.account.folder_aliases.get("trash").map(|s| s.as_str()).unwrap_or("Trash"), cx))
            .child(self.setting_click_row("Sent Folder", "alias.sent", config.account.folder_aliases.get("sent").map(|s| s.as_str()).unwrap_or("Sent"), cx))
            .child(
                div()
                    .mt(px(24.0))
                    .child(
                        div()
                            .id("save-settings-btn")
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .bg(rgb(ACCENT))
                            .px(px(16.0))
                            .py(px(6.0))
                            .rounded(px(4.0))
                            .cursor(CursorStyle::PointingHand)
                            .hover(|s| s.opacity(0.8))
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.state.save_config();
                                cx.notify();
                            }))
                            .child("Save to config.toml"),
                    ),
            )
    }

    fn setting_click_row(&self, label: &str, key: &'static str, value: &str, cx: &mut Context<ZemApp>) -> Div {
        let is_editing = self.state.editing_field.as_deref() == Some(key);
        let display_value = if is_editing {
            format!("{}|", self.state.edit_buffer)
        } else {
            value.to_string()
        };

        div()
            .flex()
            .flex_row()
            .items_center()
            .py(px(6.0))
            .child(div().w(px(140.0)).text_xs().text_color(rgb(TEXT_SECONDARY)).child(label.to_string()))
            .child(
                div()
                    .id(key)
                    .flex_1()
                    .text_xs()
                    .text_color(if is_editing { rgb(ACCENT) } else { rgb(TEXT_PRIMARY) })
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .bg(rgb(super::BG_HOVER))
                    .border(px(1.0))
                    .border_color(if is_editing { rgb(ACCENT) } else { rgba(0x00000000).into() })
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener({
                        let key_str = key.to_string();
                        let val_str = value.to_string();
                        move |this, _, _window, cx| {
                            this.state.editing_field = Some(key_str.clone());
                            this.state.edit_buffer = val_str.clone();
                            cx.notify();
                        }
                    }))
                    .child(display_value),
            )
    }

    fn render_settings_text(&self, cx: &mut Context<ZemApp>) -> impl IntoElement {
        let toml_content = toml::to_string_pretty(&self.state.config).unwrap_or_default();
        div()
            .flex_1()
            .flex()
            .flex_col()
            .id("settings-text-scroll")
            .overflow_y_scroll()
            .px(px(24.0))
            .py(px(8.0))
            .child(
                div()
                    .mt(px(8.0))
                    .mb(px(16.0))
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED))
                            .child("Raw config.toml view"),
                    )
                    .child(
                        div()
                            .id("open-config-btn")
                            .text_xs()
                            .text_color(rgb(TEXT_PRIMARY))
                            .bg(rgb(ACCENT))
                            .px(px(12.0))
                            .py(px(4.0))
                            .rounded(px(4.0))
                            .cursor(CursorStyle::PointingHand)
                            .hover(|s| s.opacity(0.8))
                            .on_click(|_, _, _| {
                                let path = crate::config::Config::path();
                                let _ = open::that(path);
                            })
                            .child("Open in Editor"),
                    ),
            )
            .child({
                let mut content = div().flex().flex_col();
                for (i, line) in toml_content.lines().enumerate() {
                    content = content.child(
                        div()
                            .flex()
                            .flex_row()
                            .child(
                                div()
                                    .w(px(30.0))
                                    .text_xs()
                                    .text_color(rgb(TEXT_MUTED))
                                    .child(format!("{}", i + 1)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .line_height(rems(1.8))
                                    .child(line.to_string()),
                            ),
                    );
                }
                content
            })
    }
}

fn section_header(title: &str) -> Div {
    div().mt(px(16.0)).mb(px(8.0)).text_xs().font_weight(FontWeight::BOLD).text_color(rgb(ACCENT)).child(title.to_string())
}

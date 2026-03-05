use gpui::prelude::*;
use gpui::*;
use crate::ui::workspace::Workspace;
use super::{theme::Theme, h_flex, v_flex};

/// The Zem title bar, mimicking Zed's title bar layout.
pub struct TitleBar {
    workspace: Model<Workspace>,
    theme: Theme,
    menu_open: bool,
    account_email: SharedString,
    current_folder: SharedString,
}

impl TitleBar {
    pub fn new(workspace: Model<Workspace>, theme: Theme) -> Self {
        Self {
            theme,
            menu_open: false,
            account_email: "you@example.com".into(),
            current_folder: "Inbox".into(),
        }
    }

    #[allow(dead_code)]
    pub fn set_current_folder(&mut self, folder: SharedString) {
        self.current_folder = folder;
    }

    #[allow(dead_code)]
    pub fn set_account_email(&mut self, email: SharedString) {
        self.account_email = email;
    }
}

impl Render for TitleBar {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();

        div()
            .id("titlebar")
            .relative()
            .w_full()
            .h(px(35.))
            .bg(theme.bg_titlebar)
            .border_b_1()
            .border_color(theme.border)
            .on_mouse_down(MouseButton::Left, |_, window, _cx| {
                window.start_window_move();
            })
            .child(
                h_flex()
                    .size_full()
                    .items_center()
                    .px(px(8.))
                    // Left: Hamburger/menu button + Zem branding
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            // Hamburger menu button (3 lines)
                            .child(
                                div()
                                    .id("hamburger-btn")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(36.))
                                    .h(px(28.))
                                    .rounded(px(4.))
                                    .cursor_pointer()
                                    .hover(|s: StyleRefinement| s.bg(theme.bg_hover))
                                    .on_click({
                                        let this = _cx.entity().downgrade();
                                        move |_event, _window, cx| {
                                            if let Some(entity) = this.upgrade() {
                                                entity.update(cx, |titlebar, cx| {
                                                    titlebar.menu_open = !titlebar.menu_open;
                                                    cx.notify();
                                                });
                                            }
                                        }
                                    })
                                    .child(
                                        v_flex()
                                            .gap(px(3.))
                                            .child(div().w(px(14.)).h(px(1.5)).bg(theme.fg_primary).rounded(px(1.)))
                                            .child(div().w(px(14.)).h(px(1.5)).bg(theme.fg_primary).rounded(px(1.)))
                                            .child(div().w(px(14.)).h(px(1.5)).bg(theme.fg_primary).rounded(px(1.))),
                                    ),
                            )
                            // Zem branding
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme.accent)
                                    .font_weight(FontWeight::BOLD)
                                    .child("Zem"),
                            ),
                    )
                    // Center: Account and folder info
                    .child(
                        h_flex()
                            .flex_1()
                            .justify_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.fg_muted)
                                    .child(self.account_email.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.fg_muted)
                                    .child("—"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.fg_primary)
                                    .child(self.current_folder.clone()),
                            ),
                    )
                    // Right: Connection status
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .pr(px(12.))
                            .items_center()
                            .child(
                                div()
                                    .w(px(7.))
                                    .h(px(7.))
                                    .rounded_full()
                                    .bg(theme.accent_green),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.fg_muted)
                                    .child("Connected"),
                            ),
                    ),
            )
            // Dropdown menu (when open)
            .when(self.menu_open, |this: Stateful<Div>| {
                let t = self.theme.clone();
                this.child(
                    v_flex()
                        .absolute()
                        .top(px(35.))
                        .left(px(8.))
                        .w(px(200.))
                        .bg(t.bg_overlay)
                        .border_1()
                        .border_color(t.border_light)
                        .rounded(px(6.))
                        .shadow_lg()
                        .py(px(4.))
                        .child(menu_item("Settings", "Ctrl+,", &t))
                        .child(menu_item("Account", "", &t))
                        .child(menu_divider(&t))
                        .child(menu_item("Theme: Dark", "Ctrl+K T", &t))
                        .child(menu_divider(&t))
                        .child(menu_item("New Email", "Ctrl+N", &t))
                        .child(menu_item("Refresh", "Ctrl+R", &t))
                        .child(menu_divider(&t))
                        .child(menu_item("About Zem", "", &t)),
                )
            })
    }
}

fn menu_item(label: &str, shortcut: &str, theme: &Theme) -> Stateful<Div> {
    let label_str: SharedString = label.to_string().into();
    let shortcut_str: SharedString = shortcut.to_string().into();
    let has_shortcut = !shortcut.is_empty();

    h_flex()
        .id(SharedString::from(format!("menu-{}", label)))
        .px(px(12.))
        .py(px(6.))
        .w_full()
        .justify_between()
        .cursor_pointer()
        .hover(|s: StyleRefinement| s.bg(theme.bg_hover))
        .rounded(px(3.))
        .child(
            div()
                .text_size(px(12.5))
                .text_color(theme.fg_primary)
                .child(label_str),
        )
        .when(has_shortcut, |this: Stateful<Div>| {
            this.child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.fg_muted)
                    .child(shortcut_str),
            )
        })
}

fn menu_divider(theme: &Theme) -> Div {
    div()
        .w_full()
        .h(px(1.))
        .my(px(4.))
        .bg(theme.border_light)
}

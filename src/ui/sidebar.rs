use gpui::prelude::*;
use gpui::*;
use crate::ui::workspace::Workspace;
use super::{theme::Theme, h_flex, v_flex};

/// Represents a mailbox folder in the sidebar.
#[derive(Clone, Debug)]
pub struct Folder {
    pub name: SharedString,
    pub icon: SharedString,
    pub unread_count: usize,
}

/// The sidebar panel mimicking Zed's Project Panel.
pub struct Sidebar {
    workspace: Model<Workspace>,
    theme: Theme,
    folders: Vec<Folder>,
    selected_index: usize,
}

impl Sidebar {
    pub fn new(workspace: Model<Workspace>, theme: Theme) -> Self {
        let folders = vec![
            Folder { name: "Inbox".into(), icon: "📥".into(), unread_count: 12 },
            Folder { name: "Starred".into(), icon: "⭐".into(), unread_count: 3 },
            Folder { name: "Sent".into(), icon: "📤".into(), unread_count: 0 },
            Folder { name: "Drafts".into(), icon: "📝".into(), unread_count: 1 },
            Folder { name: "Archive".into(), icon: "📦".into(), unread_count: 0 },
            Folder { name: "Spam".into(), icon: "🚫".into(), unread_count: 24 },
            Folder { name: "Trash".into(), icon: "🗑️".into(), unread_count: 0 },
        ];

        Self {
            theme,
            folders,
            selected_index: 0,
        }
    }

    #[allow(dead_code)]
    pub fn selected_folder(&self) -> &Folder {
        &self.folders[self.selected_index]
    }

    fn render_folder_item(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let folder = &self.folders[index];
        let is_selected = index == self.selected_index;
        let name = folder.name.clone();
        let icon = folder.icon.clone();
        let unread = folder.unread_count;
        let theme = self.theme.clone();

        let item = h_flex()
            .id(SharedString::from(format!("folder-{}", index)))
            .w_full()
            .px(px(12.))
            .py(px(5.))
            .mx(px(4.))
            .gap(px(8.))
            .items_center()
            .rounded(px(4.))
            .cursor_pointer()
            .on_click({
                let this = cx.entity().downgrade();
                move |_event, _window, cx| {
                    if let Some(entity) = this.upgrade() {
                        entity.update(cx, |sidebar, cx| {
                            sidebar.selected_index = index;
                            cx.notify();
                        });
                    }
                }
            });

        let item = if is_selected {
            item.bg(theme.bg_active)
        } else {
            item.hover(|s: StyleRefinement| s.bg(theme.bg_hover))
        };

        let text_color = if is_selected { theme.fg_primary } else { theme.fg_muted };

        let item = item
            .child(div().text_size(px(13.)).w(px(18.)).flex_shrink_0().child(icon))
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.5))
                    .text_color(text_color)
                    .child(name),
            );

        if unread > 0 {
            let badge_bg = if is_selected { theme.accent } else { theme.bg_hover };
            let badge_fg = if is_selected { theme.bg_primary } else { theme.fg_muted };
            item.child(
                div()
                    .px(px(6.))
                    .py(px(1.))
                    .rounded(px(8.))
                    .bg(badge_bg)
                    .text_size(px(10.))
                    .text_color(badge_fg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SharedString::from(unread.to_string())),
            )
        } else {
            item
        }
    }

    fn render_label_item(&self, color: Hsla, label: &str) -> Div {
        h_flex()
            .px(px(12.))
            .py(px(5.))
            .mx(px(4.))
            .gap(px(8.))
            .items_center()
            .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(color).flex_shrink_0())
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(self.theme.fg_muted)
                    .child(SharedString::from(label.to_string())),
            )
    }
}

impl Render for Sidebar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let folder_count = self.folders.len();
        let theme = self.theme.clone();

        let mut sidebar = v_flex()
            .id("sidebar")
            .w(px(240.))
            .h_full()
            .flex_shrink_0()
            .bg(theme.bg_secondary)
            .border_r_1()
            .border_color(theme.border)
            // Account section at top
            .child(
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme.fg_primary)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("you@example.com"),
                    ),
            )
            // Mailboxes header
            .child(
                div()
                    .px(px(16.))
                    .py(px(8.))
                    .text_size(px(10.5))
                    .text_color(theme.fg_muted)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("MAILBOXES"),
            );

        // Folder items
        for i in 0..folder_count {
            sidebar = sidebar.child(self.render_folder_item(i, cx));
        }

        // Labels section
        sidebar = sidebar
            .child(
                div()
                    .mt(px(16.))
                    .px(px(16.))
                    .py(px(8.))
                    .text_size(px(10.5))
                    .text_color(theme.fg_muted)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("LABELS"),
            )
            .child(self.render_label_item(theme.accent_red, "Important"))
            .child(self.render_label_item(theme.accent_green, "Personal"))
            .child(self.render_label_item(theme.accent_purple, "Work"));

        sidebar
    }
}

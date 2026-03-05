use gpui::prelude::*;
use gpui::*;
use crate::ui::workspace::Workspace;
use super::{theme::Theme, h_flex, v_flex};

/// A command entry in the palette.
#[derive(Clone, Debug)]
struct Command {
    name: SharedString,
    shortcut: SharedString,
    category: SharedString,
}

/// The command palette — Zed's central UI element.
pub struct CommandPalette {
    workspace: Model<Workspace>,
    theme: Theme,
    visible: bool,
    query: String,
    commands: Vec<Command>,
    filtered_commands: Vec<Command>,
    selected_index: usize,
}

impl CommandPalette {
    pub fn new(workspace: Model<Workspace>, theme: Theme) -> Self {
        let commands = vec![
            Command { name: "New Email".into(), shortcut: "Ctrl+N".into(), category: "Email".into() },
            Command { name: "Reply".into(), shortcut: "Ctrl+R".into(), category: "Email".into() },
            Command { name: "Reply All".into(), shortcut: "Ctrl+Shift+R".into(), category: "Email".into() },
            Command { name: "Forward".into(), shortcut: "Ctrl+F".into(), category: "Email".into() },
            Command { name: "Delete Email".into(), shortcut: "Del".into(), category: "Email".into() },
            Command { name: "Archive Email".into(), shortcut: "E".into(), category: "Email".into() },
            Command { name: "Mark as Read".into(), shortcut: "Ctrl+Shift+U".into(), category: "Email".into() },
            Command { name: "Mark as Unread".into(), shortcut: "Ctrl+U".into(), category: "Email".into() },
            Command { name: "Star Email".into(), shortcut: "S".into(), category: "Email".into() },
            Command { name: "Refresh Inbox".into(), shortcut: "F5".into(), category: "Navigation".into() },
            Command { name: "Go to Inbox".into(), shortcut: "Ctrl+1".into(), category: "Navigation".into() },
            Command { name: "Go to Sent".into(), shortcut: "Ctrl+2".into(), category: "Navigation".into() },
            Command { name: "Go to Drafts".into(), shortcut: "Ctrl+3".into(), category: "Navigation".into() },
            Command { name: "Go to Trash".into(), shortcut: "Ctrl+4".into(), category: "Navigation".into() },
            Command { name: "Toggle Sidebar".into(), shortcut: "Ctrl+B".into(), category: "View".into() },
            Command { name: "Toggle Reading Pane".into(), shortcut: "Ctrl+\\".into(), category: "View".into() },
            Command { name: "Open Settings".into(), shortcut: "Ctrl+,".into(), category: "Settings".into() },
            Command { name: "Change Theme".into(), shortcut: "Ctrl+K T".into(), category: "Settings".into() },
            Command { name: "Account Settings".into(), shortcut: "".into(), category: "Settings".into() },
            Command { name: "Search Emails".into(), shortcut: "Ctrl+Shift+F".into(), category: "Search".into() },
        ];

        let filtered = commands.clone();
        Self {
            theme,
            visible: false,
            query: String::new(),
            filtered_commands: filtered,
            commands,
            selected_index: 0,
        }
    }

    #[allow(dead_code)]
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
        if self.visible {
            self.query.clear();
            self.filtered_commands = self.commands.clone();
            self.selected_index = 0;
        }
    }

    #[allow(dead_code)]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    fn render_command_row(&self, cmd: &Command, index: usize) -> Stateful<Div> {
        let is_selected = index == self.selected_index;
        let theme = self.theme.clone();
        let name = cmd.name.clone();
        let shortcut = cmd.shortcut.clone();
        let category = cmd.category.clone();
        let has_shortcut = !shortcut.is_empty();

        let bg = if is_selected { theme.accent } else { transparent_black() };
        let text_fg = if is_selected { theme.bg_primary } else { theme.fg_primary };
        let badge_bg = if is_selected { theme.bg_primary } else { theme.bg_hover };
        let badge_fg = if is_selected { theme.accent } else { theme.fg_muted };

        let row = h_flex()
            .id(SharedString::from(format!("cmd-{}", index)))
            .w_full()
            .px(px(12.))
            .py(px(6.))
            .justify_between()
            .items_center()
            .cursor_pointer()
            .rounded(px(4.))
            .bg(bg);

        let row = if !is_selected {
            row.hover(|s: StyleRefinement| s.bg(theme.bg_hover))
        } else {
            row
        };

        let row = row.child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    div()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(3.))
                        .bg(badge_bg)
                        .text_size(px(9.5))
                        .text_color(badge_fg)
                        .child(category),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(text_fg)
                        .child(name),
                ),
        );

        if has_shortcut {
            row.child(
                div()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(3.))
                    .bg(badge_bg)
                    .text_size(px(10.5))
                    .text_color(badge_fg)
                    .child(shortcut),
            )
        } else {
            row
        }
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if !self.visible {
            return div().id("cmd-palette-hidden").into_any_element();
        }

        let commands: Vec<_> = self.filtered_commands.clone();
        let theme = self.theme.clone();
        let query_display = if self.query.is_empty() {
            "Type a command...".to_string()
        } else {
            self.query.clone()
        };
        let query_color = if self.query.is_empty() { theme.fg_disabled } else { theme.fg_primary };
        let cmd_count = commands.len();

        let mut results = v_flex()
            .id("command-results")
            .flex_1()
            .overflow_y_scroll()
            .py(px(4.))
            .px(px(4.));

        for (i, cmd) in commands.iter().enumerate() {
            results = results.child(self.render_command_row(cmd, i));
        }

        div()
            .id("cmd-palette-overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_start()
            .justify_center()
            .pt(px(80.))
            .bg(hsla(0., 0., 0., 0.4))
            .child(
                v_flex()
                    .w(px(500.))
                    .max_h(px(400.))
                    .bg(theme.bg_overlay)
                    .border_1()
                    .border_color(theme.border_light)
                    .rounded(px(8.))
                    .shadow_lg()
                    .overflow_hidden()
                    // Search input area
                    .child(
                        h_flex()
                            .w_full()
                            .px(px(12.))
                            .py(px(10.))
                            .border_b_1()
                            .border_color(theme.border)
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(theme.fg_muted)
                                    .child(">"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(13.))
                                    .text_color(query_color)
                                    .child(SharedString::from(query_display)),
                            ),
                    )
                    // Results
                    .child(results)
                    // Footer
                    .child(
                        h_flex()
                            .w_full()
                            .px(px(12.))
                            .py(px(6.))
                            .border_t_1()
                            .border_color(theme.border)
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(theme.fg_disabled)
                                    .child("↑↓ Navigate  ↵ Select  Esc Close"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(theme.fg_disabled)
                                    .child(SharedString::from(format!("{} commands", cmd_count))),
                            ),
                    ),
            )
            .into_any_element()
    }
}

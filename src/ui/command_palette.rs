use gpui::prelude::*;
use gpui::*;

use super::theme::ThemePreset;
use super::workspace::{ActiveRoute, MailFilter, Workspace};
use super::{h_flex, v_flex};

#[derive(Clone, Copy, Debug)]
pub enum PaletteAction {
    Compose,
    Reply,
    Archive,
    Delete,
    Sync,
    ToggleSidebar,
    ShowUnread,
    ShowAll,
    GoMail,
    GoStarred,
    OpenSettings,
    CycleTheme,
    ThemePreset(ThemePreset),
}

#[derive(Clone, Debug)]
pub struct PaletteCommand {
    pub label: &'static str,
    pub category: &'static str,
    pub shortcut: &'static str,
    pub action: PaletteAction,
}

pub fn all_commands() -> Vec<PaletteCommand> {
    vec![
        PaletteCommand {
            label: "New Message",
            category: "Mail",
            shortcut: "Ctrl+N",
            action: PaletteAction::Compose,
        },
        PaletteCommand {
            label: "Reply to Selected",
            category: "Mail",
            shortcut: "",
            action: PaletteAction::Reply,
        },
        PaletteCommand {
            label: "Archive Selected",
            category: "Mail",
            shortcut: "",
            action: PaletteAction::Archive,
        },
        PaletteCommand {
            label: "Delete Selected",
            category: "Mail",
            shortcut: "",
            action: PaletteAction::Delete,
        },
        PaletteCommand {
            label: "Sync Now",
            category: "Sync",
            shortcut: "Ctrl+R",
            action: PaletteAction::Sync,
        },
        PaletteCommand {
            label: "Toggle Sidebar",
            category: "View",
            shortcut: "Ctrl+B",
            action: PaletteAction::ToggleSidebar,
        },
        PaletteCommand {
            label: "Filter: Unread Only",
            category: "View",
            shortcut: "",
            action: PaletteAction::ShowUnread,
        },
        PaletteCommand {
            label: "Filter: Show All Messages",
            category: "View",
            shortcut: "",
            action: PaletteAction::ShowAll,
        },
        PaletteCommand {
            label: "Go to Inbox",
            category: "Navigate",
            shortcut: "",
            action: PaletteAction::GoMail,
        },
        PaletteCommand {
            label: "Go to Starred",
            category: "Navigate",
            shortcut: "",
            action: PaletteAction::GoStarred,
        },
        PaletteCommand {
            label: "Open Settings",
            category: "Settings",
            shortcut: "Ctrl+,",
            action: PaletteAction::OpenSettings,
        },
        PaletteCommand {
            label: "Cycle FluxDown Theme",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::CycleTheme,
        },
        PaletteCommand {
            label: "Theme: Graphite",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::ThemePreset(ThemePreset::Graphite),
        },
        PaletteCommand {
            label: "Theme: Default Dark",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::ThemePreset(ThemePreset::DefaultDark),
        },
        PaletteCommand {
            label: "Theme: Default Light",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::ThemePreset(ThemePreset::DefaultLight),
        },
        PaletteCommand {
            label: "Theme: Graphite Light",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::ThemePreset(ThemePreset::GraphiteLight),
        },
        PaletteCommand {
            label: "Theme: Midnight Blue",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::ThemePreset(ThemePreset::MidnightBlue),
        },
        PaletteCommand {
            label: "Theme: Nord",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::ThemePreset(ThemePreset::Nord),
        },
    ]
}

pub fn filtered_commands(query: &str) -> Vec<PaletteCommand> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return all_commands();
    }
    all_commands()
        .into_iter()
        .filter(|c| c.label.to_lowercase().contains(&q) || c.category.to_lowercase().contains(&q))
        .collect()
}

pub fn execute_palette_action(
    action: PaletteAction,
    ws: &mut Workspace,
    cx: &mut Context<Workspace>,
) {
    ws.command_palette_open = false;
    ws.command_palette_query.clear();
    ws.active_input = super::workspace::ActiveInput::None;
    match action {
        PaletteAction::Compose => ws.open_compose(cx),
        PaletteAction::Reply => ws.open_reply(false, cx),
        PaletteAction::Archive => ws.archive_selected(cx),
        PaletteAction::Delete => ws.delete_selected(cx),
        PaletteAction::Sync => ws.force_sync(cx),
        PaletteAction::ToggleSidebar => ws.toggle_sidebar(cx),
        PaletteAction::ShowUnread => ws.set_filter(MailFilter::Unread, cx),
        PaletteAction::ShowAll => ws.set_filter(MailFilter::All, cx),
        PaletteAction::GoMail => ws.set_route(ActiveRoute::Mail, cx),
        PaletteAction::GoStarred => ws.set_route(ActiveRoute::Starred, cx),
        PaletteAction::OpenSettings => ws.set_route(ActiveRoute::Settings, cx),
        PaletteAction::CycleTheme => ws.cycle_theme(cx),
        PaletteAction::ThemePreset(preset) => ws.set_theme(preset, cx),
    }
}

/// FluxDown-styled Command Palette overlay (`Ctrl+K`).
pub struct CommandPalette {
    workspace: Entity<Workspace>,
}

impl CommandPalette {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        if !ws.command_palette_open {
            return div().id("cmd-palette-hidden").into_any_element();
        }

        let theme = ws.theme.clone();
        let query = ws.command_palette_query.clone();
        let commands = filtered_commands(&query);
        let selected_index = ws
            .command_palette_index
            .min(commands.len().saturating_sub(1));
        let count = commands.len();

        let ws_backdrop = self.workspace.clone();

        let query_display: SharedString = if query.is_empty() {
            "Type a command…".into()
        } else {
            format!("{query}|").into()
        };
        let query_color = if query.is_empty() {
            theme.text_tertiary
        } else {
            theme.text_primary
        };

        let mut list = v_flex()
            .id("cmd-palette-list")
            .max_h(px(300.))
            .overflow_y_scroll()
            .p(px(6.))
            .gap(px(2.));

        for (idx, cmd) in commands.into_iter().enumerate() {
            let is_selected = idx == selected_index;
            let action = cmd.action;
            let ws_exec = self.workspace.clone();
            let has_shortcut = !cmd.shortcut.is_empty();

            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("cmd-item-{idx}")))
                    .w_full()
                    .h(px(32.))
                    .px(px(10.))
                    .items_center()
                    .justify_between()
                    .rounded(theme.radius_md)
                    .cursor_pointer()
                    .when(is_selected, |s| s.bg(theme.nav_selected))
                    .when(!is_selected, |s| s.hover(|h| h.bg(theme.nav_hover)))
                    .on_click(move |_, _, cx| {
                        ws_exec.update(cx, |w, cx| execute_palette_action(action, w, cx));
                    })
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(theme.radius_sm)
                                    .bg(if is_selected {
                                        theme.accent_soft
                                    } else {
                                        theme.surface_secondary
                                    })
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if is_selected {
                                        theme.accent
                                    } else {
                                        theme.text_tertiary
                                    })
                                    .child(cmd.category),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_primary)
                                    .child(cmd.label),
                            ),
                    )
                    .when(has_shortcut, |this| {
                        this.child(
                            div()
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(theme.radius_sm)
                                .bg(theme.surface_secondary)
                                .border_1()
                                .border_color(theme.hairline)
                                .text_size(px(10.5))
                                .text_color(theme.text_tertiary)
                                .child(cmd.shortcut),
                        )
                    }),
            );
        }

        div()
            .id("cmd-palette-backdrop")
            .absolute()
            .inset_0()
            .bg(theme.backdrop)
            .flex()
            .items_start()
            .justify_center()
            .pt(px(72.))
            .on_click(move |_, _, cx| {
                ws_backdrop.update(cx, |w, cx| w.toggle_command_palette(cx));
            })
            .child(
                v_flex()
                    .id("cmd-palette-box")
                    .w(px(520.))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_lg)
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    // Search header
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(42.))
                            .px(px(14.))
                            .gap(px(10.))
                            .items_center()
                            .border_b_1()
                            .border_color(theme.hairline)
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme.accent)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("›"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(13.))
                                    .text_color(query_color)
                                    .child(query_display),
                            ),
                    )
                    .child(list)
                    // Footer
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(28.))
                            .px(px(12.))
                            .items_center()
                            .justify_between()
                            .bg(theme.chrome)
                            .border_t_1()
                            .border_color(theme.hairline)
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(theme.text_tertiary)
                                    .child("↑↓ Navigate · ↵ Run · Esc Close"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(theme.text_tertiary)
                                    .child(SharedString::from(format!("{count} commands"))),
                            ),
                    )
                    .with_animation(
                        "cmd-palette-anim",
                        Animation::new(std::time::Duration::from_millis(100))
                            .with_easing(ease_in_out),
                        |el, delta| el.opacity(delta).mt(px(10.0 * (1.0 - delta))),
                    ),
            )
            .into_any_element()
    }
}

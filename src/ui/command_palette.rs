use std::collections::HashSet;

use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};

use crate::backend::types::EnvelopeSummary;

use super::icons::{IconName, icon};
use super::keybinds::KeybindAction;
use super::theme::ThemePreset;
use super::workspace::{
    ActiveInput, ActiveRoute, MailFilter, Workspace, folder_display_name, sender_display_name,
    truncate_ellipsis,
};
use super::{h_flex, v_flex};

#[derive(Clone, Copy, Debug)]
pub enum PaletteAction {
    Compose,
    Reply,
    ReplyAll,
    Forward,
    Archive,
    Delete,
    ToggleRead,
    ToggleStar,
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
            shortcut: "R",
            action: PaletteAction::Reply,
        },
        PaletteCommand {
            label: "Reply All to Selected",
            category: "Mail",
            shortcut: "Shift+R",
            action: PaletteAction::ReplyAll,
        },
        PaletteCommand {
            label: "Forward Selected",
            category: "Mail",
            shortcut: "F",
            action: PaletteAction::Forward,
        },
        PaletteCommand {
            label: "Archive Selected",
            category: "Mail",
            shortcut: "E",
            action: PaletteAction::Archive,
        },
        PaletteCommand {
            label: "Delete Selected",
            category: "Mail",
            shortcut: "Del",
            action: PaletteAction::Delete,
        },
        PaletteCommand {
            label: "Toggle Read / Unread",
            category: "Mail",
            shortcut: "U",
            action: PaletteAction::ToggleRead,
        },
        PaletteCommand {
            label: "Toggle Star",
            category: "Mail",
            shortcut: "S",
            action: PaletteAction::ToggleStar,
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
            label: "Cycle Theme",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::CycleTheme,
        },
        PaletteCommand {
            label: "Theme: Obsidian",
            category: "Theme",
            shortcut: "",
            action: PaletteAction::ThemePreset(ThemePreset::Obsidian),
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
        PaletteAction::ReplyAll => ws.open_reply(true, cx),
        PaletteAction::Forward => ws.open_forward(cx),
        PaletteAction::Archive => ws.archive_selected(cx),
        PaletteAction::Delete => ws.delete_selected(cx),
        PaletteAction::ToggleRead => ws.toggle_read_selected(cx),
        PaletteAction::ToggleStar => {
            if let Some(uid) = ws.selected_email_uid.clone() {
                ws.toggle_star(&uid, cx);
            }
        }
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

#[derive(Clone, Debug)]
pub enum PaletteEntry {
    Email {
        folder: String,
        envelope: EnvelopeSummary,
    },
    SearchMail {
        query: String,
    },
    Command(PaletteCommand),
}

pub fn build_palette_entries(ws: &Workspace) -> Vec<PaletteEntry> {
    let trimmed = ws.command_palette_query.trim();
    if trimmed.is_empty() {
        return all_commands()
            .into_iter()
            .map(PaletteEntry::Command)
            .collect();
    }

    let mut entries = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut email_count = 0usize;
    const MAX_EMAIL_HITS: usize = 8;

    let current_folder = ws.selected_folder.clone();
    for env in &ws.active_envelopes {
        if email_count >= MAX_EMAIL_HITS {
            break;
        }
        let body = ws.cached_body(&current_folder, &env.id);
        if Workspace::envelope_matches_query(env, body, trimmed)
            && seen.insert((current_folder.clone(), env.id.clone()))
        {
            entries.push(PaletteEntry::Email {
                folder: current_folder.clone(),
                envelope: env.clone(),
            });
            email_count += 1;
        }
    }

    if ws.search_results_query.eq_ignore_ascii_case(trimmed) {
        for (folder, env) in &ws.search_results {
            if email_count >= MAX_EMAIL_HITS {
                break;
            }
            if seen.insert((folder.clone(), env.id.clone())) {
                entries.push(PaletteEntry::Email {
                    folder: folder.clone(),
                    envelope: env.clone(),
                });
                email_count += 1;
            }
        }
    }

    for env in &ws.starred_envelopes {
        if email_count >= MAX_EMAIL_HITS {
            break;
        }
        let body = ws.cached_body_any_folder(&env.id);
        if Workspace::envelope_matches_query(env, body, trimmed)
            && seen.insert(("Starred".to_string(), env.id.clone()))
        {
            entries.push(PaletteEntry::Email {
                folder: current_folder.clone(),
                envelope: env.clone(),
            });
            email_count += 1;
        }
    }

    entries.push(PaletteEntry::SearchMail {
        query: trimmed.to_string(),
    });

    for cmd in filtered_commands(trimmed) {
        entries.push(PaletteEntry::Command(cmd));
    }

    entries
}

pub fn execute_palette_entry(
    entry: PaletteEntry,
    ws: &mut Workspace,
    cx: &mut Context<Workspace>,
) {
    match entry {
        PaletteEntry::Email { folder, envelope } => {
            ws.command_palette_open = false;
            ws.command_palette_query.clear();
            ws.active_input = ActiveInput::None;
            ws.open_search_result_email(folder, envelope, cx);
        }
        PaletteEntry::SearchMail { query } => {
            ws.command_palette_open = false;
            ws.command_palette_query.clear();
            ws.search_query = query;
            ws.active_input = ActiveInput::Search;
            ws.active_route = ActiveRoute::Mail;
            ws.rebuild_visible_indices();
            ws.submit_search(cx);
        }
        PaletteEntry::Command(cmd) => {
            execute_palette_action(cmd.action, ws, cx);
        }
    }
}

/// Command Palette overlay (`Ctrl+K`).
pub struct CommandPalette {
    workspace: Entity<Workspace>,
    palette_input: Entity<InputState>,
    was_open: bool,
}

impl CommandPalette {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        let palette_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search mail or type a command…")
        });
        let ws_sub = workspace.clone();
        cx.subscribe(&palette_input, move |_, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let val = state.read(cx).value().to_string();
                ws_sub.update(cx, |w, cx| w.set_command_palette_query(val, cx));
            }
        })
        .detach();
        Self {
            workspace,
            palette_input,
            was_open: false,
        }
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_open, theme, query, searching, entries, command_palette_index) = {
            let ws = self.workspace.read(cx);
            (
                ws.command_palette_open,
                ws.theme.clone(),
                ws.command_palette_query.clone(),
                ws.searching,
                if ws.command_palette_open {
                    build_palette_entries(ws)
                } else {
                    Vec::new()
                },
                ws.command_palette_index,
            )
        };

        if !is_open {
            if self.was_open {
                self.was_open = false;
                if !self.palette_input.read(cx).value().is_empty() {
                    self.palette_input.update(cx, |s, cx| s.set_value("", window, cx));
                }
            }
            return div().id("cmd-palette-hidden").into_any_element();
        }

        if self.palette_input.read(cx).value().as_str() != query.as_str() {
            let q = query.clone();
            self.palette_input.update(cx, |s, cx| s.set_value(q, window, cx));
        }
        if !self.was_open {
            self.was_open = true;
            let fh = self.palette_input.read(cx).focus_handle(cx);
            window.defer(cx, move |window, _| {
                window.focus(&fh);
            });
        }

        let selected_index = command_palette_index.min(entries.len().saturating_sub(1));
        let count = entries.len();
        let ws_backdrop = self.workspace.clone();

        let mut list = v_flex()
            .id("cmd-palette-list")
            .max_h(px(340.))
            .overflow_y_scroll()
            .p(px(6.))
            .gap(px(2.));

        for (idx, entry) in entries.into_iter().enumerate() {
            let is_selected = idx == selected_index;
            let ws_exec = self.workspace.clone();
            let entry_for_click = entry.clone();

            let row_content: AnyElement = match entry {
                PaletteEntry::Email { folder, envelope } => {
                    let subj: SharedString = if envelope.subject.trim().is_empty() {
                        "(No Subject)".into()
                    } else {
                        truncate_ellipsis(&envelope.subject, 42).into()
                    };
                    let sender: SharedString =
                        truncate_ellipsis(&sender_display_name(&envelope.from), 22).into();
                    let folder_badge: SharedString = folder_display_name(&folder).into();
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(8.))
                                .items_center()
                                .child(
                                    div()
                                        .flex_shrink_0()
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
                                        .child(folder_badge),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.5))
                                        .text_color(theme.text_primary)
                                        .child(subj),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(11.))
                                .text_color(theme.text_tertiary)
                                .child(sender),
                        )
                        .into_any_element()
                }
                PaletteEntry::SearchMail { query: q } => {
                    let hint: SharedString = if searching {
                        "Searching…".into()
                    } else {
                        "IMAP + Cache".into()
                    };
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(8.))
                                .items_center()
                                .child(
                                    div()
                                        .flex_shrink_0()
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
                                        .child("Search"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.5))
                                        .text_color(theme.text_primary)
                                        .child(SharedString::from(format!(
                                            "Search all mail for \"{q}\""
                                        ))),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(10.5))
                                .text_color(theme.text_tertiary)
                                .child(hint),
                        )
                        .into_any_element()
                }
                PaletteEntry::Command(cmd) => {
                    let ws = self.workspace.read(cx);
                    let live_shortcut = match cmd.action {
                        PaletteAction::Compose => ws.keybinds.display_shortcut(KeybindAction::Compose),
                        PaletteAction::Reply => ws.keybinds.display_shortcut(KeybindAction::Reply),
                        PaletteAction::ReplyAll => {
                            ws.keybinds.display_shortcut(KeybindAction::ReplyAll)
                        }
                        PaletteAction::Forward => ws.keybinds.display_shortcut(KeybindAction::Forward),
                        PaletteAction::Archive => ws.keybinds.display_shortcut(KeybindAction::Archive),
                        PaletteAction::Delete => ws.keybinds.display_shortcut(KeybindAction::Delete),
                        PaletteAction::ToggleRead => {
                            ws.keybinds.display_shortcut(KeybindAction::ToggleRead)
                        }
                        PaletteAction::ToggleStar => {
                            ws.keybinds.display_shortcut(KeybindAction::ToggleStar)
                        }
                        PaletteAction::Sync => ws.keybinds.display_shortcut(KeybindAction::Sync),
                        PaletteAction::ToggleSidebar => {
                            ws.keybinds.display_shortcut(KeybindAction::ToggleSidebar)
                        }
                        PaletteAction::OpenSettings => {
                            ws.keybinds.display_shortcut(KeybindAction::OpenSettings)
                        }
                        _ => cmd.shortcut.to_string(),
                    };
                    let has_shortcut = !live_shortcut.is_empty();
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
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
                                    .child(SharedString::from(live_shortcut)),
                            )
                        })
                        .into_any_element()
                }
            };

            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("cmd-item-{idx}")))
                    .debug_selector(move || format!("cmd-item-{idx}"))
                    .w_full()
                    .h(px(32.))
                    .px(px(10.))
                    .items_center()
                    .rounded(theme.radius_md)
                    .cursor_pointer()
                    .when(is_selected, |s| s.bg(theme.nav_selected))
                    .when(!is_selected, |s| s.hover(|h| h.bg(theme.nav_hover)))
                    .on_click(move |_, _, cx| {
                        ws_exec.update(cx, |w, cx| {
                            execute_palette_entry(entry_for_click.clone(), w, cx)
                        });
                    })
                    .child(row_content),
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
                    .debug_selector(|| "cmd-palette-box".into())
                    .w(px(520.))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_lg)
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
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
                            .child(icon(IconName::Search, px(14.), theme.text_tertiary))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .text_color(theme.text_primary)
                                    .child(Input::new(&self.palette_input).appearance(false)),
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
                                    .child("↑↓ Navigate · Enter Open/Run · Esc Close"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(theme.text_tertiary)
                                    .child(SharedString::from(format!("{count} items"))),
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

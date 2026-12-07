use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};

use super::icons::{IconName, icon};
use super::keybinds::KeybindAction;
use super::tooltip::Tooltip;
use super::workspace::{ActiveInput, ActiveRoute, MailFilter, Workspace};
use super::h_flex;

/// Unified chrome title bar.
/// - Draggable across all non-interactive regions via `WindowControlArea::Drag` (Windows/macOS)
///   and `start_window_move` (Linux CSD).
/// - Interactive clusters use `.occlude()` so clicks and hovers never fall through to `HTCAPTION`.
/// - Renders native-style Minimize / Maximize / Close controls on Windows and Linux CSD.
pub struct TitleBar {
    workspace: Entity<Workspace>,
    search_input: Entity<InputState>,
}

impl TitleBar {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search mail…"));
        let ws_sub = workspace.clone();
        cx.subscribe(&search_input, move |_, state, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => {
                    let val = state.read(cx).value().to_string();
                    ws_sub.update(cx, |w, cx| w.set_search_query(val, cx));
                }
                InputEvent::PressEnter { .. } => {}
                InputEvent::Focus => {
                    ws_sub.update(cx, |w, cx| {
                        if w.active_input != ActiveInput::Search {
                            w.active_input = ActiveInput::Search;
                            cx.notify();
                        }
                    });
                }
                InputEvent::Blur => {
                    ws_sub.update(cx, |w, cx| {
                        if w.active_input == ActiveInput::Search {
                            w.active_input = ActiveInput::None;
                            cx.notify();
                        }
                    });
                }
            }
        })
        .detach();
        Self {
            workspace,
            search_input,
        }
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, sidebar_collapsed, search_query, search_focused, filter, route, palette_shortcut, sidebar_shortcut, compose_shortcut) = {
            let ws = self.workspace.read(cx);
            (
                ws.theme.clone(),
                ws.sidebar_collapsed,
                ws.search_query.clone(),
                ws.active_input == ActiveInput::Search,
                ws.filter,
                ws.active_route,
                SharedString::from(ws.keybinds.display_shortcut(KeybindAction::CommandPalette)),
                ws.keybinds.display_shortcut(KeybindAction::ToggleSidebar),
                ws.keybinds.display_shortcut(KeybindAction::Compose),
            )
        };

        if self.search_input.read(cx).value().as_str() != search_query.as_str() {
            let q = search_query.clone();
            self.search_input.update(cx, |s, cx| s.set_value(q, window, cx));
        }
        let search_fh = self.search_input.read(cx).focus_handle(cx);
        if search_focused && !search_fh.is_focused(window) {
            window.defer(cx, move |window, _| {
                window.focus(&search_fh);
            });
        }

        let is_macos = cfg!(target_os = "macos");
        let is_windows = cfg!(target_os = "windows");
        let is_linux = cfg!(target_os = "linux");
        let is_client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
        let draw_window_controls = is_windows || (is_linux && is_client_decorated);
        let is_maximized = window.is_maximized();

        let ws_toggle = self.workspace.clone();
        let ws_compose = self.workspace.clone();
        let ws_search = self.workspace.clone();
        let ws_clear = self.workspace.clone();
        let ws_all = self.workspace.clone();
        let ws_unread = self.workspace.clone();
        let ws_palette = self.workspace.clone();

        let search_border = if search_focused {
            theme.accent
        } else {
            theme.border
        };

        let has_query = !search_query.is_empty();

        h_flex()
            .id("titlebar")
            .w_full()
            .h(theme.title_bar_height)
            .flex_shrink_0()
            .items_center()
            .bg(theme.chrome)
            .border_b_1()
            .border_color(theme.hairline)
            // ── Draggable bar region (everything left of window controls) ──
            .child(
                h_flex()
                    .id("titlebar-drag-region")
                    .debug_selector(|| "titlebar-drag-region".into())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(if is_macos { px(78.) } else { px(10.) })
                    .pr(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .justify_between()
                    .window_control_area(WindowControlArea::Drag)
                    .when(is_linux && is_client_decorated, |this| {
                        this.on_mouse_down(MouseButton::Left, |_, window, _| {
                            window.start_window_move();
                        })
                    })
                    // ── Leading: brand (draggable) + interactive sidebar toggle & Compose CTA ──
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.))
                            // App mark (stays draggable!)
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(7.))
                                    .pr(px(4.))
                                    .child(
                                        div()
                                            .w(px(20.))
                                            .h(px(20.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.accent)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.accent_foreground)
                                            .child("Z"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Zem"),
                                    ),
                            )
                            // Interactive buttons: occlude prevents Windows HTCAPTION from eating clicks
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .occlude()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    // Sidebar collapse/expand button
                                    .child(
                                        div()
                                            .id("title-sidebar-toggle")
                                            .debug_selector(|| "title-sidebar-toggle".into())
                                            .w(px(28.))
                                            .h(px(28.))
                                            .rounded(theme.radius_md)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.nav_hover))
                                            .tooltip(Tooltip::with_shortcut(
                                                if sidebar_collapsed {
                                                    "Show Sidebar"
                                                } else {
                                                    "Hide Sidebar"
                                                },
                                                sidebar_shortcut,
                                                &theme,
                                            ))
                                            .on_click(move |_, _, cx| {
                                                ws_toggle.update(cx, |w, cx| w.toggle_sidebar(cx));
                                            })
                                            .child(icon(
                                                IconName::PanelLeft,
                                                px(15.),
                                                if sidebar_collapsed {
                                                    theme.accent
                                                } else {
                                                    theme.text_secondary
                                                },
                                            )),
                                    )
                                    // Primary CTA: + Compose
                                    .child(
                                        h_flex()
                                            .id("title-compose-btn")
                                            .debug_selector(|| "title-compose-btn".into())
                                            .h(px(28.))
                                            .px(px(10.))
                                            .gap(px(5.))
                                            .items_center()
                                            .rounded(theme.radius_md)
                                            .bg(theme.accent)
                                            .text_color(theme.accent_foreground)
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.9))
                                            .tooltip(Tooltip::with_shortcut(
                                                "New Message",
                                                compose_shortcut,
                                                &theme,
                                            ))
                                            .on_click(move |_, _, cx| {
                                                ws_compose.update(cx, |w, cx| w.open_compose(cx));
                                            })
                                            .child(icon(
                                                IconName::Plus,
                                                px(13.),
                                                theme.accent_foreground,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child("Compose"),
                                            ),
                                    ),
                            ),
                    )
                    // ── Center: Unified Search + Command Palette bar ──
                    .child(
                        h_flex()
                            .items_center()
                            .occlude()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(
                                h_flex()
                                    .id("title-search-box")
                                    .debug_selector(|| "title-search-box".into())
                                    .w(px(360.))
                                    .h(px(28.))
                                    .pl(px(10.))
                                    .pr(px(4.))
                                    .gap(px(7.))
                                    .items_center()
                                    .rounded(theme.radius_md)
                                    .bg(theme.surface_secondary)
                                    .border_1()
                                    .border_color(search_border)
                                    .cursor_text()
                                    .on_click(move |_, _, cx| {
                                        ws_search.update(cx, |w, cx| w.open_global_search(cx));
                                    })
                                    .child(icon(IconName::Search, px(13.), theme.text_tertiary))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.))
                                            .text_color(theme.text_primary)
                                            .child(Input::new(&self.search_input).appearance(false)),
                                    )
                                    .when(has_query, |this| {
                                        this.child(
                                            div()
                                                .id("search-clear-btn")
                                                .debug_selector(|| "search-clear-btn".into())
                                                .p(px(3.))
                                                .rounded(theme.radius_sm)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(theme.nav_hover))
                                                .tooltip(Tooltip::text("Clear Search", &theme))
                                                .on_click(move |_, _, cx| {
                                                    cx.stop_propagation();
                                                    ws_clear.update(cx, |w, cx| {
                                                        w.clear_search(cx);
                                                    });
                                                })
                                                .child(icon(
                                                    IconName::Close,
                                                    px(11.),
                                                    theme.text_tertiary,
                                                )),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id("title-palette-btn")
                                            .debug_selector(|| "title-palette-btn".into())
                                            .px(px(6.))
                                            .py(px(2.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.chrome)
                                            .border_1()
                                            .border_color(theme.hairline)
                                            .cursor_pointer()
                                            .text_size(px(10.5))
                                            .text_color(theme.text_secondary)
                                            .hover(|s| {
                                                s.bg(theme.nav_hover).text_color(theme.text_primary)
                                            })
                                            .tooltip(Tooltip::with_shortcut(
                                                "Search Mail & Commands",
                                                palette_shortcut.clone(),
                                                &theme,
                                            ))
                                            .on_click(move |_, _, cx| {
                                                cx.stop_propagation();
                                                ws_palette.update(cx, |w, cx| {
                                                    w.toggle_command_palette(cx)
                                                });
                                            })
                                            .child(palette_shortcut),
                                    ),
                            ),
                    )
                    // ── Trailing: Segmented All / Unread filter ──
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(6.))
                            .occlude()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            // Segmented All / Unread filter
                            .when(route != ActiveRoute::Settings, |this| {
                                this.child(
                                    h_flex()
                                        .h(px(28.))
                                        .p(px(2.))
                                        .gap(px(2.))
                                        .items_center()
                                        .rounded(theme.radius_md)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.hairline)
                                        .child(
                                            div()
                                                .id("filter-all")
                                                .debug_selector(|| "filter-all".into())
                                                .h(px(22.))
                                                .px(px(8.))
                                                .rounded(theme.radius_sm)
                                                .flex()
                                                .items_center()
                                                .cursor_pointer()
                                                .text_size(px(11.5))
                                                .font_weight(if filter == MailFilter::All {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .bg(if filter == MailFilter::All {
                                                    theme.surface
                                                } else {
                                                    transparent_black()
                                                })
                                                .text_color(if filter == MailFilter::All {
                                                    theme.text_primary
                                                } else {
                                                    theme.text_tertiary
                                                })
                                                .tooltip(Tooltip::text("Show all messages", &theme))
                                                .on_click(move |_, _, cx| {
                                                    ws_all.update(cx, |w, cx| {
                                                        w.set_filter(MailFilter::All, cx);
                                                    });
                                                })
                                                .child("All"),
                                        )
                                        .child(
                                            div()
                                                .id("filter-unread")
                                                .debug_selector(|| "filter-unread".into())
                                                .h(px(22.))
                                                .px(px(8.))
                                                .rounded(theme.radius_sm)
                                                .flex()
                                                .items_center()
                                                .cursor_pointer()
                                                .text_size(px(11.5))
                                                .font_weight(if filter == MailFilter::Unread {
                                                    FontWeight::MEDIUM
                                                } else {
                                                    FontWeight::NORMAL
                                                })
                                                .bg(if filter == MailFilter::Unread {
                                                    theme.surface
                                                } else {
                                                    transparent_black()
                                                })
                                                .text_color(if filter == MailFilter::Unread {
                                                    theme.text_primary
                                                } else {
                                                    theme.text_tertiary
                                                })
                                                .tooltip(Tooltip::text(
                                                    "Filter unread messages",
                                                    &theme,
                                                ))
                                                .on_click(move |_, _, cx| {
                                                    ws_unread.update(cx, |w, cx| {
                                                        w.set_filter(MailFilter::Unread, cx);
                                                    });
                                                })
                                                .child("Unread"),
                                        ),
                                )
                            }),
                    ),
            )
            // ── Native-style Window Controls (Windows + Linux CSD) ──
            .when(draw_window_controls, |this| {
                this.child(
                    h_flex()
                        .id("window-controls")
                        .h_full()
                        .flex_shrink_0()
                        .items_center()
                        .border_l_1()
                        .border_color(theme.hairline)
                        // Minimize
                        .child(
                            div()
                                .id("win-btn-min")
                                .debug_selector(|| "win-btn-min".into())
                                .w(px(44.))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.))
                                .text_color(theme.text_secondary)
                                .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                                .when(is_windows, |b| b.window_control_area(WindowControlArea::Min))
                                .when(is_linux, |b| {
                                    b.cursor_pointer().on_click(|_, window, _| {
                                        window.minimize_window();
                                    })
                                })
                                .child(icon(IconName::WindowMinimize, px(14.), theme.text_secondary)),
                        )
                        // Maximize / Restore
                        .child(
                            div()
                                .id("win-btn-max")
                                .debug_selector(|| "win-btn-max".into())
                                .w(px(44.))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.))
                                .text_color(theme.text_secondary)
                                .hover(|s| s.bg(theme.nav_hover).text_color(theme.text_primary))
                                .when(is_windows, |b| b.window_control_area(WindowControlArea::Max))
                                .when(is_linux, |b| {
                                    b.cursor_pointer().on_click(|_, window, _| {
                                        window.zoom_window();
                                    })
                                })
                                .child(icon(
                                    if is_maximized {
                                        IconName::WindowRestore
                                    } else {
                                        IconName::WindowMaximize
                                    },
                                    px(13.),
                                    theme.text_secondary,
                                )),
                        )
                        // Close
                        .child(
                            div()
                                .id("win-btn-close")
                                .debug_selector(|| "win-btn-close".into())
                                .w(px(44.))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.))
                                .text_color(theme.text_secondary)
                                .hover(|s| s.bg(theme.danger).text_color(super::theme::hex(0xFFFFFF)))
                                .when(is_windows, |b| {
                                    b.window_control_area(WindowControlArea::Close)
                                })
                                .when(is_linux, |b| {
                                    b.cursor_pointer().on_click(|_, window, _| {
                                        window.remove_window();
                                    })
                                })
                                .child(icon(IconName::Close, px(15.), theme.text_secondary)),
                        ),
                )
            })
    }
}

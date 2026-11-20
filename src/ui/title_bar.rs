use gpui::prelude::*;
use gpui::*;

use super::workspace::{ActiveInput, ActiveRoute, MailFilter, Workspace};
use super::{h_flex, v_flex};

/// FluxDown-inspired unified chrome title bar.
/// - Draggable across all non-interactive regions via `WindowControlArea::Drag` (Windows/macOS)
///   and `start_window_move` (Linux CSD).
/// - Interactive clusters use `.occlude()` so clicks and hovers never fall through to `HTCAPTION`.
/// - Renders native-style Minimize / Maximize / Close controls on Windows and Linux CSD.
pub struct TitleBar {
    workspace: Entity<Workspace>,
}

impl TitleBar {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let sidebar_collapsed = ws.sidebar_collapsed;
        let search_query = ws.search_query.clone();
        let search_focused = ws.active_input == ActiveInput::Search;
        let filter = ws.filter;
        let connected = ws.connected;
        let route = ws.active_route;
        let theme_name = theme.preset.name();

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
        let ws_sync = self.workspace.clone();
        let ws_theme = self.workspace.clone();
        let ws_palette = self.workspace.clone();

        let search_border = if search_focused {
            theme.accent
        } else {
            theme.border
        };

        let search_display: SharedString = if search_query.is_empty() {
            if search_focused {
                "|".into()
            } else {
                "Search mail…".into()
            }
        } else if search_focused {
            format!("{search_query}|").into()
        } else {
            search_query.clone().into()
        };

        let search_text_color = if search_query.is_empty() && !search_focused {
            theme.text_tertiary
        } else {
            theme.text_primary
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
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(if is_macos { px(78.) } else { px(10.) })
                    .pr(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .justify_between()
                    .window_control_area(WindowControlArea::Drag)
                    .when(is_linux, |this| {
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
                                            .w(px(28.))
                                            .h(px(28.))
                                            .rounded(theme.radius_md)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .text_size(px(13.))
                                            .text_color(if sidebar_collapsed {
                                                theme.accent
                                            } else {
                                                theme.text_secondary
                                            })
                                            .hover(|s| {
                                                s.bg(theme.nav_hover)
                                                    .text_color(theme.text_primary)
                                            })
                                            .on_click(move |_, _, cx| {
                                                ws_toggle.update(cx, |w, cx| w.toggle_sidebar(cx));
                                            })
                                            .child("◧"),
                                    )
                                    // Primary CTA: + Compose
                                    .child(
                                        h_flex()
                                            .id("title-compose-btn")
                                            .h(px(28.))
                                            .px(px(11.))
                                            .gap(px(5.))
                                            .items_center()
                                            .rounded(theme.radius_md)
                                            .bg(theme.accent)
                                            .text_color(theme.accent_foreground)
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.9))
                                            .on_click(move |_, _, cx| {
                                                ws_compose.update(cx, |w, cx| w.open_compose(cx));
                                            })
                                            .child(
                                                div()
                                                    .text_size(px(14.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child("+"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child("Compose"),
                                            ),
                                    ),
                            ),
                    )
                    // ── Center: FluxDown-style search box ──
                    .child(
                        h_flex()
                            .id("title-search-box")
                            .w(px(280.))
                            .h(px(28.))
                            .px(px(10.))
                            .gap(px(7.))
                            .items_center()
                            .rounded(theme.radius_md)
                            .bg(theme.surface_secondary)
                            .border_1()
                            .border_color(search_border)
                            .cursor_text()
                            .occlude()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |_, _, cx| {
                                ws_search.update(cx, |w, cx| {
                                    w.active_input = ActiveInput::Search;
                                    if w.active_route == ActiveRoute::Settings {
                                        w.active_route = ActiveRoute::Mail;
                                    }
                                    cx.notify();
                                });
                            })
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_tertiary)
                                    .child("⌕"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .overflow_x_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(12.))
                                    .text_color(search_text_color)
                                    .child(search_display),
                            )
                            .when(has_query, |this| {
                                this.child(
                                    div()
                                        .id("search-clear-btn")
                                        .px(px(4.))
                                        .rounded(theme.radius_sm)
                                        .text_size(px(11.))
                                        .text_color(theme.text_tertiary)
                                        .cursor_pointer()
                                        .hover(|s| {
                                            s.bg(theme.nav_hover).text_color(theme.text_primary)
                                        })
                                        .on_click(move |_, _, cx| {
                                            ws_clear.update(cx, |w, cx| {
                                                w.search_query.clear();
                                                cx.notify();
                                            });
                                        })
                                        .child("✕"),
                                )
                            })
                            .when(!has_query, |this| {
                                this.child(
                                    div()
                                        .px(px(5.))
                                        .py(px(1.))
                                        .rounded(theme.radius_sm)
                                        .bg(theme.chrome)
                                        .border_1()
                                        .border_color(theme.hairline)
                                        .text_size(px(10.))
                                        .text_color(theme.text_tertiary)
                                        .child("Ctrl+F"),
                                )
                            }),
                    )
                    // ── Trailing: Segmented filter + Sync + Theme + Command Palette ──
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
                                                .on_click(move |_, _, cx| {
                                                    ws_unread.update(cx, |w, cx| {
                                                        w.set_filter(MailFilter::Unread, cx);
                                                    });
                                                })
                                                .child("Unread"),
                                        ),
                                )
                            })
                            // Sync button
                            .child(
                                h_flex()
                                    .id("title-sync-btn")
                                    .h(px(28.))
                                    .px(px(8.))
                                    .gap(px(5.))
                                    .items_center()
                                    .rounded(theme.radius_md)
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .text_color(theme.text_secondary)
                                    .hover(|s| {
                                        s.bg(theme.nav_hover).text_color(theme.text_primary)
                                    })
                                    .on_click(move |_, _, cx| {
                                        ws_sync.update(cx, |w, cx| w.force_sync(cx));
                                    })
                                    .child(
                                        div()
                                            .w(px(6.))
                                            .h(px(6.))
                                            .rounded_full()
                                            .bg(if connected {
                                                theme.success
                                            } else {
                                                theme.warning
                                            }),
                                    )
                                    .child("Sync"),
                            )
                            // Theme cycle button
                            .child(
                                div()
                                    .id("title-theme-btn")
                                    .h(px(28.))
                                    .px(px(8.))
                                    .rounded(theme.radius_md)
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .text_color(theme.text_secondary)
                                    .hover(|s| {
                                        s.bg(theme.nav_hover).text_color(theme.text_primary)
                                    })
                                    .on_click(move |_, _, cx| {
                                        ws_theme.update(cx, |w, cx| w.cycle_theme(cx));
                                    })
                                    .child(SharedString::from(theme_name)),
                            )
                            // Command palette button
                            .child(
                                v_flex()
                                    .id("title-palette-btn")
                                    .h(px(28.))
                                    .px(px(8.))
                                    .justify_center()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .cursor_pointer()
                                    .text_size(px(11.))
                                    .text_color(theme.text_secondary)
                                    .hover(|s| {
                                        s.bg(theme.nav_hover).text_color(theme.text_primary)
                                    })
                                    .on_click(move |_, _, cx| {
                                        ws_palette
                                            .update(cx, |w, cx| w.toggle_command_palette(cx));
                                    })
                                    .child("Ctrl+K"),
                            ),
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
                                .child("─"),
                        )
                        // Maximize / Restore
                        .child(
                            div()
                                .id("win-btn-max")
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
                                .child(if is_maximized { "❐" } else { "□" }),
                        )
                        // Close
                        .child(
                            div()
                                .id("win-btn-close")
                                .w(px(44.))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.))
                                .text_color(theme.text_secondary)
                                .hover(|s| s.bg(theme.danger).text_color(theme.accent_foreground))
                                .when(is_windows, |b| {
                                    b.window_control_area(WindowControlArea::Close)
                                })
                                .when(is_linux, |b| {
                                    b.cursor_pointer().on_click(|_, window, _| {
                                        window.remove_window();
                                    })
                                })
                                .child("✕"),
                        ),
                )
            })
    }
}

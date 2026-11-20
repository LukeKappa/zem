use gpui::prelude::*;
use gpui::*;

use super::v_flex;
use super::workspace::{ActiveRoute, Workspace};

/// FluxDown's signature 48px vertical Activity Rail.
/// Top items switch primary views (Mail, Starred); bottom items toggle Theme and Settings.
/// Follows FluxDown's neutral selection pill + accent-colored active icon design.
pub struct ActivityRail {
    workspace: Entity<Workspace>,
}

impl ActivityRail {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self { workspace }
    }
}

impl Render for ActivityRail {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let active_route = ws.active_route;
        let unread_total = ws.total_unread();

        let ws_mail = self.workspace.clone();
        let ws_starred = self.workspace.clone();
        let ws_compose = self.workspace.clone();
        let ws_theme = self.workspace.clone();
        let ws_settings = self.workspace.clone();

        let rail_btn = |id: &'static str,
                        glyph: &'static str,
                        selected: bool,
                        badge: Option<usize>| {
            let icon_color = if selected {
                theme.accent
            } else {
                theme.text_secondary
            };

            let mut btn = div()
                .id(id)
                .relative()
                .w(px(32.))
                .h(px(32.))
                .rounded(theme.radius_md)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(15.))
                .text_color(icon_color)
                .when(selected, |s| s.bg(theme.nav_selected))
                .when(!selected, |s| {
                    s.hover(|h| h.bg(theme.nav_hover).text_color(theme.text_primary))
                })
                .child(glyph);

            if selected {
                btn = btn.child(
                    div()
                        .absolute()
                        .left(px(-6.))
                        .top(px(7.))
                        .w(px(2.5))
                        .h(px(18.))
                        .rounded_full()
                        .bg(theme.accent),
                );
            }

            if let Some(count) = badge.filter(|&c| c > 0) {
                let label: SharedString = if count > 99 {
                    "99+".into()
                } else {
                    count.to_string().into()
                };
                btn = btn.child(
                    div()
                        .absolute()
                        .top(px(-2.))
                        .right(px(-3.))
                        .px(px(4.))
                        .py(px(0.5))
                        .rounded_full()
                        .bg(theme.accent)
                        .text_size(px(9.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.accent_foreground)
                        .child(label),
                );
            }

            btn
        };

        v_flex()
            .id("activity-rail")
            .w(theme.rail_width)
            .h_full()
            .flex_shrink_0()
            .py(px(8.))
            .items_center()
            .justify_between()
            .bg(theme.chrome)
            .border_r_1()
            .border_color(theme.hairline)
            // Top rail items
            .child(
                v_flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        rail_btn(
                            "rail-mail",
                            "✉",
                            active_route == ActiveRoute::Mail,
                            Some(unread_total),
                        )
                        .on_click(move |_, _, cx| {
                            ws_mail.update(cx, |w, cx| w.set_route(ActiveRoute::Mail, cx));
                        }),
                    )
                    .child(
                        rail_btn(
                            "rail-starred",
                            "★",
                            active_route == ActiveRoute::Starred,
                            None,
                        )
                        .on_click(move |_, _, cx| {
                            ws_starred.update(cx, |w, cx| w.set_route(ActiveRoute::Starred, cx));
                        }),
                    )
                    .child(
                        rail_btn("rail-compose", "✎", false, None).on_click(move |_, _, cx| {
                            ws_compose.update(cx, |w, cx| w.open_compose(cx));
                        }),
                    ),
            )
            // Bottom rail items
            .child(
                v_flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        rail_btn(
                            "rail-theme",
                            if theme.preset.is_dark() { "☾" } else { "☀" },
                            false,
                            None,
                        )
                        .on_click(move |_, _, cx| {
                            ws_theme.update(cx, |w, cx| w.cycle_theme(cx));
                        }),
                    )
                    .child(
                        rail_btn(
                            "rail-settings",
                            "⚙",
                            active_route == ActiveRoute::Settings,
                            None,
                        )
                        .on_click(move |_, _, cx| {
                            ws_settings.update(cx, |w, cx| w.set_route(ActiveRoute::Settings, cx));
                        }),
                    ),
            )
    }
}

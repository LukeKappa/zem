use gpui::prelude::*;
use gpui::*;

use super::icons::{IconName, icon};
use super::keybinds::KeybindAction;
use super::tooltip::Tooltip;
use super::v_flex;
use super::workspace::{ActiveRoute, Workspace};

/// Signature 48px vertical Activity Rail.
/// Top items switch primary views (Mail, Starred, Compose); bottom holds Settings.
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
        let compose_sc = ws.keybinds.display_shortcut(KeybindAction::Compose);
        let settings_sc = ws.keybinds.display_shortcut(KeybindAction::OpenSettings);

        let ws_mail = self.workspace.clone();
        let ws_starred = self.workspace.clone();
        let ws_compose = self.workspace.clone();
        let ws_settings = self.workspace.clone();

        let rail_btn = |id: &'static str,
                        ic: IconName,
                        selected: bool,
                        badge: Option<usize>| {
            let icon_color = if selected {
                theme.accent
            } else {
                theme.text_secondary
            };

            let mut btn = div()
                .id(id)
                .debug_selector(move || id.into())
                .relative()
                .w(px(32.))
                .h(px(32.))
                .rounded(theme.radius_md)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(selected, |s| s.bg(theme.nav_selected))
                .when(!selected, |s| {
                    s.hover(|h| h.bg(theme.nav_hover))
                })
                .child(icon(ic, px(16.), icon_color));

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
                            IconName::Mail,
                            active_route == ActiveRoute::Mail,
                            Some(unread_total),
                        )
                        .tooltip(Tooltip::text("Mail", &theme))
                        .on_click(move |_, _, cx| {
                            ws_mail.update(cx, |w, cx| w.set_route(ActiveRoute::Mail, cx));
                        }),
                    )
                    .child(
                        rail_btn(
                            "rail-starred",
                            if active_route == ActiveRoute::Starred {
                                IconName::StarFilled
                            } else {
                                IconName::Star
                            },
                            active_route == ActiveRoute::Starred,
                            None,
                        )
                        .tooltip(Tooltip::text("Starred", &theme))
                        .on_click(move |_, _, cx| {
                            ws_starred.update(cx, |w, cx| w.set_route(ActiveRoute::Starred, cx));
                        }),
                    )
                    .child(
                        rail_btn("rail-compose", IconName::Compose, false, None)
                            .tooltip(Tooltip::with_shortcut("Compose", compose_sc, &theme))
                            .on_click(move |_, _, cx| {
                                ws_compose.update(cx, |w, cx| w.open_compose(cx));
                            }),
                    ),
            )
            // Bottom rail items (Settings only)
            .child(
                v_flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        rail_btn(
                            "rail-settings",
                            IconName::Settings,
                            active_route == ActiveRoute::Settings,
                            None,
                        )
                        .tooltip(Tooltip::with_shortcut("Settings", settings_sc, &theme))
                        .on_click(move |_, _, cx| {
                            ws_settings.update(cx, |w, cx| w.set_route(ActiveRoute::Settings, cx));
                        }),
                    ),
            )
    }
}

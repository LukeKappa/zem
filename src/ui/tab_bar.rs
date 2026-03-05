use gpui::prelude::*;
use gpui::*;
use crate::ui::workspace::Workspace;
use super::{theme::Theme, h_flex, v_flex};

/// Represents an open tab.
#[derive(Clone, Debug)]
pub struct Tab {
    pub title: SharedString,
    pub is_modified: bool,
}

/// Tab bar mimicking Zed's tab bar.
pub struct TabBar {
    workspace: Model<Workspace>,
    theme: Theme,
    tabs: Vec<Tab>,
    active_index: usize,
}

impl TabBar {
    pub fn new(workspace: Model<Workspace>, theme: Theme) -> Self {
        Self {
            theme,
            tabs: vec![
                Tab { title: "Inbox".into(), is_modified: false },
                Tab { title: "Re: Q1 Planning Session".into(), is_modified: false },
                Tab { title: "Draft: Weekly Report".into(), is_modified: true },
            ],
            active_index: 0,
        }
    }

    #[allow(dead_code)]
    pub fn set_active(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_index = index;
        }
    }

    fn render_tab(&self, tab: &Tab, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_active = index == self.active_index;
        let title = tab.title.clone();
        let is_modified = tab.is_modified;
        let theme = self.theme.clone();

        let tab_el = h_flex()
            .id(SharedString::from(format!("tab-{}", index)))
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .h_full()
            .cursor_pointer()
            .border_b_2()
            .on_click({
                let this = cx.entity().downgrade();
                move |_event, _window, cx| {
                    if let Some(entity) = this.upgrade() {
                        entity.update(cx, |tabbar, cx| {
                            tabbar.active_index = index;
                            cx.notify();
                        });
                    }
                }
            });

        let tab_el = if is_active {
            tab_el.border_color(theme.accent).text_color(theme.fg_primary)
        } else {
            tab_el
                .border_color(transparent_black())
                .text_color(theme.fg_muted)
                .hover(|s: StyleRefinement| s.text_color(theme.fg_primary).bg(theme.bg_hover))
        };

        let tab_el = if is_modified {
            tab_el.child(
                div()
                    .w(px(6.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(theme.accent_yellow)
                    .flex_shrink_0(),
            )
        } else {
            tab_el
        };

        tab_el
            .child(
                div()
                    .text_size(px(12.))
                    .max_w(px(180.))
                    .overflow_x_hidden()
                    .whitespace_nowrap()
                    .child(title),
            )
            .child(
                div()
                    .id(SharedString::from(format!("close-{}", index)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(16.))
                    .h(px(16.))
                    .rounded(px(3.))
                    .text_size(px(11.))
                    .text_color(theme.fg_muted)
                    .cursor_pointer()
                    .hover(|s: StyleRefinement| s.bg(theme.bg_hover).text_color(theme.fg_primary))
                    .child("×"),
            )
    }
}

impl Render for TabBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs: Vec<_> = self.tabs.clone();
        let theme = self.theme.clone();

        let mut bar = h_flex()
            .id("tabbar")
            .w_full()
            .h(px(34.))
            .bg(theme.bg_tabbar)
            .border_b_1()
            .border_color(theme.border)
            .items_center()
            .overflow_x_hidden();

        for (i, tab) in tabs.iter().enumerate() {
            bar = bar.child(self.render_tab(tab, i, cx));
        }

        bar.child(
            div()
                .id("new-tab-btn")
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(28.))
                .ml(px(4.))
                .rounded(px(4.))
                .text_size(px(16.))
                .text_color(theme.fg_muted)
                .cursor_pointer()
                .hover(|s: StyleRefinement| s.bg(theme.bg_hover).text_color(theme.fg_primary))
                .child("+"),
        )
    }
}

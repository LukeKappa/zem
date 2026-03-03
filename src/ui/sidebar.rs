use gpui::{InteractiveElement, StatefulInteractiveElement, prelude::FluentBuilder, *};

use super::{ZemApp, BG_SELECTED, BG_HOVER, TEXT_PRIMARY, TEXT_SECONDARY};

impl ZemApp {
    /// Left sidebar: vertical folder list with scrolling.
    /// No borders — relies on background color and padding for hierarchy.
    pub fn render_sidebar(&self, cx: &mut Context<ZemApp>) -> impl IntoElement {
        let mut sidebar = div()
            .flex()
            .flex_col()
            .w(px(140.0))
            .flex_shrink_0()
            .id("sidebar-scroll")
            .overflow_y_scroll()
            .pt(px(8.0))
            .pb(px(8.0));

        for (i, name) in self.state.folders.iter().enumerate() {
            let is_selected = self.state.selected_folder == Some(i);
            let label = name.clone();

            let row = div()
                .px(px(16.0))
                .py(px(5.0))
                .text_xs()
                .cursor(CursorStyle::PointingHand)
                .text_color(if is_selected {
                    rgb(TEXT_PRIMARY)
                } else {
                    rgb(TEXT_SECONDARY)
                })
                .font_weight(if is_selected {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                })
                .when(is_selected, |s| s.bg(rgb(BG_SELECTED)))
                .hover(|s| s.bg(rgb(BG_HOVER)))
                .id(ElementId::Integer(i as u64))
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.state.select_folder(i);
                    cx.notify();
                }))
                .child(label);

            sidebar = sidebar.child(row);
        }

        sidebar
    }
}

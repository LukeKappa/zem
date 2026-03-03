use gpui::{InteractiveElement, StatefulInteractiveElement, prelude::FluentBuilder, *};

use super::{ZemApp, BG_SELECTED, BG_HOVER, TEXT_PRIMARY, TEXT_SECONDARY};

impl ZemApp {
    /// Left sidebar: vertical folder list with scrolling.
    /// No borders — relies on background color and padding for hierarchy.
    pub fn render_sidebar(&self, cx: &mut Context<ZemApp>) -> impl IntoElement {
        let mut sidebar = div()
            .flex()
            .flex_col()
            .w(px(200.0))
            .flex_shrink_0()
            .id("sidebar-scroll")
            .overflow_y_scroll()
            .pt(px(20.0))
            .pb(px(20.0))
            .bg(rgb(super::BG));

        // Folders Category Header
        sidebar = sidebar.child(
            div()
                .px(px(16.0))
                .py(px(4.0))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(super::TEXT_MUTED))
                .child("Folders"),
        );

        for (i, name) in self.state.folders.iter().enumerate() {
            let is_selected = self.state.selected_folder == Some(i);
            let label = name.to_lowercase(); // Minimalist lowercase style from wireframe

            let row = div()
                .px(px(16.0))
                .py(px(4.0))
                .text_xs()
                .cursor(CursorStyle::PointingHand)
                .text_color(if is_selected {
                    rgb(TEXT_PRIMARY)
                } else {
                    rgb(TEXT_SECONDARY)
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

        // Labels Category Header (Placeholder from wireframe)
        sidebar = sidebar.child(
            div()
                .mt(px(16.0))
                .px(px(16.0))
                .py(px(4.0))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(super::TEXT_MUTED))
                .child("Labels"),
        );

        // Placeholder labels
        let labels = vec!["Work", "Personal", "Lego", "Finance"];
        for (i, label) in labels.into_iter().enumerate() {
            sidebar = sidebar.child(
                div()
                    .px(px(16.0))
                    .py(px(4.0))
                    .text_xs()
                    .cursor(CursorStyle::PointingHand)
                    .text_color(rgb(TEXT_SECONDARY))
                    .hover(|s| s.bg(rgb(BG_HOVER)))
                    .id(("label", i))
                    .child(label),
            );
        }

        sidebar
    }
}

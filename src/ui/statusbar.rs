use gpui::*;

use super::{ZemApp, BG, TEXT_MUTED};
use super::state::LoadingState;

impl ZemApp {
    /// Status bar: left status text, right mode indicator.
    pub fn render_statusbar(&self) -> impl IntoElement {
        let mut is_syncing = false;
        let left_msg = if let Some(err) = &self.state.error_msg {
            err.clone()
        } else if let Some(s) = &self.state.status_msg {
            let lower = s.to_lowercase();
            if lower.contains("syncing") || lower.contains("pending") || lower.contains("connecting") {
                is_syncing = true;
            }
            s.clone()
        } else if self.state.loading != LoadingState::Idle {
            is_syncing = true;
            "Loading...".into()
        } else {
            format!("{} messages", self.state.envelopes.len())
        };

        let sync_icon = if is_syncing { "⟳" } else { "✓" };

        div()
            .h(px(22.0))
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(rgb(BG))
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED))
                            .child(sync_icon),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED))
                            .child(left_msg),
                    ),
            )
            // Empty right child instead of Vim mode
            .child(div())
    }
}

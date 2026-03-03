use gpui::*;

use super::{ZemApp, BG, TEXT_MUTED};
use super::state::LoadingState;

impl ZemApp {
    /// Status bar: left status text, right mode indicator.
    pub fn render_statusbar(&self) -> impl IntoElement {
        let left_msg = if let Some(err) = &self.state.error_msg {
            err.clone()
        } else if let Some(s) = &self.state.status_msg {
            format!("Syncing… {s}")
        } else if self.state.loading != LoadingState::Idle {
            "loading…".into()
        } else {
            format!("{} messages", self.state.envelopes.len())
        };

        div()
            .h(px(22.0))
            .px(px(16.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(rgb(BG))
            .flex_shrink_0()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED))
                    .child(left_msg),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED))
                    .child("NORMAL | UTF-8"),
            )
    }
}

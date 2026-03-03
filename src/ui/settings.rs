use gpui::*;

use super::{ZemApp, BG, TEXT_PRIMARY, TEXT_MUTED};
use super::keybindings::KeybindingManager;

impl ZemApp {
    /// Settings view: replaces the reading pane, shows settings.json content.
    pub fn render_settings(&self, _cx: &mut Context<ZemApp>) -> Div {
        let json_content = self.state.keybindings.to_settings_json();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .bg(rgb(BG))
            .overflow_hidden()
            // Header
            .child(
                div()
                    .px(px(24.0))
                    .pt(px(20.0))
                    .pb(px(12.0))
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
                                    .child("Zem"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT_MUTED))
                                    .child(">"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child("settings.json"),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED))
                            .child(
                                KeybindingManager::settings_path()
                                    .to_string_lossy()
                                    .to_string(),
                            ),
                    ),
            )
            // JSON content with line numbers
            .child(
                div()
                    .flex_1()
                    .id("settings-scroll")
                    .overflow_y_scroll()
                    .px(px(24.0))
                    .py(px(8.0))
                    .child({
                        let mut content = div().flex().flex_col();
                        for (i, line) in json_content.lines().enumerate() {
                            let line_num = i + 1;
                            content = content.child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .child(
                                        div()
                                            .w(px(30.0))
                                            .text_xs()
                                            .text_color(rgb(TEXT_MUTED))
                                            .flex_shrink_0()
                                            .child(format!("{line_num}")),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .text_color(rgb(TEXT_PRIMARY))
                                            .line_height(rems(1.8))
                                            .child(line.to_string()),
                                    ),
                            );
                        }
                        content
                    }),
            )
    }
}

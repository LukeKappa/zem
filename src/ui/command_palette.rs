use gpui::{InteractiveElement, StatefulInteractiveElement, *};

use super::{ZemApp, BG_HOVER, BG_SELECTED, TEXT_PRIMARY, TEXT_MUTED};
use super::keybindings::Command;

impl ZemApp {
    /// Render the command palette overlay.
    pub fn render_command_palette(&self, cx: &mut Context<ZemApp>) -> Div {
        let query = self.state.palette_query.to_lowercase();
        let commands = Command::palette_commands();
        let filtered: Vec<&Command> = if query.is_empty() {
            commands.iter().collect()
        } else {
            commands
                .iter()
                .filter(|c| c.label().to_lowercase().contains(&query))
                .collect()
        };

        // Semi-transparent backdrop
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .bg(rgba(0x000000AA))
            .child(
                // Centered modal
                div()
                    .flex()
                    .flex_col()
                    .mt(px(80.0))
                    .mx_auto()
                    .w(px(500.0))
                    .max_h(px(400.0))
                    .bg(rgb(0x1A1A1A))
                    .rounded(px(8.0))
                    .overflow_hidden()
                    // Search input row
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .px(px(16.0))
                            .py(px(12.0))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(TEXT_MUTED))
                                    .mr(px(8.0))
                                    .child("> "),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .text_color(if self.state.palette_query.is_empty() {
                                        rgb(TEXT_MUTED)
                                    } else {
                                        rgb(TEXT_PRIMARY)
                                    })
                                    .child(if self.state.palette_query.is_empty() {
                                        "search emails or type a command...".to_string()
                                    } else {
                                        self.state.palette_query.clone()
                                    }),
                            ),
                    )
                    // Command list
                    .child({
                        let mut list = div().flex().flex_col();
                        for (i, cmd) in filtered.iter().enumerate() {
                            let is_selected = i == self.state.palette_selected;
                            let hotkey = self.state.keybindings.display_for(cmd);
                            let label = cmd.label().to_string();
                            let cmd_clone = (*cmd).clone();

                            let row = div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .px(px(16.0))
                                .py(px(8.0))
                                .cursor(CursorStyle::PointingHand)
                                .bg(if is_selected {
                                    rgb(BG_SELECTED)
                                } else {
                                    rgb(0x1A1A1A)
                                })
                                .hover(|s| s.bg(rgb(BG_HOVER)))
                                .id(ElementId::Integer((i + 5000) as u64))
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.execute_command(cmd_clone.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(rgb(TEXT_PRIMARY))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(TEXT_MUTED))
                                        .child(hotkey),
                                );
                            list = list.child(row);
                        }
                        list
                    }),
            )
    }
}

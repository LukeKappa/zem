use gpui::prelude::*;
use gpui::*;
use crate::ui::workspace::Workspace;
use super::{theme::Theme, h_flex, v_flex};
use super::email_list::Email;

/// Email viewer pane — full email reading view.
pub struct EmailViewer {
    workspace: Model<Workspace>,
    theme: Theme,
    email: Option<Email>,
}

impl EmailViewer {
    pub fn new(workspace: Model<Workspace>, theme: Theme) -> Self {
        let emails = Email::mock_inbox();
        Self {
            theme,
            email: emails.into_iter().next(),
        }
    }

    #[allow(dead_code)]
    pub fn set_email(&mut self, email: Option<Email>) {
        self.email = email;
    }

    fn render_header_field(&self, label: &str, value: SharedString) -> Div {
        h_flex()
            .gap(px(8.))
            .py(px(2.))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(self.theme.fg_muted)
                    .w(px(50.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(label.to_string())),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(self.theme.fg_primary)
                    .child(value),
            )
    }

    fn render_action_button(&self, label: &str, id_str: &str) -> Stateful<Div> {
        div()
            .id(SharedString::from(id_str.to_string()))
            .px(px(10.))
            .py(px(4.))
            .rounded(px(4.))
            .text_size(px(11.5))
            .text_color(self.theme.fg_muted)
            .border_1()
            .border_color(self.theme.border_light)
            .cursor_pointer()
            .hover(|s: StyleRefinement| s.bg(self.theme.bg_hover).text_color(self.theme.fg_primary))
            .child(SharedString::from(label.to_string()))
    }
}

impl Render for EmailViewer {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();

        match &self.email {
            Some(email) => {
                let from_label = SharedString::from(
                    format!("{} <{}>", email.from_name, email.from_email)
                );
                let subject = email.subject.clone();
                let date = email.date.clone();
                let preview = email.preview.clone();
                let from_name = email.from_name.clone();

                let body_text = format!(
                    "Hi,\n\n{}\n\nLooking forward to your thoughts on this.\n\nBest regards,\n{}",
                    preview, from_name
                );

                let mut body_lines = v_flex().gap(px(12.));
                for line in body_text.split('\n') {
                    let line_str: SharedString = line.to_string().into();
                    let el = div()
                        .text_size(px(13.))
                        .text_color(theme.fg_primary);
                    let el = if line.is_empty() {
                        el.h(px(12.))
                    } else {
                        el.child(line_str)
                    };
                    body_lines = body_lines.child(el);
                }

                div()
                    .id("email-viewer")
                    .flex_1()
                    .h_full()
                    .bg(theme.bg_primary)
                    .border_l_1()
                    .border_color(theme.border)
                    .overflow_y_scroll()
                    // Header
                    .child(
                        v_flex()
                            .w_full()
                            .px(px(24.))
                            .py(px(16.))
                            .border_b_1()
                            .border_color(theme.border)
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .text_color(theme.fg_primary)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(subject),
                            )
                            .child(
                                v_flex()
                                    .gap(px(1.))
                                    .child(self.render_header_field("From", from_label))
                                    .child(self.render_header_field("To", "you@example.com".into()))
                                    .child(self.render_header_field("Date", date)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .mt(px(4.))
                                    .child(self.render_action_button("Reply", "btn-reply"))
                                    .child(self.render_action_button("Reply All", "btn-reply-all"))
                                    .child(self.render_action_button("Forward", "btn-forward"))
                                    .child(self.render_action_button("Delete", "btn-delete")),
                            ),
                    )
                    // Body
                    .child(
                        div()
                            .flex_1()
                            .px(px(24.))
                            .py(px(20.))
                            .child(body_lines),
                    )
                    .into_any_element()
            }
            None => {
                // Empty state
                div()
                    .id("email-viewer-empty")
                    .flex_1()
                    .h_full()
                    .bg(theme.bg_primary)
                    .border_l_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        v_flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(32.))
                                    .text_color(theme.fg_disabled)
                                    .child("📧"),
                            )
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(theme.fg_muted)
                                    .child("Select an email to read"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.fg_disabled)
                                    .child("Or press Ctrl+K to open command palette"),
                            ),
                    )
                    .into_any_element()
            }
        }
    }
}

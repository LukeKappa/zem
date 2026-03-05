use gpui::prelude::*;
use gpui::*;
use crate::ui::workspace::Workspace;
use super::{theme::Theme, h_flex, v_flex};

/// A mock email entry.
#[derive(Clone, Debug)]
pub struct Email {
    pub id: usize,
    pub from_name: SharedString,
    pub from_email: SharedString,
    pub subject: SharedString,
    pub preview: SharedString,
    pub date: SharedString,
    pub is_unread: bool,
    pub is_starred: bool,
}

impl Email {
    pub fn mock_inbox() -> Vec<Self> {
        vec![
            Email {
                id: 1,
                from_name: "Alice Chen".into(),
                from_email: "alice@company.com".into(),
                subject: "Re: Q1 Planning Session".into(),
                preview: "Hey team, I've updated the roadmap document with the changes we discussed yesterday...".into(),
                date: "10:24 AM".into(),
                is_unread: true,
                is_starred: true,
            },
            Email {
                id: 2,
                from_name: "GitHub".into(),
                from_email: "noreply@github.com".into(),
                subject: "[zem] PR #42: Add IMAP idle support".into(),
                preview: "lukek opened a pull request in zem-app/zem: This PR adds IMAP IDLE support for...".into(),
                date: "9:51 AM".into(),
                is_unread: true,
                is_starred: false,
            },
            Email {
                id: 3,
                from_name: "Bob Martinez".into(),
                from_email: "bob@design.co".into(),
                subject: "Design review: New sidebar mockups".into(),
                preview: "Hi! I've attached the latest mockups for the sidebar redesign. The key changes...".into(),
                date: "Yesterday".into(),
                is_unread: false,
                is_starred: false,
            },
            Email {
                id: 4,
                from_name: "Stripe".into(),
                from_email: "receipts@stripe.com".into(),
                subject: "Your receipt from Acme Inc".into(),
                preview: "Payment of $49.00 for Pro Plan — Monthly was successfully processed...".into(),
                date: "Yesterday".into(),
                is_unread: false,
                is_starred: false,
            },
            Email {
                id: 5,
                from_name: "Carol Wu".into(),
                from_email: "carol@startup.io".into(),
                subject: "Meeting tomorrow at 3pm".into(),
                preview: "Hey, just confirming our meeting tomorrow at 3pm. I'll send the agenda...".into(),
                date: "Mar 2".into(),
                is_unread: false,
                is_starred: true,
            },
            Email {
                id: 6,
                from_name: "Rust Weekly".into(),
                from_email: "newsletter@rust-lang.org".into(),
                subject: "This Week in Rust #587".into(),
                preview: "Hello and welcome to another issue of This Week in Rust! This week's crate...".into(),
                date: "Mar 1".into(),
                is_unread: false,
                is_starred: false,
            },
            Email {
                id: 7,
                from_name: "David Park".into(),
                from_email: "david@analytics.dev".into(),
                subject: "Deployment completed successfully".into(),
                preview: "The v2.3.1 deployment to production completed without issues...".into(),
                date: "Mar 1".into(),
                is_unread: false,
                is_starred: false,
            },
            Email {
                id: 8,
                from_name: "Eve Johnson".into(),
                from_email: "eve@team.org".into(),
                subject: "Re: Re: Budget approvals for Q2".into(),
                preview: "Approved! I've signed off on the revised budget. Please proceed...".into(),
                date: "Feb 28".into(),
                is_unread: false,
                is_starred: false,
            },
        ]
    }
}

/// Email list view — shows emails as Zed-style line rows.
pub struct EmailList {
    workspace: Model<Workspace>,
    theme: Theme,
    emails: Vec<Email>,
    selected_index: usize,
}

impl EmailList {
    pub fn new(workspace: Model<Workspace>, theme: Theme) -> Self {
        Self {
            theme,
            emails: Email::mock_inbox(),
            selected_index: 0,
        }
    }

    #[allow(dead_code)]
    pub fn selected_email(&self) -> Option<&Email> {
        self.emails.get(self.selected_index)
    }

    fn render_email_row(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let email = &self.emails[index];
        let is_selected = index == self.selected_index;
        let theme = self.theme.clone();
        let from_name = email.from_name.clone();
        let subject = email.subject.clone();
        let preview = email.preview.clone();
        let date = email.date.clone();
        let is_unread = email.is_unread;
        let is_starred = email.is_starred;

        let row = h_flex()
            .id(SharedString::from(format!("email-{}", email.id)))
            .w_full()
            .py(px(8.))
            .px(px(16.))
            .gap(px(12.))
            .items_start()
            .cursor_pointer()
            .border_b_1()
            .border_color(theme.border_light)
            .on_click({
                let this = cx.entity().downgrade();
                move |_event, _window, cx| {
                    if let Some(entity) = this.upgrade() {
                        entity.update(cx, |list, cx| {
                            list.selected_index = index;
                            cx.notify();
                        });
                    }
                }
            });

        let row = if is_selected {
            row.bg(theme.bg_active)
        } else {
            row.hover(|s: StyleRefinement| s.bg(theme.bg_hover))
        };

        // Unread dot
        let unread_dot_color = if is_unread { theme.accent } else { transparent_black() };
        let star_color = if is_starred { theme.accent_yellow } else { theme.fg_disabled };
        let star_char = if is_starred { "★" } else { "☆" };

        let name_color = theme.fg_primary;
        let name_weight = if is_unread { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
        let subject_color = if is_unread { theme.fg_primary } else { theme.fg_muted };
        let subject_weight = if is_unread { FontWeight::MEDIUM } else { FontWeight::NORMAL };

        row
            // Unread indicator
            .child(
                div()
                    .w(px(6.))
                    .h(px(6.))
                    .mt(px(6.))
                    .rounded_full()
                    .flex_shrink_0()
                    .bg(unread_dot_color),
            )
            // Star
            .child(
                div()
                    .text_size(px(12.))
                    .mt(px(2.))
                    .flex_shrink_0()
                    .text_color(star_color)
                    .child(star_char),
            )
            // Email content
            .child(
                v_flex()
                    .flex_1()
                    .gap(px(2.))
                    .overflow_x_hidden()
                    // Top row: sender + date
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(name_color)
                                    .font_weight(name_weight)
                                    .child(from_name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.fg_muted)
                                    .flex_shrink_0()
                                    .child(date),
                            ),
                    )
                    // Subject
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(subject_color)
                            .font_weight(subject_weight)
                            .whitespace_nowrap()
                            .overflow_x_hidden()
                            .child(subject),
                    )
                    // Preview
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.fg_muted)
                            .whitespace_nowrap()
                            .overflow_x_hidden()
                            .child(preview),
                    ),
            )
    }
}

impl Render for EmailList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let email_count = self.emails.len();
        let theme = self.theme.clone();

        let mut list = v_flex()
            .id("email-list")
            .flex_1()
            .h_full()
            .bg(theme.bg_primary)
            .overflow_y_scroll()
            // Search bar at top
            .child(
                h_flex()
                    .w_full()
                    .h(px(36.))
                    .px(px(16.))
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.fg_muted)
                            .child("🔍"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(theme.fg_disabled)
                            .child("Search emails..."),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.fg_muted)
                            .child(SharedString::from(format!("{} emails", email_count))),
                    ),
            );

        for i in 0..email_count {
            list = list.child(self.render_email_row(i, cx));
        }

        list
    }
}

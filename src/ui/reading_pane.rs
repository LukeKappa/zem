use gpui::{InteractiveElement, StatefulInteractiveElement, *};

use super::{ZemApp, BG, BG_HOVER, ACCENT, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_MUTED};
use crate::backend::types::BackendCommand;

/// Reusable styled action button with id, label, hover effect, and click handler.
fn action_btn(
    id: &'static str,
    label: &'static str,
    cx: &mut Context<ZemApp>,
    handler: impl Fn(&mut ZemApp, &mut Context<ZemApp>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .text_xs()
        .text_color(rgb(TEXT_SECONDARY))
        .cursor(CursorStyle::PointingHand)
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .hover(|s| s.text_color(rgb(TEXT_PRIMARY)).bg(rgb(BG_HOVER)))
        .on_click(cx.listener(move |this, _, _window, cx| {
            handler(this, cx);
        }))
        .child(label)
}

/// Metadata line helpers.
fn meta_line_bold(text: &str) -> Div {
     div()
        .text_sm()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(TEXT_PRIMARY))
        .child(text.to_string())
}
fn meta_line(text: &str) -> Div {
    div()
        .mt(px(2.0))
        .text_xs()
        .text_color(rgb(TEXT_SECONDARY))
        .child(text.to_string())
}

/// A segment of parsed body text.
#[derive(Debug, Clone)]
enum BodySegment {
    Text(String),
    Bold(String),
    Link(String),
    Newline,
}

/// Parse the entire body into segments, handling multi-line links and *bold*.
fn parse_body(body: &str) -> Vec<BodySegment> {
    let mut segments = Vec::new();
    let lines: Vec<&str> = body.lines().collect();

    for (line_idx, line) in lines.iter().enumerate() {
        if line.is_empty() {
            segments.push(BodySegment::Newline);
            continue;
        }

        let mut remaining = *line;
        while !remaining.is_empty() {
            let url_pos = remaining.find("http://").or_else(|| remaining.find("https://"));
            let bold_pos = remaining.find('*');

            match (url_pos, bold_pos) {
                (Some(u), Some(b)) if b < u => {
                    if b > 0 { segments.push(BodySegment::Text(remaining[..b].to_string())); }
                    remaining = &remaining[b + 1..];
                    if let Some(end) = remaining.find('*') {
                        segments.push(BodySegment::Bold(remaining[..end].to_string()));
                        remaining = &remaining[end + 1..];
                    } else {
                        segments.push(BodySegment::Text(format!("*{}", remaining)));
                        remaining = "";
                    }
                }
                (Some(u), _) => {
                    if u > 0 { segments.push(BodySegment::Text(remaining[..u].to_string())); }
                    remaining = &remaining[u..];
                    // Find logical end of URL on THIS line
                    let end = remaining
                        .find(|c: char| c.is_whitespace() || c == ')' || c == '>')
                        .unwrap_or(remaining.len());
                    let mut url = remaining[..end].to_string();
                    remaining = &remaining[end..];

                    // HEURISTIC: If URL ends atEOL and NEXT line starts with URL-continuation chars (? & / =), join it.
                    if remaining.is_empty() && line_idx + 1 < lines.len() {
                        let next_line = lines[line_idx + 1].trim();
                        if next_line.starts_with(|c| c == '?' || c == '&' || c == '/' || c == '=') {
                            url.push_str(next_line);
                        }
                    }
                    segments.push(BodySegment::Link(url));
                }
                (None, Some(b)) => {
                    if b > 0 { segments.push(BodySegment::Text(remaining[..b].to_string())); }
                    remaining = &remaining[b + 1..];
                    if let Some(end) = remaining.find('*') {
                        segments.push(BodySegment::Bold(remaining[..end].to_string()));
                        remaining = &remaining[end + 1..];
                    } else {
                        segments.push(BodySegment::Text(format!("*{}", remaining)));
                        remaining = "";
                    }
                }
                (None, None) => {
                    // HEURISTIC: If this line starts with a URL continuation and PREVIOUS segment was a Link, skip it (it was joined)
                    if remaining == *line && line.starts_with(|c| c == '?' || c == '&' || c == '/' || c == '=') {
                        if matches!(segments.last(), Some(BodySegment::Link(_))) {
                            remaining = "";
                            continue;
                        }
                    }
                    segments.push(BodySegment::Text(remaining.to_string()));
                    remaining = "";
                }
            }
        }
        segments.push(BodySegment::Newline);
    }
    segments
}

impl ZemApp {
    pub fn render_reading_pane(&self, cx: &mut Context<ZemApp>) -> Div {
        let pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .bg(rgb(BG))
            .overflow_hidden();

        if let Some(idx) = self.state.selected_envelope {
            if let Some(env) = self.state.envelopes.get(idx).cloned() {
                let body_str = self.state.message_body.clone().unwrap_or_default();
                let segments = parse_body(&body_str);

                let mut body_view = div()
                    .flex()
                    .flex_col()
                    .px(px(24.0))
                    .py(px(12.0))
                    .w_full();

                let mut current_row = div().flex().flex_row().flex_wrap().line_height(rems(1.6)).w_full();

                for (i, seg) in segments.into_iter().enumerate() {
                    match seg {
                        BodySegment::Text(t) => {
                            let words = t.split_whitespace();
                            for word in words {
                                current_row = current_row.child(div().text_xs().text_color(rgb(TEXT_PRIMARY)).mr(px(4.0)).child(word.to_string()));
                            }
                        }
                        BodySegment::Bold(t) => {
                            let words = t.split_whitespace();
                            for word in words {
                                current_row = current_row.child(div().text_xs().font_weight(FontWeight::BOLD).text_color(rgb(TEXT_PRIMARY)).mr(px(4.0)).child(word.to_string()));
                            }
                        }
                        BodySegment::Link(url) => {
                            let url_clone = url.clone();
                            current_row = current_row.child(
                                div()
                                    .id(ElementId::Integer(i as u64 + 5000))
                                    .text_xs()
                                    .text_color(rgb(ACCENT))
                                    .cursor(CursorStyle::PointingHand)
                                    .hover(|s| s.underline())
                                    .on_click(move |_, _, _| { let _ = open::that(&url_clone); })
                                    .child(url)
                            );
                        }
                        BodySegment::Newline => {
                            body_view = body_view.child(current_row);
                            current_row = div().flex().flex_row().flex_wrap().line_height(rems(1.6)).w_full();
                        }
                    }
                }
                body_view = body_view.child(current_row);

                return pane
                    .child(
                        div()
                            .px(px(24.0))
                            .pt(px(20.0))
                            .pb(px(16.0))
                            .flex_shrink_0()
                            .child(meta_line_bold(&format!("Subject: {}", env.subject)))
                            .child(meta_line(&format!("From: {}", env.from)))
                            .child(meta_line(&format!("To: {}", self.state.my_email)))
                            .child(meta_line(&format!("Date: {}", env.date))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .id("reading-body-scroll")
                            .overflow_y_scroll()
                            .child(body_view),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(16.0))
                            .px(px(24.0))
                            .py(px(12.0))
                            .flex_shrink_0()
                            .child(action_btn("reply-btn", "[Reply]", cx, |this, cx| {
                                if let Some(idx) = this.state.selected_envelope {
                                    if let Some(env) = this.state.envelopes.get(idx).cloned() {
                                        this.state.compose.to = env.from;
                                        this.state.compose.subject = format!("Re: {}", env.subject);
                                        this.state.composing = true;
                                        cx.notify();
                                    }
                                }
                            }))
                            .child(action_btn("archive-btn", "[Archive]", cx, |this, cx| {
                                if let Some(idx) = this.state.selected_envelope {
                                    if let Some(env) = this.state.envelopes.get(idx).cloned() {
                                        this.state.send_cmd(BackendCommand::Archive { 
                                            folder: this.state.current_folder.clone(), 
                                            uid: env.id.clone() 
                                        });
                                        this.state.status_msg = Some("archiving...".into());
                                        cx.notify();
                                    }
                                }
                            }))
                            .child(action_btn("delete-btn", "[Delete]", cx, |this, cx| {
                                if let Some(idx) = this.state.selected_envelope {
                                    if let Some(env) = this.state.envelopes.get(idx).cloned() {
                                        this.state.send_cmd(BackendCommand::Delete { 
                                            folder: this.state.current_folder.clone(), 
                                            uid: env.id.clone() 
                                        });
                                        this.state.status_msg = Some("deleting...".into());
                                        cx.notify();
                                    }
                                }
                            })),
                    );
            }
        }

        pane.child(div().flex().size_full().items_center().justify_center().text_xs().text_color(rgb(TEXT_MUTED)).child("no message selected"))
    }
}

use gpui::prelude::*;
use gpui::*;

use super::rich_body::{InlineSpan, RichBlock, RichDocument, RichImageSource, TextAlign};
use super::theme::Theme;
use super::workspace::{
    Workspace, extract_email_address, sender_display_name, sender_initials,
};
use super::{h_flex, v_flex};

/// FluxDown-styled elevated reading pane (`surface` layer) with native GPUI rich HTML,
/// inline CID & remote image rendering, clickable links, and "Open in Browser" support.
pub struct EmailViewer {
    workspace: Entity<Workspace>,
    show_remote_images: bool,
    show_raw_text: bool,
    cached_uid: Option<String>,
    cached_body_len: usize,
    cached_doc: Option<RichDocument>,
}

impl EmailViewer {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self {
            workspace,
            show_remote_images: true,
            show_raw_text: false,
            cached_uid: None,
            cached_body_len: 0,
            cached_doc: None,
        }
    }
}

impl Render for EmailViewer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let theme = ws.theme.clone();
        let envelope = ws.selected_envelope().cloned();
        let raw_body = ws.selected_body().cloned();
        let is_loading = envelope
            .as_ref()
            .and_then(|e| ws.loading_body_uid.as_ref().map(|uid| uid == &e.id))
            .unwrap_or(false);

        let Some(env) = envelope else {
            return v_flex()
                .id("email-viewer-empty")
                .flex_1()
                .h_full()
                .bg(theme.surface)
                .items_center()
                .justify_center()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(44.))
                        .h(px(44.))
                        .rounded(theme.radius_lg)
                        .bg(theme.surface_secondary)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(18.))
                        .text_color(theme.text_tertiary)
                        .child("✉"),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child("Select a message to read"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.text_tertiary)
                        .child("Press Ctrl+N to compose or Ctrl+K for commands"),
                )
                .into_any_element();
        };

        // Re-parse RichDocument only when the selected message or body changes
        let body_len = raw_body.as_ref().map(|b| b.len()).unwrap_or(0);
        if self.cached_uid.as_deref() != Some(env.id.as_str()) || self.cached_body_len != body_len {
            self.cached_uid = Some(env.id.clone());
            self.cached_body_len = body_len;
            self.cached_doc = raw_body.as_deref().map(RichDocument::parse);
        }

        let is_starred = ws.starred_uids.contains(&env.id);
        let subject: SharedString = if env.subject.trim().is_empty() {
            "(No Subject)".into()
        } else {
            env.subject.clone().into()
        };
        let sender_name: SharedString = sender_display_name(&env.from).into();
        let sender_addr: SharedString = extract_email_address(&env.from).into();
        let initials: SharedString = sender_initials(&env.from).into();
        let to_text: SharedString = env.to.clone().into();
        let cc_text: SharedString = env.cc.clone().into();
        let date_text: SharedString = env.date.clone().into();
        let uid_for_star = env.id.clone();

        let ws_reply = self.workspace.clone();
        let ws_reply_all = self.workspace.clone();
        let ws_forward = self.workspace.clone();
        let ws_archive = self.workspace.clone();
        let ws_delete = self.workspace.clone();
        let ws_star = self.workspace.clone();

        let action_btn = |id: &'static str, label: &'static str, destructive: bool| {
            div()
                .id(id)
                .h(px(28.))
                .px(px(10.))
                .rounded(theme.radius_md)
                .bg(theme.surface_secondary)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if destructive {
                    theme.danger
                } else {
                    theme.text_secondary
                })
                .hover(move |s| {
                    s.bg(theme.nav_selected).text_color(if destructive {
                        theme.danger
                    } else {
                        theme.text_primary
                    })
                })
                .child(label)
        };

        let remote_count = self
            .cached_doc
            .as_ref()
            .map(|d| d.remote_image_count)
            .unwrap_or(0);
        let has_html = self
            .cached_doc
            .as_ref()
            .and_then(|d| d.raw_html.as_ref())
            .is_some();

        let mut body_view = v_flex().gap(px(10.)).w_full();
        if is_loading && self.cached_doc.is_none() {
            body_view = body_view.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_tertiary)
                    .child("Loading message body…"),
            );
        } else if let Some(doc) = self.cached_doc.as_ref() {
            if self.show_raw_text {
                body_view = body_view.child(
                    div()
                        .p(px(12.))
                        .rounded(theme.radius_md)
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.hairline)
                        .text_size(px(12.5))
                        .line_height(px(19.))
                        .text_color(theme.text_secondary)
                        .child(SharedString::from(doc.raw_text.clone())),
                );
            } else if doc.blocks.is_empty() {
                body_view = body_view.child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.text_tertiary)
                        .child("(empty message)"),
                );
            } else {
                let surface_lum = theme.surface.l;
                for (b_idx, block) in doc.blocks.iter().enumerate() {
                    body_view = body_view.child(render_rich_block(
                        block,
                        &format!("b{b_idx}"),
                        &theme,
                        self.show_remote_images,
                        surface_lum,
                    ));
                }

                if doc.truncated {
                    body_view = body_view.child(
                        div()
                            .pt(px(8.))
                            .text_size(px(12.))
                            .text_color(theme.text_tertiary)
                            .child("… remaining content truncated (click \"Open in Browser\" for full HTML)."),
                    );
                }
            }
        } else {
            body_view = body_view.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_tertiary)
                    .child("Message body not cached yet."),
            );
        }

        let raw_for_browser = raw_body.clone();
        let show_remote = self.show_remote_images;
        let show_raw = self.show_raw_text;

        let viewer_anim_id = SharedString::from(format!("viewer-anim-{}", env.id));

        v_flex()
            .id("email-viewer")
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.surface)
            // Top action toolbar (40px height matching list pane header)
            .child(
                h_flex()
                    .w_full()
                    .h(px(40.))
                    .px(px(20.))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme.hairline)
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .items_center()
                            .child(action_btn("btn-reply", "↩ Reply", false).on_click(
                                move |_, _, cx| {
                                    ws_reply.update(cx, |w, cx| w.open_reply(false, cx));
                                },
                            ))
                            .child(action_btn("btn-reply-all", "↩ Reply All", false).on_click(
                                move |_, _, cx| {
                                    ws_reply_all.update(cx, |w, cx| w.open_reply(true, cx));
                                },
                            ))
                            .child(action_btn("btn-forward", "↪ Forward", false).on_click(
                                move |_, _, cx| {
                                    ws_forward.update(cx, |w, cx| w.open_forward(cx));
                                },
                            )),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .items_center()
                            .when(remote_count > 0, |this| {
                                this.child(
                                    action_btn(
                                        "btn-toggle-images",
                                        if show_remote {
                                            "Hide Images"
                                        } else {
                                            "Load Images"
                                        },
                                        false,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_remote_images = !this.show_remote_images;
                                        cx.notify();
                                    })),
                                )
                            })
                            .when(has_html, |this| {
                                this.child(
                                    action_btn(
                                        "btn-toggle-raw",
                                        if show_raw { "Rich View" } else { "Plain Text" },
                                        false,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_raw_text = !this.show_raw_text;
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    action_btn("btn-open-browser", "Browser ↗", false).on_click(
                                        move |_, _, _| {
                                            if let Some(ref raw) = raw_for_browser {
                                                let html = RichDocument::build_browser_html(raw);
                                                let path = std::env::temp_dir()
                                                    .join("zem_preview_email.html");
                                                if std::fs::write(&path, html).is_ok() {
                                                    let _ = open::that(path);
                                                }
                                            }
                                        },
                                    ),
                                )
                            })
                            .child(
                                div()
                                    .id("btn-viewer-star")
                                    .w(px(28.))
                                    .h(px(28.))
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(13.))
                                    .text_color(if is_starred {
                                        theme.warning
                                    } else {
                                        theme.text_tertiary
                                    })
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .on_click(move |_, _, cx| {
                                        ws_star.update(cx, |w, cx| {
                                            w.toggle_star(&uid_for_star, cx);
                                        });
                                    })
                                    .child(if is_starred { "★" } else { "☆" }),
                            )
                            .child(action_btn("btn-archive", "Archive", false).on_click(
                                move |_, _, cx| {
                                    ws_archive.update(cx, |w, cx| w.archive_selected(cx));
                                },
                            ))
                            .child(action_btn("btn-delete", "Delete", true).on_click(
                                move |_, _, cx| {
                                    ws_delete.update(cx, |w, cx| w.delete_selected(cx));
                                },
                            )),
                    ),
            )
            // Scrollable message content with fast fade/slide transition
            .child(
                v_flex()
                    .id("email-viewer-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .px(px(28.))
                    .py(px(22.))
                    .gap(px(18.))
                    // Subject + sender metadata header
                    .child(
                        v_flex()
                            .gap(px(14.))
                            .pb(px(16.))
                            .border_b_1()
                            .border_color(theme.hairline)
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(subject),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(px(10.))
                                            .child(
                                                div()
                                                    .w(px(34.))
                                                    .h(px(34.))
                                                    .rounded_full()
                                                    .bg(theme.accent_soft)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.accent)
                                                    .child(initials),
                                            )
                                            .child(
                                                v_flex()
                                                    .gap(px(2.))
                                                    .child(
                                                        h_flex()
                                                            .gap(px(6.))
                                                            .items_center()
                                                            .child(
                                                                div()
                                                                    .text_size(px(13.))
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_color(theme.text_primary)
                                                                    .child(sender_name),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.))
                                                                    .text_color(theme.text_tertiary)
                                                                    .child(SharedString::from(format!(
                                                                        "<{sender_addr}>"
                                                                    ))),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .gap(px(8.))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.5))
                                                                    .text_color(theme.text_tertiary)
                                                                    .child(SharedString::from(format!(
                                                                        "To: {to_text}"
                                                                    ))),
                                                            )
                                                            .when(!cc_text.is_empty(), |this| {
                                                                this.child(
                                                                    div()
                                                                        .text_size(px(11.5))
                                                                        .text_color(theme.text_tertiary)
                                                                        .child(SharedString::from(
                                                                            format!("Cc: {cc_text}"),
                                                                        )),
                                                                )
                                                            }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_tertiary)
                                            .child(date_text),
                                    ),
                            ),
                    )
                    // Message body (constrained to a comfortable reading column)
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(680.))
                            .child(body_view),
                    )
                    .with_animation(
                        viewer_anim_id,
                        Animation::new(std::time::Duration::from_millis(110))
                            .with_easing(ease_in_out),
                        |el, delta| el.opacity(delta).mt(px(6.0 * (1.0 - delta))),
                    ),
            )
            .into_any_element()
    }
}

fn rgb_luminance(hex: u32) -> f32 {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Choose a legible text color against `bg_lum` (0.0 dark .. 1.0 light).
/// Applies the email's inline `text_color` only when it has clear contrast against the background.
fn pick_legible_text_color(email_color: Option<u32>, bg_lum: f32, default_fg: Hsla) -> Hsla {
    if let Some(c) = email_color {
        let fg_lum = rgb_luminance(c);
        if (fg_lum - bg_lum).abs() >= 0.28 {
            return rgb(c).into();
        }
    }
    // If we are inside a light email card on a dark theme (or vice versa), ensure high-contrast fallback
    if bg_lum > 0.62 && default_fg.l > 0.55 {
        rgb(0x1F2328).into()
    } else if bg_lum < 0.35 && default_fg.l < 0.45 {
        rgb(0xF0F2F5).into()
    } else {
        default_fg
    }
}

fn align_h_flex(align: TextAlign) -> Div {
    match align {
        TextAlign::Left => h_flex().w_full().justify_start(),
        TextAlign::Center => h_flex().w_full().justify_center(),
        TextAlign::Right => h_flex().w_full().justify_end(),
    }
}

fn render_rich_block(
    block: &RichBlock,
    id_prefix: &str,
    theme: &Theme,
    show_remote_images: bool,
    bg_lum: f32,
) -> AnyElement {
    match block {
        RichBlock::Heading {
            level,
            text,
            align,
            text_color,
        } => {
            let size = match level {
                1 => px(18.),
                2 => px(16.),
                3 => px(14.5),
                _ => px(13.5),
            };
            let fg = pick_legible_text_color(*text_color, bg_lum, theme.text_primary);
            let mut el = div()
                .w_full()
                .min_w_0()
                .pt(px(4.))
                .text_size(size)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(SharedString::from(text.clone()));
            if *align == TextAlign::Center {
                el = el.text_center();
            } else if *align == TextAlign::Right {
                el = el.text_right();
            }
            el.into_any_element()
        }
        RichBlock::Paragraph {
            text,
            spans,
            align,
            bold,
            text_color,
        } => {
            let fg = pick_legible_text_color(*text_color, bg_lum, theme.text_primary);
            let mut el = div()
                .w_full()
                .min_w_0()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(fg)
                .child(render_rich_text(
                    text,
                    spans,
                    &format!("p-{id_prefix}"),
                    theme,
                    bg_lum,
                ));
            if *bold {
                el = el.font_weight(FontWeight::SEMIBOLD);
            }
            if *align == TextAlign::Center {
                el = el.text_center();
            } else if *align == TextAlign::Right {
                el = el.text_right();
            }
            el.into_any_element()
        }
        RichBlock::Quote { text } => div()
            .pl(px(12.))
            .py(px(4.))
            .border_l_2()
            .border_color(theme.accent)
            .text_size(px(12.5))
            .line_height(px(19.))
            .text_color(pick_legible_text_color(None, bg_lum, theme.text_tertiary))
            .child(SharedString::from(text.clone()))
            .into_any_element(),
        RichBlock::ListItem { text, spans } => h_flex()
            .w_full()
            .gap(px(8.))
            .pl(px(8.))
            .items_start()
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(pick_legible_text_color(None, bg_lum, theme.accent))
                    .child("•"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(pick_legible_text_color(None, bg_lum, theme.text_primary))
                    .child(render_rich_text(
                        text,
                        spans,
                        &format!("li-{id_prefix}"),
                        theme,
                        bg_lum,
                    )),
            )
            .into_any_element(),
        RichBlock::CodeBlock { text } => div()
            .p(px(10.))
            .rounded(theme.radius_md)
            .bg(theme.background)
            .border_1()
            .border_color(theme.hairline)
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(theme.text_secondary)
            .child(SharedString::from(text.clone()))
            .into_any_element(),
        RichBlock::Link {
            label,
            url,
            is_button,
            bg_color,
            text_color,
            align,
        } => {
            let target_url = url.clone();
            if *is_button {
                let (btn_bg, btn_fg): (Hsla, Hsla) = if let Some(bg_hex) = bg_color {
                    let b_lum = rgb_luminance(*bg_hex);
                    let fg = pick_legible_text_color(
                        *text_color,
                        b_lum,
                        if b_lum > 0.55 {
                            rgb(0x1F2328).into()
                        } else {
                            rgb(0xFFFFFF).into()
                        },
                    );
                    (rgb(*bg_hex).into(), fg)
                } else {
                    (theme.accent, theme.accent_foreground)
                };
                align_h_flex(*align)
                    .pt(px(2.))
                    .child(
                        h_flex()
                            .id(SharedString::from(format!("rich-link-{id_prefix}")))
                            .h(px(32.))
                            .px(px(14.))
                            .gap(px(6.))
                            .items_center()
                            .rounded(theme.radius_md)
                            .bg(btn_bg)
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .on_click(move |_, _, _| {
                                let _ = open::that(&target_url);
                            })
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(btn_fg)
                                    .child(SharedString::from(label.clone())),
                            ),
                    )
                    .into_any_element()
            } else {
                let link_fg = pick_legible_text_color(*text_color, bg_lum, theme.accent);
                let hover_bg = theme.nav_hover;
                align_h_flex(*align)
                    .min_w_0()
                    .child(
                        h_flex()
                            .id(SharedString::from(format!("rich-link-{id_prefix}")))
                            .min_w_0()
                            .flex_shrink()
                            .px(px(6.))
                            .py(px(2.))
                            .gap(px(5.))
                            .items_start()
                            .rounded(theme.radius_sm)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(move |_, _, _| {
                                let _ = open::that(&target_url);
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .pt(px(2.))
                                    .text_size(px(11.))
                                    .text_color(link_fg)
                                    .child("↗"),
                            )
                            .child(
                                div()
                                    .flex_shrink()
                                    .min_w_0()
                                    .text_size(px(12.5))
                                    .line_height(px(18.))
                                    .text_color(link_fg)
                                    .child(SharedString::from(label.clone())),
                            ),
                    )
                    .into_any_element()
            }
        }
        RichBlock::Image {
            source,
            alt,
            width,
            height,
            href,
            align,
            border_radius,
        } => {
            let img_radius = border_radius
                .map(|r| px(r.min(999.0)))
                .unwrap_or(theme.radius_sm);

            let render_sized_img = |el: Img| -> Img {
                let el = match width {
                    Some(w) => el.w(px(w.clamp(12., 640.))),
                    None => el.max_w(px(640.)),
                };
                match height {
                    Some(h) => el.h(px(h.clamp(12., 420.))),
                    None => el.max_h(px(420.)),
                }
                .rounded(img_radius)
                .object_fit(ObjectFit::Contain)
            };

            let wrap_clickable = |container: Stateful<Div>, href: &Option<String>| {
                if let Some(url) = href.clone() {
                    container
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.85))
                        .on_click(move |_, _, _| {
                            let _ = open::that(&url);
                        })
                } else {
                    container
                }
            };

            match source {
                RichImageSource::Embedded(image) => {
                    let box_el = wrap_clickable(
                        div()
                            .id(SharedString::from(format!("rich-img-{id_prefix}")))
                            .rounded(img_radius)
                            .overflow_hidden()
                            .child(render_sized_img(img(image.clone()))),
                        href,
                    );
                    align_h_flex(*align).py(px(2.)).child(box_el).into_any_element()
                }
                RichImageSource::Remote(url) => {
                    if show_remote_images {
                        let box_el = wrap_clickable(
                            div()
                                .id(SharedString::from(format!("rich-img-{id_prefix}")))
                                .rounded(img_radius)
                                .overflow_hidden()
                                .child(render_sized_img(img(SharedUri::from(url.clone())))),
                            href,
                        );
                        align_h_flex(*align).py(px(2.)).child(box_el).into_any_element()
                    } else {
                        let alt_label: SharedString = if alt.trim().is_empty() {
                            "Blocked external image".into()
                        } else {
                            format!("Image: {alt}").into()
                        };
                        div()
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(theme.radius_sm)
                            .bg(theme.background)
                            .border_1()
                            .border_color(theme.hairline)
                            .text_size(px(11.5))
                            .text_color(theme.text_tertiary)
                            .child(alt_label)
                            .into_any_element()
                    }
                }
            }
        }
        RichBlock::Row { cells } => {
            let is_compact_media_cell = |cell_blocks: &[RichBlock]| -> bool {
                cell_blocks.len() == 1
                    && match &cell_blocks[0] {
                        RichBlock::Image {
                            width: Some(w), ..
                        } => *w <= 140.0,
                        RichBlock::Paragraph { text, .. } => text.chars().count() <= 4,
                        _ => false,
                    }
            };
            let all_compact = cells.iter().all(|c| is_compact_media_cell(c));
            let all_centered = cells.iter().all(|c| {
                c.first().is_some_and(|b| {
                    matches!(
                        b,
                        RichBlock::Image {
                            align: TextAlign::Center,
                            ..
                        } | RichBlock::Paragraph {
                            align: TextAlign::Center,
                            ..
                        } | RichBlock::Link {
                            align: TextAlign::Center,
                            ..
                        } | RichBlock::Heading {
                            align: TextAlign::Center,
                            ..
                        }
                    )
                })
            });
            let has_multiline_text = cells.iter().any(|c| {
                c.iter().any(|b| match b {
                    RichBlock::Paragraph { text, .. } | RichBlock::ListItem { text, .. } => {
                        text.len() > 48
                    }
                    RichBlock::Link { label, .. } => label.len() > 48,
                    _ => false,
                })
            });
            let mut row = if all_compact && all_centered {
                h_flex().w_full().items_center().justify_center().gap(px(20.))
            } else if has_multiline_text {
                h_flex().w_full().items_start().gap(px(14.))
            } else {
                h_flex().w_full().items_center().gap(px(12.))
            };
            for (c_idx, cell_blocks) in cells.iter().enumerate() {
                let is_narrow_cell = is_compact_media_cell(cell_blocks);
                let mut col = if is_narrow_cell {
                    v_flex().flex_shrink_0().gap(px(4.))
                } else {
                    v_flex().flex_1().min_w_0().gap(px(4.))
                };
                for (i_idx, inner) in cell_blocks.iter().enumerate() {
                    col = col.child(render_rich_block(
                        inner,
                        &format!("{id_prefix}-r{c_idx}-{i_idx}"),
                        theme,
                        show_remote_images,
                        bg_lum,
                    ));
                }
                row = row.child(col);
            }
            row.into_any_element()
        }
        RichBlock::Card {
            children,
            bg_color,
            border_color,
            radius,
        } => {
            let (card_bg, inner_lum): (Hsla, f32) = if let Some(bg_hex) = bg_color {
                (rgb(*bg_hex).into(), rgb_luminance(*bg_hex))
            } else {
                (theme.surface_secondary, theme.surface_secondary.l)
            };
            let card_border: Hsla = border_color
                .map(|c| rgb(c).into())
                .unwrap_or(theme.border);

            let mut card = v_flex()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .p(px(14.))
                .gap(px(8.))
                .rounded(px(*radius))
                .bg(card_bg)
                .border_1()
                .border_color(card_border);

            for (c_idx, child) in children.iter().enumerate() {
                card = card.child(render_rich_block(
                    child,
                    &format!("{id_prefix}-c{c_idx}"),
                    theme,
                    show_remote_images,
                    inner_lum,
                ));
            }
            card.into_any_element()
        }
        RichBlock::Divider => div()
            .w_full()
            .h(px(1.))
            .my(px(4.))
            .bg(theme.hairline)
            .into_any_element(),
    }
}

/// Render a paragraph/list item with inline bold, italic, color, and clickable link spans
/// using GPUI's native `StyledText` + `InteractiveText` so inline links flow seamlessly in-sentence.
fn render_rich_text(
    text: &str,
    spans: &[InlineSpan],
    id: &str,
    theme: &Theme,
    bg_lum: f32,
) -> AnyElement {
    if spans.is_empty() {
        return SharedString::from(text.to_string()).into_any_element();
    }

    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let mut link_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut link_urls: Vec<String> = Vec::new();

    for span in spans {
        if span.start >= span.end
            || span.end > text.len()
            || !text.is_char_boundary(span.start)
            || !text.is_char_boundary(span.end)
        {
            continue;
        }
        let mut hs = HighlightStyle::default();
        if span.bold {
            hs.font_weight = Some(FontWeight::SEMIBOLD);
        }
        if span.italic {
            hs.font_style = Some(FontStyle::Italic);
        }
        if let Some(ref url) = span.link_url {
            let link_color = pick_legible_text_color(span.color, bg_lum, theme.accent);
            hs.color = Some(link_color);
            if !span.no_underline {
                hs.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(link_color),
                    wavy: false,
                });
            }
            link_ranges.push(span.start..span.end);
            link_urls.push(url.clone());
        } else if let Some(c) = span.color {
            let fg = pick_legible_text_color(Some(c), bg_lum, theme.text_primary);
            hs.color = Some(fg);
        }
        highlights.push((span.start..span.end, hs));
    }

    let styled = StyledText::new(SharedString::from(text.to_string())).with_highlights(highlights);
    if link_ranges.is_empty() {
        styled.into_any_element()
    } else {
        InteractiveText::new(SharedString::from(id.to_string()), styled)
            .on_click(link_ranges, move |ix, _, _| {
                if let Some(url) = link_urls.get(ix) {
                    let _ = open::that(url);
                }
            })
            .into_any_element()
    }
}



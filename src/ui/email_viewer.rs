use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};

use super::icons::{IconName, icon};
use super::keybinds::KeybindAction;
use super::rich_body::{
    AttachmentMeta, InlineSpan, RichBlock, RichDocument, RichImageSource, TextAlign,
    find_case_insensitive_ranges, format_file_size,
};
use super::selectable_text::{SelectableRegion, SelectableText, TextSelectionState};
use super::theme::Theme;
use super::tooltip::Tooltip;
use super::workspace::{
    ActiveInput, Workspace, extract_email_address, sender_display_name, sender_initials,
};
use super::{h_flex, v_flex};

/// Elevated reading pane (`surface` layer) with native GPUI rich HTML,
/// inline CID & remote image rendering, clickable links, and in-email search.
pub struct EmailViewer {
    workspace: Entity<Workspace>,
    find_input: Entity<InputState>,
    was_find_open: bool,
    scroll_handle: ScrollHandle,
    show_remote_images: bool,
    last_block_external_images: bool,
    had_body: bool,
    show_raw_text: bool,
    move_menu_open: bool,
    cached_uid: Option<String>,
    cached_body_hash: u64,
    cached_doc: Option<RichDocument>,
    selection: Rc<RefCell<TextSelectionState>>,
    focus_handle: FocusHandle,
}

impl EmailViewer {
    pub fn selected_text(&self) -> Option<String> {
        self.selection.borrow().selected_text()
    }

    pub fn has_selection(&self) -> bool {
        self.selection.borrow().has_selection()
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if self.selection.borrow().mode != super::selectable_text::SelectionMode::None {
            self.selection.borrow_mut().clear();
            cx.notify();
        }
    }

    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        let find_input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in email…"));
        let ws_sub = workspace.clone();
        cx.subscribe(&find_input, move |_, state, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => {
                    let val = state.read(cx).value().to_string();
                    ws_sub.update(cx, |w, cx| {
                        if w.email_find_query != val {
                            w.email_find_query = val;
                            cx.notify();
                        }
                    });
                }
                InputEvent::Focus => {
                    ws_sub.update(cx, |w, cx| {
                        if w.active_input != ActiveInput::FindInEmail {
                            w.active_input = ActiveInput::FindInEmail;
                            cx.notify();
                        }
                    });
                }
                InputEvent::Blur => {
                    ws_sub.update(cx, |w, cx| {
                        if w.active_input == ActiveInput::FindInEmail {
                            w.active_input = ActiveInput::None;
                            cx.notify();
                        }
                    });
                }
                _ => {}
            }
        })
        .detach();
        Self {
            workspace,
            find_input,
            was_find_open: false,
            scroll_handle: ScrollHandle::new(),
            show_remote_images: true,
            last_block_external_images: false,
            had_body: false,
            show_raw_text: false,
            move_menu_open: false,
            cached_uid: None,
            cached_body_hash: 0,
            cached_doc: None,
            selection: Rc::new(RefCell::new(TextSelectionState::new())),
            focus_handle: cx.focus_handle(),
        }
    }
}

impl Render for EmailViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (find_open, find_query, find_focused) = {
            let ws = self.workspace.read(cx);
            (
                ws.email_find_open,
                ws.email_find_query.clone(),
                ws.active_input == ActiveInput::FindInEmail,
            )
        };
        if !find_open {
            if self.was_find_open {
                self.was_find_open = false;
                if !self.find_input.read(cx).value().is_empty() {
                    self.find_input.update(cx, |s, cx| s.set_value("", window, cx));
                }
            }
        } else {
            if self.find_input.read(cx).value().as_str() != find_query.as_str() {
                let q = find_query.clone();
                self.find_input.update(cx, |s, cx| s.set_value(q, window, cx));
            }
            if !self.was_find_open || find_focused {
                let fh = self.find_input.read(cx).focus_handle(cx);
                if !self.was_find_open || !fh.is_focused(window) {
                    window.defer(cx, move |window, _| {
                        window.focus(&fh);
                    });
                }
            }
            self.was_find_open = true;
        }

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
                        .child(icon(IconName::Mail, px(20.), theme.text_tertiary)),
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
        let body_hash = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            raw_body.as_deref().unwrap_or("").hash(&mut hasher);
            hasher.finish()
        };
        let switched_msg = self.cached_uid.as_deref() != Some(env.id.as_str());
        let has_body_now = raw_body.is_some();
        let block_pref_changed = self.last_block_external_images != ws.block_external_images;
        if switched_msg || self.cached_body_hash != body_hash {
            self.cached_uid = Some(env.id.clone());
            self.cached_body_hash = body_hash;
            self.cached_doc = raw_body.as_deref().map(RichDocument::parse);
            if switched_msg || (!self.had_body && has_body_now) {
                self.scroll_handle.set_offset(point(px(0.), px(0.)));
                self.show_remote_images = !ws.block_external_images;
                self.move_menu_open = false;
                if switched_msg {
                    self.selection.borrow_mut().clear();
                }
            }
            self.had_body = has_body_now;
        }
        let selected_snapshot = self.selection.borrow().selected_text();
        let has_active_selection = selected_snapshot.is_some();
        self.selection.borrow_mut().begin_frame();
        let selection_state = self.selection.clone();
        let selection_color = theme.info.opacity(0.35);
        if block_pref_changed {
            self.last_block_external_images = ws.block_external_images;
            self.show_remote_images = !ws.block_external_images;
        }

        let email_folder = ws.selected_email_folder();
        let email_uid = env.id.clone();
        let attachments: Vec<AttachmentMeta> = self
            .cached_doc
            .as_ref()
            .map(|d| d.attachments.clone())
            .unwrap_or_default();
        let auth_results = self.cached_doc.as_ref().and_then(|d| d.auth_results.clone());
        let unsubscribe_info = self.cached_doc.as_ref().and_then(|d| d.unsubscribe.clone());
        let calendar_invite = self.cached_doc.as_ref().and_then(|d| d.calendar_invite.clone());
        let remote_image_count = self.cached_doc.as_ref().map(|d| d.remote_image_count).unwrap_or(0);
        let quoted_blocks = self
            .cached_doc
            .as_ref()
            .map(|d| d.quoted_blocks.clone())
            .unwrap_or_default();
        let all_folders = ws.folders.clone();
        let move_menu_open = self.move_menu_open;
        let show_quoted = ws.show_quoted_reply;
        let ws_snooze = self.workspace.clone();
        let ws_spam = self.workspace.clone();
        let ws_orig = self.workspace.clone();
        let ws_quote_toggle = self.workspace.clone();
        let ws_rsvp_yes = self.workspace.clone();
        let ws_rsvp_maybe = self.workspace.clone();
        let ws_rsvp_no = self.workspace.clone();

        let is_starred = ws.starred_uids.contains(&env.id);
        let is_unread = !env.is_read;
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
        let ws_toggle_read = self.workspace.clone();
        let ws_archive = self.workspace.clone();
        let ws_delete = self.workspace.clone();
        let ws_star = self.workspace.clone();

        let action_btn = |id: &'static str, ic: IconName, label: &'static str, destructive: bool| {
            let fg = if destructive {
                theme.danger
            } else {
                theme.text_secondary
            };
            h_flex()
                .id(id)
                .debug_selector(move || id.into())
                .h(px(26.))
                .px(px(8.))
                .gap(px(5.))
                .flex_shrink_0()
                .rounded(theme.radius_md)
                .bg(theme.surface_secondary)
                .border_1()
                .border_color(theme.border)
                .items_center()
                .cursor_pointer()
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .hover(move |s| {
                    s.bg(theme.nav_selected).text_color(if destructive {
                        theme.danger
                    } else {
                        theme.text_primary
                    })
                })
                .child(icon(ic, px(13.), fg))
                .child(label)
        };

        let reply_sc = ws.keybinds.display_shortcut(KeybindAction::Reply);
        let reply_all_sc = ws.keybinds.display_shortcut(KeybindAction::ReplyAll);
        let forward_sc = ws.keybinds.display_shortcut(KeybindAction::Forward);
        let toggle_read_sc = ws.keybinds.display_shortcut(KeybindAction::ToggleRead);
        let toggle_star_sc = ws.keybinds.display_shortcut(KeybindAction::ToggleStar);
        let archive_sc = ws.keybinds.display_shortcut(KeybindAction::Archive);
        let delete_sc = ws.keybinds.display_shortcut(KeybindAction::Delete);

        let find_open = ws.email_find_open;
        let find_query = ws.email_find_query.clone();
        let find_focused = ws.active_input == ActiveInput::FindInEmail;
        let find_matches = if find_open && !find_query.trim().is_empty() {
            self.cached_doc
                .as_ref()
                .map(|d| d.count_matches(&find_query))
                .unwrap_or(0)
        } else {
            0
        };
        let ws_find_focus = self.workspace.clone();
        let ws_find_all = self.workspace.clone();
        let ws_find_close = self.workspace.clone();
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
                            .child(SelectableText::new(
                                "viewer-raw-text",
                                SharedString::from(doc.raw_text.clone()),
                                Vec::new(),
                                Vec::new(),
                                selection_state.clone(),
                                selection_color,
                            )),
                    );
            } else if doc.blocks.is_empty() {
                body_view = body_view.child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.text_tertiary)
                        .child("(empty message)"),
                );
            } else {
                // Keep dark mode dark: only apply a light body_bg canvas when the active theme is light.
                let light_canvas_bg = if !theme.is_dark {
                    doc.body_bg.filter(|&c| rgb_luminance(c) > 0.62)
                } else {
                    None
                };
                let effective_lum = light_canvas_bg
                    .map(rgb_luminance)
                    .unwrap_or(theme.surface.l);
                if let Some(bg_hex) = light_canvas_bg {
                    body_view = body_view
                        .p(px(20.))
                        .rounded(theme.radius_lg)
                        .bg(rgb(bg_hex));
                }
                for (b_idx, block) in doc.blocks.iter().enumerate() {
                    body_view = body_view.child(render_rich_block(
                        block,
                        &format!("b{b_idx}"),
                        &theme,
                        self.show_remote_images,
                        effective_lum,
                        if find_open { &find_query } else { "" },
                        &selection_state,
                        selection_color,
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
                    .px(px(14.))
                    .gap(px(8.))
                    .items_center()
                    .justify_between()
                    .overflow_hidden()
                    .border_b_1()
                    .border_color(theme.hairline)
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .flex_shrink_0()
                            .child(
                                action_btn("btn-reply", IconName::Reply, "Reply", false)
                                    .tooltip(Tooltip::with_shortcut("Reply", reply_sc, &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_reply.update(cx, |w, cx| w.open_reply(false, cx));
                                    }),
                            )
                            .child(
                                action_btn("btn-reply-all", IconName::ReplyAll, "All", false)
                                    .tooltip(Tooltip::with_shortcut("Reply All", reply_all_sc, &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_reply_all.update(cx, |w, cx| w.open_reply(true, cx));
                                    }),
                            )
                            .child(
                                action_btn("btn-forward", IconName::Forward, "Fwd", false)
                                    .tooltip(Tooltip::with_shortcut("Forward", forward_sc, &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_forward.update(cx, |w, cx| w.open_forward(cx));
                                    }),
                            )
                            .when(has_active_selection, |this| {
                                let snapshot = selected_snapshot.clone();
                                this.child(
                                    div()
                                        .id("btn-copy-selection")
                                        .debug_selector(|| "btn-copy-selection".into())
                                        .h(px(26.))
                                        .px(px(9.))
                                        .rounded(theme.radius_md)
                                        .bg(theme.info.opacity(0.18))
                                        .border_1()
                                        .border_color(theme.info.opacity(0.45))
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .hover(|s| s.bg(theme.info.opacity(0.28)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                let text = this
                                                    .selected_text()
                                                    .or_else(|| snapshot.clone());
                                                if let Some(selected) = text {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                                        selected,
                                                    ));
                                                    this.workspace.update(cx, |w, cx| {
                                                        w.status_message =
                                                            "Copied to clipboard".into();
                                                        cx.notify();
                                                    });
                                                }
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child("Copy"),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .flex_shrink_0()
                            .when(remote_count > 0, |this| {
                                this.child(
                                    action_btn(
                                        "btn-toggle-images",
                                        IconName::Image,
                                        if show_remote { "Hide img" } else { "Images" },
                                        false,
                                    )
                                    .tooltip(Tooltip::text(
                                        if show_remote {
                                            "Hide remote images"
                                        } else {
                                            "Show remote images"
                                        },
                                        &theme,
                                    ))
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
                                        IconName::FileText,
                                        if show_raw { "Rich" } else { "Text" },
                                        false,
                                    )
                                    .tooltip(Tooltip::text(
                                        if show_raw {
                                            "Switch to rich view"
                                        } else {
                                            "Switch to plain text"
                                        },
                                        &theme,
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_raw_text = !this.show_raw_text;
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    div()
                                        .id("btn-open-browser")
                                        .debug_selector(|| "btn-open-browser".into())
                                        .w(px(26.))
                                        .h(px(26.))
                                        .flex_shrink_0()
                                        .rounded(theme.radius_md)
                                        .border_1()
                                        .border_color(theme.border)
                                        .bg(theme.surface_secondary)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.nav_selected))
                                        .tooltip(Tooltip::text("Open in Browser", &theme))
                                        .on_click(move |_, _, _| {
                                            if let Some(ref raw) = raw_for_browser {
                                                let html = RichDocument::build_browser_html(raw);
                                                let path = std::env::temp_dir()
                                                    .join("zem_preview_email.html");
                                                if std::fs::write(&path, html).is_ok() {
                                                    let _ = crate::open_external(path);
                                                }
                                            }
                                        })
                                        .child(icon(
                                            IconName::ExternalLink,
                                            px(13.),
                                            theme.text_secondary,
                                        )),
                                )
                            })
                            .child(
                                div()
                                    .id("btn-viewer-read")
                                    .debug_selector(|| "btn-viewer-read".into())
                                    .w(px(26.))
                                    .h(px(26.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .tooltip(Tooltip::with_shortcut(
                                        if is_unread {
                                            "Mark as Read"
                                        } else {
                                            "Mark as Unread"
                                        },
                                        toggle_read_sc,
                                        &theme,
                                    ))
                                    .on_click(move |_, _, cx| {
                                        ws_toggle_read.update(cx, |w, cx| {
                                            w.toggle_read_selected(cx);
                                        });
                                    })
                                    .child(icon(
                                        if is_unread {
                                            IconName::CircleDot
                                        } else {
                                            IconName::Circle
                                        },
                                        px(13.),
                                        if is_unread {
                                            theme.accent
                                        } else {
                                            theme.text_tertiary
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("btn-viewer-star")
                                    .debug_selector(|| "btn-viewer-star".into())
                                    .w(px(26.))
                                    .h(px(26.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .tooltip(Tooltip::with_shortcut(
                                        if is_starred {
                                            "Remove Star"
                                        } else {
                                            "Star Message"
                                        },
                                        toggle_star_sc,
                                        &theme,
                                    ))
                                    .on_click(move |_, _, cx| {
                                        ws_star.update(cx, |w, cx| {
                                            w.toggle_star(&uid_for_star, cx);
                                        });
                                    })
                                    .child(icon(
                                        if is_starred {
                                            IconName::StarFilled
                                        } else {
                                            IconName::Star
                                        },
                                        px(13.),
                                        if is_starred {
                                            theme.warning
                                        } else {
                                            theme.text_tertiary
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("btn-snooze")
                                    .debug_selector(|| "btn-snooze".into())
                                    .w(px(26.))
                                    .h(px(26.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .tooltip(Tooltip::text("Snooze 24h", &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_snooze.update(cx, |w, cx| w.snooze_selected(24, cx));
                                    })
                                    .child(icon(IconName::Refresh, px(13.), theme.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("btn-spam")
                                    .debug_selector(|| "btn-spam".into())
                                    .w(px(26.))
                                    .h(px(26.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .tooltip(Tooltip::with_shortcut("Report Spam", "!", &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_spam.update(cx, |w, cx| w.report_spam_selected(cx));
                                    })
                                    .child(icon(IconName::ShieldAlert, px(13.), theme.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("btn-show-original")
                                    .debug_selector(|| "btn-show-original".into())
                                    .w(px(26.))
                                    .h(px(26.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .tooltip(Tooltip::text("Show original (RFC 5322)", &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_orig.update(cx, |w, cx| w.open_show_original(cx));
                                    })
                                    .child(icon(IconName::FileText, px(13.), theme.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("viewer-move-btn")
                                    .debug_selector(|| "viewer-move-btn".into())
                                    .h(px(26.))
                                    .px(px(8.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(if move_menu_open {
                                        theme.accent
                                    } else {
                                        theme.border
                                    })
                                    .bg(if move_menu_open {
                                        theme.accent_soft
                                    } else {
                                        theme.surface_secondary
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .text_color(if move_menu_open {
                                        theme.accent
                                    } else {
                                        theme.text_secondary
                                    })
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.move_menu_open = !this.move_menu_open;
                                        cx.notify();
                                    }))
                                    .child("Move ▾"),
                            )
                            .child(
                                div()
                                    .id("btn-archive")
                                    .debug_selector(|| "btn-archive".into())
                                    .w(px(26.))
                                    .h(px(26.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .tooltip(Tooltip::with_shortcut("Archive", archive_sc, &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_archive.update(cx, |w, cx| w.archive_selected(cx));
                                    })
                                    .child(icon(IconName::Archive, px(13.), theme.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("btn-delete")
                                    .debug_selector(|| "btn-delete".into())
                                    .w(px(26.))
                                    .h(px(26.))
                                    .flex_shrink_0()
                                    .rounded(theme.radius_md)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.surface_secondary)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_selected))
                                    .tooltip(Tooltip::with_shortcut("Delete", delete_sc, &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_delete.update(cx, |w, cx| w.delete_selected(cx));
                                    })
                                    .child(icon(IconName::Trash, px(13.), theme.danger)),
                            ),
                    ),
            )
            // Inline Move-to-Folder strip
            .when(move_menu_open, |this| {
                let mut strip = h_flex()
                    .id("viewer-move-strip")
                    .w_full()
                    .px(px(14.))
                    .py(px(6.))
                    .gap(px(6.))
                    .flex_wrap()
                    .items_center()
                    .bg(theme.chrome)
                    .border_b_1()
                    .border_color(theme.hairline)
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_tertiary)
                            .child("Move to:"),
                    );
                for (f_idx, folder) in all_folders
                    .iter()
                    .filter(|f| !f.eq_ignore_ascii_case(&email_folder))
                    .enumerate()
                {
                    let target = folder.clone();
                    let label: SharedString = super::workspace::folder_display_name(folder).into();
                    let ws_mv = self.workspace.clone();
                    strip = strip.child(
                        div()
                            .id(("viewer-move-target", f_idx))
                            .debug_selector(move || format!("viewer-move-target-{f_idx}"))
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(theme.radius_sm)
                            .bg(theme.surface_secondary)
                            .border_1()
                            .border_color(theme.border)
                            .text_size(px(11.))
                            .text_color(theme.text_primary)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.nav_selected))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.move_menu_open = false;
                                ws_mv.update(cx, |w, cx| w.move_selected_email(&target, cx));
                            }))
                            .child(label),
                    );
                }
                this.child(strip)
            })
            // Inline Find-in-Email bar (Ctrl+F while reading a message)
            .when(find_open, |this| {
                let count_label: SharedString = if find_query.trim().is_empty() {
                    "".into()
                } else if find_matches == 1 {
                    "1 match".into()
                } else {
                    format!("{find_matches} matches").into()
                };
                this.child(
                    h_flex()
                        .w_full()
                        .h(px(36.))
                        .px(px(14.))
                        .gap(px(8.))
                        .items_center()
                        .justify_between()
                        .bg(theme.chrome)
                        .border_b_1()
                        .border_color(theme.hairline)
                        .child(
                            h_flex()
                                .id("email-find-input")
                                .flex_1()
                                .max_w(px(340.))
                                .h(px(26.))
                                .px(px(8.))
                                .gap(px(6.))
                                .items_center()
                                .rounded(theme.radius_md)
                                .bg(theme.surface_secondary)
                                .border_1()
                                .border_color(if find_focused {
                                    theme.accent
                                } else {
                                    theme.border
                                })
                                .cursor_text()
                                .on_click(move |_, _, cx| {
                                    ws_find_focus.update(cx, |w, cx| {
                                        w.input_selected_all = false;
                                        w.active_input = ActiveInput::FindInEmail;
                                        cx.notify();
                                    });
                                })
                                .child(icon(IconName::Search, px(13.), theme.text_tertiary))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(12.))
                                        .text_color(theme.text_primary)
                                        .child(Input::new(&self.find_input).appearance(false)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .items_center()
                                .when(!count_label.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(if find_matches > 0 {
                                                theme.text_secondary
                                            } else {
                                                theme.text_tertiary
                                            })
                                            .child(count_label),
                                    )
                                })
                                .child(
                                    div()
                                        .id("email-find-search-all")
                                        .debug_selector(|| "email-find-search-all".into())
                                        .px(px(7.))
                                        .py(px(3.))
                                        .rounded(theme.radius_sm)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.border)
                                        .cursor_pointer()
                                        .text_size(px(11.))
                                        .text_color(theme.text_secondary)
                                        .hover(|s| {
                                            s.bg(theme.nav_hover).text_color(theme.text_primary)
                                        })
                                        .tooltip(Tooltip::text("Search across all messages", &theme))
                                        .on_click(move |_, _, cx| {
                                            ws_find_all
                                                .update(cx, |w, cx| w.open_global_search(cx));
                                        })
                                        .child("Search all"),
                                )
                                .child(
                                    div()
                                        .id("email-find-close")
                                        .debug_selector(|| "email-find-close".into())
                                        .p(px(4.))
                                        .rounded(theme.radius_sm)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.nav_hover))
                                        .tooltip(Tooltip::with_shortcut("Close find", "Esc", &theme))
                                        .on_click(move |_, _, cx| {
                                            ws_find_close
                                                .update(cx, |w, cx| w.close_email_find(cx));
                                        })
                                        .child(icon(IconName::Close, px(12.), theme.text_tertiary)),
                                ),
                        ),
                )
            })
            // Scrollable message content wrapped in SelectableRegion for window-level drag selection
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(SelectableRegion::new(
                        v_flex()
                            .id("email-viewer-scroll")
                            .track_focus(&self.focus_handle)
                            .track_scroll(&self.scroll_handle)
                            .flex_1()
                            .overflow_y_scroll()
                            .cursor_text()
                            .px(px(28.))
                            .py(px(22.))
                            .gap(px(18.))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                let ks = &event.keystroke;
                                if ks.key.as_str() == "c"
                                    && (ks.modifiers.control || ks.modifiers.platform)
                                    && !ks.modifiers.alt
                                {
                                    if let Some(selected) = this.selected_text() {
                                        cx.write_to_clipboard(ClipboardItem::new_string(selected));
                                        this.workspace.update(cx, |ws, cx| {
                                            ws.status_message = "Copied to clipboard".into();
                                            cx.notify();
                                        });
                                        cx.stop_propagation();
                                    }
                                } else if ks.key.as_str() == "escape" && this.has_selection() {
                                    this.clear_selection(cx);
                                    cx.stop_propagation();
                                }
                            }))
                    // Subject + sender metadata header
                    .child(
                        v_flex()
                            .gap(px(14.))
                            .pb(px(16.))
                            .border_b_1()
                            .border_color(theme.hairline)
                            .child(
                                div()
                                    .debug_selector(|| "viewer-subject-wrap".into())
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(SelectableText::new(
                                        "viewer-subject",
                                        subject,
                                        Vec::new(),
                                        Vec::new(),
                                        selection_state.clone(),
                                        selection_color,
                                    )),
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
                                                                    .child(SelectableText::new(
                                                                        "viewer-sender-name",
                                                                        sender_name,
                                                                        Vec::new(),
                                                                        Vec::new(),
                                                                        selection_state.clone(),
                                                                        selection_color,
                                                                    )),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.))
                                                                    .text_color(theme.text_tertiary)
                                                                    .child(SelectableText::new(
                                                                        "viewer-sender-addr",
                                                                        SharedString::from(format!(
                                                                            "<{sender_addr}>"
                                                                        )),
                                                                        Vec::new(),
                                                                        Vec::new(),
                                                                        selection_state.clone(),
                                                                        selection_color,
                                                                    )),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .gap(px(8.))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.5))
                                                                    .text_color(theme.text_tertiary)
                                                                    .child(SelectableText::new(
                                                                        "viewer-to",
                                                                        SharedString::from(format!(
                                                                            "To: {to_text}"
                                                                        )),
                                                                        Vec::new(),
                                                                        Vec::new(),
                                                                        selection_state.clone(),
                                                                        selection_color,
                                                                    )),
                                                            )
                                                            .when(!cc_text.is_empty(), |this| {
                                                                this.child(
                                                                    div()
                                                                        .text_size(px(11.5))
                                                                        .text_color(theme.text_tertiary)
                                                                        .child(SelectableText::new(
                                                                            "viewer-cc",
                                                                            SharedString::from(
                                                                                format!("Cc: {cc_text}"),
                                                                            ),
                                                                            Vec::new(),
                                                                            Vec::new(),
                                                                            selection_state.clone(),
                                                                            selection_color,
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
                                            .child(SelectableText::new(
                                                "viewer-date",
                                                date_text,
                                                Vec::new(),
                                                Vec::new(),
                                                selection_state.clone(),
                                                selection_color,
                                            )),
                                    ),
                            ),
                    )
                    // Attachments bar (if any)
                    .when(!attachments.is_empty(), |this| {
                        let count = attachments.len();
                        let header_label: SharedString = if count == 1 {
                            "1 Attachment".into()
                        } else {
                            format!("{count} Attachments").into()
                        };
                        let mut cards = h_flex().flex_wrap().gap(px(8.));
                        for (card_i, att) in attachments.iter().enumerate() {
                            let ws_open = self.workspace.clone();
                            let ws_save = self.workspace.clone();
                            let folder_open = email_folder.clone();
                            let uid_open = email_uid.clone();
                            let name_open = att.filename.clone();
                            let idx_open = att.index;
                            let folder_save = email_folder.clone();
                            let uid_save = email_uid.clone();
                            let name_save = att.filename.clone();
                            let idx_save = att.index;

                            let att_icon = if att.mime.starts_with("image/") {
                                IconName::Image
                            } else if att.mime == "application/pdf"
                                || att.mime.starts_with("text/")
                                || att.mime.contains("document")
                                || att.mime.contains("word")
                                || att.mime.contains("sheet")
                            {
                                IconName::FileText
                            } else {
                                IconName::Attach
                            };
                            let size_label: SharedString = format_file_size(att.size_bytes).into();
                            let name_label: SharedString = att.filename.clone().into();
                            let open_tip = format!("Open {}", att.filename);

                            cards = cards.child(
                                h_flex()
                                    .id(("email-attachment-card", card_i))
                                    .debug_selector(move || format!("email-attachment-card-{card_i}"))
                                    .max_w(px(280.))
                                    .h(px(36.))
                                    .pl(px(10.))
                                    .pr(px(6.))
                                    .gap(px(8.))
                                    .items_center()
                                    .rounded(theme.radius_md)
                                    .bg(theme.surface_secondary)
                                    .border_1()
                                    .border_color(theme.border)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.nav_hover))
                                    .tooltip(Tooltip::text(open_tip, &theme))
                                    .on_click(move |_, _, cx| {
                                        ws_open.update(cx, |w, cx| {
                                            w.download_attachment(
                                                folder_open.clone(),
                                                uid_open.clone(),
                                                idx_open,
                                                name_open.clone(),
                                                true,
                                                cx,
                                            );
                                        });
                                    })
                                    .child(icon(att_icon, px(14.), theme.text_secondary))
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(px(1.))
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .truncate()
                                                    .child(name_label),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.))
                                                    .text_color(theme.text_tertiary)
                                                    .child(size_label),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id(("email-attachment-save", card_i))
                                            .debug_selector(move || format!("email-attachment-save-{card_i}"))
                                            .w(px(24.))
                                            .h(px(24.))
                                            .flex_shrink_0()
                                            .rounded(theme.radius_sm)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.nav_selected))
                                            .tooltip(Tooltip::text("Save to Downloads", &theme))
                                            .on_click(move |_, _, cx| {
                                                cx.stop_propagation();
                                                ws_save.update(cx, |w, cx| {
                                                    w.download_attachment(
                                                        folder_save.clone(),
                                                        uid_save.clone(),
                                                        idx_save,
                                                        name_save.clone(),
                                                        false,
                                                        cx,
                                                    );
                                                });
                                            })
                                            .child(icon(
                                                IconName::Download,
                                                px(13.),
                                                theme.text_secondary,
                                            )),
                                    ),
                            );
                        }

                        this.child(
                            v_flex()
                                .id("email-attachments-bar")
                                .w_full()
                                .gap(px(8.))
                                .pb(px(14.))
                                .border_b_1()
                                .border_color(theme.hairline)
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(icon(IconName::Attach, px(13.), theme.text_tertiary))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.text_secondary)
                                                .child(header_label),
                                        ),
                                )
                                .child(cards),
                        )
                    })
                    // Authentication-Results / List-Unsubscribe / External Image Block banners
                    .when_some(auth_results, |this, auth| {
                        let verified = auth.is_verified();
                        let summary = format!(
                            "SPF: {}  ·  DKIM: {}  ·  DMARC: {}",
                            auth.spf.as_deref().unwrap_or("—"),
                            auth.dkim.as_deref().unwrap_or("—"),
                            auth.dmarc.as_deref().unwrap_or("—"),
                        );
                        this.child(
                            h_flex()
                                .id("auth-results-pill")
                                .px(px(10.))
                                .py(px(5.))
                                .gap(px(8.))
                                .items_center()
                                .rounded(theme.radius_md)
                                .bg(theme.surface_secondary)
                                .border_1()
                                .border_color(theme.hairline)
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if verified {
                                            theme.accent
                                        } else {
                                            theme.text_tertiary
                                        })
                                        .child(if verified { "Verified sender" } else { "Unverified" }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(theme.text_tertiary)
                                        .child(summary),
                                ),
                        )
                    })
                    .when_some(unsubscribe_info, |this, unsub| {
                        let target_url = unsub.http_url.or(unsub.mailto);
                        this.when_some(target_url, |this, url| {
                            this.child(
                                h_flex()
                                    .id("unsubscribe-banner")
                                    .px(px(12.))
                                    .py(px(7.))
                                    .justify_between()
                                    .items_center()
                                    .rounded(theme.radius_md)
                                    .bg(theme.surface_secondary)
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_secondary)
                                            .child(if unsub.one_click_post {
                                                "Mailing list supports one-click unsubscribe (RFC 8058)"
                                            } else {
                                                "This message is from a mailing list"
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("btn-unsubscribe")
                                            .debug_selector(|| "btn-unsubscribe".into())
                                            .px(px(9.))
                                            .py(px(3.))
                                            .rounded(theme.radius_sm)
                                            .bg(theme.accent_soft)
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.accent)
                                            .cursor_pointer()
                                            .on_click(move |_, _, _| {
                                                let _ = crate::open_external(&url);
                                            })
                                            .child("Unsubscribe"),
                                    ),
                            )
                        })
                    })
                    .when(!self.show_remote_images && remote_image_count > 0, |this| {
                        this.child(
                            h_flex()
                                .id("remote-images-blocked-banner")
                                .px(px(12.))
                                .py(px(7.))
                                .justify_between()
                                .items_center()
                                .rounded(theme.radius_md)
                                .bg(theme.surface_secondary)
                                .border_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.text_secondary)
                                        .child(format!("{remote_image_count} external image(s) hidden to protect privacy")),
                                )
                                .child(
                                    div()
                                        .id("btn-display-remote-images")
                                        .debug_selector(|| "btn-display-remote-images".into())
                                        .px(px(9.))
                                        .py(px(3.))
                                        .rounded(theme.radius_sm)
                                        .bg(theme.accent_soft)
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.accent)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_remote_images = true;
                                            cx.notify();
                                        }))
                                        .child("Display images"),
                                ),
                        )
                    })
                    .when_some(calendar_invite, |this, inv| {
                        let summary = inv.summary.clone();
                        let when = format!(
                            "{}{}",
                            inv.dtstart,
                            inv.location
                                .as_deref()
                                .map(|l| format!(" · {l}"))
                                .unwrap_or_default()
                        );
                        let subj_yes = format!("Accepted: {}", inv.summary);
                        let subj_maybe = format!("Tentative: {}", inv.summary);
                        let subj_no = format!("Declined: {}", inv.summary);
                        let org = inv.organizer.unwrap_or_default();
                        let org_y = org.clone();
                        let org_m = org.clone();
                        let org_n = org;
                        this.child(
                            v_flex()
                                .id("ics-invite-card")
                                .p(px(12.))
                                .gap(px(8.))
                                .rounded(theme.radius_md)
                                .bg(theme.surface_secondary)
                                .border_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(format!("Calendar Invite: {summary}")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(theme.text_tertiary)
                                        .child(when),
                                )
                                .child(
                                    h_flex()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .id("ics-accept")
                                                .debug_selector(|| "ics-accept".into())
                                                .px(px(10.))
                                                .py(px(4.))
                                                .rounded(theme.radius_sm)
                                                .bg(theme.accent_soft)
                                                .text_size(px(11.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.accent)
                                                .cursor_pointer()
                                                .on_click(move |_, _, cx| {
                                                    ws_rsvp_yes.update(cx, |w, cx| {
                                                        w.status_message = format!("RSVP Yes ({subj_yes} -> {org_y})");
                                                        cx.notify();
                                                    });
                                                })
                                                .child("Yes"),
                                        )
                                        .child(
                                            div()
                                                .id("ics-maybe")
                                                .debug_selector(|| "ics-maybe".into())
                                                .px(px(10.))
                                                .py(px(4.))
                                                .rounded(theme.radius_sm)
                                                .bg(theme.surface)
                                                .border_1()
                                                .border_color(theme.border)
                                                .text_size(px(11.))
                                                .text_color(theme.text_secondary)
                                                .cursor_pointer()
                                                .on_click(move |_, _, cx| {
                                                    ws_rsvp_maybe.update(cx, |w, cx| {
                                                        w.status_message = format!("RSVP Maybe ({subj_maybe} -> {org_m})");
                                                        cx.notify();
                                                    });
                                                })
                                                .child("Maybe"),
                                        )
                                        .child(
                                            div()
                                                .id("ics-decline")
                                                .debug_selector(|| "ics-decline".into())
                                                .px(px(10.))
                                                .py(px(4.))
                                                .rounded(theme.radius_sm)
                                                .bg(theme.surface)
                                                .border_1()
                                                .border_color(theme.border)
                                                .text_size(px(11.))
                                                .text_color(theme.danger)
                                                .cursor_pointer()
                                                .on_click(move |_, _, cx| {
                                                    ws_rsvp_no.update(cx, |w, cx| {
                                                        w.status_message = format!("RSVP No ({subj_no} -> {org_n})");
                                                        cx.notify();
                                                    });
                                                })
                                                .child("No"),
                                        ),
                                ),
                        )
                    })
                    // Message body (constrained to a comfortable reading column)
                    .child(
                        v_flex()
                            .debug_selector(|| "viewer-body-wrap".into())
                            .w_full()
                            .max_w(px(680.))
                            .child(body_view),
                    )
                    // Collapsible quoted reply chain (`•••`)
                    .when(!quoted_blocks.is_empty(), |this| {
                        let count = quoted_blocks.len();
                        let mut qbox = v_flex().gap(px(6.));
                        if show_quoted {
                            for (qi, qb) in quoted_blocks.iter().enumerate() {
                                if let RichBlock::Quote { text } = qb {
                                    qbox = qbox.child(
                                        div()
                                            .id(("quoted-block", qi))
                                            .pl(px(10.))
                                            .border_l_2()
                                            .border_color(theme.border)
                                            .text_size(px(12.))
                                            .text_color(theme.text_tertiary)
                                            .child(SelectableText::new(
                                                SharedString::from(format!("quoted-text-{qi}")),
                                                SharedString::from(text.clone()),
                                                Vec::new(),
                                                Vec::new(),
                                                selection_state.clone(),
                                                selection_color,
                                            )),
                                    );
                                }
                            }
                        }
                        this.child(
                            v_flex()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .id("btn-toggle-quoted")
                                        .debug_selector(|| "btn-toggle-quoted".into())
                                        .w(px(36.))
                                        .h(px(20.))
                                        .rounded(theme.radius_sm)
                                        .bg(theme.surface_secondary)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(11.))
                                        .text_color(theme.text_secondary)
                                        .cursor_pointer()
                                        .tooltip(Tooltip::text(
                                            if show_quoted {
                                                "Hide quoted text".to_string()
                                            } else {
                                                format!("Show {count} quoted block(s)")
                                            },
                                            &theme,
                                        ))
                                        .on_click(move |_, _, cx| {
                                            ws_quote_toggle.update(cx, |w, cx| {
                                                w.show_quoted_reply = !w.show_quoted_reply;
                                                cx.notify();
                                            });
                                        })
                                        .child("•••"),
                                )
                                .when(show_quoted, |s| s.child(qbox)),
                        )
                    })
                            .with_animation(
                                viewer_anim_id,
                                Animation::new(std::time::Duration::from_millis(110))
                                    .with_easing(ease_in_out),
                                |el, delta| el.opacity(delta).mt(px(6.0 * (1.0 - delta))),
                            ),
                        selection_state.clone(),
                        self.focus_handle.clone(),
                        cx.entity_id(),
                    )),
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

fn rgb_saturation(hex: u32) -> f32 {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    r.max(g).max(b) - r.min(g).min(b)
}

/// Adapt an email card's background & border colors for dark/light themes.
/// In dark mode, light neutral/pastel backgrounds (`#FFFFFF`, `#F5F5F5`, etc.) and light
/// neutral borders (`#DADCE0`) invert to theme surfaces while saturated brand colors stay intact.
pub fn adapt_email_card_colors(
    bg_color: Option<u32>,
    border_color: Option<u32>,
    parent_lum: f32,
    theme: &Theme,
) -> (Hsla, f32, Hsla) {
    let (card_bg, inner_lum): (Hsla, f32) = if let Some(bg_hex) = bg_color {
        let lum = rgb_luminance(bg_hex);
        let sat = rgb_saturation(bg_hex);
        if theme.is_dark && ((lum > 0.55 && sat < 0.25) || lum > 0.78) {
            (theme.surface_secondary, theme.surface_secondary.l)
        } else {
            (rgb(bg_hex).into(), lum)
        }
    } else if !theme.is_dark && parent_lum > 0.62 {
        (transparent_black(), parent_lum)
    } else {
        (theme.surface_secondary, theme.surface_secondary.l)
    };

    let card_border: Hsla = match border_color {
        Some(c) if theme.is_dark && rgb_luminance(c) > 0.55 && rgb_saturation(c) < 0.25 => {
            theme.border
        }
        Some(c) => rgb(c).into(),
        None => theme.border,
    };

    (card_bg, inner_lum, card_border)
}

/// Choose a legible text color against `bg_lum` (0.0 dark .. 1.0 light).
/// Inverts dark/medium neutral grays on dark backgrounds while preserving saturated accents.
pub fn pick_legible_text_color(email_color: Option<u32>, bg_lum: f32, default_fg: Hsla) -> Hsla {
    if let Some(c) = email_color {
        let fg_lum = rgb_luminance(c);
        let sat = rgb_saturation(c);
        if bg_lum < 0.35 && sat < 0.15 && fg_lum < 0.55 {
            if fg_lum < 0.22 {
                return if default_fg.l < 0.45 {
                    rgb(0xF0F2F5).into()
                } else {
                    default_fg
                };
            }
            let lifted_l = (1.0 - fg_lum).clamp(0.62, 0.85);
            return hsla(0.0, 0.0, lifted_l, 1.0);
        }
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
    find_query: &str,
    selection_state: &Rc<RefCell<TextSelectionState>>,
    selection_color: Hsla,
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
                .child(render_plain_with_find(
                    text,
                    &format!("h-{id_prefix}"),
                    theme,
                    find_query,
                    selection_state,
                    selection_color,
                ));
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
                    find_query,
                    selection_state,
                    selection_color,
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
            .child(render_plain_with_find(
                text,
                &format!("q-{id_prefix}"),
                theme,
                find_query,
                selection_state,
                selection_color,
            ))
            .into_any_element(),
        RichBlock::ListItem {
            text,
            spans,
            ordered_index,
        } => {
            let marker: SharedString = match ordered_index {
                Some(n) => format!("{n}.").into(),
                None => "•".into(),
            };
            h_flex()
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
                        .child(marker),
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
                            find_query,
                            selection_state,
                            selection_color,
                        )),
                )
                .into_any_element()
        }
        RichBlock::CodeBlock { text } => div()
            .p(px(10.))
            .rounded(theme.radius_md)
            .bg(theme.background)
            .border_1()
            .border_color(theme.hairline)
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(theme.text_secondary)
            .child(render_plain_with_find(
                text,
                &format!("code-{id_prefix}"),
                theme,
                find_query,
                selection_state,
                selection_color,
            ))
            .into_any_element(),
        RichBlock::Link {
            label,
            url,
            is_button,
            bg_color,
            text_color,
            align,
            border_radius,
        } => {
            let target_url = url.clone();
            if *is_button {
                let is_light_neutral_btn = bg_color
                    .is_some_and(|c| rgb_luminance(c) > 0.80 && rgb_saturation(c) < 0.20);
                let (btn_bg, btn_fg): (Hsla, Hsla) = if let Some(bg_hex) = bg_color {
                    if theme.is_dark && is_light_neutral_btn {
                        (
                            theme.surface_secondary,
                            pick_legible_text_color(*text_color, theme.surface_secondary.l, theme.text_primary),
                        )
                    } else {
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
                    }
                } else {
                    (theme.accent, theme.accent_foreground)
                };
                let is_light_btn = is_light_neutral_btn || bg_color.is_some_and(|c| rgb_luminance(c) > 0.85);
                let btn_radius = border_radius
                    .map(|r| px(r.clamp(0.0, 999.0)))
                    .unwrap_or(theme.radius_md);
                let mut btn = h_flex()
                    .id(SharedString::from(format!("rich-link-{id_prefix}")))
                    .h(px(32.))
                    .px(px(14.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(btn_radius)
                    .bg(btn_bg)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .on_click(move |_, _, _| {
                        let _ = crate::open_external(&target_url);
                    })
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(btn_fg)
                            .child(SharedString::from(label.clone())),
                    );
                if is_light_btn {
                    btn = btn.border_1().border_color(theme.border);
                }
                align_h_flex(*align)
                    .pt(px(2.))
                    .child(btn)
                    .into_any_element()
            } else {
                let link_fg = pick_legible_text_color(*text_color, bg_lum, theme.accent);
                let hover_bg = theme.nav_hover;
                let base_highlights = vec![(
                    0..label.len(),
                    HighlightStyle {
                        color: Some(link_fg),
                        underline: Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(link_fg),
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                )];
                let merged = merge_search_highlights(
                    label,
                    &base_highlights,
                    find_query,
                    theme.warning,
                    rgb(0x111111).into(),
                );
                let links = if label.is_empty() {
                    Vec::new()
                } else {
                    vec![(0..label.len(), target_url)]
                };
                let mut el = div()
                    .id(SharedString::from(format!("rich-link-{id_prefix}")))
                    .w_full()
                    .min_w_0()
                    .py(px(2.))
                    .rounded(theme.radius_sm)
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(link_fg)
                    .hover(move |s| s.bg(hover_bg))
                    .child(SelectableText::new(
                        SharedString::from(format!("rich-link-text-{id_prefix}")),
                        SharedString::from(label.clone()),
                        merged,
                        links,
                        selection_state.clone(),
                        selection_color,
                    ));
                if *align == TextAlign::Center {
                    el = el.text_center();
                } else if *align == TextAlign::Right {
                    el = el.text_right();
                }
                el.into_any_element()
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
                            let _ = crate::open_external(&url);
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
        RichBlock::Row { cells, align } => {
            let is_compact_media_cell = |cell_blocks: &[RichBlock]| -> bool {
                cell_blocks.len() == 1
                    && match &cell_blocks[0] {
                        RichBlock::Image { width, height, .. } => {
                            width.map_or(true, |w| w <= 160.0)
                                && height.map_or(true, |h| h <= 140.0)
                        }
                        RichBlock::Paragraph { text, .. } => text.chars().count() <= 4,
                        _ => false,
                    }
            };
            let all_compact = cells.iter().all(|c| is_compact_media_cell(c));
            let all_centered = *align == TextAlign::Center
                || cells.iter().all(|c| {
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
                c.len() > 1
                    || c.iter().any(|b| match b {
                        RichBlock::Paragraph { text, .. } | RichBlock::ListItem { text, .. } => {
                            text.len() > 48
                        }
                        RichBlock::Link { label, .. } => label.len() > 48,
                        _ => false,
                    })
            });
            let tight_center_row = all_centered && !has_multiline_text;
            let mut row = if tight_center_row {
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .gap(px(if all_compact { 14. } else { 8. }))
            } else if has_multiline_text {
                h_flex()
                    .w_full()
                    .flex_shrink_0()
                    .items_start()
                    .gap(px(14.))
            } else {
                h_flex()
                    .w_full()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(12.))
            };
            for (c_idx, cell_blocks) in cells.iter().enumerate() {
                let is_narrow_cell = is_compact_media_cell(cell_blocks);
                let mut col = if tight_center_row {
                    v_flex().flex_shrink_0().whitespace_nowrap().gap(px(4.))
                } else if is_narrow_cell {
                    v_flex().flex_shrink_0().gap(px(4.))
                } else {
                    v_flex().flex_1().min_w_0().gap(px(4.))
                };
                for (i_idx, inner) in cell_blocks.iter().enumerate() {
                    if tight_center_row {
                        if let RichBlock::Paragraph {
                            text,
                            spans,
                            text_color,
                            ..
                        } = inner
                        {
                            let fg =
                                pick_legible_text_color(*text_color, bg_lum, theme.text_primary);
                            col = col.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(13.))
                                    .line_height(px(20.))
                                    .text_color(fg)
                                    .child(render_rich_text(
                                        text,
                                        spans,
                                        &format!("p-{id_prefix}-r{c_idx}-{i_idx}"),
                                        theme,
                                        bg_lum,
                                        find_query,
                                        selection_state,
                                        selection_color,
                                    )),
                            );
                            continue;
                        }
                    }
                    col = col.child(render_rich_block(
                        inner,
                        &format!("{id_prefix}-r{c_idx}-{i_idx}"),
                        theme,
                        show_remote_images,
                        bg_lum,
                        find_query,
                        selection_state,
                        selection_color,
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
            let (card_bg, inner_lum, card_border) =
                adapt_email_card_colors(*bg_color, *border_color, bg_lum, theme);

            let is_compact_badge = children.len() == 1
                && matches!(
                    &children[0],
                    RichBlock::Row { cells, .. }
                        if cells.len() == 2
                            && cells[0].len() == 1
                            && matches!(cells[0][0], RichBlock::Image { width: Some(w), .. } if w <= 24.0)
                            && cells[1].len() == 1
                            && matches!(&cells[1][0], RichBlock::Paragraph { text, .. } if text.len() <= 56)
                );

            let mut card = v_flex()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .gap(px(8.))
                .rounded(px(*radius))
                .bg(card_bg)
                .border_1()
                .border_color(card_border);
            card = if is_compact_badge {
                card.px(px(10.)).py(px(6.))
            } else {
                card.p(px(14.))
            };

            for (c_idx, child) in children.iter().enumerate() {
                card = card.child(render_rich_block(
                    child,
                    &format!("{id_prefix}-c{c_idx}"),
                    theme,
                    show_remote_images,
                    inner_lum,
                    find_query,
                    selection_state,
                    selection_color,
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

/// Merge search match highlights into existing sorted, non-overlapping `base` highlights.
pub fn merge_search_highlights(
    text: &str,
    base: &[(std::ops::Range<usize>, HighlightStyle)],
    query: &str,
    match_bg: Hsla,
    match_fg: Hsla,
) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let matches = find_case_insensitive_ranges(text, query);
    if matches.is_empty() {
        return base.to_vec();
    }

    let mut boundaries: Vec<usize> = Vec::with_capacity(base.len() * 2 + matches.len() * 2);
    for (r, _) in base {
        if r.start < r.end && r.end <= text.len() {
            boundaries.push(r.start);
            boundaries.push(r.end);
        }
    }
    for m in &matches {
        boundaries.push(m.start);
        boundaries.push(m.end);
    }
    boundaries.sort_unstable();
    boundaries.dedup();

    let mut out = Vec::new();
    for win in boundaries.windows(2) {
        let (s, e) = (win[0], win[1]);
        if s >= e {
            continue;
        }
        let base_hs = base
            .iter()
            .find(|(r, _)| r.start <= s && e <= r.end)
            .map(|(_, hs)| *hs);
        let is_match = matches.iter().any(|m| m.start <= s && e <= m.end);

        if is_match {
            let mut hs = base_hs.unwrap_or_default();
            hs.background_color = Some(match_bg);
            hs.color = Some(match_fg);
            out.push((s..e, hs));
        } else if let Some(hs) = base_hs {
            out.push((s..e, hs));
        }
    }
    out
}

fn render_plain_with_find(
    text: &str,
    id: &str,
    theme: &Theme,
    find_query: &str,
    selection_state: &Rc<RefCell<TextSelectionState>>,
    selection_color: Hsla,
) -> AnyElement {
    let matches = find_case_insensitive_ranges(text, find_query);
    let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = if matches.is_empty() {
        Vec::new()
    } else {
        let hs = HighlightStyle {
            background_color: Some(theme.warning),
            color: Some(rgb(0x111111).into()),
            ..Default::default()
        };
        matches.into_iter().map(|r| (r, hs)).collect()
    };
    SelectableText::new(
        SharedString::from(id.to_string()),
        SharedString::from(text.to_string()),
        highlights,
        Vec::new(),
        selection_state.clone(),
        selection_color,
    )
    .into_any_element()
}

/// Render a paragraph/list item with inline bold, italic, color, clickable links, and mouse text selection.
#[allow(clippy::too_many_arguments)]
fn render_rich_text(
    text: &str,
    spans: &[InlineSpan],
    id: &str,
    theme: &Theme,
    bg_lum: f32,
    find_query: &str,
    selection_state: &Rc<RefCell<TextSelectionState>>,
    selection_color: Hsla,
) -> AnyElement {
    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let mut links: Vec<(std::ops::Range<usize>, String)> = Vec::new();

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
            links.push((span.start..span.end, url.clone()));
        } else if let Some(c) = span.color {
            let fg = pick_legible_text_color(Some(c), bg_lum, theme.text_primary);
            hs.color = Some(fg);
        }
        highlights.push((span.start..span.end, hs));
    }

    let merged = merge_search_highlights(
        text,
        &highlights,
        find_query,
        theme.warning,
        rgb(0x111111).into(),
    );

    SelectableText::new(
        SharedString::from(id.to_string()),
        SharedString::from(text.to_string()),
        merged,
        links,
        selection_state.clone(),
        selection_color,
    )
    .into_any_element()
}



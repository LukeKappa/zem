use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine as _;
use ego_tree::NodeRef;
use gpui::{Image, ImageFormat};
use scraper::node::Element;
use scraper::{Html, Node};
use serde::{Deserialize, Serialize};

use crate::backend::gmail_api::{
    AuthResultsSummary, CalendarInvite, UnsubscribeInfo, normalize_gmail_address,
};
use crate::backend::types::{EnvelopeSummary, NudgeItem};

pub const RICH_PAYLOAD_PREFIX: &str = "<!--ZEM_RICH_V1-->\n";

/// Maximum number of inline CID images serialized per message.
pub const MAX_INLINE_IMAGES: usize = 8;
/// Maximum raw bytes per inline CID image (768 KiB).
pub const MAX_INLINE_IMAGE_BYTES: usize = 768 * 1024;
/// Maximum rendered top-level blocks in `EmailViewer` to keep layout fast and RAM flat.
pub const MAX_RICH_BLOCKS: usize = 250;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InlineImageData {
    /// Content-ID without angle brackets (lowercased), or attachment filename.
    pub cid: String,
    pub mime: String,
    pub base64: String,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    /// 0-based index in `mail_parser::Message::attachments()` for on-demand download.
    pub index: usize,
    /// Display filename (sanitized fallback if omitted by sender).
    pub filename: String,
    /// Lowercased MIME type (e.g. `"application/pdf"`, `"image/png"`).
    pub mime: String,
    /// Exact raw byte length of the attachment.
    pub size_bytes: usize,
    /// Optional normalized Content-ID.
    #[serde(default)]
    pub content_id: Option<String>,
}

/// Human-readable byte size formatting for attachment pills (e.g. `"842 B"`, `"14.2 KB"`, `"2.4 MB"`).
pub fn format_file_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RichEmailPayload {
    pub html: Option<String>,
    pub text: Option<String>,
    #[serde(default)]
    pub inline_images: Vec<InlineImageData>,
    #[serde(default)]
    pub attachments: Vec<AttachmentMeta>,
    /// True once extracted by a version of Zem that records attachment metadata.
    /// Older cached payloads deserialize as `false` so online refreshes backfill attachments.
    #[serde(default)]
    pub attachments_parsed: bool,
    #[serde(default)]
    pub auth_results: Option<AuthResultsSummary>,
    #[serde(default)]
    pub unsubscribe: Option<UnsubscribeInfo>,
    #[serde(default)]
    pub calendar_invite: Option<CalendarInvite>,
}

impl RichEmailPayload {
    pub fn encode(&self) -> String {
        match serde_json::to_string(self) {
            Ok(json) => format!("{RICH_PAYLOAD_PREFIX}{json}"),
            Err(_) => self.text.clone().unwrap_or_default(),
        }
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let rest = raw.strip_prefix(RICH_PAYLOAD_PREFIX)?;
        serde_json::from_str::<Self>(rest).ok()
    }
}

#[derive(Clone, Debug)]
pub enum RichImageSource {
    /// Decoded in-memory GPUI image (from `cid:` MIME part or `data:image/...;base64,`).
    Embedded(Arc<Image>),
    /// Remote HTTP/HTTPS image URL.
    Remote(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InlineStyle {
    pub bg_color: Option<u32>,
    pub text_color: Option<u32>,
    pub border_color: Option<u32>,
    pub border_radius: Option<f32>,
    pub align: Option<TextAlign>,
    pub bold: bool,
    pub font_size: Option<f32>,
    pub no_underline: bool,
    pub is_block: bool,
    pub has_top_divider: bool,
    pub has_bottom_divider: bool,
}

/// A styled / clickable byte range within a `Paragraph` or `ListItem` string.
/// Ranges are guaranteed to be sorted, non-overlapping UTF-8 char boundaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSpan {
    pub start: usize,
    pub end: usize,
    pub bold: bool,
    pub italic: bool,
    pub link_url: Option<String>,
    pub color: Option<u32>,
    pub no_underline: bool,
}

#[derive(Clone, Debug)]
pub enum RichBlock {
    Heading {
        level: u8,
        text: String,
        align: TextAlign,
        text_color: Option<u32>,
    },
    Paragraph {
        text: String,
        spans: Vec<InlineSpan>,
        align: TextAlign,
        bold: bool,
        text_color: Option<u32>,
    },
    Quote {
        text: String,
    },
    ListItem {
        text: String,
        spans: Vec<InlineSpan>,
        ordered_index: Option<usize>,
    },
    CodeBlock {
        text: String,
    },
    Link {
        label: String,
        url: String,
        is_button: bool,
        bg_color: Option<u32>,
        text_color: Option<u32>,
        align: TextAlign,
        border_radius: Option<f32>,
    },
    Image {
        source: RichImageSource,
        alt: String,
        width: Option<f32>,
        height: Option<f32>,
        href: Option<String>,
        align: TextAlign,
        border_radius: Option<f32>,
    },
    /// Horizontal multi-column row (e.g. compact `<tr>` with 2–4 `<td>` cells such as icon + text or side-by-side actions).
    Row {
        cells: Vec<Vec<RichBlock>>,
        align: TextAlign,
    },
    /// Styled container card (e.g. bordered or shaded `<div>`/`<table>`/`<td>` panel).
    Card {
        children: Vec<RichBlock>,
        bg_color: Option<u32>,
        border_color: Option<u32>,
        radius: f32,
    },
    Divider,
}

#[derive(Clone, Debug)]
pub struct RichDocument {
    pub blocks: Vec<RichBlock>,
    pub quoted_blocks: Vec<RichBlock>,
    pub raw_text: String,
    pub raw_html: Option<String>,
    pub body_bg: Option<u32>,
    pub remote_image_count: usize,
    pub inline_image_count: usize,
    pub attachments: Vec<AttachmentMeta>,
    pub auth_results: Option<AuthResultsSummary>,
    pub unsubscribe: Option<UnsubscribeInfo>,
    pub calendar_invite: Option<CalendarInvite>,
    pub truncated: bool,
}

impl RichDocument {
    /// Parse either a `<!--ZEM_RICH_V1-->` payload or a plain-text / raw HTML string.
    pub fn parse(raw: &str) -> Self {
        if let Some(payload) = RichEmailPayload::decode(raw) {
            let mut cid_map: HashMap<String, Arc<Image>> = HashMap::new();
            let mut extra_images: Vec<(String, Arc<Image>)> = Vec::new();

            for item in &payload.inline_images {
                if let Some(img) = decode_base64_image(&item.mime, &item.base64) {
                    let key = normalize_cid(&item.cid);
                    if !key.is_empty() {
                        cid_map.insert(key, img.clone());
                    }
                    if let Some(ref name) = item.filename {
                        extra_images.push((name.clone(), img));
                    }
                }
            }

            let raw_text = payload
                .text
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| {
                    payload
                        .html
                        .as_deref()
                        .map(html_to_plain_text)
                        .unwrap_or_default()
                });

            if let Some(ref html) = payload.html {
                let mut doc = parse_html_to_document(html, &cid_map, &raw_text);
                doc.raw_html = Some(html.clone());
                doc.attachments = payload.attachments;
                doc.auth_results = payload.auth_results;
                doc.unsubscribe = payload.unsubscribe;
                doc.calendar_invite = payload.calendar_invite;
                split_trailing_quotes(&mut doc);
                if doc.inline_image_count == 0 && !extra_images.is_empty() {
                    for (name, img) in extra_images.into_iter().take(4) {
                        doc.inline_image_count += 1;
                        doc.blocks.push(RichBlock::Image {
                            source: RichImageSource::Embedded(img),
                            alt: name,
                            width: None,
                            height: None,
                            href: None,
                            align: TextAlign::Left,
                            border_radius: None,
                        });
                    }
                }
                return doc;
            }

            let mut doc = parse_plain_text_document(&raw_text);
            doc.attachments = payload.attachments;
            doc.auth_results = payload.auth_results;
            doc.unsubscribe = payload.unsubscribe;
            doc.calendar_invite = payload.calendar_invite;
            split_trailing_quotes(&mut doc);
            for (name, img) in extra_images.into_iter().take(4) {
                doc.inline_image_count += 1;
                doc.blocks.push(RichBlock::Image {
                    source: RichImageSource::Embedded(img),
                    alt: name,
                    width: None,
                    height: None,
                    href: None,
                    align: TextAlign::Left,
                    border_radius: None,
                });
            }
            return doc;
        }

        let trimmed = raw.trim_start();
        if trimmed.starts_with("<!DOCTYPE")
            || trimmed.starts_with("<!doctype")
            || trimmed.starts_with("<html")
            || trimmed.starts_with("<HTML")
        {
            let plain = html_to_plain_text(raw);
            let mut doc = parse_html_to_document(raw, &HashMap::new(), &plain);
            doc.raw_html = Some(raw.to_string());
            return doc;
        }

        parse_plain_text_document(raw)
    }

    /// Build a standalone HTML document with `cid:` images inlined as `data:` URIs for browser viewing.
    pub fn build_browser_html(raw: &str) -> String {
        if let Some(payload) = RichEmailPayload::decode(raw) {
            if let Some(mut html) = payload.html {
                for img in &payload.inline_images {
                    let cid = normalize_cid(&img.cid);
                    if !cid.is_empty() {
                        let data_uri = format!("data:{};base64,{}", img.mime, img.base64);
                        html = html.replace(&format!("cid:{cid}"), &data_uri);
                        html = html.replace(&format!("CID:{cid}"), &data_uri);
                    }
                }
                return html;
            }
            let text = payload.text.unwrap_or_default();
            return format!(
                "<!doctype html><html><meta charset=\"utf-8\"><body style=\"font-family:system-ui,sans-serif;max-width:760px;margin:32px auto;line-height:1.6;white-space:pre-wrap\">{}</body></html>",
                escape_html(&text)
            );
        }
        format!(
            "<!doctype html><html><meta charset=\"utf-8\"><body style=\"font-family:system-ui,sans-serif;max-width:760px;margin:32px auto;line-height:1.6;white-space:pre-wrap\">{}</body></html>",
            escape_html(raw)
        )
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn normalize_cid(cid: &str) -> String {
    cid.trim()
        .trim_start_matches("cid:")
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim()
        .to_lowercase()
}

pub fn mime_to_image_format(mime: &str) -> Option<ImageFormat> {
    let lower = mime.trim().to_ascii_lowercase();
    match lower.as_str() {
        "image/png" => Some(ImageFormat::Png),
        "image/jpeg" | "image/jpg" => Some(ImageFormat::Jpeg),
        "image/webp" => Some(ImageFormat::Webp),
        "image/gif" => Some(ImageFormat::Gif),
        "image/svg+xml" => Some(ImageFormat::Svg),
        "image/bmp" => Some(ImageFormat::Bmp),
        "image/tiff" | "image/tif" => Some(ImageFormat::Tiff),
        _ => None,
    }
}

fn decode_base64_image(mime: &str, b64: &str) -> Option<Arc<Image>> {
    let format = mime_to_image_format(mime)?;
    let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(clean.as_bytes())
        .ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

fn decode_data_uri_image(uri: &str) -> Option<Arc<Image>> {
    let rest = uri.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    if !meta.to_ascii_lowercase().contains(";base64") {
        return None;
    }
    let mime = meta.split(';').next()?.trim();
    decode_base64_image(mime, data)
}

fn parse_plain_text_document(text: &str) -> RichDocument {
    let mut blocks = Vec::new();
    let mut para_buf = String::new();
    let mut quote_buf = String::new();
    let mut truncated = false;

    let flush_para = |buf: &mut String, out: &mut Vec<RichBlock>| {
        let cleaned = strip_invisible_chars(buf);
        buf.clear();
        if !cleaned.trim().is_empty() {
            out.push(RichBlock::Paragraph {
                text: cleaned,
                spans: Vec::new(),
                align: TextAlign::Left,
                bold: false,
                text_color: None,
            });
        }
    };
    let flush_quote = |buf: &mut String, out: &mut Vec<RichBlock>| {
        let cleaned = strip_invisible_chars(buf);
        buf.clear();
        if !cleaned.trim().is_empty() {
            out.push(RichBlock::Quote { text: cleaned });
        }
    };

    for line in text.lines() {
        if blocks.len() >= MAX_RICH_BLOCKS {
            truncated = true;
            break;
        }
        if line.trim().is_empty() {
            flush_para(&mut para_buf, &mut blocks);
            flush_quote(&mut quote_buf, &mut blocks);
        } else if line.trim_start().starts_with('>') {
            flush_para(&mut para_buf, &mut blocks);
            let q = line.trim_start().trim_start_matches('>').trim();
            if !quote_buf.is_empty() {
                quote_buf.push('\n');
            }
            quote_buf.push_str(q);
        } else {
            flush_quote(&mut quote_buf, &mut blocks);
            if !para_buf.is_empty() {
                para_buf.push('\n');
            }
            para_buf.push_str(line);
        }
    }

    if !truncated {
        flush_para(&mut para_buf, &mut blocks);
        flush_quote(&mut quote_buf, &mut blocks);
    }

    RichDocument {
        blocks,
        quoted_blocks: Vec::new(),
        raw_text: text.to_string(),
        raw_html: None,
        body_bg: None,
        remote_image_count: 0,
        inline_image_count: 0,
        attachments: Vec::new(),
        auth_results: None,
        unsubscribe: None,
        calendar_invite: None,
        truncated,
    }
}

/// Accumulates inline text + styled/clickable pieces (plain text, `<b>`, `<i>`, inline `<a>`)
/// and normalizes whitespace while preserving exact UTF-8 byte ranges for `GPUI` `InteractiveText`.
#[derive(Default)]
struct InlineBuffer {
    pieces: Vec<InlinePiece>,
}

struct InlinePiece {
    text: String,
    bold: bool,
    italic: bool,
    link_url: Option<String>,
    color: Option<u32>,
    no_underline: bool,
}

impl InlineBuffer {
    fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    fn push_plain(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.pieces.push(InlinePiece {
            text: text.to_string(),
            bold: false,
            italic: false,
            link_url: None,
            color: None,
            no_underline: false,
        });
    }

    fn push_styled(
        &mut self,
        text: String,
        bold: bool,
        italic: bool,
        link_url: Option<String>,
        color: Option<u32>,
    ) {
        self.push_styled_full(text, bold, italic, link_url, color, false);
    }

    fn push_styled_full(
        &mut self,
        text: String,
        bold: bool,
        italic: bool,
        link_url: Option<String>,
        color: Option<u32>,
        no_underline: bool,
    ) {
        if text.is_empty() {
            return;
        }
        self.pieces.push(InlinePiece {
            text,
            bold,
            italic,
            link_url,
            color,
            no_underline,
        });
    }

    fn finish(&mut self, in_pre: bool) -> (String, Vec<InlineSpan>) {
        let pieces = std::mem::take(&mut self.pieces);
        if pieces.is_empty() {
            return (String::new(), Vec::new());
        }

        if in_pre {
            let mut out = String::new();
            for p in pieces {
                out.push_str(&strip_invisible_chars(&p.text));
            }
            return (out.trim_end().to_string(), Vec::new());
        }

        let mut out = String::new();
        let mut spans: Vec<InlineSpan> = Vec::new();
        let mut prev_space = true;

        for p in pieces {
            let cleaned = strip_invisible_chars(&p.text);
            let is_styled = p.bold || p.italic || p.link_url.is_some() || p.color.is_some();
            let mut span_start: Option<usize> = None;
            let mut span_end: usize = 0;

            for ch in cleaned.chars() {
                if ch.is_whitespace() {
                    if !prev_space {
                        out.push(' ');
                        prev_space = true;
                    }
                } else {
                    if span_start.is_none() {
                        span_start = Some(out.len());
                    }
                    out.push(ch);
                    span_end = out.len();
                    prev_space = false;
                }
            }

            if is_styled {
                if let Some(start) = span_start {
                    if span_end > start {
                        if let Some(last) = spans.last_mut() {
                            if last.end == start
                                && last.bold == p.bold
                                && last.italic == p.italic
                                && last.link_url == p.link_url
                                && last.color == p.color
                                && last.no_underline == p.no_underline
                            {
                                last.end = span_end;
                                continue;
                            }
                        }
                        spans.push(InlineSpan {
                            start,
                            end: span_end,
                            bold: p.bold,
                            italic: p.italic,
                            link_url: p.link_url,
                            color: p.color,
                            no_underline: p.no_underline,
                        });
                    }
                }
            }
        }

        while out.ends_with(' ') {
            out.pop();
        }
        let final_len = out.len();
        spans.retain_mut(|s| {
            if s.end > final_len {
                s.end = final_len;
            }
            s.start < s.end
        });

        (out, spans)
    }
}

/// HTML5 DOM -> `RichDocument` walker powered by `scraper` (`html5ever`).
///
/// - Spec-compliant HTML5 parsing & entity decoding (handles malformed tags, comments, `<style>`/`<script>`/`<head>`).
/// - Skips hidden preheader subtrees (`display:none`, `visibility:hidden`, `opacity:0`, `max-height:0`, `font-size:0`, `mso-hide:all`, `hidden`, `aria-hidden="true"`).
/// - Strips invisible soft-hyphen / zero-width preheader padding (`&shy;`, `&zwnj;`, etc.).
/// - Keeps inline `<a>`, `<b>`, `<i>` flowing seamlessly inside paragraphs via `InlineSpan`.
/// - Converts fake bullet tables (`<tr><td>•</td><td>...</td></tr>`) into clean `RichBlock::ListItem`.
/// - Honors inline styles (`background-color`, `color`, `border`, `border-radius`, `text-align`, `font-weight`, `width`, `height`).
fn parse_html_to_document(
    html: &str,
    cid_map: &HashMap<String, Arc<Image>>,
    raw_text: &str,
) -> RichDocument {
    let document = Html::parse_document(html);
    let mut ctx = WalkContext {
        cid_map,
        remote_image_count: 0,
        inline_image_count: 0,
        block_budget: MAX_RICH_BLOCKS,
        truncated: false,
    };

    // Start at <body> if present, otherwise root
    let start_node = document
        .tree
        .root()
        .descendants()
        .find(|n| matches!(n.value(), Node::Element(el) if el.name().eq_ignore_ascii_case("body")))
        .unwrap_or_else(|| document.tree.root());

    let body_bg = match start_node.value() {
        Node::Element(el) => parse_element_style(el).bg_color,
        _ => None,
    };

    let mut blocks = Vec::new();
    let base_state = InheritedState::default();
    walk_children(start_node, &mut ctx, base_state, &mut blocks);
    group_consecutive_small_images(&mut blocks);

    if blocks.is_empty() && !raw_text.trim().is_empty() {
        blocks = parse_plain_text_document(raw_text).blocks;
    }

    RichDocument {
        blocks,
        quoted_blocks: Vec::new(),
        raw_text: raw_text.to_string(),
        raw_html: None,
        body_bg,
        remote_image_count: ctx.remote_image_count,
        inline_image_count: ctx.inline_image_count,
        attachments: Vec::new(),
        auth_results: None,
        unsubscribe: None,
        calendar_invite: None,
        truncated: ctx.truncated,
    }
}

struct WalkContext<'a> {
    cid_map: &'a HashMap<String, Arc<Image>>,
    remote_image_count: usize,
    inline_image_count: usize,
    block_budget: usize,
    truncated: bool,
}

impl<'a> WalkContext<'a> {
    fn take_budget(&mut self) -> bool {
        if self.block_budget == 0 {
            self.truncated = true;
            return false;
        }
        self.block_budget -= 1;
        true
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct InheritedState {
    quote_depth: usize,
    in_list_item: bool,
    ordered_list: bool,
    list_item_index: Option<usize>,
    in_pre: bool,
    heading_level: Option<u8>,
    align: TextAlign,
    bold: bool,
    text_color: Option<u32>,
    card_depth: usize,
}

fn walk_children(
    parent: NodeRef<'_, Node>,
    ctx: &mut WalkContext<'_>,
    state: InheritedState,
    out: &mut Vec<RichBlock>,
) {
    let mut inline_buf = InlineBuffer::default();
    let mut ol_counter: usize = 0;

    for child in parent.children() {
        if ctx.truncated {
            break;
        }
        match child.value() {
            Node::Text(t) => {
                inline_buf.push_plain(t);
            }
            Node::Element(el) => {
                let tag = el.name().to_ascii_lowercase();
                if matches!(
                    tag.as_str(),
                    "head" | "style" | "script" | "title" | "noscript" | "template" | "svg"
                ) {
                    continue;
                }
                if is_hidden_node(child, el) {
                    continue;
                }

                match tag.as_str() {
                    "br" => {
                        if state.in_pre {
                            inline_buf.push_plain("\n");
                        } else {
                            flush_inline_buf(&mut inline_buf, state, ctx, out);
                        }
                    }
                    "hr" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        if ctx.take_budget() {
                            out.push(RichBlock::Divider);
                        }
                    }
                    "b" | "strong" => {
                        if contains_rich_descendant(child) {
                            let mut next = state;
                            next.bold = true;
                            flush_inline_buf(&mut inline_buf, state, ctx, out);
                            walk_children(child, ctx, next, out);
                        } else {
                            let bold_text = collect_plain_text(child);
                            let st = parse_element_style(el);
                            inline_buf.push_styled(bold_text, true, false, None, st.text_color);
                        }
                    }
                    "em" | "i" => {
                        if contains_rich_descendant(child) {
                            flush_inline_buf(&mut inline_buf, state, ctx, out);
                            walk_children(child, ctx, state, out);
                        } else {
                            let em_text = collect_plain_text(child);
                            let st = parse_element_style(el);
                            inline_buf.push_styled(em_text, state.bold, true, None, st.text_color);
                        }
                    }
                    "span" | "u" | "small" | "mark" | "font" | "label" | "sup" | "sub" | "code" => {
                        if contains_rich_descendant(child) {
                            flush_inline_buf(&mut inline_buf, state, ctx, out);
                            let child_style = parse_element_style(el);
                            let mut next = state;
                            if child_style.bold {
                                next.bold = true;
                            }
                            if child_style.text_color.is_some() {
                                next.text_color = child_style.text_color;
                            }
                            walk_children(child, ctx, next, out);
                        } else {
                            let st = parse_element_style(el);
                            let txt = collect_plain_text(child);
                            inline_buf.push_styled(txt, st.bold, false, None, st.text_color);
                        }
                    }
                    "a" => {
                        handle_anchor(child, el, &mut inline_buf, state, ctx, out);
                    }
                    "img" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        let parent_radius = parent_border_radius(child);
                        if let Some(block) =
                            build_image_block(el, None, state.align, parent_radius, ctx)
                        {
                            if ctx.take_budget() {
                                out.push(block);
                            }
                        }
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        let lvl = tag[1..].parse::<u8>().unwrap_or(2);
                        let style = parse_element_style(el);
                        let mut next = state;
                        next.heading_level = Some(lvl);
                        if let Some(a) = style.align {
                            next.align = a;
                        }
                        if style.text_color.is_some() {
                            next.text_color = style.text_color;
                        }
                        walk_children(child, ctx, next, out);
                    }
                    "blockquote" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        let mut next = state;
                        next.quote_depth += 1;
                        walk_children(child, ctx, next, out);
                    }
                    "li" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        let mut next = state;
                        next.in_list_item = true;
                        if state.ordered_list {
                            ol_counter += 1;
                            next.list_item_index = Some(ol_counter);
                        } else {
                            next.list_item_index = None;
                        }
                        walk_children(child, ctx, next, out);
                    }
                    "pre" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        let mut next = state;
                        next.in_pre = true;
                        walk_children(child, ctx, next, out);
                    }
                    "tr" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        handle_table_row(child, state, ctx, out);
                    }
                    "table" | "div" | "section" | "article" | "header" | "footer" | "td" | "th"
                    | "p" | "center" | "ul" | "ol" | "tbody" | "thead" | "tfoot" => {
                        flush_inline_buf(&mut inline_buf, state, ctx, out);
                        let style = parse_element_style(el);
                        let mut next = state;
                        if el
                            .attr("class")
                            .is_some_and(|c| c.contains("gmail_quote"))
                        {
                            next.quote_depth += 1;
                        }
                        if tag == "center" {
                            next.align = TextAlign::Center;
                        } else if let Some(a) = style.align {
                            next.align = a;
                        }
                        if style.bold {
                            next.bold = true;
                        }
                        if style.text_color.is_some() {
                            next.text_color = style.text_color;
                        }
                        if tag == "ol" {
                            next.ordered_list = true;
                        } else if tag == "ul" {
                            next.ordered_list = false;
                        }
                        if next.heading_level.is_none()
                            && matches!(tag.as_str(), "div" | "p")
                            && style.font_size.is_some_and(|fs| fs >= 20.0)
                            && !contains_rich_descendant(child)
                        {
                            next.heading_level = Some(2);
                        }

                        // Detect visually distinct card containers (explicit border or shaded background, max 1 level deep)
                        let is_card_candidate = next.card_depth == 0
                            && matches!(tag.as_str(), "div" | "table" | "td" | "section")
                            && (style.border_color.is_some()
                                || style.bg_color.map(is_distinct_card_bg).unwrap_or(false))
                            && !is_outer_email_wrapper(child, el, &style);

                        if is_card_candidate {
                            let mut card_children = Vec::new();
                            let mut card_state = next;
                            card_state.card_depth = 1;
                            walk_children(child, ctx, card_state, &mut card_children);
                            if !card_children.is_empty() {
                                if card_children.len() == 1 {
                                    match &card_children[0] {
                                        RichBlock::Link {
                                            label,
                                            url,
                                            is_button,
                                            bg_color,
                                            text_color,
                                            align,
                                            border_radius,
                                        } if *is_button || label.chars().count() <= 60 => {
                                            // Promote bulletproof table-cell CTA buttons (and don't double-wrap <a> buttons)
                                            out.push(RichBlock::Link {
                                                label: label.clone(),
                                                url: url.clone(),
                                                is_button: true,
                                                bg_color: bg_color.or(style.bg_color),
                                                text_color: text_color.or(style.text_color),
                                                align: *align,
                                                border_radius: border_radius.or(style.border_radius),
                                            });
                                            continue;
                                        }
                                        RichBlock::Paragraph {
                                            text,
                                            spans,
                                            align,
                                            text_color,
                                            ..
                                        } if spans.len() == 1
                                            && spans[0].start == 0
                                            && spans[0].end == text.len()
                                            && spans[0].link_url.is_some()
                                            && text.chars().count() <= 60 =>
                                        {
                                            out.push(RichBlock::Link {
                                                label: text.clone(),
                                                url: spans[0].link_url.clone().unwrap(),
                                                is_button: true,
                                                bg_color: style.bg_color,
                                                text_color: spans[0]
                                                    .color
                                                    .or(*text_color)
                                                    .or(style.text_color),
                                                align: *align,
                                                border_radius: style.border_radius,
                                            });
                                            continue;
                                        }
                                        _ => {}
                                    }
                                }
                                if ctx.take_budget() {
                                    out.push(RichBlock::Card {
                                        children: card_children,
                                        bg_color: style.bg_color,
                                        border_color: style.border_color,
                                        radius: style.border_radius.unwrap_or(8.0).clamp(0.0, 16.0),
                                    });
                                }
                            }
                        } else {
                            if style.has_top_divider
                                && !matches!(out.last(), Some(RichBlock::Divider))
                                && ctx.take_budget()
                            {
                                out.push(RichBlock::Divider);
                            }
                            let before_len = out.len();
                            walk_children(child, ctx, next, out);
                            if style.has_bottom_divider
                                && out.len() > before_len
                                && !matches!(out.last(), Some(RichBlock::Divider))
                                && ctx.take_budget()
                            {
                                out.push(RichBlock::Divider);
                            }
                        }
                    }
                    _ => {
                        walk_children(child, ctx, state, out);
                    }
                }
            }
            _ => {}
        }
    }

    flush_inline_buf(&mut inline_buf, state, ctx, out);
}

fn handle_anchor(
    node: NodeRef<'_, Node>,
    el: &Element,
    inline_buf: &mut InlineBuffer,
    state: InheritedState,
    ctx: &mut WalkContext<'_>,
    out: &mut Vec<RichBlock>,
) {
    let href = el
        .attr("href")
        .map(str::trim)
        .filter(|u| {
            u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:")
        })
        .map(str::to_string);

    let Some(url) = href else {
        if !contains_rich_descendant(node) {
            let st = parse_element_style(el);
            let txt = collect_plain_text(node);
            if !txt.trim().is_empty() {
                inline_buf.push_styled(
                    txt,
                    st.bold || state.bold,
                    false,
                    None,
                    st.text_color.or(state.text_color),
                );
            }
        } else {
            flush_inline_buf(inline_buf, state, ctx, out);
            walk_children(node, ctx, state, out);
        }
        return;
    };

    // Check if anchor contains any <img> descendants
    let imgs: Vec<&Element> = node
        .descendants()
        .filter_map(|d| match d.value() {
            Node::Element(e) if e.name().eq_ignore_ascii_case("img") => Some(e),
            _ => None,
        })
        .collect();

    let raw_label = collect_plain_text(node);
    let cleaned_label = collapse_whitespace(&strip_invisible_chars(&raw_label));

    let style = parse_element_style(el);
    let is_button = looks_like_cta_button(el, &style);

    if !imgs.is_empty() {
        let img_align = style.align.unwrap_or(state.align);
        let parent_radius = style.border_radius.or_else(|| parent_border_radius(node));
        let mut emitted_img = false;
        let mut flushed = false;
        for img_el in imgs {
            // Inside a labeled CTA button (e.g. "Watch now [arrow.png]"), skip tiny decorative icon images
            if is_button && !cleaned_label.is_empty() && is_small_inline_icon(img_el) {
                continue;
            }
            if let Some(block) =
                build_image_block(img_el, Some(url.clone()), img_align, parent_radius, ctx)
            {
                if !flushed {
                    flush_inline_buf(inline_buf, state, ctx, out);
                    flushed = true;
                }
                if ctx.take_budget() {
                    out.push(block);
                    emitted_img = true;
                }
            }
        }
        // If anchor ONLY wrapped an image (no visible text), don't emit a raw tracking URL bar!
        if cleaned_label.is_empty() && emitted_img {
            return;
        }
    }

    // Keep non-button links inline when they sit alongside surrounding text or inside a text block (<p>, <h*>, <li>)
    if !is_button
        && !cleaned_label.is_empty()
        && (!inline_buf.is_empty() || has_text_or_inline_siblings(node) || is_inline_text_parent(node))
    {
        let no_underline =
            style.no_underline && (style.is_block || !has_text_or_inline_siblings(node));
        push_inline_anchor_pieces(
            node,
            inline_buf,
            &url,
            style.bold || state.bold,
            false,
            style.text_color,
            no_underline,
        );
        return;
    }

    let label = if cleaned_label.is_empty() {
        shorten_url_display(&url)
    } else {
        cleaned_label
    };

    flush_inline_buf(inline_buf, state, ctx, out);
    if ctx.take_budget() {
        out.push(RichBlock::Link {
            label,
            url,
            is_button,
            bg_color: style.bg_color,
            text_color: style.text_color,
            align: style.align.unwrap_or(state.align),
            border_radius: style.border_radius,
        });
    }
}

fn is_small_inline_icon(el: &Element) -> bool {
    extract_dimension(el, "width").is_some_and(|w| w <= 24.0)
        || extract_dimension(el, "height").is_some_and(|h| h <= 24.0)
}

fn is_inline_text_parent(node: NodeRef<'_, Node>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    matches!(
        parent.value(),
        Node::Element(el)
            if matches!(
                el.name().to_ascii_lowercase().as_str(),
                "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li"
            )
    )
}

fn push_inline_anchor_pieces(
    node: NodeRef<'_, Node>,
    inline_buf: &mut InlineBuffer,
    url: &str,
    bold: bool,
    italic: bool,
    color: Option<u32>,
    no_underline: bool,
) {
    for child in node.children() {
        match child.value() {
            Node::Text(t) => {
                inline_buf.push_styled_full(
                    t.to_string(),
                    bold,
                    italic,
                    Some(url.to_string()),
                    color,
                    no_underline,
                );
            }
            Node::Element(el) => {
                let tag = el.name().to_ascii_lowercase();
                if matches!(
                    tag.as_str(),
                    "style" | "script" | "head" | "title" | "noscript" | "template" | "svg" | "img"
                ) || is_hidden_node(child, el)
                {
                    continue;
                }
                if tag == "br" {
                    inline_buf.push_styled_full(
                        " ".to_string(),
                        bold,
                        italic,
                        Some(url.to_string()),
                        color,
                        no_underline,
                    );
                    continue;
                }
                let st = parse_element_style(el);
                let next_bold = bold || st.bold || matches!(tag.as_str(), "b" | "strong");
                let next_italic = italic || matches!(tag.as_str(), "em" | "i");
                let next_color = st.text_color.or(color);
                push_inline_anchor_pieces(
                    child,
                    inline_buf,
                    url,
                    next_bold,
                    next_italic,
                    next_color,
                    no_underline,
                );
            }
            _ => {}
        }
    }
}

/// Handle a `<tr>`:
/// - Single-cell rows unwrap transparently.
/// - Fake bullet tables (`<tr><td>•</td><td>text...</td></tr>`) become clean `RichBlock::ListItem`s.
/// - Compact 2–4 column rows become horizontal `RichBlock::Row`.
fn handle_table_row(
    tr_node: NodeRef<'_, Node>,
    state: InheritedState,
    ctx: &mut WalkContext<'_>,
    out: &mut Vec<RichBlock>,
) {
    let direct_cells: Vec<NodeRef<'_, Node>> = tr_node
        .children()
        .filter(|c| {
            matches!(
                c.value(),
                Node::Element(el)
                    if (el.name().eq_ignore_ascii_case("td") || el.name().eq_ignore_ascii_case("th"))
                        && !is_hidden_node(*c, el)
            )
        })
        .collect();

    if direct_cells.len() <= 1 {
        walk_children(tr_node, ctx, state, out);
        return;
    }

    let mut rendered_cells: Vec<Vec<RichBlock>> = Vec::new();
    for cell in direct_cells {
        if ctx.truncated {
            break;
        }
        let mut cell_blocks = Vec::new();
        let mut cell_state = state;
        if let Node::Element(el) = cell.value() {
            let st = parse_element_style(el);
            if let Some(a) = st.align {
                cell_state.align = a;
            }
            if st.bold {
                cell_state.bold = true;
            }
            if st.text_color.is_some() {
                cell_state.text_color = st.text_color;
            }
        }
        walk_children(cell, ctx, cell_state, &mut cell_blocks);
        if !cell_blocks.is_empty() {
            rendered_cells.push(cell_blocks);
        }
    }

    if rendered_cells.is_empty() {
        return;
    }

    // If only 1 cell actually had content (very common with spacer <td>s), unwrap it
    if rendered_cells.len() == 1 {
        out.extend(rendered_cells.into_iter().next().unwrap());
        return;
    }

    // Detect HTML email fake bullet rows: <tr><td>•</td><td>Paragraph...</td></tr>
    if rendered_cells.len() == 2 && is_bullet_marker_cell(&rendered_cells[0]) {
        let mut content_cells = rendered_cells.into_iter().nth(1).unwrap();
        for (idx, blk) in content_cells.drain(..).enumerate() {
            if idx == 0 {
                if let RichBlock::Paragraph { text, spans, .. } = blk {
                    if ctx.take_budget() {
                        out.push(RichBlock::ListItem {
                            text,
                            spans,
                            ordered_index: None,
                        });
                    }
                    continue;
                }
            }
            out.push(blk);
        }
        return;
    }

    // Keep horizontal layout for compact 2–4 column rows, or up to 8 icon-only cells.
    let all_icon_cells = rendered_cells.iter().all(|c| {
        c.len() == 1
            && matches!(
                c[0],
                RichBlock::Image { width, height, .. }
                    if (width.is_some() || height.is_some())
                        && width.map_or(true, |w| w <= 160.0)
                        && height.map_or(true, |h| h <= 64.0)
            )
    });
    let has_icon_cell = rendered_cells.iter().any(|c| {
        c.len() == 1
            && matches!(
                c[0],
                RichBlock::Image {
                    width: Some(w), ..
                } if w <= 48.0
            )
    });
    let is_compact = (all_icon_cells && rendered_cells.len() <= 8)
        || (rendered_cells.len() <= 4
            && rendered_cells.iter().all(|c| {
                c.len() <= 4
                    && (has_icon_cell
                        || !c
                            .iter()
                            .any(|b| matches!(b, RichBlock::Card { .. } | RichBlock::Row { .. })))
            }));

    if is_compact {
        if ctx.take_budget() {
            let row_align = match tr_node.value() {
                Node::Element(el) => parse_element_style(el).align.unwrap_or(state.align),
                _ => state.align,
            };
            out.push(RichBlock::Row {
                cells: rendered_cells,
                align: row_align,
            });
        }
    } else {
        for cell in rendered_cells {
            out.extend(cell);
        }
    }
}

fn is_groupable_small_image(b: &RichBlock) -> bool {
    matches!(
        b,
        RichBlock::Image { width, height, .. }
            if (width.is_some() || height.is_some())
                && width.map_or(true, |w| w <= 160.0)
                && height.map_or(true, |h| h <= 64.0)
    )
}

fn group_consecutive_small_images(blocks: &mut Vec<RichBlock>) {
    for b in blocks.iter_mut() {
        if let RichBlock::Card { children, .. } = b {
            group_consecutive_small_images(children);
        }
    }
    let old = std::mem::take(blocks);
    let mut i = 0;
    while i < old.len() {
        if is_groupable_small_image(&old[i]) {
            let mut j = i + 1;
            while j < old.len() && j - i < 8 && is_groupable_small_image(&old[j]) {
                j += 1;
            }
            if j - i >= 2 {
                let align = match &old[i] {
                    RichBlock::Image { align, .. } => *align,
                    _ => TextAlign::Left,
                };
                let cells = old[i..j].iter().cloned().map(|img| vec![img]).collect();
                blocks.push(RichBlock::Row { cells, align });
                i = j;
                continue;
            }
        }
        blocks.push(old[i].clone());
        i += 1;
    }
}

fn is_bullet_marker_cell(blocks: &[RichBlock]) -> bool {
    if blocks.len() != 1 {
        return false;
    }
    if let RichBlock::Paragraph { text, .. } = &blocks[0] {
        let t = text.trim();
        matches!(t, "•" | "·" | "▪" | "◦" | "‣" | "-" | "*" | "–" | "—")
    } else {
        false
    }
}

fn parent_border_radius(node: NodeRef<'_, Node>) -> Option<f32> {
    let parent = node.parent()?;
    if let Node::Element(el) = parent.value() {
        if matches!(el.name().to_ascii_lowercase().as_str(), "div" | "a") {
            return parse_element_style(el).border_radius;
        }
    }
    None
}

fn build_image_block(
    el: &Element,
    href: Option<String>,
    align: TextAlign,
    parent_radius: Option<f32>,
    ctx: &mut WalkContext<'_>,
) -> Option<RichBlock> {
    let src = el.attr("src")?.trim().to_string();
    if src.is_empty() || is_tracking_pixel(el, &src) {
        return None;
    }
    let alt = el.attr("alt").unwrap_or("").trim().to_string();

    let source = if let Some(cid_part) = src.strip_prefix("cid:") {
        ctx.cid_map
            .get(&normalize_cid(cid_part))
            .cloned()
            .map(RichImageSource::Embedded)?
    } else if src.starts_with("data:image/") {
        decode_data_uri_image(&src).map(RichImageSource::Embedded)?
    } else if src.starts_with("https://") || src.starts_with("http://") {
        RichImageSource::Remote(src)
    } else {
        return None;
    };

    match &source {
        RichImageSource::Embedded(_) => ctx.inline_image_count += 1,
        RichImageSource::Remote(_) => ctx.remote_image_count += 1,
    }

    let width = extract_dimension(el, "width");
    let height = extract_dimension(el, "height");
    let el_style = parse_element_style(el);

    Some(RichBlock::Image {
        source,
        alt,
        width,
        height,
        href,
        align: el_style.align.unwrap_or(align),
        border_radius: el_style.border_radius.or(parent_radius),
    })
}

fn flush_inline_buf(
    buf: &mut InlineBuffer,
    state: InheritedState,
    ctx: &mut WalkContext<'_>,
    out: &mut Vec<RichBlock>,
) {
    if buf.is_empty() {
        return;
    }
    let (content, spans) = buf.finish(state.in_pre);
    if content.is_empty() {
        return;
    }
    if !ctx.take_budget() {
        return;
    }

    if let Some(level) = state.heading_level {
        out.push(RichBlock::Heading {
            level,
            text: content,
            align: state.align,
            text_color: state.text_color,
        });
    } else if state.in_pre {
        out.push(RichBlock::CodeBlock { text: content });
    } else if state.quote_depth > 0 {
        out.push(RichBlock::Quote { text: content });
    } else if state.in_list_item {
        out.push(RichBlock::ListItem {
            text: content,
            spans,
            ordered_index: state.list_item_index,
        });
    } else {
        out.push(RichBlock::Paragraph {
            text: content,
            spans,
            align: state.align,
            bold: state.bold,
            text_color: state.text_color,
        });
    }
}

fn collect_plain_text(node: NodeRef<'_, Node>) -> String {
    let mut out = String::new();
    for desc in node.descendants() {
        match desc.value() {
            Node::Text(t) => {
                let hidden = desc.ancestors().any(|a| match a.value() {
                    Node::Element(el) => {
                        matches!(
                            el.name().to_ascii_lowercase().as_str(),
                            "style" | "script" | "head" | "title" | "noscript" | "template"
                        ) || is_hidden_node(a, el)
                    }
                    _ => false,
                });
                if !hidden {
                    out.push_str(t);
                }
            }
            Node::Element(el) if el.name().eq_ignore_ascii_case("br") => {
                out.push(' ');
            }
            _ => {}
        }
    }
    out
}

fn contains_rich_descendant(node: NodeRef<'_, Node>) -> bool {
    node.descendants().skip(1).any(|d| match d.value() {
        Node::Element(el) => matches!(
            el.name().to_ascii_lowercase().as_str(),
            "a" | "img"
                | "div"
                | "p"
                | "table"
                | "tr"
                | "ul"
                | "ol"
                | "li"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "blockquote"
                | "hr"
        ),
        _ => false,
    })
}

/// True if `node` has any non-whitespace text or inline element sibling (e.g. `<a>` inside a sentence).
fn has_text_or_inline_siblings(node: NodeRef<'_, Node>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    parent.children().any(|sib| {
        if sib.id() == node.id() {
            return false;
        }
        match sib.value() {
            Node::Text(t) => !strip_invisible_chars(t).trim().is_empty(),
            Node::Element(el) => matches!(
                el.name().to_ascii_lowercase().as_str(),
                "span" | "b" | "strong" | "em" | "i" | "u" | "small" | "font" | "code"
            ),
            _ => false,
        }
    })
}

/// Detect hidden preheader / screen-reader / invisible spacer elements in HTML emails.
///
/// Note: MJML and responsive email templates routinely put `font-size:0px` on outer
/// layout `<td>` / `<div class="mj-column-per-100">` wrappers while setting `font-size:14px`
/// on inner text elements. So `font-size:0` only hides leaf nodes (no child elements).
fn is_hidden_node(node: NodeRef<'_, Node>, el: &Element) -> bool {
    if el.attr("hidden").is_some() {
        return true;
    }
    if let Some(style) = el.attr("style") {
        let compact: String = style
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if compact.contains("display:none")
            || compact.contains("visibility:hidden")
            || compact.contains("mso-hide:all")
            || compact.contains("opacity:0;")
            || compact.ends_with("opacity:0")
            || (compact.contains("overflow:hidden")
                && (compact.contains("max-height:0") || compact.contains("height:0")))
        {
            return true;
        }
        let has_zero_font = compact.contains("font-size:0px")
            || compact.contains("font-size:0;")
            || compact.ends_with("font-size:0");
        if has_zero_font {
            let has_child_elements = node
                .children()
                .any(|c| matches!(c.value(), Node::Element(_)));
            if !has_child_elements {
                return true;
            }
        }
    }
    false
}

/// Parse inline `style="..."` and legacy HTML attributes (`bgcolor`, `align`, `color`).
/// Note: `<table align="center">` centers the table container on the page, NOT its inner text,
/// so `align` on `<table>` is intentionally not inherited as text alignment.
fn parse_element_style(el: &Element) -> InlineStyle {
    let mut st = InlineStyle::default();

    if let Some(bgcolor) = el.attr("bgcolor") {
        st.bg_color = parse_css_color(bgcolor);
    }
    if let Some(color) = el.attr("color") {
        st.text_color = parse_css_color(color);
    }
    if !el.name().eq_ignore_ascii_case("table") {
        if let Some(align) = el.attr("align") {
            if let Some(a) = parse_text_align(align) {
                st.align = Some(a);
            }
        }
    }

    if let Some(style) = el.attr("style") {
        for decl in style.split(';') {
            let Some((raw_k, raw_v)) = decl.split_once(':') else {
                continue;
            };
            let k = raw_k.trim().to_ascii_lowercase();
            let v = raw_v.trim().trim_end_matches("!important").trim();

            match k.as_str() {
                "background-color" => {
                    if let Some(c) = parse_css_color(v) {
                        st.bg_color = Some(c);
                    }
                }
                "background" => {
                    for tok in v.split_whitespace() {
                        if let Some(c) = parse_css_color(tok) {
                            st.bg_color = Some(c);
                            break;
                        }
                    }
                }
                "color" => {
                    if let Some(c) = parse_css_color(v) {
                        st.text_color = Some(c);
                    }
                }
                "border-color" => {
                    if let Some(c) = parse_css_color(v) {
                        st.border_color = Some(c);
                    }
                }
                "border" => {
                    let lower = v.to_ascii_lowercase();
                    if !lower.contains("none") && !lower.starts_with('0') {
                        for tok in v.split_whitespace() {
                            if let Some(c) = parse_css_color(tok) {
                                st.border_color = Some(c);
                                break;
                            }
                        }
                    }
                }
                "border-top" => {
                    let lower = v.to_ascii_lowercase();
                    if !lower.contains("none") && !lower.starts_with('0') {
                        st.has_top_divider = true;
                    }
                }
                "border-bottom" => {
                    let lower = v.to_ascii_lowercase();
                    if !lower.contains("none") && !lower.starts_with('0') {
                        st.has_bottom_divider = true;
                    }
                }
                "border-radius" => {
                    if let Some(first) = v.split_whitespace().next() {
                        let first_lower = first.trim().to_ascii_lowercase();
                        if first_lower == "50%" || first_lower == "100%" {
                            st.border_radius = Some(9999.0);
                        } else if let Some(px) = parse_px_number(first) {
                            st.border_radius = Some(px);
                        }
                    }
                }
                "text-align" => {
                    if let Some(a) = parse_text_align(v) {
                        st.align = Some(a);
                    }
                }
                "text-decoration" | "text-decoration-line" => {
                    if v.to_ascii_lowercase().contains("none") {
                        st.no_underline = true;
                    }
                }
                "display" => {
                    if v.trim().eq_ignore_ascii_case("block") {
                        st.is_block = true;
                    }
                }
                "font-weight" => {
                    let lower = v.to_ascii_lowercase();
                    if lower == "bold"
                        || lower == "bolder"
                        || lower.parse::<u32>().map(|w| w >= 600).unwrap_or(false)
                    {
                        st.bold = true;
                    }
                }
                "font-size" => {
                    st.font_size = parse_px_number(v);
                }
                _ => {}
            }
        }
    }

    st
}

fn parse_text_align(v: &str) -> Option<TextAlign> {
    match v.trim().to_ascii_lowercase().as_str() {
        "left" | "start" => Some(TextAlign::Left),
        "center" => Some(TextAlign::Center),
        "right" | "end" => Some(TextAlign::Right),
        _ => None,
    }
}

/// Parse common CSS colors (`#rgb`, `#rrggbb`, `rgb(r,g,b)`, basic named colors) into `0xRRGGBB`.
pub fn parse_css_color(raw: &str) -> Option<u32> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s == "transparent" || s == "inherit" || s == "initial" || s == "none" {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 {
            return u32::from_str_radix(hex, 16).ok();
        } else if hex.len() == 3 {
            let b = hex.as_bytes();
            let r = u32::from_str_radix(std::str::from_utf8(&[b[0], b[0]]).ok()?, 16).ok()?;
            let g = u32::from_str_radix(std::str::from_utf8(&[b[1], b[1]]).ok()?, 16).ok()?;
            let bl = u32::from_str_radix(std::str::from_utf8(&[b[2], b[2]]).ok()?, 16).ok()?;
            return Some((r << 16) | (g << 8) | bl);
        }
    }
    if let Some(inner) = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() >= 3 {
            let r = parts[0].trim().parse::<u32>().ok()?.min(255);
            let g = parts[1].trim().parse::<u32>().ok()?.min(255);
            let b = parts[2].trim().parse::<u32>().ok()?.min(255);
            if parts.len() == 4 {
                if let Ok(a) = parts[3].trim().parse::<f32>() {
                    if a <= 0.05 {
                        return None;
                    }
                }
            }
            return Some((r << 16) | (g << 8) | b);
        }
    }
    match s.as_str() {
        "white" => Some(0xFFFFFF),
        "black" => Some(0x000000),
        "red" => Some(0xE03E3E),
        "blue" => Some(0x2557A7),
        "green" => Some(0x2E7D32),
        "gray" | "grey" => Some(0x767676),
        _ => None,
    }
}

/// True if a container background color is a non-white shaded panel (including dark footers/banners).
fn is_distinct_card_bg(rgb: u32) -> bool {
    rgb != 0xFFFFFF
}

/// True if an element is an outer email page/canvas wrapper rather than a content card.
fn is_outer_email_wrapper(node: NodeRef<'_, Node>, el: &Element, style: &InlineStyle) -> bool {
    if el
        .attr("role")
        .is_some_and(|r| r.trim().eq_ignore_ascii_case("article"))
        || el
            .attr("aria-roledescription")
            .is_some_and(|r| r.trim().eq_ignore_ascii_case("email"))
    {
        return true;
    }

    if style.border_color.is_none() && style.border_radius.is_none() {
        return node.descendants().skip(1).any(|d| match d.value() {
            Node::Element(desc_el)
                if matches!(
                    desc_el.name().to_ascii_lowercase().as_str(),
                    "table" | "div" | "td" | "section"
                ) =>
            {
                let ds = parse_element_style(desc_el);
                ds.bg_color.is_some() || ds.border_color.is_some()
            }
            _ => false,
        });
    }

    false
}

/// Heuristic: does an `<a>` tag look like a styled CTA button (background color / border / padding / btn class)?
fn looks_like_cta_button(el: &Element, style: &InlineStyle) -> bool {
    if style.bg_color.is_some() || style.border_color.is_some() || style.border_radius.is_some() {
        return true;
    }
    if let Some(class) = el.attr("class") {
        let lower = class.to_ascii_lowercase();
        if lower.contains("btn") || lower.contains("button") || lower.contains("cta") {
            return true;
        }
    }
    false
}

fn shorten_url_display(url: &str) -> String {
    if url.len() <= 56 {
        return url.to_string();
    }
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(host) = parsed.host_str() {
            return format!("{host}…");
        }
    }
    format!("{}…", &url[..52])
}

/// Extract numeric pixel dimension from HTML attribute (`width="20"`) or inline CSS (`style="width:20px"`).
fn extract_dimension(el: &Element, prop: &str) -> Option<f32> {
    if let Some(val) = el.attr(prop) {
        if let Some(px_val) = parse_px_number(val) {
            return Some(px_val);
        }
    }
    if let Some(style) = el.attr("style") {
        for decl in style.split(';') {
            if let Some((k, v)) = decl.split_once(':') {
                if k.trim().eq_ignore_ascii_case(prop) {
                    if let Some(px_val) = parse_px_number(v) {
                        return Some(px_val);
                    }
                }
            }
        }
    }
    None
}

fn parse_px_number(raw: &str) -> Option<f32> {
    let trimmed = raw
        .trim()
        .trim_end_matches("!important")
        .trim()
        .to_ascii_lowercase();
    if trimmed.ends_with('%') || trimmed == "auto" {
        return None;
    }
    let num = trimmed.trim_end_matches("px").trim();
    let v = num.parse::<f32>().ok()?;
    if v > 0.0 && v.is_finite() {
        Some(v)
    } else {
        None
    }
}

fn is_tracking_pixel(el: &Element, src: &str) -> bool {
    let is_tiny = |attr: &str| {
        extract_dimension(el, attr)
            .map(|v| v <= 2.0)
            .unwrap_or(false)
    };
    if is_tiny("width") && is_tiny("height") {
        return true;
    }
    let lower = src.to_ascii_lowercase();
    lower.contains("open.gif")
        || lower.contains("/track/")
        || lower.contains("pixel.")
        || lower.contains("/open?")
}

/// Remove invisible Unicode formatting & email preheader padding characters
/// (`&shy;` U+00AD, `&zwnj;` U+200C, `&zwj;` U+200D, U+034F, U+FEFF, etc.).
fn strip_invisible_chars(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{00AD}'
                    | '\u{034F}'
                    | '\u{061C}'
                    | '\u{115F}'
                    | '\u{1160}'
                    | '\u{17B4}'
                    | '\u{17B5}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{2060}'..='\u{2064}'
                    | '\u{FEFF}'
            )
        })
        .collect()
}

fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn flatten_blocks_to_plain(blocks: &[RichBlock], out: &mut String) {
    for block in blocks {
        match block {
            RichBlock::Heading { text, .. }
            | RichBlock::Paragraph { text, .. }
            | RichBlock::CodeBlock { text } => {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                out.push_str(text);
            }
            RichBlock::Quote { text } => {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                out.push_str("> ");
                out.push_str(text);
            }
            RichBlock::ListItem { text, .. } => {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str("• ");
                out.push_str(text);
            }
            RichBlock::Link { label, url, .. } => {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&format!("{label} ({url})"));
            }
            RichBlock::Row { cells, .. } => {
                for cell in cells {
                    flatten_blocks_to_plain(cell, out);
                }
            }
            RichBlock::Card { children, .. } => {
                flatten_blocks_to_plain(children, out);
            }
            RichBlock::Divider => out.push_str("\n---\n"),
            RichBlock::Image { .. } => {}
        }
    }
}

pub fn html_to_plain_text(html: &str) -> String {
    let doc = parse_html_to_document(html, &HashMap::new(), "");
    let mut out = String::new();
    flatten_blocks_to_plain(&doc.blocks, &mut out);
    out
}

/// Find all non-overlapping, case-insensitive UTF-8 byte ranges of `query` in `text`.
pub fn find_case_insensitive_ranges(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let needle_chars: Vec<char> = needle.chars().collect();
    let mut lower_chars: Vec<char> = Vec::with_capacity(text.len());
    let mut orig_starts: Vec<usize> = Vec::with_capacity(text.len());
    for (b_idx, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            lower_chars.push(lc);
            orig_starts.push(b_idx);
        }
    }
    orig_starts.push(text.len());

    let mut ranges = Vec::new();
    let mut i = 0;
    while i + needle_chars.len() <= lower_chars.len() {
        if lower_chars[i..i + needle_chars.len()] == needle_chars[..] {
            let start = orig_starts[i];
            let end = orig_starts[i + needle_chars.len()];
            if start < end && text.is_char_boundary(start) && text.is_char_boundary(end) {
                ranges.push(start..end);
            }
            i += needle_chars.len();
        } else {
            i += 1;
        }
    }
    ranges
}

fn count_matches_in_blocks(blocks: &[RichBlock], query: &str) -> usize {
    let mut total = 0;
    for block in blocks {
        match block {
            RichBlock::Heading { text, .. }
            | RichBlock::Paragraph { text, .. }
            | RichBlock::Quote { text }
            | RichBlock::ListItem { text, .. }
            | RichBlock::CodeBlock { text } => {
                total += find_case_insensitive_ranges(text, query).len();
            }
            RichBlock::Link { label, .. } => {
                total += find_case_insensitive_ranges(label, query).len();
            }
            RichBlock::Row { cells, .. } => {
                for cell in cells {
                    total += count_matches_in_blocks(cell, query);
                }
            }
            RichBlock::Card { children, .. } => {
                total += count_matches_in_blocks(children, query);
            }
            RichBlock::Image { .. } | RichBlock::Divider => {}
        }
    }
    total
}

impl RichDocument {
    /// Count total case-insensitive occurrences of `query` across all rendered blocks.
    pub fn count_matches(&self, query: &str) -> usize {
        if query.trim().is_empty() {
            return 0;
        }
        count_matches_in_blocks(&self.blocks, query)
    }
}

fn split_trailing_quotes(doc: &mut RichDocument) {
    let first_non_quote = doc
        .blocks
        .iter()
        .position(|b| !matches!(b, RichBlock::Quote { .. }));
    if first_non_quote.is_none() {
        return;
    }
    let mut split_at = doc.blocks.len();
    while split_at > 0 && matches!(doc.blocks[split_at - 1], RichBlock::Quote { .. }) {
        split_at -= 1;
    }
    if split_at > 0 && split_at < doc.blocks.len() {
        doc.quoted_blocks = doc.blocks.split_off(split_at);
    }
}

/// Detect whether the user mentions an attachment in `body` when `attachment_count == 0`.
pub fn detect_forgotten_attachment(body: &str, attachment_count: usize) -> bool {
    if attachment_count > 0 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    const PHRASES: &[&str] = &[
        "attached",
        "attachment",
        "attachments",
        "see attached",
        "find attached",
        "enclosed",
        "i've attached",
        "i have attached",
    ];
    PHRASES.iter().any(|p| lower.contains(p))
}

/// Detect whether Reply-All is being sent from an address not listed in the original To/Cc headers.
pub fn detect_reply_all_outside_recipient(account_email: &str, to: &str, cc: &str) -> bool {
    let me = normalize_gmail_address(account_email);
    if me.is_empty() {
        return false;
    }
    let combined = format!("{to}, {cc}").to_ascii_lowercase();
    if combined.trim().is_empty() {
        return false;
    }
    !combined
        .split([',', ';'])
        .filter_map(|part| {
            let s = part.trim();
            if let Some((_, inside)) = s.split_once('<') {
                inside.split('>').next().map(str::trim)
            } else {
                Some(s)
            }
        })
        .any(|addr| normalize_gmail_address(addr) == me)
}

/// Local Nudge heuristic: surface unanswered received emails (>3 days old)
/// and unreturned sent emails (>3 days old).
pub fn compute_nudges(
    envelopes: &[EnvelopeSummary],
    account_email: &str,
    now_epoch: i64,
) -> Vec<NudgeItem> {
    const THREE_DAYS: i64 = 3 * 86_400;
    let me = normalize_gmail_address(account_email);
    let mut nudges = Vec::new();
    for env in envelopes {
        if env.is_muted || env.snooze_until.is_some() {
            continue;
        }
        let date_str = if !env.raw_date.trim().is_empty() {
            env.raw_date.trim()
        } else {
            env.date.trim()
        };
        let Some(ts) = parse_iso_date_prefix(date_str) else {
            continue;
        };
        let age = now_epoch - ts;
        if age >= THREE_DAYS && age <= 30 * 86_400 {
            let from_norm = normalize_gmail_address(
                env.from
                    .split('<')
                    .nth(1)
                    .and_then(|s| s.split('>').next())
                    .unwrap_or(&env.from),
            );
            if !me.is_empty() && from_norm == me {
                nudges.push(NudgeItem {
                    uid: env.id.clone(),
                    reason: format!("Sent {} days ago. Follow up?", age / 86_400),
                });
            } else if !env.is_read {
                nudges.push(NudgeItem {
                    uid: env.id.clone(),
                    reason: format!("Received {} days ago. Reply?", age / 86_400),
                });
            }
        }
    }
    nudges
}

fn parse_iso_date_prefix(s: &str) -> Option<i64> {
    if s.len() < 10 {
        return None;
    }
    let parts: Vec<&str> = s[..10].split(['-', '/']).collect();
    if parts.len() != 3 {
        return None;
    }
    let year: i64 = parts[0].parse().ok()?;
    let month: i64 = parts[1].parse().ok()?;
    let day: i64 = parts[2].parse().ok()?;
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400)
}

/// Convert lightweight compose text (`**bold**`, `*italic*`, `_italic_`, `> quote`, `- `/`• ` lists)
/// into sanitized HTML for `multipart/alternative` rich email sending.
pub fn compose_text_to_html(text: &str) -> String {
    fn escape_html(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                _ => out.push(ch),
            }
        }
        out
    }

    fn format_inline(raw: &str) -> String {
        let escaped = escape_html(raw);
        let mut out = String::with_capacity(escaped.len());
        let bytes = escaped.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"**") {
                if let Some(end) = escaped[i + 2..].find("**") {
                    if end > 0 {
                        out.push_str("<strong>");
                        out.push_str(&escaped[i + 2..i + 2 + end]);
                        out.push_str("</strong>");
                        i += 2 + end + 2;
                        continue;
                    }
                }
            }
            if bytes[i] == b'*' || bytes[i] == b'_' {
                let delim = bytes[i] as char;
                if let Some(end) = escaped[i + 1..].find(delim) {
                    if end > 0 && !escaped[i + 1..i + 1 + end].contains('\n') {
                        out.push_str("<em>");
                        out.push_str(&escaped[i + 1..i + 1 + end]);
                        out.push_str("</em>");
                        i += 1 + end + 1;
                        continue;
                    }
                }
            }
            let ch = escaped[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    }

    let mut html = String::from(
        "<div style=\"font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;font-size:14px;line-height:1.5;\">",
    );
    let mut in_list = false;
    let mut in_quote = false;

    for line in text.lines() {
        let trimmed = line.trim_start();
        let is_bullet = trimmed.starts_with("- ") || trimmed.starts_with("• ");
        let is_quote = trimmed.starts_with("> ") || trimmed == ">";

        if !is_bullet && in_list {
            html.push_str("</ul>");
            in_list = false;
        }
        if !is_quote && in_quote {
            html.push_str("</blockquote>");
            in_quote = false;
        }

        if is_bullet {
            if !in_list {
                html.push_str("<ul style=\"margin:6px 0;padding-left:20px;\">");
                in_list = true;
            }
            let item = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("• "))
                .unwrap_or(trimmed);
            html.push_str("<li>");
            html.push_str(&format_inline(item));
            html.push_str("</li>");
        } else if is_quote {
            if !in_quote {
                html.push_str("<blockquote style=\"margin:6px 0;padding-left:12px;border-left:3px solid #ccc;color:#555;\">");
                in_quote = true;
            }
            let q = trimmed.strip_prefix("> ").unwrap_or("");
            html.push_str(&format_inline(q));
            html.push_str("<br>");
        } else if line.trim().is_empty() {
            html.push_str("<br>");
        } else {
            html.push_str("<p style=\"margin:0 0 8px 0;\">");
            html.push_str(&format_inline(line));
            html.push_str("</p>");
        }
    }

    if in_list {
        html.push_str("</ul>");
    }
    if in_quote {
        html.push_str("</blockquote>");
    }
    html.push_str("</div>");
    html
}

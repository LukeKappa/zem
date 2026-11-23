use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine as _;
use gpui::{Image, ImageFormat};
use ego_tree::NodeRef;
use scraper::node::Element;
use scraper::{Html, Node};
use serde::{Deserialize, Serialize};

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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RichEmailPayload {
    pub html: Option<String>,
    pub text: Option<String>,
    #[serde(default)]
    pub inline_images: Vec<InlineImageData>,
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
    pub align: TextAlign,
    pub bold: bool,
    pub font_size: Option<f32>,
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
        align: TextAlign,
        bold: bool,
        text_color: Option<u32>,
    },
    Quote {
        text: String,
    },
    ListItem {
        text: String,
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
    },
    Image {
        source: RichImageSource,
        alt: String,
        width: Option<f32>,
        height: Option<f32>,
        href: Option<String>,
        align: TextAlign,
    },
    /// Horizontal multi-column row (e.g. compact `<tr>` with 2–4 `<td>` cells such as icon + text or side-by-side actions).
    Row {
        cells: Vec<Vec<RichBlock>>,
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
    pub raw_text: String,
    pub raw_html: Option<String>,
    pub remote_image_count: usize,
    pub inline_image_count: usize,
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
                        });
                    }
                }
                return doc;
            }

            let mut doc = parse_plain_text_document(&raw_text);
            for (name, img) in extra_images.into_iter().take(4) {
                doc.inline_image_count += 1;
                doc.blocks.push(RichBlock::Image {
                    source: RichImageSource::Embedded(img),
                    alt: name,
                    width: None,
                    height: None,
                    href: None,
                    align: TextAlign::Left,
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
        raw_text: text.to_string(),
        raw_html: None,
        remote_image_count: 0,
        inline_image_count: 0,
        truncated,
    }
}

/// HTML5 DOM -> `RichDocument` walker powered by `scraper` (`html5ever`).
///
/// - Spec-compliant HTML5 parsing & entity decoding (handles malformed tags, comments, `<style>`/`<script>`/`<head>`).
/// - Skips hidden preheader subtrees (`display:none`, `visibility:hidden`, `opacity:0`, `max-height:0`, `font-size:0`, `mso-hide:all`, `hidden`, `aria-hidden="true"`).
/// - Strips invisible soft-hyphen / zero-width preheader padding (`&shy;`, `&zwnj;`, etc.).
/// - Honors inline styles (`background-color`, `color`, `border`, `border-radius`, `text-align`, `font-weight`, `width`, `height`).
/// - Renders compact multi-cell table rows (`<tr>` with 2–4 `<td>` cells) horizontally via `RichBlock::Row`.
/// - Preserves styled container cards (`RichBlock::Card`) and colored CTA buttons (`RichBlock::Link`).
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

    let mut blocks = Vec::new();
    let base_state = InheritedState::default();
    walk_children(start_node, &mut ctx, base_state, &mut blocks);

    RichDocument {
        blocks,
        raw_text: raw_text.to_string(),
        raw_html: None,
        remote_image_count: ctx.remote_image_count,
        inline_image_count: ctx.inline_image_count,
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
    let mut inline_text = String::new();

    for child in parent.children() {
        if ctx.truncated {
            break;
        }
        match child.value() {
            Node::Text(t) => {
                inline_text.push_str(t);
            }
            Node::Element(el) => {
                let tag = el.name().to_ascii_lowercase();
                if matches!(
                    tag.as_str(),
                    "head" | "style" | "script" | "title" | "noscript" | "template" | "svg"
                ) {
                    continue;
                }
                if is_hidden_element(el) {
                    continue;
                }

                match tag.as_str() {
                    "br" => {
                        inline_text.push('\n');
                    }
                    "hr" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        if ctx.take_budget() {
                            out.push(RichBlock::Divider);
                        }
                    }
                    "b" | "strong" => {
                        let bold_text = collect_plain_text(child);
                        if !bold_text.is_empty() {
                            // If this is the only text in a block, flush as bold paragraph; otherwise append inline
                            if inline_text.trim().is_empty() && has_no_other_text_siblings(child) {
                                let mut bold_state = state;
                                bold_state.bold = true;
                                let mut buf = bold_text;
                                flush_inline_text(&mut buf, bold_state, ctx, out);
                            } else {
                                inline_text.push_str(&bold_text);
                            }
                        }
                    }
                    "span" | "em" | "i" | "u" | "small" | "mark" | "font" | "label" | "sup"
                    | "sub" | "code" => {
                        // Inline formatting wrappers: if they contain links/images/blocks, recurse; otherwise append text
                        if contains_rich_descendant(child) {
                            flush_inline_text(&mut inline_text, state, ctx, out);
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
                            inline_text.push_str(&collect_plain_text(child));
                        }
                    }
                    "a" => {
                        handle_anchor(child, el, &mut inline_text, state, ctx, out);
                    }
                    "img" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        if let Some(block) = build_image_block(el, None, state.align, ctx) {
                            if ctx.take_budget() {
                                out.push(block);
                            }
                        }
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        let lvl = tag[1..].parse::<u8>().unwrap_or(2);
                        let style = parse_element_style(el);
                        let mut next = state;
                        next.heading_level = Some(lvl);
                        if style.align != TextAlign::Left {
                            next.align = style.align;
                        }
                        if style.text_color.is_some() {
                            next.text_color = style.text_color;
                        }
                        walk_children(child, ctx, next, out);
                    }
                    "blockquote" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        let mut next = state;
                        next.quote_depth += 1;
                        walk_children(child, ctx, next, out);
                    }
                    "li" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        let mut next = state;
                        next.in_list_item = true;
                        walk_children(child, ctx, next, out);
                    }
                    "pre" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        let mut next = state;
                        next.in_pre = true;
                        walk_children(child, ctx, next, out);
                    }
                    "tr" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        handle_table_row(child, state, ctx, out);
                    }
                    "table" | "div" | "section" | "article" | "header" | "footer" | "td" | "th"
                    | "p" | "center" | "ul" | "ol" | "tbody" | "thead" | "tfoot" => {
                        flush_inline_text(&mut inline_text, state, ctx, out);
                        let style = parse_element_style(el);
                        let mut next = state;
                        if tag == "center" {
                            next.align = TextAlign::Center;
                        } else if style.align != TextAlign::Left {
                            next.align = style.align;
                        }
                        if style.bold {
                            next.bold = true;
                        }
                        if style.text_color.is_some() {
                            next.text_color = style.text_color;
                        }

                        // Detect visually distinct card containers (explicit border or shaded background, max 1 level deep)
                        let is_card_candidate = next.card_depth == 0
                            && matches!(tag.as_str(), "div" | "table" | "td" | "section")
                            && (style.border_color.is_some()
                                || style.bg_color.map(is_distinct_card_bg).unwrap_or(false));

                        if is_card_candidate {
                            let mut card_children = Vec::new();
                            let mut card_state = next;
                            card_state.card_depth = 1;
                            walk_children(child, ctx, card_state, &mut card_children);
                            if !card_children.is_empty() {
                                if card_children.len() == 1
                                    && matches!(card_children[0], RichBlock::Link { is_button: true, .. })
                                {
                                    // Don't double-wrap a single CTA button table cell in a card
                                    out.extend(card_children);
                                } else if ctx.take_budget() {
                                    out.push(RichBlock::Card {
                                        children: card_children,
                                        bg_color: style.bg_color,
                                        border_color: style.border_color,
                                        radius: style.border_radius.unwrap_or(8.0).clamp(0.0, 16.0),
                                    });
                                }
                            }
                        } else {
                            walk_children(child, ctx, next, out);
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

    flush_inline_text(&mut inline_text, state, ctx, out);
}

fn handle_anchor(
    node: NodeRef<'_, Node>,
    el: &Element,
    inline_text: &mut String,
    state: InheritedState,
    ctx: &mut WalkContext<'_>,
    out: &mut Vec<RichBlock>,
) {
    let href = el
        .attr("href")
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:"))
        .map(str::to_string);

    let Some(url) = href else {
        // Non-http anchor (e.g. #anchor): just walk children normally
        walk_children(node, ctx, state, out);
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

    if !imgs.is_empty() {
        flush_inline_text(inline_text, state, ctx, out);
        let mut emitted_img = false;
        for img_el in imgs {
            if let Some(block) = build_image_block(img_el, Some(url.clone()), state.align, ctx) {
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

    let style = parse_element_style(el);
    let is_button = looks_like_cta_button(el, &style);
    let label = if cleaned_label.is_empty() {
        shorten_url_display(&url)
    } else {
        cleaned_label
    };

    flush_inline_text(inline_text, state, ctx, out);
    if ctx.take_budget() {
        out.push(RichBlock::Link {
            label,
            url,
            is_button,
            bg_color: style.bg_color,
            text_color: style.text_color,
            align: if style.align != TextAlign::Left {
                style.align
            } else {
                state.align
            },
        });
    }
}

/// Handle a `<tr>`: if it has 2–4 compact non-empty `<td>`/`<th>` cells (like icon + text,
/// key + value, or side-by-side buttons), group them into a horizontal `RichBlock::Row`.
/// Single-cell rows unwrap transparently; large/complex rows stack vertically.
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
                        && !is_hidden_element(el)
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
            if st.align != TextAlign::Left {
                cell_state.align = st.align;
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

    // Keep horizontal layout for compact 2–4 column rows (no nested Cards/Rows inside)
    let is_compact = rendered_cells.len() <= 4
        && rendered_cells.iter().all(|c| {
            c.len() <= 3
                && !c
                    .iter()
                    .any(|b| matches!(b, RichBlock::Card { .. } | RichBlock::Row { .. }))
        });

    if is_compact {
        if ctx.take_budget() {
            out.push(RichBlock::Row {
                cells: rendered_cells,
            });
        }
    } else {
        for cell in rendered_cells {
            out.extend(cell);
        }
    }
}

fn build_image_block(
    el: &Element,
    href: Option<String>,
    align: TextAlign,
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
    let el_align = parse_element_style(el).align;

    Some(RichBlock::Image {
        source,
        alt,
        width,
        height,
        href,
        align: if el_align != TextAlign::Left {
            el_align
        } else {
            align
        },
    })
}

fn flush_inline_text(
    buf: &mut String,
    state: InheritedState,
    ctx: &mut WalkContext<'_>,
    out: &mut Vec<RichBlock>,
) {
    if buf.is_empty() {
        return;
    }
    let stripped = strip_invisible_chars(buf);
    buf.clear();
    let content = if state.in_pre {
        stripped.trim_end().to_string()
    } else {
        collapse_whitespace(&stripped)
    };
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
        out.push(RichBlock::ListItem { text: content });
    } else {
        out.push(RichBlock::Paragraph {
            text: content,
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
                // Skip text inside hidden ancestors
                let hidden = desc.ancestors().any(|a| match a.value() {
                    Node::Element(el) => {
                        matches!(
                            el.name().to_ascii_lowercase().as_str(),
                            "style" | "script" | "head" | "title" | "noscript" | "template"
                        ) || is_hidden_element(el)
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

fn has_no_other_text_siblings(node: NodeRef<'_, Node>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    parent.children().all(|sib| {
        if sib.id() == node.id() {
            return true;
        }
        match sib.value() {
            Node::Text(t) => strip_invisible_chars(t).trim().is_empty(),
            _ => false,
        }
    })
}

/// Detect hidden preheader / screen-reader / invisible spacer elements in HTML emails.
fn is_hidden_element(el: &Element) -> bool {
    if el.attr("hidden").is_some() {
        return true;
    }
    if el
        .attr("aria-hidden")
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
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
            || compact.contains("max-height:0")
            || compact.contains("font-size:0")
            || (compact.contains("overflow:hidden") && compact.contains("height:0"))
        {
            return true;
        }
    }
    false
}

/// Parse inline `style="..."` and legacy HTML attributes (`bgcolor`, `align`, `color`).
fn parse_element_style(el: &Element) -> InlineStyle {
    let mut st = InlineStyle::default();

    if let Some(bgcolor) = el.attr("bgcolor") {
        st.bg_color = parse_css_color(bgcolor);
    }
    if let Some(color) = el.attr("color") {
        st.text_color = parse_css_color(color);
    }
    if let Some(align) = el.attr("align") {
        st.align = parse_text_align(align);
    }

    if let Some(style) = el.attr("style") {
        for decl in style.split(';') {
            let Some((raw_k, raw_v)) = decl.split_once(':') else {
                continue;
            };
            let k = raw_k.trim().to_ascii_lowercase();
            let v = raw_v
                .trim()
                .trim_end_matches("!important")
                .trim();

            match k.as_str() {
                "background-color" => {
                    if let Some(c) = parse_css_color(v) {
                        st.bg_color = Some(c);
                    }
                }
                "background" => {
                    // Pick first color token in shorthand e.g. "#2557a7 none"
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
                "border" | "border-top" | "border-bottom" => {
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
                "border-radius" => {
                    if let Some(first) = v.split_whitespace().next() {
                        if let Some(px) = parse_px_number(first) {
                            st.border_radius = Some(px);
                        }
                    }
                }
                "text-align" => {
                    st.align = parse_text_align(v);
                }
                "font-weight" => {
                    let lower = v.to_ascii_lowercase();
                    if lower == "bold"
                        || lower == "bolder"
                        || lower
                            .parse::<u32>()
                            .map(|w| w >= 600)
                            .unwrap_or(false)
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

fn parse_text_align(v: &str) -> TextAlign {
    match v.trim().to_ascii_lowercase().as_str() {
        "center" => TextAlign::Center,
        "right" | "end" => TextAlign::Right,
        _ => TextAlign::Left,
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

/// True if a container background color is a non-white / non-black shaded panel (or subtle card tint).
fn is_distinct_card_bg(rgb: u32) -> bool {
    // Ignore pure white (#ffffff) and pure black (#000000) wrapper tables
    rgb != 0xFFFFFF && rgb != 0x000000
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
            RichBlock::ListItem { text } => {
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
            RichBlock::Row { cells } => {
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

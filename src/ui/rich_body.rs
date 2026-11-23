use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine as _;
use gpui::{Image, ImageFormat};
use serde::{Deserialize, Serialize};

pub const RICH_PAYLOAD_PREFIX: &str = "<!--ZEM_RICH_V1-->\n";

/// Maximum number of inline CID images serialized per message.
pub const MAX_INLINE_IMAGES: usize = 8;
/// Maximum raw bytes per inline CID image (768 KiB).
pub const MAX_INLINE_IMAGE_BYTES: usize = 768 * 1024;
/// Maximum rendered blocks in `EmailViewer` to keep layout fast and RAM flat.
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

#[derive(Clone, Debug)]
pub enum RichBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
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
    },
    Image {
        source: RichImageSource,
        alt: String,
        width: Option<f32>,
        height: Option<f32>,
        href: Option<String>,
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
            out.push(RichBlock::Paragraph { text: cleaned });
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

/// Lightweight streaming HTML -> `RichDocument` parser.
/// - Skips `<style>`, `<script>`, `<head>`, `<title>`, and hidden preheader blocks
///   (`display:none`, `visibility:hidden`, `opacity:0`, `max-height:0`, `font-size:0`, `hidden`).
/// - Strips invisible soft-hyphen / zero-width preheader padding (`&shy;`, `&zwnj;`, etc.).
/// - Preserves HTML `width`/`height` on `<img>` so small icons stay crisp `16–24px`.
/// - Makes linked images (`<a><img/></a>`) clickable directly instead of emitting raw tracking URLs.
fn parse_html_to_document(
    html: &str,
    cid_map: &HashMap<String, Arc<Image>>,
    raw_text: &str,
) -> RichDocument {
    let mut blocks: Vec<RichBlock> = Vec::new();
    let mut remote_image_count = 0usize;
    let mut inline_image_count = 0usize;
    let mut truncated = false;

    let mut text_buf = String::new();
    let mut quote_depth = 0usize;
    let mut heading_level: Option<u8> = None;
    let mut in_list_item = false;
    let mut in_pre = false;
    let mut active_link_url: Option<String> = None;
    let mut active_link_is_button = false;
    let mut active_link_had_image = false;
    let mut link_label_buf = String::new();

    // Stack of hidden container tags (e.g. preheader <div style="display:none">)
    let mut hidden_tag_stack: Vec<String> = Vec::new();

    let flush_text = |buf: &mut String,
                      out: &mut Vec<RichBlock>,
                      heading_level: Option<u8>,
                      quote_depth: usize,
                      in_list_item: bool,
                      in_pre: bool| {
        let stripped = strip_invisible_chars(buf);
        buf.clear();
        let content = if in_pre {
            stripped.trim_end().to_string()
        } else {
            collapse_whitespace(&stripped)
        };
        if content.is_empty() {
            return;
        }
        if let Some(lvl) = heading_level {
            out.push(RichBlock::Heading {
                level: lvl,
                text: content,
            });
        } else if in_pre {
            out.push(RichBlock::CodeBlock { text: content });
        } else if quote_depth > 0 {
            out.push(RichBlock::Quote { text: content });
        } else if in_list_item {
            out.push(RichBlock::ListItem { text: content });
        } else {
            out.push(RichBlock::Paragraph { text: content });
        }
    };

    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if blocks.len() >= MAX_RICH_BLOCKS {
            truncated = true;
            break;
        }

        if bytes[i] == b'<' {
            // HTML comment <!-- ... -->
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
            }

            let Some(close_rel) = html[i + 1..].find('>') else {
                break;
            };
            let tag_raw = &html[i + 1..i + 1 + close_rel];
            i += close_rel + 2;

            let trimmed = tag_raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('?') {
                continue;
            }
            let is_closing = trimmed.starts_with('/');
            let is_self_closing = trimmed.ends_with('/');
            let tag_body = trimmed.trim_start_matches('/').trim_end_matches('/').trim();
            let tag_name = tag_body
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();

            // Skip raw-text elements immediately
            if !is_closing && matches!(tag_name.as_str(), "style" | "script" | "head" | "title") {
                let closing = format!("</{tag_name}");
                if let Some(end_rel) = find_ascii_case_insensitive(&html[i..], &closing) {
                    let after_close = i + end_rel + closing.len();
                    if let Some(gt_rel) = html[after_close..].find('>') {
                        i = after_close + gt_rel + 1;
                    } else {
                        i = bytes.len();
                    }
                } else {
                    i = bytes.len();
                }
                continue;
            }

            // If we are inside a hidden subtree (e.g. preheader div with display:none),
            // track matching open/close tags until we exit the hidden root.
            if !hidden_tag_stack.is_empty() {
                if is_closing {
                    if let Some(pos) = hidden_tag_stack.iter().rposition(|t| t == &tag_name) {
                        hidden_tag_stack.truncate(pos);
                    }
                } else if !is_self_closing && !is_void_html_tag(&tag_name) {
                    if hidden_tag_stack.last().map(String::as_str) == Some(tag_name.as_str()) {
                        hidden_tag_stack.push(tag_name);
                    }
                }
                continue;
            }

            // Detect hidden elements (preheaders, screen-reader-only / collapsed email spacers)
            if !is_closing
                && !is_self_closing
                && !is_void_html_tag(&tag_name)
                && is_hidden_element(tag_body)
            {
                hidden_tag_stack.push(tag_name);
                continue;
            }

            if !is_closing {
                match tag_name.as_str() {
                    "br" => {
                        if active_link_url.is_some() {
                            link_label_buf.push(' ');
                        } else {
                            text_buf.push('\n');
                        }
                    }
                    "hr" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        blocks.push(RichBlock::Divider);
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        heading_level = tag_name[1..].parse::<u8>().ok();
                    }
                    "p" | "div" | "tr" | "section" | "article" | "header" | "footer" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                    }
                    "blockquote" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        quote_depth += 1;
                    }
                    "li" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        in_list_item = true;
                    }
                    "pre" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        in_pre = true;
                    }
                    "td" | "th" => {
                        if !text_buf.is_empty() && !text_buf.ends_with(' ') {
                            text_buf.push(' ');
                        }
                    }
                    "a" => {
                        if let Some(href) = extract_attr(tag_body, "href") {
                            let href = decode_html_entities(&href).trim().to_string();
                            if href.starts_with("http://")
                                || href.starts_with("https://")
                                || href.starts_with("mailto:")
                            {
                                active_link_url = Some(href);
                                active_link_is_button = looks_like_cta_button(tag_body);
                                active_link_had_image = false;
                                link_label_buf.clear();
                            }
                        }
                    }
                    "img" => {
                        if let Some(src) = extract_attr(tag_body, "src") {
                            let src = decode_html_entities(&src).trim().to_string();
                            let alt = extract_attr(tag_body, "alt")
                                .map(|a| decode_html_entities(&a))
                                .unwrap_or_default();
                            if !is_tracking_pixel(tag_body, &src) {
                                let resolved = if let Some(cid_part) = src.strip_prefix("cid:") {
                                    cid_map
                                        .get(&normalize_cid(cid_part))
                                        .cloned()
                                        .map(RichImageSource::Embedded)
                                } else if src.starts_with("data:image/") {
                                    decode_data_uri_image(&src).map(RichImageSource::Embedded)
                                } else if src.starts_with("https://") || src.starts_with("http://")
                                {
                                    Some(RichImageSource::Remote(src))
                                } else {
                                    None
                                };

                                if let Some(source) = resolved {
                                    flush_text(
                                        &mut text_buf,
                                        &mut blocks,
                                        heading_level,
                                        quote_depth,
                                        in_list_item,
                                        in_pre,
                                    );
                                    let width = extract_dimension(tag_body, "width");
                                    let height = extract_dimension(tag_body, "height");
                                    let href = active_link_url.clone();
                                    if active_link_url.is_some() {
                                        active_link_had_image = true;
                                    }
                                    match &source {
                                        RichImageSource::Embedded(_) => inline_image_count += 1,
                                        RichImageSource::Remote(_) => remote_image_count += 1,
                                    }
                                    blocks.push(RichBlock::Image {
                                        source,
                                        alt,
                                        width,
                                        height,
                                        href,
                                    });
                                }
                            }
                        }
                    }
                    _ => {}
                }
            } else {
                match tag_name.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        heading_level = None;
                    }
                    "p" | "div" | "tr" | "section" | "article" | "header" | "footer" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                    }
                    "blockquote" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        quote_depth = quote_depth.saturating_sub(1);
                    }
                    "li" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        in_list_item = false;
                    }
                    "pre" => {
                        flush_text(
                            &mut text_buf,
                            &mut blocks,
                            heading_level,
                            quote_depth,
                            in_list_item,
                            in_pre,
                        );
                        in_pre = false;
                    }
                    "a" => {
                        if let Some(url) = active_link_url.take() {
                            let is_button = active_link_is_button;
                            let had_image = active_link_had_image;
                            active_link_is_button = false;
                            active_link_had_image = false;

                            let cleaned = strip_invisible_chars(&link_label_buf);
                            let label = collapse_whitespace(&cleaned);
                            link_label_buf.clear();

                            // If this <a> only wrapped an <img>, the image itself is already clickable —
                            // don't dump a raw tracking URL bar underneath it!
                            if label.is_empty() && had_image {
                                continue;
                            }

                            if !url.is_empty() {
                                flush_text(
                                    &mut text_buf,
                                    &mut blocks,
                                    heading_level,
                                    quote_depth,
                                    in_list_item,
                                    in_pre,
                                );
                                let display = if label.is_empty() {
                                    shorten_url_display(&url)
                                } else {
                                    label
                                };
                                blocks.push(RichBlock::Link {
                                    label: display,
                                    url,
                                    is_button,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else {
            let next_tag = html[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
            if hidden_tag_stack.is_empty() {
                let decoded = decode_html_entities(&html[i..next_tag]);
                if active_link_url.is_some() {
                    link_label_buf.push_str(&decoded);
                } else {
                    text_buf.push_str(&decoded);
                }
            }
            i = next_tag;
        }
    }

    if !truncated {
        flush_text(
            &mut text_buf,
            &mut blocks,
            heading_level,
            quote_depth,
            in_list_item,
            in_pre,
        );
    }

    RichDocument {
        blocks,
        raw_text: raw_text.to_string(),
        raw_html: None,
        remote_image_count,
        inline_image_count,
        truncated,
    }
}

fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Detect hidden preheader / screen-reader / invisible spacer elements in HTML emails.
fn is_hidden_element(tag_body: &str) -> bool {
    let lower = tag_body.to_ascii_lowercase();
    if lower.contains(" hidden") || lower.contains("aria-hidden=\"true\"") {
        return true;
    }
    if let Some(style) = extract_attr(tag_body, "style") {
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

/// Heuristic: does an `<a>` tag look like a styled CTA button (background color / border / padding)?
fn looks_like_cta_button(tag_body: &str) -> bool {
    if let Some(style) = extract_attr(tag_body, "style") {
        let lower = style.to_ascii_lowercase();
        if lower.contains("background-color")
            || lower.contains("background:")
            || lower.contains("border-radius")
            || lower.contains("border:")
        {
            return true;
        }
    }
    if let Some(class) = extract_attr(tag_body, "class") {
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
fn extract_dimension(tag_body: &str, prop: &str) -> Option<f32> {
    if let Some(val) = extract_attr(tag_body, prop) {
        if let Some(px_val) = parse_px_number(&val) {
            return Some(px_val);
        }
    }
    if let Some(style) = extract_attr(tag_body, "style") {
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
    let trimmed = raw.trim().to_ascii_lowercase();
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

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n))
}

fn is_tracking_pixel(tag_body: &str, src: &str) -> bool {
    let is_tiny = |attr: &str| {
        extract_dimension(tag_body, attr)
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

fn extract_attr(tag_body: &str, attr: &str) -> Option<String> {
    let lower = tag_body.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let mut search_from = 0usize;
    while let Some(pos) = lower[search_from..].find(&needle) {
        let abs = search_from + pos;
        let prev_ok = abs == 0
            || lower.as_bytes()[abs - 1].is_ascii_whitespace()
            || lower.as_bytes()[abs - 1] == b'/';
        if !prev_ok {
            search_from = abs + needle.len();
            continue;
        }
        let val_start = abs + needle.len();
        let rest = tag_body[val_start..].trim_start();
        if let Some(stripped) = rest.strip_prefix('"') {
            return stripped.split('"').next().map(|s| s.to_string());
        } else if let Some(stripped) = rest.strip_prefix('\'') {
            return stripped.split('\'').next().map(|s| s.to_string());
        } else {
            return rest
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .map(|s| s.to_string());
        }
    }
    None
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

pub fn html_to_plain_text(html: &str) -> String {
    let doc = parse_html_to_document(html, &HashMap::new(), "");
    let mut out = String::new();
    for block in doc.blocks {
        match block {
            RichBlock::Heading { text, .. }
            | RichBlock::Paragraph { text }
            | RichBlock::CodeBlock { text } => {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                out.push_str(&text);
            }
            RichBlock::Quote { text } => {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                out.push_str("> ");
                out.push_str(&text);
            }
            RichBlock::ListItem { text } => {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str("• ");
                out.push_str(&text);
            }
            RichBlock::Link { label, url, .. } => {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&format!("{label} ({url})"));
            }
            RichBlock::Divider => out.push_str("\n---\n"),
            RichBlock::Image { .. } => {}
        }
    }
    out
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';').filter(|&p| p <= 12) {
            let entity = &after[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" | "ensp" | "emsp" | "thinsp" | "hairsp" => Some(' '),
                "shy" => Some('\u{00AD}'),
                "zwnj" => Some('\u{200C}'),
                "zwj" => Some('\u{200D}'),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "hellip" => Some('…'),
                "middot" => Some('·'),
                "bull" => Some('•'),
                "copy" => Some('©'),
                "reg" => Some('®'),
                "trade" => Some('™'),
                "lsquo" => Some('‘'),
                "rsquo" => Some('’'),
                "ldquo" => Some('“'),
                "rdquo" => Some('”'),
                "euro" => Some('€'),
                "pound" => Some('£'),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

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
    Heading { level: u8, text: String },
    Paragraph { text: String },
    Quote { text: String },
    ListItem { text: String },
    CodeBlock { text: String },
    Link { label: String, url: String },
    Image { source: RichImageSource, alt: String },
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
                // If the email had attached images not referenced via cid:, append them at the end.
                if doc.inline_image_count == 0 && !extra_images.is_empty() {
                    for (name, img) in extra_images.into_iter().take(4) {
                        doc.inline_image_count += 1;
                        doc.blocks.push(RichBlock::Image {
                            source: RichImageSource::Embedded(img),
                            alt: name,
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
                });
            }
            return doc;
        }

        // Legacy cached raw HTML (e.g. if raw string starts with <html / <!doctype)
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
        if !buf.is_empty() {
            out.push(RichBlock::Paragraph {
                text: std::mem::take(buf),
            });
        }
    };
    let flush_quote = |buf: &mut String, out: &mut Vec<RichBlock>| {
        if !buf.is_empty() {
            out.push(RichBlock::Quote {
                text: std::mem::take(buf),
            });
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
/// Extracts headings, paragraphs, blockquotes, lists, links, `<hr>`, and `<img>`
/// (both `cid:` / `data:` inline images and `https://` remote images, filtering 1x1 trackers).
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
    let mut in_skip_tag: Option<&'static str> = None;
    let mut quote_depth = 0usize;
    let mut heading_level: Option<u8> = None;
    let mut in_list_item = false;
    let mut in_pre = false;
    let mut active_link_url: Option<String> = None;
    let mut link_label_buf = String::new();

    let flush_text = |buf: &mut String,
                      out: &mut Vec<RichBlock>,
                      heading_level: Option<u8>,
                      quote_depth: usize,
                      in_list_item: bool,
                      in_pre: bool| {
        let content = if in_pre {
            buf.trim_end().to_string()
        } else {
            collapse_whitespace(buf)
        };
        buf.clear();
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
            if trimmed.is_empty() {
                continue;
            }
            let is_closing = trimmed.starts_with('/');
            let tag_body = trimmed.trim_start_matches('/').trim_end_matches('/').trim();
            let tag_name = tag_body
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();

            if let Some(skip) = in_skip_tag {
                if is_closing && tag_name == skip {
                    in_skip_tag = None;
                }
                continue;
            }

            if !is_closing {
                match tag_name.as_str() {
                    "style" => {
                        in_skip_tag = Some("style");
                        continue;
                    }
                    "script" => {
                        in_skip_tag = Some("script");
                        continue;
                    }
                    "head" => {
                        in_skip_tag = Some("head");
                        continue;
                    }
                    "title" => {
                        in_skip_tag = Some("title");
                        continue;
                    }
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
                            let href = decode_html_entities(&href);
                            if href.starts_with("http://")
                                || href.starts_with("https://")
                                || href.starts_with("mailto:")
                            {
                                active_link_url = Some(href);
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
                                    match &source {
                                        RichImageSource::Embedded(_) => inline_image_count += 1,
                                        RichImageSource::Remote(_) => remote_image_count += 1,
                                    }
                                    blocks.push(RichBlock::Image { source, alt });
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
                            let label = collapse_whitespace(&link_label_buf);
                            link_label_buf.clear();
                            if !label.is_empty() && label != url {
                                if !text_buf.is_empty() && !text_buf.ends_with(' ') {
                                    text_buf.push(' ');
                                }
                                text_buf.push_str(&label);
                            }
                            // Only emit standalone clickable link pill if it's a meaningful CTA/URL
                            if !url.is_empty() {
                                flush_text(
                                    &mut text_buf,
                                    &mut blocks,
                                    heading_level,
                                    quote_depth,
                                    in_list_item,
                                    in_pre,
                                );
                                let display = if label.is_empty() { url.clone() } else { label };
                                blocks.push(RichBlock::Link {
                                    label: display,
                                    url,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else {
            let next_tag = html[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
            let decoded = decode_html_entities(&html[i..next_tag]);
            if active_link_url.is_some() {
                link_label_buf.push_str(&decoded);
            } else {
                text_buf.push_str(&decoded);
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

fn is_tracking_pixel(tag_body: &str, src: &str) -> bool {
    let is_one_px = |attr: &str| {
        extract_attr(tag_body, attr)
            .map(|v| matches!(v.trim().trim_end_matches("px"), "0" | "1"))
            .unwrap_or(false)
    };
    if is_one_px("width") && is_one_px("height") {
        return true;
    }
    let lower = src.to_ascii_lowercase();
    lower.contains("open.gif") || lower.contains("/track/") || lower.contains("pixel.")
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
            RichBlock::Heading { text, .. } | RichBlock::Paragraph { text } | RichBlock::CodeBlock { text } => {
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
            RichBlock::Link { label, url } => {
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
        if let Some(semi) = after.find(';').filter(|&p| p <= 10) {
            let entity = &after[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "hellip" => Some('…'),
                "copy" => Some('©'),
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

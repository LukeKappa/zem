//! Embedded monochrome vector icons from Ionicons 7.4.0 (MIT License).

use std::borrow::Cow;

use gpui::prelude::*;
use gpui::{AssetSource, Hsla, Pixels, Result, SharedString, Svg, svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconName {
    Mail,
    Inbox,
    Star,
    StarFilled,
    Compose,
    Settings,
    PanelLeft,
    Search,
    Close,
    Plus,
    Send,
    FileEdit,
    Archive,
    ShieldAlert,
    Trash,
    Bookmark,
    Tag,
    CircleDot,
    Circle,
    Reply,
    ReplyAll,
    Forward,
    ExternalLink,
    Image,
    FileText,
    ArrowLeft,
    Refresh,
    Keyboard,
    Palette,
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    Attach,
    Download,
}

impl IconName {
    pub const ALL: [Self; 34] = [
        Self::Mail,
        Self::Inbox,
        Self::Star,
        Self::StarFilled,
        Self::Compose,
        Self::Settings,
        Self::PanelLeft,
        Self::Search,
        Self::Close,
        Self::Plus,
        Self::Send,
        Self::FileEdit,
        Self::Archive,
        Self::ShieldAlert,
        Self::Trash,
        Self::Bookmark,
        Self::Tag,
        Self::CircleDot,
        Self::Circle,
        Self::Reply,
        Self::ReplyAll,
        Self::Forward,
        Self::ExternalLink,
        Self::Image,
        Self::FileText,
        Self::ArrowLeft,
        Self::Refresh,
        Self::Keyboard,
        Self::Palette,
        Self::WindowMinimize,
        Self::WindowMaximize,
        Self::WindowRestore,
        Self::Attach,
        Self::Download,
    ];

    pub const fn path(self) -> &'static str {
        match self {
            Self::Mail => "icons/mail.svg",
            Self::Inbox => "icons/inbox.svg",
            Self::Star => "icons/star.svg",
            Self::StarFilled => "icons/star_filled.svg",
            Self::Compose => "icons/compose.svg",
            Self::Settings => "icons/settings.svg",
            Self::PanelLeft => "icons/panel_left.svg",
            Self::Search => "icons/search.svg",
            Self::Close => "icons/close.svg",
            Self::Plus => "icons/plus.svg",
            Self::Send => "icons/send.svg",
            Self::FileEdit => "icons/file_edit.svg",
            Self::Archive => "icons/archive.svg",
            Self::ShieldAlert => "icons/shield_alert.svg",
            Self::Trash => "icons/trash.svg",
            Self::Bookmark => "icons/bookmark.svg",
            Self::Tag => "icons/tag.svg",
            Self::CircleDot => "icons/circle_dot.svg",
            Self::Circle => "icons/circle.svg",
            Self::Reply => "icons/reply.svg",
            Self::ReplyAll => "icons/reply_all.svg",
            Self::Forward => "icons/forward.svg",
            Self::ExternalLink => "icons/external_link.svg",
            Self::Image => "icons/image.svg",
            Self::FileText => "icons/file_text.svg",
            Self::ArrowLeft => "icons/arrow_left.svg",
            Self::Refresh => "icons/refresh.svg",
            Self::Keyboard => "icons/keyboard.svg",
            Self::Palette => "icons/palette.svg",
            Self::WindowMinimize => "icons/window_minimize.svg",
            Self::WindowMaximize => "icons/window_maximize.svg",
            Self::WindowRestore => "icons/window_restore.svg",
            Self::Attach => "icons/attach.svg",
            Self::Download => "icons/download.svg",
        }
    }

    pub const fn svg_bytes(self) -> &'static [u8] {
        match self {
            // mail-outline
            Self::Mail => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><rect x="48" y="96" width="416" height="320" rx="40" ry="40" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M112 160l144 112 144-112"/></svg>"##.as_bytes(),
            // file-tray-outline
            Self::Inbox => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M384 80H128c-26 0-43 14-48 40L48 272v112a48.14 48.14 0 0048 48h320a48.14 48.14 0 0048-48V272l-32-152c-5-27-23-40-48-40z" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M48 272h144M320 272h144M192 272a64 64 0 00128 0"/></svg>"##.as_bytes(),
            // star-outline
            Self::Star => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M480 208H308L256 48l-52 160H32l140 96-54 160 138-100 138 100-54-160z" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // star
            Self::StarFilled => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M394 480a16 16 0 01-9.39-3L256 383.76 127.39 477a16 16 0 01-24.55-18.08L153 310.35 23 221.2a16 16 0 019-29.2h160.38l48.4-148.95a16 16 0 0130.44 0l48.4 149H480a16 16 0 019.05 29.2L359 310.35l50.13 148.53A16 16 0 01394 480z"/></svg>"##.as_bytes(),
            // create-outline
            Self::Compose => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M384 224v184a40 40 0 01-40 40H104a40 40 0 01-40-40V168a40 40 0 0140-40h167.48" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path d="M459.94 53.25a16.06 16.06 0 00-23.22-.56L424.35 65a8 8 0 000 11.31l11.34 11.32a8 8 0 0011.34 0l12.06-12c6.1-6.09 6.67-16.01.85-22.38zM399.34 90L218.82 270.2a9 9 0 00-2.31 3.93L208.16 299a3.91 3.91 0 004.86 4.86l24.85-8.35a9 9 0 003.93-2.31L422 112.66a9 9 0 000-12.66l-9.95-10a9 9 0 00-12.71 0z"/></svg>"##.as_bytes(),
            // settings-outline
            Self::Settings => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M262.29 192.31a64 64 0 1057.4 57.4 64.13 64.13 0 00-57.4-57.4zM416.39 256a154.34 154.34 0 01-1.53 20.79l45.21 35.46a10.81 10.81 0 012.45 13.75l-42.77 74a10.81 10.81 0 01-13.14 4.59l-44.9-18.08a16.11 16.11 0 00-15.17 1.75A164.48 164.48 0 01325 400.8a15.94 15.94 0 00-8.82 12.14l-6.73 47.89a11.08 11.08 0 01-10.68 9.17h-85.54a11.11 11.11 0 01-10.69-8.87l-6.72-47.82a16.07 16.07 0 00-9-12.22 155.3 155.3 0 01-21.46-12.57 16 16 0 00-15.11-1.71l-44.89 18.07a10.81 10.81 0 01-13.14-4.58l-42.77-74a10.8 10.8 0 012.45-13.75l38.21-30a16.05 16.05 0 006-14.08c-.36-4.17-.58-8.33-.58-12.5s.21-8.27.58-12.35a16 16 0 00-6.07-13.94l-38.19-30A10.81 10.81 0 0149.48 186l42.77-74a10.81 10.81 0 0113.14-4.59l44.9 18.08a16.11 16.11 0 0015.17-1.75A164.48 164.48 0 01187 111.2a15.94 15.94 0 008.82-12.14l6.73-47.89A11.08 11.08 0 01213.23 42h85.54a11.11 11.11 0 0110.69 8.87l6.72 47.82a16.07 16.07 0 009 12.22 155.3 155.3 0 0121.46 12.57 16 16 0 0015.11 1.71l44.89-18.07a10.81 10.81 0 0113.14 4.58l42.77 74a10.8 10.8 0 01-2.45 13.75l-38.21 30a16.05 16.05 0 00-6.05 14.08c.33 4.14.55 8.3.55 12.47z" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // menu-outline
            Self::PanelLeft => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path fill="none" stroke="#000000" stroke-linecap="round" stroke-miterlimit="10" stroke-width="32" d="M80 160h352M80 256h352M80 352h352"/></svg>"##.as_bytes(),
            // search-outline
            Self::Search => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M221.09 64a157.09 157.09 0 10157.09 157.09A157.1 157.1 0 00221.09 64z" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><path fill="none" stroke="#000000" stroke-linecap="round" stroke-miterlimit="10" stroke-width="32" d="M338.29 338.29L448 448"/></svg>"##.as_bytes(),
            // close-outline
            Self::Close => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M368 368L144 144M368 144L144 368"/></svg>"##.as_bytes(),
            // add-outline
            Self::Plus => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M256 112v288M400 256H112"/></svg>"##.as_bytes(),
            // paper-plane-outline
            Self::Send => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M53.12 199.94l400-151.39a8 8 0 0110.33 10.33l-151.39 400a8 8 0 01-15-.34l-67.4-166.09a16 16 0 00-10.11-10.11L53.46 215a8 8 0 01-.34-15.06zM460 52L227 285" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // document-outline
            Self::FileEdit => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M416 221.25V416a48 48 0 01-48 48H144a48 48 0 01-48-48V96a48 48 0 0148-48h98.75a32 32 0 0122.62 9.37l141.26 141.26a32 32 0 019.37 22.62z" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/><path d="M256 56v120a32 32 0 0032 32h120" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // archive-outline
            Self::Archive => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M80 152v256a40.12 40.12 0 0040 40h272a40.12 40.12 0 0040-40V152" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><rect x="48" y="64" width="416" height="80" rx="28" ry="28" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M320 304l-64 64-64-64M256 345.89V224"/></svg>"##.as_bytes(),
            // alert-circle-outline
            Self::ShieldAlert => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M448 256c0-106-86-192-192-192S64 150 64 256s86 192 192 192 192-86 192-192z" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><path d="M250.26 166.05L256 288l5.73-121.95a5.74 5.74 0 00-5.79-6h0a5.74 5.74 0 00-5.68 6z" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path d="M256 367.91a20 20 0 1120-20 20 20 0 01-20 20z"/></svg>"##.as_bytes(),
            // trash-outline
            Self::Trash => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M112 112l20 320c.95 18.49 14.4 32 32 32h184c17.67 0 30.87-13.51 32-32l20-320" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path stroke="#000000" stroke-linecap="round" stroke-miterlimit="10" stroke-width="32" d="M80 112h352"/><path d="M192 112V72h0a23.93 23.93 0 0124-24h80a23.93 23.93 0 0124 24h0v40M256 176v224M184 176l8 224M328 176l-8 224" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // bookmark-outline
            Self::Bookmark => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M352 48H160a48 48 0 00-48 48v368l144-128 144 128V96a48 48 0 00-48-48z" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // pricetag-outline
            Self::Tag => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M435.25 48h-122.9a14.46 14.46 0 00-10.2 4.2L56.45 297.9a28.85 28.85 0 000 40.7l117 117a28.85 28.85 0 0040.7 0L459.75 210a14.46 14.46 0 004.2-10.2v-123a28.66 28.66 0 00-28.7-28.8z" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path d="M384 160a32 32 0 1132-32 32 32 0 01-32 32z"/></svg>"##.as_bytes(),
            // mail-unread-outline
            Self::CircleDot => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M320 96H88a40 40 0 00-40 40v240a40 40 0 0040 40h334.73a40 40 0 0040-40V239" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M112 160l144 112 87-65.67"/><circle cx="431.95" cy="128.05" r="47.95"/><path d="M432 192a63.95 63.95 0 1163.95-63.95A64 64 0 01432 192zm0-95.9a32 32 0 1031.95 32 32 32 0 00-31.95-32z"/></svg>"##.as_bytes(),
            // mail-open-outline
            Self::Circle => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M441.6 171.61L266.87 85.37a24.57 24.57 0 00-21.74 0L70.4 171.61A40 40 0 0048 207.39V392c0 22.09 18.14 40 40.52 40h335c22.38 0 40.52-17.91 40.52-40V207.39a40 40 0 00-22.44-35.78z" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path d="M397.33 368L268.07 267.46a24 24 0 00-29.47 0L109.33 368M309.33 295l136-103M61.33 192l139 105" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // arrow-undo-outline
            Self::Reply => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M240 424v-96c116.4 0 159.39 33.76 208 96 0-119.23-39.57-240-208-240V88L64 256z" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // return-up-back-outline
            Self::ReplyAll => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M112 160l-64 64 64 64"/><path d="M64 224h294c58.76 0 106 49.33 106 108v20" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // arrow-redo-outline
            Self::Forward => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M448 256L272 88v96C103.57 184 64 304.77 64 424c48.61-62.24 91.6-96 208-96v96z" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // open-outline
            Self::ExternalLink => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M384 224v184a40 40 0 01-40 40H104a40 40 0 01-40-40V168a40 40 0 0140-40h167.48M336 64h112v112M224 288L440 72" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // image-outline
            Self::Image => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><rect x="48" y="80" width="416" height="352" rx="48" ry="48" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/><circle cx="336" cy="176" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><path d="M304 335.79l-90.66-90.49a32 32 0 00-43.87-1.3L48 352M224 432l123.34-123.34a32 32 0 0143.11-2L464 368" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // document-text-outline
            Self::FileText => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M416 221.25V416a48 48 0 01-48 48H144a48 48 0 01-48-48V96a48 48 0 0148-48h98.75a32 32 0 0122.62 9.37l141.26 141.26a32 32 0 019.37 22.62z" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/><path d="M256 56v120a32 32 0 0032 32h120M176 288h160M176 368h160" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // arrow-back-outline
            Self::ArrowLeft => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="48" d="M244 400L100 256l144-144M120 256h292"/></svg>"##.as_bytes(),
            // refresh-outline
            Self::Refresh => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M320 146s24.36-12-64-12a160 160 0 10160 160" fill="none" stroke="#000000" stroke-linecap="round" stroke-miterlimit="10" stroke-width="32"/><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M256 58l80 80-80 80"/></svg>"##.as_bytes(),
            // keypad-outline
            Self::Keyboard => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><circle cx="256" cy="448" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="256" cy="320" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><path d="M288 192a32 32 0 11-32-32 32 32 0 0132 32z" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="256" cy="64" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="384" cy="320" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="384" cy="192" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="384" cy="64" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="128" cy="320" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="128" cy="192" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="128" cy="64" r="32" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/></svg>"##.as_bytes(),
            // color-palette-outline
            Self::Palette => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M430.11 347.9c-6.6-6.1-16.3-7.6-24.6-9-11.5-1.9-15.9-4-22.6-10-14.3-12.7-14.3-31.1 0-43.8l30.3-26.9c46.4-41 46.4-108.2 0-149.2-34.2-30.1-80.1-45-127.8-45-55.7 0-113.9 20.3-158.8 60.1-83.5 73.8-83.5 194.7 0 268.5 41.5 36.7 97.5 55 152.9 55.4h1.7c55.4 0 110-17.9 148.8-52.4 14.4-12.7 11.99-36.6.1-47.7z" fill="none" stroke="#000000" stroke-miterlimit="10" stroke-width="32"/><circle cx="144" cy="208" r="32"/><circle cx="152" cy="311" r="32"/><circle cx="224" cy="144" r="32"/><circle cx="256" cy="367" r="48"/><circle cx="328" cy="144" r="32"/></svg>"##.as_bytes(),
            // remove-outline
            Self::WindowMinimize => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M400 256H112"/></svg>"##.as_bytes(),
            // square-outline
            Self::WindowMaximize => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M416 448H96a32.09 32.09 0 01-32-32V96a32.09 32.09 0 0132-32h320a32.09 32.09 0 0132 32v320a32.09 32.09 0 01-32 32z" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // copy-outline
            Self::WindowRestore => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><rect x="128" y="128" width="336" height="336" rx="57" ry="57" fill="none" stroke="#000000" stroke-linejoin="round" stroke-width="32"/><path d="M383.5 128l.5-24a56.16 56.16 0 00-56-56H112a64.19 64.19 0 00-64 64v216a56.16 56.16 0 0056 56h24" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/></svg>"##.as_bytes(),
            // attach-outline
            Self::Attach => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M216.08 192v143.85a40.08 40.08 0 0080.15 0l.13-188.55a67.94 67.94 0 10-135.87 0v189.82a95.51 95.51 0 10191 0V159.74" fill="none" stroke="#000000" stroke-linecap="round" stroke-miterlimit="10" stroke-width="32"/></svg>"##.as_bytes(),
            // download-outline
            Self::Download => r##"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><path d="M336 176h40a40 40 0 0140 40v208a40 40 0 01-40 40H136a40 40 0 01-40-40V216a40 40 0 0140-40h40" fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32"/><path fill="none" stroke="#000000" stroke-linecap="round" stroke-linejoin="round" stroke-width="32" d="M176 272l80 80 80-80M256 48v288"/></svg>"##.as_bytes(),
        }
    }
}

/// Embedded SVG icon asset source for GPUI.
pub struct ZemAssets;

impl AssetSource for ZemAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        for icon in IconName::ALL {
            if icon.path() == path {
                return Ok(Some(Cow::Borrowed(icon.svg_bytes())));
            }
        }
        Ok(None)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let prefix = path.trim_end_matches('/');
        let items = IconName::ALL
            .iter()
            .filter(|i| prefix.is_empty() || i.path().starts_with(prefix))
            .map(|i| SharedString::from(i.path()))
            .collect();
        Ok(items)
    }
}

/// Render a monochrome vector icon tinted with color.
#[inline]
pub fn icon(name: IconName, size: Pixels, color: Hsla) -> Svg {
    svg()
        .path(name.path())
        .w(size)
        .h(size)
        .flex_shrink_0()
        .text_color(color)
}

/// Render a monochrome vector icon inheriting 	ext_color from its parent.
#[inline]
pub fn icon_inheriting(name: IconName, size: Pixels) -> Svg {
    svg()
        .path(name.path())
        .w(size)
        .h(size)
        .flex_shrink_0()
}

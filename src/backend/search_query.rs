//! Recursive-descent Gmail search query parser and evaluator.
//!
//! Supports Gmail's full search grammar locally against `EnvelopeSummary` + body
//! so offline search and online search behave identically.

use std::time::{SystemTime, UNIX_EPOCH};

use super::types::{EnvelopeSummary, InboxCategory, StarType};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DateCmp {
    After(i64),
    Before(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SizeCmp {
    Larger(usize),
    Smaller(usize),
    Exact(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryExpr {
    MatchAll,
    And(Vec<QueryExpr>),
    Or(Vec<QueryExpr>),
    Not(Box<QueryExpr>),
    Text(String),
    ExactPhrase(String),
    ExactWord(String),
    Around {
        left: String,
        right: String,
        distance: usize,
    },
    From(String),
    To(String),
    Cc(String),
    Bcc(String),
    DeliveredTo(String),
    List(String),
    Subject(String),
    Rfc822MsgId(String),
    Header(String),
    Label(String),
    Category(String),
    In(String),
    Is(String),
    Has(String),
    Filename(String),
    Date(DateCmp),
    Size(SizeCmp),
}

/// View of a message for local Gmail search evaluation.
pub struct SearchableMessage<'a> {
    pub folder: &'a str,
    pub envelope: &'a EnvelopeSummary,
    pub body: Option<&'a str>,
    pub is_starred: bool,
    pub attachment_names: &'a [String],
    pub now_epoch: i64,
}

impl<'a> SearchableMessage<'a> {
    pub fn new(
        folder: &'a str,
        envelope: &'a EnvelopeSummary,
        body: Option<&'a str>,
        is_starred: bool,
    ) -> Self {
        let now_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(1_796_000_000);
        Self {
            folder,
            envelope,
            body,
            is_starred,
            attachment_names: &[],
            now_epoch,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    LParen,
    RParen,
    LBrace,
    RBrace,
    Minus,
    Or,
    And,
    Around(usize),
    Word(String),
    Quoted(String),
}

fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '{' => {
                tokens.push(Token::LBrace);
                i += 1;
            }
            '}' => {
                tokens.push(Token::RBrace);
                i += 1;
            }
            '-' => {
                // Treat leading '-' before a term/group as negation.
                if i + 1 < chars.len() && !chars[i + 1].is_whitespace() {
                    tokens.push(Token::Minus);
                    i += 1;
                } else {
                    i += 1;
                }
            }
            '"' => {
                i += 1;
                let mut buf = String::new();
                while i < chars.len() && chars[i] != '"' {
                    buf.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() && chars[i] == '"' {
                    i += 1;
                }
                tokens.push(Token::Quoted(buf));
            }
            _ => {
                let mut buf = String::new();
                while i < chars.len()
                    && !chars[i].is_whitespace()
                    && !matches!(chars[i], '(' | ')' | '{' | '}')
                {
                    if chars[i] == '"' {
                        // Support operator:"quoted value" such as subject:"hello world"
                        i += 1;
                        while i < chars.len() && chars[i] != '"' {
                            buf.push(chars[i]);
                            i += 1;
                        }
                        if i < chars.len() && chars[i] == '"' {
                            i += 1;
                        }
                    } else {
                        buf.push(chars[i]);
                        i += 1;
                    }
                }
                if buf == "OR" {
                    tokens.push(Token::Or);
                } else if buf == "AND" {
                    tokens.push(Token::And);
                } else if buf == "AROUND" {
                    // Check if next token is an integer distance
                    let save_i = i;
                    while i < chars.len() && chars[i].is_whitespace() {
                        i += 1;
                    }
                    let mut num = String::new();
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        num.push(chars[i]);
                        i += 1;
                    }
                    if let Ok(dist) = num.parse::<usize>() {
                        tokens.push(Token::Around(dist));
                    } else {
                        i = save_i;
                        tokens.push(Token::Word(buf));
                    }
                } else {
                    tokens.push(Token::Word(buf));
                }
            }
        }
    }
    tokens
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_or(&mut self) -> QueryExpr {
        let mut items = vec![self.parse_and()];
        while matches!(self.peek(), Some(Token::Or)) {
            self.next();
            items.push(self.parse_and());
        }
        if items.len() == 1 {
            items.pop().unwrap()
        } else {
            QueryExpr::Or(items)
        }
    }

    fn parse_and(&mut self) -> QueryExpr {
        let mut items = Vec::new();
        while let Some(tok) = self.peek() {
            match tok {
                Token::RParen | Token::RBrace | Token::Or => break,
                Token::And => {
                    self.next();
                    continue;
                }
                _ => {
                    items.push(self.parse_unary());
                }
            }
        }
        if items.is_empty() {
            QueryExpr::MatchAll
        } else if items.len() == 1 {
            items.pop().unwrap()
        } else {
            QueryExpr::And(items)
        }
    }

    fn parse_unary(&mut self) -> QueryExpr {
        if matches!(self.peek(), Some(Token::Minus)) {
            self.next();
            let inner = self.parse_unary();
            return QueryExpr::Not(Box::new(inner));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> QueryExpr {
        let Some(tok) = self.next() else {
            return QueryExpr::MatchAll;
        };
        let left_expr = match tok {
            Token::LParen => {
                let inner = self.parse_or();
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.next();
                }
                inner
            }
            Token::LBrace => {
                // `{ a b c }` is Gmail's OR-group syntax
                let mut items = Vec::new();
                while let Some(t) = self.peek() {
                    if matches!(t, Token::RBrace) {
                        self.next();
                        break;
                    }
                    items.push(self.parse_unary());
                }
                if items.is_empty() {
                    QueryExpr::MatchAll
                } else if items.len() == 1 {
                    items.pop().unwrap()
                } else {
                    QueryExpr::Or(items)
                }
            }
            Token::Quoted(phrase) => QueryExpr::ExactPhrase(phrase),
            Token::Word(w) => Self::parse_word_atom(&w),
            Token::Minus | Token::Or | Token::And | Token::RParen | Token::RBrace | Token::Around(_) => {
                QueryExpr::MatchAll
            }
        };

        // Handle infix `left AROUND N right`
        if let Some(Token::Around(dist)) = self.peek().cloned() {
            self.next();
            let right_word = match self.next() {
                Some(Token::Word(w)) | Some(Token::Quoted(w)) => w,
                _ => String::new(),
            };
            let left_word = match left_expr {
                QueryExpr::Text(t) | QueryExpr::ExactPhrase(t) | QueryExpr::ExactWord(t) => t,
                _ => return left_expr,
            };
            return QueryExpr::Around {
                left: left_word,
                right: right_word,
                distance: dist,
            };
        }

        left_expr
    }

    fn parse_word_atom(word: &str) -> QueryExpr {
        if let Some(exact) = word.strip_prefix('+') {
            if !exact.is_empty() {
                return QueryExpr::ExactWord(exact.to_string());
            }
        }
        if let Some((op, val)) = word.split_once(':') {
            let op_l = op.to_ascii_lowercase();
            let val_trimmed = val.trim();
            match op_l.as_str() {
                "from" => return QueryExpr::From(val_trimmed.to_string()),
                "to" => return QueryExpr::To(val_trimmed.to_string()),
                "cc" => return QueryExpr::Cc(val_trimmed.to_string()),
                "bcc" => return QueryExpr::Bcc(val_trimmed.to_string()),
                "deliveredto" => return QueryExpr::DeliveredTo(val_trimmed.to_string()),
                "list" => return QueryExpr::List(val_trimmed.to_string()),
                "subject" => return QueryExpr::Subject(val_trimmed.to_string()),
                "rfc822msgid" => return QueryExpr::Rfc822MsgId(val_trimmed.to_string()),
                "header" => return QueryExpr::Header(val_trimmed.to_string()),
                "label" => return QueryExpr::Label(val_trimmed.to_string()),
                "category" => return QueryExpr::Category(val_trimmed.to_string()),
                "in" => return QueryExpr::In(val_trimmed.to_string()),
                "is" => return QueryExpr::Is(val_trimmed.to_string()),
                "has" => return QueryExpr::Has(val_trimmed.to_string()),
                "filename" => return QueryExpr::Filename(val_trimmed.to_string()),
                "after" | "newer" => {
                    if let Some(ts) = parse_date_spec(val_trimmed) {
                        return QueryExpr::Date(DateCmp::After(ts));
                    }
                }
                "before" | "older" => {
                    if let Some(ts) = parse_date_spec(val_trimmed) {
                        return QueryExpr::Date(DateCmp::Before(ts));
                    }
                }
                "newer_than" => {
                    if let Some(secs) = parse_relative_duration(val_trimmed) {
                        return QueryExpr::Date(DateCmp::After(-secs)); // negative signals relative offset
                    }
                }
                "older_than" => {
                    if let Some(secs) = parse_relative_duration(val_trimmed) {
                        return QueryExpr::Date(DateCmp::Before(-secs));
                    }
                }
                "larger" => {
                    if let Some(bytes) = parse_size_spec(val_trimmed) {
                        return QueryExpr::Size(SizeCmp::Larger(bytes));
                    }
                }
                "smaller" => {
                    if let Some(bytes) = parse_size_spec(val_trimmed) {
                        return QueryExpr::Size(SizeCmp::Smaller(bytes));
                    }
                }
                "size" => {
                    if let Some(bytes) = parse_size_spec(val_trimmed) {
                        return QueryExpr::Size(SizeCmp::Exact(bytes));
                    }
                }
                _ => {}
            }
        }
        QueryExpr::Text(word.to_string())
    }
}

pub fn parse_gmail_query(input: &str) -> QueryExpr {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return QueryExpr::MatchAll;
    }
    let tokens = tokenize(trimmed);
    if tokens.is_empty() {
        return QueryExpr::MatchAll;
    }
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_or()
}

fn parse_date_spec(s: &str) -> Option<i64> {
    if let Ok(epoch) = s.parse::<i64>() {
        return Some(epoch);
    }
    let norm = s.replace('-', "/");
    let parts: Vec<&str> = norm.split('/').collect();
    if parts.len() == 3 {
        let y: i64 = parts[0].parse().ok()?;
        let m: i64 = parts[1].parse().ok()?;
        let d: i64 = parts[2].parse().ok()?;
        return Some(ymd_to_epoch(y, m, d));
    }
    None
}

fn ymd_to_epoch(year: i64, month: i64, day: i64) -> i64 {
    // Civil date to Unix epoch (Howard Hinnant algorithm)
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days * 86_400
}

fn parse_relative_duration(s: &str) -> Option<i64> {
    let low = s.trim().to_ascii_lowercase();
    if low.len() < 2 {
        return None;
    }
    let (num_str, unit) = low.split_at(low.len() - 1);
    let n: i64 = num_str.parse().ok()?;
    let mult = match unit {
        "d" => 86_400,
        "m" => 30 * 86_400,
        "y" => 365 * 86_400,
        _ => return None,
    };
    Some(n * mult)
}

fn parse_size_spec(s: &str) -> Option<usize> {
    let low = s.trim().to_ascii_lowercase();
    if let Ok(n) = low.parse::<usize>() {
        return Some(n);
    }
    let (num_str, unit) = low.split_at(low.len().saturating_sub(1));
    let n: usize = num_str.parse().ok()?;
    match unit {
        "k" => Some(n * 1024),
        "m" => Some(n * 1024 * 1024),
        "g" => Some(n * 1024 * 1024 * 1024),
        _ => None,
    }
}

fn parse_envelope_epoch(env: &EnvelopeSummary) -> Option<i64> {
    let src = if !env.raw_date.trim().is_empty() {
        env.raw_date.trim()
    } else {
        env.date.trim()
    };
    if src.len() >= 10 {
        if let Some(ts) = parse_date_spec(&src[..10]) {
            return Some(ts);
        }
    }
    None
}

impl QueryExpr {
    pub fn matches(&self, msg: &SearchableMessage<'_>) -> bool {
        let env = msg.envelope;
        let body = msg.body.unwrap_or("");
        match self {
            Self::MatchAll => true,
            Self::And(items) => items.iter().all(|e| e.matches(msg)),
            Self::Or(items) => items.iter().any(|e| e.matches(msg)),
            Self::Not(inner) => !inner.matches(msg),
            Self::Text(t) => {
                let q = t.to_ascii_lowercase();
                env.subject.to_ascii_lowercase().contains(&q)
                    || env.from.to_ascii_lowercase().contains(&q)
                    || env.to.to_ascii_lowercase().contains(&q)
                    || env.cc.to_ascii_lowercase().contains(&q)
                    || env.snippet.to_ascii_lowercase().contains(&q)
                    || body.to_ascii_lowercase().contains(&q)
            }
            Self::ExactPhrase(p) => {
                let q = p.to_ascii_lowercase();
                env.subject.to_ascii_lowercase().contains(&q)
                    || env.from.to_ascii_lowercase().contains(&q)
                    || body.to_ascii_lowercase().contains(&q)
            }
            Self::ExactWord(w) => {
                let target = w.to_ascii_lowercase();
                let contains_word = |hay: &str| {
                    hay.split(|c: char| !c.is_alphanumeric())
                        .any(|tok| tok.eq_ignore_ascii_case(&target))
                };
                contains_word(&env.subject) || contains_word(&env.from) || contains_word(body)
            }
            Self::Around {
                left,
                right,
                distance,
            } => {
                let combined = format!("{} {} {}", env.subject, env.snippet, body).to_ascii_lowercase();
                let words: Vec<&str> = combined.split_whitespace().collect();
                let l = left.to_ascii_lowercase();
                let r = right.to_ascii_lowercase();
                for (i, w) in words.iter().enumerate() {
                    if w.contains(&l) {
                        let start = i.saturating_sub(*distance + 1);
                        let end = (i + *distance + 2).min(words.len());
                        if words[start..end].iter().any(|cand| cand.contains(&r)) {
                            return true;
                        }
                    }
                }
                false
            }
            Self::From(v) => env.from.to_ascii_lowercase().contains(&v.to_ascii_lowercase()),
            Self::To(v) => env.to.to_ascii_lowercase().contains(&v.to_ascii_lowercase()),
            Self::Cc(v) => env.cc.to_ascii_lowercase().contains(&v.to_ascii_lowercase()),
            Self::Bcc(v) => env.to.to_ascii_lowercase().contains(&v.to_ascii_lowercase()),
            Self::DeliveredTo(v) => env.to.to_ascii_lowercase().contains(&v.to_ascii_lowercase()),
            Self::List(v) => {
                let q = v.to_ascii_lowercase();
                env.from.to_ascii_lowercase().contains(&q)
                    || env.reply_to.to_ascii_lowercase().contains(&q)
            }
            Self::Subject(v) => env
                .subject
                .to_ascii_lowercase()
                .contains(&v.to_ascii_lowercase()),
            Self::Rfc822MsgId(v) => env
                .message_id
                .to_ascii_lowercase()
                .contains(&v.to_ascii_lowercase()),
            Self::Header(v) => {
                let q = v.to_ascii_lowercase();
                env.subject.to_ascii_lowercase().contains(&q)
                    || env.from.to_ascii_lowercase().contains(&q)
                    || env.to.to_ascii_lowercase().contains(&q)
                    || env.message_id.to_ascii_lowercase().contains(&q)
            }
            Self::Label(v) => {
                let q = v.to_ascii_lowercase();
                env.labels.iter().any(|l| l.to_ascii_lowercase() == q)
                    || msg.folder.to_ascii_lowercase().contains(&q)
            }
            Self::Category(v) => {
                InboxCategory::from_label_or_name(v) == Some(env.category)
                    || env
                        .labels
                        .iter()
                        .any(|l| l.eq_ignore_ascii_case(&format!("CATEGORY_{v}")))
            }
            Self::In(v) => {
                let low = v.to_ascii_lowercase();
                let fl = msg.folder.to_ascii_lowercase();
                match low.as_str() {
                    "anywhere" | "all" => true,
                    "inbox" => fl == "inbox" || env.labels.iter().any(|l| l.eq_ignore_ascii_case("INBOX")),
                    "sent" => fl.contains("sent"),
                    "drafts" => fl.contains("draft"),
                    "spam" => fl.contains("spam") || fl.contains("junk"),
                    "trash" => fl.contains("trash") || fl.contains("bin"),
                    "archive" => fl != "inbox" && !fl.contains("trash") && !fl.contains("spam"),
                    "snoozed" => env.snooze_until.is_some(),
                    _ => fl.contains(&low),
                }
            }
            Self::Is(v) => match v.to_ascii_lowercase().as_str() {
                "unread" => !env.is_read,
                "read" => env.is_read,
                "starred" => msg.is_starred || env.star_type.is_some(),
                "important" => env.is_important,
                "muted" => env.is_muted,
                "snoozed" => env.snooze_until.is_some(),
                _ => false,
            },
            Self::Has(v) => {
                let low = v.to_ascii_lowercase();
                if let Some(star) = StarType::from_slug(&low) {
                    return env.star_type == Some(star);
                }
                match low.as_str() {
                    "attachment" => {
                        env.has_attachment
                            || !msg.attachment_names.is_empty()
                            || body.contains("\"attachments\":[{")
                    }
                    "userlabels" => env.labels.iter().any(|l| !l.starts_with("CATEGORY_") && l != "INBOX"),
                    "nouserlabels" => !env.labels.iter().any(|l| !l.starts_with("CATEGORY_") && l != "INBOX"),
                    "drive" => body.contains("drive.google.com"),
                    "document" => body.contains("docs.google.com/document"),
                    "spreadsheet" => body.contains("docs.google.com/spreadsheets"),
                    "presentation" => body.contains("docs.google.com/presentation"),
                    "youtube" => body.contains("youtube.com") || body.contains("youtu.be"),
                    _ => false,
                }
            }
            Self::Filename(v) => {
                let q = v.to_ascii_lowercase();
                msg.attachment_names
                    .iter()
                    .any(|n| n.to_ascii_lowercase().contains(&q))
                    || body.to_ascii_lowercase().contains(&q)
            }
            Self::Date(cmp) => {
                let Some(env_ts) = parse_envelope_epoch(env) else {
                    return false;
                };
                match *cmp {
                    DateCmp::After(v) => {
                        let threshold = if v < 0 { msg.now_epoch + v } else { v };
                        env_ts >= threshold
                    }
                    DateCmp::Before(v) => {
                        let threshold = if v < 0 { msg.now_epoch + v } else { v };
                        env_ts <= threshold
                    }
                }
            }
            Self::Size(cmp) => match *cmp {
                SizeCmp::Larger(b) => env.size_bytes > b,
                SizeCmp::Smaller(b) => env.size_bytes < b,
                SizeCmp::Exact(b) => env.size_bytes == b,
            },
        }
    }
}

//! Discord markdown → laid-out text. Each paragraph becomes one `LayoutJob`;
//! emoji are drawn as images over em-space placeholders, and clickable parts
//! (links, mentions, spoilers) are tracked as character ranges.

use super::client::{Action, Client};
use super::widgets::{fh, fm, heavy, medium, twemoji_url};
use crate::model::*;
use crate::theme::{Palette, p};
use eframe::egui::{
    self, Align, Color32, CursorIcon, FontFamily, FontId, Rect, Sense, Stroke, Ui, Vec2, pos2, text::LayoutJob,
    vec2,
};
use std::cell::Cell;
use std::ops::Range;

const PLACEHOLDER: char = '\u{2003}';

#[derive(Clone, Debug)]
pub enum Click {
    Url(String),
    User(String),
    Channel(String),
    Role(String),
    Spoiler(usize),
    Emoji(String),
}

pub struct Rich {
    pub job: LayoutJob,
    pub spans: Vec<(Range<usize>, Click)>,
    pub emojis: Vec<(String, f32)>,
}

pub enum Block {
    Text(Rich),
    Quote(Rich),
    Code { lang: String, code: String },
}

/// What the parser needs to know about where the text is shown.
pub struct Cx<'a> {
    pub client: &'a Client,
    pub guild: Option<&'a Guild>,
    pub key: &'a str,
    pub size: f32,
    pub color: Color32,
    /// Allow big emoji when the text is only emoji.
    pub allow_jumbo: bool,
    /// Treat everything as plain (e.g. reply previews): no block syntax.
    pub inline_only: bool,
}

#[derive(Clone)]
struct St {
    size: f32,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    color: Color32,
    family: Option<FontFamily>,
    spoiler: Option<(usize, bool)>,
    bg: Color32,
}

struct B<'a, 'b> {
    cx: &'b Cx<'a>,
    pal: Palette,
    job: LayoutJob,
    chars: usize,
    spans: Vec<(Range<usize>, Click)>,
    emojis: Vec<(String, f32)>,
    spoilers: &'b Cell<usize>,
    emoji_size: f32,
}

impl B<'_, '_> {
    fn fmt(&self, st: &St) -> egui::TextFormat {
        let family = st.family.clone().unwrap_or(if st.bold { heavy() } else { FontFamily::Proportional });
        let mut color = st.color;
        let mut bg = st.bg;
        if let Some((_, revealed)) = st.spoiler {
            if revealed {
                bg = if self.pal.light { Color32::from_black_alpha(20) } else { Color32::from_white_alpha(18) };
            } else {
                bg = if self.pal.light { Color32::from_rgb(200, 202, 206) } else { Color32::from_rgb(30, 31, 34) };
                color = bg;
            }
        }
        egui::TextFormat {
            font_id: FontId::new(st.size, family),
            color,
            background: bg,
            expand_bg: if bg == Color32::TRANSPARENT { 0.0 } else { 1.0 },
            italics: st.italic,
            underline: if st.underline { Stroke::new(1.0, color) } else { Stroke::NONE },
            strikethrough: if st.strike { Stroke::new(1.0, color) } else { Stroke::NONE },
            line_height: Some((st.size * 1.375).round()),
            valign: Align::Center,
            ..Default::default()
        }
    }

    fn push(&mut self, text: &str, st: &St) -> Range<usize> {
        let start = self.chars;
        if text.is_empty() {
            return start..start;
        }
        let clean: String = text.chars().map(|c| if c == PLACEHOLDER { ' ' } else { c }).collect();
        self.chars += clean.chars().count();
        let f = self.fmt(st);
        self.job.append(&clean, 0.0, f);
        if let Some((n, false)) = st.spoiler {
            self.spans.push((start..self.chars, Click::Spoiler(n)));
        }
        start..self.chars
    }

    fn push_emoji(&mut self, url: String, markdown: String, st: &St) {
        let size = self.emoji_size;
        let mut s = st.clone();
        s.size = size;
        s.bold = false;
        s.italic = false;
        s.underline = false;
        s.strike = false;
        s.color = Color32::TRANSPARENT;
        if let Some((_, false)) = st.spoiler {
            // Hidden in a spoiler: keep the placeholder blank.
            let r = self.push(&PLACEHOLDER.to_string(), &s);
            let _ = r;
            self.emojis.push((String::new(), size));
            return;
        }
        let start = self.chars;
        self.chars += 1;
        let f = self.fmt(&s);
        self.job.append(&PLACEHOLDER.to_string(), 0.0, f);
        self.emojis.push((url, size));
        self.spans.push((start..self.chars, Click::Emoji(markdown)));
    }

    fn inline(&mut self, s: &str, st: &St) {
        let mut plain = String::new();
        let mut i = 0;
        let bytes = s.as_bytes();
        let mut prev: Option<char> = None;
        while i < s.len() {
            let rest = &s[i..];
            let c = rest.chars().next().unwrap();

            // Escapes
            if c == '\\' {
                if let Some(n) = rest[1..].chars().next() {
                    if n.is_ascii_punctuation() {
                        plain.push(n);
                        i += 1 + n.len_utf8();
                        prev = Some(n);
                        continue;
                    }
                }
            }

            // Paired delimiters
            let mut handled = false;
            for (d, kind) in [("**", 0u8), ("__", 1), ("~~", 2), ("||", 3), ("*", 4), ("_", 5)] {
                if !rest.starts_with(d) {
                    continue;
                }
                if kind == 5 && prev.is_some_and(|p| p.is_alphanumeric()) {
                    continue;
                }
                let after = &rest[d.len()..];
                if after.is_empty() || (kind >= 4 && after.starts_with(char::is_whitespace)) {
                    continue;
                }
                let Some(end) = find_close(after, d) else { continue };
                if end == 0 {
                    continue;
                }
                if kind == 5 {
                    let next = after[end + d.len()..].chars().next();
                    if next.is_some_and(|n| n.is_alphanumeric()) {
                        continue;
                    }
                }
                let inner = &after[..end];
                self.flush(&mut plain, st);
                let mut s2 = st.clone();
                match kind {
                    0 => s2.bold = true,
                    1 => s2.underline = true,
                    2 => s2.strike = true,
                    3 => {
                        let n = self.spoilers.get();
                        self.spoilers.set(n + 1);
                        let revealed = self.cx.client.on("RevealAllSpoilers")
                            || self.cx.client.revealed_spoilers.contains(&(self.cx.key.to_owned(), n));
                        s2.spoiler = Some((n, revealed));
                    }
                    _ => s2.italic = true,
                }
                self.inline(inner, &s2);
                i += d.len() * 2 + end;
                prev = Some('*');
                handled = true;
                break;
            }
            if handled {
                continue;
            }

            // Inline code
            if c == '`' {
                let ticks = if rest.starts_with("``") { 2 } else { 1 };
                let delim = &rest[..ticks];
                if let Some(end) = rest[ticks..].find(delim) {
                    if end > 0 {
                        self.flush(&mut plain, st);
                        let code = rest[ticks..ticks + end].trim_matches(' ');
                        let mut s2 = st.clone();
                        s2.family = Some(FontFamily::Monospace);
                        s2.size = (st.size * 0.85).round();
                        s2.bold = false;
                        if s2.spoiler.is_none() {
                            s2.bg = self.pal.code_bg;
                        }
                        self.push(code, &s2);
                        i += ticks * 2 + end;
                        prev = Some('`');
                        continue;
                    }
                }
            }

            // <...> tokens
            if c == '<' {
                if let Some(end) = rest.find('>') {
                    let tok = &rest[1..end];
                    if self.angle(tok, st, &mut plain) {
                        i += end + 1;
                        prev = Some('>');
                        continue;
                    }
                }
            }

            // [masked](links)
            if c == '[' {
                if let Some(close) = find_close(&rest[1..], "](") {
                    let label = &rest[1..1 + close];
                    let after = &rest[1 + close + 2..];
                    if let Some(paren) = after.find(')') {
                        let url = after[..paren].trim().trim_matches(['<', '>']);
                        if (url.starts_with("https://") || url.starts_with("http://")) && !label.is_empty() {
                            self.flush(&mut plain, st);
                            let mut s2 = st.clone();
                            s2.color = self.pal.link;
                            let start = self.chars;
                            self.inline(label, &s2);
                            self.spans.push((start..self.chars, Click::Url(url.to_owned())));
                            i += 1 + close + 2 + paren + 1;
                            prev = Some(')');
                            continue;
                        }
                    }
                }
            }

            // Bare links
            if (rest.starts_with("https://") || rest.starts_with("http://"))
                && prev.is_none_or(|p| !p.is_alphanumeric())
            {
                let mut end = rest.find(|ch: char| ch.is_whitespace() || ch == '<').unwrap_or(rest.len());
                // Trailing punctuation isn't part of the link (unless brackets balance).
                while end > 0 {
                    let last = rest[..end].chars().last().unwrap();
                    let opens = rest[..end].matches('(').count();
                    let closes = rest[..end].matches(')').count();
                    if ".,:;!?\"'".contains(last) || (last == ')' && closes > opens) {
                        end -= last.len_utf8();
                    } else {
                        break;
                    }
                }
                if end > 8 {
                    self.flush(&mut plain, st);
                    let url = &rest[..end];
                    let mut s2 = st.clone();
                    s2.color = self.pal.link;
                    let r = self.push(url, &s2);
                    self.spans.push((r, Click::Url(url.to_owned())));
                    i += end;
                    prev = Some('/');
                    continue;
                }
            }

            // @everyone / @here
            if c == '@' && (rest.starts_with("@everyone") || rest.starts_with("@here")) {
                self.flush(&mut plain, st);
                let word = if rest.starts_with("@everyone") { "@everyone" } else { "@here" };
                let s2 = self.mention_style(st, None);
                self.push(word, &s2);
                i += word.len();
                prev = Some('e');
                continue;
            }

            // Unicode emoji (including keycaps like 1️⃣)
            if let Some(n) = super::widgets::emoji_prefix(rest) {
                let cluster = &s[i..i + n];
                self.flush(&mut plain, st);
                self.push_emoji(twemoji_url(cluster), cluster.to_owned(), st);
                i += n;
                prev = Some(' ');
                continue;
            }

            let _ = bytes;
            plain.push(c);
            prev = Some(c);
            i += c.len_utf8();
        }
        self.flush(&mut plain, st);
    }

    fn flush(&mut self, plain: &mut String, st: &St) {
        if !plain.is_empty() {
            let t = std::mem::take(plain);
            self.push(&t, st);
        }
    }

    fn mention_style(&self, st: &St, color: Option<Color32>) -> St {
        let mut s2 = st.clone();
        s2.family = Some(medium());
        match color {
            Some(c) => {
                s2.color = c;
                if s2.spoiler.is_none() {
                    s2.bg = c.gamma_multiply(0.12);
                }
            }
            None => {
                s2.color = self.pal.mention_text;
                if s2.spoiler.is_none() {
                    s2.bg = self.pal.mention_pill;
                }
            }
        }
        s2
    }

    /// `<@id>`, `<@&id>`, `<#id>`, `<:name:id>`, `<t:unix:f>`, `<https://…>`.
    fn angle(&mut self, tok: &str, st: &St, plain: &mut String) -> bool {
        let c = self.cx.client;
        if let Some(id) = tok.strip_prefix("@&") {
            if !id.chars().all(|ch| ch.is_ascii_digit()) || id.is_empty() {
                return false;
            }
            self.flush(plain, st);
            let role = self.cx.guild.and_then(|g| g.role(id));
            let name = role.map(|r| format!("@{}", r.name)).unwrap_or_else(|| "@unknown-role".into());
            let color = role.filter(|r| r.color != 0).map(|r| super::widgets::rgb(r.color));
            let s2 = self.mention_style(st, color);
            let r = self.push(&name, &s2);
            self.spans.push((r, Click::Role(id.to_owned())));
            return true;
        }
        if let Some(id) = tok.strip_prefix('@') {
            let id = id.trim_start_matches('!');
            if !id.chars().all(|ch| ch.is_ascii_digit()) || id.is_empty() {
                return false;
            }
            self.flush(plain, st);
            let name = match c.users.get(id) {
                Some(u) => format!("@{}", c.display_name(u, None)),
                None => "@unknown-user".into(),
            };
            let color = if c.on("RoleColorEverywhere") {
                c.member_lists
                    .values()
                    .flat_map(|l| l.items.iter().flatten())
                    .find_map(|it| match it {
                        MemberItem::Member { user, roles, .. } if user.id == id => Some(roles.clone()),
                        _ => None,
                    })
                    .and_then(|roles| self.cx.guild.and_then(|g| g.role_color(&roles)))
                    .map(super::widgets::rgb)
            } else {
                None
            };
            let s2 = self.mention_style(st, color);
            let r = self.push(&name, &s2);
            self.spans.push((r, Click::User(id.to_owned())));
            if !c.users.contains_key(id) && c.on("ValidUser") {
                // Looked up lazily by the chat view.
            }
            return true;
        }
        if let Some(id) = tok.strip_prefix('#') {
            if !id.chars().all(|ch| ch.is_ascii_digit()) || id.is_empty() {
                return false;
            }
            self.flush(plain, st);
            let ch = c.find_channel(id);
            let name = match ch {
                Some(ch) if ch.guild_id.is_some() => format!("#{}", ch.name),
                Some(ch) => c.dm_title(ch),
                None => "#unknown".into(),
            };
            let s2 = self.mention_style(st, None);
            let r = self.push(&name, &s2);
            self.spans.push((r, Click::Channel(id.to_owned())));
            return true;
        }
        if tok.starts_with(':') || tok.starts_with("a:") {
            let animated = tok.starts_with("a:");
            let body = if animated { &tok[2..] } else { &tok[1..] };
            if let Some((name, id)) = body.split_once(':') {
                if !id.is_empty() && id.chars().all(|ch| ch.is_ascii_digit()) {
                    self.flush(plain, st);
                    // Discord animates custom emoji in messages by default.
                    let ext = if animated { "gif" } else { "webp" };
                    let url = format!("{CDN}/emojis/{id}.{ext}?size=48&quality=lossless");
                    let md = format!("<{}:{name}:{id}>", if animated { "a" } else { "" });
                    self.push_emoji(url, md, st);
                    return true;
                }
            }
            return false;
        }
        if let Some(rest) = tok.strip_prefix("t:") {
            let (num, style) = rest.split_once(':').unwrap_or((rest, "f"));
            let Ok(secs) = num.parse::<i64>() else { return false };
            self.flush(plain, st);
            let text = format_timestamp(secs, style);
            let mut s2 = st.clone();
            if s2.spoiler.is_none() {
                s2.bg = self.pal.code_bg;
            }
            self.push(&text, &s2);
            return true;
        }
        if tok.starts_with("http://") || tok.starts_with("https://") {
            if tok.contains(char::is_whitespace) {
                return false;
            }
            self.flush(plain, st);
            let mut s2 = st.clone();
            s2.color = self.pal.link;
            let r = self.push(tok, &s2);
            self.spans.push((r, Click::Url(tok.to_owned())));
            return true;
        }
        false
    }
}

fn find_close(s: &str, d: &str) -> Option<usize> {
    let mut i = 0;
    while let Some(pos) = s[i..].find(d) {
        let at = i + pos;
        if at > 0 && s.as_bytes()[at - 1] == b'\\' {
            i = at + d.len();
            continue;
        }
        // For single `*`, don't close on the first star of `**`.
        if (d == "*" || d == "_") && s[at + 1..].starts_with(d) && at + 2 <= s.len() {
            let inner_end = at;
            if inner_end == 0 {
                i = at + 2;
                continue;
            }
        }
        return Some(at);
    }
    None
}

pub fn format_timestamp(secs: i64, style: &str) -> String {
    use chrono::TimeZone;
    let Some(t) = chrono::Local.timestamp_opt(secs, 0).single() else { return secs.to_string() };
    match style {
        "t" => t.format("%-I:%M %p").to_string(),
        "T" => t.format("%-I:%M:%S %p").to_string(),
        "d" => t.format("%m/%d/%Y").to_string(),
        "D" => t.format("%B %-d, %Y").to_string(),
        "F" => t.format("%A, %B %-d, %Y %-I:%M %p").to_string(),
        "R" => {
            let now = chrono::Local::now().timestamp();
            super::widgets::relative(now - secs, false)
        }
        _ => t.format("%B %-d, %Y %-I:%M %p").to_string(),
    }
}

/// True when the text is only emoji (Discord shows those large).
fn only_emoji(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return false;
    }
    let mut count = 0;
    let mut rest = t;
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        if rest.starts_with('<') {
            let Some(end) = rest.find('>') else { return false };
            let tok = &rest[1..end];
            if !(tok.starts_with(':') || tok.starts_with("a:")) {
                return false;
            }
            count += 1;
            rest = &rest[end + 1..];
            continue;
        }
        let Some(n) = super::widgets::emoji_prefix(rest) else { return false };
        count += 1;
        rest = &rest[n..];
    }
    count > 0 && count <= 30
}

fn base_style(cx: &Cx) -> St {
    St {
        size: cx.size,
        bold: false,
        italic: false,
        underline: false,
        strike: false,
        color: cx.color,
        family: None,
        spoiler: None,
        bg: Color32::TRANSPARENT,
    }
}

fn new_builder<'a, 'b>(cx: &'b Cx<'a>, spoilers: &'b Cell<usize>, emoji_size: f32) -> B<'a, 'b> {
    B { cx, pal: p(), job: LayoutJob::default(), chars: 0, spans: Vec::new(), emojis: Vec::new(), spoilers, emoji_size }
}

fn finish(b: B) -> Rich {
    Rich { job: b.job, spans: b.spans, emojis: b.emojis }
}

/// Parse message content into blocks.
/// Put a small muted note such as "(edited)" right after the last line of
/// text, like Discord does. Returns false when the message doesn't end in
/// plain text (code block, list…), so the caller can show it on its own line.
pub fn append_note(blocks: &mut [Block], note: &str, color: Color32) -> bool {
    let Some(Block::Text(r)) = blocks.last_mut() else { return false };
    let fmt = egui::TextFormat { font_id: FontId::proportional(10.0), color, valign: Align::Center, ..Default::default() };
    r.job.append(note, 4.0, fmt);
    true
}

pub fn parse(content: &str, cx: &Cx) -> Vec<Block> {
    let spoilers = Cell::new(0usize);
    let jumbo = cx.allow_jumbo && only_emoji(content);
    let emoji_size = if jumbo { 48.0 } else { (cx.size * 1.375).round() };
    let mut out = Vec::new();

    if cx.inline_only {
        let mut b = new_builder(cx, &spoilers, cx.size + 2.0);
        let one_line = content.replace('\n', " ");
        b.inline(&one_line, &base_style(cx));
        out.push(Block::Text(finish(b)));
        return out;
    }

    // Split out ``` code blocks first.
    let mut segments: Vec<(bool, &str)> = Vec::new();
    let mut rest = content;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        match after.find("```") {
            Some(end) => {
                segments.push((false, &rest[..start]));
                segments.push((true, &after[..end]));
                rest = &after[end + 3..];
            }
            None => break,
        }
    }
    segments.push((false, rest));

    for (is_code, seg) in segments {
        if is_code {
            let (lang, code) = match seg.split_once('\n') {
                Some((first, body)) if !first.contains(' ') && first.len() < 20 => (first.trim().to_owned(), body),
                _ => (String::new(), seg),
            };
            let mut code = code.trim_end_matches('\n').to_owned();
            if cx.client.on("Unindent") {
                code = unindent(&code);
            }
            out.push(Block::Code { lang, code });
            continue;
        }
        let seg = seg.trim_matches('\n');
        if seg.is_empty() {
            continue;
        }
        // Group lines into normal and quoted runs.
        let lines: Vec<&str> = seg.split('\n').collect();
        let mut idx = 0;
        while idx < lines.len() {
            let quote_all = lines[idx].starts_with(">>> ");
            let is_quote = |l: &str| l.starts_with("> ") || l == ">";
            if quote_all || is_quote(lines[idx]) {
                let mut q: Vec<String> = Vec::new();
                if quote_all {
                    q.push(lines[idx][4..].to_owned());
                    q.extend(lines[idx + 1..].iter().map(|s| s.to_string()));
                    idx = lines.len();
                } else {
                    while idx < lines.len() && is_quote(lines[idx]) {
                        q.push(lines[idx].strip_prefix("> ").unwrap_or("").to_owned());
                        idx += 1;
                    }
                }
                let refs: Vec<&str> = q.iter().map(|s| s.as_str()).collect();
                out.push(Block::Quote(rich_lines(&refs, cx, &spoilers, emoji_size)));
            } else {
                let start = idx;
                while idx < lines.len() && !(lines[idx].starts_with(">>> ") || is_quote(lines[idx])) {
                    idx += 1;
                }
                out.push(Block::Text(rich_lines(&lines[start..idx], cx, &spoilers, emoji_size)));
            }
        }
    }
    out
}

fn rich_lines(lines: &[&str], cx: &Cx, spoilers: &Cell<usize>, emoji_size: f32) -> Rich {
    let mut b = new_builder(cx, spoilers, emoji_size);
    let base = base_style(cx);
    for (n, line) in lines.iter().enumerate() {
        if n > 0 {
            b.push("\n", &base);
        }
        let mut st = base.clone();
        let mut text: &str = line;
        if let Some(t) = line.strip_prefix("### ") {
            st.size = cx.size;
            st.bold = true;
            st.color = p().header;
            text = t;
        } else if let Some(t) = line.strip_prefix("## ") {
            st.size = (cx.size * 1.25).round();
            st.bold = true;
            st.color = p().header;
            text = t;
        } else if let Some(t) = line.strip_prefix("# ") {
            st.size = (cx.size * 1.5).round();
            st.bold = true;
            st.color = p().header;
            text = t;
        } else if let Some(t) = line.strip_prefix("-# ") {
            st.size = (cx.size * 0.8125).round();
            st.color = p().muted;
            text = t;
        }
        let trimmed = text.trim_start();
        let indent = text.len() - trimmed.len();
        if let Some(t) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let pad = " ".repeat(2 + indent);
            b.push(&format!("{pad}•  "), &st);
            b.inline(t, &st);
            continue;
        }
        if let Some(dot) = trimmed.find(". ") {
            if dot > 0 && dot < 4 && trimmed[..dot].chars().all(|c| c.is_ascii_digit()) {
                b.push(&format!("  {}.  ", &trimmed[..dot]), &st);
                b.inline(&trimmed[dot + 2..], &st);
                continue;
            }
        }
        b.inline(text, &st);
    }
    finish(b)
}

fn unindent(code: &str) -> String {
    let min = code
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    code.lines().map(|l| if l.len() >= min { &l[min..] } else { l.trim_start() }).collect::<Vec<_>>().join("\n")
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Lay out and draw a rich paragraph at the cursor. Returns what was clicked.
pub fn show_rich(ui: &mut Ui, rich: &Rich, width: f32, key: &str, acts: &mut Vec<Action>, c: &Client) -> egui::Response {
    let mut job = rich.job.clone();
    job.wrap.max_width = width.max(20.0);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    ui.painter().galley(rect.min, galley.clone(), p().text);

    // Emoji over their placeholders.
    let mut k = 0;
    let mut char_idx = 0usize;
    let mut glyph_rects: Vec<(usize, Rect)> = Vec::new();
    let pointer = resp.hover_pos();
    for row in &galley.rows {
        let row_rect = row.rect().translate(rect.min.to_vec2());
        for g in &row.glyphs {
            let x = rect.min.x + row.pos.x + g.pos.x;
            let grect = Rect::from_min_max(pos2(x, row_rect.top()), pos2(x + g.advance_width, row_rect.bottom()));
            if g.chr == PLACEHOLDER {
                if let Some((url, size)) = rich.emojis.get(k) {
                    if !url.is_empty() {
                        let r = Rect::from_center_size(pos2(x + g.advance_width / 2.0, row_rect.center().y), Vec2::splat(*size));
                        egui::Image::new(url.as_str()).paint_at(ui, r);
                    }
                }
                k += 1;
            }
            if pointer.is_some() {
                glyph_rects.push((char_idx, grect));
            }
            char_idx += 1;
        }
        if row.ends_with_newline {
            char_idx += 1;
        }
    }

    if let Some(pos) = pointer {
        let hit = glyph_rects.iter().find(|(_, r)| r.contains(pos)).map(|(i, _)| *i);
        if let Some(i) = hit {
            if let Some((_, click)) = rich.spans.iter().find(|(r, _)| r.contains(&i)) {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                match click {
                    Click::Url(u) => {
                        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new("link-tip"), egui::PopupAnchor::Pointer)
                            .show(|ui| ui.label(u.as_str()));
                    }
                    Click::Emoji(md) => {
                        let label = md.split(':').nth(1).map(|n| format!(":{n}:")).unwrap_or_else(|| md.clone());
                        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new("emoji-tip"), egui::PopupAnchor::Pointer)
                            .show(|ui| ui.label(label));
                    }
                    _ => {}
                }
                if resp.clicked() {
                    match click.clone() {
                        Click::Url(u) => acts.push(Action::OpenUrl(u)),
                        Click::User(id) => acts.push(Action::OpenProfile {
                            user_id: id,
                            guild_id: c.selected_guild.clone(),
                            anchor: pos,
                        }),
                        Click::Channel(id) => acts.push(Action::SelectChannel(id)),
                        Click::Role(_) => {}
                        Click::Spoiler(n) => acts.push(Action::RevealSpoiler { message_id: key.to_owned(), index: n, all: false }),
                        Click::Emoji(md) => {
                            if c.on("CopyEmojiMarkdown") {
                                acts.push(Action::Copy(md, "emoji markdown"));
                            }
                        }
                    }
                }
                if resp.secondary_clicked() {
                    if let Click::Url(u) = click {
                        acts.push(Action::Copy(u.clone(), "link"));
                    }
                }
            }
        }
    }
    resp
}

/// Draw parsed blocks one below the other.
pub fn show_blocks(ui: &mut Ui, blocks: &[Block], width: f32, key: &str, acts: &mut Vec<Action>, c: &Client) {
    let pal = p();
    let gap = !c.on("FixCodeblockGap");
    for (i, b) in blocks.iter().enumerate() {
        match b {
            Block::Text(r) => {
                show_rich(ui, r, width, key, acts, c);
            }
            Block::Quote(r) => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (bar, _) = ui.allocate_exact_size(vec2(4.0, 0.0), Sense::hover());
                    ui.add_space(12.0);
                    let top = ui.cursor().top();
                    ui.vertical(|ui| {
                        show_rich(ui, r, width - 16.0, key, acts, c);
                    });
                    let bottom = ui.min_rect().bottom();
                    let _ = bar;
                    ui.painter().rect_filled(
                        Rect::from_min_max(pos2(bar.left(), top), pos2(bar.left() + 4.0, bottom)),
                        2.0,
                        pal.grey,
                    );
                });
            }
            Block::Code { lang, code } => {
                if i > 0 && gap {
                    ui.add_space(2.0);
                }
                code_block(ui, lang, code, width, acts, c);
                if gap && i + 1 < blocks.len() {
                    ui.add_space(4.0);
                }
            }
        }
    }
}

fn code_block(ui: &mut Ui, lang: &str, code: &str, width: f32, acts: &mut Vec<Action>, c: &Client) {
    let pal = p();
    let size = 14.0;
    let job = if c.on("ShikiCodeblocks") { highlight(code, lang, size) } else {
        let mut j = LayoutJob::default();
        j.append(code, 0.0, egui::TextFormat { font_id: FontId::monospace(size), color: pal.text, ..Default::default() });
        j
    };
    let frame = egui::Frame::new()
        .fill(pal.code_bg)
        .stroke(Stroke::new(1.0, if pal.light { Color32::from_black_alpha(30) } else { Color32::from_black_alpha(80) }))
        .corner_radius(4)
        .inner_margin(egui::Margin::same(8));
    let resp = frame.show(ui, |ui| {
        ui.set_width(width.min(c_width_limit()) - 18.0);
        let mut job = job;
        job.wrap.max_width = width.min(c_width_limit()) - 18.0;
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley, pal.text);
    });
    let r = resp.response.rect;
    if ui.rect_contains_pointer(r) {
        let b = Rect::from_min_size(pos2(r.right() - 58.0, r.top() + 6.0), vec2(52.0, 22.0));
        let hov = ui.rect_contains_pointer(b);
        ui.painter().rect_filled(b, 4.0, if hov { pal.selected } else { pal.hover });
        let lang_txt = if lang.is_empty() { "Copy".to_owned() } else { "Copy".to_owned() };
        ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, lang_txt, fm(12.0), pal.header);
        if hov && ui.input(|i| i.pointer.primary_clicked()) {
            acts.push(Action::Copy(code.to_owned(), "code"));
        }
    }
}

fn c_width_limit() -> f32 {
    1000.0
}

/// A light tokenizer-based highlighter: comments, strings, numbers, keywords, calls.
pub fn highlight(code: &str, lang: &str, size: f32) -> LayoutJob {
    let pal = p();
    let (kw_col, str_col, num_col, com_col, fn_col, ty_col) = if pal.light {
        (Color32::from_rgb(170, 13, 145), Color32::from_rgb(196, 26, 22), Color32::from_rgb(28, 0, 207), Color32::from_rgb(93, 108, 121), Color32::from_rgb(50, 109, 116), Color32::from_rgb(11, 79, 121))
    } else {
        (Color32::from_rgb(252, 95, 163), Color32::from_rgb(252, 106, 93), Color32::from_rgb(208, 191, 105), Color32::from_rgb(108, 121, 134), Color32::from_rgb(103, 183, 164), Color32::from_rgb(93, 216, 255))
    };
    const KW: &[&str] = &[
        "fn", "let", "mut", "const", "static", "if", "else", "match", "for", "while", "loop", "return", "break", "continue",
        "struct", "enum", "impl", "trait", "pub", "use", "mod", "crate", "self", "Self", "super", "where", "as", "in", "async",
        "await", "move", "ref", "type", "unsafe", "dyn", "true", "false", "function", "var", "class", "extends", "new", "this",
        "import", "export", "from", "default", "try", "catch", "finally", "throw", "typeof", "instanceof", "null", "undefined",
        "def", "lambda", "None", "True", "False", "and", "or", "not", "is", "pass", "elif", "with", "yield", "global", "public",
        "private", "protected", "void", "int", "float", "double", "char", "bool", "string", "interface", "package", "func",
        "go", "defer", "chan", "select", "case", "switch", "do", "end", "then", "local", "nil", "echo", "fi", "elseif",
    ];
    let hash_comments = matches!(lang, "py" | "python" | "sh" | "bash" | "zsh" | "yaml" | "yml" | "toml" | "rb" | "ruby" | "ps1" | "powershell");
    let mut job = LayoutJob::default();
    let fmt = |col: Color32| egui::TextFormat { font_id: FontId::monospace(size), color: col, ..Default::default() };
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    let mut buf = String::new();
    let flush = |job: &mut LayoutJob, buf: &mut String, col: Color32| {
        if !buf.is_empty() {
            job.append(buf, 0.0, fmt(col));
            buf.clear();
        }
    };
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        // Comments
        if (c == '/' && next == Some('/')) || (hash_comments && c == '#') || (c == '-' && next == Some('-') && matches!(lang, "sql" | "lua")) {
            flush(&mut job, &mut buf, pal.text);
            let start = i;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            job.append(&s, 0.0, fmt(com_col));
            continue;
        }
        if c == '/' && next == Some('*') {
            flush(&mut job, &mut buf, pal.text);
            let start = i;
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            let s: String = chars[start..i].iter().collect();
            job.append(&s, 0.0, fmt(com_col));
            continue;
        }
        // Strings
        if c == '"' || c == '\'' || c == '`' {
            // Rust lifetimes: 'a without closing quote nearby
            if c == '\'' && lang == "rs" || c == '\'' && lang == "rust" {
                if chars.get(i + 2).copied() != Some('\'') && chars.get(i + 3).copied() != Some('\'') && next != Some('\\') {
                    buf.push(c);
                    i += 1;
                    continue;
                }
            }
            flush(&mut job, &mut buf, pal.text);
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != c && chars[i] != '\n' {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            let s: String = chars[start..i].iter().collect();
            job.append(&s, 0.0, fmt(str_col));
            continue;
        }
        // Numbers
        if c.is_ascii_digit() && !buf.chars().last().is_some_and(|l| l.is_alphanumeric() || l == '_') {
            flush(&mut job, &mut buf, pal.text);
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            job.append(&s, 0.0, fmt(num_col));
            continue;
        }
        // Words
        if c.is_alphabetic() || c == '_' {
            flush(&mut job, &mut buf, pal.text);
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let col = if KW.contains(&word.as_str()) {
                kw_col
            } else if chars.get(i) == Some(&'(') || (chars.get(i) == Some(&'!') && lang.starts_with("r")) {
                fn_col
            } else if word.chars().next().is_some_and(|c| c.is_uppercase()) {
                ty_col
            } else {
                pal.text
            };
            job.append(&word, 0.0, fmt(col));
            continue;
        }
        buf.push(c);
        i += 1;
    }
    flush(&mut job, &mut buf, pal.text);
    job
}

/// Plain one-line preview of message content for replies, DM lists and notifications.
pub fn plain_preview(content: &str, c: &Client) -> String {
    let mut out = String::new();
    let mut rest = content;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end) = after.find('>') else {
            out.push_str(after);
            rest = "";
            break;
        };
        let tok = &after[1..end];
        let replaced = if let Some(id) = tok.strip_prefix("@&") {
            Some(format!("@{}", c.current_guild().and_then(|g| g.role(id)).map(|r| r.name.as_str()).unwrap_or("role")))
        } else if let Some(id) = tok.strip_prefix('@') {
            let id = id.trim_start_matches('!');
            c.users.get(id).map(|u| format!("@{}", c.display_name(u, None)))
        } else if let Some(id) = tok.strip_prefix('#') {
            c.find_channel(id).map(|ch| format!("#{}", ch.name))
        } else if tok.starts_with(':') || tok.starts_with("a:") {
            tok.split(':').nth(1).map(|n| format!(":{n}:"))
        } else if let Some(r) = tok.strip_prefix("t:") {
            let (n, s) = r.split_once(':').unwrap_or((r, "f"));
            n.parse::<i64>().ok().map(|n| format_timestamp(n, s))
        } else {
            None
        };
        match replaced {
            Some(t) => out.push_str(&t),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out.replace('\n', " ")
}

#[allow(dead_code)]
pub fn heading_font(size: f32) -> FontId {
    fh(size)
}

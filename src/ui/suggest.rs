//! The suggestion list above the message box: `:emoji`, `@mentions`, `#channels`,
//! `/commands` and their options, like Discord's autocomplete.

use super::client::Client;
use super::widgets::*;
use crate::commands::{self, OPT_BOOLEAN, OPT_CHANNEL, OPT_MENTIONABLE, OPT_ROLE, OPT_USER};
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};
use serde_json::Value;

pub struct Item {
    pub label: String,
    pub sub: String,
    pub right: String,
    /// Image to show on the left (avatar, custom emoji, app icon).
    pub image: Option<String>,
    /// A unicode emoji to show on the left.
    pub glyph: Option<String>,
    /// A round image (avatars) instead of a square one.
    pub round: bool,
    pub insert: String,
    /// Remember (option, shown text) → value for bot autocomplete picks.
    pub remember: Option<(String, String, Value)>,
}

pub struct Popup {
    pub title: String,
    /// Byte range of the text the pick replaces.
    pub start: usize,
    pub end: usize,
    /// Identifies this query, so Esc can close it until you type something else.
    pub key: String,
    pub items: Vec<Item>,
    /// Options of the command being typed: (name, description, required, current).
    pub options: Vec<(String, String, bool, bool)>,
}

const MAX: usize = 10;

fn item(label: impl Into<String>, sub: impl Into<String>, insert: impl Into<String>) -> Item {
    Item { label: label.into(), sub: sub.into(), right: String::new(), image: None, glyph: None, round: false, insert: insert.into(), remember: None }
}

fn rank(name: &str, q: &str) -> Option<u8> {
    let n = name.to_lowercase();
    if n.starts_with(q) {
        Some(0)
    } else if n.contains(q) {
        Some(1)
    } else {
        None
    }
}

/// People you can mention here: the member list, recent authors and DM recipients.
fn people(c: &Client, ch: &Channel, q: &str) -> Vec<(u8, User, Option<String>)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut add = |u: &User, nick: Option<&str>| {
        if !seen.insert(u.id.clone()) {
            return;
        }
        let shown = c.display_name(u, nick);
        if let Some(r) = rank(&shown, q).or_else(|| rank(&u.username, q)) {
            out.push((r, u.clone(), nick.map(str::to_owned)));
        }
    };
    for u in &ch.recipients {
        add(u, None);
    }
    if let Some(log) = c.logs.get(&ch.id) {
        for m in log.messages.iter().rev() {
            add(&m.author, m.nick.as_deref());
        }
    }
    if let Some(list) = ch.guild_id.as_ref().and_then(|g| c.member_lists.get(g)) {
        for it in list.items.iter().flatten() {
            if let MemberItem::Member { user, nick, .. } = it {
                add(user, nick.as_deref());
            }
        }
    }
    if let Some(me) = &c.me {
        add(me, None);
    }
    out.sort_by_key(|(r, u, _)| (*r, u.username.to_lowercase()));
    out.truncate(MAX);
    out
}

fn user_item(c: &Client, u: &User, nick: Option<&str>, insert: String) -> Item {
    let mut it = item(c.display_name(u, nick), u.username.clone(), insert);
    it.image = Some(u.avatar_url_sized(32, false));
    it.round = true;
    it
}

/// Work out what to suggest for the text before the cursor.
pub fn compute(c: &mut Client, ch: &Channel, text: &str, cursor: usize) -> Option<Popup> {
    let cursor = cursor.min(text.len());
    if !text.is_char_boundary(cursor) {
        return None;
    }
    let before = &text[..cursor];
    let start = before.rfind(char::is_whitespace).map(|i| i + before[i..].chars().next().map_or(1, char::len_utf8)).unwrap_or(0);
    let token = &text[start..cursor];
    let guild = ch.guild_id.as_deref().and_then(|g| c.guild(g)).cloned();

    if text.starts_with('/') {
        c.ensure_commands(ch);
        if let Some(index) = c.commands_for(ch) {
            // Choosing the command itself.
            if start == 0 {
                let q = token[1..].to_lowercase();
                let mut list: Vec<(u8, String, String, &commands::AppCommand)> =
                    index.entries().into_iter().filter_map(|(n, d, cmd)| rank(&n, &q).map(|r| (r, n, d, cmd))).collect();
                list.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
                let items: Vec<Item> = list
                    .into_iter()
                    .take(MAX)
                    .map(|(_, n, d, cmd)| {
                        let app = index.app(&cmd.application_id);
                        let mut it = item(format!("/{n}"), d, format!("/{n} "));
                        it.right = app.map(|a| a.name.clone()).unwrap_or_default();
                        it.image = app.and_then(|a| a.icon_url());
                        it
                    })
                    .collect();
                return Some(Popup { title: format!("Commands matching /{}", &token[1..]), start, end: cursor, key: token.to_owned(), items, options: Vec::new() });
            }
            // Typing a command's options.
            if let Some(r) = commands::resolve(&index, text) {
                if cursor >= r.args_at {
                    let given: Vec<String> = commands::split_args(r.options, &text[r.args_at..]).into_iter().map(|(n, _)| n).collect();
                    let current = token.split_once(':').map(|(n, _)| n.to_owned());
                    let options: Vec<(String, String, bool, bool)> = r
                        .options
                        .iter()
                        .map(|o| {
                            let desc = if o.description.is_empty() { o.type_name().to_owned() } else { o.description.clone() };
                            (o.name.clone(), desc, o.required, current.as_deref() == Some(o.name.as_str()))
                        })
                        .collect();
                    let mut items = Vec::new();
                    let mut title = r.command.name.clone();
                    if let Some((name, partial)) = token.split_once(':') {
                        if let Some(o) = r.options.iter().find(|o| o.name.eq_ignore_ascii_case(name)) {
                            let q = partial.to_lowercase();
                            let pre = format!("{}:", o.name);
                            title = format!("{} — {}", o.name, o.type_name());
                            if !o.choices.is_empty() {
                                for (n, _) in o.choices.iter().filter(|(n, _)| rank(n, &q).is_some()).take(MAX) {
                                    items.push(item(n.clone(), "", format!("{pre}{n} ")));
                                }
                            } else if o.autocomplete {
                                let key_text = text[..cursor].to_owned();
                                c.request_autocomplete(&ch.id, &key_text, &o.name);
                                c.autocomplete_tick(&ch.id, &key_text, &o.name);
                                if let Some(a) = &c.autocomplete {
                                    for (n, v) in a.choices.iter().take(MAX) {
                                        let mut it = item(n.clone(), "", format!("{pre}{n} "));
                                        it.remember = Some((o.name.clone(), n.clone(), v.clone()));
                                        items.push(it);
                                    }
                                }
                            } else if o.kind == OPT_BOOLEAN {
                                for b in ["True", "False"].into_iter().filter(|b| rank(b, &q).is_some()) {
                                    items.push(item(b, "", format!("{pre}{b} ")));
                                }
                            } else if o.kind == OPT_USER || o.kind == OPT_MENTIONABLE {
                                for (_, u, nick) in people(c, ch, q.trim_start_matches('@')) {
                                    items.push(user_item(c, &u, nick.as_deref(), format!("{pre}<@{}> ", u.id)));
                                }
                            }
                            if (o.kind == OPT_ROLE || o.kind == OPT_MENTIONABLE) && items.len() < MAX {
                                if let Some(g) = &guild {
                                    for role in g.roles.iter().filter(|x| x.name != "@everyone" && rank(&x.name, q.trim_start_matches('@')).is_some()).take(MAX - items.len()) {
                                        items.push(item(format!("@{}", role.name), "Role", format!("{pre}<@&{}> ", role.id)));
                                    }
                                }
                            }
                            if o.kind == OPT_CHANNEL {
                                if let Some(g) = &guild {
                                    for x in g.channels.iter().filter(|x| x.kind != CH_CATEGORY && rank(&x.name, q.trim_start_matches('#')).is_some()).take(MAX) {
                                        items.push(item(format!("#{}", x.name), "", format!("{pre}<#{}> ", x.id)));
                                    }
                                }
                            }
                        }
                    } else {
                        let q = token.to_lowercase();
                        for o in r.options.iter().filter(|o| !given.contains(&o.name) && rank(&o.name, &q).is_some()) {
                            let mut it = item(o.name.clone(), o.description.clone(), format!("{}:", o.name));
                            it.right = if o.required { format!("{} · required", o.type_name()) } else { o.type_name().to_owned() };
                            items.push(it);
                        }
                    }
                    return Some(Popup { title, start, end: cursor, key: format!("{text}@{cursor}"), items, options });
                }
            }
        }
    }

    if let Some(q) = token.strip_prefix(':') {
        if q.chars().count() < 2 || q.contains(':') {
            return None;
        }
        let q = q.to_lowercase();
        let mut items = Vec::new();
        if let Some(g) = &guild {
            let mut list: Vec<(u8, &Emoji)> = g.emojis.iter().filter_map(|e| rank(&e.name, &q).map(|r| (r, e))).collect();
            list.sort_by_key(|(r, e)| (*r, e.name.to_lowercase()));
            for (_, e) in list.into_iter().take(MAX / 2) {
                let mut it = item(format!(":{}:", e.name), g.name.clone(), format!(":{}: ", e.name));
                let ext = if e.animated { "gif" } else { "png" };
                it.image = Some(format!("{CDN}/emojis/{}.{ext}?size=48", e.id));
                items.push(it);
            }
        }
        let mut uni: Vec<(u8, &'static emojis::Emoji, &'static str)> = Vec::new();
        for e in emojis::iter().filter(|e| super::popups::emoji_supported(e)) {
            if let Some((r, sc)) = e.shortcodes().filter_map(|s| rank(s, &q).map(|r| (r, s))).min_by_key(|x| x.0) {
                uni.push((r, e, sc));
            }
        }
        uni.sort_by_key(|(r, _, sc)| (*r, sc.len()));
        for (_, e, sc) in uni.into_iter().take(MAX - items.len()) {
            let mut it = item(format!(":{sc}:"), "", format!("{} ", e.as_str()));
            it.glyph = Some(e.as_str().to_owned());
            items.push(it);
        }
        return (!items.is_empty()).then(|| Popup { title: format!("Emoji matching :{q}"), start, end: cursor, key: token.to_owned(), items, options: Vec::new() });
    }

    if let Some(q) = token.strip_prefix('@') {
        let q = q.to_lowercase();
        let mut items: Vec<Item> = people(c, ch, &q).into_iter().map(|(_, u, nick)| user_item(c, &u, nick.as_deref(), format!("@{} ", u.username))).collect();
        if let Some(g) = &guild {
            for role in g.roles.iter().filter(|x| x.name != "@everyone" && !x.name.contains(' ') && rank(&x.name, &q).is_some()).take(3) {
                items.push(item(format!("@{}", role.name), "Notify users with this role who can see the channel", format!("@{} ", role.name)));
            }
            for (n, d) in [("everyone", "Notify everyone who can see this channel."), ("here", "Notify everyone online who can see this channel.")] {
                if n.starts_with(&q) {
                    items.push(item(format!("@{n}"), d, format!("@{n} ")));
                }
            }
        }
        items.truncate(MAX);
        return (!items.is_empty()).then(|| Popup { title: "Members".into(), start, end: cursor, key: token.to_owned(), items, options: Vec::new() });
    }

    if let (Some(q), Some(g)) = (token.strip_prefix('#'), &guild) {
        let q = q.to_lowercase();
        let items: Vec<Item> = g
            .channels
            .iter()
            .filter(|x| x.kind != CH_CATEGORY && !x.name.contains(' ') && rank(&x.name, &q).is_some())
            .take(MAX)
            .map(|x| {
                let parent = x.parent_id.as_deref().and_then(|pid| g.channels.iter().find(|y| y.id == pid)).map(|y| y.name.to_uppercase()).unwrap_or_default();
                item(format!("#{}", x.name), "", format!("#{} ", x.name)).with_right(parent)
            })
            .collect();
        return (!items.is_empty()).then(|| Popup { title: "Text channels".into(), start, end: cursor, key: token.to_owned(), items, options: Vec::new() });
    }
    None
}

impl Item {
    fn with_right(mut self, r: String) -> Item {
        self.right = r;
        self
    }
}

/// Draw the list above the message box. Returns the row that was clicked.
pub fn show(ui: &Ui, pop: &Popup, sel: usize, above: Rect) -> (Option<usize>, Option<usize>) {
    let pal = p();
    let mut clicked = None;
    let mut hovered = None;
    let row_h = 40.0;
    let opts_h = if pop.options.is_empty() { 0.0 } else { 34.0 };
    let h = 32.0 + pop.items.len() as f32 * row_h + opts_h + 8.0;
    let rect = Rect::from_min_max(pos2(above.left(), above.top() - h - 6.0), pos2(above.right(), above.top() - 6.0));
    egui::Area::new(egui::Id::new("composer-suggest"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ui.ctx(), |ui| {
            let painter = ui.painter();
            painter.rect_filled(rect.expand(1.0), 9.0, pal.border);
            painter.rect_filled(rect, 8.0, pal.sidebar);
            let mut y = rect.top() + 8.0;
            if !pop.options.is_empty() {
                let mut x = rect.left() + 12.0;
                for (name, _, req, cur) in &pop.options {
                    let label = if *req { format!("{name}*") } else { name.clone() };
                    let font = fh(13.0);
                    let w = painter.layout_no_wrap(label.clone(), font.clone(), pal.text).size().x + 16.0;
                    if x + w > rect.right() - 8.0 {
                        break;
                    }
                    let chip = Rect::from_min_size(pos2(x, y), vec2(w, 24.0));
                    painter.rect_filled(chip, 4.0, if *cur { pal.accent } else { pal.input });
                    painter.text(chip.center(), Align2::CENTER_CENTER, label, font, if *cur { egui::Color32::WHITE } else { pal.text });
                    x += w + 6.0;
                }
                y += opts_h;
            }
            painter.text(pos2(rect.left() + 12.0, y + 12.0), Align2::LEFT_CENTER, pop.title.to_uppercase(), fh(12.0), pal.secondary);
            if let Some((_, d, _, _)) = pop.options.iter().find(|o| o.3) {
                text_fit(painter, pos2(rect.right() - 12.0, y + 12.0), Align2::RIGHT_CENTER, d, f(12.0), pal.muted, rect.width() * 0.5);
            }
            y += 24.0;
            for (i, it) in pop.items.iter().enumerate() {
                let r = Rect::from_min_size(pos2(rect.left() + 6.0, y), vec2(rect.width() - 12.0, row_h));
                let resp = ui.interact(r, egui::Id::new(("suggest-row", i)), Sense::click());
                if resp.hovered() {
                    hovered = Some(i);
                }
                if resp.clicked() {
                    clicked = Some(i);
                }
                let painter = ui.painter();
                if i == sel {
                    painter.rect_filled(r, 4.0, pal.selected);
                }
                let mut x = r.left() + 8.0;
                let ir = Rect::from_center_size(pos2(x + 12.0, r.center().y), Vec2::splat(24.0));
                if let Some(g) = &it.glyph {
                    paint_url(painter, &twemoji_url(g), ir);
                    x += 32.0;
                } else if let Some(u) = &it.image {
                    if it.round {
                        paint_image(ui, ir, 12.0, Some(u), &it.label, pal.selected);
                    } else {
                        paint_url(painter, u, ir);
                    }
                    x += 32.0;
                }
                let painter = ui.painter();
                let w = text_fit(painter, pos2(x, r.center().y), Align2::LEFT_CENTER, &it.label, fm(15.0), pal.header, r.width() * 0.45);
                let right_w = if it.right.is_empty() { 0.0 } else { text_fit(painter, pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, &it.right, f(12.0), pal.muted, r.width() * 0.25) + 12.0 };
                if !it.sub.is_empty() {
                    let room = r.right() - 8.0 - right_w - (x + w + 10.0);
                    if room > 30.0 {
                        text_fit(painter, pos2(x + w + 10.0, r.center().y), Align2::LEFT_CENTER, &it.sub, f(13.0), pal.secondary, room);
                    }
                }
                y += row_h;
            }
        });
    (clicked, hovered)
}

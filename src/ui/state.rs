//! What's behind threads, forums, jumping to messages, unread markers, pins,
//! search, the inbox, the pickers and the server tools. Drawing lives elsewhere.

use super::client::Client;
use crate::backend::{Done, Event, Method, Upload, encode};
use crate::model::*;
use eframe::egui::Pos2;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// The panel beside the chat.
#[derive(Clone)]
pub enum Side {
    Thread(String),
    New(NewThread),
}

#[derive(Clone, Default)]
pub struct NewThread {
    pub parent: String,
    /// Starting from this message; `None` for a thread of its own.
    pub message: Option<Box<Message>>,
    pub name: String,
    pub private: bool,
    pub sending: bool,
}

/// Small windows that hang off a header button.
#[derive(Clone)]
pub enum Popover {
    Threads { channel_id: String, search: String, anchor: Pos2 },
    Pins { channel_id: String, anchor: Pos2 },
    Inbox { tab: InboxTab, anchor: Pos2 },
    Notify { channel_id: String, anchor: Pos2 },
    /// Forum "Sort & View".
    ForumView { channel_id: String, anchor: Pos2 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InboxTab {
    ForYou,
    Unreads,
    Mentions,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ForumSort {
    Active,
    Posted,
}

/// Archived threads of one forum or channel, loaded a page at a time.
#[derive(Default)]
pub struct ThreadPages {
    pub archived: Vec<Channel>,
    pub loading: bool,
    pub loaded: bool,
    pub has_more: bool,
    pub offset: usize,
    /// The tag filter this list was loaded for.
    pub key: String,
}

#[derive(Default)]
pub struct ForumUi {
    pub search: String,
    pub sort: Option<ForumSort>,
    pub gallery: Option<bool>,
    pub tags: Vec<String>,
    pub match_all: bool,
    /// Writing a new post.
    pub composing: bool,
    pub title: String,
    pub text: String,
    pub post_tags: Vec<String>,
    pub files: Vec<Upload>,
    pub sending: bool,
}

#[derive(Default)]
pub struct Search {
    pub text: String,
    pub seq: u64,
    pub open: bool,
    pub loading: bool,
    /// Where we searched: a server, or a DM channel.
    pub guild: Option<String>,
    pub channel: Option<String>,
    pub total: u64,
    pub offset: usize,
    pub oldest_first: bool,
    pub hits: Vec<Message>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gif {
    pub url: String,
    pub src: String,
    pub w: f32,
    pub h: f32,
}

#[derive(Default)]
pub struct Gifs {
    /// (name, moving preview)
    pub categories: Vec<(String, String)>,
    pub asked: bool,
    pub query: String,
    pub shown_for: Option<String>,
    pub list: Vec<Gif>,
    pub loading: bool,
    pub favourites_open: bool,
    pub typed_at: Option<Instant>,
}

#[derive(Clone, Default)]
pub struct InviteInfo {
    pub code: String,
    pub guild_id: String,
    pub name: String,
    pub icon: Option<String>,
    pub members: u64,
    pub online: u64,
}

#[derive(Default)]
pub struct More {
    pub side: Option<Side>,
    pub popover: Option<Popover>,
    pub pages: HashMap<String, ThreadPages>,
    pub forums: HashMap<String, ForumUi>,
    /// The opening message of each forum post (`None`: it was deleted).
    pub openers: HashMap<String, Option<Message>>,
    pub pins: HashMap<String, Vec<Message>>,
    pub search: Search,
    pub mentions: Vec<Message>,
    pub mentions_loaded: bool,
    pub mentions_loading: bool,
    pub mentions_end: bool,
    pub gifs: Gifs,
    pub packs: Option<Vec<(String, Vec<Sticker>)>>,
    pub packs_asked: bool,
    /// Message to light up after a jump.
    pub flash: Option<(String, Instant)>,
    /// Red "NEW" line: channel → the last message you'd read when you opened it.
    pub new_from: HashMap<String, u64>,
    /// Marked unread by hand; stays unread until you leave the channel.
    pub keep_unread: Option<String>,
    /// The message box last typed in, when a thread is open beside the chat.
    pub composer: Option<String>,
    pub invites: HashMap<String, String>,
    pub invite_error: Option<String>,
    pub invite_info: HashMap<String, Option<InviteInfo>>,
    pub bans: HashMap<String, Vec<(User, String)>>,
    pub guild_invites: HashMap<String, Vec<Value>>,
    /// DM calls going on: channel, and who is still being rung.
    pub calls: HashMap<String, Vec<String>>,
    /// Scheduled events by server, once asked for.
    pub events: HashMap<String, Vec<Value>>,
    pub interested: HashSet<String>,
    /// Whose Go Live stream we're watching.
    pub watching: Option<String>,
    /// Our camera is on.
    pub camera: bool,
    /// Answers to one-off list requests (authorised apps, connections), by what was asked.
    pub fetched: HashMap<&'static str, Value>,
    pub asked: HashSet<&'static str>,
    /// The profile page's text boxes, and what they started as.
    pub profile_edit: Option<(super::settings_more::ProfileEdit, super::settings_more::ProfileEdit)>,
    pub cameras: Option<Vec<String>>,
    /// The registered game that is running, and when that was last checked.
    /// Channels whose message is at the translator, and those whose message has come back.
    pub translating: HashSet<String>,
    pub translated: HashSet<String>,
    pub playing: Option<String>,
    pub games_checked: Option<std::time::Instant>,
}

impl Client {
    // -----------------------------------------------------------------
    // Queries
    // -----------------------------------------------------------------

    /// Threads listed under a channel in the sidebar: open ones you're in, plus
    /// the one you're looking at. Newest activity first.
    pub fn sidebar_threads<'a>(&self, g: &'a Guild, channel_id: &str) -> Vec<&'a Channel> {
        let mut list: Vec<&Channel> = g
            .threads
            .iter()
            .filter(|t| t.parent_id.as_deref() == Some(channel_id))
            .filter(|t| (t.joined && !t.archived()) || self.on_screen(&t.id))
            .collect();
        list.sort_by_key(|t| std::cmp::Reverse(t.last_activity_ms()));
        list
    }

    /// Open threads in a channel that you can see, newest activity first.
    pub fn active_threads<'a>(&self, g: &'a Guild, channel_id: &str) -> Vec<&'a Channel> {
        let mut list: Vec<&Channel> = g
            .threads
            .iter()
            .filter(|t| t.parent_id.as_deref() == Some(channel_id) && !t.archived() && self.can_view(g, t))
            .collect();
        list.sort_by_key(|t| std::cmp::Reverse(t.last_activity_ms()));
        list
    }

    /// Your permissions in a channel (a thread uses its channel's).
    pub fn perms(&self, ch: &Channel) -> u64 {
        let Some(g) = ch.guild_id.as_deref().and_then(|g| self.guild(g)) else { return u64::MAX };
        let Some(roles) = &g.my_roles else { return u64::MAX };
        let place = if ch.is_thread() { g.parent_of(ch) } else { Some(ch) };
        g.permissions_for(self.me_id(), roles, place)
    }

    pub fn guild_perms(&self, g: &Guild) -> u64 {
        g.my_roles.as_ref().map(|r| g.permissions_for(self.me_id(), r, None)).unwrap_or(u64::MAX)
    }

    /// Can you write here?
    pub fn can_send(&self, ch: &Channel) -> bool {
        if ch.guild_id.is_none() {
            return true;
        }
        let perms = self.perms(ch);
        if ch.is_thread() {
            return perms & SEND_IN_THREADS != 0 && (!ch.locked() || perms & MANAGE_THREADS != 0);
        }
        perms & SEND_MESSAGES != 0
    }

    /// What a channel notifies you about: 0 everything, 1 mentions, 2 nothing.
    pub fn notify_level(&self, ch: &Channel) -> u8 {
        if ch.is_thread() {
            for (flag, level) in [(THREAD_ALL_MESSAGES, 0), (THREAD_ONLY_MENTIONS, 1), (THREAD_NO_MESSAGES, 2)] {
                if ch.notify_flags & flag != 0 {
                    return level;
                }
            }
        }
        let up = if ch.is_thread() { ch.parent_id.as_deref() } else { None };
        [Some(ch.id.as_str()), up, ch.guild_id.as_deref()]
            .into_iter()
            .flatten()
            .find_map(|id| self.mutes.notify.get(id).copied())
            .unwrap_or(1)
    }

    pub fn side_thread(&self) -> Option<&str> {
        match &self.more.side {
            Some(Side::Thread(id)) => Some(id),
            _ => None,
        }
    }

    pub fn current_channel(&self) -> Option<&Channel> {
        self.selected_channel.as_deref().and_then(|id| self.find_channel(id))
    }

    /// Where typed text, files and picked emoji go: the box you last used.
    pub fn composer_channel(&self) -> Option<String> {
        if let Some(id) = self.side_thread() {
            if self.more.composer.as_deref() == Some(id) || self.current_channel().is_some_and(Channel::is_forum) {
                return Some(id.to_owned());
            }
        }
        self.selected_channel.clone()
    }

    /// Is this channel on screen right now?
    pub fn on_screen(&self, channel_id: &str) -> bool {
        self.selected_channel.as_deref() == Some(channel_id) || self.side_thread() == Some(channel_id)
    }

    /// A forum's posts as Discord lists them: open ones (pinned first), then closed ones.
    pub fn forum_posts(&self, g: &Guild, forum: &Channel) -> (Vec<Channel>, Vec<Channel>) {
        let blank = ForumUi::default();
        let ui = self.more.forums.get(&forum.id).unwrap_or(&blank);
        let sort = self.forum_sort(forum);
        let mut open: Vec<Channel> = self.active_threads(g, &forum.id).into_iter().cloned().collect();
        let mut old: Vec<Channel> = self.more.pages.get(&forum.id).map(|p| p.archived.clone()).unwrap_or_default();
        old.retain(|t| !open.iter().any(|o| o.id == t.id));
        // A pinned post stays on top even after it closes.
        open.extend(old.iter().filter(|t| t.pinned_post()).cloned());
        old.retain(|t| !t.pinned_post());
        for list in [&mut open, &mut old] {
            list.retain(|t| post_matches(t, &ui.tags, ui.match_all, &ui.search));
            sort_posts(list, sort);
        }
        (open, old)
    }

    pub fn forum_sort(&self, forum: &Channel) -> ForumSort {
        let set = self.more.forums.get(&forum.id).and_then(|f| f.sort);
        set.unwrap_or(if forum.default_sort == Some(1) { ForumSort::Posted } else { ForumSort::Active })
    }

    pub fn forum_gallery(&self, forum: &Channel) -> bool {
        let set = self.more.forums.get(&forum.id).and_then(|f| f.gallery);
        set.unwrap_or(forum.default_layout == 2 || (forum.default_layout == 0 && forum.kind == CH_MEDIA))
    }

    // -----------------------------------------------------------------
    // Events
    // -----------------------------------------------------------------

    pub fn on_thread(&mut self, mut t: Channel, created: bool) {
        let me = self.me_id().to_owned();
        let Some(gid) = t.guild_id.clone() else { return };
        let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) else { return };
        if let Some(old) = g.threads.iter_mut().find(|x| x.id == t.id) {
            // Updates don't say whether you're in it.
            if !t.joined && old.joined {
                t.joined = true;
                t.notify_flags = old.notify_flags;
            }
            if t.last_message_id.is_none() {
                t.last_message_id = old.last_message_id.clone();
            }
            *old = t.clone();
        } else {
            t.joined |= t.owner_id.as_deref() == Some(&me);
            g.threads.push(t.clone());
        }
        if created {
            // The message it came from now shows a thread under it.
            let origin = t.parent_id.as_ref().and_then(|p| self.logs.get_mut(p));
            if let Some(m) = origin.and_then(|l| l.messages.iter_mut().find(|m| m.id == t.id)) {
                m.thread = Some(Box::new(t.clone()));
            }
            self.read.entry(t.id.clone()).or_insert(ReadState { last_read: snowflake(&t.id), mentions: 0 });
        }
        for p in self.more.pages.values_mut() {
            if let Some(x) = p.archived.iter_mut().find(|x| x.id == t.id) {
                *x = t.clone();
            }
        }
    }

    pub fn on_thread_gone(&mut self, id: &str) {
        for g in &mut self.guilds {
            g.threads.retain(|t| t.id != id);
        }
        for p in self.more.pages.values_mut() {
            p.archived.retain(|t| t.id != id);
        }
        if self.side_thread() == Some(id) {
            self.more.side = None;
        }
        if self.selected_channel.as_deref() == Some(id) {
            self.selected_channel = None;
        }
    }

    pub fn on_thread_sync(&mut self, guild_id: &str, channel_ids: Option<Vec<String>>, mut threads: Vec<Channel>) {
        let Some(g) = self.guilds.iter_mut().find(|g| g.id == guild_id) else { return };
        let covered = |t: &Channel| match (&channel_ids, &t.parent_id) {
            (None, _) => true,
            (Some(ids), Some(p)) => ids.contains(p),
            _ => false,
        };
        for t in &mut threads {
            if let Some(old) = g.threads.iter().find(|o| o.id == t.id) {
                t.joined |= old.joined;
                if t.notify_flags == 0 {
                    t.notify_flags = old.notify_flags;
                }
            }
        }
        // The list only has active threads, so closed ones we know about stay.
        g.threads.retain(|t| !threads.iter().any(|n| n.id == t.id) && (!covered(t) || t.archived()));
        g.threads.extend(threads);
    }

    /// Remember a thread we came across in a list, so it has a name and can be opened.
    pub fn keep_thread(&mut self, t: Channel) {
        let Some(gid) = t.guild_id.clone() else { return };
        if let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) {
            if !g.threads.iter().any(|x| x.id == t.id) {
                g.threads.push(t);
            }
        }
    }

    /// Make sure a thread from a loaded list can be opened like any channel.
    pub fn adopt_listed(&mut self, id: &str) {
        if self.find_channel(id).is_some() {
            return;
        }
        let found = self.more.pages.values().flat_map(|p| p.archived.iter()).find(|t| t.id == id).cloned();
        let found = found.or_else(|| {
            self.logs.values().flat_map(|l| l.messages.iter()).find_map(|m| m.thread.as_deref().filter(|t| t.id == id).cloned())
        });
        if let Some(t) = found {
            self.keep_thread(t);
        }
    }

    /// Opening a channel: remember where the unread messages start.
    pub fn mark_opened(&mut self, id: &str) {
        if self.more.keep_unread.as_deref() == Some(id) {
            return;
        }
        self.more.keep_unread = None;
        self.more.new_from.remove(id);
        let unread = self.find_channel(id).is_some_and(|ch| self.is_unread(ch));
        let last = self.read.get(id).map(|r| r.last_read).unwrap_or(0);
        if unread && last > 0 {
            self.more.new_from.insert(id.to_owned(), last);
        }
    }
}

/// Handle the events this file owns. Gives back anything else.
pub fn apply_event(c: &mut Client, ev: Event) -> Option<Event> {
    match ev {
        Event::ThreadUpsert { thread, created } => c.on_thread(thread, created),
        Event::ThreadDelete { id } => c.on_thread_gone(&id),
        Event::ThreadSync { guild_id, channel_ids, threads } => c.on_thread_sync(&guild_id, channel_ids, threads),
        Event::ThreadMember { thread_id, joined, flags } => {
            if let Some(t) = c.find_channel_mut(&thread_id) {
                t.joined = joined;
                if let Some(f) = flags {
                    t.notify_flags = f;
                }
            }
        }
        Event::ThreadMemberCount { thread_id, count } => {
            if let Some(t) = c.find_channel_mut(&thread_id) {
                t.member_count = count;
            }
        }
        Event::PinsChanged { channel_id } => {
            if matches!(&c.more.popover, Some(Popover::Pins { channel_id: open, .. }) if *open == channel_id) {
                c.rest(Method::Get, format!("/channels/{channel_id}/messages/pins?limit=50"), None, Done::Pins { channel_id });
            }
        }
        Event::Acked { channel_id, message_id, mentions } => {
            let rs = c.read.entry(channel_id).or_default();
            rs.last_read = snowflake(&message_id);
            rs.mentions = mentions;
        }
        Event::GuildExpressions { guild_id, emojis, stickers } => {
            if let Some(g) = c.guilds.iter_mut().find(|g| g.id == guild_id) {
                if let Some(e) = emojis {
                    g.emojis = e;
                }
                if let Some(s) = stickers {
                    g.stickers = s;
                }
            }
        }
        Event::RoleUpsert { guild_id, role } => {
            if let Some(g) = c.guilds.iter_mut().find(|g| g.id == guild_id) {
                match g.roles.iter_mut().find(|r| r.id == role.id) {
                    Some(r) => *r = role,
                    None => g.roles.push(role),
                }
            }
        }
        Event::RoleDelete { guild_id, role_id } => {
            if let Some(g) = c.guilds.iter_mut().find(|g| g.id == guild_id) {
                g.roles.retain(|r| r.id != role_id);
            }
        }
        Event::ChannelNotify { guild_id, data } => channel_notify(&mut c.mutes, guild_id, &data),
        Event::Rest { done, result } => c.on_rest(done, result),
        other => return Some(other),
    }
    None
}

/// Your notification choices for one server changed, here or on another device.
fn channel_notify(mutes: &mut MuteSettings, guild_id: String, data: &Value) {
    fn mark(list: &mut Vec<String>, id: &str, on: bool) {
        list.retain(|x| x != id);
        if on {
            list.push(id.to_owned());
        }
    }
    fn level(notify: &mut HashMap<String, u8>, id: String, v: &Value) {
        match v.as_u64() {
            Some(n) if n < 3 => {
                notify.insert(id, n as u8);
            }
            // 3 means "same as the server".
            Some(_) => {
                notify.remove(&id);
            }
            None => {}
        }
    }
    mark(&mut mutes.guilds, &guild_id, data["muted"].as_bool() == Some(true));
    mark(&mut mutes.suppress_everyone, &guild_id, data["suppress_everyone"].as_bool() == Some(true));
    level(&mut mutes.notify, guild_id, &data["message_notifications"]);
    for o in data["channel_overrides"].as_array().into_iter().flatten() {
        let Some(id) = str_of(o, "channel_id") else { continue };
        mark(&mut mutes.channels, &id, o["muted"].as_bool() == Some(true));
        level(&mut mutes.notify, id, &o["message_notifications"]);
    }
}

// ---------------------------------------------------------------------------
// Small rules, kept apart so they can be tested
// ---------------------------------------------------------------------------

/// Does a forum post pass the tag filter and the search box?
pub fn post_matches(t: &Channel, tags: &[String], all: bool, search: &str) -> bool {
    let has = |id: &String| t.applied_tags.contains(id);
    let tagged = tags.is_empty() || if all { tags.iter().all(has) } else { tags.iter().any(has) };
    let name = t.name.to_lowercase();
    tagged && search.split_whitespace().all(|w| name.contains(&w.to_lowercase()))
}

/// Pinned posts first, then newest activity or newest post.
pub fn sort_posts(list: &mut [Channel], sort: ForumSort) {
    list.sort_by_key(|t| {
        let when = match sort {
            ForumSort::Active => t.last_activity_ms(),
            ForumSort::Posted => snowflake_ms(&t.id),
        };
        (!t.pinned_post(), std::cmp::Reverse(when))
    });
}

/// The code in `discord.gg/abc` or `https://discord.com/invite/abc`.
pub fn invite_code(text: &str) -> Option<String> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?:discord\.gg/(?:invite/)?|discord(?:app)?\.com/invite/)([A-Za-z0-9-]{2,100})").unwrap()
    });
    RE.captures(text).map(|c| c[1].to_owned())
}

/// Search box text → its filters (`from:nova`) and the plain words left over.
pub fn parse_search(text: &str) -> (Vec<(String, String)>, String) {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)\b(from|in|has|mentions|before|after|during|pinned|authortype):\s*("[^"]*"|\S+)"#).unwrap()
    });
    let filters = RE.captures_iter(text).map(|c| (c[1].to_lowercase(), c[2].trim_matches('"').to_owned())).collect();
    let rest = RE.replace_all(text, " ").split_whitespace().collect::<Vec<_>>().join(" ");
    (filters, rest)
}

/// Midnight at the start of a typed date (plus some days), as a message ID.
fn day_id(date: &str, add_days: i64) -> Option<String> {
    let today = chrono::Local::now().date_naive();
    let d = match date.to_lowercase().as_str() {
        "today" => today,
        "yesterday" => today.pred_opt()?,
        s => ["%Y-%m-%d", "%m/%d/%Y"].iter().find_map(|f| chrono::NaiveDate::parse_from_str(s, f).ok())?,
    };
    let d = d.checked_add_signed(chrono::TimeDelta::days(add_days))?;
    let ms = d.and_hms_opt(0, 0, 0)?.and_local_timezone(chrono::Local).earliest()?.timestamp_millis();
    Some(((ms - 1_420_070_400_000).max(0) << 22).to_string())
}

/// The search box's text as the request's query string.
pub fn search_query(text: &str, c: &Client, g: Option<&Guild>) -> String {
    let (filters, rest) = parse_search(text);
    let mut q: Vec<(&str, String)> = Vec::new();
    if !rest.is_empty() {
        q.push(("content", rest));
    }
    let nobody = || "0".to_owned(); // an unknown name finds nothing, rather than being ignored
    let user = |name: &str| {
        let name = name.trim_start_matches('@').to_lowercase();
        if name == "me" {
            return c.me_id().to_owned();
        }
        let is = |u: &&User| u.username.to_lowercase() == name || u.display_name().to_lowercase() == name || u.id == name;
        c.users.values().find(is).map(|u| u.id.clone()).unwrap_or_else(nobody)
    };
    for (k, v) in filters {
        match k.as_str() {
            "from" => q.push(("author_id", user(&v))),
            "mentions" => q.push(("mentions", user(&v))),
            "in" => {
                let name = v.trim_start_matches('#');
                let is = |ch: &&Channel| ch.name.eq_ignore_ascii_case(name) || ch.id == name;
                let id = g.and_then(|g| g.channels.iter().chain(&g.threads).find(is)).map(|ch| ch.id.clone());
                q.push(("channel_id", id.unwrap_or_else(nobody)));
            }
            "has" => q.push(("has", v.to_lowercase())),
            "pinned" => q.push(("pinned", v.eq_ignore_ascii_case("true").to_string())),
            "authortype" => q.push(("author_type", v.to_lowercase())),
            "before" => q.extend(day_id(&v, 0).map(|d| ("max_id", d))),
            "after" => q.extend(day_id(&v, 1).map(|d| ("min_id", d))),
            "during" => {
                q.extend(day_id(&v, 0).map(|d| ("min_id", d)));
                q.extend(day_id(&v, 1).map(|d| ("max_id", d)));
            }
            _ => {}
        }
    }
    q.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}

/// Distinct IDs from a JSON list of objects.
pub fn ids_in(v: &Value) -> HashSet<String> {
    v.as_array().into_iter().flatten().filter_map(|m| str_of(m, "id")).collect()
}

#[cfg(test)]
pub mod tests {
    use super::super::net::Do;
    use super::*;
    use serde_json::json;

    const DAY: i64 = 86_400_000;
    const T: i64 = 1_700_000_000_000;

    fn id_at(ms: i64) -> String {
        ((ms - 1_420_070_400_000) << 22).to_string()
    }

    fn post(id_ms: i64, last_ms: i64, tags: &[&str], flags: u64, name: &str) -> Channel {
        Channel {
            id: id_at(id_ms),
            name: name.into(),
            kind: CH_THREAD,
            parent_id: Some("5".into()),
            guild_id: Some("1".into()),
            last_message_id: Some(id_at(last_ms)),
            applied_tags: tags.iter().map(|s| s.to_string()).collect(),
            flags,
            thread: Some(ThreadMeta::default()),
            ..Default::default()
        }
    }

    pub fn client() -> Client {
        let (handle, events) = crate::backend::offline();
        std::mem::forget(events);
        let mut c = Client::new("t".into(), handle, Default::default(), false);
        c.me = User::from_json(&json!({ "id": "10", "username": "me" }));
        let mut g = Guild::from_json(
            &json!({ "id": "1", "name": "g", "roles": [{ "id": "1", "name": "@everyone", "permissions": "1024" }],
                "channels": [{ "id": "5", "type": 15, "name": "help" }, { "id": "6", "type": 0, "name": "general", "last_message_id": "900" }] }),
            "10",
            None,
        )
        .unwrap();
        g.my_roles = Some(Vec::new());
        c.guilds = vec![g];
        c.selected_guild = Some("1".into());
        c
    }

    fn names(l: &[Channel]) -> Vec<&str> {
        l.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn posts_sort_pinned_then_active_or_new() {
        let a = post(T, T + 9 * DAY, &[], 0, "old but busy");
        let b = post(T + 5 * DAY, T + 6 * DAY, &[], 0, "newer");
        let c = post(T - DAY, T - DAY, &[], CH_FLAG_PINNED, "rules");
        let mut l = vec![b, a, c];
        sort_posts(&mut l, ForumSort::Active);
        assert_eq!(names(&l), ["rules", "old but busy", "newer"]);
        sort_posts(&mut l, ForumSort::Posted);
        assert_eq!(names(&l), ["rules", "newer", "old but busy"]);
    }

    #[test]
    fn post_filter_by_tag_and_words() {
        let t = post(T, T, &["a", "b"], 0, "Borrow checker is angry");
        let tags = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(post_matches(&t, &[], false, ""));
        assert!(post_matches(&t, &tags(&["a", "x"]), false, ""));
        assert!(!post_matches(&t, &tags(&["a", "x"]), true, ""));
        assert!(post_matches(&t, &tags(&["a", "b"]), true, "ANGRY borrow"));
        assert!(!post_matches(&t, &[], false, "lifetime"));
    }

    #[test]
    fn closed_posts_come_second_but_pinned_stay_on_top() {
        let mut c = client();
        c.on_thread(post(T, T, &[], 0, "open"), false);
        let mut pinned = post(T + 1, T, &[], CH_FLAG_PINNED, "pinned and closed");
        let mut closed = post(T + 2, T, &[], 0, "closed");
        for t in [&mut pinned, &mut closed] {
            t.thread = Some(ThreadMeta { archived: true, ..Default::default() });
        }
        c.more.pages.insert("5".into(), ThreadPages { archived: vec![closed, pinned], ..Default::default() });
        let g = c.guilds[0].clone();
        let (open, old) = c.forum_posts(&g, &g.channels[0]);
        assert_eq!(names(&open), ["pinned and closed", "open"]);
        assert_eq!(names(&old), ["closed"]);
    }

    #[test]
    fn thread_updates_keep_membership_and_sidebar_order() {
        let mut c = client();
        let mut t = post(T, T, &[], 0, "one");
        t.joined = true;
        t.notify_flags = THREAD_NO_MESSAGES;
        c.on_thread(t, true);
        c.on_thread(post(T + 1, T + DAY, &[], 0, "not in it"), false);
        // An update without membership info must not kick you out of the thread.
        let mut renamed = post(T, T, &[], 0, "renamed");
        renamed.last_message_id = None;
        c.on_thread(renamed, false);
        let g = c.guilds[0].clone();
        assert_eq!(c.sidebar_threads(&g, "5").iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["renamed"]);
        assert_eq!(c.notify_level(&g.threads[0]), 2);
        assert!(g.threads[0].last_message_id.is_some());
        assert_eq!(c.active_threads(&g, "5").len(), 2);
        // Opening one lists it even if you haven't joined.
        let other = g.threads[1].id.clone();
        c.run(Do::OpenThread { id: other.clone(), beside: true });
        assert_eq!(c.sidebar_threads(&g, "5").len(), 2);
        c.on_thread_gone(&other);
        assert!(c.more.side.is_none());
    }

    #[test]
    fn thread_sync_replaces_only_listed_channels() {
        let mut c = client();
        let mut elsewhere = post(T, T, &[], 0, "elsewhere");
        elsewhere.parent_id = Some("6".into());
        c.on_thread(elsewhere, false);
        c.on_thread(post(T + 1, T, &[], 0, "stale"), false);
        c.on_thread_sync("1", Some(vec!["5".into()]), vec![post(T + 2, T, &[], 0, "fresh")]);
        let mut n = names(&c.guilds[0].threads);
        n.sort();
        assert_eq!(n, ["elsewhere", "fresh"]);
    }

    #[test]
    fn search_filters_parse() {
        let (f, rest) = parse_search("crab from:nova.codes has:image in:\"off topic\" facts before:2024-01-02");
        assert_eq!(rest, "crab facts");
        assert_eq!(f[0], ("from".into(), "nova.codes".into()));
        assert_eq!(f[2], ("in".into(), "off topic".into()));
        let mut c = client();
        c.users.insert("20".into(), User::from_json(&json!({ "id": "20", "username": "nova.codes" })).unwrap());
        let g = c.guilds[0].clone();
        let q = search_query("a b from:nova.codes in:general has:link", &c, Some(&g));
        assert_eq!(q, "content=a%20b&author_id=20&channel_id=6&has=link");
        assert_eq!(search_query("from:nobody", &c, Some(&g)), "author_id=0");
        assert_eq!(search_query("  ", &c, None), "");
    }

    #[test]
    fn invite_links_parse() {
        assert_eq!(invite_code("https://discord.gg/abc-1").as_deref(), Some("abc-1"));
        assert_eq!(invite_code("join https://discord.com/invite/rust!").as_deref(), Some("rust"));
        assert_eq!(invite_code("hello"), None);
    }

    #[test]
    fn jumping_loads_around_and_lights_up_the_message() {
        let mut c = client();
        let ids: Vec<Value> = (100..110).rev().map(|i| json!({ "id": i.to_string(), "channel_id": "6", "author": { "id": "2" } })).collect();
        c.on_rest(Done::Around { channel_id: "6".into(), message_id: "105".into() }, Ok(Value::Array(ids)));
        let log = &c.logs["6"];
        assert_eq!(log.messages.first().unwrap().id, "100");
        assert!(log.detached, "there are newer messages than these");
        assert!(log.reached_start);
        assert_eq!(log.scroll_to.as_deref(), Some("105"));
        c.run(Do::Jump { channel_id: "6".into(), message_id: "103".into() });
        assert_eq!(c.selected_channel.as_deref(), Some("6"));
        assert_eq!(c.logs["6"].scroll_to.as_deref(), Some("103"));
        assert_eq!(c.more.flash.as_ref().unwrap().0, "103");
    }

    #[test]
    fn unread_line_and_mark_unread() {
        let mut c = client();
        let seen = || Do::Seen("6".into());
        c.read.insert("6".into(), ReadState { last_read: 500, mentions: 1 });
        c.select_channel("6".into());
        assert_eq!(c.more.new_from.get("6"), Some(&500));
        c.run(seen());
        assert_eq!((c.read["6"].last_read, c.read["6"].mentions), (900, 0));
        assert_eq!(c.more.new_from.get("6"), Some(&500), "the line stays while you read");

        let m = Message::from_json(&json!({ "id": "800", "channel_id": "6", "guild_id": "1", "author": { "id": "2" } })).unwrap();
        c.run(Do::MarkUnread(Box::new(m)));
        c.run(seen());
        assert_eq!(c.read["6"].last_read, 799, "looking at it must not mark it read again");
        c.select_channel("5".into());
        c.select_channel("6".into());
        c.run(seen());
        assert_eq!(c.read["6"].last_read, 900);
    }

    #[test]
    fn notification_level_falls_back_to_the_server() {
        let mut c = client();
        let ch = c.guilds[0].channels[1].clone();
        let set = |level| Do::ChannelNotify { guild_id: "1".into(), channel_id: "6".into(), level };
        assert_eq!(c.notify_level(&ch), 1);
        c.run(Do::GuildNotify { guild_id: "1".into(), level: 0 });
        assert_eq!(c.notify_level(&ch), 0);
        c.run(set(Some(2)));
        assert_eq!(c.notify_level(&ch), 2);
        c.run(set(None));
        assert_eq!(c.notify_level(&ch), 0);
    }

    #[test]
    fn notification_changes_from_another_device() {
        let mut m = MuteSettings { channels: vec!["6".into()], ..Default::default() };
        let data = json!({ "muted": true, "message_notifications": 2, "channel_overrides": [
            { "channel_id": "6", "muted": false, "message_notifications": 0 },
            { "channel_id": "7", "muted": true, "message_notifications": 3 }] });
        channel_notify(&mut m, "1".into(), &data);
        assert_eq!((m.guilds, m.channels), (vec!["1".to_owned()], vec!["7".to_owned()]));
        assert_eq!((m.notify.get("1"), m.notify.get("6"), m.notify.get("7")), (Some(&2), Some(&0), None));
    }

    #[test]
    fn a_made_thread_opens_beside_the_chat() {
        let mut c = client();
        c.select_channel("6".into());
        c.on_rest(
            Done::ThreadCreated { open: true, first: Some("hi".into()) },
            Ok(json!({ "id": id_at(T), "type": 11, "guild_id": "1", "parent_id": "6", "name": "new one", "thread_metadata": {} })),
        );
        assert_eq!(c.side_thread(), Some(id_at(T).as_str()));
        assert_eq!(c.composer_channel().as_deref(), Some(id_at(T).as_str()));
        assert!(c.find_channel(&id_at(T)).unwrap().joined);
        assert_eq!(c.selected_channel.as_deref(), Some("6"));
    }
}

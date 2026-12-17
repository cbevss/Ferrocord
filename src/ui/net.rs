//! Requests for the newer screens (threads, forums, pins, search, GIFs, invites,
//! server tools): what each one sends, and what its answer changes.

use super::client::{Client, Modal};
use super::state::*;
use crate::backend::{Command, Done, Method, encode};
use crate::model::*;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// Results per page of search, like Discord's.
pub const SEARCH_PAGE: usize = 25;

/// Things the newer screens ask for; applied after the frame like `Action`.
pub enum Do {
    /// Open a thread: beside the chat, or filling it.
    OpenThread { id: String, beside: bool },
    CloseSide,
    SideWidth(f32),
    SetSide(Side),
    /// Start naming a thread, from a message or on its own.
    NewThread { parent: String, message: Option<Box<Message>> },
    CreateThread,
    ThreadFlags { id: String, archived: Option<bool>, locked: Option<bool> },
    JoinThread { id: String, join: bool },
    ThreadNotify { id: String, flags: u64 },
    PinPost { id: String, pin: bool },
    Popover(Popover),
    ClosePopover,
    /// Fetch closed threads for a channel's browser or a forum.
    ThreadPage { channel_id: String, tags: Vec<String>, match_all: bool, offset: usize },
    /// Fetch the opening message of some forum posts.
    Openers { forum_id: String, ids: Vec<String> },
    CreatePost(String),
    /// Change something about a forum's view or its new post.
    Forum(String, Box<dyn FnOnce(&mut ForumUi)>),
    /// Go to a message, loading around it when it isn't here yet.
    Jump { channel_id: String, message_id: String },
    Pin { channel_id: String, message_id: String, pin: bool },
    MarkUnread(Box<Message>),
    /// You're looking at the newest message of this channel.
    Seen(String),
    ClearNew(String),
    /// Where typing goes when a thread is open beside the chat.
    Composer(String),
    SearchText(String),
    Search { offset: usize, oldest_first: bool },
    CloseSearch,
    Mentions { more: bool },
    DropMention(String),
    GifHome,
    LoadGifs(String),
    Gifs(Box<dyn FnOnce(&mut Gifs)>),
    FavouriteGif(Gif),
    SendGif(String),
    SendSticker(Sticker),
    LoadPacks,
    ChannelNotify { guild_id: String, channel_id: String, level: Option<u8> },
    ChannelMute { guild_id: String, channel_id: String, muted: bool },
    GuildNotify { guild_id: String, level: u8 },
    MakeInvite { channel_id: String, max_age: u32, max_uses: u32, temporary: bool },
    SendInvite { user_id: String, code: String },
    InviteInfo(String),
    JoinInvite(String),
    LeaveGuild(String),
    /// Watch this person's stream in the voice channel we're in (or stop, with `None`).
    Watch(Option<String>),
    ToggleCamera,
    Revoke { guild_id: String, code: String },
    Unban { guild_id: String, user_id: String },
    /// Open a server's events list.
    Events(String),
    /// Open the soundboard for the voice channel you're in.
    Soundboard,
    TranslatePrefs { source: String, target: String, sent_source: String, sent_target: String, auto: bool },
    /// Upload one file with some text fields.
    Form { path: String, fields: Vec<(&'static str, String)>, file: crate::backend::Upload, mime: &'static str, done: Done },
    /// Drop a fetched list so it is asked for again.
    Forget(&'static str),
    Interested { guild_id: String, event_id: String, on: bool },
    /// Start or join the call in a DM, ringing the others.
    Call(String),
    /// Stop a call ringing here.
    CallDecline(String),
    /// Any plain request.
    Rest { method: Method, path: String, body: Option<Value>, done: Done },
}

fn messages_in(v: &Value) -> Vec<Message> {
    v.as_array().into_iter().flatten().filter_map(Message::from_json).collect()
}

fn gif_from(g: &Value) -> Option<Gif> {
    let num = |k: &str| g[k].as_f64().unwrap_or(0.0).max(1.0) as f32;
    let src = str_of(g, "gif_src").or_else(|| str_of(g, "src"))?;
    Some(Gif { url: str_of(g, "url")?, src, w: num("width"), h: num("height") })
}

fn invite_info(code: &str, v: &Value) -> Option<InviteInfo> {
    let g = &v["guild"];
    let id = str_of(g, "id")?;
    Some(InviteInfo {
        code: code.to_owned(),
        icon: str_of(g, "icon").map(|i| format!("{CDN}/icons/{id}/{i}.png?size=128")),
        name: str_of(g, "name").unwrap_or_default(),
        guild_id: id,
        members: v["approximate_member_count"].as_u64().unwrap_or(0),
        online: v["approximate_presence_count"].as_u64().unwrap_or(0),
    })
}

impl Client {
    pub fn rest(&self, method: Method, path: String, body: Option<Value>, done: Done) {
        self.send(Command::Rest { method, path, body, done });
    }

    fn know(&mut self, m: &Message) {
        self.users.insert(m.author.id.clone(), m.author.clone());
        for u in &m.mentions {
            self.users.entry(u.id.clone()).or_insert_with(|| u.clone());
        }
    }

    // -----------------------------------------------------------------
    // Answers
    // -----------------------------------------------------------------

    pub fn on_rest(&mut self, done: Done, result: Result<Value, String>) {
        let v = match result {
            Ok(v) => v,
            Err(e) => return self.rest_failed(done, e),
        };
        match done {
            Done::Nothing => {}
            Done::Say(text) => self.toast(text, false),
            Done::Me(text) => {
                if let Some(u) = User::from_json(&v) {
                    self.users.insert(u.id.clone(), u.clone());
                    self.me = Some(u);
                }
                self.toast(text, false);
            }
            Done::MemberGone(user_id, text) => {
                if let Some(list) = self.more.fetched.get_mut("members").and_then(|m| if m["members"].is_array() { m["members"].as_array_mut() } else { m.as_array_mut() }) {
                    list.retain(|x| x["member"]["user"]["id"].as_str() != Some(&user_id) && x["user"]["id"].as_str() != Some(&user_id));
                }
                self.toast(text, false);
            }
            Done::Member(text) => {
                let id = v["user"]["id"].as_str().map(str::to_owned);
                if let Some(list) = self.more.fetched.get_mut("members").and_then(|m| if m["members"].is_array() { m["members"].as_array_mut() } else { m.as_array_mut() }) {
                    for x in list.iter_mut() {
                        let slot = if x["member"].is_object() { &mut x["member"] } else { x };
                        if id.is_some() && slot["user"]["id"].as_str() == id.as_deref() {
                            slot["roles"] = v["roles"].clone();
                        }
                    }
                }
                self.toast(text, false);
            }
            Done::EventMade(guild_id, text) => {
                self.toast(text, false);
                self.run(Do::Events(guild_id));
            }
            Done::Around { channel_id, message_id } => {
                let mut list = messages_in(&v);
                list.sort_by_key(|m| snowflake(&m.id));
                list.iter().for_each(|m| self.know(m));
                let newest = self.find_channel(&channel_id).map(|c| c.last_message()).unwrap_or(0);
                let target = snowflake(&message_id);
                let older = list.iter().filter(|m| snowflake(&m.id) < target).count();
                let log = self.logs.entry(channel_id).or_default();
                (log.loading, log.loaded) = (false, true);
                log.reached_start = older < 24;
                log.detached = list.last().is_some_and(|m| snowflake(&m.id) < newest);
                log.messages = list;
                log.scroll_to_bottom = false;
                log.scroll_to = Some(message_id);
            }
            Done::Threads { channel_id, key, offset } => self.on_thread_page(channel_id, key, offset, &v),
            Done::Openers { ids } => {
                for id in ids {
                    let m = Message::from_json(&v["threads"][&id]["first_message"]);
                    if let Some(m) = &m {
                        self.know(m);
                    }
                    self.more.openers.insert(id, m);
                }
            }
            Done::ThreadCreated { open, first } => self.on_thread_made(open, first, &v),
            Done::Pins { channel_id } => {
                let list = match v["items"].as_array() {
                    Some(items) => items.iter().filter_map(|i| Message::from_json(&i["message"])).collect(),
                    None => messages_in(&v),
                };
                self.more.pins.insert(channel_id, list);
            }
            Done::Search { seq } if seq == self.more.search.seq => self.on_search(&v),
            Done::Search { .. } => {}
            Done::Mentions { more } => {
                let list = messages_in(&v);
                list.iter().for_each(|m| self.know(m));
                self.more.mentions_loading = false;
                self.more.mentions_loaded = true;
                self.more.mentions_end = list.len() < 25;
                if !more {
                    self.more.mentions.clear();
                }
                self.more.mentions.extend(list);
            }
            Done::GifCategories => {
                let gifs = &mut self.more.gifs;
                let cats = v["categories"].as_array().into_iter().flatten();
                gifs.categories = cats.filter_map(|c| Some((str_of(c, "name")?, str_of(c, "src")?))).collect();
                if let Some(src) = v["gifs"].as_array().and_then(|g| g.first()).and_then(gif_from) {
                    gifs.categories.insert(0, (TRENDING.into(), src.src));
                }
            }
            Done::Gifs { query } => {
                let gifs = &mut self.more.gifs;
                if gifs.shown_for.as_deref() == Some(&query) {
                    gifs.loading = false;
                    gifs.list = v.as_array().into_iter().flatten().filter_map(gif_from).collect();
                }
            }
            Done::StickerPacks => {
                let packs = v["sticker_packs"].as_array().into_iter().flatten();
                let pack = |p: &Value| {
                    let list = p["stickers"].as_array().into_iter().flatten().filter_map(Sticker::from_json).collect();
                    (str_of(p, "name").unwrap_or_default(), list)
                };
                self.more.packs = Some(packs.map(pack).collect());
            }
            Done::InviteMade { channel_id } => {
                if let Some(code) = str_of(&v, "code") {
                    self.more.invite_error = None;
                    self.more.invites.insert(channel_id, code);
                }
            }
            Done::InviteInfo { code } => {
                let info = invite_info(&code, &v);
                self.more.invite_info.insert(code, info);
            }
            Done::GuildReady => {
                // A new server answers with itself, an invite with the server inside.
                let g = if v["guild"].is_object() { &v["guild"] } else { &v };
                let Some(id) = str_of(g, "id") else { return };
                self.modal = None;
                if self.guild(&id).is_none() {
                    if let Some(new) = Guild::from_json(g, self.me_id(), None) {
                        self.known_guilds.insert(id.clone());
                        self.guilds.push(new);
                    }
                }
                self.settings_open = None;
                self.select_guild(Some(id));
            }
            Done::ChannelMade { guild_id } => {
                self.modal = None;
                let Some(ch) = Channel::from_json(&v, Some(&guild_id), &HashMap::new()) else { return };
                let (id, show) = (ch.id.clone(), ch.is_text_like() || ch.is_forum());
                if let Some(g) = self.guilds.iter_mut().find(|g| g.id == guild_id) {
                    if !g.channels.iter().any(|c| c.id == id) {
                        g.channels.push(ch);
                    }
                }
                if show {
                    self.select_channel(id);
                }
            }
            Done::Events { guild_id } => {
                self.more.events.insert(guild_id, v.as_array().cloned().unwrap_or_default());
            }
            Done::Store(key) => {
                self.more.fetched.insert(key, v);
            }
            Done::Bans { guild_id } => {
                let list = v.as_array().into_iter().flatten();
                let list = list.filter_map(|b| Some((User::from_json(&b["user"])?, str_of(b, "reason").unwrap_or_default()))).collect();
                self.more.bans.insert(guild_id, list);
            }
            Done::GuildInvites { guild_id } => {
                self.more.guild_invites.insert(guild_id, v.as_array().cloned().unwrap_or_default());
            }
            Done::DmThenSay(content) => {
                if let Some(id) = str_of(&v, "id") {
                    self.say(id, content);
                }
            }
        }
    }

    fn on_thread_page(&mut self, channel_id: String, key: String, offset: usize, v: &Value) {
        let gid = self.find_channel(&channel_id).and_then(|c| c.guild_id.clone());
        let none = HashMap::new();
        let threads = v["threads"].as_array().into_iter().flatten();
        let mut list: Vec<Channel> = threads.filter_map(|t| Channel::from_json(t, gid.as_deref(), &none)).collect();
        let mine = ids_in(&v["members"]);
        for t in &mut list {
            t.joined |= mine.contains(&t.id);
        }
        for m in messages_in(&v["first_messages"]) {
            self.know(&m);
            self.more.openers.insert(m.channel_id.clone(), Some(m));
        }
        let page = self.more.pages.entry(channel_id).or_default();
        if page.key != key {
            return; // the filter changed while this was loading
        }
        page.loading = false;
        page.loaded = true;
        page.has_more = v["has_more"].as_bool().unwrap_or(false);
        page.offset = offset + list.len();
        if offset == 0 {
            page.archived.clear();
        }
        for t in list {
            if !page.archived.iter().any(|x| x.id == t.id) {
                page.archived.push(t);
            }
        }
    }

    fn on_thread_made(&mut self, open: bool, first: Option<String>, v: &Value) {
        for f in self.more.forums.values_mut().filter(|f| f.sending) {
            // Posted: empty the form, keep how the forum is shown.
            *f = ForumUi { sort: f.sort, gallery: f.gallery, tags: std::mem::take(&mut f.tags), match_all: f.match_all, ..Default::default() };
        }
        let Some(mut t) = Channel::from_json(v, None, &HashMap::new()) else { return };
        t.joined = true;
        let id = t.id.clone();
        if let Some(m) = Message::from_json(&v["message"]) {
            self.more.openers.insert(id.clone(), Some(m));
        }
        self.on_thread(t, true);
        if let Some(text) = first.filter(|t| !t.is_empty()) {
            self.say(id.clone(), text);
        }
        if open {
            self.more.composer = Some(id.clone());
            self.more.side = Some(Side::Thread(id));
        }
    }

    fn on_search(&mut self, v: &Value) {
        let none = HashMap::new();
        let gid = self.more.search.guild.clone();
        let threads = v["threads"].as_array().into_iter().flatten();
        let threads: Vec<Channel> = threads.filter_map(|t| Channel::from_json(t, gid.as_deref(), &none)).collect();
        threads.into_iter().for_each(|t| self.keep_thread(t));
        // Each result is a group of messages; `hit` marks the one that matched.
        let groups = v["messages"].as_array().into_iter().flatten().filter_map(|g| g.as_array());
        let hit = |g: &Vec<Value>| Message::from_json(g.iter().find(|m| m["hit"].as_bool() == Some(true)).or(g.first())?);
        let mut hits: Vec<Message> = groups.filter_map(hit).collect();
        for m in &mut hits {
            m.guild_id = m.guild_id.take().or(gid.clone());
            self.know(m);
        }
        let s = &mut self.more.search;
        (s.loading, s.error) = (false, None);
        s.total = v["total_results"].as_u64().unwrap_or(0);
        s.hits = hits;
    }

    fn rest_failed(&mut self, done: Done, e: String) {
        match done {
            Done::Store(key) => {
                self.more.fetched.insert(key, json!({ "error": e }));
            }
            Done::Around { channel_id, .. } => {
                let log = self.logs.entry(channel_id).or_default();
                log.loading = false;
                // Nothing on screen yet: fall back to the newest messages.
                log.loaded = !log.messages.is_empty();
                self.toast(format!("Couldn't jump to that message: {e}"), true);
            }
            Done::Threads { channel_id, .. } => {
                let p = self.more.pages.entry(channel_id).or_default();
                (p.loading, p.loaded, p.has_more) = (false, true, false);
            }
            Done::Openers { ids } => {
                for id in ids {
                    self.more.openers.entry(id).or_insert(None);
                }
            }
            Done::Pins { channel_id } => {
                self.more.pins.insert(channel_id, Vec::new());
                self.toast(format!("Couldn't load pinned messages: {e}"), true);
            }
            Done::Search { seq } => {
                if self.more.search.seq == seq {
                    self.more.search.loading = false;
                    self.more.search.error = Some(e);
                }
            }
            Done::Mentions { .. } => {
                (self.more.mentions_loading, self.more.mentions_loaded, self.more.mentions_end) = (false, true, true);
                self.toast(format!("Couldn't load your mentions: {e}"), true);
            }
            Done::Gifs { .. } => self.more.gifs.loading = false,
            Done::GifCategories => self.more.gifs.asked = false,
            Done::StickerPacks => self.more.packs = Some(Vec::new()),
            Done::InviteMade { .. } => self.more.invite_error = Some(e),
            Done::InviteInfo { code } => {
                self.more.invite_info.insert(code, None);
            }
            Done::ThreadCreated { .. } => {
                self.more.forums.values_mut().for_each(|f| f.sending = false);
                if let Some(Side::New(n)) = &mut self.more.side {
                    n.sending = false;
                }
                self.toast(e, true);
            }
            _ => self.toast(e, true),
        }
    }

    // -----------------------------------------------------------------
    // Requests
    // -----------------------------------------------------------------

    /// Send plain text to a channel.
    fn say(&self, channel_id: String, content: String) {
        self.send(Command::Send { channel_id, content, reply: None, silent: false, files: Vec::new() });
    }

    /// Scroll a channel to the newest message.
    fn stick(&mut self, channel_id: &str) {
        if let Some(log) = self.logs.get_mut(channel_id) {
            if log.detached {
                log.loaded = false;
            }
            log.scroll_to_bottom = true;
        }
    }

    pub fn open_invite(&mut self, guild_id: String, channel_id: Option<String>) {
        let Some(g) = self.guild(&guild_id) else { return };
        let target = channel_id.or_else(|| {
            let here = self.selected_channel.clone().filter(|id| g.channels.iter().any(|c| &c.id == id && c.is_text_like()));
            let first = || self.sidebar_order(g).into_iter().flat_map(|(_, l)| l).find(|(c, seen)| *seen && c.is_text_like()).map(|(c, _)| c.id);
            here.or_else(first)
        });
        let Some(channel_id) = target else {
            return self.toast("There's no channel here you can invite people to.", true);
        };
        if self.demo {
            self.more.invites.entry(channel_id.clone()).or_insert_with(|| "kX7mQp2a".into());
        } else if !self.more.invites.contains_key(&channel_id) {
            self.run(Do::MakeInvite { channel_id: channel_id.clone(), max_age: 604_800, max_uses: 0, temporary: false });
        }
        self.more.invite_error = None;
        self.modal = Some(Modal::Invite(Box::new(super::servers::InviteWindow::new(guild_id, channel_id))));
    }

    pub fn jump(&mut self, channel_id: String, message_id: String) {
        self.adopt_listed(&channel_id);
        let Some(ch) = self.find_channel(&channel_id) else {
            return self.toast("You don't have access to that channel.", true);
        };
        let guild = ch.guild_id.clone();
        self.settings_open = None;
        if !self.on_screen(&channel_id) {
            self.selected_guild = guild;
            self.select_channel(channel_id.clone());
        }
        self.more.flash = Some((message_id.clone(), Instant::now()));
        let log = self.logs.entry(channel_id.clone()).or_default();
        if log.loaded && log.messages.iter().any(|m| m.id == message_id) {
            log.scroll_to = Some(message_id);
        } else if !self.demo {
            (log.loading, log.loaded) = (true, true); // so the list doesn't ask for the newest page
            let path = format!("/channels/{channel_id}/messages?around={message_id}&limit=50");
            self.rest(Method::Get, path, None, Done::Around { channel_id, message_id });
        }
    }

    fn create_thread(&mut self) {
        let Some(Side::New(n)) = &mut self.more.side else { return };
        if n.sending {
            return;
        }
        n.sending = true;
        let n = n.clone();
        let first = self.drafts.remove(&format!("new:{}", n.parent)).map(|d| self.transform_outgoing(d.text.trim()));
        let name = if n.name.trim().is_empty() { "New Thread" } else { n.name.trim() };
        let done = Done::ThreadCreated { open: true, first };
        let mut body = json!({ "name": name, "auto_archive_duration": 4320 });
        let path = match &n.message {
            Some(m) => {
                body["location"] = json!("Message");
                format!("/channels/{}/messages/{}/threads", n.parent, m.id)
            }
            None => {
                let news = self.find_channel(&n.parent).is_some_and(|c| c.kind == CH_ANNOUNCEMENT);
                body["type"] = json!(if n.private { CH_PRIVATE_THREAD } else if news { CH_ANNOUNCEMENT_THREAD } else { CH_THREAD });
                body["location"] = json!("Thread Browser Toolbar");
                format!("/channels/{}/threads", n.parent)
            }
        };
        self.rest(Method::Post, path, Some(body), done);
    }

    fn create_post(&mut self, forum_id: String) {
        let Some(slowmode) = self.find_channel(&forum_id).map(|c| c.slowmode) else { return };
        let Some(f) = self.more.forums.get_mut(&forum_id) else { return };
        if f.sending || f.title.trim().is_empty() || (f.text.trim().is_empty() && f.files.is_empty()) {
            return;
        }
        f.sending = true;
        let (title, text, tags, files) = (f.title.trim().to_owned(), f.text.trim().to_owned(), f.post_tags.clone(), f.files.clone());
        let body = json!({
            "name": title,
            "auto_archive_duration": 4320,
            "applied_tags": tags,
            "message": { "content": self.transform_outgoing(&text), "rate_limit_per_user": slowmode },
        });
        let path = format!("/channels/{forum_id}/threads?use_nested_fields=true");
        self.send(Command::PostWithFiles { path, body, files, done: Done::ThreadCreated { open: true, first: None } });
    }

    fn mark_unread(&mut self, m: &Message) {
        let me = self.me_id().to_owned();
        let at = snowflake(&m.id);
        let log = self.logs.get(&m.channel_id).map(|l| l.messages.as_slice()).unwrap_or_default();
        // Everything from this message on is unread again.
        let last = log.iter().map(|x| snowflake(&x.id)).filter(|i| *i < at).max().unwrap_or(at.saturating_sub(1));
        let pings = |x: &&Message| snowflake(&x.id) >= at && x.author.id != me && (x.guild_id.is_none() || x.mentions.iter().any(|u| u.id == me));
        let mentions = log.iter().filter(pings).count() as u32;
        self.read.insert(m.channel_id.clone(), ReadState { last_read: last, mentions });
        self.more.new_from.insert(m.channel_id.clone(), last);
        self.more.keep_unread = Some(m.channel_id.clone());
        let path = format!("/channels/{}/messages/{last}/ack", m.channel_id);
        self.rest(Method::Post, path, Some(json!({ "manual": true, "mention_count": mentions })), Done::Nothing);
    }

    fn search(&mut self, offset: usize, oldest_first: bool) {
        let query = search_query(&self.more.search.text, self, self.current_guild());
        if query.is_empty() {
            return;
        }
        let (guild, channel) = match &self.selected_guild {
            Some(g) => (Some(g.clone()), None),
            None => (None, self.selected_channel.clone()),
        };
        let base = match (&guild, &channel) {
            (Some(g), _) => format!("/guilds/{g}"),
            (None, Some(c)) => format!("/channels/{c}"),
            _ => return,
        };
        let demo_hits = self.demo.then(|| {
            let words = parse_search(&self.more.search.text).1.to_lowercase();
            let mut hits: Vec<Message> = self.logs.values().flat_map(|l| &l.messages).filter(|m| m.content.to_lowercase().contains(&words)).cloned().collect();
            hits.sort_by_key(|m| std::cmp::Reverse(snowflake(&m.id)));
            hits
        });
        let s = &mut self.more.search;
        s.seq += 1;
        (s.open, s.offset, s.oldest_first, s.guild, s.channel, s.error) = (true, offset, oldest_first, guild, channel, None);
        if let Some(hits) = demo_hits {
            s.total = hits.len() as u64;
            s.hits = hits;
            return;
        }
        s.loading = true;
        let seq = s.seq;
        let order = if oldest_first { "asc" } else { "desc" };
        let path = format!("{base}/messages/search?{query}&sort_by=timestamp&sort_order={order}&offset={offset}");
        self.rest(Method::Get, path, None, Done::Search { seq });
    }

    pub fn run(&mut self, what: Do) {
        match what {
            Do::OpenThread { id, beside } => {
                self.adopt_listed(&id);
                if self.find_channel(&id).is_none() {
                    return;
                }
                self.more.popover = None;
                if beside && self.selected_channel.as_deref() != Some(&id) {
                    self.mark_opened(&id);
                    self.more.composer = Some(id.clone());
                    self.more.side = Some(Side::Thread(id));
                } else {
                    self.more.side = None;
                    self.select_channel(id);
                }
            }
            Do::CloseSide => {
                self.more.side = None;
                self.more.composer = None;
            }
            Do::SideWidth(w) => {
                self.settings.thread_width = w;
                self.settings_dirty = true;
            }
            Do::SetSide(s) => self.more.side = Some(s),
            Do::NewThread { parent, message } => {
                self.more.popover = None;
                let first_line = message.as_ref().and_then(|m| m.content.lines().next()).unwrap_or("");
                let name = super::widgets::truncate(first_line, 40);
                self.more.side = Some(Side::New(NewThread { parent, message, name, private: false, sending: false }));
            }
            Do::CreateThread => self.create_thread(),
            Do::ThreadFlags { id, archived, locked } => {
                let mut body = json!({});
                for (key, v) in [("archived", archived), ("locked", locked)] {
                    if let Some(v) = v {
                        body[key] = json!(v);
                    }
                }
                if archived == Some(true) && self.side_thread() == Some(&id) {
                    self.more.side = None;
                }
                self.rest(Method::Patch, format!("/channels/{id}"), Some(body), Done::Nothing);
            }
            Do::JoinThread { id, join } => {
                if let Some(t) = self.find_channel_mut(&id) {
                    t.joined = join;
                }
                let method = if join { Method::Post } else { Method::Delete };
                self.rest(method, format!("/channels/{id}/thread-members/@me"), None, Done::Nothing);
            }
            Do::ThreadNotify { id, flags } => {
                if let Some(t) = self.find_channel_mut(&id) {
                    t.notify_flags = flags;
                }
                self.rest(Method::Patch, format!("/channels/{id}/thread-members/@me/settings"), Some(json!({ "flags": flags })), Done::Nothing);
            }
            Do::PinPost { id, pin } => {
                let Some(t) = self.find_channel_mut(&id) else { return };
                t.flags = if pin { t.flags | CH_FLAG_PINNED } else { t.flags & !CH_FLAG_PINNED };
                let body = json!({ "flags": t.flags });
                self.rest(Method::Patch, format!("/channels/{id}"), Some(body), Done::Nothing);
            }
            Do::Popover(p) => {
                match &p {
                    Popover::Pins { channel_id, .. } if !self.demo => {
                        let done = Done::Pins { channel_id: channel_id.clone() };
                        self.rest(Method::Get, format!("/channels/{channel_id}/messages/pins?limit=50"), None, done);
                    }
                    Popover::Threads { channel_id, .. } => {
                        self.run(Do::ThreadPage { channel_id: channel_id.clone(), tags: Vec::new(), match_all: false, offset: 0 });
                    }
                    Popover::Inbox { tab: InboxTab::Mentions, .. } if !self.more.mentions_loaded => self.run(Do::Mentions { more: false }),
                    _ => {}
                }
                self.more.popover = Some(p);
            }
            Do::ClosePopover => self.more.popover = None,
            Do::ThreadPage { channel_id, tags, match_all, offset } => {
                let key = format!("{}|{match_all}", tags.join(","));
                let page = self.more.pages.entry(channel_id.clone()).or_default();
                if page.loading && page.key == key {
                    return;
                }
                page.key = key.clone();
                if self.demo {
                    page.loaded = true;
                    return;
                }
                page.loading = true;
                let mut path = format!("/channels/{channel_id}/threads/search?archived=true&sort_by=last_message_time&sort_order=desc&limit=25&offset={offset}");
                if !tags.is_empty() {
                    path += &format!("&tag={}&tag_setting={}", tags.join(","), if match_all { "match_all" } else { "match_some" });
                }
                self.rest(Method::Get, path, None, Done::Threads { channel_id, key, offset });
            }
            Do::Openers { forum_id, ids } => {
                let ids: Vec<String> = ids.into_iter().filter(|id| self.requested.insert(format!("opener:{id}"))).collect();
                if !self.demo && !ids.is_empty() {
                    let body = json!({ "thread_ids": ids });
                    self.rest(Method::Post, format!("/channels/{forum_id}/post-data"), Some(body), Done::Openers { ids });
                }
            }
            Do::CreatePost(forum_id) => self.create_post(forum_id),
            Do::Forum(id, change) => change(self.more.forums.entry(id).or_default()),
            Do::Jump { channel_id, message_id } => {
                self.more.popover = None;
                self.jump(channel_id, message_id);
            }
            Do::Pin { channel_id, message_id, pin } => {
                if let Some(m) = self.logs.get_mut(&channel_id).and_then(|l| l.messages.iter_mut().find(|m| m.id == message_id)) {
                    m.pinned = pin;
                }
                if let Some(l) = self.more.pins.get_mut(&channel_id).filter(|_| !pin) {
                    l.retain(|m| m.id != message_id);
                }
                let method = if pin { Method::Put } else { Method::Delete };
                self.rest(method, format!("/channels/{channel_id}/messages/pins/{message_id}"), None, Done::Nothing);
            }
            Do::MarkUnread(m) => self.mark_unread(&m),
            Do::Seen(id) => {
                if self.more.keep_unread.as_ref() == Some(&id) {
                    return;
                }
                let last = self.find_channel(&id).filter(|ch| self.is_unread(ch) || self.mentions(&id) > 0).map(|ch| ch.last_message());
                if let Some(last) = last {
                    self.mark_read(vec![(id, last.to_string())]);
                }
            }
            Do::ClearNew(id) => {
                self.more.new_from.remove(&id);
                self.more.keep_unread = None;
                self.run(Do::Seen(id));
            }
            Do::Composer(id) => self.more.composer = Some(id),
            Do::SearchText(t) => self.more.search.text = t,
            Do::Search { offset, oldest_first } => self.search(offset, oldest_first),
            Do::CloseSearch => {
                let seq = self.more.search.seq + 1;
                self.more.search = Search { seq, ..Default::default() };
            }
            Do::Mentions { more } => {
                if self.demo || self.more.mentions_loading || (more && self.more.mentions_end) {
                    return;
                }
                self.more.mentions_loading = true;
                let before = self.more.mentions.last().filter(|_| more).map(|m| format!("&before={}", m.id)).unwrap_or_default();
                self.rest(Method::Get, format!("/users/@me/mentions?limit=25&roles=true&everyone=true{before}"), None, Done::Mentions { more });
            }
            Do::DropMention(id) => {
                self.more.mentions.retain(|m| m.id != id);
                self.rest(Method::Delete, format!("/users/@me/mentions/{id}"), None, Done::Nothing);
            }
            Do::GifHome => {
                if !self.more.gifs.asked && !self.demo {
                    self.more.gifs.asked = true;
                    self.rest(Method::Get, format!("/gifs/trending?{GIF_ARGS}"), None, Done::GifCategories);
                }
            }
            Do::LoadGifs(query) => {
                self.more.gifs.shown_for = Some(query.clone());
                if self.demo {
                    return;
                }
                self.more.gifs.list.clear();
                self.more.gifs.loading = true;
                let path = if query == TRENDING {
                    format!("/gifs/trending-gifs?{GIF_ARGS}")
                } else {
                    format!("/gifs/search?q={}&{GIF_ARGS}", encode(&query))
                };
                self.rest(Method::Get, path, None, Done::Gifs { query });
            }
            Do::Gifs(change) => change(&mut self.more.gifs),
            Do::FavouriteGif(g) => {
                let list = &mut self.settings.favourite_gifs;
                match list.iter().position(|x| x.0 == g.url) {
                    Some(i) => drop(list.remove(i)),
                    None => list.insert(0, (g.url, g.src, g.w, g.h)),
                }
                self.settings_dirty = true;
            }
            Do::SendGif(url) => {
                self.emoji_picker = None;
                if let Some(id) = self.composer_channel() {
                    self.say(id.clone(), url);
                    self.stick(&id);
                }
            }
            Do::SendSticker(s) => {
                self.emoji_picker = None;
                if let Some(id) = self.composer_channel() {
                    self.send(Command::SendStickers { channel_id: id.clone(), ids: vec![s.id] });
                    self.stick(&id);
                }
            }
            Do::LoadPacks => {
                if !self.more.packs_asked && !self.demo {
                    self.more.packs_asked = true;
                    self.rest(Method::Get, "/sticker-packs".into(), None, Done::StickerPacks);
                }
            }
            Do::ChannelNotify { guild_id, channel_id, level } => {
                match level {
                    Some(l) => drop(self.mutes.notify.insert(channel_id.clone(), l)),
                    None => drop(self.mutes.notify.remove(&channel_id)),
                }
                self.channel_override(&guild_id, &channel_id, json!({ "message_notifications": level.unwrap_or(3) }));
            }
            Do::ChannelMute { guild_id, channel_id, muted } => {
                self.mutes.channels.retain(|c| c != &channel_id);
                if muted {
                    self.mutes.channels.push(channel_id.clone());
                }
                self.channel_override(&guild_id, &channel_id, json!({ "muted": muted, "mute_config": null }));
            }
            Do::GuildNotify { guild_id, level } => {
                self.mutes.notify.insert(guild_id.clone(), level);
                let body = json!({ "message_notifications": level });
                self.rest(Method::Patch, format!("/users/@me/guilds/{guild_id}/settings"), Some(body), Done::Nothing);
            }
            Do::MakeInvite { channel_id, max_age, max_uses, temporary } => {
                self.more.invites.remove(&channel_id);
                let body = json!({ "max_age": max_age, "max_uses": max_uses, "temporary": temporary });
                self.rest(Method::Post, format!("/channels/{channel_id}/invites"), Some(body), Done::InviteMade { channel_id });
            }
            Do::SendInvite { user_id, code } => {
                let url = format!("https://discord.gg/{code}");
                let dm = self.dms.iter().find(|d| d.kind == CH_DM && d.recipients.first().is_some_and(|u| u.id == user_id));
                match dm.map(|d| d.id.clone()) {
                    Some(id) => self.say(id, url),
                    None => self.rest(Method::Post, "/users/@me/channels".into(), Some(json!({ "recipients": [user_id] })), Done::DmThenSay(url)),
                }
                if let Some(Modal::Invite(w)) = &mut self.modal {
                    w.sent.insert(user_id);
                }
            }
            Do::InviteInfo(code) => {
                if !self.demo && self.requested.insert(format!("invite:{code}")) {
                    let path = format!("/invites/{}?with_counts=true&with_expiration=true", encode(&code));
                    self.rest(Method::Get, path, None, Done::InviteInfo { code });
                }
            }
            Do::JoinInvite(text) => {
                let code = invite_code(&text).unwrap_or_else(|| text.trim().to_owned());
                // Already in it: just go there.
                let here = self.more.invite_info.get(&code).cloned().flatten().filter(|i| self.guild(&i.guild_id).is_some());
                if let Some(i) = here {
                    self.modal = None;
                    return self.select_guild(Some(i.guild_id));
                }
                self.rest(Method::Post, format!("/invites/{}", encode(&code)), Some(json!({ "session_id": null })), Done::GuildReady);
            }
            Do::Watch(who) => {
                let Some(v) = &self.voice else { return };
                match who {
                    Some(user_id) => {
                        let key = match &v.guild_id {
                            Some(g) => format!("guild:{g}:{}:{user_id}", v.channel_id),
                            None => format!("call:{}:{user_id}", v.channel_id),
                        };
                        crate::video::clear("stream:");
                        self.more.watching = Some(user_id);
                        if !self.demo {
                            self.send(Command::WatchStream { key });
                        }
                    }
                    None => {
                        self.more.watching = None;
                        if !self.demo {
                            self.send(Command::StopWatching);
                        }
                    }
                }
            }
            Do::ToggleCamera => {
                let Some(v) = &self.voice else { return };
                if !matches!(v.status, crate::voice::VoiceStatus::Connected) {
                    self.toast("Wait until voice is connected to turn on your camera.", true);
                    return;
                }
                let on = !self.more.camera;
                self.more.camera = on;
                let me = self.me_id().to_owned();
                if let Some(vs) = self.voice_states.get_mut(&me) {
                    vs.self_video = on;
                }
                if !self.demo {
                    let s = &self.settings.voice;
                    self.send(Command::Camera { guild_id: v.guild_id.clone(), channel_id: v.channel_id.clone(), mute: s.self_mute, deaf: s.self_deaf, on });
                }
            }
            Do::LeaveGuild(id) => {
                self.modal = None;
                self.self_removed.insert(id.clone());
                self.rest(Method::Delete, format!("/users/@me/guilds/{id}"), Some(json!({ "lurking": false })), Done::Nothing);
            }
            Do::Revoke { guild_id, code } => {
                if let Some(list) = self.more.guild_invites.get_mut(&guild_id) {
                    list.retain(|i| i["code"].as_str() != Some(code.as_str()));
                }
                self.rest(Method::Delete, format!("/invites/{code}"), None, Done::Nothing);
            }
            Do::Unban { guild_id, user_id } => {
                if let Some(list) = self.more.bans.get_mut(&guild_id) {
                    list.retain(|(u, _)| u.id != user_id);
                }
                self.rest(Method::Delete, format!("/guilds/{guild_id}/bans/{user_id}"), None, Done::Nothing);
            }
            Do::Form { path, fields, file, mime, done } => self.send(Command::Form { path, fields, file, mime, done }),
            Do::TranslatePrefs { source, target, sent_source, sent_target, auto } => {
                let o = &mut self.settings.options;
                (o.translate_source, o.translate_target, o.translate_sent_source, o.translate_sent_target, o.translate_auto) = (source, target, sent_source, sent_target, auto);
                self.settings_dirty = true;
                let to = super::translate::lang_name(&self.settings.options.translate_sent_target).to_owned();
                self.toast(if auto { format!("Auto Translate is on: your messages are sent in {to}.") } else { "Auto Translate is off.".to_owned() }, false);
            }
            Do::Soundboard => {
                let Some(v) = &self.voice else { return };
                let (channel_id, guild_id) = (v.channel_id.clone(), v.guild_id.clone());
                if !self.demo {
                    if !self.more.fetched.contains_key("sounds-default") {
                        self.rest(Method::Get, "/soundboard-default-sounds".into(), None, Done::Store("sounds-default"));
                    }
                    self.more.fetched.remove("sounds-guild");
                    if let Some(g) = &guild_id {
                        self.rest(Method::Get, format!("/guilds/{g}/soundboard-sounds"), None, Done::Store("sounds-guild"));
                    }
                }
                self.modal = Some(Modal::Soundboard(super::vc_more::Soundboard { channel_id, guild_id }));
            }
            Do::Forget(key) => {
                self.more.fetched.remove(key);
            }
            Do::Events(guild_id) => {
                if !self.demo {
                    self.rest(Method::Get, format!("/guilds/{guild_id}/scheduled-events?with_user_count=true"), None, Done::Events { guild_id: guild_id.clone() });
                }
                self.modal = Some(Modal::Events(guild_id));
            }
            Do::Interested { guild_id, event_id, on } => {
                let path = format!("/guilds/{guild_id}/scheduled-events/{event_id}/users/@me");
                if on {
                    self.more.interested.insert(event_id);
                    self.rest(Method::Put, path, None, Done::Nothing);
                } else {
                    self.more.interested.remove(&event_id);
                    self.rest(Method::Delete, path, None, Done::Nothing);
                }
            }
            Do::Call(channel_id) => {
                let ongoing = self.more.calls.contains_key(&channel_id);
                self.join_voice(&channel_id);
                if !ongoing && !self.demo {
                    self.rest(Method::Post, format!("/channels/{channel_id}/call/ring"), Some(json!({ "recipients": null })), Done::Nothing);
                }
            }
            Do::CallDecline(channel_id) => {
                let me = self.me_id().to_owned();
                if let Some(ringing) = self.more.calls.get_mut(&channel_id) {
                    ringing.retain(|id| *id != me);
                }
                if !self.demo {
                    self.rest(Method::Post, format!("/channels/{channel_id}/call/stop-ringing"), Some(json!({})), Done::Nothing);
                }
            }
            Do::Rest { method, path, body, done } => self.rest(method, path, body, done),
        }
    }

    fn channel_override(&self, guild_id: &str, channel_id: &str, change: Value) {
        let body = json!({ "channel_overrides": HashMap::from([(channel_id, change)]) });
        self.rest(Method::Patch, format!("/users/@me/guilds/{guild_id}/settings"), Some(body), Done::Nothing);
    }

    /// People you could send an invite to: recent DMs first, then friends.
    pub fn invitable(&self, search: &str) -> Vec<User> {
        let mut seen = HashSet::new();
        let recent = self.dms.iter().filter(|d| d.kind == CH_DM).filter_map(|d| d.recipients.first());
        let friends = self.relationships.iter().filter(|r| r.kind == 1).map(|r| &r.user);
        let find = search.trim().to_lowercase();
        recent
            .chain(friends)
            .filter(|u| !u.bot && !self.is_blocked(&u.id) && seen.insert(u.id.clone()))
            .filter(|u| u.username.to_lowercase().contains(&find) || u.display_name().to_lowercase().contains(&find))
            .cloned()
            .collect()
    }
}

pub const TRENDING: &str = "Trending GIFs";
const GIF_ARGS: &str = "provider=tenor&locale=en-US&media_format=tinygif";

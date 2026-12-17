//! Signed-in state: everything the UI shows, updated from gateway events, plus the
//! actions the UI can take. Drawing lives in the other `ui` modules.

use crate::backend::{self, Command, Event, HistoryMode, Upload};
use crate::model::*;
use crate::settings::Settings;
use eframe::egui::{self, Pos2, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct ChannelLog {
    pub messages: Vec<Message>,
    pub loading: bool,
    pub loaded: bool,
    pub reached_start: bool,
    /// Showing older history (after "jump to top"); new messages aren't appended.
    pub detached: bool,
    pub scroll_to_bottom: bool,
    pub scroll_to_top: bool,
    /// Bring this message to the middle of the view.
    pub scroll_to: Option<String>,
    /// Older messages were just prepended; keep the view where it was.
    pub fix_offset: bool,
    pub content_h: f32,
    pub offset: f32,
}

#[derive(Clone)]
pub struct ReplyTarget {
    pub message_id: String,
    pub author_id: String,
    pub author_name: String,
    pub ping: bool,
}

#[derive(Default)]
pub struct Draft {
    pub text: String,
    pub reply: Option<ReplyTarget>,
    pub files: Vec<Upload>,
    pub silent: bool,
}

pub enum Modal {
    Image { url: String, filename: String, zoom: f32, offset: Vec2, avatar: bool },
    Text { title: String, body: String, mono: bool },
    ServerInfo(String),
    Permissions { guild_id: String, user_id: String, roles: Vec<String>, channel_id: Option<String> },
    LinkConfirm(String),
    Nickname { user_id: String, text: String },
    ConfirmDelete { channel_id: String, message_id: String, preview: String },
    BotForm(super::interact::BotForm),
    Invite(Box<super::servers::InviteWindow>),
    /// Create or join a server.
    AddServer(super::servers::AddServer),
    /// Someone's invite link: join that server?
    AcceptInvite(String),
    CreateChannel(super::servers::CreateChannel),
    /// A yes/no question; yes does it.
    Confirm(super::servers::Confirm),
    /// Change a thread or post's name, tags and slowmode.
    EditThread(super::servers::EditThread),
    EditChannel(super::manage::EditChannel),
    ServerSettings(Box<super::manage::ServerSettings>),
    /// A server's scheduled events.
    Events(String),
    EditRole(super::manage2::RoleEdit),
    Prompt(super::manage2::Prompt),
    NewEvent(super::manage2::NewEvent),
    MemberRoles(super::manage3::MemberRoles),
    Translate(super::translate::TranslateSettings),
    Soundboard(super::vc_more::Soundboard),
    ChannelPerms(super::manage3::ChannelPerms),
}

pub struct Popout {
    pub user_id: String,
    pub guild_id: Option<String>,
    pub anchor: Pos2,
    pub note: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsPage {
    Account,
    Devices,
    FriendInvites,
    Appearance,
    Chat,
    Notifications,
    Voice,
    Plugins,
    About,
    Profiles,
    AuthorizedApps,
    Connections,
    Nitro,
    Accessibility,
    Keybinds,
    StreamerMode,
    Advanced,
    Privacy,
    ActivityPrivacy,
    Games,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FriendsTab {
    Online,
    All,
    Pending,
    Blocked,
    Add,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

#[derive(Default)]
pub struct MemberList {
    pub items: Vec<Option<MemberItem>>,
    pub online: u64,
    pub total: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PickerTarget {
    Composer,
    Reaction,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickerTab {
    Gifs,
    Stickers,
    Emoji,
}

pub struct EmojiPicker {
    pub target: PickerTarget,
    pub tab: PickerTab,
    pub message: Option<(String, String)>,
    pub anchor: Pos2,
    pub search: String,
}

/// Things the UI asks for while drawing; applied after the frame so drawing code
/// can borrow state immutably.
pub enum Action {
    SelectGuild(Option<String>),
    SelectChannel(String),
    OpenDmWith(String),
    Cmd(Command),
    OpenProfile { user_id: String, guild_id: Option<String>, anchor: Pos2 },
    ClosePopout,
    OpenModal(Modal),
    CloseModal,
    Toast(String),
    Copy(String, &'static str),
    OpenUrl(String),
    ToggleCategory(String),
    ToggleFolder(String),
    Reply(Message),
    StartEdit(Message),
    CancelEdit,
    SaveEdit(String),
    Delete { channel_id: String, message_id: String },
    React { channel_id: String, message_id: String, emoji: String, add: bool },
    OpenSettings(SettingsPage),
    MarkGuildRead(String),
    MarkChannelRead(String),
    MarkAllRead,
    MuteGuild(String, bool),
    PinDm(String, bool),
    CloseDm(String),
    SetStatus(String),
    SignOut,
    InsertText(String),
    JumpToPresent(String),
    JumpToStart(String),
    LoadOlder(String),
    LoadNewer(String),
    Translate(Message),
    ViewRaw(Message),
    ToggleHideMedia(String),
    RevealSpoiler { message_id: String, index: usize, all: bool },
    RevealImage(String),
    Relationship { user_id: String, accept: bool },
    AddFiles(Vec<Upload>),
    PickFiles,
    FriendsTab(FriendsTab),
    OpenEmojiPicker { target: PickerTarget, tab: PickerTab, message: Option<(String, String)>, anchor: Pos2 },
    CloseEmojiPicker,
    CopyFileText(String),
    Download { url: String, filename: String },
    SetPlugin(String, bool),
    ToggleActivity,
    Mention(String),
    SetNickname(String, String),
    ToggleMembers,
    SendDraft(String),
    FetchOnce(String, Command),
    Typing(String),
    QuickReply(Option<usize>),
    TogglePreview,
    ToggleDearrow(String),
    /// Press a bot button (values = None) or choose in a select menu.
    Component { message: Box<Message>, kind: u8, custom_id: String, values: Option<Vec<String>> },
    /// Hide an "only you can see this" message.
    DismissMessage { channel_id: String, message_id: String },
    JoinVoice(String),
    LeaveVoice,
    ToggleMute,
    ToggleDeaf,
    ToggleStream,
    SetUserVolume(String, f32),
    SidebarWidth(f32),
    /// Back / forward through the places you've been.
    GoBack,
    GoForward,
    /// Open the invite window for a server (and maybe one channel).
    OpenInvite(String, Option<String>),
    /// Threads, forums, pins, search, pickers, server tools.
    Do(super::net::Do),
}

pub struct Client {
    pub token: String,
    pub handle: backend::Handle,
    pub settings: Settings,
    pub settings_dirty: bool,
    pub demo: bool,
    pub status: String,
    pub fatal: Option<String>,
    pub me: Option<User>,
    pub guilds: Vec<Guild>,
    pub dms: Vec<Channel>,
    pub read: HashMap<String, ReadState>,
    pub users: HashMap<String, User>,
    pub relationships: Vec<Relationship>,
    pub presences: HashMap<String, Presence>,
    pub folders: Vec<GuildFolder>,
    pub mutes: MuteSettings,
    pub selected_guild: Option<String>,
    pub selected_channel: Option<String>,
    pub last_channel: HashMap<String, String>,
    pub history: super::history::History,
    pub more: super::state::More,
    /// The thread panel left open in each channel.
    pub sides: HashMap<String, super::state::Side>,
    /// The channel `arrive` last saw on screen.
    pub at: Option<String>,
    pub logs: HashMap<String, ChannelLog>,
    pub drafts: HashMap<String, Draft>,
    pub editing: Option<(String, String)>,
    pub typing: HashMap<String, Vec<(String, String, Instant)>>,
    pub last_typing_sent: Option<Instant>,
    pub toasts: Vec<Toast>,
    pub show_members: bool,
    pub member_lists: HashMap<String, MemberList>,
    pub subscribed: HashSet<(String, String)>,
    pub profiles: HashMap<String, Profile>,
    pub popout: Option<Popout>,
    pub modal: Option<Modal>,
    pub settings_open: Option<SettingsPage>,
    pub friends_tab: FriendsTab,
    pub add_friend_text: String,
    pub translations: HashMap<String, (String, String)>,
    pub hidden_media: HashSet<String>,
    pub revealed_spoilers: HashSet<(String, usize)>,
    pub revealed_images: HashSet<String>,
    pub linked: HashMap<String, Option<Message>>,
    pub requested: HashSet<String>,
    pub reactors: HashMap<(String, String), Vec<User>>,
    pub sessions: Option<Vec<(String, String, String)>>,
    pub friend_invites: Option<Vec<(String, String, u64)>>,
    pub file_texts: HashMap<String, String>,
    pub copy_when_loaded: HashSet<String>,
    pub dearrow: HashMap<String, String>,
    pub dearrow_original: HashSet<String>,
    pub last_input: Instant,
    pub idle: bool,
    pub activity_on: bool,
    pub start_time: Instant,
    pub ready_after: Option<Duration>,
    pub notified_dms: HashSet<String>,
    pub known_guilds: HashSet<String>,
    pub fetch_queue: VecDeque<Command>,
    pub last_fetch: Instant,
    pub quick_reply: Option<usize>,
    pub emoji_picker: Option<EmojiPicker>,
    pub window_focused: bool,
    pub ready: bool,
    pub self_removed: HashSet<String>,
    pub open_folders: HashSet<String>,
    pub collapsed: HashSet<String>,
    pub trusted_domains: HashSet<String>,
    pub pending_files: Option<std::sync::mpsc::Receiver<Vec<Upload>>>,
    pub settings_search: String,
    pub plugin_filter: u8,
    pub theme_editor: Option<crate::theme::Theme>,
    pub preview_open: bool,
    pub command_index: HashMap<String, crate::commands::CommandIndex>,
    pub pending_cmds: HashMap<String, super::interact::Pending>,
    pub autocomplete: Option<super::interact::AutoState>,
    /// Autocomplete picks: (option, shown text) → the value the bot gave.
    pub ac_values: HashMap<(String, String), serde_json::Value>,
    /// Composer suggestion popup: highlighted row, and the query you closed with Esc.
    pub suggest_sel: usize,
    pub suggest_dismissed: Option<String>,
    /// Everyone's voice state, keyed by user ID.
    pub voice_states: HashMap<String, VoiceState>,
    /// Our own voice connection.
    pub voice: Option<super::voice_ui::VoiceConn>,
    /// Users currently talking (green ring).
    pub speaking: HashSet<String>,
    pub mute_before_deaf: bool,
    /// (inputs, outputs), listed when the voice settings page opens.
    pub audio_devices: Option<(Vec<String>, Vec<String>)>,
}

impl Client {
    pub fn new(token: String, handle: backend::Handle, settings: Settings, demo: bool) -> Self {
        let open_folders = settings.open_folders.iter().cloned().collect();
        let collapsed = settings.collapsed_categories.iter().cloned().collect();
        Client {
            token,
            handle,
            settings,
            settings_dirty: false,
            demo,
            status: "Connecting…".into(),
            fatal: None,
            me: None,
            guilds: Vec::new(),
            dms: Vec::new(),
            read: HashMap::new(),
            users: HashMap::new(),
            relationships: Vec::new(),
            presences: HashMap::new(),
            folders: Vec::new(),
            mutes: MuteSettings::default(),
            selected_guild: None,
            selected_channel: None,
            last_channel: HashMap::new(),
            history: Default::default(),
            more: Default::default(),
            sides: HashMap::new(),
            at: None,
            logs: HashMap::new(),
            drafts: HashMap::new(),
            editing: None,
            typing: HashMap::new(),
            last_typing_sent: None,
            toasts: Vec::new(),
            show_members: true,
            member_lists: HashMap::new(),
            subscribed: HashSet::new(),
            profiles: HashMap::new(),
            popout: None,
            modal: None,
            settings_open: None,
            friends_tab: FriendsTab::Online,
            add_friend_text: String::new(),
            translations: HashMap::new(),
            hidden_media: HashSet::new(),
            revealed_spoilers: HashSet::new(),
            revealed_images: HashSet::new(),
            linked: HashMap::new(),
            requested: HashSet::new(),
            reactors: HashMap::new(),
            sessions: None,
            friend_invites: None,
            file_texts: HashMap::new(),
            copy_when_loaded: HashSet::new(),
            dearrow: HashMap::new(),
            dearrow_original: HashSet::new(),
            last_input: Instant::now(),
            idle: false,
            activity_on: true,
            start_time: Instant::now(),
            ready_after: None,
            notified_dms: HashSet::new(),
            known_guilds: HashSet::new(),
            fetch_queue: VecDeque::new(),
            last_fetch: Instant::now(),
            quick_reply: None,
            emoji_picker: None,
            window_focused: true,
            ready: false,
            self_removed: HashSet::new(),
            open_folders,
            collapsed,
            trusted_domains: HashSet::new(),
            pending_files: None,
            settings_search: String::new(),
            plugin_filter: 0,
            theme_editor: None,
            preview_open: false,
            command_index: HashMap::new(),
            pending_cmds: HashMap::new(),
            autocomplete: None,
            ac_values: HashMap::new(),
            suggest_sel: 0,
            suggest_dismissed: None,
            voice_states: HashMap::new(),
            voice: None,
            speaking: HashSet::new(),
            mute_before_deaf: false,
            audio_devices: None,
        }
    }

    pub fn on(&self, plugin: &str) -> bool {
        self.settings.on(plugin)
    }

    pub fn send(&self, c: Command) {
        let _ = self.handle.commands.send(c);
    }

    /// Queue a background lookup (profiles, reactors…) so we don't trip rate limits.
    pub fn fetch_once(&mut self, key: String, c: Command) {
        if self.requested.insert(key) {
            self.fetch_queue.push_back(c);
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toasts.push(Toast { text: text.into(), error, at: Instant::now() });
    }

    // ---------------------------------------------------------------------
    // Queries
    // ---------------------------------------------------------------------

    pub fn me_id(&self) -> &str {
        self.me.as_ref().map(|u| u.id.as_str()).unwrap_or("")
    }

    pub fn find_channel(&self, id: &str) -> Option<&Channel> {
        self.dms
            .iter()
            .find(|c| c.id == id)
            .or_else(|| self.guilds.iter().flat_map(|g| g.channels.iter().chain(&g.threads)).find(|c| c.id == id))
    }

    pub fn find_channel_mut(&mut self, id: &str) -> Option<&mut Channel> {
        if let Some(i) = self.dms.iter().position(|c| c.id == id) {
            return self.dms.get_mut(i);
        }
        self.guilds.iter_mut().flat_map(|g| g.channels.iter_mut().chain(&mut g.threads)).find(|c| c.id == id)
    }

    pub fn guild(&self, id: &str) -> Option<&Guild> {
        self.guilds.iter().find(|g| g.id == id)
    }

    pub fn current_guild(&self) -> Option<&Guild> {
        self.selected_guild.as_deref().and_then(|g| self.guild(g))
    }

    pub fn is_unread(&self, ch: &Channel) -> bool {
        match self.read.get(&ch.id) {
            Some(r) => ch.last_message() > r.last_read,
            None => false,
        }
    }

    pub fn mentions(&self, channel_id: &str) -> u32 {
        self.read.get(channel_id).map(|r| r.mentions).unwrap_or(0)
    }

    pub fn channel_muted(&self, id: &str) -> bool {
        self.mutes.channels.iter().any(|c| c == id)
    }

    pub fn guild_muted(&self, id: &str) -> bool {
        self.mutes.guilds.iter().any(|c| c == id)
    }

    pub fn is_blocked(&self, user_id: &str) -> bool {
        self.relationships.iter().any(|r| r.kind == 2 && r.user.id == user_id)
    }

    pub fn is_friend(&self, user_id: &str) -> bool {
        self.relationships.iter().any(|r| r.kind == 1 && r.user.id == user_id)
    }

    pub fn presence(&self, user_id: &str) -> Presence {
        if Some(user_id) == self.me.as_ref().map(|m| m.id.as_str()) {
            let status = if self.idle && self.settings.status == "online" { "idle" } else { &self.settings.status };
            let status = if status == "invisible" { "offline" } else { status };
            return Presence { status: status.into(), desktop: true, ..Default::default() };
        }
        self.presences.get(user_id).cloned().unwrap_or_else(|| Presence { status: "offline".into(), ..Default::default() })
    }

    pub fn can_view(&self, g: &Guild, ch: &Channel) -> bool {
        g.can_view(self.me_id(), ch)
    }

    pub fn guild_unread(&self, g: &Guild) -> (bool, u32) {
        let mut unread = false;
        let mut mentions = 0;
        for ch in g.channels.iter().filter(|c| c.is_text_like() && self.can_view(g, c)) {
            mentions += self.mentions(&ch.id);
            if !self.channel_muted(&ch.id) {
                unread |= self.is_unread(ch);
            }
        }
        for t in g.threads.iter().filter(|t| t.joined && !t.archived()) {
            mentions += self.mentions(&t.id);
            let quiet = self.channel_muted(t.parent_id.as_deref().unwrap_or("")) || self.notify_level(t) == 2;
            unread |= !quiet && self.is_unread(t);
        }
        (unread, mentions)
    }

    /// Channels grouped under their categories, in display order. Hidden channels are
    /// included (flagged `false`) when ShowHiddenChannels is on.
    pub fn sidebar_order(&self, g: &Guild) -> Vec<(Option<Channel>, Vec<(Channel, bool)>)> {
        let show_hidden = self.on("ShowHiddenChannels");
        let sort_key = |c: &(Channel, bool)| (c.0.is_voice(), c.0.position, snowflake(&c.0.id));
        let items: Vec<(Channel, bool)> = g
            .channels
            .iter()
            .filter(|c| c.kind != CH_CATEGORY)
            .map(|c| (c.clone(), self.can_view(g, c)))
            .filter(|(_, v)| *v || show_hidden)
            .collect();
        let mut out = Vec::new();
        let mut loose: Vec<(Channel, bool)> = items.iter().filter(|c| c.0.parent_id.is_none()).cloned().collect();
        loose.sort_by_key(sort_key);
        if !loose.is_empty() {
            out.push((None, loose));
        }
        let mut cats: Vec<&Channel> = g.channels.iter().filter(|c| c.kind == CH_CATEGORY).collect();
        cats.sort_by_key(|c| (c.position, snowflake(&c.id)));
        for cat in cats {
            let mut kids: Vec<(Channel, bool)> =
                items.iter().filter(|c| c.0.parent_id.as_deref() == Some(&cat.id)).cloned().collect();
            if kids.is_empty() {
                continue;
            }
            kids.sort_by_key(sort_key);
            out.push((Some(cat.clone()), kids));
        }
        out
    }

    /// Name to show for someone, applying EditUsers.
    pub fn display_name(&self, u: &User, nick: Option<&str>) -> String {
        if self.on("EditUsers") {
            if let Some(o) = self.settings.user_overrides.get(&u.id) {
                if !o.nickname.is_empty() {
                    return o.nickname.clone();
                }
            }
        }
        nick.unwrap_or(u.display_name()).to_owned()
    }

    /// Name above a message: like `display_name`, plus ShowMeYourName's
    /// "(username)", which Vencord only adds to message authors.
    pub fn author_name(&self, u: &User, nick: Option<&str>) -> String {
        let shown = self.display_name(u, nick);
        if self.on("ShowMeYourName") && shown != u.username && !u.username.is_empty() {
            if self.settings.options.show_me_your_name_username_first {
                return format!("{} ({shown})", u.username);
            }
            return format!("{shown} ({})", u.username);
        }
        shown
    }

    pub fn dm_title(&self, ch: &Channel) -> String {
        if ch.kind == CH_DM {
            if let Some(u) = ch.recipients.first() {
                return self.display_name(u, None);
            }
        }
        ch.dm_title()
    }

    pub fn member_color(&self, guild: Option<&Guild>, user_id: &str, roles: &[String]) -> Option<egui::Color32> {
        guild.and_then(|g| g.role_color(roles)).map(super::widgets::rgb).or_else(|| {
            if self.on("IrcColors") { Some(super::widgets::irc_color(user_id)) } else { None }
        })
    }

    // ---------------------------------------------------------------------
    // Events from the network thread
    // ---------------------------------------------------------------------

    pub fn pump_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.handle.events.try_recv() {
            self.apply_event(ev, ctx);
        }
        if let Some(rx) = &self.pending_files {
            if let Ok(files) = rx.try_recv() {
                self.pending_files = None;
                self.add_files(files);
            }
        }
        // Background lookups, one at a time.
        if !self.fetch_queue.is_empty() {
            if self.last_fetch.elapsed() > Duration::from_millis(900) {
                if let Some(c) = self.fetch_queue.pop_front() {
                    self.send(c);
                }
                self.last_fetch = Instant::now();
            }
            ctx.request_repaint_after(Duration::from_millis(950));
        }
    }

    pub fn apply_event(&mut self, ev: Event, ctx: &egui::Context) {
        let Some(ev) = super::state::apply_event(self, ev) else { return };
        match ev {
            Event::Status(s) => self.status = s,
            Event::Fatal(s) => self.fatal = Some(s),
            Event::Error(e) => self.toast(e, true),
            Event::Info(e) => self.toast(e, false),
            Event::Ready(r) => self.on_ready(*r),
            Event::GuildCreate(g) => {
                let new = self.ready && !self.known_guilds.contains(&g.id);
                if new && self.on("NewGuildSettings") {
                    let o = &self.settings.options;
                    self.send(Command::GuildSettings {
                        guild_id: g.id.clone(),
                        muted: o.new_guild_mute,
                        suppress_everyone: o.new_guild_suppress_everyone,
                    });
                    if o.new_guild_mute {
                        self.mutes.guilds.push(g.id.clone());
                    }
                }
                self.known_guilds.insert(g.id.clone());
                if let Some(existing) = self.guilds.iter_mut().find(|x| x.id == g.id) {
                    let roles = existing.my_roles.clone();
                    let channels = std::mem::take(&mut existing.channels);
                    let threads = std::mem::take(&mut existing.threads);
                    *existing = g;
                    for t in threads {
                        if !existing.threads.iter().any(|x| x.id == t.id) {
                            existing.threads.push(t);
                        }
                    }
                    if existing.my_roles.is_none() {
                        existing.my_roles = roles;
                    }
                    if existing.channels.is_empty() {
                        existing.channels = channels;
                    }
                } else {
                    self.guilds.push(g);
                }
            }
            Event::Call { channel_id, ringing, ended } => {
                if ended {
                    self.more.calls.remove(&channel_id);
                } else {
                    self.more.calls.insert(channel_id, ringing);
                }
            }
            Event::GuildRemove { id, .. } => {
                let name = self.guild(&id).map(|g| g.name.clone()).unwrap_or_else(|| "a server".into());
                if self.on("RelationshipNotifier") && !self.self_removed.remove(&id) {
                    self.toast(format!("You're no longer in {name}."), false);
                    self.notify("Ferrocord", &format!("You're no longer in {name}."));
                }
                self.guilds.retain(|g| g.id != id);
                self.known_guilds.remove(&id);
                if self.selected_guild.as_deref() == Some(&id) {
                    self.selected_guild = None;
                    self.selected_channel = None;
                }
            }
            Event::ChannelUpsert(ch) => {
                if let Some(existing) = self.find_channel_mut(&ch.id) {
                    let last = existing.last_message_id.clone();
                    let recipients = std::mem::take(&mut existing.recipients);
                    *existing = ch;
                    if existing.last_message_id.is_none() {
                        existing.last_message_id = last;
                    }
                    if existing.recipients.is_empty() {
                        existing.recipients = recipients;
                    }
                } else if let Some(gid) = ch.guild_id.clone() {
                    if let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) {
                        g.channels.push(ch);
                        g.channels.sort_by_key(|c| (c.position, snowflake(&c.id)));
                    }
                } else {
                    for u in &ch.recipients {
                        self.users.insert(u.id.clone(), u.clone());
                    }
                    self.dms.insert(0, ch);
                }
            }
            Event::ChannelDelete(ch) => {
                if ch.kind == CH_GROUP_DM && self.on("RelationshipNotifier") && !self.self_removed.remove(&ch.id) {
                    let t = self.dms.iter().find(|c| c.id == ch.id).map(|c| c.dm_title()).unwrap_or_default();
                    self.toast(format!("You're no longer in the group {t}."), false);
                }
                self.dms.retain(|c| c.id != ch.id);
                for g in &mut self.guilds {
                    g.channels.retain(|c| c.id != ch.id);
                    g.threads.retain(|t| t.parent_id.as_deref() != Some(&ch.id));
                }
                if self.selected_channel.as_deref() == Some(&ch.id) {
                    self.selected_channel = None;
                }
            }
            Event::History { channel_id, messages, mode } => {
                for m in &messages {
                    self.users.insert(m.author.id.clone(), m.author.clone());
                    for u in &m.mentions {
                        self.users.insert(u.id.clone(), u.clone());
                    }
                }
                let n = messages.len();
                let log = self.logs.entry(channel_id).or_default();
                log.loading = false;
                log.loaded = true;
                match mode {
                    HistoryMode::Latest => {
                        log.reached_start = n < 50;
                        log.messages = messages;
                        log.detached = false;
                        log.scroll_to_bottom = true;
                    }
                    HistoryMode::Older => {
                        if n < 50 {
                            log.reached_start = true;
                        }
                        let mut merged = messages;
                        merged.append(&mut log.messages);
                        log.messages = merged;
                        log.fix_offset = true;
                    }
                    HistoryMode::FromStart => {
                        log.reached_start = true;
                        log.detached = n >= 50;
                        log.messages = messages;
                        log.scroll_to_top = true;
                    }
                    HistoryMode::Newer => {
                        let have: HashSet<String> = log.messages.iter().map(|m| m.id.clone()).collect();
                        log.messages.extend(messages.into_iter().filter(|m| !have.contains(&m.id)));
                        if n < 50 {
                            log.detached = false;
                        }
                        if log.messages.len() > 400 {
                            log.messages.drain(..log.messages.len() - 400);
                            log.reached_start = false;
                        }
                    }
                }
            }
            Event::MessageCreate(m) => self.on_message(m, ctx),
            Event::MessageUpdate(v) => {
                let (Some(cid), Some(id)) = (str_of(&v, "channel_id"), str_of(&v, "id")) else { return };
                let logger = self.on("MessageLogger");
                if let Some(log) = self.logs.get_mut(&cid) {
                    if let Some(existing) = log.messages.iter_mut().find(|m| m.id == id) {
                        let old_content = existing.content.clone();
                        let history = std::mem::take(&mut existing.edit_history);
                        if let Some(mut full) = Message::from_json(&v) {
                            // Partial updates (embeds arriving) don't carry the author.
                            full.reply_to = full.reply_to.or(existing.reply_to.take());
                            full.thread = full.thread.or(existing.thread.take());
                            *existing = full;
                        } else {
                            if let Some(content) = str_of(&v, "content") {
                                existing.content = content;
                                existing.edited = v["edited_timestamp"].is_string() || existing.edited;
                            }
                            if let Some(e) = v["embeds"].as_array() {
                                let _ = e;
                                if let Some(m) = Message::from_json(&serde_json::json!({
                                    "id": id, "channel_id": cid, "author": {"id": "0"}, "embeds": v["embeds"].clone()
                                })) {
                                    existing.embeds = m.embeds;
                                }
                            }
                            if let Some(flags) = v["flags"].as_u64() {
                                existing.flags = flags;
                            }
                            if let Some(pinned) = v["pinned"].as_bool() {
                                existing.pinned = pinned;
                            }
                            if let Some(a) = v["components"].as_array() {
                                existing.components = a.iter().filter_map(Component::from_json).collect();
                            }
                        }
                        existing.edit_history = history;
                        if logger && old_content != existing.content && !old_content.is_empty() {
                            existing.edit_history.push(old_content);
                        }
                    }
                }
            }
            Event::MessageDelete { channel_id, id } => {
                let me = self.me_id().to_owned();
                let o = self.settings.options.clone();
                let logger = self.on("MessageLogger");
                if let Some(log) = self.logs.get_mut(&channel_id) {
                    let keep = log.messages.iter().find(|m| m.id == id).is_some_and(|m| {
                        logger
                            && !(o.message_logger_ignore_bots && m.author.bot)
                            && !(o.message_logger_ignore_self && m.author.id == me)
                    });
                    if keep {
                        if let Some(m) = log.messages.iter_mut().find(|m| m.id == id) {
                            m.deleted = true;
                        }
                    } else {
                        log.messages.retain(|m| m.id != id);
                    }
                }
            }
            Event::ReactionAdd { channel_id, message_id, emoji, user_id } => {
                let mine = user_id == self.me_id();
                if let Some(m) = self.logs.get_mut(&channel_id).and_then(|l| l.messages.iter_mut().find(|m| m.id == message_id)) {
                    match m.reactions.iter_mut().find(|r| r.emoji.api_form() == emoji.api_form()) {
                        Some(r) => {
                            r.count += 1;
                            r.me |= mine;
                        }
                        None => m.reactions.push(Reaction { emoji: emoji.clone(), count: 1, me: mine }),
                    }
                }
                if let Some(list) = self.reactors.get_mut(&(message_id, emoji.api_form())) {
                    if let Some(u) = self.users.get(&user_id) {
                        if !list.iter().any(|x| x.id == user_id) {
                            list.push(u.clone());
                        }
                    }
                }
            }
            Event::ReactionRemove { channel_id, message_id, emoji, user_id } => {
                let mine = user_id == self.me_id();
                if let Some(m) = self.logs.get_mut(&channel_id).and_then(|l| l.messages.iter_mut().find(|m| m.id == message_id)) {
                    if let Some(r) = m.reactions.iter_mut().find(|r| r.emoji.api_form() == emoji.api_form()) {
                        r.count = r.count.saturating_sub(1);
                        if mine {
                            r.me = false;
                        }
                    }
                    m.reactions.retain(|r| r.count > 0);
                }
                if let Some(list) = self.reactors.get_mut(&(message_id, emoji.api_form())) {
                    list.retain(|u| u.id != user_id);
                }
            }
            Event::Typing { channel_id, user_id, name } => {
                let name = name
                    .or_else(|| self.users.get(&user_id).map(|u| self.display_name(u, None)))
                    .unwrap_or_else(|| "Someone".into());
                let list = self.typing.entry(channel_id).or_default();
                list.retain(|(id, _, _)| id != &user_id);
                list.push((user_id, name, Instant::now()));
            }
            Event::PresenceUpdate { user_id, presence } => {
                self.presences.insert(user_id, presence);
            }
            Event::RelationshipAdd(r) => {
                self.users.insert(r.user.id.clone(), r.user.clone());
                self.relationships.retain(|x| x.user.id != r.user.id);
                if r.kind == 3 && self.settings.notifications {
                    let n = self.display_name(&r.user, None);
                    self.notify("Friend request", &format!("{n} sent you a friend request."));
                }
                self.relationships.push(r);
            }
            Event::RelationshipRemove { user_id, kind } => {
                let removed_by_me = self.self_removed.remove(&user_id);
                if kind == 1 && self.on("RelationshipNotifier") && !removed_by_me {
                    if let Some(r) = self.relationships.iter().find(|r| r.user.id == user_id) {
                        let n = self.display_name(&r.user, None);
                        self.toast(format!("{n} removed you as a friend."), false);
                        self.notify("Ferrocord", &format!("{n} removed you as a friend."));
                    }
                }
                self.relationships.retain(|r| r.user.id != user_id);
            }
            Event::MemberList { guild_id, online, total, ops } => {
                let list = self.member_lists.entry(guild_id).or_default();
                list.online = online;
                list.total = total;
                for op in ops {
                    match op {
                        ListOp::Sync { start, items } => {
                            if list.items.len() < start + items.len() {
                                list.items.resize(start + items.len(), None);
                            }
                            for (i, it) in items.into_iter().enumerate() {
                                list.items[start + i] = Some(it);
                            }
                        }
                        ListOp::Insert { index, item } => {
                            if index <= list.items.len() {
                                list.items.insert(index, Some(item));
                            }
                        }
                        ListOp::Update { index, item } => {
                            if index < list.items.len() {
                                list.items[index] = Some(item);
                            }
                        }
                        ListOp::Delete { index } => {
                            if index < list.items.len() {
                                list.items.remove(index);
                            }
                        }
                        ListOp::Invalidate { start, end } => {
                            for i in start..=end.min(list.items.len().saturating_sub(1)) {
                                if i < list.items.len() {
                                    list.items[i] = None;
                                }
                            }
                        }
                    }
                }
                for it in list.items.iter().flatten() {
                    if let MemberItem::Member { user, presence, .. } = it {
                        self.users.entry(user.id.clone()).or_insert_with(|| user.clone());
                        self.presences.insert(user.id.clone(), presence.clone());
                    }
                }
            }
            Event::Profile(p) => {
                self.users.insert(p.user.id.clone(), p.user.clone());
                self.profiles.insert(p.user.id.clone(), p);
            }
            Event::UserFetched(u) => {
                self.users.insert(u.id.clone(), u);
            }
            Event::SingleMessage { key, message } => {
                if let Some(m) = &message {
                    self.users.insert(m.author.id.clone(), m.author.clone());
                }
                self.linked.insert(key, message);
            }
            Event::Raw { message_id, json } => {
                self.modal = Some(Modal::Text { title: format!("Raw message {message_id}"), body: json, mono: true });
            }
            Event::TranslatedDraft { channel_id, original, result } => {
                self.more.translating.remove(&channel_id);
                let unchanged = self.drafts.get(&channel_id).is_some_and(|d| d.text == original);
                match result {
                    Ok(text) if unchanged => {
                        if let Some(d) = self.drafts.get_mut(&channel_id) {
                            d.text = text;
                        }
                        self.more.translated.insert(channel_id.clone());
                        self.send_draft(&channel_id);
                    }
                    Ok(_) => self.toast("You changed the message while it was being translated, so it wasn't sent.", true),
                    Err(e) => self.toast(format!("Couldn't translate, so the message wasn't sent: {e}"), true),
                }
            }
            Event::Translated { message_id, text, from } => {
                self.translations.insert(message_id, (text, from));
            }
            Event::Reactors { message_id, emoji, users } => {
                for u in &users {
                    self.users.insert(u.id.clone(), u.clone());
                }
                self.reactors.insert((message_id, emoji), users);
            }
            Event::Sessions(s) => self.sessions = Some(s),
            Event::FriendInvites(i) => self.friend_invites = Some(i),
            Event::FileText { url, text } => {
                if self.copy_when_loaded.remove(&url) {
                    ctx.copy_text(text.clone());
                    self.toast("Copied file contents.", false);
                }
                self.file_texts.insert(url, text);
            }
            Event::Dearrow { video_id, title } => {
                self.dearrow.insert(video_id, title);
            }
            Event::GuildMemberUpdate { guild_id, user_id, roles, nick } => {
                let _ = nick;
                if user_id == self.me_id() {
                    if let Some(g) = self.guilds.iter_mut().find(|g| g.id == guild_id) {
                        g.my_roles = Some(roles);
                    }
                }
            }
            Event::DmOpened(id) => {
                self.selected_guild = None;
                self.select_channel(id);
            }
            Event::CommandIndex { key, index } => {
                self.command_index.insert(key, index);
            }
            Event::InteractionDone { nonce } => {
                self.pending_cmds.remove(&nonce);
            }
            Event::InteractionFailed { nonce, reason } => self.interaction_failed(&nonce, reason),
            Event::InteractionModal(v) => self.open_bot_form(&v),
            // Already handled by `state::apply_event`.
            Event::ThreadUpsert { .. }
            | Event::ThreadDelete { .. }
            | Event::ThreadSync { .. }
            | Event::ThreadMember { .. }
            | Event::ThreadMemberCount { .. }
            | Event::PinsChanged { .. }
            | Event::Acked { .. }
            | Event::GuildExpressions { .. }
            | Event::RoleUpsert { .. }
            | Event::RoleDelete { .. }
            | Event::ChannelNotify { .. }
            | Event::Rest { .. } => {}
            Event::VoiceState(vs) => self.on_voice_state(vs),
            Event::Voice(e) => self.on_voice_event(e),
            Event::Autocomplete { nonce, choices } => {
                if let Some(a) = &mut self.autocomplete {
                    if a.nonce == nonce {
                        a.choices = choices;
                    }
                }
            }
        }
    }

    fn on_ready(&mut self, r: backend::ReadyData) {
        self.status.clear();
        if self.ready_after.is_none() {
            self.ready_after = Some(self.start_time.elapsed());
        }
        self.users.insert(r.me.id.clone(), r.me.clone());
        for dm in &r.dms {
            for u in &dm.recipients {
                self.users.insert(u.id.clone(), u.clone());
            }
        }
        for rel in &r.relationships {
            self.users.insert(rel.user.id.clone(), rel.user.clone());
        }
        self.known_guilds = r.guilds.iter().map(|g| g.id.clone()).collect();
        self.me = Some(r.me);
        self.guilds = r.guilds;
        self.dms = r.dms;
        self.read = r.read_states;
        self.relationships = r.relationships;
        self.presences = r.presences;
        self.folders = r.folders;
        self.mutes = r.mutes;
        for log in self.logs.values_mut() {
            log.loaded = false; // refetch to fill any gap while disconnected
        }
        self.subscribed.clear();
        let first = !self.ready;
        self.ready = true;
        if first {
            if self.on("KeepCurrentChannel") {
                if let Some(c) = self.settings.last_channel.clone() {
                    let g = self.settings.last_guild.clone();
                    let exists = match &g {
                        Some(g) => self.guild(g).is_some_and(|gg| gg.channels.iter().chain(&gg.threads).any(|x| x.id == c)),
                        None => self.dms.iter().any(|d| d.id == c),
                    };
                    if exists {
                        self.selected_guild = g;
                        self.selected_channel = Some(c);
                    }
                }
            }
        } else if let Some(g) = &self.selected_guild {
            if !self.guilds.iter().any(|x| &x.id == g) {
                self.selected_guild = None;
                self.selected_channel = None;
            }
        }
        self.send_presence();
    }

    fn on_message(&mut self, m: Message, ctx: &egui::Context) {
        self.users.insert(m.author.id.clone(), m.author.clone());
        if m.interaction.is_some() || m.flags & FLAG_LOADING != 0 {
            self.bot_replied(&m.channel_id);
        }
        let me = self.me_id().to_owned();
        let from_me = m.author.id == me;
        let my_roles: Vec<String> = m
            .guild_id
            .as_deref()
            .and_then(|g| self.guild(g))
            .and_then(|g| g.my_roles.clone())
            .unwrap_or_default();
        let suppress = m.guild_id.as_ref().is_some_and(|g| self.mutes.suppress_everyone.contains(g));
        let mentions_me = !from_me
            && (m.mentions.iter().any(|u| u.id == me)
                || m.mention_roles.iter().any(|r| my_roles.contains(r))
                || (m.mention_everyone && !suppress));
        let cid = m.channel_id.clone();

        if let Some(list) = self.typing.get_mut(&cid) {
            list.retain(|(id, _, _)| id != &m.author.id);
        }

        match self.find_channel_mut(&cid) {
            Some(ch) => {
                ch.last_message_id = Some(m.id.clone());
                if ch.is_thread() {
                    ch.message_count += 1;
                    ch.joined |= from_me; // writing in a thread joins it
                }
            }
            None => {
                if m.guild_id.is_none() {
                    self.dms.insert(
                        0,
                        Channel {
                            id: cid.clone(),
                            kind: CH_DM,
                            recipients: vec![m.author.clone()],
                            last_message_id: Some(m.id.clone()),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        let is_dm = m.guild_id.is_none() && self.dms.iter().any(|c| c.id == cid);
        if let Some(i) = self.dms.iter().position(|c| c.id == cid) {
            let ch = self.dms.remove(i);
            self.dms.insert(0, ch);
        }

        let viewing = self.on_screen(&cid) && self.window_focused;
        let rs = self.read.entry(cid.clone()).or_default();
        if from_me {
            rs.last_read = snowflake(&m.id);
            rs.mentions = 0;
        } else if (mentions_me || is_dm) && !viewing {
            rs.mentions += 1;
        }

        // Desktop notification.
        if !from_me && !viewing && self.settings.notifications && m.flags & FLAG_SILENT == 0 && !self.is_blocked(&m.author.id) {
            let guild_muted = m.guild_id.as_deref().is_some_and(|g| self.guild_muted(g));
            let ch_muted = self.channel_muted(&cid);
            let level = match self.find_channel(&cid) {
                // A thread you aren't in only tells you about mentions.
                Some(t) if t.is_thread() && !t.joined => 1,
                Some(ch) => self.notify_level(ch),
                None => 1,
            };
            let asked = level == 0 || (level == 1 && mentions_me);
            let wanted = if is_dm { self.settings.notify_all_dms && !ch_muted } else { asked && !guild_muted && !ch_muted };
            let one_ping = is_dm && self.on("OnePingPerDM") && self.notified_dms.contains(&cid);
            if wanted && !one_ping {
                let who = self.display_name(&m.author, m.nick.as_deref());
                let title = match m.guild_id.as_deref().and_then(|g| self.guild(g)) {
                    Some(g) => {
                        let chn = g.channels.iter().chain(&g.threads).find(|c| c.id == cid).map(|c| c.name.clone()).unwrap_or_default();
                        format!("{who} (#{chn}, {})", g.name)
                    }
                    None => who,
                };
                let body = if m.content.is_empty() { "Sent an attachment".to_owned() } else { m.content.clone() };
                self.notify(&title, &body);
                if is_dm {
                    self.notified_dms.insert(cid.clone());
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
            }
        }

        // ValidUser / ValidReply lookups happen when drawn.
        if let Some(log) = self.logs.get_mut(&cid) {
            if log.loaded && !log.detached && !log.messages.iter().any(|x| x.id == m.id) {
                log.messages.push(m);
                if log.messages.len() > 400 {
                    log.messages.drain(..100);
                    log.reached_start = false;
                }
            }
        }
    }

    pub fn notify(&self, title: &str, body: &str) {
        let x = &self.settings.extra;
        if self.demo || !self.settings.notifications || (x.streamer_mode && x.streamer_no_notifications) {
            return;
        }
        let (t, b) = (title.to_owned(), super::widgets::truncate(body, 200));
        std::thread::spawn(move || {
            let _ = notify_rust::Notification::new().appname("Ferrocord").summary(&t).body(&b).show();
        });
    }

    pub fn send_presence(&self) {
        let status = if self.idle && self.settings.status == "online" { "idle".to_owned() } else { self.settings.status.clone() };
        let activity = if self.on("CustomRPC") && self.activity_on {
            let a = &self.settings.options.custom_activity;
            Some((a.kind, a.name.clone(), a.details.clone(), a.state.clone()))
        } else {
            // A registered game that is running shows as "Playing ...".
            self.more.playing.clone().map(|name| (0, name, String::new(), String::new()))
        };
        self.send(Command::Presence { status, afk: self.idle, activity });
    }

    // ---------------------------------------------------------------------
    // Per-frame upkeep
    // ---------------------------------------------------------------------

    pub fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.window_focused = ctx.input(|i| i.focused);
        self.toasts.retain(|t| now.duration_since(t.at) < Duration::from_secs(6));
        self.expire_pending();
        for list in self.typing.values_mut() {
            list.retain(|(_, _, t)| now.duration_since(*t) < Duration::from_secs(10));
        }
        if !self.toasts.is_empty() || !self.pending_cmds.is_empty() || self.typing.values().any(|l| !l.is_empty()) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        // Registered games: look at what's running every 15 seconds.
        let x = &self.settings.extra;
        if !self.demo && self.ready && x.share_games && !x.games.is_empty() {
            if self.more.games_checked.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(15)) {
                self.more.games_checked = Some(now);
                let found = crate::games::detect(&x.games, &crate::games::running()).map(|g| g.name.clone());
                if found != self.more.playing {
                    self.more.playing = found;
                    self.send_presence();
                }
            }
            ctx.request_repaint_after(Duration::from_secs(15));
        } else if self.more.playing.take().is_some() {
            self.send_presence();
        }

        // Idle detection (CustomIdle changes the delay).
        let active = ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving());
        if active {
            self.last_input = now;
            if self.idle {
                self.idle = false;
                self.send_presence();
            }
        } else if !self.idle && self.ready {
            let minutes = if self.on("CustomIdle") { self.settings.options.custom_idle_minutes.max(1) } else { 10 };
            let limit = Duration::from_secs(minutes as u64 * 60);
            if now.duration_since(self.last_input) >= limit {
                self.idle = true;
                self.send_presence();
            } else {
                ctx.request_repaint_after(limit - now.duration_since(self.last_input) + Duration::from_millis(50));
            }
        }

        if self.settings_dirty {
            self.settings_dirty = false;
            self.settings.open_folders = self.open_folders.iter().cloned().collect();
            self.settings.collapsed_categories = self.collapsed.iter().cloned().collect();
            if !self.demo {
                self.settings.save();
            }
        }
    }

    // ---------------------------------------------------------------------
    // Navigation
    // ---------------------------------------------------------------------

    pub fn select_channel(&mut self, id: String) {
        let key = self.selected_guild.clone().unwrap_or_else(|| "@home".into());
        self.last_channel.insert(key, id.clone());
        self.selected_channel = Some(id);
        self.quick_reply = None;
        self.editing = None;
        self.remember_location();
        self.arrive();
    }

    /// Catch up with a change of channel, however it happened: where unread starts,
    /// and the thread panel that was open here.
    pub fn arrive(&mut self) {
        if self.at == self.selected_channel {
            return;
        }
        if let Some(old) = std::mem::replace(&mut self.at, self.selected_channel.clone()) {
            match self.more.side.take() {
                Some(side) => drop(self.sides.insert(old, side)),
                None => drop(self.sides.remove(&old)),
            }
        }
        self.more.side = None;
        self.more.composer = None;
        self.more.popover = None;
        self.emoji_picker = None;
        if let Some(id) = self.selected_channel.clone() {
            self.mark_opened(&id);
            let side = self.sides.get(&id).cloned();
            self.more.side = side.filter(|s| match s {
                super::state::Side::Thread(t) => self.find_channel(t).is_some(),
                _ => true,
            });
        }
    }

    pub fn select_guild(&mut self, id: Option<String>) {
        self.selected_guild = id.clone();
        let key = id.clone().unwrap_or_else(|| "@home".into());
        self.selected_channel = self.last_channel.get(&key).cloned().or_else(|| match &id {
            Some(gid) => self.guild(gid).and_then(|g| {
                self.sidebar_order(g)
                    .into_iter()
                    .flat_map(|(_, chans)| chans)
                    .find(|(c, visible)| *visible && c.is_text_like())
                    .map(|(c, _)| c.id)
            }),
            None => None,
        });
        self.editing = None;
        self.remember_location();
    }

    fn remember_location(&mut self) {
        if self.on("KeepCurrentChannel") {
            self.settings.last_guild = self.selected_guild.clone();
            self.settings.last_channel = self.selected_channel.clone();
            self.settings_dirty = true;
        }
    }

    pub fn add_files(&mut self, files: Vec<Upload>) {
        // A forum post being written takes the files.
        if let Some(form) = self.open_post() {
            form.files.extend(files);
            form.files.truncate(10);
            return;
        }
        let Some(cid) = self.composer_channel() else { return };
        let draft = self.drafts.entry(cid).or_default();
        for f in files {
            if draft.files.len() < 10 {
                draft.files.push(f);
            }
        }
    }

    // ---------------------------------------------------------------------
    // Sending
    // ---------------------------------------------------------------------

    /// Apply the outgoing-text plugins (TextReplace, ClearURLs, SendTimestamps).
    /// Turn `:shortcode:` into the emoji, like Discord's message box does.
    /// This server's custom emoji become `<:name:id>`; skin tones like
    /// `:thumbsup::skin-tone-3:` work too. Code spans are left alone.
    pub fn convert_shortcodes(&self, text: &str) -> String {
        let guild = self.current_guild();
        let mut out = String::with_capacity(text.len());
        for (k, part) in text.split('`').enumerate() {
            if k > 0 {
                out.push('`');
            }
            if k % 2 == 1 {
                out.push_str(part);
                continue;
            }
            let part = replace_shortcodes(part, |name| {
                let e = guild.and_then(|g| g.emojis.iter().find(|e| e.name == name))?;
                Some(format!("<{}:{}:{}>", if e.animated { "a" } else { "" }, e.name, e.id))
            });
            out.push_str(&self.convert_mentions(&part, guild));
        }
        out
    }

    /// `@username`, `@role` and `#channel` typed (or picked from the suggestions)
    /// become real mentions, like Discord's message box. Unknown names stay as text.
    fn convert_mentions(&self, text: &str, guild: Option<&Guild>) -> String {
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new(r"(^|[\s(])([@#])([\p{L}\p{N}_.\-]{1,100})").unwrap());
        let channel_users: Vec<&User> = self
            .selected_channel
            .as_deref()
            .and_then(|id| self.find_channel(id))
            .map(|ch| ch.recipients.iter().collect())
            .unwrap_or_default();
        RE.replace_all(text, |caps: &regex::Captures| {
            let (lead, sigil, name) = (&caps[1], &caps[2], &caps[3]);
            let whole = caps[0].to_owned();
            if sigil == "#" {
                return match guild.and_then(|g| g.channels.iter().chain(&g.threads).find(|c| c.kind != CH_CATEGORY && c.name == name)) {
                    Some(c) => format!("{lead}<#{}>", c.id),
                    None => whole,
                };
            }
            if name == "everyone" || name == "here" {
                return whole;
            }
            let lower = name.to_lowercase();
            let user = channel_users
                .iter()
                .copied()
                .chain(self.users.values())
                .find(|u| u.username.to_lowercase() == lower);
            if let Some(u) = user {
                return format!("{lead}<@{}>", u.id);
            }
            match guild.and_then(|g| g.roles.iter().find(|r| r.name == name && r.name != "@everyone")) {
                Some(r) => format!("{lead}<@&{}>", r.id),
                None => whole,
            }
        })
        .into_owned()
    }

    pub fn transform_outgoing(&self, text: &str) -> String {
        let mut t = self.convert_shortcodes(text);
        if self.on("TextReplace") {
            for rule in &self.settings.options.text_replace {
                if rule.find.is_empty() {
                    continue;
                }
                if rule.regex {
                    if let Ok(re) = regex::Regex::new(&rule.find) {
                        t = re.replace_all(&t, rule.replace.as_str()).into_owned();
                    }
                } else {
                    t = t.replace(&rule.find, &rule.replace);
                }
            }
        }
        if self.on("ClearURLs") {
            t = clear_urls(&t);
        }
        if self.on("SendTimestamps") {
            t = send_timestamps(&t);
        }
        t
    }

    pub fn send_draft(&mut self, channel_id: &str) {
        let Some(draft) = self.drafts.get(channel_id) else { return };
        if draft.text.starts_with('/') {
            let (text, files) = (draft.text.trim().to_owned(), draft.files.clone());
            match self.run_slash(channel_id, &text, &files) {
                Some(Ok(())) => {
                    if let Some(d) = self.drafts.get_mut(channel_id) {
                        d.text.clear();
                        d.files.clear();
                    }
                    if let Some(log) = self.logs.get_mut(channel_id) {
                        log.scroll_to_bottom = true;
                    }
                    return;
                }
                Some(Err(e)) => {
                    self.toast(e, true);
                    return;
                }
                None => {}
            }
        }
        // Translate plugin: put the text through the translator first, then come back here.
        if self.on("Translate") && self.settings.options.translate_auto && !self.demo {
            let text = self.drafts.get(channel_id).map(|d| d.text.clone()).unwrap_or_default();
            if !text.trim().is_empty() && !self.more.translated.remove(channel_id) {
                if self.more.translating.insert(channel_id.to_owned()) {
                    let o = &self.settings.options;
                    self.send(Command::TranslateDraft { channel_id: channel_id.to_owned(), text, source: o.translate_sent_source.clone(), target: o.translate_sent_target.clone() });
                }
                return;
            }
        }
        let Some(draft) = self.drafts.get_mut(channel_id) else { return };
        let mut text = draft.text.trim().to_owned();
        let files = std::mem::take(&mut draft.files);
        if text.is_empty() && files.is_empty() {
            return;
        }
        let mut silent = draft.silent;
        if let Some(rest) = text.strip_prefix("@silent ") {
            text = rest.to_owned();
            silent = true;
        }
        let reply = draft.reply.take().map(|r| (r.message_id, r.ping));
        draft.text.clear();
        let text = self.transform_outgoing(&text);
        let files = if self.on("AnonymiseFileNames") {
            files.into_iter().map(|mut f| {
                f.name = anonymise(&f.name);
                f
            }).collect()
        } else {
            files
        };
        self.last_typing_sent = None;
        self.quick_reply = None;
        self.send(Command::Send { channel_id: channel_id.to_owned(), content: text, reply, silent, files });
        if let Some(log) = self.logs.get_mut(channel_id) {
            if log.detached {
                log.loaded = false; // jump back to the present after sending
            }
            log.scroll_to_bottom = true;
        }
    }

    pub fn typing_tick(&mut self, channel_id: &str) {
        if self.on("SilentTyping") || self.demo {
            return;
        }
        let due = self.last_typing_sent.is_none_or(|t| t.elapsed() > Duration::from_secs(8));
        if due {
            self.last_typing_sent = Some(Instant::now());
            self.send(Command::Typing { channel_id: channel_id.to_owned() });
        }
    }

    // ---------------------------------------------------------------------
    // Actions
    // ---------------------------------------------------------------------

    pub fn apply_action(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            Action::SelectGuild(g) => {
                self.settings_open = None;
                self.select_guild(g);
            }
            Action::SelectChannel(c) => self.select_channel(c),
            Action::OpenDmWith(user_id) => {
                self.popout = None;
                let existing = self
                    .dms
                    .iter()
                    .find(|d| d.kind == CH_DM && d.recipients.first().is_some_and(|u| u.id == user_id))
                    .map(|d| d.id.clone());
                match existing {
                    Some(id) => {
                        self.selected_guild = None;
                        self.select_channel(id);
                    }
                    None => self.send(Command::OpenDm { user_id }),
                }
            }
            Action::Cmd(c) => self.send(c),
            Action::OpenProfile { user_id, guild_id, anchor } => {
                if !self.profiles.contains_key(&user_id) || guild_id.is_some() {
                    self.send(Command::FetchProfile { user_id: user_id.clone(), guild_id: guild_id.clone() });
                }
                self.popout = Some(Popout { user_id, guild_id, anchor, note: String::new() });
            }
            Action::ClosePopout => self.popout = None,
            Action::OpenModal(m) => self.modal = Some(m),
            Action::CloseModal => self.modal = None,
            Action::Toast(t) => self.toast(t, false),
            Action::Copy(text, what) => {
                ctx.copy_text(text);
                self.toast(format!("Copied {what}."), false);
            }
            Action::OpenUrl(url) => self.open_url(url, ctx),
            Action::ToggleCategory(id) => {
                if !self.collapsed.remove(&id) {
                    self.collapsed.insert(id);
                }
                self.settings_dirty = true;
            }
            Action::ToggleFolder(id) => {
                if !self.open_folders.remove(&id) {
                    self.open_folders.insert(id);
                }
                self.settings_dirty = true;
            }
            Action::Reply(m) => {
                let ping = !self.on("NoReplyMention") && m.author.id != self.me_id();
                let name = self.display_name(&m.author, m.nick.as_deref());
                let d = self.drafts.entry(m.channel_id.clone()).or_default();
                d.reply = Some(ReplyTarget { message_id: m.id, author_id: m.author.id, author_name: name, ping });
                self.editing = None;
            }
            Action::StartEdit(m) => self.editing = Some((m.id, m.content)),
            Action::CancelEdit => self.editing = None,
            Action::SaveEdit(cid) => {
                if let Some((mid, text)) = self.editing.take() {
                    let text = self.transform_outgoing(text.trim());
                    if text.is_empty() {
                        let preview = text.clone();
                        self.modal = Some(Modal::ConfirmDelete { channel_id: cid, message_id: mid, preview });
                    } else {
                        self.send(Command::Edit { channel_id: cid, message_id: mid, content: text });
                    }
                }
            }
            Action::Delete { channel_id, message_id } => {
                self.modal = None;
                self.send(Command::Delete { channel_id, message_id });
            }
            Action::React { channel_id, message_id, emoji, add } => {
                self.send(Command::React { channel_id, message_id, emoji, add });
            }
            Action::OpenSettings(page) => {
                self.popout = None;
                self.settings_open = Some(page);
                match page {
                    SettingsPage::Devices => self.send(Command::FetchSessions),
                    SettingsPage::FriendInvites => self.send(Command::FetchFriendInvites),
                    // Re-list audio devices (something may have been plugged in).
                    SettingsPage::Voice => self.audio_devices = None,
                    _ => {}
                }
            }
            Action::MarkGuildRead(gid) => {
                let mut acks = Vec::new();
                if let Some(g) = self.guild(&gid) {
                    for ch in g.channels.iter().chain(&g.threads).filter(|c| c.is_text_like()) {
                        if self.is_unread(ch) || self.mentions(&ch.id) > 0 {
                            acks.push((ch.id.clone(), ch.last_message().to_string()));
                        }
                    }
                }
                self.mark_read(acks);
            }
            Action::MarkChannelRead(cid) => {
                if let Some(ch) = self.find_channel(&cid) {
                    let acks = vec![(cid.clone(), ch.last_message().to_string())];
                    self.mark_read(acks);
                }
            }
            Action::MarkAllRead => {
                let mut acks = Vec::new();
                for ch in self.guilds.iter().flat_map(|g| g.channels.iter().chain(&g.threads)).chain(self.dms.iter()) {
                    if ch.is_text_like() && (self.is_unread(ch) || self.mentions(&ch.id) > 0) {
                        acks.push((ch.id.clone(), ch.last_message().to_string()));
                    }
                }
                if acks.is_empty() {
                    self.toast("Nothing unread.", false);
                }
                self.mark_read(acks);
            }
            Action::MuteGuild(gid, muted) => {
                self.mutes.guilds.retain(|g| g != &gid);
                if muted {
                    self.mutes.guilds.push(gid.clone());
                }
                let suppress = self.mutes.suppress_everyone.contains(&gid);
                self.send(Command::GuildSettings { guild_id: gid, muted, suppress_everyone: suppress });
            }
            Action::PinDm(cid, pin) => {
                self.settings.pinned_dms.retain(|c| c != &cid);
                if pin {
                    self.settings.pinned_dms.push(cid);
                }
                self.settings_dirty = true;
            }
            Action::CloseDm(cid) => {
                self.self_removed.insert(cid.clone());
                self.dms.retain(|d| d.id != cid);
                if self.selected_channel.as_deref() == Some(&cid) {
                    self.selected_channel = None;
                }
                self.send(Command::CloseDm { channel_id: cid });
            }
            Action::SetStatus(s) => {
                self.settings.status = s;
                self.settings_dirty = true;
                self.send_presence();
            }
            Action::SignOut => {} // handled by the app shell
            Action::InsertText(t) => {
                if let Some((_, text)) = &mut self.editing {
                    text.push_str(&t);
                } else if let Some(form) = self.open_post() {
                    form.text.push_str(&t);
                } else if let Some(cid) = self.composer_channel() {
                    let d = self.drafts.entry(cid).or_default();
                    if !d.text.is_empty() && !d.text.ends_with(' ') {
                        d.text.push(' ');
                    }
                    d.text.push_str(&t);
                }
            }
            Action::Mention(user_id) => {
                self.apply_action(Action::InsertText(format!("<@{user_id}> ")), ctx);
            }
            Action::JumpToPresent(cid) => {
                if let Some(log) = self.logs.get_mut(&cid) {
                    if log.detached {
                        log.loaded = false;
                        log.detached = false;
                    }
                    log.scroll_to_bottom = true;
                }
            }
            Action::JumpToStart(cid) => {
                let log = self.logs.entry(cid.clone()).or_default();
                log.loading = true;
                self.send(Command::LoadMessages { channel_id: cid, before: None, after: Some("0".into()) });
            }
            Action::LoadOlder(cid) => {
                let log = self.logs.entry(cid.clone()).or_default();
                if !log.loading && !log.reached_start {
                    log.loading = true;
                    let before = log.messages.first().map(|m| m.id.clone());
                    self.send(Command::LoadMessages { channel_id: cid, before, after: None });
                }
            }
            Action::LoadNewer(cid) => {
                let log = self.logs.entry(cid.clone()).or_default();
                if !log.loading && log.detached {
                    log.loading = true;
                    let after = log.messages.last().map(|m| m.id.clone());
                    self.send(Command::LoadMessages { channel_id: cid, before: None, after });
                }
            }
            Action::Translate(m) => {
                if self.translations.remove(&m.id).is_none() {
                    let (source, target) = (self.settings.options.translate_source.clone(), self.settings.options.translate_target.clone());
                    self.send(Command::Translate { message_id: m.id, text: m.content, source, target });
                }
            }
            Action::ViewRaw(m) => {
                if self.demo {
                    self.modal = Some(Modal::Text { title: "Raw message".into(), body: m.content, mono: true });
                } else {
                    self.send(Command::FetchRaw { channel_id: m.channel_id, message_id: m.id });
                }
            }
            Action::ToggleHideMedia(id) => {
                if !self.hidden_media.remove(&id) {
                    self.hidden_media.insert(id);
                }
            }
            Action::RevealSpoiler { message_id, index, all } => {
                if all {
                    for i in 0..64 {
                        self.revealed_spoilers.insert((message_id.clone(), i));
                    }
                } else {
                    self.revealed_spoilers.insert((message_id, index));
                }
            }
            Action::RevealImage(url) => {
                self.revealed_images.insert(url);
            }
            Action::Relationship { user_id, accept } => {
                if !accept {
                    self.self_removed.insert(user_id.clone());
                }
                self.send(Command::Relationship { user_id, accept });
            }
            Action::AddFiles(f) => self.add_files(f),
            Action::PickFiles => {
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let picked = rfd::FileDialog::new().set_title("Upload files").pick_files().unwrap_or_default();
                    let files: Vec<Upload> = picked
                        .into_iter()
                        .filter_map(|p| {
                            let bytes = std::fs::read(&p).ok()?;
                            let name = p.file_name()?.to_string_lossy().into_owned();
                            Some(Upload { name, bytes })
                        })
                        .collect();
                    let _ = tx.send(files);
                    ctx.request_repaint();
                });
                self.pending_files = Some(rx);
            }
            Action::FriendsTab(t) => {
                self.selected_guild = None;
                self.selected_channel = None;
                self.friends_tab = t;
            }
            Action::OpenEmojiPicker { target, tab, message, anchor } => {
                // The same button again closes it.
                let again = self.emoji_picker.as_ref().is_some_and(|p| p.tab == tab && p.target == target && target == PickerTarget::Composer);
                self.emoji_picker = (!again).then(|| EmojiPicker { target, tab, message, anchor, search: String::new() });
            }
            Action::Do(what) => self.run(what),
            Action::CloseEmojiPicker => self.emoji_picker = None,
            Action::CopyFileText(url) => match self.file_texts.get(&url) {
                Some(t) => {
                    ctx.copy_text(t.clone());
                    self.toast("Copied file contents.", false);
                }
                None => {
                    self.copy_when_loaded.insert(url.clone());
                    self.send(Command::FetchText { url });
                }
            },
            Action::Download { url, filename } => {
                if self.on("DirectFileDownload") {
                    self.send(Command::Download { url, filename });
                } else {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
            }
            Action::SetPlugin(name, on) => {
                self.settings.plugins.insert(name.clone(), on);
                self.settings_dirty = true;
                if name == "CustomRPC" || name == "CustomIdle" {
                    self.send_presence();
                }
            }
            Action::ToggleActivity => {
                self.activity_on = !self.activity_on;
                self.send_presence();
            }
            Action::SetNickname(user_id, nick) => {
                let o = self.settings.user_overrides.entry(user_id).or_default();
                o.nickname = nick;
                self.settings_dirty = true;
                self.modal = None;
            }
            Action::ToggleMembers => self.show_members = !self.show_members,
            Action::SendDraft(cid) => self.send_draft(&cid),
            Action::FetchOnce(key, cmd) => self.fetch_once(key, cmd),
            Action::Component { message, kind, custom_id, values } => self.press_component(&message, kind, &custom_id, values),
            Action::DismissMessage { channel_id, message_id } => {
                if let Some(log) = self.logs.get_mut(&channel_id) {
                    log.messages.retain(|m| m.id != message_id);
                }
            }
            Action::JoinVoice(id) => self.join_voice(&id),
            Action::LeaveVoice => self.leave_voice(),
            Action::ToggleMute => self.toggle_mute(),
            Action::ToggleDeaf => self.toggle_deaf(),
            Action::ToggleStream => self.toggle_stream(),
            Action::SetUserVolume(id, v) => {
                self.settings.voice.user_volumes.insert(id, v);
                self.settings_dirty = true;
                if !self.demo {
                    self.send(Command::VoicePrefs(self.settings.voice.clone()));
                }
            }
            Action::SidebarWidth(w) => {
                self.settings.sidebar_width = w;
                self.settings_dirty = true;
            }
            Action::GoBack | Action::GoForward => {
                let to = if matches!(a, Action::GoBack) { self.history.back() } else { self.history.forward() };
                if let Some(place) = to {
                    self.settings_open = None;
                    self.selected_guild = place.guild;
                    self.selected_channel = place.channel;
                    self.editing = None;
                }
            }
            Action::OpenInvite(guild_id, channel_id) => self.open_invite(guild_id, channel_id),
            Action::Typing(cid) => self.typing_tick(&cid),
            Action::QuickReply(i) => self.quick_reply = i,
            Action::TogglePreview => self.preview_open = !self.preview_open,
            Action::ToggleDearrow(id) => {
                if !self.dearrow_original.remove(&id) {
                    self.dearrow_original.insert(id);
                }
            }
        }
    }

    /// The new forum post being written, when that's what is on screen.
    fn open_post(&mut self) -> Option<&mut super::state::ForumUi> {
        if self.more.side.is_some() {
            return None;
        }
        let id = self.selected_channel.as_ref()?;
        self.more.forums.get_mut(id).filter(|f| f.composing)
    }

    pub fn mark_read(&mut self, acks: Vec<(String, String)>) {
        for (c, m) in &acks {
            let rs = self.read.entry(c.clone()).or_default();
            rs.last_read = snowflake(m);
            rs.mentions = 0;
            self.notified_dms.remove(c);
        }
        if !acks.is_empty() {
            self.send(Command::AckBulk(acks));
        }
    }

    /// Open a link, honouring OpenInApp and the "leaving Ferrocord" check (AlwaysTrust).
    pub fn open_url(&mut self, url: String, ctx: &egui::Context) {
        let url = if self.on("OpenInApp") { open_in_app(&url).unwrap_or(url) } else { url };
        if let Some(code) = super::state::invite_code(&url) {
            self.run(super::net::Do::InviteInfo(code.clone()));
            self.modal = Some(Modal::AcceptInvite(code));
            return;
        }
        // Discord message links open inside the app.
        if let Some((_, c, m)) = message_link_ids(&url) {
            self.jump(c, m);
            return;
        }
        if let Some((g, c)) = parse_message_link(&url) {
            if g == "@me" {
                self.selected_guild = None;
            } else if self.guild(&g).is_some() {
                self.selected_guild = Some(g);
            }
            self.select_channel(c);
            return;
        }
        let domain = url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_lowercase();
        let trusted_builtin = ["discord.com", "discord.gg", "discordapp.com", "cdn.discordapp.com", "media.discordapp.net"]
            .iter()
            .any(|d| domain == *d || domain.ends_with(&format!(".{d}")));
        let app_link = !url.starts_with("http");
        if self.on("AlwaysTrust") || trusted_builtin || app_link || self.trusted_domains.contains(&domain) {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        } else {
            self.modal = Some(Modal::LinkConfirm(url));
        }
    }
}

/// https://discord.com/channels/<guild|@me>/<channel>[/<message>]
pub fn parse_message_link(url: &str) -> Option<(String, String)> {
    let rest = url
        .strip_prefix("https://discord.com/channels/")
        .or_else(|| url.strip_prefix("https://canary.discord.com/channels/"))
        .or_else(|| url.strip_prefix("https://ptb.discord.com/channels/"))
        .or_else(|| url.strip_prefix("https://discordapp.com/channels/"))?;
    let mut parts = rest.split('/');
    let g = parts.next()?.to_owned();
    let c = parts.next()?.split(['?', '#']).next()?.to_owned();
    if c.is_empty() { None } else { Some((g, c)) }
}

pub fn message_link_ids(url: &str) -> Option<(String, String, String)> {
    let rest = url
        .strip_prefix("https://discord.com/channels/")
        .or_else(|| url.strip_prefix("https://canary.discord.com/channels/"))
        .or_else(|| url.strip_prefix("https://ptb.discord.com/channels/"))?;
    let mut parts = rest.split('/');
    let g = parts.next()?.to_owned();
    let c = parts.next()?.to_owned();
    let m: String = parts.next()?.chars().take_while(|c| c.is_ascii_digit()).collect();
    if m.is_empty() { None } else { Some((g, c, m)) }
}

/// Spotify / Steam web links → their desktop app links.
fn open_in_app(url: &str) -> Option<String> {
    if let Some(rest) = url.strip_prefix("https://open.spotify.com/") {
        let path: Vec<&str> = rest.split('?').next()?.split('/').filter(|s| !s.is_empty() && !s.starts_with("intl-")).collect();
        if path.len() >= 2 {
            return Some(format!("spotify:{}:{}", path[0], path[1]));
        }
    }
    if url.starts_with("https://store.steampowered.com/") || url.starts_with("https://steamcommunity.com/") {
        return Some(format!("steam://openurl/{url}"));
    }
    None
}

/// Remove common tracking parameters from every link in `text`.
pub fn clear_urls(text: &str) -> String {
    const EXACT: &[&str] = &["fbclid", "gclid", "dclid", "msclkid", "mc_eid", "igshid", "si", "ref_src", "ref_url", "_hsenc", "_hsmi", "yclid", "spm", "share_id", "feature", "pp"];
    text.split(' ')
        .map(|word| {
            if !(word.starts_with("http://") || word.starts_with("https://")) || !word.contains('?') {
                return word.to_owned();
            }
            let (base, query) = word.split_once('?').unwrap();
            let (query, frag) = match query.split_once('#') {
                Some((q, f)) => (q, Some(f)),
                None => (query, None),
            };
            let kept: Vec<&str> = query
                .split('&')
                .filter(|kv| {
                    let k = kv.split('=').next().unwrap_or("").to_lowercase();
                    !(k.starts_with("utm_") || EXACT.contains(&k.as_str()))
                })
                .collect();
            let mut out = base.to_owned();
            if !kept.is_empty() {
                out.push('?');
                out.push_str(&kept.join("&"));
            }
            if let Some(f) = frag {
                out.push('#');
                out.push_str(f);
            }
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `<t:15:30>` or `<t:2026-12-24 18:00>` → `<t:UNIX:t>` / `<t:UNIX:f>`, in local time.
pub fn send_timestamps(text: &str) -> String {
    use chrono::TimeZone;
    let re = regex::Regex::new(r"<t:([^>:]+(?::\d{2})?(?: ?[ap]m)?)>").unwrap();
    re.replace_all(text, |c: &regex::Captures| {
        let raw = c[1].trim().to_owned();
        if raw.chars().all(|ch| ch.is_ascii_digit()) {
            return c[0].to_owned(); // already a unix timestamp
        }
        let now = chrono::Local::now();
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&raw, "%Y-%m-%d %H:%M") {
            if let Some(t) = chrono::Local.from_local_datetime(&dt).single() {
                return format!("<t:{}:f>", t.timestamp());
            }
        }
        for fmt in ["%H:%M", "%I:%M%p", "%I:%M %p", "%I%p"] {
            if let Ok(t) = chrono::NaiveTime::parse_from_str(&raw.to_uppercase(), fmt) {
                if let Some(dt) = chrono::Local.from_local_datetime(&now.date_naive().and_time(t)).single() {
                    return format!("<t:{}:t>", dt.timestamp());
                }
            }
        }
        c[0].to_owned()
    })
    .into_owned()
}

/// AnonymiseFileNames: random 7-letter name, same extension.
pub fn anonymise(name: &str) -> String {
    let ext = std::path::Path::new(name).extension().and_then(|e| e.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7)
        ^ (name.len() as u64).wrapping_mul(0x9E3779B97F4A7C15);
    let chars = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut s = String::new();
    for _ in 0..7 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        s.push(chars[(seed % chars.len() as u64) as usize] as char);
    }
    let spoiler = if name.starts_with("SPOILER_") { "SPOILER_" } else { "" };
    format!("{spoiler}{s}{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_urls_strips_trackers_only() {
        let t = clear_urls("see https://x.com/a?utm_source=tw&id=5&fbclid=abc#top ok");
        assert_eq!(t, "see https://x.com/a?id=5#top ok");
        assert_eq!(clear_urls("https://youtu.be/xyz?si=AbC"), "https://youtu.be/xyz");
    }

    #[test]
    fn send_timestamps_converts_times() {
        let t = send_timestamps("meet <t:2026-12-24 18:00> please");
        assert!(t.starts_with("meet <t:") && t.ends_with(":f> please"), "{t}");
        assert_eq!(send_timestamps("<t:1700000000:R>"), "<t:1700000000:R>");
        assert!(send_timestamps("<t:15:30>").ends_with(":t>"));
    }

    #[test]
    fn anonymise_keeps_extension() {
        let a = anonymise("holiday photo.png");
        assert!(a.ends_with(".png") && a.len() == 11, "{a}");
        assert!(anonymise("SPOILER_x.gif").starts_with("SPOILER_"));
    }

    #[test]
    fn message_links_parse() {
        assert_eq!(parse_message_link("https://discord.com/channels/1/2/3"), Some(("1".into(), "2".into())));
        assert_eq!(message_link_ids("https://discord.com/channels/@me/2/3"), Some(("@me".into(), "2".into(), "3".into())));
        assert_eq!(open_in_app("https://open.spotify.com/track/abc?si=1").as_deref(), Some("spotify:track:abc"));
    }
}

/// Discord names for a few emoji whose GitHub shortcode differs.
const DISCORD_ALIASES: &[(&str, &str)] = &[
    ("slight_smile", "\u{1F642}"),
    ("slight_frown", "\u{1F641}"),
    ("upside_down", "\u{1F643}"),
    ("hugging", "\u{1F917}"),
    ("nerd", "\u{1F913}"),
    ("rolling_eyes", "\u{1F644}"),
    ("thinking", "\u{1F914}"),
    ("zipper_mouth", "\u{1F910}"),
    ("money_mouth", "\u{1F911}"),
    ("head_bandage", "\u{1F915}"),
    ("robot", "\u{1F916}"),
    ("skull_crossbones", "\u{2620}\u{FE0F}"),
    ("heart", "\u{2764}\u{FE0F}"),
    ("salute", "\u{1FAE1}"),
];

/// Unicode emoji for a shortcode (GitHub names plus Discord's own aliases).
pub fn shortcode_emoji(name: &str) -> Option<String> {
    if let Some((_, e)) = DISCORD_ALIASES.iter().find(|(n, _)| *n == name) {
        return Some((*e).to_owned());
    }
    emojis::get_by_shortcode(name).map(|e| e.as_str().to_owned())
}

/// Replace every `:name:` (and optional `:skin-tone-N:`) in `text`. `custom`
/// gets the first chance at each name.
fn replace_shortcodes(text: &str, custom: impl Fn(&str) -> Option<String>) -> String {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r":([A-Za-z0-9_+\-]{1,40}):(?::skin-tone-([1-5]):)?").unwrap());
    RE.replace_all(text, |caps: &regex::Captures| {
        let whole = caps[0].to_owned();
        let name = &caps[1];
        if let Some(c) = custom(name) {
            return c;
        }
        let Some(base) = shortcode_emoji(name) else { return whole };
        let toned = caps.get(2).and_then(|t| {
            use emojis::SkinTone::*;
            let tone = match t.as_str() {
                "1" => Light,
                "2" => MediumLight,
                "3" => Medium,
                "4" => MediumDark,
                _ => Dark,
            };
            emojis::get(&base).and_then(|e| e.with_skin_tone(tone)).map(|e| e.as_str().to_owned())
        });
        match (toned, caps.get(2)) {
            (Some(t), _) => t,
            // A tone was asked for but this emoji has none: keep the tone text.
            (None, Some(t)) => format!("{base}:skin-tone-{}:", t.as_str()),
            (None, None) => base,
        }
    })
    .into_owned()
}

#[cfg(test)]
mod shortcode_tests {
    use super::*;

    #[test]
    fn converts_shortcodes() {
        assert_eq!(replace_shortcodes("hi :skull: :sob:", |_| None), "hi \u{1F480} \u{1F62D}");
        assert_eq!(replace_shortcodes(":thumbsup::skin-tone-3:", |_| None), "\u{1F44D}\u{1F3FD}");
        assert_eq!(replace_shortcodes("12:30:45 and :notanemoji:", |_| None), "12:30:45 and :notanemoji:");
        assert_eq!(replace_shortcodes(":pog:", |n| (n == "pog").then(|| "<:pog:1>".into())), "<:pog:1>");
    }

    #[test]
    fn finds_emoji_prefixes() {
        use crate::ui::widgets::{emoji_prefix, split_emoji};
        assert_eq!(emoji_prefix("\u{1F600}abc"), Some(4));
        assert_eq!(emoji_prefix("1\u{FE0F}\u{20E3}x"), Some(7));
        assert_eq!(emoji_prefix("1 apple"), None);
        assert_eq!(emoji_prefix("\u{A9} 2024"), None);
        assert_eq!(emoji_prefix("\u{2764}\u{FE0F}"), Some(6));
        assert_eq!(emoji_prefix("\u{1F1FA}\u{1F1F8}!"), Some(8));
        assert_eq!(emoji_prefix("\u{1F468}\u{200D}\u{1F4BB} hi"), Some(11));
        assert_eq!(emoji_prefix("\u{2192} next"), None);
        let parts = split_emoji("\u{1F4E2}\u{2502}announcements");
        assert_eq!(parts, vec![(true, "\u{1F4E2}"), (false, "\u{2502}announcements")]);
    }
}

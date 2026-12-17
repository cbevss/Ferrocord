//! Plain data types for users, servers (guilds), channels and messages,
//! parsed defensively from the JSON the Discord API sends.

use serde_json::Value;
use std::collections::HashMap;

pub const CDN: &str = "https://cdn.discordapp.com";

// Permission bits.
pub const PERMISSIONS: &[(u64, &str)] = &[
    (1 << 0, "Create Invite"),
    (1 << 1, "Kick Members"),
    (1 << 2, "Ban Members"),
    (1 << 3, "Administrator"),
    (1 << 4, "Manage Channels"),
    (1 << 5, "Manage Server"),
    (1 << 6, "Add Reactions"),
    (1 << 7, "View Audit Log"),
    (1 << 8, "Priority Speaker"),
    (1 << 9, "Video"),
    (1 << 10, "View Channel"),
    (1 << 11, "Send Messages"),
    (1 << 12, "Send TTS Messages"),
    (1 << 13, "Manage Messages"),
    (1 << 14, "Embed Links"),
    (1 << 15, "Attach Files"),
    (1 << 16, "Read Message History"),
    (1 << 17, "Mention Everyone"),
    (1 << 18, "Use External Emoji"),
    (1 << 20, "Connect"),
    (1 << 21, "Speak"),
    (1 << 22, "Mute Members"),
    (1 << 23, "Deafen Members"),
    (1 << 24, "Move Members"),
    (1 << 25, "Use Voice Activity"),
    (1 << 26, "Change Nickname"),
    (1 << 27, "Manage Nicknames"),
    (1 << 28, "Manage Roles"),
    (1 << 29, "Manage Webhooks"),
    (1 << 30, "Manage Expressions"),
    (1 << 31, "Use Application Commands"),
    (1 << 33, "Manage Events"),
    (1 << 34, "Manage Threads"),
    (1 << 35, "Create Public Threads"),
    (1 << 36, "Create Private Threads"),
    (1 << 38, "Send Messages in Threads"),
    (1 << 40, "Timeout Members"),
    (1 << 46, "Send Voice Messages"),
    (1 << 49, "Send Polls"),
];
const ADMINISTRATOR: u64 = 1 << 3;
pub const VIEW_CHANNEL: u64 = 1 << 10;
pub const CREATE_INVITE: u64 = 1;
pub const KICK_MEMBERS: u64 = 1 << 1;
pub const BAN_MEMBERS: u64 = 1 << 2;
pub const MANAGE_CHANNELS: u64 = 1 << 4;
pub const MANAGE_GUILD: u64 = 1 << 5;
pub const SEND_MESSAGES: u64 = 1 << 11;
pub const MANAGE_MESSAGES: u64 = 1 << 13;
pub const READ_HISTORY: u64 = 1 << 16;
pub const MANAGE_ROLES: u64 = 1 << 28;
pub const MANAGE_EXPRESSIONS: u64 = 1 << 30;
pub const MANAGE_THREADS: u64 = 1 << 34;
pub const CREATE_PUBLIC_THREADS: u64 = 1 << 35;
pub const CREATE_PRIVATE_THREADS: u64 = 1 << 36;
pub const SEND_IN_THREADS: u64 = 1 << 38;
pub const PIN_MESSAGES: u64 = 1 << 51;
const ALL_PERMS: u64 = u64::MAX;

// Channel types.
pub const CH_TEXT: u8 = 0;
pub const CH_DM: u8 = 1;
pub const CH_VOICE: u8 = 2;
pub const CH_GROUP_DM: u8 = 3;
pub const CH_CATEGORY: u8 = 4;
pub const CH_ANNOUNCEMENT: u8 = 5;
pub const CH_ANNOUNCEMENT_THREAD: u8 = 10;
pub const CH_THREAD: u8 = 11;
pub const CH_PRIVATE_THREAD: u8 = 12;
pub const CH_STAGE: u8 = 13;
pub const CH_FORUM: u8 = 15;
pub const CH_MEDIA: u8 = 16;

/// Channel flag: a pinned forum post.
pub const CH_FLAG_PINNED: u64 = 1 << 1;
/// Channel flag: posts in this forum need a tag.
pub const CH_FLAG_REQUIRE_TAG: u64 = 1 << 4;

/// What you get notified about in a thread (thread member flags).
pub const THREAD_ALL_MESSAGES: u64 = 1 << 1;
pub const THREAD_ONLY_MENTIONS: u64 = 1 << 2;
pub const THREAD_NO_MESSAGES: u64 = 1 << 3;

// Message flags.
pub const FLAG_SUPPRESS_EMBEDS: u64 = 1 << 2;
pub const FLAG_SILENT: u64 = 1 << 12;
pub const FLAG_VOICE_MESSAGE: u64 = 1 << 13;
pub const FLAG_EPHEMERAL: u64 = 1 << 6;
pub const FLAG_LOADING: u64 = 1 << 7;
pub const FLAG_HAS_THREAD: u64 = 1 << 5;
pub const FLAG_COMPONENTS_V2: u64 = 1 << 15;

pub fn str_of(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().map(str::to_owned)
}

/// Snowflake IDs arrive as strings; compare them numerically.
pub fn snowflake(id: &str) -> u64 {
    id.parse().unwrap_or(0)
}

/// Unix milliseconds encoded in a snowflake.
pub fn snowflake_ms(id: &str) -> i64 {
    ((snowflake(id) >> 22) + 1_420_070_400_000) as i64
}

fn perm_bits(v: &Value, key: &str) -> u64 {
    match v.get(key) {
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        _ => 0,
    }
}

fn string_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct User {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub bot: bool,
    /// 0 none, 1 Nitro Classic, 2 Nitro, 3 Nitro Basic. Only known for yourself.
    pub premium_type: u8,
}

impl User {
    pub fn from_json(v: &Value) -> Option<User> {
        Some(User {
            id: str_of(v, "id")?,
            username: str_of(v, "username").unwrap_or_default(),
            global_name: str_of(v, "global_name").filter(|n| !n.is_empty()),
            avatar: str_of(v, "avatar"),
            bot: v["bot"].as_bool().unwrap_or(false),
            premium_type: v["premium_type"].as_u64().unwrap_or(0) as u8,
        })
    }

    pub fn display_name(&self) -> &str {
        self.global_name.as_deref().unwrap_or(&self.username)
    }

    pub fn avatar_url(&self) -> String {
        self.avatar_url_sized(64, false)
    }

    /// `animate` uses the .gif version for animated avatars.
    pub fn avatar_url_sized(&self, size: u32, animate: bool) -> String {
        match &self.avatar {
            Some(hash) => {
                let ext = if animate && hash.starts_with("a_") { "gif" } else { "png" };
                format!("{CDN}/avatars/{}/{hash}.{ext}?size={size}", self.id)
            }
            None => format!("{CDN}/embed/avatars/{}.png", (snowflake(&self.id) >> 22) % 6),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Overwrite {
    pub id: String,
    pub is_member: bool,
    pub allow: u64,
    pub deny: u64,
}

/// The thread-only part of a channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadMeta {
    pub archived: bool,
    pub locked: bool,
    /// Minutes without messages before it closes itself.
    pub auto_archive: u32,
    pub archived_at: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForumTag {
    pub id: String,
    pub name: String,
    /// Only moderators may add it.
    pub moderated: bool,
    pub emoji: Option<ReactionEmoji>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sticker {
    pub id: String,
    pub name: String,
    pub description: String,
    /// 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    pub format: u8,
}

impl Sticker {
    pub fn from_json(v: &Value) -> Option<Sticker> {
        Some(Sticker {
            id: str_of(v, "id")?,
            name: str_of(v, "name").unwrap_or_default(),
            description: str_of(v, "description").unwrap_or_default(),
            format: v["format_type"].as_u64().unwrap_or(1) as u8,
        })
    }

    /// `None` for vector (Lottie) stickers, which have no picture to download.
    pub fn url(&self, size: u32) -> Option<String> {
        match self.format {
            3 => None,
            4 => Some(format!("https://media.discordapp.net/stickers/{}.gif?size={size}", self.id)),
            _ => Some(format!("https://media.discordapp.net/stickers/{}.png?size={size}", self.id)),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Channel {
    pub id: String,
    pub guild_id: Option<String>,
    pub name: String,
    pub kind: u8,
    pub position: i64,
    pub parent_id: Option<String>,
    pub topic: Option<String>,
    pub nsfw: bool,
    pub recipients: Vec<User>,
    pub overwrites: Vec<Overwrite>,
    pub last_message_id: Option<String>,
    pub icon: Option<String>,
    /// Slowmode, in seconds.
    pub slowmode: u32,
    /// Voice channels: sound quality in bits per second, and the most people allowed (0 = no limit).
    pub bitrate: u32,
    pub user_limit: u32,
    pub flags: u64,
    /// Set for threads and forum posts.
    pub thread: Option<ThreadMeta>,
    pub owner_id: Option<String>,
    pub message_count: u64,
    pub member_count: u64,
    /// You've joined this thread.
    pub joined: bool,
    /// Your notification choice in this thread (THREAD_*).
    pub notify_flags: u64,
    /// Tag IDs on a forum post.
    pub applied_tags: Vec<String>,
    /// Tags a forum offers.
    pub tags: Vec<ForumTag>,
    /// Forum: 0 recently active, 1 date posted.
    pub default_sort: Option<u8>,
    /// Forum: 0 not set, 1 list, 2 gallery.
    pub default_layout: u8,
    pub default_reaction: Option<ReactionEmoji>,
}

impl Channel {
    pub fn from_json(v: &Value, guild_id: Option<&str>, users: &HashMap<String, User>) -> Option<Channel> {
        let mut recipients: Vec<User> = v["recipients"]
            .as_array()
            .map(|a| a.iter().filter_map(User::from_json).collect())
            .unwrap_or_default();
        if recipients.is_empty() {
            recipients = string_list(&v["recipient_ids"])
                .iter()
                .filter_map(|id| users.get(id).cloned())
                .collect();
        }
        let overwrites = v["permission_overwrites"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|o| {
                        Some(Overwrite {
                            id: str_of(o, "id")?,
                            is_member: o["type"].as_u64() == Some(1) || o["type"].as_str() == Some("member"),
                            allow: perm_bits(o, "allow"),
                            deny: perm_bits(o, "deny"),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Channel {
            id: str_of(v, "id")?,
            guild_id: str_of(v, "guild_id").or_else(|| guild_id.map(str::to_owned)),
            name: str_of(v, "name").unwrap_or_default(),
            kind: v["type"].as_u64().unwrap_or(0) as u8,
            position: v["position"].as_i64().unwrap_or(0),
            parent_id: str_of(v, "parent_id"),
            topic: str_of(v, "topic").filter(|t| !t.is_empty()),
            nsfw: v["nsfw"].as_bool().unwrap_or(false),
            bitrate: v["bitrate"].as_u64().unwrap_or(0) as u32,
            user_limit: v["user_limit"].as_u64().unwrap_or(0) as u32,
            recipients,
            overwrites,
            last_message_id: str_of(v, "last_message_id"),
            icon: str_of(v, "icon"),
            slowmode: v["rate_limit_per_user"].as_u64().unwrap_or(0) as u32,
            flags: v["flags"].as_u64().unwrap_or(0),
            thread: v["thread_metadata"].is_object().then(|| {
                let t = &v["thread_metadata"];
                ThreadMeta {
                    archived: t["archived"].as_bool().unwrap_or(false),
                    locked: t["locked"].as_bool().unwrap_or(false),
                    auto_archive: t["auto_archive_duration"].as_u64().unwrap_or(4320) as u32,
                    archived_at: str_of(t, "archive_timestamp"),
                }
            }),
            owner_id: str_of(v, "owner_id"),
            message_count: v["total_message_sent"].as_u64().max(v["message_count"].as_u64()).unwrap_or(0),
            member_count: v["member_count"].as_u64().unwrap_or(0),
            joined: v["member"].is_object(),
            notify_flags: v["member"]["flags"].as_u64().unwrap_or(0),
            applied_tags: string_list(&v["applied_tags"]),
            tags: v["available_tags"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| {
                            Some(ForumTag {
                                id: str_of(t, "id")?,
                                name: str_of(t, "name").unwrap_or_default(),
                                moderated: t["moderated"].as_bool().unwrap_or(false),
                                emoji: emoji_ref(t),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            default_sort: v["default_sort_order"].as_u64().map(|n| n as u8),
            default_layout: v["default_forum_layout"].as_u64().unwrap_or(0) as u8,
            default_reaction: emoji_ref(&v["default_reaction_emoji"]),
        })
    }

    pub fn is_thread(&self) -> bool {
        matches!(self.kind, CH_ANNOUNCEMENT_THREAD | CH_THREAD | CH_PRIVATE_THREAD)
    }

    pub fn is_forum(&self) -> bool {
        matches!(self.kind, CH_FORUM | CH_MEDIA)
    }

    pub fn archived(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| t.archived)
    }

    pub fn locked(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| t.locked)
    }

    pub fn pinned_post(&self) -> bool {
        self.flags & CH_FLAG_PINNED != 0
    }

    /// When something last happened here (unix ms).
    pub fn last_activity_ms(&self) -> i64 {
        snowflake_ms(self.last_message_id.as_deref().unwrap_or(&self.id)).max(snowflake_ms(&self.id))
    }

    pub fn is_text_like(&self) -> bool {
        matches!(self.kind, CH_TEXT | CH_ANNOUNCEMENT | CH_DM | CH_GROUP_DM) || self.is_thread()
    }

    pub fn is_voice(&self) -> bool {
        matches!(self.kind, CH_VOICE | CH_STAGE)
    }

    /// Name shown for a DM or group DM.
    pub fn dm_title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let names: Vec<&str> = self.recipients.iter().map(|u| u.display_name()).collect();
        if names.is_empty() { "Unknown".into() } else { names.join(", ") }
    }

    pub fn last_message(&self) -> u64 {
        self.last_message_id.as_deref().map(snowflake).unwrap_or(0)
    }

    pub fn group_icon_url(&self) -> Option<String> {
        self.icon.as_ref().map(|h| format!("{CDN}/channel-icons/{}/{h}.png?size=64", self.id))
    }
}

/// `emoji_id` / `emoji_name`, as forum tags and default reactions name an emoji.
fn emoji_ref(v: &Value) -> Option<ReactionEmoji> {
    let id = str_of(v, "emoji_id").filter(|s| !s.is_empty() && s != "0");
    let name = str_of(v, "emoji_name");
    (id.is_some() || name.is_some()).then(|| ReactionEmoji { id, name: name.unwrap_or_default(), animated: false })
}

#[derive(Clone, Debug, Default)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub permissions: u64,
    pub position: i64,
    pub color: u32,
    pub hoist: bool,
    pub mentionable: bool,
    /// Belongs to a bot or integration; can't be given out or deleted.
    pub managed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Emoji {
    pub id: String,
    pub name: String,
    pub animated: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Guild {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub banner: Option<String>,
    pub owner_id: Option<String>,
    pub roles: Vec<Role>,
    pub channels: Vec<Channel>,
    /// Active threads we know about (joined ones, plus those in channels you can see).
    pub threads: Vec<Channel>,
    pub emojis: Vec<Emoji>,
    pub stickers: Vec<Sticker>,
    pub member_count: Option<u64>,
    pub description: Option<String>,
    pub features: Vec<String>,
    /// Role IDs of the signed-in user in this server, when known.
    pub my_roles: Option<Vec<String>>,
    pub joined_at: Option<String>,
}

impl Guild {
    /// `my_member` is the signed-in user's member object for this server, if the API sent one.
    pub fn from_json(v: &Value, me: &str, my_member: Option<&Value>) -> Option<Guild> {
        let id = str_of(v, "id")?;
        // Newer gateway payloads nest some fields under "properties".
        let props = if v["properties"].is_object() { &v["properties"] } else { v };
        let roles = v["roles"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|r| {
                        Some(Role {
                            id: str_of(r, "id")?,
                            name: str_of(r, "name").unwrap_or_default(),
                            permissions: perm_bits(r, "permissions"),
                            position: r["position"].as_i64().unwrap_or(0),
                            color: r["color"].as_u64().unwrap_or(0) as u32,
                            hoist: r["hoist"].as_bool().unwrap_or(false),
                            mentionable: r["mentionable"].as_bool().unwrap_or(false),
                            managed: r["managed"].as_bool().unwrap_or(false),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let empty = HashMap::new();
        let mut channels: Vec<Channel> = v["channels"]
            .as_array()
            .map(|a| a.iter().filter_map(|c| Channel::from_json(c, Some(&id), &empty)).collect())
            .unwrap_or_default();
        channels.sort_by_key(|c| (c.position, snowflake(&c.id)));
        let threads = v["threads"]
            .as_array()
            .map(|a| a.iter().filter_map(|c| Channel::from_json(c, Some(&id), &empty)).collect())
            .unwrap_or_default();
        let emojis = v["emojis"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| {
                        Some(Emoji {
                            id: str_of(e, "id")?,
                            name: str_of(e, "name").unwrap_or_default(),
                            animated: e["animated"].as_bool().unwrap_or(false),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let member = my_member.or_else(|| {
            v["members"].as_array().and_then(|ms| {
                ms.iter().find(|m| m["user"]["id"].as_str() == Some(me) || m["user_id"].as_str() == Some(me))
            })
        });
        let my_roles = member.and_then(|m| m["roles"].as_array().map(|_| string_list(&m["roles"])));

        Some(Guild {
            name: str_of(props, "name").unwrap_or_else(|| "Unnamed server".into()),
            icon: str_of(props, "icon"),
            banner: str_of(props, "banner"),
            owner_id: str_of(props, "owner_id"),
            description: str_of(props, "description"),
            features: string_list(&props["features"]),
            member_count: v["member_count"].as_u64().or_else(|| props["member_count"].as_u64()),
            joined_at: str_of(v, "joined_at").or_else(|| member.and_then(|m| str_of(m, "joined_at"))),
            id,
            roles,
            channels,
            threads,
            emojis,
            stickers: v["stickers"].as_array().map(|a| a.iter().filter_map(Sticker::from_json).collect()).unwrap_or_default(),
            my_roles,
        })
    }

    pub fn icon_url(&self) -> Option<String> {
        self.icon_url_sized(96, false)
    }

    pub fn icon_url_sized(&self, size: u32, animate: bool) -> Option<String> {
        self.icon.as_ref().map(|h| {
            let ext = if animate && h.starts_with("a_") { "gif" } else { "png" };
            format!("{CDN}/icons/{}/{h}.{ext}?size={size}", self.id)
        })
    }

    /// Initials shown when a server has no icon, e.g. "Rust Programming" -> "RP".
    pub fn initials(&self) -> String {
        self.name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(5)
            .collect()
    }

    pub fn role(&self, id: &str) -> Option<&Role> {
        self.roles.iter().find(|r| r.id == id)
    }

    /// Effective permissions for a user with `roles` in `ch` (or server-wide when `ch` is None).
    pub fn permissions_for(&self, user_id: &str, roles: &[String], ch: Option<&Channel>) -> u64 {
        if self.owner_id.as_deref() == Some(user_id) {
            return ALL_PERMS;
        }
        let mut perms = self
            .roles
            .iter()
            .filter(|r| r.id == self.id || roles.contains(&r.id))
            .fold(0u64, |acc, r| acc | r.permissions);
        if perms & ADMINISTRATOR != 0 {
            return ALL_PERMS;
        }
        let Some(ch) = ch else { return perms };
        if let Some(ow) = ch.overwrites.iter().find(|o| !o.is_member && o.id == self.id) {
            perms = (perms & !ow.deny) | ow.allow;
        }
        let (mut allow, mut deny) = (0u64, 0u64);
        for ow in ch.overwrites.iter().filter(|o| !o.is_member && roles.contains(&o.id)) {
            allow |= ow.allow;
            deny |= ow.deny;
        }
        perms = (perms & !deny) | allow;
        if let Some(ow) = ch.overwrites.iter().find(|o| o.is_member && o.id == user_id) {
            perms = (perms & !ow.deny) | ow.allow;
        }
        perms
    }

    /// Whether the signed-in user can see a channel. Unknown membership shows everything.
    pub fn can_view(&self, me: &str, ch: &Channel) -> bool {
        let Some(my_roles) = &self.my_roles else { return true };
        if ch.is_thread() {
            // Threads follow their channel; private ones are only for people in them (and moderators).
            let Some(parent) = self.parent_of(ch) else { return ch.joined };
            let perms = self.permissions_for(me, my_roles, Some(parent));
            return perms & VIEW_CHANNEL != 0 && (ch.kind != CH_PRIVATE_THREAD || ch.joined || perms & MANAGE_THREADS != 0);
        }
        self.permissions_for(me, my_roles, Some(ch)) & VIEW_CHANNEL != 0
    }

    /// The channel a thread belongs to.
    pub fn parent_of(&self, thread: &Channel) -> Option<&Channel> {
        let id = thread.parent_id.as_deref()?;
        self.channels.iter().find(|c| c.id == id)
    }

    /// Colour of the highest coloured role among `role_ids`, as 0xRRGGBB.
    pub fn role_color(&self, role_ids: &[String]) -> Option<u32> {
        self.roles
            .iter()
            .filter(|r| r.color != 0 && role_ids.contains(&r.id))
            .max_by_key(|r| r.position)
            .map(|r| r.color)
    }
}

#[derive(Clone, Debug)]
pub struct Attachment {
    pub filename: String,
    pub url: String,
    pub size: u64,
    pub content_type: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Attachment {
    pub fn is_image(&self) -> bool {
        self.content_type.starts_with("image/")
    }
    pub fn is_audio(&self) -> bool {
        self.content_type.starts_with("audio/")
    }
    pub fn is_text(&self) -> bool {
        self.content_type.starts_with("text/")
            || [".txt", ".md", ".rs", ".py", ".js", ".ts", ".json", ".toml", ".yml", ".yaml", ".log", ".c", ".cpp", ".h", ".cs", ".java", ".go", ".lua", ".css", ".html", ".sh", ".ini", ".cfg"]
                .iter()
                .any(|ext| self.filename.to_lowercase().ends_with(ext))
    }
    pub fn is_spoiler(&self) -> bool {
        self.filename.starts_with("SPOILER_")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Embed {
    pub title: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub color: Option<u32>,
    pub author: Option<String>,
    pub provider: Option<String>,
    pub footer: Option<String>,
    pub image: Option<(String, u32, u32)>,
    pub thumbnail: Option<(String, u32, u32)>,
    pub fields: Vec<(String, String, bool)>,
    pub kind: String,
}

impl Embed {
    fn from_json(e: &Value) -> Embed {
        let media = |k: &str| {
            let m = &e[k];
            let url = str_of(m, "proxy_url").or_else(|| str_of(m, "url"))?;
            Some((url, m["width"].as_u64().unwrap_or(400) as u32, m["height"].as_u64().unwrap_or(300) as u32))
        };
        Embed {
            title: str_of(e, "title"),
            description: str_of(e, "description"),
            url: str_of(e, "url"),
            color: e["color"].as_u64().map(|c| c as u32),
            author: str_of(&e["author"], "name"),
            provider: str_of(&e["provider"], "name"),
            footer: str_of(&e["footer"], "text"),
            image: media("image"),
            thumbnail: media("thumbnail"),
            fields: e["fields"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|f| {
                            (
                                str_of(f, "name").unwrap_or_default(),
                                str_of(f, "value").unwrap_or_default(),
                                f["inline"].as_bool().unwrap_or(false),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            kind: str_of(e, "type").unwrap_or_default(),
        }
    }

    /// YouTube video ID, for DeArrow.
    pub fn youtube_id(&self) -> Option<String> {
        let url = self.url.as_deref()?;
        if let Some(rest) = url.split("youtube.com/watch?v=").nth(1) {
            return Some(rest.split(['&', '#']).next()?.to_owned());
        }
        if let Some(rest) = url.split("youtu.be/").nth(1) {
            return Some(rest.split(['?', '&', '#']).next()?.to_owned());
        }
        None
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReactionEmoji {
    pub id: Option<String>,
    pub name: String,
    pub animated: bool,
}

impl ReactionEmoji {
    pub fn from_json(v: &Value) -> ReactionEmoji {
        ReactionEmoji {
            id: str_of(v, "id"),
            name: str_of(v, "name").unwrap_or_default(),
            animated: v["animated"].as_bool().unwrap_or(false),
        }
    }
    /// Form used in reaction URLs: "name:id" or the unicode emoji.
    pub fn api_form(&self) -> String {
        match &self.id {
            Some(id) => format!("{}:{id}", self.name),
            None => self.name.clone(),
        }
    }
    pub fn image_url(&self) -> Option<String> {
        self.id.as_ref().map(|id| {
            let ext = if self.animated { "gif" } else { "png" };
            format!("{CDN}/emojis/{id}.{ext}?size=48")
        })
    }
    pub fn markdown(&self) -> String {
        match &self.id {
            Some(id) => format!("<{}:{}:{id}>", if self.animated { "a" } else { "" }, self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Reaction {
    pub emoji: ReactionEmoji,
    pub count: u32,
    pub me: bool,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub id: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    pub author: User,
    pub nick: Option<String>,
    pub member_roles: Vec<String>,
    pub timed_out_until: Option<String>,
    pub content: String,
    pub timestamp: String,
    pub edited: bool,
    pub attachments: Vec<Attachment>,
    pub embeds: Vec<Embed>,
    pub mentions: Vec<User>,
    pub mention_roles: Vec<String>,
    pub mention_everyone: bool,
    /// ID of the message this replies to.
    pub reply_id: Option<String>,
    pub reply_channel: Option<String>,
    /// (author, content, timestamp) of the replied message, when sent along.
    pub reply_to: Option<(User, String, String)>,
    pub reactions: Vec<Reaction>,
    pub stickers: Vec<Sticker>,
    pub pinned: bool,
    /// The thread started from this message.
    pub thread: Option<Box<Channel>>,
    pub kind: u8,
    pub flags: u64,
    pub nonce: Option<String>,
    /// Buttons, select menus and (Components V2) layout blocks bots attach.
    pub components: Vec<Component>,
    /// For bot replies to a slash command: who ran it, and the command name.
    pub interaction: Option<(User, String)>,
    pub application_id: Option<String>,
    // Local-only state (MessageLogger).
    pub deleted: bool,
    pub edit_history: Vec<String>,
}

impl Message {
    pub fn from_json(v: &Value) -> Option<Message> {
        let attachments = v["attachments"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        Some(Attachment {
                            filename: str_of(x, "filename").unwrap_or_default(),
                            url: str_of(x, "url")?,
                            size: x["size"].as_u64().unwrap_or(0),
                            content_type: str_of(x, "content_type").unwrap_or_default(),
                            width: x["width"].as_u64().map(|w| w as u32),
                            height: x["height"].as_u64().map(|h| h as u32),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let embeds = v["embeds"].as_array().map(|a| a.iter().map(Embed::from_json).collect()).unwrap_or_default();
        let reply_to = v["referenced_message"].as_object().and_then(|_| {
            let r = &v["referenced_message"];
            Some((
                User::from_json(&r["author"])?,
                str_of(r, "content").unwrap_or_default(),
                str_of(r, "timestamp").unwrap_or_default(),
            ))
        });
        let reactions = v["reactions"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|r| Reaction {
                        emoji: ReactionEmoji::from_json(&r["emoji"]),
                        count: r["count"].as_u64().unwrap_or(1) as u32,
                        me: r["me"].as_bool().unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Message {
            id: str_of(v, "id")?,
            channel_id: str_of(v, "channel_id")?,
            guild_id: str_of(v, "guild_id"),
            author: User::from_json(&v["author"])?,
            nick: str_of(&v["member"], "nick"),
            member_roles: string_list(&v["member"]["roles"]),
            timed_out_until: str_of(&v["member"], "communication_disabled_until"),
            content: str_of(v, "content").unwrap_or_default(),
            timestamp: str_of(v, "timestamp").unwrap_or_default(),
            edited: v["edited_timestamp"].is_string(),
            attachments,
            embeds,
            mentions: v["mentions"].as_array().map(|a| a.iter().filter_map(User::from_json).collect()).unwrap_or_default(),
            mention_roles: string_list(&v["mention_roles"]),
            mention_everyone: v["mention_everyone"].as_bool().unwrap_or(false),
            reply_id: str_of(&v["message_reference"], "message_id"),
            reply_channel: str_of(&v["message_reference"], "channel_id"),
            reply_to,
            reactions,
            stickers: v["sticker_items"]
                .as_array()
                .map(|a| a.iter().filter_map(Sticker::from_json).collect())
                .unwrap_or_default(),
            pinned: v["pinned"].as_bool().unwrap_or(false),
            thread: Channel::from_json(&v["thread"], v["guild_id"].as_str(), &HashMap::new()).map(Box::new),
            kind: v["type"].as_u64().unwrap_or(0) as u8,
            flags: v["flags"].as_u64().unwrap_or(0),
            nonce: match &v["nonce"] {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            },
            components: v["components"].as_array().map(|a| a.iter().filter_map(Component::from_json).collect()).unwrap_or_default(),
            interaction: {
                let meta = if v["interaction_metadata"].is_object() { &v["interaction_metadata"] } else { &v["interaction"] };
                User::from_json(&meta["user"]).map(|u| {
                    let name = str_of(meta, "name").or_else(|| str_of(&v["interaction"], "name")).unwrap_or_default();
                    (u, name)
                })
            },
            application_id: str_of(v, "application_id"),
            deleted: false,
            edit_history: Vec::new(),
        })
    }

    pub fn author_name(&self) -> &str {
        self.nick.as_deref().unwrap_or_else(|| self.author.display_name())
    }

    pub fn mentions_user(&self, me: &str, my_roles: &[String]) -> bool {
        self.mention_everyone
            || self.mentions.iter().any(|u| u.id == me)
            || self.mention_roles.iter().any(|r| my_roles.contains(r))
    }

    pub fn is_reply(&self) -> bool {
        self.kind == 19
    }
}

/// Unread tracking for one channel.
#[derive(Clone, Debug, Default)]
pub struct ReadState {
    pub last_read: u64,
    pub mentions: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Presence {
    /// online, idle, dnd, offline
    pub status: String,
    pub desktop: bool,
    pub mobile: bool,
    pub web: bool,
    pub activity: Option<String>,
}

impl Presence {
    pub fn from_json(v: &Value) -> Presence {
        let cs = &v["client_status"];
        let activity = v["activities"].as_array().and_then(|a| {
            a.iter().find_map(|act| {
                let kind = act["type"].as_u64().unwrap_or(0);
                if kind == 4 {
                    // Custom status
                    str_of(act, "state").map(|s| s.to_string())
                } else {
                    let verb = match kind {
                        1 => "Streaming",
                        2 => "Listening to",
                        3 => "Watching",
                        5 => "Competing in",
                        _ => "Playing",
                    };
                    str_of(act, "name").map(|n| format!("{verb} {n}"))
                }
            })
        });
        Presence {
            status: str_of(v, "status").unwrap_or_else(|| "offline".into()),
            desktop: cs["desktop"].is_string(),
            mobile: cs["mobile"].is_string(),
            web: cs["web"].is_string(),
            activity,
        }
    }
}

/// 1 friend, 2 blocked, 3 incoming request, 4 outgoing request.
#[derive(Clone, Debug)]
pub struct Relationship {
    pub user: User,
    pub kind: u8,
    pub since: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct GuildFolder {
    pub id: Option<String>,
    pub name: Option<String>,
    pub color: Option<u32>,
    pub guild_ids: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MuteSettings {
    pub guilds: Vec<String>,
    pub channels: Vec<String>,
    pub suppress_everyone: Vec<String>,
    /// Per server or channel: 0 all messages, 1 only mentions, 2 nothing. Missing = use the default.
    pub notify: HashMap<String, u8>,
}

/// One row of a server's member list.
#[derive(Clone, Debug)]
pub enum MemberItem {
    Group { id: String, count: u64 },
    Member { user: User, nick: Option<String>, roles: Vec<String>, presence: Presence, timed_out_until: Option<String> },
}

impl MemberItem {
    pub fn from_json(v: &Value) -> Option<MemberItem> {
        if let Some(g) = v.get("group") {
            return Some(MemberItem::Group { id: str_of(g, "id")?, count: g["count"].as_u64().unwrap_or(0) });
        }
        let m = v.get("member")?;
        Some(MemberItem::Member {
            user: User::from_json(&m["user"])?,
            nick: str_of(m, "nick"),
            roles: string_list(&m["roles"]),
            presence: Presence::from_json(&m["presence"]),
            timed_out_until: str_of(m, "communication_disabled_until"),
        })
    }
}

#[derive(Clone, Debug)]
pub enum ListOp {
    Sync { start: usize, items: Vec<MemberItem> },
    Insert { index: usize, item: MemberItem },
    Update { index: usize, item: MemberItem },
    Delete { index: usize },
    Invalidate { start: usize, end: usize },
}

/// A user's full profile, fetched when you open their popout.
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub user: User,
    pub bio: Option<String>,
    pub pronouns: Option<String>,
    pub banner_color: Option<u32>,
    pub theme_colors: Option<(u32, u32)>,
    pub connections: Vec<(String, String, bool)>,
    pub mutual_guilds: Vec<String>,
    pub roles: Vec<String>,
    pub nick: Option<String>,
    pub joined_at: Option<String>,
    pub premium_since: Option<String>,
}

impl Profile {
    pub fn from_json(v: &Value) -> Option<Profile> {
        let user = User::from_json(&v["user"])?;
        let up = &v["user_profile"];
        let gp = &v["guild_member_profile"];
        let theme = up["theme_colors"].as_array().and_then(|a| Some((a.first()?.as_u64()? as u32, a.get(1)?.as_u64()? as u32)));
        Some(Profile {
            bio: str_of(gp, "bio").filter(|b| !b.is_empty()).or_else(|| str_of(up, "bio")).or_else(|| str_of(&v["user"], "bio")).filter(|b| !b.is_empty()),
            pronouns: str_of(gp, "pronouns").filter(|p| !p.is_empty()).or_else(|| str_of(up, "pronouns")).filter(|p| !p.is_empty()),
            banner_color: v["user"]["accent_color"].as_u64().or_else(|| up["accent_color"].as_u64()).map(|c| c as u32),
            theme_colors: theme,
            connections: v["connected_accounts"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|c| {
                            (
                                str_of(c, "type").unwrap_or_default(),
                                str_of(c, "name").unwrap_or_default(),
                                c["verified"].as_bool().unwrap_or(false),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            mutual_guilds: v["mutual_guilds"]
                .as_array()
                .map(|a| a.iter().filter_map(|g| str_of(g, "id")).collect())
                .unwrap_or_default(),
            roles: string_list(&v["guild_member"]["roles"]),
            nick: str_of(&v["guild_member"], "nick"),
            joined_at: str_of(&v["guild_member"], "joined_at"),
            premium_since: str_of(v, "premium_since"),
            user,
        })
    }
}

/// One message component. Discord nests them: action rows hold buttons/selects,
/// and Components V2 containers/sections hold text, media and more.
#[derive(Clone, Debug, Default)]
pub struct Component {
    pub kind: u8,
    pub id: Option<u64>,
    pub custom_id: Option<String>,
    pub style: u8,
    pub label: Option<String>,
    pub emoji: Option<ReactionEmoji>,
    pub url: Option<String>,
    pub disabled: bool,
    pub placeholder: Option<String>,
    pub options: Vec<SelectOption>,
    pub min_values: u32,
    pub max_values: u32,
    /// Text Display content, or a Text Input's prefilled value.
    pub content: Option<String>,
    pub children: Vec<Component>,
    pub accessory: Option<Box<Component>>,
    /// Thumbnail / gallery / file media: (url, description, spoiler).
    pub media: Vec<(String, Option<String>, bool)>,
    pub accent: Option<u32>,
    pub spoiler: bool,
    pub divider: bool,
    pub spacing: u8,
    pub required: bool,
    pub min_length: Option<u32>,
    pub max_length: Option<u32>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SelectOption {
    pub label: String,
    pub value: String,
    pub description: Option<String>,
    pub emoji: Option<ReactionEmoji>,
    pub default: bool,
}

pub const COMP_ROW: u8 = 1;
pub const COMP_BUTTON: u8 = 2;
pub const COMP_STRING_SELECT: u8 = 3;
pub const COMP_TEXT_INPUT: u8 = 4;
pub const COMP_SECTION: u8 = 9;
pub const COMP_TEXT: u8 = 10;
pub const COMP_THUMBNAIL: u8 = 11;
pub const COMP_GALLERY: u8 = 12;
pub const COMP_FILE: u8 = 13;
pub const COMP_SEPARATOR: u8 = 14;
pub const COMP_CONTAINER: u8 = 17;
pub const COMP_LABEL: u8 = 18;

impl Component {
    pub fn from_json(v: &Value) -> Option<Component> {
        let kind = v["type"].as_u64()? as u8;
        let emoji = v["emoji"].is_object().then(|| ReactionEmoji::from_json(&v["emoji"]));
        let mut media = Vec::new();
        let unfurl = |m: &Value| str_of(m, "proxy_url").or_else(|| str_of(m, "url"));
        if let Some(u) = unfurl(&v["media"]) {
            media.push((u, str_of(v, "description"), v["spoiler"].as_bool().unwrap_or(false)));
        }
        if let Some(u) = unfurl(&v["file"]) {
            media.push((u, str_of(v, "name"), v["spoiler"].as_bool().unwrap_or(false)));
        }
        for item in v["items"].as_array().into_iter().flatten() {
            if let Some(u) = unfurl(&item["media"]) {
                media.push((u, str_of(item, "description"), item["spoiler"].as_bool().unwrap_or(false)));
            }
        }
        let mut children: Vec<Component> = v["components"].as_array().map(|a| a.iter().filter_map(Component::from_json).collect()).unwrap_or_default();
        // Label (modal) wraps exactly one component.
        if let Some(inner) = Component::from_json(&v["component"]) {
            children.push(inner);
        }
        Some(Component {
            kind,
            id: v["id"].as_u64(),
            custom_id: str_of(v, "custom_id"),
            style: v["style"].as_u64().unwrap_or(0) as u8,
            label: str_of(v, "label"),
            emoji,
            url: str_of(v, "url"),
            disabled: v["disabled"].as_bool().unwrap_or(false),
            placeholder: str_of(v, "placeholder"),
            options: v["options"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|o| {
                            Some(SelectOption {
                                label: str_of(o, "label")?,
                                value: str_of(o, "value")?,
                                description: str_of(o, "description"),
                                emoji: o["emoji"].is_object().then(|| ReactionEmoji::from_json(&o["emoji"])),
                                default: o["default"].as_bool().unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            min_values: v["min_values"].as_u64().unwrap_or(1) as u32,
            max_values: v["max_values"].as_u64().unwrap_or(1) as u32,
            content: str_of(v, "content").or_else(|| str_of(v, "value")),
            children,
            accessory: Component::from_json(&v["accessory"]).map(Box::new),
            media,
            accent: v["accent_color"].as_u64().map(|c| c as u32),
            spoiler: v["spoiler"].as_bool().unwrap_or(false),
            divider: v["divider"].as_bool().unwrap_or(true),
            spacing: v["spacing"].as_u64().unwrap_or(1) as u8,
            required: v["required"].as_bool().unwrap_or(true),
            min_length: v["min_length"].as_u64().map(|n| n as u32),
            max_length: v["max_length"].as_u64().map(|n| n as u32),
            description: str_of(v, "description"),
        })
    }
}

/// Who is in which voice channel, and how.
#[derive(Clone, Debug, Default)]
pub struct VoiceState {
    pub guild_id: Option<String>,
    /// `None` = left voice.
    pub channel_id: Option<String>,
    pub user_id: String,
    pub session_id: String,
    pub user: Option<User>,
    pub nick: Option<String>,
    /// Server-muted / server-deafened.
    pub mute: bool,
    pub deaf: bool,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub self_stream: bool,
    pub self_video: bool,
    pub suppress: bool,
}

impl VoiceState {
    pub fn from_json(v: &Value, guild_id: Option<&str>) -> Option<VoiceState> {
        let b = |k: &str| v[k].as_bool().unwrap_or(false);
        Some(VoiceState {
            guild_id: str_of(v, "guild_id").or_else(|| guild_id.map(str::to_owned)),
            channel_id: str_of(v, "channel_id"),
            user_id: str_of(v, "user_id")?,
            session_id: str_of(v, "session_id").unwrap_or_default(),
            user: User::from_json(&v["member"]["user"]),
            nick: str_of(&v["member"], "nick"),
            mute: b("mute"),
            deaf: b("deaf"),
            self_mute: b("self_mute"),
            self_deaf: b("self_deaf"),
            self_stream: b("self_stream"),
            self_video: b("self_video"),
            suppress: b("suppress"),
        })
    }
}

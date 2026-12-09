//! `--demo`: a made-up account with sample servers and messages, for trying the
//! interface (and taking screenshots) without signing in. Nothing is sent anywhere.

use crate::backend::{self, Event, ReadyData};
use crate::model::*;
use crate::settings::Settings;
use crate::ui::client::{Client, MemberList, Popout, SettingsPage};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Instant;

const EPOCH: i64 = 1_420_070_400_000;

fn sf(ms: i64, n: i64) -> String {
    (((ms - EPOCH) << 22) + n).to_string()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().to_rfc3339()
}

pub fn settings() -> Settings {
    let mut s = Settings::default();
    for name in [
        "MessageLogger", "TypingIndicator", "TypingTweaks", "ShikiCodeblocks", "ReplyTimestamp", "MessageClickActions",
        "PlatformIndicators", "VencordToolbox", "FriendInvites", "ViewIcons", "Translate", "CopyUserURLs", "ImageZoom",
        "LoadingQuotes", "StartupTimings", "WhoReacted", "ValidReply", "ServerInfo", "PermissionsViewer", "ReverseImageSearch",
        "ShowConnections", "MutualGroupDMs", "BetterRoleContext", "MemberCount", "PinDMs", "QuickMention", "ViewRaw",
        "FixCodeblockGap", "Unindent", "ForceOwnerCrown", "ShowHiddenChannels", "KeepCurrentChannel", "CrashHandler",
        "AlwaysAnimate", "GameActivityToggle", "CharacterCounter", "ClearURLs", "SendTimestamps", "SilentMessageToggle",
    ] {
        s.plugins.insert(name.into(), true);
    }
    s.imported_vencord = true;
    s
}

struct Person {
    id: String,
    username: &'static str,
    global: &'static str,
    bot: bool,
}

fn user_json(p: &Person) -> Value {
    json!({ "id": p.id, "username": p.username, "global_name": p.global, "avatar": null, "bot": p.bot })
}

pub fn client(ctx: &egui::Context, settings: Settings, view: Option<&str>) -> Client {
    let (handle, _tx) = backend::offline();
    let mut c = Client::new("demo".into(), handle, settings, true);
    let now = now_ms();
    let day = 86_400_000;

    let mk = |i: i64, username: &'static str, global: &'static str, bot: bool| Person { id: sf(now - (900 + i * 37) * day, i), username, global, bot };
    let me = mk(0, "ferris.dev", "Ferris", false);
    let nova = mk(1, "nova.codes", "Nova", false);
    let milo = mk(2, "milo_k", "Milo", false);
    let juniper = mk(3, "juniperberry", "Juniper", false);
    let atlas = mk(4, "atlas", "Atlas", true);
    let sasha = mk(5, "sasha.s", "Sasha", false);
    let kai = mk(6, "kai.wav", "Kai", false);
    let rin = mk(7, "rin_draws", "Rin", false);
    let people = [&me, &nova, &milo, &juniper, &atlas, &sasha, &kai, &rin];
    let users: HashMap<String, User> = people.iter().filter_map(|p| User::from_json(&user_json(p))).map(|u| (u.id.clone(), u)).collect();
    let u = |p: &Person| users[&p.id].clone();

    // --- Servers -----------------------------------------------------------
    let g1 = sf(now - 700 * day, 100);
    let role = |n: i64| sf(now - 690 * day, 200 + n);
    let ch = |n: i64| sf(now - 680 * day, 300 + n);
    let (r_admin, r_mod, r_contrib) = (role(1), role(2), role(3));
    let (c_info, c_welcome, c_ann, c_text, c_general, c_help, c_showcase, c_memes, c_voice, c_lounge, c_pair) =
        (ch(1), ch(2), ch(3), ch(4), ch(5), ch(6), ch(7), ch(8), ch(9), ch(10), ch(11));
    let last = |n: i64| sf(now - 60_000 * n, 900 + n);
    let guild1 = json!({
        "id": g1, "name": "Rustacean Lounge", "owner_id": nova.id, "member_count": 1284,
        "description": "A cosy place to talk Rust, show off projects and ask for help.",
        "features": ["COMMUNITY", "NEWS"],
        "joined_at": iso(now - 400 * day),
        "roles": [
            { "id": g1, "name": "@everyone", "permissions": "1071698660929", "position": 0, "color": 0 },
            { "id": r_admin, "name": "Admin", "permissions": "8", "position": 3, "color": 0xE0_4F_5F, "hoist": true },
            { "id": r_mod, "name": "Moderator", "permissions": "1099511627775", "position": 2, "color": 0x5B_9B_F5, "hoist": true },
            { "id": r_contrib, "name": "Contributor", "permissions": "0", "position": 1, "color": 0x3B_C4_7A, "hoist": true },
        ],
        "channels": [
            { "id": c_info, "type": 4, "name": "Information", "position": 0 },
            { "id": c_welcome, "type": 0, "name": "welcome", "position": 0, "parent_id": c_info, "topic": "Start here!", "last_message_id": last(5000) },
            { "id": c_ann, "type": 5, "name": "announcements", "position": 1, "parent_id": c_info, "last_message_id": last(90) },
            { "id": c_text, "type": 4, "name": "Text Channels", "position": 1 },
            { "id": c_general, "type": 0, "name": "general", "position": 0, "parent_id": c_text, "topic": "Talk about anything — be kind", "last_message_id": last(1) },
            { "id": c_help, "type": 0, "name": "help", "position": 1, "parent_id": c_text, "topic": "Ask questions, share errors, get unstuck", "last_message_id": last(3) },
            { "id": c_showcase, "type": 0, "name": "showcase", "position": 2, "parent_id": c_text, "last_message_id": last(400) },
            { "id": c_memes, "type": 0, "name": "memes", "position": 3, "parent_id": c_text, "last_message_id": last(20) },
            { "id": c_voice, "type": 4, "name": "Voice Channels", "position": 2 },
            { "id": c_lounge, "type": 2, "name": "Lounge", "position": 0, "parent_id": c_voice },
            { "id": c_pair, "type": 2, "name": "Pair Programming", "position": 1, "parent_id": c_voice },
        ],
        "emojis": [],
        "members": [ { "user": { "id": me.id }, "roles": [r_contrib], "joined_at": iso(now - 400 * day) } ],
    });
    let simple_guild = |n: i64, name: &str, chans: &[&str], unread: bool| {
        let id = sf(now - (600 - n * 20) * day, 1000 + n);
        let cat = sf(now - 500 * day, 2000 + n * 10);
        let mut channels = vec![json!({ "id": cat, "type": 4, "name": "Text Channels", "position": 0 })];
        for (i, cname) in chans.iter().enumerate() {
            channels.push(json!({
                "id": sf(now - 500 * day, 2000 + n * 10 + 1 + i as i64), "type": 0, "name": cname, "position": i,
                "parent_id": cat, "last_message_id": if unread && i == 0 { last(2) } else { last(9000) },
            }));
        }
        json!({ "id": id, "name": name, "member_count": 40 + n * 113, "roles": [{ "id": id, "name": "@everyone", "permissions": "1071698660929", "position": 0 }], "channels": channels })
    };
    let guilds_json = vec![
        guild1,
        simple_guild(1, "Pixel Pals", &["general", "art-share", "critique"], true),
        simple_guild(2, "Study Hall", &["general", "focus-room", "resources"], false),
        simple_guild(3, "Night Owls", &["general", "late-night-chat"], true),
        simple_guild(4, "Synth Club", &["general", "patches", "gear-talk"], false),
        simple_guild(5, "Trail Runners", &["general", "routes"], false),
    ];
    let guilds: Vec<Guild> = guilds_json.iter().filter_map(|g| Guild::from_json(g, &me.id, None)).collect();
    let gids: Vec<String> = guilds.iter().map(|g| g.id.clone()).collect();
    let gid = |i: usize| gids[i].clone();

    // --- Read states -------------------------------------------------------
    let mut read: HashMap<String, ReadState> = HashMap::new();
    for g in &guilds {
        for chn in &g.channels {
            read.insert(chn.id.clone(), ReadState { last_read: chn.last_message(), mentions: 0 });
        }
    }
    read.insert(c_help.clone(), ReadState { last_read: 0, mentions: 0 });
    read.insert(c_memes.clone(), ReadState { last_read: 0, mentions: 0 });
    read.insert(c_ann.clone(), ReadState { last_read: 0, mentions: 1 });
    for gi in [1usize, 3] {
        if let Some(first) = guilds[gi].channels.iter().find(|x| x.kind == CH_TEXT) {
            read.insert(first.id.clone(), ReadState { last_read: 0, mentions: if gi == 3 { 2 } else { 0 } });
        }
    }

    // --- DMs -----------------------------------------------------------------
    let dm_nova = sf(now - 300 * day, 5000);
    let dm_group = sf(now - 200 * day, 5001);
    let dm_milo = sf(now - 250 * day, 5002);
    let dm_rin = sf(now - 150 * day, 5003);
    let dms: Vec<Channel> = [
        json!({ "id": dm_nova, "type": 1, "recipients": [user_json(&nova)], "last_message_id": last(4) }),
        json!({ "id": dm_group, "type": 3, "name": "Weekend plans", "recipients": [user_json(&nova), user_json(&milo), user_json(&kai)], "last_message_id": last(30) }),
        json!({ "id": dm_milo, "type": 1, "recipients": [user_json(&milo)], "last_message_id": last(300) }),
        json!({ "id": dm_rin, "type": 1, "recipients": [user_json(&rin)], "last_message_id": last(2000) }),
    ]
    .iter()
    .filter_map(|v| Channel::from_json(v, None, &users))
    .collect();
    for d in &dms {
        read.insert(d.id.clone(), ReadState { last_read: d.last_message(), mentions: 0 });
    }
    read.insert(dm_group.clone(), ReadState { last_read: 0, mentions: 1 });

    // --- Friends & presence ------------------------------------------------
    let rel = |p: &Person, kind: u8| Relationship { user: u(p), kind, since: Some(iso(now - 100 * day)) };
    let relationships = vec![
        rel(&nova, 1), rel(&milo, 1), rel(&juniper, 1), rel(&sasha, 1), rel(&kai, 1), rel(&rin, 1),
        Relationship { user: User { id: sf(now - 30 * day, 77), username: "pixel.panda".into(), global_name: Some("Pixel Panda".into()), avatar: None, bot: false }, kind: 3, since: Some(iso(now - day)) },
    ];
    let pres = |status: &str, activity: Option<&str>, mobile: bool| Presence {
        status: status.into(),
        desktop: !mobile,
        mobile,
        web: false,
        activity: activity.map(str::to_owned),
    };
    let mut presences = HashMap::new();
    presences.insert(nova.id.clone(), pres("online", Some("Playing Factorio"), false));
    presences.insert(milo.id.clone(), pres("idle", None, false));
    presences.insert(juniper.id.clone(), pres("dnd", Some("Listening to lo-fi beats"), false));
    presences.insert(atlas.id.clone(), pres("online", Some("Watching 1,284 members"), false));
    presences.insert(sasha.id.clone(), pres("online", None, true));
    presences.insert(kai.id.clone(), pres("online", Some("Playing Celeste"), false));
    presences.insert(rin.id.clone(), pres("offline", None, false));

    let folders = vec![
        GuildFolder { id: None, name: None, color: None, guild_ids: vec![gid(0)] },
        GuildFolder { id: None, name: None, color: None, guild_ids: vec![gid(1)] },
        GuildFolder { id: Some("42".into()), name: Some("Hobbies".into()), color: Some(0x5865F2), guild_ids: vec![gid(3), gid(4), gid(5)] },
        GuildFolder { id: None, name: None, color: None, guild_ids: vec![gid(2)] },
    ];

    let ready = ReadyData {
        me: u(&me),
        guilds,
        dms,
        read_states: read,
        relationships,
        presences,
        folders,
        mutes: MuteSettings::default(),
    };
    c.apply_event(Event::Ready(Box::new(ready)), ctx);
    for p in people {
        c.users.insert(p.id.clone(), u(p));
    }

    // --- People in voice ---------------------------------------------------
    for (p, chan, mute, deaf, stream) in [
        (&kai, &c_lounge, false, false, true),
        (&sasha, &c_lounge, true, false, false),
        (&milo, &c_pair, false, false, false),
        (&rin, &c_pair, true, true, false),
    ] {
        c.apply_event(
            Event::VoiceState(VoiceState {
                guild_id: Some(g1.clone()),
                channel_id: Some(chan.clone()),
                user_id: p.id.clone(),
                user: Some(u(p)),
                self_mute: mute,
                self_deaf: deaf,
                self_stream: stream,
                ..Default::default()
            }),
            ctx,
        );
    }
    c.speaking.insert(kai.id.clone());

    // --- Messages in #general ----------------------------------------------
    let msg = |n: i64, mins_ago: i64, who: &Person, content: &str, extra: Value| -> Value {
        let ms = now - mins_ago * 60_000;
        let mut v = json!({
            "id": sf(ms, 3000 + n), "channel_id": c_general, "guild_id": g1, "author": user_json(who),
            "content": content, "timestamp": iso(ms), "type": 0, "flags": 0,
            "member": { "roles": if who.id == nova.id { vec![r_admin.clone()] } else if who.id == milo.id { vec![r_mod.clone()] } else if who.id == me.id || who.id == juniper.id { vec![r_contrib.clone()] } else { vec![] } },
        });
        if let (Some(obj), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
            for (k, val) in extra {
                obj.insert(k.clone(), val.clone());
            }
        }
        v
    };
    let rust_code = "```rust\nfn main() {\n    let crabs = vec![\"Ferris\", \"Corro\"];\n    for c in &crabs {\n        println!(\"hello, {c}!\");\n    }\n}\n```";
    let reply_src = msg(5, 47, &milo, "Does anyone know a good crate for parsing TOML?", json!({}));
    let mut list = vec![
        msg(1, 60 * 26, &kai, "morning everyone ☀️", json!({})),
        msg(2, 60 * 26 - 1, &kai, "who's up for the meetup on saturday?", json!({})),
        msg(3, 62, &juniper, "Finally got my **async runtime** benchmark working — it's *way* faster than I expected", json!({
            "reactions": [ { "emoji": { "name": "🔥" }, "count": 5, "me": true }, { "emoji": { "name": "🦀" }, "count": 3, "me": false } ],
        })),
        msg(4, 61, &juniper, "here's the core loop if anyone wants to review:", json!({})),
        msg(41, 61, &juniper, rust_code, json!({})),
        reply_src.clone(),
        msg(6, 45, &nova, "`toml` is the usual pick, or `toml_edit` if you need to keep comments and formatting when writing it back", json!({
            "type": 19,
            "message_reference": { "message_id": reply_src["id"], "channel_id": c_general },
            "referenced_message": reply_src,
        })),
        msg(7, 44, &milo, "perfect, thanks! 🙏", json!({})),
        msg(8, 30, &atlas, "", json!({
            "embeds": [{ "type": "rich", "title": "📌 Weekly challenge", "description": "Write the smallest program that prints a crab using only `char` arithmetic.\nSubmissions close **Friday**.", "color": 0xDE6E3C,
                "fields": [ { "name": "Difficulty", "value": "Medium", "inline": true }, { "name": "Prize", "value": "Contributor role", "inline": true } ],
                "footer": { "text": "Atlas · challenges" } }],
            "application_id": atlas.id,
            "interaction_metadata": { "id": "1", "type": 2, "name": "challenge", "user": user_json(&juniper) },
            "components": [
                { "type": 1, "components": [
                    { "type": 2, "style": 1, "label": "Join challenge", "custom_id": "join", "emoji": { "name": "🦀" } },
                    { "type": 2, "style": 2, "label": "Rules", "custom_id": "rules" },
                    { "type": 2, "style": 5, "label": "Leaderboard", "url": "https://example.com/leaderboard" },
                ] },
                { "type": 1, "components": [
                    { "type": 3, "custom_id": "lang", "placeholder": "Pick your language", "options": [
                        { "label": "Rust", "value": "rust", "description": "Obviously", "emoji": { "name": "🦀" } },
                        { "label": "Zig", "value": "zig" },
                        { "label": "C", "value": "c" },
                    ] },
                ] },
            ],
        })),
        msg(9, 12, &sasha, "@Ferris did you push the fix for the scroll jump yet?", json!({
            "mentions": [user_json(&me)],
        })),
        msg(10, 10, &me, "Yep! It keeps your place now when older messages load ||and it only took three tries||", json!({ "edited_timestamp": iso(now - 9 * 60_000) })),
        msg(11, 9, &sasha, "🎉", json!({})),
        msg(12, 3, &nova, "Reminder: the meetup is <t:1767225600:F> — see you there! Details in <#ANN>", json!({
            "reactions": [ { "emoji": { "name": "👍" }, "count": 12, "me": false }, { "emoji": { "name": "❤️" }, "count": 4, "me": true }, { "emoji": { "name": "👀" }, "count": 2, "me": false } ],
        })),
        msg(13, 1, &kai, "> who's up for the meetup on saturday?\ncounting me in, I'll bring snacks", json!({})),
    ];
    // Fix the channel mention placeholder.
    for m in &mut list {
        if let Some(s) = m["content"].as_str() {
            if s.contains("<#ANN>") {
                m["content"] = json!(s.replace("<#ANN>", &format!("<#{c_ann}>")));
            }
        }
    }
    let messages: Vec<Message> = list.iter().filter_map(Message::from_json).collect();
    // Atlas's slash commands, so the / menu has something to show.
    c.command_index.insert(g1.clone(), crate::commands::CommandIndex::from_json(&json!({
        "applications": [{ "id": atlas.id, "name": "Atlas" }],
        "application_commands": [
            { "id": "11", "application_id": atlas.id, "version": "1", "type": 1, "name": "challenge", "description": "Show this week's challenge" },
            { "id": "12", "application_id": atlas.id, "version": "1", "type": 1, "name": "remind", "description": "Set a reminder",
              "options": [{ "type": 3, "name": "what", "description": "What to remind you about", "required": true },
                          { "type": 4, "name": "minutes", "description": "In how many minutes", "required": true },
                          { "type": 5, "name": "dm", "description": "Send it by DM" }] },
            { "id": "13", "application_id": atlas.id, "version": "1", "type": 1, "name": "role", "description": "Manage roles",
              "options": [{ "type": 1, "name": "add", "description": "Give someone a role", "options": [{ "type": 6, "name": "user", "description": "Who", "required": true }, { "type": 8, "name": "role", "description": "Which role", "required": true }] },
                          { "type": 1, "name": "remove", "description": "Take a role away", "options": [{ "type": 6, "name": "user", "description": "Who", "required": true }] }] },
        ],
    })));
    let log = c.logs.entry(c_general.clone()).or_default();
    log.messages = messages;
    log.loaded = true;
    log.reached_start = false;
    log.scroll_to_bottom = true;
    if let Some(m) = log.messages.iter_mut().find(|m| m.content.starts_with("Yep!")) {
        m.edit_history.push("Yep! It keeps your place now".into());
    }

    // DM with Nova
    let dm_msgs: Vec<Message> = [
        (20, 200, &nova, "are you still coming over to test the new build?"),
        (19, 190, &me, "yes! bringing the laptop"),
        (18, 4, &nova, "cool, I set up the projector 📽️"),
    ]
    .iter()
    .filter_map(|(n, mins, who, text)| {
        let ms = now - mins * 60_000;
        Message::from_json(&json!({ "id": sf(ms, 4000 + n), "channel_id": dm_nova, "author": user_json(who), "content": text, "timestamp": iso(ms), "type": 0 }))
    })
    .collect();
    let dlog = c.logs.entry(dm_nova.clone()).or_default();
    dlog.messages = dm_msgs;
    dlog.loaded = true;
    dlog.reached_start = true;
    dlog.scroll_to_bottom = true;

    // Member list
    let member = |p: &Person, roles: Vec<String>, status: &str| -> Value {
        let pr = c.presences.get(&p.id).cloned().unwrap_or_default();
        json!({ "member": { "user": user_json(p), "roles": roles, "presence": {
            "status": status,
            "client_status": if pr.mobile { json!({ "mobile": status }) } else { json!({ "desktop": status }) },
            "activities": pr.activity.as_ref().map(|a| {
                let (kind, name) = if let Some(n) = a.strip_prefix("Playing ") { (0, n) } else if let Some(n) = a.strip_prefix("Listening to ") { (2, n) } else if let Some(n) = a.strip_prefix("Watching ") { (3, n) } else { (0, a.as_str()) };
                vec![json!({ "type": kind, "name": name })]
            }).unwrap_or_default(),
        } } })
    };
    let items: Vec<Value> = vec![
        json!({ "group": { "id": r_admin, "count": 1 } }),
        member(&nova, vec![r_admin.clone()], "online"),
        json!({ "group": { "id": r_mod, "count": 1 } }),
        member(&milo, vec![r_mod.clone()], "idle"),
        json!({ "group": { "id": r_contrib, "count": 2 } }),
        member(&me, vec![r_contrib.clone()], "online"),
        member(&juniper, vec![r_contrib.clone()], "dnd"),
        json!({ "group": { "id": "online", "count": 3 } }),
        member(&atlas, vec![], "online"),
        member(&kai, vec![], "online"),
        member(&sasha, vec![], "online"),
        json!({ "group": { "id": "offline", "count": 1 } }),
        member(&rin, vec![], "offline"),
    ];
    c.member_lists.insert(
        g1.clone(),
        MemberList { items: items.iter().map(MemberItem::from_json).collect(), online: 7, total: 1284 },
    );
    c.subscribed.insert((g1.clone(), c_general.clone()));

    // Profiles
    let prof = |p: &Person, bio: &str, pronouns: &str, roles: Vec<String>, color: u32| Profile {
        user: u(p),
        bio: Some(bio.into()),
        pronouns: Some(pronouns.into()),
        banner_color: Some(color),
        theme_colors: None,
        connections: vec![("github".into(), p.username.into(), true)],
        mutual_guilds: vec![gid(0), gid(1), gid(3)],
        roles,
        nick: None,
        joined_at: Some(iso(now - 380 * day)),
        premium_since: None,
    };
    c.profiles.insert(nova.id.clone(), prof(&nova, "building tiny tools in **Rust** 🦀\nrunning the Saturday meetups", "she/her", vec![r_admin.clone()], 0x3B4A9C));
    c.profiles.insert(me.id.clone(), prof(&me, "trying to make chat apps lighter", "they/them", vec![r_contrib.clone()], 0xDE6E3C));
    c.requested.insert(format!("profile:{}", nova.id));
    c.requested.insert(format!("profile:{}", me.id));

    // Somebody typing
    c.typing.insert(c_general.clone(), vec![(juniper.id.clone(), "Juniper".into(), Instant::now())]);

    // Starting view
    match view.unwrap_or("chat") {
        "friends" => {
            c.selected_guild = None;
            c.selected_channel = None;
        }
        "dm" => {
            c.selected_guild = None;
            c.selected_channel = Some(dm_nova.clone());
        }
        v @ ("settings" | "plugins" | "appearance" | "voice-settings") => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(c_general.clone());
            c.settings_open = Some(match v {
                "plugins" => SettingsPage::Plugins,
                "appearance" => SettingsPage::Appearance,
                "voice-settings" => SettingsPage::Voice,
                _ => SettingsPage::Account,
            });
        }
        other => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(c_general.clone());
            // Pre-filled message box, to show the suggestion list.
            let draft = match other {
                "slash" => Some("/r"),
                "slash-opts" => Some("/remind what:stretch "),
                "emoji" => Some("that's great :hear"),
                "mention" => Some("thanks @ju"),
                _ => None,
            };
            if let Some(t) = draft {
                c.drafts.entry(c_general.clone()).or_default().text = t.into();
            }
            if other == "voice" || other == "golive" {
                c.join_voice(&c_lounge);
                c.speaking.insert(me.id.clone());
            }
            if other == "golive" {
                c.toggle_stream();
            }
            if other == "profile" {
                c.popout = Some(Popout { user_id: nova.id.clone(), guild_id: Some(g1.clone()), anchor: egui::pos2(900.0, 160.0), note: String::new() });
            }
        }
    }
    c.status.clear();
    c
}

//! `--demo`: a made-up account with sample servers and messages, for trying the
//! interface (and taking screenshots) without signing in. Nothing is sent anywhere.

use crate::backend::{self, Event, ReadyData};
use crate::model::*;
use crate::settings::Settings;
use crate::ui::client::{Client, EmojiPicker, MemberList, Modal, PickerTab, PickerTarget, Popout, SettingsPage};
use crate::ui::state::{InboxTab, NewThread, Popover, Side};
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
    // Threads and a forum.
    let c_forum = ch(12);
    let (tag_q, tag_solved, tag_show, tag_bug) = (ch(21), ch(22), ch(23), ch(24));
    let th_bench = sf(now - 62 * 60_000, 3003);
    let th_meetup = sf(now - 3 * day, 6002);
    let (post_borrow, post_egui, post_cross, post_old) = (sf(now - 2 * day, 6101), sf(now - 5 * 3_600_000, 6102), sf(now - 9 * day, 6103), sf(now - 40 * day, 6104));
    let thread = |id: &String, parent: &String, name: &str, owner: &Person, count: i64, last_mins: i64, joined: bool, tags: Vec<&String>, flags: i64, archived: bool| {
        let mut v = json!({
            "id": id, "type": 11, "guild_id": g1, "parent_id": parent, "name": name, "owner_id": owner.id,
            "message_count": count, "total_message_sent": count, "member_count": 3 + count / 4, "flags": flags,
            "last_message_id": sf(now - last_mins * 60_000, 7000 + count), "applied_tags": tags,
            "thread_metadata": { "archived": archived, "locked": false, "auto_archive_duration": 4320, "archive_timestamp": iso(now - last_mins * 60_000) },
        });
        if joined {
            v["member"] = json!({ "flags": 2 });
        }
        v
    };
    let t_bench = thread(&th_bench, &c_general, "async runtime benchmark", &juniper, 6, 20, true, vec![], 0, false);
    let threads_json = vec![
        t_bench.clone(),
        thread(&th_meetup, &c_general, "Saturday meetup planning", &nova, 23, 180, false, vec![], 0, false),
        thread(&post_borrow, &c_forum, "Borrow checker complains about a closure in a loop", &sasha, 14, 35, true, vec![&tag_q, &tag_solved], 0, false),
        thread(&post_egui, &c_forum, "Show & tell: a tiny egui plotting widget", &rin, 8, 90, false, vec![&tag_show], 0, false),
        thread(&post_cross, &c_forum, "Read this before posting", &nova, 2, 9 * 1440, false, vec![], 2, false),
        thread(&post_old, &c_forum, "Cross-compiling to aarch64 fails at link time", &kai, 31, 30 * 1440, false, vec![&tag_q, &tag_bug], 0, false),
    ];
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
            { "id": c_forum, "type": 15, "name": "project-help", "position": 4, "parent_id": c_text, "topic": "Stuck on something? Start a post and tag it.",
              "default_sort_order": 0, "default_forum_layout": 1, "last_message_id": last(35),
              "available_tags": [
                  { "id": tag_q, "name": "Question", "emoji_id": null, "emoji_name": "❓" },
                  { "id": tag_solved, "name": "Solved", "moderated": true, "emoji_id": null, "emoji_name": "✅" },
                  { "id": tag_show, "name": "Showcase", "emoji_id": null, "emoji_name": "🎨" },
                  { "id": tag_bug, "name": "Bug" },
              ] },
            { "id": c_voice, "type": 4, "name": "Voice Channels", "position": 2 },
            { "id": c_lounge, "type": 2, "name": "Lounge", "position": 0, "parent_id": c_voice },
            { "id": c_pair, "type": 2, "name": "Pair Programming", "position": 1, "parent_id": c_voice },
        ],
        "emojis": [],
        "stickers": [
            { "id": "9001", "name": "ferris wave", "description": "hello", "format_type": 3 },
            { "id": "9002", "name": "ship it", "description": "release day", "format_type": 3 },
            { "id": "9003", "name": "borrow checked", "description": "it compiles", "format_type": 3 },
            { "id": "9004", "name": "unsafe", "description": "careful", "format_type": 3 },
            { "id": "9005", "name": "crab rave", "description": "party", "format_type": 3 },
        ],
        "threads": threads_json,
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
        Relationship { user: User { id: sf(now - 30 * day, 77), username: "pixel.panda".into(), global_name: Some("Pixel Panda".into()), avatar: None, bot: false, premium_type: 0 }, kind: 3, since: Some(iso(now - day)) },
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
            "thread": t_bench,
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

    // Inside the benchmark thread, and the forum posts' opening messages.
    let in_thread = |chan: &String, n: i64, mins: i64, who: &Person, text: &str| msg(n, mins, who, text, json!({ "channel_id": chan }));
    let bench: Vec<Message> = [
        in_thread(&th_bench, 50, 58, &milo, "what are you comparing against? tokio's multi-thread scheduler?"),
        in_thread(&th_bench, 51, 55, &juniper, "yes, plus `smol`. Mine wins on the ping-pong test and loses badly on timers 😅"),
        in_thread(&th_bench, 52, 54, &juniper, "numbers:\n- ping-pong: **1.4x**\n- spawn storm: 1.1x\n- timers: 0.6x"),
        in_thread(&th_bench, 53, 40, &nova, "timers are usually a heap vs wheel thing, happy to look at it at the meetup"),
        in_thread(&th_bench, 54, 22, &me, "can you push the harness? I'd like to run it on my laptop too"),
        in_thread(&th_bench, 55, 20, &juniper, "pushed to the `bench` branch"),
    ]
    .iter()
    .filter_map(Message::from_json)
    .collect();
    let tlog = c.logs.entry(th_bench.clone()).or_default();
    tlog.messages = bench;
    tlog.loaded = true;
    tlog.reached_start = true;
    tlog.scroll_to_bottom = true;
    for (post, n, mins, who, text, extra) in [
        (&post_borrow, 60, 2 * 1440, &sasha, "I'm pushing closures into a `Vec` inside a `for` loop and each one borrows the loop variable. The compiler says the borrow doesn't live long enough — do I need `move` here, or is there a nicer way?", json!({ "reactions": [{ "emoji": { "name": "👍" }, "count": 3, "me": false }] })),
        (&post_egui, 61, 300, &rin, "Made a small plotting widget on top of egui's painter: pan, zoom and a hover read-out in about 200 lines. Feedback welcome!", json!({ "reactions": [{ "emoji": { "name": "🎨" }, "count": 7, "me": true }] })),
        (&post_cross, 62, 9 * 1440, &nova, "Include the full error, your toolchain version and what you already tried. Mark your post **Solved** when it is.", json!({})),
        (&post_old, 63, 40 * 1440, &kai, "Linking fails with `undefined reference` to a handful of OpenSSL symbols when targeting aarch64-unknown-linux-gnu.", json!({})),
    ] {
        let mut extra = extra;
        extra["channel_id"] = json!(post);
        extra["id"] = json!(post);
        c.more.openers.insert(post.clone(), Message::from_json(&msg(n, mins, who, text, extra)));
    }
    // Replies inside the first forum post.
    let mut post: Vec<Message> = c.more.openers.get(&post_borrow).cloned().flatten().into_iter().collect();
    post.extend(
        [
            in_thread(&post_borrow, 70, 2 * 1440 - 20, &nova, "`move` is the fix: each closure then owns its own copy of the loop variable instead of borrowing it."),
            in_thread(&post_borrow, 71, 2 * 1440 - 15, &sasha, "that did it, thank you! marking as solved"),
            in_thread(&post_borrow, 72, 35, &milo, "for anyone finding this later: the same applies to `thread::spawn` in a loop"),
        ]
        .iter()
        .filter_map(Message::from_json),
    );
    let plog = c.logs.entry(post_borrow.clone()).or_default();
    plog.messages = post;
    plog.loaded = true;
    plog.reached_start = true;
    plog.scroll_to_bottom = true;
    // Pinned messages and recent mentions.
    let general = c.logs.get(&c_general).map(|l| l.messages.clone()).unwrap_or_default();
    c.more.pins.insert(c_general.clone(), general.iter().filter(|m| m.content.starts_with("Reminder") || m.content.starts_with("`toml`")).cloned().rev().collect());
    c.more.mentions = general.iter().filter(|m| m.content.starts_with("@Ferris")).cloned().collect();
    (c.more.mentions_loaded, c.more.mentions_end) = (true, true);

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
        v @ ("settings" | "plugins" | "appearance" | "voice-settings" | "profiles" | "connections" | "apps" | "keybinds" | "accessibility" | "streamer" | "nitro" | "privacy" | "games") => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(c_general.clone());
            c.settings_open = Some(match v {
                "plugins" => SettingsPage::Plugins,
                "profiles" => SettingsPage::Profiles,
                "connections" => SettingsPage::Connections,
                "apps" => SettingsPage::AuthorizedApps,
                "keybinds" => SettingsPage::Keybinds,
                "accessibility" => SettingsPage::Accessibility,
                "streamer" => SettingsPage::StreamerMode,
                "nitro" => SettingsPage::Nitro,
                "privacy" => SettingsPage::Privacy,
                "games" => SettingsPage::Games,
                "appearance" => SettingsPage::Appearance,
                "voice-settings" => SettingsPage::Voice,
                _ => SettingsPage::Account,
            });
            c.settings.extra.games = vec![crate::settings::Game { name: "Hollow Knight".into(), exe: "hollow_knight.exe".into() }, crate::settings::Game { name: "Factorio".into(), exe: "factorio.exe".into() }];
            c.more.playing = Some("Factorio".into());
            c.more.fetched.insert("user-settings", json!({ "explicit_content_filter": 1, "default_guilds_restricted": false, "friend_source_flags": { "all": false, "mutual_friends": true, "mutual_guilds": false }, "show_current_game": true }));
            c.more.fetched.insert("connections", json!([
                { "type": "github", "id": "1", "name": "ferris-the-crab", "verified": true, "visibility": 1 },
                { "type": "spotify", "id": "2", "name": "Ferris", "verified": true, "visibility": 0 },
            ]));
            c.more.fetched.insert("oauth-tokens", json!([
                { "id": "71", "scopes": ["identify", "guilds"], "application": { "name": "Crate Tracker", "description": "Tells you when your favourite crates publish a new version." } },
                { "id": "72", "scopes": ["identify"], "application": { "name": "Rust Playground Sign-in", "description": "" } },
            ]));
        }
        "forum" | "new-post" | "forum-view" => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(c_forum.clone());
            c.arrive();
            if view == Some("new-post") {
                let f = c.more.forums.entry(c_forum.clone()).or_default();
                f.composing = true;
                f.title = "Lifetime error when returning an iterator".into();
                f.post_tags = vec![tag_q.clone()];
            }
            if view == Some("forum-view") {
                c.more.popover = Some(Popover::ForumView { channel_id: c_forum.clone(), anchor: egui::pos2(900.0, 150.0) });
            }
        }
        "search" => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(c_general.clone());
            c.arrive();
            c.run(crate::ui::net::Do::SearchText("meetup".into()));
            c.run(crate::ui::net::Do::Search { offset: 0, oldest_first: false });
        }
        "server-settings" | "server-roles" | "server-invites" | "server-bans" | "events" | "edit-channel" | "translate" | "soundboard" | "edit-voice" | "edit-role" | "new-event" | "server-members" | "audit-log" | "channel-perms" => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(c_general.clone());
            c.arrive();
            use crate::ui::manage::{EditChannel, Page, ServerSettings, demo_events};
            c.more.events.insert(g1.clone(), demo_events(now, &c_lounge));
            c.more.guild_invites.insert(g1.clone(), vec![
                json!({ "code": "kX7mQp2a", "inviter": user_json(&nova), "channel": { "name": "welcome" }, "uses": 212, "max_uses": 0, "expires_at": null }),
                json!({ "code": "Rt9wLm4z", "inviter": user_json(&milo), "channel": { "name": "general" }, "uses": 3, "max_uses": 10, "expires_at": iso(now + 5 * day) }),
            ]);
            c.more.bans.insert(g1.clone(), vec![(u(&rin), "Spamming invite links".to_owned())]);
            let role_id = |name: &str| c.guild(&g1).and_then(|g| g.roles.iter().find(|r| r.name == name).map(|r| r.id.clone())).unwrap_or_default();
            let (r_admin, r_mod, r_contrib) = (role_id("Admin"), role_id("Moderator"), role_id("Contributor"));
            c.more.fetched.insert("members", json!({ "members": [
                { "member": { "user": user_json(&nova), "roles": [r_admin] } },
                { "member": { "user": user_json(&milo), "roles": [r_mod] } },
                { "member": { "user": user_json(&kai), "roles": [r_contrib.clone()], "nick": "kai (afk)" } },
                { "member": { "user": user_json(&rin), "roles": [] } },
            ] }));
            let stamp = |ago: i64| (((now - ago) - 1_420_070_400_000) << 22).to_string();
            c.more.fetched.insert("audit", json!({
                "users": [user_json(&nova), user_json(&milo), user_json(&rin)],
                "audit_log_entries": [
                    { "id": stamp(600_000), "user_id": nova.id, "target_id": rin.id, "action_type": 22, "reason": "Spamming invite links" },
                    { "id": stamp(7_200_000), "user_id": milo.id, "target_id": c_general, "action_type": 11 },
                    { "id": stamp(day), "user_id": nova.id, "target_id": r_contrib, "action_type": 30 },
                    { "id": stamp(2 * day), "user_id": milo.id, "target_id": "0", "action_type": 62, "changes": [{ "key": "name", "old_value": "ferris_party" }] },
                ],
            }));
            let page = match view {
                Some("server-roles") => Page::Roles,
                Some("server-invites") => Page::Invites,
                Some("server-bans") => Page::Bans,
                Some("server-members") => Page::Members,
                Some("audit-log") => Page::AuditLog,
                _ => Page::Overview,
            };
            c.modal = match view {
                Some("events") => Some(Modal::Events(g1.clone())),
                Some("edit-voice") => c.find_channel(&c_lounge).map(|ch| Modal::EditChannel(EditChannel::new(ch))),
                Some("soundboard") => {
                    c.more.fetched.insert("sounds-default", json!([
                        { "name": "quack", "sound_id": "1", "emoji_name": "🦆" }, { "name": "airhorn", "sound_id": "2", "emoji_name": "🔊" },
                        { "name": "cricket", "sound_id": "3", "emoji_name": "🦗" }, { "name": "golf clap", "sound_id": "4", "emoji_name": "👏" },
                        { "name": "sad horn", "sound_id": "5", "emoji_name": "🎺" }, { "name": "ba dum tss", "sound_id": "6", "emoji_name": "🥁" },
                    ]));
                    c.more.fetched.insert("sounds-guild", json!({ "items": [{ "name": "it compiles", "sound_id": "9", "emoji_name": "🦀" }, { "name": "borrow checker", "sound_id": "10" }] }));
                    Some(Modal::Soundboard(crate::ui::vc_more::Soundboard { channel_id: c_lounge.clone(), guild_id: Some(g1.clone()) }))
                }
                Some("translate") => Some(Modal::Translate(crate::ui::translate::TranslateSettings::of(&c.settings.options))),
                Some("channel-perms") => Some(Modal::ChannelPerms(crate::ui::manage3::ChannelPerms::new(&c_general))),
                Some("new-event") => Some(Modal::NewEvent(crate::ui::manage2::NewEvent::new(&g1))),
                Some("edit-role") => c.guild(&g1).and_then(|g| g.roles.iter().find(|r| r.name == "Moderator").map(|r| Modal::EditRole(crate::ui::manage2::RoleEdit::of(&g.id, r)))),
                Some("edit-channel") => c.find_channel(&c_general).map(|ch| Modal::EditChannel(EditChannel::new(ch))),
                _ => c.guild(&g1).map(|g| Modal::ServerSettings(Box::new(ServerSettings::new(g, page)))),
            };
        }
        "stage" | "stage-offer" => {
            c.selected_guild = Some(g1.clone());
            c.join_voice(&c_lounge);
            c.selected_channel = Some(c_lounge.clone());
            c.arrive();
            // Made-up pictures: a fake desktop for the stream, a plain one for the camera.
            let (w, h) = (640usize, 360usize);
            let mut screen = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) * 4;
                    let bar = y < 22;
                    let win = (80..420).contains(&x) && (60..300).contains(&y);
                    let px: [u8; 4] = if bar { [32, 34, 40, 255] } else if win { if y < 84 { [58, 62, 74, 255] } else { [24, 26, 32, 255] } } else { [(40 + x / 8) as u8, (70 + y / 6) as u8, 140, 255] };
                    screen[i..i + 4].copy_from_slice(&px);
                }
            }
            let cam: Vec<u8> = (0..w * h).flat_map(|i| [(60 + (i / w) / 6) as u8, 80, (120 - (i / w) / 8) as u8, 255]).collect();
            if view == Some("stage") {
                c.more.watching = Some(kai.id.clone());
                crate::video::put(&crate::video::stream_key(&kai.id), w, h, screen);
            }
            c.more.camera = true;
            if let Some(vs) = c.voice_states.get_mut(&me.id) {
                vs.self_video = true;
            }
            crate::video::put(crate::camera::PREVIEW, w, h, cam);
        }
        "call" => {
            c.selected_guild = None;
            c.selected_channel = Some(dm_nova.clone());
            c.arrive();
            c.more.calls.insert(dm_nova.clone(), vec![me.id.clone()]);
        }
        "post" => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(post_borrow.clone());
        }
        other => {
            c.selected_guild = Some(g1.clone());
            c.selected_channel = Some(c_general.clone());
            c.arrive();
            let under = |x: f32| egui::pos2(x, 73.0);
            match other {
                "thread" => c.more.side = Some(Side::Thread(th_bench.clone())),
                "new-thread" => c.more.side = Some(Side::New(NewThread { parent: c_general.clone(), name: "Snack rota".into(), ..Default::default() })),
                "pins" => c.more.popover = Some(Popover::Pins { channel_id: c_general.clone(), anchor: under(984.0) }),
                "notify" => c.more.popover = Some(Popover::Notify { channel_id: c_general.clone(), anchor: under(944.0) }),
                "threads" => c.more.popover = Some(Popover::Threads { channel_id: c_general.clone(), search: String::new(), anchor: under(904.0) }),
                "inbox" => c.more.popover = Some(Popover::Inbox { tab: InboxTab::ForYou, anchor: egui::pos2(1106.0, 28.0) }),
                "unreads" => c.more.popover = Some(Popover::Inbox { tab: InboxTab::Unreads, anchor: egui::pos2(1106.0, 28.0) }),
                "mentions" => c.more.popover = Some(Popover::Inbox { tab: InboxTab::Mentions, anchor: egui::pos2(1106.0, 28.0) }),
                "guild-menu" => drop(ctx.data_mut(|d| d.insert_temp(egui::Id::new("demo-open"), "guild-menu"))),
                "thread-menu" => {
                    c.more.side = Some(Side::Thread(th_bench.clone()));
                    drop(ctx.data_mut(|d| d.insert_temp(egui::Id::new("demo-open"), "thread-menu")));
                }
                "gifs" | "stickers" | "emoji-picker" => {
                    let tab = match other {
                        "gifs" => PickerTab::Gifs,
                        "stickers" => PickerTab::Stickers,
                        _ => PickerTab::Emoji,
                    };
                    c.more.gifs.categories = crate::ui::picker::demo_categories();
                    c.emoji_picker = Some(EmojiPicker { target: PickerTarget::Composer, tab, message: None, anchor: egui::pos2(1007.0, 737.0), search: String::new() });
                }
                _ => {}
            }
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

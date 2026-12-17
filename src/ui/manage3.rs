//! More of Server Settings: the member list, the audit log, and the window
//! for a channel's permission overrides.

use super::client::{Action, Client, Modal};
use super::manage::{empty_note, list_row, page_title, row_button};
use super::net::Do;
use super::popups::{backdrop, dialog};
use super::servers::{Confirm, choice, corner_close};
use super::widgets::*;
use crate::backend::{Done, Method};
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use serde_json::{Value, json};

pub const VIEW_AUDIT_LOG: u64 = 1 << 7;

/// When a Discord ID was made, in your own time zone.
pub fn id_time(id: &str) -> String {
    let Ok(n) = id.parse::<u64>() else { return String::new() };
    let ms = (n >> 22) + 1_420_070_400_000;
    match chrono::DateTime::from_timestamp_millis(ms as i64) {
        Some(t) => t.with_timezone(&chrono::Local).format("%b %-d, %Y · %-I:%M %p").to_string(),
        None => String::new(),
    }
}

/// A list a page asked for: still coming, failed, or here.
fn fetched<'a>(ui: &mut Ui, c: &'a Client, key: &'static str) -> Option<&'a Value> {
    match c.more.fetched.get(key) {
        None => {
            empty_note(ui, "Loading...");
            None
        }
        Some(v) if v.get("error").is_some() => {
            empty_note(ui, &format!("Couldn't load this: {}", v["error"].as_str().unwrap_or("unknown error")));
            None
        }
        Some(v) => Some(v),
    }
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------

/// The member part of a search result, whichever way it is wrapped.
fn member_of(item: &Value) -> &Value {
    if item["member"].is_object() { &item["member"] } else { item }
}

pub fn members(ui: &mut Ui, c: &Client, g: &Guild, perms: u64, acts: &mut Vec<Action>) {
    let pal = p();
    page_title(ui, "Members", "Everyone in this server. Shows the first 100 members Discord returns.");
    let Some(v) = fetched(ui, c, "members") else { return };
    let list: Vec<&Value> = v["members"].as_array().or(v.as_array()).into_iter().flatten().map(member_of).collect();
    let id = Id::new("member-filter");
    let mut filter = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_default();
    field(ui, &mut filter, "Search members", ui.available_width().min(320.0));
    ui.data_mut(|d| d.insert_temp(id, filter.clone()));
    ui.add_space(16.0);
    let needle = filter.trim().to_lowercase();
    let me = c.me_id();
    let mut shown = 0;
    for m in list {
        let Some(u) = User::from_json(&m["user"]) else { continue };
        let nick = m["nick"].as_str().unwrap_or("");
        if !needle.is_empty() && ![u.username.as_str(), u.display_name(), nick].iter().any(|s| s.to_lowercase().contains(&needle)) {
            continue;
        }
        shown += 1;
        let row = list_row(ui, 56.0);
        if !ui.is_rect_visible(row) {
            continue;
        }
        let held: Vec<String> = m["roles"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(str::to_owned)).collect();
        avatar(ui, Rect::from_center_size(pos2(row.left() + 28.0, row.center().y), Vec2::splat(32.0)), &u.avatar_url_sized(64, false), u.display_name(), None, pal.chat, false);
        let name = if nick.is_empty() { u.display_name().to_owned() } else { nick.to_owned() };
        text_fit(ui.painter(), pos2(row.left() + 56.0, row.center().y - 9.0), Align2::LEFT_CENTER, &name, fm(16.0), pal.header, row.width() * 0.35);
        let mut names: Vec<&str> = g.roles.iter().filter(|r| held.contains(&r.id)).map(|r| r.name.as_str()).collect();
        names.truncate(4);
        let sub = if names.is_empty() { u.username.clone() } else { format!("{} · {}", u.username, names.join(", ")) };
        text_fit(ui.painter(), pos2(row.left() + 56.0, row.center().y + 11.0), Align2::LEFT_CENTER, &sub, f(12.0), pal.secondary, row.width() - 300.0);
        let owner = g.owner_id.as_deref() == Some(u.id.as_str());
        if u.id == me || owner {
            let tag = if owner { "Owner" } else { "You" };
            ui.painter().text(pos2(row.right() - 12.0, row.center().y), Align2::RIGHT_CENTER, tag, f(12.0), pal.muted);
            continue;
        }
        let mut at = row;
        if perms & BAN_MEMBERS != 0 {
            if row_button(ui, at, Id::new(("m-ban", &u.id)), "Ban", true) {
                acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                    title: format!("Ban {name}"),
                    body: format!("Are you sure you want to ban {name}? They won't be able to rejoin until they are unbanned."),
                    yes: "Ban",
                    danger: true,
                    act: Some(Do::Rest { method: Method::Put, path: format!("/guilds/{}/bans/{}", g.id, u.id), body: Some(json!({ "delete_message_seconds": 0 })), done: Done::MemberGone(u.id.clone(), "Member banned.") }),
                })));
            }
            at = at.translate(vec2(-64.0, 0.0));
        }
        if perms & KICK_MEMBERS != 0 {
            if row_button(ui, at, Id::new(("m-kick", &u.id)), "Kick", true) {
                acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                    title: format!("Kick {name}"),
                    body: format!("Are you sure you want to kick {name}? They can rejoin with a new invite."),
                    yes: "Kick",
                    danger: true,
                    act: Some(Do::Rest { method: Method::Delete, path: format!("/guilds/{}/members/{}", g.id, u.id), body: None, done: Done::MemberGone(u.id.clone(), "Member kicked.") }),
                })));
            }
            at = at.translate(vec2(-66.0, 0.0));
        }
        if perms & (1 << 40) != 0 {
            if row_button(ui, at, Id::new(("m-timeout", &u.id)), "Timeout", true) {
                let until = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
                acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                    title: format!("Timeout {name}"),
                    body: format!("{name} won't be able to send messages, react or join voice for 1 hour."),
                    yes: "Timeout",
                    danger: true,
                    act: Some(Do::Rest { method: Method::Patch, path: format!("/guilds/{}/members/{}", g.id, u.id), body: Some(json!({ "communication_disabled_until": until })), done: Done::Say("Member timed out for 1 hour.") }),
                })));
            }
            at = at.translate(vec2(-98.0, 0.0));
        }
        if perms & MANAGE_ROLES != 0 && row_button(ui, at, Id::new(("m-roles", &u.id)), "Roles", false) {
            acts.push(Action::OpenModal(Modal::MemberRoles(MemberRoles { guild_id: g.id.clone(), user_id: u.id.clone(), name, roles: held })));
        }
    }
    if shown == 0 {
        empty_note(ui, "No members match.");
    }
}

pub struct MemberRoles {
    guild_id: String,
    user_id: String,
    name: String,
    roles: Vec<String>,
}

pub fn member_roles(ctx: &egui::Context, c: &Client, w: &mut MemberRoles, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(g) = c.guild(&w.guild_id) else { return true };
    let pal = p();
    let width = 400.0;
    dialog(ctx, "member-roles", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new(format!("Roles for {}", w.name)).font(fh(20.0)).color(pal.header));
        ui.add_space(16.0);
        let mut list: Vec<&Role> = g.roles.iter().filter(|r| r.id != g.id && !r.managed).collect();
        list.sort_by_key(|r| std::cmp::Reverse(r.position));
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            ui.set_width(width);
            if list.is_empty() {
                ui.label(RichText::new("This server has no roles to give.").font(f(14.0)).color(pal.muted));
            }
            for r in list {
                let mut on = w.roles.contains(&r.id);
                ui.horizontal(|ui| {
                    let col = if r.color == 0 { pal.text } else { Color32::from_rgb((r.color >> 16) as u8, (r.color >> 8) as u8, r.color as u8) };
                    ui.label(RichText::new(&r.name).font(fm(16.0)).color(col));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if switch(ui, &mut on).changed() {
                            if on {
                                w.roles.push(r.id.clone());
                            } else {
                                w.roles.retain(|x| x != &r.id);
                            }
                        }
                    });
                });
                ui.add_space(10.0);
            }
        });
        ui.add_space(20.0);
        match button_row(ui, width, &[("Cancel", pal.input), ("Save Changes", pal.accent)]) {
            Some(0) => close = true,
            Some(_) => {
                acts.push(Action::Do(Do::Rest {
                    method: Method::Patch,
                    path: format!("/guilds/{}/members/{}", w.guild_id, w.user_id),
                    body: Some(json!({ "roles": w.roles })),
                    done: Done::Member("Roles updated."),
                }));
                close = true;
            }
            None => {}
        }
    });
    close
}

// ---------------------------------------------------------------------------
// Audit log
// ---------------------------------------------------------------------------

/// What an audit log entry did, as "<who> <this> <target>".
pub fn audit_action(kind: u64) -> &'static str {
    match kind {
        1 => "updated the server",
        10 => "created the channel",
        11 => "updated the channel",
        12 => "deleted the channel",
        13 => "created channel permissions for",
        14 => "updated channel permissions for",
        15 => "removed channel permissions for",
        20 => "kicked",
        21 => "pruned inactive members",
        22 => "banned",
        23 => "unbanned",
        24 => "updated the member",
        25 => "changed the roles of",
        26 => "moved a member to another voice channel",
        27 => "disconnected a member from voice",
        28 => "added the app",
        30 => "created the role",
        31 => "updated the role",
        32 => "deleted the role",
        40 => "created an invite",
        41 => "updated an invite",
        42 => "deleted an invite",
        50 => "created the webhook",
        51 => "updated the webhook",
        52 => "deleted the webhook",
        60 => "created the emoji",
        61 => "renamed the emoji",
        62 => "deleted the emoji",
        72 => "deleted messages by",
        73 => "bulk deleted messages in",
        74 => "pinned a message by",
        75 => "unpinned a message by",
        80 => "added the integration",
        81 => "updated the integration",
        82 => "removed the integration",
        83 => "started a stage",
        84 => "updated a stage",
        85 => "ended a stage",
        90 => "created the sticker",
        91 => "updated the sticker",
        92 => "deleted the sticker",
        100 => "scheduled the event",
        101 => "updated the event",
        102 => "cancelled the event",
        110 => "created the thread",
        111 => "updated the thread",
        112 => "deleted the thread",
        121 => "updated app command permissions",
        140 => "created the AutoMod rule",
        141 => "updated the AutoMod rule",
        142 => "deleted the AutoMod rule",
        143 => "had AutoMod block a message by",
        144 => "had AutoMod flag a message by",
        145 => "had AutoMod time out",
        _ => "made a change",
    }
}

/// The name of what an entry was about, from everything the answer carries.
fn audit_target(log: &Value, e: &Value, g: &Guild) -> String {
    let id = e["target_id"].as_str().unwrap_or("");
    let by_id = |list: &str| log[list].as_array().into_iter().flatten().find(|x| x["id"].as_str() == Some(id));
    if let Some(u) = by_id("users").and_then(User::from_json) {
        return u.display_name().to_owned();
    }
    if let Some(r) = g.roles.iter().find(|r| r.id == id) {
        return format!("@{}", r.name);
    }
    if let Some(ch) = g.channels.iter().find(|ch| ch.id == id) {
        return format!("#{}", ch.name);
    }
    for list in ["guild_scheduled_events", "threads", "webhooks", "integrations"] {
        if let Some(n) = by_id(list).and_then(|x| x["name"].as_str()) {
            return n.to_owned();
        }
    }
    // Deleted things only leave their old name in the list of changes.
    for ch in e["changes"].as_array().into_iter().flatten().filter(|ch| ch["key"] == "name") {
        if let Some(n) = ch["new_value"].as_str().or(ch["old_value"].as_str()) {
            return n.to_owned();
        }
    }
    String::new()
}

pub fn audit_log(ui: &mut Ui, c: &Client, g: &Guild) {
    let pal = p();
    page_title(ui, "Audit Log", "The last 50 changes made to this server, newest first.");
    let Some(log) = fetched(ui, c, "audit") else { return };
    let entries = log["audit_log_entries"].as_array().cloned().unwrap_or_default();
    if entries.is_empty() {
        return empty_note(ui, "No changes have been logged yet.");
    }
    for e in &entries {
        let row = list_row(ui, 56.0);
        if !ui.is_rect_visible(row) {
            continue;
        }
        let who = e["user_id"].as_str().and_then(|id| log["users"].as_array()?.iter().find(|u| u["id"].as_str() == Some(id))).and_then(User::from_json);
        let who_name = who.as_ref().map_or("Someone", |u| u.display_name());
        if let Some(u) = &who {
            avatar(ui, Rect::from_center_size(pos2(row.left() + 28.0, row.center().y), Vec2::splat(32.0)), &u.avatar_url_sized(64, false), who_name, None, pal.chat, false);
        }
        let line = format!("{who_name} {} {}", audit_action(e["action_type"].as_u64().unwrap_or(0)), audit_target(log, e, g));
        text_fit(ui.painter(), pos2(row.left() + 56.0, row.center().y - 9.0), Align2::LEFT_CENTER, line.trim_end(), fm(15.0), pal.header, row.width() - 68.0);
        let mut sub = id_time(e["id"].as_str().unwrap_or(""));
        if let Some(r) = e["reason"].as_str().filter(|r| !r.is_empty()) {
            sub.push_str(&format!(" · Reason: {r}"));
        }
        text_fit(ui.painter(), pos2(row.left() + 56.0, row.center().y + 11.0), Align2::LEFT_CENTER, &sub, f(12.0), pal.secondary, row.width() - 68.0);
    }
}

// ---------------------------------------------------------------------------
// Channel permissions
// ---------------------------------------------------------------------------

/// The permissions that mean something on one channel.
pub const CHANNEL_PERMS: &[(u64, &str)] = &[
    (VIEW_CHANNEL, "View Channel"),
    (MANAGE_CHANNELS, "Manage Channel"),
    (MANAGE_ROLES, "Manage Permissions"),
    (CREATE_INVITE, "Create Invite"),
    (SEND_MESSAGES, "Send Messages"),
    (SEND_IN_THREADS, "Send Messages in Threads"),
    (CREATE_PUBLIC_THREADS, "Create Public Threads"),
    (CREATE_PRIVATE_THREADS, "Create Private Threads"),
    (1 << 14, "Embed Links"),
    (1 << 15, "Attach Files"),
    (1 << 6, "Add Reactions"),
    (1 << 18, "Use External Emoji"),
    (1 << 17, "Mention @everyone, @here and All Roles"),
    (MANAGE_MESSAGES, "Manage Messages"),
    (MANAGE_THREADS, "Manage Threads"),
    (READ_HISTORY, "Read Message History"),
    (1 << 20, "Connect"),
    (1 << 21, "Speak"),
    (1 << 9, "Video"),
    (1 << 22, "Mute Members"),
    (1 << 24, "Move Members"),
];

pub struct ChannelPerms {
    channel_id: String,
    /// Which role is being edited, and the role the switches were last loaded for.
    role: usize,
    loaded: Option<usize>,
    allow: u64,
    deny: u64,
    /// The name being typed to add a member, and the members added so far (id, name).
    add: String,
    added: Vec<(String, String)>,
}

impl ChannelPerms {
    pub fn new(channel_id: &str) -> Self {
        ChannelPerms { channel_id: channel_id.to_owned(), role: 0, loaded: None, allow: 0, deny: 0, add: String::new(), added: Vec::new() }
    }
}

/// Someone by exact username, or else by display name, whatever the case.
pub fn find_user<'a>(users: impl Iterator<Item = &'a User> + Clone, typed: &str) -> Option<&'a User> {
    let t = typed.trim().trim_start_matches('@').to_lowercase();
    if t.is_empty() {
        return None;
    }
    users.clone().find(|u| u.username.to_lowercase() == t).or_else(|| users.clone().find(|u| u.display_name().to_lowercase() == t))
}

/// Move one permission between denied (-1), inherited (0) and allowed (1).
pub fn set_override(allow: &mut u64, deny: &mut u64, bit: u64, state: i8) {
    *allow &= !bit;
    *deny &= !bit;
    match state {
        1 => *allow |= bit,
        -1 => *deny |= bit,
        _ => {}
    }
}

pub fn channel_perms(ctx: &egui::Context, c: &Client, w: &mut ChannelPerms, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(ch) = c.find_channel(&w.channel_id) else { return true };
    let Some(g) = ch.guild_id.as_deref().and_then(|id| c.guild(id)) else { return true };
    let pal = p();
    let width = 460.0;
    // @everyone first, then the roles from the top down.
    let mut roles: Vec<&Role> = g.roles.iter().filter(|r| r.id != g.id).collect();
    roles.sort_by_key(|r| std::cmp::Reverse(r.position));
    if let Some(everyone) = g.roles.iter().find(|r| r.id == g.id) {
        roles.insert(0, everyone);
    }
    // Everyone who can have an override here: (id, name, is a member).
    let mut targets: Vec<(String, String, bool)> = roles.iter().map(|r| (r.id.clone(), r.name.clone(), false)).collect();
    for o in ch.overwrites.iter().filter(|o| o.is_member) {
        let name = c.users.get(&o.id).map_or_else(|| o.id.clone(), |u| u.display_name().to_owned());
        targets.push((o.id.clone(), format!("{name} (member)"), true));
    }
    for (id, name) in &w.added {
        if !targets.iter().any(|t| t.2 && &t.0 == id) {
            targets.push((id.clone(), format!("{name} (member)"), true));
        }
    }
    let Some(target) = targets.get(w.role).or(targets.first()).cloned() else { return true };
    let existing = ch.overwrites.iter().find(|o| o.is_member == target.2 && o.id == target.0);
    if w.loaded != Some(w.role) {
        w.loaded = Some(w.role);
        (w.allow, w.deny) = existing.map_or((0, 0), |o| (o.allow, o.deny));
    }
    dialog(ctx, "channel-perms", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new("Channel Permissions").font(fh(20.0)).color(pal.header));
        ui.add_space(4.0);
        ui.label(RichText::new(format!("#{}", ch.name)).font(f(14.0)).color(pal.secondary));
        ui.add_space(16.0);
        form_label(ui, "Role or Member", false);
        let options: Vec<(usize, &str)> = targets.iter().enumerate().map(|(i, t)| (i, t.1.as_str())).collect();
        choice(ui, "perm-role", &mut w.role, &options, width);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            field(ui, &mut w.add, "Add a member by username", width - 78.0);
            if button(ui, "Add", pal.input, 70.0).clicked() {
                match find_user(c.users.values(), &w.add) {
                    Some(u) => {
                        let at = targets.iter().position(|t| t.2 && t.0 == u.id).unwrap_or(targets.len());
                        if at == targets.len() {
                            w.added.push((u.id.clone(), u.display_name().to_owned()));
                        }
                        w.role = at;
                        w.add.clear();
                    }
                    None => acts.push(Action::Toast("Nobody Ferrocord has seen has that username.".into())),
                }
            }
        });
        ui.add_space(16.0);
        egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 360.0).max(160.0)).show(ui, |ui| {
            ui.set_width(width);
            for (bit, name) in CHANNEL_PERMS {
                let (row, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
                text_fit(ui.painter(), pos2(row.left(), row.center().y), Align2::LEFT_CENTER, name, f(16.0), pal.text, width - 120.0);
                let now: i8 = if w.allow & bit != 0 { 1 } else if w.deny & bit != 0 { -1 } else { 0 };
                for (i, (state, mark, col)) in [(-1i8, "✕", pal.red), (0, "/", pal.secondary), (1, "✓", pal.green)].into_iter().enumerate() {
                    let b = Rect::from_min_size(pos2(row.right() - 102.0 + i as f32 * 34.0, row.center().y - 14.0), vec2(32.0, 28.0));
                    let resp = ui.interact(b, Id::new(("perm", *bit, state)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    let on = now == state;
                    ui.painter().rect(b, 4.0, if on { col } else if resp.hovered() { pal.hover } else { Color32::TRANSPARENT }, Stroke::new(1.0, pal.border), StrokeKind::Inside);
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, mark, fm(14.0), if on { Color32::WHITE } else { col });
                    if resp.on_hover_text(["Deny", "Use the role's own setting", "Allow"][i]).clicked() {
                        set_override(&mut w.allow, &mut w.deny, *bit, state);
                    }
                }
            }
        });
        ui.add_space(20.0);
        let path = format!("/channels/{}/permissions/{}", ch.id, target.0);
        let mut buttons = vec![("Cancel", pal.input)];
        if existing.is_some() {
            buttons.push(("Remove Override", pal.red));
        }
        buttons.push(("Save Changes", pal.accent));
        let last = buttons.len() - 1;
        match button_row(ui, width, &buttons) {
            Some(0) => close = true,
            Some(i) if i == last => {
                // Keep the bits this window doesn't show.
                let body = json!({ "type": if target.2 { 1 } else { 0 }, "allow": w.allow.to_string(), "deny": w.deny.to_string() });
                acts.push(Action::Do(Do::Rest { method: Method::Put, path, body: Some(body), done: Done::Say("Permissions saved.") }));
                close = true;
            }
            Some(_) => {
                acts.push(Action::Do(Do::Rest { method: Method::Delete, path, body: None, done: Done::Say("Override removed.") }));
                close = true;
            }
            None => {}
        }
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_have_three_states() {
        let (mut a, mut d) = (0b1, 0b10);
        set_override(&mut a, &mut d, 0b10, 1);
        assert_eq!((a, d), (0b11, 0));
        set_override(&mut a, &mut d, 0b1, -1);
        assert_eq!((a, d), (0b10, 0b1));
        set_override(&mut a, &mut d, 0b1, 0);
        assert_eq!((a, d), (0b10, 0));
    }

    #[test]
    fn members_are_read_wrapped_or_bare() {
        let m = json!({ "user": { "id": "1" } });
        assert_eq!(member_of(&json!({ "member": m.clone() })), &m);
        assert_eq!(member_of(&m), &m);
    }

    #[test]
    fn ids_carry_their_date() {
        // Discord's own example snowflake: 2016-04-30 11:18:25 UTC.
        let ms = (175928847299117063u64 >> 22) + 1_420_070_400_000;
        assert_eq!(ms, 1462015105796);
        assert!(id_time("175928847299117063").contains("2016"));
        assert_eq!(id_time("nope"), "");
    }

    #[test]
    fn audit_entries_have_words() {
        assert_eq!(audit_action(22), "banned");
        assert_eq!(audit_action(9999), "made a change");
    }
}

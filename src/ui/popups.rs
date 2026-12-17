//! Menus, the profile popout, dialogs, the emoji picker and the oneko cat.

use super::chat::message_link;
use super::client::{Action, Client, Modal, PickerTab, PickerTarget, SettingsPage};
use super::net::Do;
use super::servers::{Confirm, CreateChannel, EditThread};
use super::icons::{self, Icon};
use super::markup::{self, Cx};
use super::widgets::*;
use crate::backend::{Command, Done, Method};
use crate::model::*;
use crate::settings::ReverseSearchEngine;
use crate::theme::p;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Key, Order, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Menu building blocks
// ---------------------------------------------------------------------------

/// Text colour for things that delete or leave.
const DANGER: Color32 = Color32::from_rgb(0xf2, 0x3f, 0x43);

fn menu_row(ui: &mut Ui, danger: bool) -> (Rect, egui::Response, Color32) {
    let pal = p();
    ui.set_max_width(ui.available_width().clamp(204.0, 240.0));
    let w = ui.available_width().max(204.0);
    ui.set_min_width(204.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.painter().rect_filled(r, 4.0, if danger { DANGER.gamma_multiply(0.12) } else { pal.hover });
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fg = if danger { DANGER } else if hov { pal.header } else { pal.text };
    (r, resp, fg)
}

/// A Discord-style menu row. Returns true when clicked.
pub fn menu_item(ui: &mut Ui, label: &str, icon: Option<Icon>, danger: bool) -> bool {
    let (r, resp, fg) = menu_row(ui, danger);
    text_fit(ui.painter(), pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, label, fm(14.0), fg, r.width() - 44.0);
    if let Some(ic) = icon {
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(20.0)), ic, fg);
    }
    resp.clicked()
}

/// A row with round "pick one" markers, and an optional second line.
pub fn menu_radio(ui: &mut Ui, label: &str, sub: Option<&str>, on: bool) -> bool {
    let pal = p();
    let (r, resp, fg) = menu_row(ui, false);
    let dy = if sub.is_some() { 7.0 } else { 0.0 };
    text_fit(ui.painter(), pos2(r.left() + 8.0, r.center().y - dy), Align2::LEFT_CENTER, label, fm(14.0), fg, r.width() - 44.0);
    if let Some(s) = sub {
        text_fit(ui.painter(), pos2(r.left() + 8.0, r.center().y + 8.0), Align2::LEFT_CENTER, s, f(12.0), pal.muted, r.width() - 44.0);
    }
    let at = pos2(r.right() - 18.0, r.center().y);
    ui.painter().circle_stroke(at, if on { 6.5 } else { 8.5 }, Stroke::new(if on { 5.0 } else { 1.5 }, if on { pal.accent } else { fg }));
    resp.clicked()
}

/// A row that opens another menu beside it.
pub fn submenu(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    let (r, resp, fg) = menu_row(ui, false);
    text_fit(ui.painter(), pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, label, fm(14.0), fg, r.width() - 44.0);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(16.0)), Icon::ChevronRight, fg);
    egui::containers::menu::SubMenu::new().show(ui, &resp, add);
}

pub fn menu_check(ui: &mut Ui, label: &str, on: bool) -> bool {
    let pal = p();
    let (r, resp, fg) = menu_row(ui, false);
    text_fit(ui.painter(), pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, label, fm(14.0), fg, r.width() - 44.0);
    let b = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(18.0));
    if on {
        ui.painter().rect_filled(b, 4.0, pal.accent);
        icons::paint(ui.painter(), b.shrink(3.0), Icon::Check, Color32::WHITE);
    } else {
        ui.painter().rect_stroke(b, 4.0, Stroke::new(1.5, fg), egui::StrokeKind::Inside);
    }
    resp.clicked()
}

pub fn menu_sep(ui: &mut Ui) {
    let pal = p();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
    ui.painter().line_segment([pos2(r.left() + 8.0, r.center().y), pos2(r.right() - 8.0, r.center().y)], Stroke::new(1.0, pal.border));
}

macro_rules! item {
    ($ui:expr, $label:expr, $icon:expr, $danger:expr, $body:block) => {
        if menu_item($ui, $label, $icon, $danger) {
            $body
            $ui.close();
        }
    };
}

// ---------------------------------------------------------------------------
// Context menus
// ---------------------------------------------------------------------------

pub fn message_menu(ui: &mut Ui, c: &Client, m: &Message, acts: &mut Vec<Action>) {
    let pal = p();
    let own = m.author.id == c.me_id();
    // Quick reactions
    let qr = &c.settings.options.quick_reactions;
    let n = if c.on("MoreQuickReactions") { qr.len() } else { qr.len().min(4) };
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(200.0);
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for e in qr.iter().take(n) {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
            ui.painter().rect_filled(r, 22.0, if resp.hovered() { pal.selected } else { pal.rail });
            egui::Image::new(twemoji_url(e)).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(24.0)));
            if resp.clicked() {
                acts.push(Action::React { channel_id: m.channel_id.clone(), message_id: m.id.clone(), emoji: e.clone(), add: true });
                ui.close();
            }
        }
    });
    menu_sep(ui);
    item!(ui, "Add Reaction", Some(Icon::AddReaction), false, {
        acts.push(Action::OpenEmojiPicker { target: PickerTarget::Reaction, tab: PickerTab::Emoji, message: Some((m.channel_id.clone(), m.id.clone())), anchor: ui.min_rect().left_top() });
    });
    if own && m.kind == 0 {
        item!(ui, "Edit Message", Some(Icon::Pencil), false, { acts.push(Action::StartEdit(m.clone())); });
    }
    let ch = c.find_channel(&m.channel_id);
    let perms = ch.map(|ch| c.perms(ch)).unwrap_or(0);
    if ch.is_none_or(|ch| c.can_send(ch)) {
        item!(ui, "Reply", Some(Icon::Reply), false, { acts.push(Action::Reply(m.clone())); });
    }
    if let Some(ch) = ch.filter(|ch| matches!(ch.kind, CH_TEXT | CH_ANNOUNCEMENT) && m.thread.is_none() && perms & CREATE_PUBLIC_THREADS != 0) {
        item!(ui, "Create Thread", Some(Icon::Thread), false, {
            acts.push(Action::Do(Do::NewThread { parent: ch.id.clone(), message: Some(Box::new(m.clone())) }));
        });
    }
    if m.guild_id.is_none() || perms & (PIN_MESSAGES | MANAGE_MESSAGES) != 0 {
        item!(ui, if m.pinned { "Unpin Message" } else { "Pin Message" }, Some(Icon::Pin), false, {
            let ask = !ui.input(|i| i.modifiers.shift);
            acts.push(pin_toggle(m, ask));
        });
    }
    if c.on("QuickMention") {
        item!(ui, "Mention Author", Some(Icon::At), false, { acts.push(Action::Mention(m.author.id.clone())); });
    }
    if !m.content.is_empty() {
        item!(ui, "Copy Text", Some(Icon::Copy), false, { acts.push(Action::Copy(m.content.clone(), "text")); });
    }
    if c.on("Translate") && !m.content.is_empty() {
        let label = if c.translations.contains_key(&m.id) { "Hide Translation" } else { "Translate" };
        item!(ui, label, Some(Icon::Translate), false, { acts.push(Action::Translate(m.clone())); });
    }
    item!(ui, "Mark Unread", Some(Icon::Message), false, { acts.push(Action::Do(Do::MarkUnread(Box::new(m.clone())))); });
    item!(ui, "Copy Message Link", Some(Icon::Link), false, { acts.push(Action::Copy(message_link(m), "message link")); });
    if c.on("ViewRaw") {
        item!(ui, "View Raw", Some(Icon::File), false, { acts.push(Action::ViewRaw(m.clone())); });
    }
    if c.on("HideMedia") && (!m.attachments.is_empty() || !m.embeds.is_empty()) {
        let label = if c.hidden_media.contains(&m.id) { "Show Media" } else { "Hide Media" };
        item!(ui, label, Some(Icon::Eye), false, { acts.push(Action::ToggleHideMedia(m.id.clone())); });
    }
    if c.on("UnsuppressEmbeds") && m.flags & FLAG_SUPPRESS_EMBEDS != 0 && own {
        item!(ui, "Unsuppress Embeds", None, false, {
            acts.push(Action::Cmd(Command::Unsuppress { channel_id: m.channel_id.clone(), message_id: m.id.clone(), flags: m.flags & !FLAG_SUPPRESS_EMBEDS }));
        });
    }
    if m.content.contains("||") {
        item!(ui, "Reveal Spoilers", Some(Icon::Eye), false, {
            acts.push(Action::RevealSpoiler { message_id: m.id.clone(), index: 0, all: true });
        });
    }
    if c.on("CopyFileContents") {
        for a in m.attachments.iter().filter(|a| a.is_text()).take(2) {
            item!(ui, &format!("Copy {}", truncate(&a.filename, 18)), Some(Icon::Copy), false, { acts.push(Action::CopyFileText(a.url.clone())); });
        }
    }
    if own {
        item!(ui, "Delete Message", Some(Icon::Trash), true, {
            acts.push(Action::OpenModal(Modal::ConfirmDelete { channel_id: m.channel_id.clone(), message_id: m.id.clone(), preview: truncate(&m.content, 200) }));
        });
    }
    menu_sep(ui);
    if c.settings.extra.developer_mode { item!(ui, "Copy Message ID", Some(Icon::Copy), false, { acts.push(Action::Copy(m.id.clone(), "message ID")); }); }
}

/// Pin or unpin a message; asks first unless Shift is held.
pub fn pin_toggle(m: &Message, ask: bool) -> Action {
    let act = Do::Pin { channel_id: m.channel_id.clone(), message_id: m.id.clone(), pin: !m.pinned };
    if !ask {
        return Action::Do(act);
    }
    let (title, body, yes) = if m.pinned {
        ("Unpin Message", "Are you sure you want to unpin this message?", "Unpin")
    } else {
        ("Pin Message", "Are you sure you want to pin this message to this channel?", "Pin")
    };
    Action::OpenModal(Modal::Confirm(Confirm { title: title.into(), body: body.into(), yes, danger: m.pinned, act: Some(act) }))
}

pub fn user_menu(ui: &mut Ui, c: &Client, u: &User, guild_id: Option<&str>, acts: &mut Vec<Action>) {
    item!(ui, "Profile", Some(Icon::Person), false, {
        acts.push(Action::OpenProfile { user_id: u.id.clone(), guild_id: guild_id.map(str::to_owned), anchor: ui.min_rect().left_top() });
    });
    if c.selected_channel.is_some() {
        item!(ui, "Mention", Some(Icon::At), false, { acts.push(Action::Mention(u.id.clone())); });
    }
    if u.id != c.me_id() {
        item!(ui, "Message", Some(Icon::Inbox), false, { acts.push(Action::OpenDmWith(u.id.clone())); });
    }
    if c.on("EditUsers") {
        item!(ui, "Edit Local Nickname…", Some(Icon::Pencil), false, {
            let current = c.settings.user_overrides.get(&u.id).map(|o| o.nickname.clone()).unwrap_or_default();
            acts.push(Action::OpenModal(Modal::Nickname { user_id: u.id.clone(), text: current }));
        });
    }
    if c.on("ViewIcons") {
        item!(ui, "View Avatar", Some(Icon::Image), false, {
            acts.push(Action::OpenModal(Modal::Image { url: u.avatar_url_sized(1024, true), filename: format!("{}.png", u.username), zoom: 1.0, offset: Vec2::ZERO, avatar: true }));
        });
    }
    if c.on("PermissionsViewer") {
        if let Some(g) = guild_id.and_then(|g| c.guild(g)) {
            let roles = member_roles(c, g, &u.id);
            item!(ui, "Permissions", Some(Icon::Shield), false, {
                acts.push(Action::OpenModal(Modal::Permissions { guild_id: g.id.clone(), user_id: u.id.clone(), roles, channel_id: c.selected_channel.clone() }));
            });
        }
    }
    if u.id != c.me_id() {
        menu_sep(ui);
        let kind = c.relationships.iter().find(|r| r.user.id == u.id).map(|r| r.kind).unwrap_or(0);
        let rel = format!("/users/@me/relationships/{}", u.id);
        let name = c.display_name(u, None);
        match kind {
            1 => item!(ui, "Remove Friend", None, true, {
                acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                    title: format!("Remove '{name}'"),
                    body: format!("Are you sure you want to remove {name} from your friends?"),
                    yes: "Remove Friend",
                    danger: true,
                    act: Some(Do::Rest { method: Method::Delete, path: rel.clone(), body: None, done: Done::Nothing }),
                })));
            }),
            3 => item!(ui, "Accept Friend Request", None, false, { acts.push(Action::Relationship { user_id: u.id.clone(), accept: true }); }),
            4 => item!(ui, "Cancel Friend Request", None, false, { acts.push(Action::Relationship { user_id: u.id.clone(), accept: false }); }),
            2 => {}
            _ if !u.bot => item!(ui, "Add Friend", None, false, { acts.push(Action::Relationship { user_id: u.id.clone(), accept: true }); }),
            _ => {}
        }
        if kind == 2 {
            item!(ui, "Unblock", None, false, { acts.push(Action::Relationship { user_id: u.id.clone(), accept: false }); });
        } else {
            item!(ui, "Block", None, true, {
                acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                    title: format!("Block {name}?"),
                    body: format!("{name} won't be able to message you, and their messages will be hidden. Blocking also removes them from your friends."),
                    yes: "Block",
                    danger: true,
                    act: Some(Do::Rest { method: Method::Put, path: rel.clone(), body: Some(serde_json::json!({ "type": 2 })), done: Done::Nothing }),
                })));
            });
        }
    }
    menu_sep(ui);
    if c.on("CopyUserURLs") {
        item!(ui, "Copy User URL", Some(Icon::Link), false, { acts.push(Action::Copy(format!("https://discord.com/users/{}", u.id), "user URL")); });
    }
    item!(ui, "Copy Username", Some(Icon::Copy), false, { acts.push(Action::Copy(u.username.clone(), "username")); });
    if c.settings.extra.developer_mode { item!(ui, "Copy User ID", Some(Icon::Copy), false, { acts.push(Action::Copy(u.id.clone(), "user ID")); }); }
}

/// Best guess at someone's roles in a server (member list or profile).
pub fn member_roles(c: &Client, g: &Guild, user_id: &str) -> Vec<String> {
    if user_id == c.me_id() {
        return g.my_roles.clone().unwrap_or_default();
    }
    if let Some(list) = c.member_lists.get(&g.id) {
        for it in list.items.iter().flatten() {
            if let MemberItem::Member { user, roles, .. } = it {
                if user.id == user_id {
                    return roles.clone();
                }
            }
        }
    }
    c.profiles.get(user_id).map(|p_| p_.roles.clone()).unwrap_or_default()
}

pub fn guild_menu(ui: &mut Ui, c: &Client, g: &Guild, acts: &mut Vec<Action>) {
    let perms = c.guild_perms(g);
    item!(ui, "Mark As Read", None, false, { acts.push(Action::MarkGuildRead(g.id.clone())); });
    menu_sep(ui);
    if perms & CREATE_INVITE != 0 {
        if menu_accent(ui, "Invite to Server", Icon::PersonPlus) {
            acts.push(Action::OpenInvite(g.id.clone(), None));
            ui.close();
        }
        menu_sep(ui);
    }
    let muted = c.guild_muted(&g.id);
    item!(ui, if muted { "Unmute Server" } else { "Mute Server" }, Some(if muted { Icon::Bell } else { Icon::BellOff }), false, {
        acts.push(Action::MuteGuild(g.id.clone(), !muted));
    });
    let level = c.mutes.notify.get(&g.id).copied().unwrap_or(0);
    submenu(ui, "Notification Settings", |ui| {
        for (n, label) in [(0u8, "All Messages"), (1, "Only @mentions"), (2, "Nothing")] {
            if menu_radio(ui, label, None, level == n) {
                acts.push(Action::Do(Do::GuildNotify { guild_id: g.id.clone(), level: n }));
                ui.close();
            }
        }
    });
    menu_sep(ui);
    item!(ui, "Server Settings", Some(Icon::Gear), false, {
        acts.push(Action::OpenModal(Modal::ServerSettings(Box::new(super::manage::ServerSettings::new(g, super::manage::Page::Overview)))));
    });
    item!(ui, "Events", Some(Icon::Calendar), false, { acts.push(Action::Do(Do::Events(g.id.clone()))); });
    if perms & (1 << 26) != 0 {
        item!(ui, "Edit Server Nickname", Some(Icon::Pencil), false, {
            let value = c.me.as_ref().map(|m| m.display_name().to_owned()).unwrap_or_default();
            acts.push(Action::OpenModal(Modal::Prompt(super::manage2::Prompt { title: "Edit Server Nickname", label: "Nickname", value, path: format!("/guilds/{}/members/@me", g.id), key: "nick", said: "Nickname changed." })));
        });
    }
    if perms & MANAGE_CHANNELS != 0 {
        item!(ui, "Create Channel", Some(Icon::PlusCircle), false, {
            acts.push(Action::OpenModal(Modal::CreateChannel(CreateChannel::new(g.id.clone(), None))));
        });
    }
    if c.on("ServerInfo") || c.on("ViewIcons") {
        menu_sep(ui);
    }
    if c.on("ServerInfo") {
        item!(ui, "Server Info", Some(Icon::Help), false, { acts.push(Action::OpenModal(Modal::ServerInfo(g.id.clone()))); });
    }
    if c.on("ViewIcons") {
        if let Some(url) = g.icon_url_sized(1024, true) {
            item!(ui, "View Icon", Some(Icon::Image), false, {
                acts.push(Action::OpenModal(Modal::Image { url, filename: format!("{}.png", g.name), zoom: 1.0, offset: Vec2::ZERO, avatar: true }));
            });
        }
        if let Some(b) = &g.banner {
            item!(ui, "View Banner", Some(Icon::Image), false, {
                acts.push(Action::OpenModal(Modal::Image { url: format!("{CDN}/banners/{}/{b}.png?size=2048", g.id), filename: "banner.png".into(), zoom: 1.0, offset: Vec2::ZERO, avatar: true }));
            });
        }
    }
    if g.owner_id.as_deref() != Some(c.me_id()) {
        menu_sep(ui);
        item!(ui, "Leave Server", Some(Icon::ArrowLeft), true, {
            acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                title: format!("Leave '{}'", g.name),
                body: format!("Are you sure you want to leave {}? You won't be able to rejoin this server unless you are re-invited.", g.name),
                yes: "Leave Server",
                danger: true,
                act: Some(Do::LeaveGuild(g.id.clone())),
            })));
        });
    }
    menu_sep(ui);
    if c.settings.extra.developer_mode { item!(ui, "Copy Server ID", Some(Icon::Copy), false, { acts.push(Action::Copy(g.id.clone(), "server ID")); }); }
}

/// A menu row in the accent colour, for inviting.
fn menu_accent(ui: &mut Ui, label: &str, icon: Icon) -> bool {
    let pal = p();
    let (r, resp, _) = menu_row(ui, false);
    let fg = if resp.hovered() { Color32::WHITE } else { pal.accent.lerp_to_gamma(Color32::WHITE, 0.35) };
    if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, pal.accent);
    }
    text_fit(ui.painter(), pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, label, fm(14.0), fg, r.width() - 44.0);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(20.0)), icon, fg);
    resp.clicked()
}

fn thread_menu(ui: &mut Ui, c: &Client, t: &Channel, acts: &mut Vec<Action>) {
    let perms = c.perms(t);
    let manage = perms & MANAGE_THREADS != 0;
    let mine = t.owner_id.as_deref() == Some(c.me_id());
    let post = c.find_channel(t.parent_id.as_deref().unwrap_or("")).is_some_and(|p_| p_.is_forum());
    let what = if post { "Post" } else { "Thread" };
    item!(ui, "Mark As Read", None, false, { acts.push(Action::MarkChannelRead(t.id.clone())); });
    menu_sep(ui);
    item!(ui, &format!("{} {what}", if t.joined { "Leave" } else { "Join" }), None, false, {
        acts.push(Action::Do(Do::JoinThread { id: t.id.clone(), join: !t.joined }));
    });
    if t.joined {
        let level = c.notify_level(t);
        submenu(ui, "Notification Settings", |ui| {
            for (n, flag, label) in [(0u8, THREAD_ALL_MESSAGES, "All Messages"), (1, THREAD_ONLY_MENTIONS, "Only @mentions"), (2, THREAD_NO_MESSAGES, "Nothing")] {
                if menu_radio(ui, label, None, level == n) {
                    acts.push(Action::Do(Do::ThreadNotify { id: t.id.clone(), flags: flag }));
                    ui.close();
                }
            }
        });
    }
    let link = format!("https://discord.com/channels/{}/{}", t.guild_id.as_deref().unwrap_or("@me"), t.id);
    item!(ui, "Copy Link", Some(Icon::Link), false, { acts.push(Action::Copy(link, "link")); });
    if manage || mine {
        menu_sep(ui);
        item!(ui, &format!("Edit {what}"), Some(Icon::Pencil), false, { acts.push(Action::OpenModal(Modal::EditThread(EditThread::new(t)))); });
        let closed = t.archived();
        item!(ui, &format!("{} {what}", if closed { "Reopen" } else { "Close" }), None, false, {
            acts.push(Action::Do(Do::ThreadFlags { id: t.id.clone(), archived: Some(!closed), locked: None }));
        });
    }
    if manage {
        let locked = t.locked();
        item!(ui, &format!("{} {what}", if locked { "Unlock" } else { "Lock" }), None, false, {
            acts.push(Action::Do(Do::ThreadFlags { id: t.id.clone(), archived: None, locked: Some(!locked) }));
        });
        if post {
            let pinned = t.pinned_post();
            item!(ui, if pinned { "Unpin Post" } else { "Pin Post" }, Some(Icon::Pin), false, { acts.push(Action::Do(Do::PinPost { id: t.id.clone(), pin: !pinned })); });
        }
        item!(ui, &format!("Delete {what}"), Some(Icon::Trash), true, {
            acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                title: format!("Delete {what}"),
                body: format!("Are you sure you want to delete {}? This cannot be undone.", t.name),
                yes: if post { "Delete Post" } else { "Delete Thread" },
                danger: true,
                act: Some(Do::Rest { method: Method::Delete, path: format!("/channels/{}", t.id), body: None, done: Done::Nothing }),
            })));
        });
    }
    menu_sep(ui);
    if c.settings.extra.developer_mode { item!(ui, &format!("Copy {what} ID"), Some(Icon::Copy), false, { acts.push(Action::Copy(t.id.clone(), "ID")); }); }
}

pub fn channel_menu(ui: &mut Ui, c: &Client, ch: &Channel, acts: &mut Vec<Action>) {
    if ch.is_thread() {
        return thread_menu(ui, c, ch, acts);
    }
    let perms = c.perms(ch);
    item!(ui, "Mark As Read", None, false, { acts.push(Action::MarkChannelRead(ch.id.clone())); });
    menu_sep(ui);
    if let Some(gid) = ch.guild_id.clone().filter(|_| perms & CREATE_INVITE != 0) {
        if menu_accent(ui, "Invite to Channel", Icon::PersonPlus) {
            acts.push(Action::OpenInvite(gid, Some(ch.id.clone())));
            ui.close();
        }
    }
    let link = format!("https://discord.com/channels/{}/{}", ch.guild_id.as_deref().unwrap_or("@me"), ch.id);
    item!(ui, "Copy Link", Some(Icon::Link), false, { acts.push(Action::Copy(link, "channel link")); });
    if let Some(t) = ch.topic.clone().filter(|t| !t.is_empty()) {
        item!(ui, "View Topic", None, false, { acts.push(Action::OpenModal(Modal::Text { title: format!("#{}", ch.name), body: t, mono: false })); });
    }
    if let Some(gid) = ch.guild_id.clone() {
        menu_sep(ui);
        let muted = c.channel_muted(&ch.id);
        item!(ui, if muted { "Unmute Channel" } else { "Mute Channel" }, Some(if muted { Icon::Bell } else { Icon::BellOff }), false, {
            acts.push(Action::Do(Do::ChannelMute { guild_id: gid.clone(), channel_id: ch.id.clone(), muted: !muted }));
        });
        let level = c.mutes.notify.get(&ch.id).copied();
        let server = match c.mutes.notify.get(&gid).copied().unwrap_or(0) {
            0 => "All Messages",
            1 => "Only @mentions",
            _ => "Nothing",
        };
        submenu(ui, "Notification Settings", |ui| {
            for (n, label, sub) in [(None, "Use Server Default", Some(server)), (Some(0u8), "All Messages", None), (Some(1), "Only @mentions", None), (Some(2), "Nothing", None)] {
                if menu_radio(ui, label, sub, level == n) {
                    acts.push(Action::Do(Do::ChannelNotify { guild_id: gid.clone(), channel_id: ch.id.clone(), level: n }));
                    ui.close();
                }
            }
        });
        if perms & MANAGE_CHANNELS != 0 {
            menu_sep(ui);
            item!(ui, "Create Channel", Some(Icon::PlusCircle), false, {
                acts.push(Action::OpenModal(Modal::CreateChannel(CreateChannel::new(gid.clone(), ch.parent_id.clone()))));
            });
            item!(ui, "Edit Channel", Some(Icon::Gear), false, { acts.push(Action::OpenModal(Modal::EditChannel(super::manage::EditChannel::new(ch)))); });
            if c.guild(&gid).is_some_and(|g| c.guild_perms(g) & MANAGE_ROLES != 0) {
                item!(ui, "Edit Permissions", Some(Icon::Shield), false, { acts.push(Action::OpenModal(Modal::ChannelPerms(super::manage3::ChannelPerms::new(&ch.id)))); });
            }
            item!(ui, "Delete Channel", Some(Icon::Trash), true, {
                acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                    title: "Delete Channel".into(),
                    body: format!("Are you sure you want to delete #{}? This cannot be undone.", ch.name),
                    yes: "Delete Channel",
                    danger: true,
                    act: Some(Do::Rest { method: Method::Delete, path: format!("/channels/{}", ch.id), body: None, done: Done::Nothing }),
                })));
            });
        }
    }
    menu_sep(ui);
    if c.settings.extra.developer_mode { item!(ui, "Copy Channel ID", Some(Icon::Copy), false, { acts.push(Action::Copy(ch.id.clone(), "channel ID")); }); }
}

pub fn image_menu(ui: &mut Ui, c: &Client, url: &str, acts: &mut Vec<Action>) {
    let filename = url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("image").to_owned();
    item!(ui, "Open Image", Some(Icon::Image), false, {
        acts.push(Action::OpenModal(Modal::Image { url: url.to_owned(), filename: filename.clone(), zoom: 1.0, offset: Vec2::ZERO, avatar: false }));
    });
    item!(ui, "Save Image", Some(Icon::Download), false, { acts.push(Action::Download { url: url.to_owned(), filename: filename.clone() }); });
    item!(ui, "Copy Link", Some(Icon::Link), false, { acts.push(Action::Copy(url.to_owned(), "link")); });
    item!(ui, "Open in Browser", Some(Icon::Globe), false, { acts.push(Action::OpenUrl(url.to_owned())); });
    if c.on("ReverseImageSearch") {
        menu_sep(ui);
        let enc = urlencode(url);
        for (engine, label) in [
            (ReverseSearchEngine::GoogleLens, "Search with Google Lens"),
            (ReverseSearchEngine::Bing, "Search with Bing"),
            (ReverseSearchEngine::Yandex, "Search with Yandex"),
            (ReverseSearchEngine::TinEye, "Search with TinEye"),
        ] {
            let target = match engine {
                ReverseSearchEngine::GoogleLens => format!("https://lens.google.com/uploadbyurl?url={enc}"),
                ReverseSearchEngine::Bing => format!("https://www.bing.com/images/search?view=detailv2&iss=sbi&q=imgurl:{enc}"),
                ReverseSearchEngine::Yandex => format!("https://yandex.com/images/search?rpt=imageview&url={enc}"),
                ReverseSearchEngine::TinEye => format!("https://www.tineye.com/search?url={enc}"),
            };
            let preferred = c.settings.options.reverse_search == engine;
            let text = if preferred { format!("{label} ★") } else { label.to_owned() };
            item!(ui, &text, Some(Icon::Search), false, { acts.push(Action::OpenUrl(target)); });
        }
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn toolbox_menu(ui: &mut Ui, c: &Client, acts: &mut Vec<Action>) {
    item!(ui, "Plugins", Some(Icon::Toolbox), false, { acts.push(Action::OpenSettings(SettingsPage::Plugins)); });
    item!(ui, "Themes", Some(Icon::Eye), false, { acts.push(Action::OpenSettings(SettingsPage::Appearance)); });
    menu_sep(ui);
    for name in ["MessageLogger", "SilentTyping", "RevealAllSpoilers", "BlurNSFW", "ShowHiddenChannels", "oneko"] {
        if menu_check(ui, name, c.on(name)) {
            acts.push(Action::SetPlugin(name.to_owned(), !c.on(name)));
        }
    }
}

// ---------------------------------------------------------------------------
// Profile
// ---------------------------------------------------------------------------

pub fn profile_popout(ctx: &egui::Context, c: &Client, acts: &mut Vec<Action>) {
    let Some(pop) = &c.popout else { return };
    let user = c.users.get(&pop.user_id).cloned().or_else(|| c.profiles.get(&pop.user_id).map(|p_| p_.user.clone()));
    let Some(user) = user else { return };
    let w = 340.0;
    let screen = ctx.content_rect();
    let mut pos = pop.anchor;
    if pos.x + w > screen.right() - 8.0 {
        pos.x = (pop.anchor.x - w - 16.0).max(8.0);
    }
    // Use last frame's real height so the popout never runs off the window.
    let est_h = ctx.memory(|m| m.area_rect(Id::new("profile-popout"))).map_or(520.0, |r| r.height()).min(screen.height() - 48.0);
    if pos.y + est_h > screen.bottom() - 8.0 {
        pos.y = (screen.bottom() - est_h - 8.0).max(40.0);
    }
    let guild = pop.guild_id.as_deref().and_then(|g| c.guild(g));
    let resp = egui::Area::new(Id::new("profile-popout"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let pal = p();
            egui::Frame::new()
                .fill(pal.floating)
                .corner_radius(8)
                .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.set_width(w);
                    ui.set_max_height(screen.height() - 56.0);
                    egui::ScrollArea::vertical().max_height(screen.height() - 56.0).show(ui, |ui| {
                        profile_body(ui, c, &user, guild, w, false, acts);
                    });
                });
        });
    let rect = resp.response.rect;
    let clicked_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p_| !rect.contains(p_)));
    if clicked_outside && !egui::Popup::is_any_open(ctx) || ctx.input(|i| i.key_pressed(Key::Escape)) {
        acts.push(Action::ClosePopout);
    }
}

/// Banner, avatar, names, bio, roles, connections… shared by the popout and the DM side panel.
pub fn profile_body(ui: &mut Ui, c: &Client, user: &User, guild: Option<&Guild>, w: f32, panel: bool, acts: &mut Vec<Action>) {
    let pal = p();
    let prof = c.profiles.get(&user.id);
    let bg = if panel { pal.sidebar } else { pal.floating };
    // Banner
    let themed = prof.and_then(|p_| p_.theme_colors).filter(|_| !c.on("NoProfileThemes"));
    let banner_col = prof
        .and_then(|p_| p_.banner_color)
        .map(rgb)
        .or(themed.map(|(a, _)| rgb(a)))
        .unwrap_or_else(|| avatar_tint(&user.id));
    let (br, _) = ui.allocate_exact_size(vec2(w, if panel { 120.0 } else { 105.0 }), Sense::hover());
    let round = if panel { egui::CornerRadius::ZERO } else { egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 } };
    ui.painter().rect_filled(br, round, banner_col);
    // Avatar with ring
    let ar = Rect::from_min_size(pos2(br.left() + 16.0, br.bottom() - 46.0), Vec2::splat(80.0));
    ui.painter().circle_filled(ar.center(), 46.0, bg);
    // Discord always animates the avatar in an open profile.
    let animate = true;
    paint_image(ui, ar, 40.0, Some(&user.avatar_url_sized(160, animate)), user.display_name(), pal.selected);
    let pr = c.presence(&user.id);
    status_dot(ui.painter(), ar.right_bottom() - vec2(12.0, 12.0), 8.0, &pr.status, bg, c.on("ColorSighted"), pr.mobile && !pr.desktop);
    let avatar_resp = ui.interact(ar, Id::new(("pf-av", &user.id)), Sense::click());
    if avatar_resp.hovered() && c.on("ViewIcons") {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if avatar_resp.clicked() && c.on("ViewIcons") {
        acts.push(Action::OpenModal(Modal::Image { url: user.avatar_url_sized(1024, true), filename: format!("{}.png", user.username), zoom: 1.0, offset: Vec2::ZERO, avatar: true }));
    }
    ui.add_space(44.0);

    let inner = w - 32.0;
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.set_width(inner);
            ui.spacing_mut().item_spacing.y = 2.0;
            let nick = prof.and_then(|p_| p_.nick.as_deref()).filter(|_| guild.is_some());
            ui.label(RichText::new(c.display_name(user, nick)).font(fh(20.0)).color(pal.header));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&user.username).font(f(14.0)).color(pal.text));
                if let Some(pn) = prof.and_then(|p_| p_.pronouns.as_deref()).filter(|s| !s.is_empty()) {
                    ui.label(RichText::new(format!("• {pn}")).font(f(14.0)).color(pal.text));
                }
                if user.bot {
                    let (r, _) = ui.allocate_exact_size(vec2(34.0, 16.0), Sense::hover());
                    tag(ui.painter(), r.left_center(), "APP");
                }
            });
            if let Some(a) = &pr.activity {
                ui.add_space(6.0);
                ui.label(RichText::new(a).font(f(14.0)).color(pal.secondary));
            }
            ui.add_space(12.0);

            let card = |ui: &mut Ui, title: &str, add: &mut dyn FnMut(&mut Ui)| {
                egui::Frame::new()
                    .fill(if panel { pal.floating } else { pal.sidebar })
                    .corner_radius(8)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(inner - 24.0);
                        ui.label(RichText::new(title).font(fh(12.0)).color(pal.header));
                        ui.add_space(6.0);
                        add(ui);
                    });
                ui.add_space(8.0);
            };

            if let Some(bio) = prof.and_then(|p_| p_.bio.as_deref()).filter(|b| !b.is_empty()) {
                card(ui, "About Me", &mut |ui| {
                    let cx = Cx { client: c, guild, key: &user.id, size: 14.0, color: pal.text, allow_jumbo: false, inline_only: false };
                    let blocks = markup::parse(bio, &cx);
                    markup::show_blocks(ui, &blocks, inner - 24.0, &user.id, acts, c);
                });
            }

            let created = snowflake_ms(&user.id);
            let created_s = chrono::DateTime::from_timestamp_millis(created)
                .map(|t| t.with_timezone(&chrono::Local).format("%b %-d, %Y").to_string())
                .unwrap_or_default();
            card(ui, "Member Since", &mut |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    icons::logo_tile(ui.painter(), r, 4.0, pal.accent, Color32::WHITE);
                    ui.label(RichText::new(&created_s).font(f(14.0)).color(pal.text));
                    if let (Some(g), Some(j)) = (guild, prof.and_then(|p_| p_.joined_at.as_deref())) {
                        ui.label(RichText::new("•").color(pal.muted));
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_image(ui, r, 8.0, g.icon_url_sized(32, false).as_deref(), &g.initials(), pal.selected);
                        let d = parse_time(j).map(|t| t.format("%b %-d, %Y").to_string()).unwrap_or_default();
                        ui.label(RichText::new(d).font(f(14.0)).color(pal.text));
                    }
                });
            });

            if let Some(g) = guild {
                let mut roles: Vec<&Role> = member_roles(c, g, &user.id).iter().filter_map(|id| g.role(id)).collect();
                roles.sort_by_key(|r| std::cmp::Reverse(r.position));
                if !roles.is_empty() {
                    let total = roles.len();
                    let shown = if c.on("AlwaysExpandRoles") { total } else { total.min(6) };
                    card(ui, &format!("Roles"), &mut |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for r in roles.iter().take(shown) {
                                role_pill(ui, c, r, acts);
                            }
                            if shown < total {
                                ui.label(RichText::new(format!("+{}", total - shown)).font(fm(12.0)).color(pal.secondary));
                            }
                        });
                    });
                }
            }

            if c.on("ShowConnections") {
                if let Some(conns) = prof.map(|p_| &p_.connections).filter(|v| !v.is_empty()) {
                    card(ui, "Connections", &mut |ui| {
                        for (kind, name, verified) in conns {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(connection_label(kind)).font(fm(12.0)).color(pal.secondary));
                                ui.label(RichText::new(name).font(f(14.0)).color(pal.header));
                                if *verified {
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    icons::paint(ui.painter(), r, Icon::Check, pal.green);
                                }
                            });
                        }
                    });
                }
            }

            let mutual_servers = prof.map(|p_| p_.mutual_guilds.len()).unwrap_or(0);
            let groups: Vec<&Channel> = if c.on("MutualGroupDMs") {
                c.dms.iter().filter(|d| d.kind == CH_GROUP_DM && d.recipients.iter().any(|r| r.id == user.id)).collect()
            } else {
                Vec::new()
            };
            if mutual_servers > 0 || !groups.is_empty() {
                card(ui, "Mutuals", &mut |ui| {
                    if mutual_servers > 0 {
                        ui.label(RichText::new(format!("{mutual_servers} mutual server{}", if mutual_servers == 1 { "" } else { "s" })).font(f(14.0)).color(pal.text));
                        ui.horizontal_wrapped(|ui| {
                            for gid in prof.map(|p_| p_.mutual_guilds.as_slice()).unwrap_or(&[]).iter().take(10) {
                                if let Some(g) = c.guild(gid) {
                                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                                    paint_image(ui, r, 8.0, g.icon_url_sized(48, false).as_deref(), &g.initials(), pal.selected);
                                    if resp.on_hover_text(&g.name).clicked() {
                                        acts.push(Action::SelectGuild(Some(g.id.clone())));
                                        acts.push(Action::ClosePopout);
                                    }
                                }
                            }
                        });
                    }
                    for gdm in &groups {
                        if ui.link(RichText::new(c.dm_title(gdm)).font(f(14.0))).clicked() {
                            acts.push(Action::SelectGuild(None));
                            acts.push(Action::SelectChannel(gdm.id.clone()));
                            acts.push(Action::ClosePopout);
                        }
                    }
                });
            }

            if user.id != c.me_id() && !panel {
                ui.add_space(4.0);
                if button(ui, &format!("Message @{}", user.display_name()), pal.accent, inner).clicked() {
                    acts.push(Action::OpenDmWith(user.id.clone()));
                }
            } else if user.id == c.me_id() && !panel {
                ui.add_space(4.0);
                if button(ui, "Edit Profile & Settings", pal.input, inner).clicked() {
                    acts.push(Action::OpenSettings(SettingsPage::Account));
                }
            }
            ui.add_space(16.0);
        });
    });
}

fn role_pill(ui: &mut Ui, c: &Client, r: &Role, acts: &mut Vec<Action>) {
    let pal = p();
    let col = if r.color == 0 { pal.grey } else { rgb(r.color) };
    let w = text_width(ui.ctx(), &r.name, fm(12.0)) + 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
    ui.painter().rect_filled(rect, 4.0, pal.input.gamma_multiply(if pal.light { 0.6 } else { 1.0 }));
    ui.painter().circle_filled(pos2(rect.left() + 11.0, rect.center().y), 6.0, col);
    ui.painter().text(pos2(rect.left() + 21.0, rect.center().y), Align2::LEFT_CENTER, &r.name, fm(12.0), pal.text);
    if c.on("BetterRoleContext") {
        resp.context_menu(|ui| {
            item!(ui, "Copy Role Color", Some(Icon::Copy), false, { acts.push(Action::Copy(format!("#{:06x}", r.color), "role colour")); });
            if c.settings.extra.developer_mode { item!(ui, "Copy Role ID", Some(Icon::Copy), false, { acts.push(Action::Copy(r.id.clone(), "role ID")); }); }
        });
    }
}

fn connection_label(kind: &str) -> String {
    let mut s = kind.to_owned();
    if let Some(f_) = s.get_mut(0..1) {
        f_.make_ascii_uppercase();
    }
    match kind {
        "github" => "GitHub".into(),
        "youtube" => "YouTube".into(),
        "tiktok" => "TikTok".into(),
        "playstation" => "PlayStation".into(),
        "xbox" => "Xbox".into(),
        "leagueoflegends" => "League".into(),
        "battlenet" => "Battle.net".into(),
        _ => s,
    }
}

fn avatar_tint(id: &str) -> Color32 {
    let cols = [
        Color32::from_rgb(88, 101, 242),
        Color32::from_rgb(117, 126, 138),
        Color32::from_rgb(59, 165, 92),
        Color32::from_rgb(250, 166, 26),
        Color32::from_rgb(237, 66, 69),
        Color32::from_rgb(235, 69, 158),
    ];
    cols[((snowflake(id) >> 22) % 6) as usize]
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

pub fn backdrop(ctx: &egui::Context) -> bool {
    let screen = ctx.content_rect();
    let resp = egui::Area::new(Id::new("modal-backdrop"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(184));
            resp
        })
        .inner;
    resp.clicked()
}

pub fn dialog(ctx: &egui::Context, id: &str, width: f32, add: impl FnOnce(&mut Ui)) -> Rect {
    let pal = p();
    let screen = ctx.content_rect();
    egui::Area::new(Id::new(("dialog", id)))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.floating)
                .corner_radius(12)
                .stroke(Stroke::new(1.0, pal.border))
                .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(120) })
                .inner_margin(egui::Margin::same(24))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.set_max_height(screen.height() - 120.0);
                    add(ui);
                });
        })
        .response
        .rect
}

pub fn dialog_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).font(fh(20.0)).color(p().header));
    ui.add_space(8.0);
}

pub fn modals(ctx: &egui::Context, c: &mut Client, acts: &mut Vec<Action>) {
    let Some(mut modal) = c.modal.take() else { return };
    let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
    let pal = p();
    match &mut modal {
        Modal::Image { url, filename, zoom, offset, avatar } => {
            close |= backdrop(ctx);
            let screen = ctx.content_rect();
            let max_zoom = if *avatar && c.on("UnlockedAvatarZoom") { 20.0 } else if c.on("ImageZoom") { 8.0 } else { 1.0 };
            egui::Area::new(Id::new("image-viewer")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
                let area = screen.shrink2(vec2(80.0, 70.0));
                let img = egui::Image::new(url.as_str());
                let size = img
                    .load_and_calc_size(ui, area.size())
                    .unwrap_or(vec2(area.width().min(600.0), area.height().min(400.0)));
                let base = Rect::from_center_size(area.center(), size);
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                if max_zoom > 1.0 {
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll != 0.0 {
                        let old = *zoom;
                        *zoom = (*zoom * (1.0 + scroll * 0.0015)).clamp(1.0, max_zoom);
                        if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
                            let rel = pp - (base.center() + *offset);
                            *offset -= rel * (*zoom / old - 1.0);
                        }
                    }
                    if resp.dragged() {
                        *offset += resp.drag_delta();
                    }
                    if *zoom <= 1.0 {
                        *offset = Vec2::ZERO;
                    }
                }
                let shown = Rect::from_center_size(base.center() + *offset, base.size() * *zoom);
                img.paint_at(ui, shown);
                if resp.clicked() && !shown.contains(resp.interact_pointer_pos().unwrap_or_default()) {
                    close = true;
                }
                // Footer
                let fy = screen.bottom() - 34.0;
                ui.painter().text(pos2(area.left(), fy), Align2::LEFT_CENTER, &*filename, fm(14.0), Color32::WHITE);
                let lr = Rect::from_min_size(pos2(area.left(), fy + 8.0), vec2(120.0, 18.0));
                let link = ui.interact(lr, Id::new("open-orig"), Sense::click());
                ui.painter().text(lr.left_center(), Align2::LEFT_CENTER, "Open in Browser", fm(13.0), if link.hovered() { Color32::WHITE } else { Color32::from_gray(190) });
                if link.clicked() {
                    acts.push(Action::OpenUrl(url.clone()));
                }
                if max_zoom > 1.0 {
                    ui.painter().text(pos2(area.right(), fy), Align2::RIGHT_CENTER, format!("{:.0}%  · scroll to zoom, drag to pan", *zoom * 100.0), f(12.0), Color32::from_gray(170));
                }
                resp.context_menu(|ui| image_menu(ui, c, url, acts));
            });
        }
        Modal::Text { title, body, mono } => {
            close |= backdrop(ctx);
            dialog(ctx, "text", 560.0, |ui| {
                dialog_title(ui, title);
                egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    let font = if *mono { egui::FontId::monospace(13.0) } else { f(15.0) };
                    let mut text = body.as_str();
                    ui.add(egui::TextEdit::multiline(&mut text).font(font).desired_width(f32::INFINITY).frame(egui::Frame::NONE));
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if button(ui, "Copy", pal.accent, 80.0).clicked() {
                        acts.push(Action::Copy(body.clone(), "text"));
                    }
                    if button(ui, "Close", pal.input, 80.0).clicked() {
                        close = true;
                    }
                });
            });
        }
        Modal::ServerInfo(gid) => {
            close |= backdrop(ctx);
            if let Some(g) = c.guild(gid) {
                dialog(ctx, "serverinfo", 440.0, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                        paint_image(ui, r, 16.0, g.icon_url_sized(128, true).as_deref(), &g.initials(), pal.accent);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&g.name).font(fh(20.0)).color(pal.header));
                            if let Some(d) = &g.description {
                                ui.label(RichText::new(d).font(f(14.0)).color(pal.secondary));
                            }
                        });
                    });
                    ui.add_space(12.0);
                    let created = chrono::DateTime::from_timestamp_millis(snowflake_ms(&g.id))
                        .map(|t| t.with_timezone(&chrono::Local).format("%B %-d, %Y %-I:%M %p").to_string())
                        .unwrap_or_default();
                    let owner = g.owner_id.as_deref().map(|o| c.users.get(o).map(|u| format!("{} ({o})", u.username)).unwrap_or(o.to_owned())).unwrap_or_default();
                    let rows = [
                        ("Server ID", g.id.clone()),
                        ("Owner", owner),
                        ("Created", created),
                        ("Joined", g.joined_at.as_deref().map(full_date).unwrap_or_default()),
                        ("Members", g.member_count.map(|n| n.to_string()).unwrap_or_else(|| "?".into())),
                        ("Channels", g.channels.iter().filter(|c| c.kind != CH_CATEGORY).count().to_string()),
                        ("Roles", g.roles.len().to_string()),
                        ("Emoji", g.emojis.len().to_string()),
                        ("Features", if g.features.is_empty() { "None".into() } else { g.features.join(", ").to_lowercase().replace('_', " ") }),
                    ];
                    egui::Grid::new("serverinfo-grid").num_columns(2).spacing(vec2(16.0, 6.0)).show(ui, |ui| {
                        for (k, v) in rows {
                            ui.label(RichText::new(k.to_uppercase()).font(fh(12.0)).color(pal.secondary));
                            ui.add(egui::Label::new(RichText::new(v).font(f(14.0)).color(pal.text)).wrap());
                            ui.end_row();
                        }
                    });
                    ui.add_space(12.0);
                    if button(ui, "Close", pal.accent, 80.0).clicked() {
                        close = true;
                    }
                });
            } else {
                close = true;
            }
        }
        Modal::Permissions { guild_id, user_id, roles, channel_id } => {
            close |= backdrop(ctx);
            if let Some(g) = c.guild(guild_id) {
                let ch = channel_id.as_deref().and_then(|id| g.channels.iter().find(|x| &x.id == id));
                let perms = g.permissions_for(user_id, roles, ch);
                let name = c.users.get(user_id.as_str()).map(|u| c.display_name(u, None)).unwrap_or_else(|| user_id.clone());
                dialog(ctx, "perms", 480.0, |ui| {
                    dialog_title(ui, &format!("Permissions for {name}"));
                    let where_ = ch.map(|x| format!("in #{}", x.name)).unwrap_or_else(|| "server-wide".into());
                    ui.label(RichText::new(format!("{where_} · from {} role(s)", roles.len())).color(pal.secondary));
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        let admin = perms & (1 << 3) != 0;
                        for (bit, label) in PERMISSIONS {
                            let has = admin || perms & bit != 0;
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 9.0, if has { pal.green } else { pal.red });
                                icons::paint(ui.painter(), r.shrink(4.0), if has { Icon::Check } else { Icon::Close }, Color32::WHITE);
                                ui.label(RichText::new(*label).font(f(14.0)).color(pal.text));
                            });
                        }
                    });
                    ui.add_space(12.0);
                    if button(ui, "Close", pal.accent, 80.0).clicked() {
                        close = true;
                    }
                });
            } else {
                close = true;
            }
        }
        Modal::LinkConfirm(url) => {
            close |= backdrop(ctx);
            let domain = url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_lowercase();
            dialog(ctx, "link", 440.0, |ui| {
                dialog_title(ui, "Leaving Ferrocord");
                ui.label(RichText::new("This link is taking you to the following website").color(pal.secondary));
                ui.add_space(8.0);
                egui::Frame::new().fill(pal.rail).corner_radius(4).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(url.as_str()).font(f(14.0)).color(pal.header)).wrap());
                });
                ui.add_space(8.0);
                let mut trust = false;
                if check(ui, &mut trust, format!("Trust {domain} links from now on")).clicked() {
                    c.trusted_domains.insert(domain.clone());
                    acts.push(Action::Toast(format!("{domain} links will open without asking until you restart.")));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if button(ui, "Visit Site", pal.accent, 100.0).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                        close = true;
                    }
                    if button(ui, "Go Back", pal.input, 90.0).clicked() {
                        close = true;
                    }
                });
            });
        }
        Modal::Nickname { user_id, text } => {
            close |= backdrop(ctx);
            let uid = user_id.clone();
            dialog(ctx, "nick", 400.0, |ui| {
                dialog_title(ui, "Local nickname");
                ui.label(RichText::new("Only you see this name. Leave it empty to use their real name.").color(pal.secondary));
                ui.add_space(8.0);
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY).margin(egui::Margin::same(8)).font(f(15.0)));
                r.request_focus();
                ui.add_space(12.0);
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.horizontal(|ui| {
                    if button(ui, "Save", pal.accent, 80.0).clicked() || enter {
                        acts.push(Action::SetNickname(uid.clone(), text.trim().to_owned()));
                        close = true;
                    }
                    if button(ui, "Reset", pal.input, 80.0).clicked() {
                        acts.push(Action::SetNickname(uid.clone(), String::new()));
                        close = true;
                    }
                });
            });
        }
        Modal::ConfirmDelete { channel_id, message_id, preview } => {
            close |= backdrop(ctx);
            let (cid, mid) = (channel_id.clone(), message_id.clone());
            dialog(ctx, "delete", 440.0, |ui| {
                dialog_title(ui, "Delete Message");
                ui.label(RichText::new("Are you sure you want to delete this message?").color(pal.text));
                if !preview.is_empty() {
                    ui.add_space(8.0);
                    egui::Frame::new().fill(pal.sidebar).corner_radius(4).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(preview.as_str()).color(pal.text)).wrap());
                    });
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if button(ui, "Delete", pal.red, 90.0).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        acts.push(Action::Delete { channel_id: cid.clone(), message_id: mid.clone() });
                        close = true;
                    }
                    if button(ui, "Cancel", pal.input, 90.0).clicked() {
                        close = true;
                    }
                });
            });
        }
        Modal::Invite(w) => close |= super::servers::invite(ctx, c, w, acts),
        Modal::AddServer(w) => close |= super::servers::add_server(ctx, c, w, acts),
        Modal::AcceptInvite(code) => close |= super::servers::accept_invite(ctx, c, code, acts),
        Modal::CreateChannel(w) => close |= super::servers::create_channel(ctx, c, w, acts),
        Modal::Confirm(w) => close |= super::servers::confirm(ctx, w, acts),
        Modal::EditThread(w) => close |= super::servers::edit_thread(ctx, c, w, acts),
        Modal::EditChannel(w) => close |= super::manage::edit_channel(ctx, c, w, acts),
        Modal::ServerSettings(w) => close |= super::manage::server_settings(ctx, c, w, acts),
        Modal::Events(gid) => close |= super::manage::events(ctx, c, gid, acts),
        Modal::EditRole(w) => close |= super::manage2::edit_role(ctx, c, w, acts),
        Modal::Prompt(w) => close |= super::manage2::prompt(ctx, w, acts),
        Modal::NewEvent(w) => close |= super::manage2::new_event(ctx, c, w, acts),
        Modal::Soundboard(w) => close |= super::vc_more::soundboard(ctx, c, w, acts),
        Modal::Translate(w) => close |= super::translate::window(ctx, c, w, acts),
        Modal::MemberRoles(w) => close |= super::manage3::member_roles(ctx, c, w, acts),
        Modal::ChannelPerms(w) => close |= super::manage3::channel_perms(ctx, c, w, acts),
        Modal::BotForm(form) => {
            close |= backdrop(ctx);
            let mut submit = false;
            dialog(ctx, "botform", 460.0, |ui| {
                ui.label(RichText::new(form.app_name.to_uppercase()).font(fh(12.0)).color(pal.secondary));
                dialog_title(ui, &form.title);
                egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    for (i, fl) in form.fields.iter_mut().enumerate() {
                        if fl.text_only {
                            if let Some(d) = &fl.description {
                                ui.add(egui::Label::new(RichText::new(d.as_str()).font(f(14.0)).color(pal.text)).wrap());
                                ui.add_space(8.0);
                            }
                            continue;
                        }
                        let star = if fl.required { " *" } else { "" };
                        ui.label(RichText::new(format!("{}{star}", fl.label.to_uppercase())).font(fh(12.0)).color(pal.secondary));
                        if let Some(d) = &fl.description {
                            ui.label(RichText::new(d.as_str()).font(f(12.0)).color(pal.muted));
                        }
                        let mut te = if fl.paragraph { egui::TextEdit::multiline(&mut fl.value).desired_rows(4) } else { egui::TextEdit::singleline(&mut fl.value) };
                        te = te.desired_width(f32::INFINITY).margin(egui::Margin::same(8)).font(f(15.0)).hint_text(fl.placeholder.as_str());
                        if let Some(m) = fl.max {
                            te = te.char_limit(m as usize);
                        }
                        let r = ui.add(te);
                        if i == 0 && ui.memory(|m| m.focused().is_none()) {
                            r.request_focus();
                        }
                        ui.add_space(10.0);
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if button(ui, "Submit", pal.accent, 90.0).clicked() {
                        submit = true;
                    }
                    if button(ui, "Cancel", pal.input, 90.0).clicked() {
                        close = true;
                    }
                });
            });
            if submit {
                let form = form.clone();
                match c.submit_bot_form(&form) {
                    Ok(()) => close = true,
                    Err(e) => acts.push(Action::Toast(e)),
                }
            }
        }
    }
    if !close && c.modal.is_none() {
        c.modal = Some(modal);
    }
}

fn full_date(ts: &str) -> String {
    parse_time(ts).map(|t| t.format("%B %-d, %Y").to_string()).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Emoji picker
// ---------------------------------------------------------------------------

/// Discord-style section names for the Unicode emoji groups.
pub fn group_label(g: emojis::Group) -> &'static str {
    use emojis::Group::*;
    match g {
        SmileysAndEmotion => "Smileys & Emotion",
        PeopleAndBody => "People",
        AnimalsAndNature => "Nature",
        FoodAndDrink => "Food & Drink",
        TravelAndPlaces => "Travel & Places",
        Activities => "Activities",
        Objects => "Objects",
        Symbols => "Symbols",
        Flags => "Flags",
    }
}

/// Every emoji Twemoji has a picture for (Twemoji 17 covers Emoji 16).
pub fn emoji_supported(e: &emojis::Emoji) -> bool {
    e.emoji_version().major() <= 16
}

// ---------------------------------------------------------------------------
// oneko: a small cat that follows the pointer (original drawing).
// ---------------------------------------------------------------------------

pub struct Oneko {
    pos: Pos2,
    facing: f32,
    last: Instant,
    still_since: Instant,
    phase: f32,
}

impl Default for Oneko {
    fn default() -> Self {
        Oneko { pos: pos2(200.0, 200.0), facing: 1.0, last: Instant::now(), still_since: Instant::now(), phase: 0.0 }
    }
}

impl Oneko {
    pub fn show(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        let Some(target) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        let goal = target + vec2(-18.0, 14.0);
        let d = goal - self.pos;
        let dist = d.length();
        let running = dist > 24.0;
        if running {
            let step = (260.0 * dt).min(dist);
            self.pos += d / dist * step;
            if d.x.abs() > 2.0 {
                self.facing = d.x.signum();
            }
            self.phase += dt * 14.0;
            self.still_since = now;
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        let asleep = now.duration_since(self.still_since) > Duration::from_secs(4);
        if !running && !asleep {
            ctx.request_repaint_after(Duration::from_secs(4) - now.duration_since(self.still_since) + Duration::from_millis(30));
        }
        let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("oneko")));
        draw_cat(&painter, self.pos, self.facing, if running { self.phase } else { 0.0 }, asleep);
    }
}

fn draw_cat(p_: &egui::Painter, at: Pos2, facing: f32, phase: f32, asleep: bool) {
    let fur = Color32::from_rgb(250, 248, 244);
    let line = Stroke::new(1.4, Color32::from_rgb(40, 40, 46));
    let pink = Color32::from_rgb(244, 160, 170);
    let fx = |x: f32| at.x + x * facing;
    let bob = (phase.sin() * 1.5).abs();
    if asleep {
        // Curled-up loaf
        let body = Rect::from_center_size(pos2(at.x, at.y + 4.0), vec2(30.0, 16.0));
        p_.rect_filled(body, 8.0, fur);
        p_.rect_stroke(body, 8.0, line, egui::StrokeKind::Middle);
        p_.circle_filled(pos2(fx(10.0), at.y + 1.0), 7.0, fur);
        p_.circle_stroke(pos2(fx(10.0), at.y + 1.0), 7.0, line);
        p_.line_segment([pos2(fx(7.0), at.y + 1.0), pos2(fx(9.5), at.y + 2.0)], line);
        p_.line_segment([pos2(fx(11.5), at.y + 2.0), pos2(fx(14.0), at.y + 1.0)], line);
        p_.text(pos2(fx(18.0), at.y - 12.0), Align2::CENTER_CENTER, "z", fh(11.0), Color32::from_rgb(140, 150, 255));
        return;
    }
    let y = at.y - bob;
    // Tail
    let tail = vec![pos2(fx(-12.0), y + 2.0), pos2(fx(-18.0), y - 4.0 + phase.cos() * 2.0), pos2(fx(-20.0), y - 10.0)];
    p_.add(egui::Shape::line(tail, Stroke::new(3.0, Color32::from_rgb(40, 40, 46))));
    p_.add(egui::Shape::line(vec![pos2(fx(-12.0), y + 2.0), pos2(fx(-18.0), y - 4.0 + phase.cos() * 2.0), pos2(fx(-20.0), y - 10.0)], Stroke::new(1.6, fur)));
    // Legs
    for (i, lx) in [-8.0f32, -3.0, 4.0, 9.0].iter().enumerate() {
        let swing = if phase > 0.0 { (phase + i as f32 * 1.6).sin() * 3.0 } else { 0.0 };
        p_.line_segment([pos2(fx(*lx), y + 4.0), pos2(fx(*lx + swing), y + 11.0)], Stroke::new(3.0, Color32::from_rgb(40, 40, 46)));
        p_.line_segment([pos2(fx(*lx), y + 4.0), pos2(fx(*lx + swing), y + 10.0)], Stroke::new(1.6, fur));
    }
    // Body
    let body = Rect::from_center_size(pos2(at.x, y + 2.0), vec2(26.0, 12.0));
    p_.rect_filled(body, 6.0, fur);
    p_.rect_stroke(body, 6.0, line, egui::StrokeKind::Middle);
    // Head
    let head = pos2(fx(13.0), y - 5.0);
    for ex in [-4.5f32, 4.5] {
        let ear = vec![pos2(head.x + ex * 1.1 - 3.0, head.y - 3.0), pos2(head.x + ex * 1.2, head.y - 11.0), pos2(head.x + ex * 1.1 + 3.0, head.y - 4.0)];
        p_.add(egui::Shape::convex_polygon(ear, fur, line));
        p_.circle_filled(pos2(head.x + ex * 1.15, head.y - 6.0), 1.3, pink);
    }
    p_.circle_filled(head, 7.5, fur);
    p_.circle_stroke(head, 7.5, line);
    p_.circle_filled(pos2(head.x - 2.8, head.y - 0.5), 1.2, Color32::from_rgb(40, 40, 46));
    p_.circle_filled(pos2(head.x + 2.8, head.y - 0.5), 1.2, Color32::from_rgb(40, 40, 46));
    p_.circle_filled(pos2(head.x, head.y + 2.0), 1.0, pink);
}

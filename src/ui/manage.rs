//! Running a server: its settings screens, a channel's settings, the events
//! list, and the card for a DM call that is ringing.

use super::client::{Action, Client, Modal};
use super::icons::{self, Icon};
use super::net::Do;
use super::popups::{backdrop, dialog};
use super::servers::{Confirm, SLOWMODES, choice, corner_close};
use super::widgets::*;
use crate::backend::{Done, Method};
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Key, Order, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use serde_json::{Value, json};

// ---------------------------------------------------------------------------
// Channel settings
// ---------------------------------------------------------------------------

pub struct EditChannel {
    id: String,
    name: String,
    topic: String,
    slowmode: u32,
    nsfw: bool,
    /// Voice channels: kilobits per second, and the user limit.
    kbps: u32,
    user_limit: u32,
}

impl EditChannel {
    pub fn new(ch: &Channel) -> Self {
        EditChannel { id: ch.id.clone(), name: ch.name.clone(), topic: ch.topic.clone().unwrap_or_default(), slowmode: ch.slowmode, nsfw: ch.nsfw, kbps: (ch.bitrate / 1000).max(8), user_limit: ch.user_limit }
    }
}

/// Channel names are lower case with dashes; voice channels and categories keep theirs.
pub fn channel_name(kind: u8, typed: &str) -> String {
    let t = typed.trim();
    if matches!(kind, CH_VOICE | CH_STAGE | CH_CATEGORY) {
        return t.to_owned();
    }
    t.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

pub fn edit_channel(ctx: &egui::Context, c: &Client, w: &mut EditChannel, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(ch) = c.find_channel(&w.id) else { return true };
    let pal = p();
    let width = 440.0;
    let texty = matches!(ch.kind, CH_TEXT | CH_ANNOUNCEMENT | CH_FORUM);
    dialog(ctx, "edit-channel", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new("Overview").font(fh(20.0)).color(pal.header));
        ui.add_space(4.0);
        ui.label(RichText::new(format!("#{}", ch.name)).font(f(14.0)).color(pal.secondary));
        ui.add_space(20.0);
        form_label(ui, "Channel Name", false);
        field(ui, &mut w.name, "", width);
        if texty {
            ui.add_space(20.0);
            form_label(ui, if ch.is_forum() { "Post Guidelines" } else { "Channel Topic" }, false);
            let frame = egui::Frame::new().fill(pal.input).corner_radius(8).stroke(Stroke::new(1.0, pal.border)).inner_margin(egui::Margin::symmetric(11, 9));
            ui.add(
                egui::TextEdit::multiline(&mut w.topic)
                    .font(f(16.0))
                    .desired_width(width - 24.0)
                    .desired_rows(3)
                    .char_limit(1024)
                    .hint_text(RichText::new("Let everyone know how to use this channel!").color(pal.muted))
                    .frame(frame),
            );
            ui.add_space(20.0);
            form_label(ui, "Slowmode", false);
            choice(ui, "slow", &mut w.slowmode, SLOWMODES, width);
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new("Members can send one message per this interval, unless they can manage the channel or messages.").font(f(12.0)).color(pal.secondary)).wrap());
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(width - 56.0);
                    ui.label(RichText::new("Age-Restricted Channel").font(fm(16.0)).color(pal.header));
                    ui.add(egui::Label::new(RichText::new("People must confirm they are of legal age to view this channel.").font(f(14.0)).color(pal.secondary)).wrap());
                });
                switch(ui, &mut w.nsfw);
            });
        }
        let voice = matches!(ch.kind, CH_VOICE | CH_STAGE);
        if voice {
            ui.add_space(20.0);
            form_label(ui, "Bitrate", false);
            ui.spacing_mut().slider_width = width - 90.0;
            // Boosted servers allow more than 96; never offer less than the channel already has.
            let top = (ch.bitrate / 1000).max(96);
            ui.add(egui::Slider::new(&mut w.kbps, 8..=top).suffix("kbps"));
            if ch.kind == CH_VOICE {
                ui.add_space(20.0);
                form_label(ui, "User Limit", false);
                ui.add(egui::Slider::new(&mut w.user_limit, 0..=99).custom_formatter(|v, _| if v == 0.0 { "No limit".to_owned() } else { format!("{v:.0} users") }));
            }
        }
        ui.add_space(24.0);
        let ok = !w.name.trim().is_empty();
        match button_row(ui, width, &[("Cancel", pal.input), ("Save Changes", if ok { pal.accent } else { pal.accent.gamma_multiply(0.5) })]) {
            Some(0) => close = true,
            Some(_) if ok => {
                let mut body = json!({ "name": channel_name(ch.kind, &w.name) });
                // Only send what was actually changed.
                if voice && w.kbps != (ch.bitrate / 1000).max(8) {
                    body["bitrate"] = json!(w.kbps * 1000);
                }
                if ch.kind == CH_VOICE && w.user_limit != ch.user_limit {
                    body["user_limit"] = json!(w.user_limit);
                }
                if texty {
                    body["topic"] = json!(w.topic.trim());
                    body["rate_limit_per_user"] = json!(w.slowmode);
                    body["nsfw"] = json!(w.nsfw);
                }
                acts.push(Action::Do(Do::Rest { method: Method::Patch, path: format!("/channels/{}", w.id), body: Some(body), done: Done::Say("Channel updated.") }));
                close = true;
            }
            _ => {}
        }
    });
    close
}

// ---------------------------------------------------------------------------
// Server settings
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Overview,
    Roles,
    Emoji,
    Stickers,
    Invites,
    Bans,
    Members,
    AuditLog,
}

pub struct ServerSettings {
    pub guild_id: String,
    pub page: Page,
    name: String,
    description: String,
    asked_invites: bool,
    asked_bans: bool,
    asked_members: bool,
    asked_audit: bool,
}

impl ServerSettings {
    pub fn new(g: &Guild, page: Page) -> Self {
        ServerSettings { guild_id: g.id.clone(), page, name: g.name.clone(), description: g.description.clone().unwrap_or_default(), asked_invites: false, asked_bans: false, asked_members: false, asked_audit: false }
    }
}

const PERMS: &[(u64, &str)] = &[
    (MANAGE_GUILD, "Manage Server"),
    (MANAGE_ROLES, "Manage Roles"),
    (MANAGE_CHANNELS, "Manage Channels"),
    (KICK_MEMBERS, "Kick Members"),
    (BAN_MEMBERS, "Ban Members"),
    (MANAGE_MESSAGES, "Manage Messages"),
    (MANAGE_THREADS, "Manage Threads"),
    (MANAGE_EXPRESSIONS, "Manage Expressions"),
];

/// The powers of a role that are worth a mention in the list.
pub fn perm_summary(perms: u64) -> String {
    if perms & (1 << 3) != 0 {
        return "Administrator".to_owned();
    }
    let names: Vec<&str> = PERMS.iter().filter(|(bit, _)| perms & bit != 0).map(|(_, n)| *n).collect();
    if names.is_empty() { "No moderation permissions".to_owned() } else { names.join(", ") }
}

const NAV_W: f32 = 218.0;
const CONTENT_W: f32 = 660.0;

pub(super) fn page_title(ui: &mut Ui, title: &str, note: &str) {
    let pal = p();
    ui.label(RichText::new(title).font(fh(20.0)).color(pal.header));
    if !note.is_empty() {
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(note).font(f(14.0)).color(pal.secondary)).wrap());
    }
    ui.add_space(20.0);
}

pub(super) fn empty_note(ui: &mut Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, f(16.0), p().muted);
}

/// A small outlined button at the right end of a list row.
pub(super) fn row_button(ui: &mut Ui, row: Rect, id: Id, label: &str, danger: bool) -> bool {
    let pal = p();
    let w = text_width(ui.ctx(), label, fm(14.0)) + 24.0;
    let r = Rect::from_min_size(pos2(row.right() - w - 12.0, row.center().y - 16.0), vec2(w, 32.0));
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let col = if danger { pal.red } else { pal.accent };
    ui.painter().rect(r, 8.0, if resp.hovered() { col } else { Color32::TRANSPARENT }, Stroke::new(1.0, col), StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, fm(14.0), if resp.hovered() { Color32::WHITE } else { pal.header });
    resp.clicked()
}

pub(super) fn list_row(ui: &mut Ui, height: f32) -> Rect {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(r, 8.0, tint(0.078));
    }
    hline(ui.painter(), r.left(), r.right(), r.bottom());
    r
}

pub fn server_settings(ctx: &egui::Context, c: &Client, w: &mut ServerSettings, acts: &mut Vec<Action>) -> bool {
    let Some(g) = c.guild(&w.guild_id) else { return true };
    let pal = p();
    let perms = c.guild_perms(g);
    let screen = ctx.content_rect();
    let rect = Rect::from_min_max(pos2(screen.left(), screen.top() + 32.0), screen.max);
    let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
    // Ask once for the lists that aren't sent with the server.
    if w.page == Page::Invites && !w.asked_invites {
        w.asked_invites = true;
        if !c.demo {
            acts.push(Action::Do(Do::Rest { method: Method::Get, path: format!("/guilds/{}/invites", g.id), body: None, done: Done::GuildInvites { guild_id: g.id.clone() } }));
        }
    }
    if w.page == Page::Bans && !w.asked_bans {
        w.asked_bans = true;
        if !c.demo {
            acts.push(Action::Do(Do::Rest { method: Method::Get, path: format!("/guilds/{}/bans", g.id), body: None, done: Done::Bans { guild_id: g.id.clone() } }));
        }
    }
    if w.page == Page::Members && !w.asked_members {
        w.asked_members = true;
        if !c.demo {
            acts.push(Action::Do(Do::Forget("members")));
            acts.push(Action::Do(Do::Rest { method: Method::Post, path: format!("/guilds/{}/members-search", g.id), body: Some(json!({ "limit": 100, "or_query": {}, "and_query": {} })), done: Done::Store("members") }));
        }
    }
    if w.page == Page::AuditLog && !w.asked_audit {
        w.asked_audit = true;
        if !c.demo {
            acts.push(Action::Do(Do::Forget("audit")));
            acts.push(Action::Do(Do::Rest { method: Method::Get, path: format!("/guilds/{}/audit-logs?limit=50", g.id), body: None, done: Done::Store("audit") }));
        }
    }
    egui::Area::new(Id::new("server-settings")).order(Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
        let (_, _) = ui.allocate_exact_size(rect.size(), Sense::click());
        let pad = ((rect.width() - NAV_W - CONTENT_W - 120.0) / 2.0).max(0.0);
        let nav_right = rect.left() + pad + NAV_W;
        ui.painter().rect_filled(Rect::from_min_max(rect.min, pos2(nav_right, rect.bottom())), 0.0, pal.sidebar);
        ui.painter().rect_filled(Rect::from_min_max(pos2(nav_right, rect.top()), rect.max), 0.0, pal.chat);

        // Navigation
        let nav_rect = Rect::from_min_max(pos2(nav_right - NAV_W + 12.0, rect.top() + 60.0), pos2(nav_right - 6.0, rect.bottom()));
        let mut nav = ui.new_child(egui::UiBuilder::new().id_salt("ss-nav").max_rect(nav_rect).layout(egui::Layout::top_down(egui::Align::Min)));
        nav.spacing_mut().item_spacing = Vec2::ZERO;
        let (hr, _) = nav.allocate_exact_size(vec2(nav_rect.width(), 28.0), Sense::hover());
        text_fit(nav.painter(), pos2(hr.left() + 10.0, hr.center().y), Align2::LEFT_CENTER, &g.name.to_uppercase(), fh(12.0), pal.muted, hr.width() - 20.0);
        let pages: [(Page, &str, bool); 8] = [
            (Page::Overview, "Overview", true),
            (Page::Roles, "Roles", true),
            (Page::Emoji, "Emoji", true),
            (Page::Stickers, "Stickers", true),
            (Page::Invites, "Invites", perms & MANAGE_GUILD != 0),
            (Page::Members, "Members", perms & (MANAGE_GUILD | KICK_MEMBERS | BAN_MEMBERS | MANAGE_ROLES) != 0),
            (Page::AuditLog, "Audit Log", perms & super::manage3::VIEW_AUDIT_LOG != 0),
            (Page::Bans, "Bans", perms & BAN_MEMBERS != 0),
        ];
        for (page, label, allowed) in pages {
            if !allowed {
                continue;
            }
            let (r, resp) = nav.allocate_exact_size(vec2(nav_rect.width(), 32.0), Sense::click());
            let sel = w.page == page;
            if sel || resp.hovered() {
                nav.painter().rect_filled(r, 4.0, if sel { pal.selected } else { pal.hover });
            }
            nav.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, label, fm(16.0), if sel || resp.hovered() { pal.header } else { pal.secondary });
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                w.page = page;
            }
            nav.add_space(2.0);
        }

        // Close button, with "ESC" under it.
        let x = Rect::from_center_size(pos2((nav_right + 40.0 + CONTENT_W + 42.0).min(rect.right() - 30.0), rect.top() + 78.0), Vec2::splat(36.0));
        let xr = ui.interact(x, Id::new("ss-close"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().circle_stroke(x.center(), 17.0, Stroke::new(2.0, if xr.hovered() { pal.header } else { pal.secondary }));
        icons::paint(ui.painter(), x.shrink(9.0), Icon::Close, if xr.hovered() { pal.header } else { pal.secondary });
        ui.painter().text(pos2(x.center().x, x.bottom() + 10.0), Align2::CENTER_CENTER, "ESC", fh(12.0), pal.secondary);
        close |= xr.clicked();

        // The page
        let body = Rect::from_min_max(pos2(nav_right + 40.0, rect.top()), pos2((nav_right + 40.0 + CONTENT_W).min(rect.right() - 70.0), rect.bottom()));
        let mut page = ui.new_child(egui::UiBuilder::new().id_salt("ss-page").max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        egui::ScrollArea::vertical().id_salt(("ss-scroll", w.page as u8)).auto_shrink([false, false]).show(&mut page, |ui| {
            ui.set_width(body.width() - 12.0);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(60.0);
            match w.page {
                Page::Overview => overview(ui, c, g, w, perms, acts),
                Page::Roles => roles(ui, g, perms, acts),
                Page::Emoji => emoji(ui, g, perms, acts),
                Page::Stickers => stickers(ui, g, c.demo, perms, acts),
                Page::Invites => invites(ui, c, g, acts),
                Page::Bans => bans(ui, c, g, acts),
                Page::Members => super::manage3::members(ui, c, g, perms, acts),
                Page::AuditLog => super::manage3::audit_log(ui, c, g),
            }
            ui.add_space(60.0);
        });
    });
    close
}

fn overview(ui: &mut Ui, c: &Client, g: &Guild, w: &mut ServerSettings, perms: u64, acts: &mut Vec<Action>) {
    let pal = p();
    let can = perms & MANAGE_GUILD != 0;
    page_title(ui, "Server Overview", "");
    let width = ui.available_width();
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(100.0), Sense::hover());
        paint_image(ui, r, 50.0, g.icon_url_sized(256, true).as_deref(), &g.name, pal.tile());
        ui.add_space(24.0);
        ui.vertical(|ui| {
            form_label(ui, "Server Name", false);
            ui.add_enabled_ui(can, |ui| field(ui, &mut w.name, "", width - 124.0));
        });
    });
    ui.add_space(24.0);
    form_label(ui, "Description", false);
    ui.add_enabled_ui(can, |ui| field(ui, &mut w.description, "Tell people what this server is about", width));
    ui.add_space(24.0);
    hline(ui.painter(), ui.cursor().left(), ui.cursor().left() + width, ui.cursor().top());
    ui.add_space(20.0);
    for (label, value) in [
        ("Members", g.member_count.map(|n| n.to_string()).unwrap_or_else(|| "Unknown".into())),
        ("Channels", g.channels.iter().filter(|ch| ch.kind != CH_CATEGORY).count().to_string()),
        ("Roles", g.roles.len().saturating_sub(1).to_string()),
        ("Owner", g.owner_id.as_deref().and_then(|id| c.users.get(id)).map(|u| c.display_name(u, None)).unwrap_or_else(|| "Unknown".into())),
    ] {
        let (r, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, fm(16.0), pal.secondary);
        ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, value, f(16.0), pal.header);
    }
    if can {
        ui.add_space(24.0);
        let changed = w.name.trim() != g.name || w.description.trim() != g.description.as_deref().unwrap_or("");
        let ok = changed && w.name.trim().chars().count() >= 2;
        if wide_button(ui, "Save Changes", if ok { pal.green } else { pal.green.gamma_multiply(0.4) }, 160.0, ok).clicked() && ok {
            let body = json!({ "name": w.name.trim(), "description": w.description.trim() });
            acts.push(Action::Do(Do::Rest { method: Method::Patch, path: format!("/guilds/{}", g.id), body: Some(body), done: Done::Say("Server updated.") }));
        }
    } else {
        ui.add_space(16.0);
        ui.label(RichText::new("You need the Manage Server permission to change these.").font(f(14.0)).color(pal.muted));
    }
}

fn roles(ui: &mut Ui, g: &Guild, perms: u64, acts: &mut Vec<Action>) {
    use super::manage2::RoleEdit;
    let pal = p();
    page_title(ui, "Roles", "Use roles to group your server members and assign permissions.");
    let can = perms & MANAGE_ROLES != 0;
    if can {
        if wide_button(ui, "Create Role", pal.accent, 130.0, true).clicked() {
            acts.push(Action::OpenModal(Modal::EditRole(RoleEdit::new(&g.id))));
        }
        ui.add_space(16.0);
    }
    let mut list: Vec<&Role> = g.roles.iter().filter(|r| r.id != g.id).collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.position));
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().text(pos2(head.left() + 12.0, head.center().y), Align2::LEFT_CENTER, format!("ROLES — {}", list.len()), fh(12.0), pal.muted);
    hline(ui.painter(), head.left(), head.right(), head.bottom());
    let order: Vec<(String, i64)> = list.iter().map(|r| (r.id.clone(), r.position)).collect();
    for (index, r) in list.into_iter().enumerate() {
        let row = list_row(ui, 56.0);
        if can {
            for (k, (mark, up)) in [("↑", true), ("↓", false)].into_iter().enumerate() {
                let Some(pair) = super::manage2::role_swap(&order, index, up) else { continue };
                let b = Rect::from_min_size(pos2(row.right() - 142.0 + k as f32 * 30.0, row.center().y - 14.0), vec2(28.0, 28.0));
                let resp = ui.interact(b, Id::new(("role-move", &r.id, up)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect(b, 6.0, if resp.hovered() { tint(0.2) } else { tint(0.122) }, Stroke::NONE, StrokeKind::Inside);
                ui.painter().text(b.center(), Align2::CENTER_CENTER, mark, fm(14.0), pal.header);
                if resp.on_hover_text(if up { "Move up" } else { "Move down" }).clicked() {
                    let body: Vec<Value> = pair.iter().map(|(id, pos)| json!({ "id": id, "position": pos })).collect();
                    acts.push(Action::Do(Do::Rest { method: Method::Patch, path: format!("/guilds/{}/roles", g.id), body: Some(Value::Array(body)), done: Done::Say("Role moved.") }));
                }
            }
        }
        let col = if r.color == 0 { pal.secondary } else { Color32::from_rgb((r.color >> 16) as u8, (r.color >> 8) as u8, r.color as u8) };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), Vec2::splat(22.0)), Icon::Shield, col);
        text_fit(ui.painter(), pos2(row.left() + 48.0, row.center().y - 9.0), Align2::LEFT_CENTER, &r.name, fm(16.0), pal.header, row.width() * 0.5);
        text_fit(ui.painter(), pos2(row.left() + 48.0, row.center().y + 11.0), Align2::LEFT_CENTER, &perm_summary(r.permissions), f(12.0), pal.secondary, row.width() - 180.0);
        let mut tags = Vec::new();
        if r.hoist {
            tags.push("Shown separately");
        }
        if r.mentionable {
            tags.push("Mentionable");
        }
        if r.managed {
            tags.push("Managed by an app");
        }
        let edit = can && !r.managed;
        ui.painter().text(pos2(row.right() - if can { 154.0 } else { 12.0 }, row.center().y), Align2::RIGHT_CENTER, tags.join(" · "), f(12.0), pal.muted);
        if edit && row_button(ui, row, Id::new(("role-edit", &r.id)), "Edit", false) {
            acts.push(Action::OpenModal(Modal::EditRole(RoleEdit::of(&g.id, r))));
        }
    }
    let everyone = g.roles.iter().find(|r| r.id == g.id);
    if let Some(r) = everyone {
        let row = list_row(ui, 56.0);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), Vec2::splat(22.0)), Icon::People, pal.secondary);
        ui.painter().text(pos2(row.left() + 48.0, row.center().y - 9.0), Align2::LEFT_CENTER, "@everyone", fm(16.0), pal.header);
        text_fit(ui.painter(), pos2(row.left() + 48.0, row.center().y + 11.0), Align2::LEFT_CENTER, &perm_summary(r.permissions), f(12.0), pal.secondary, row.width() - 180.0);
        ui.painter().text(pos2(row.right() - if can { 76.0 } else { 12.0 }, row.center().y), Align2::RIGHT_CENTER, "Default permissions", f(12.0), pal.muted);
        if can && row_button(ui, row, Id::new("role-edit-everyone"), "Edit", false) {
            acts.push(Action::OpenModal(Modal::EditRole(RoleEdit::of(&g.id, r))));
        }
    }
}

fn emoji(ui: &mut Ui, g: &Guild, perms: u64, acts: &mut Vec<Action>) {
    let pal = p();
    page_title(ui, "Emoji", "Custom emoji anyone in this server can use.");
    let can = perms & MANAGE_EXPRESSIONS != 0;
    if can {
        if wide_button(ui, "Upload Emoji", pal.accent, 140.0, true).clicked() {
            super::manage2::upload_emoji(&g.id, acts);
        }
        ui.add_space(6.0);
        ui.label(RichText::new("PNG, JPEG, GIF or WebP, up to 256 KB. The file's name becomes the emoji's name.").font(f(12.0)).color(pal.muted));
        ui.add_space(16.0);
    }
    if g.emojis.is_empty() {
        return empty_note(ui, "This server has no custom emoji.");
    }
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().text(pos2(head.left() + 12.0, head.center().y), Align2::LEFT_CENTER, format!("EMOJI — {}", g.emojis.len()), fh(12.0), pal.muted);
    hline(ui.painter(), head.left(), head.right(), head.bottom());
    for e in &g.emojis {
        let row = list_row(ui, 48.0);
        if !ui.is_rect_visible(row) {
            continue;
        }
        let ext = if e.animated { "gif" } else { "webp" };
        egui::Image::new(format!("{CDN}/emojis/{}.{ext}?size=48", e.id)).paint_at(ui, Rect::from_center_size(pos2(row.left() + 28.0, row.center().y), Vec2::splat(32.0)));
        ui.painter().text(pos2(row.left() + 60.0, row.center().y), Align2::LEFT_CENTER, format!(":{}:", e.name), fm(16.0), pal.header);
        if e.animated {
            ui.painter().text(pos2(row.right() - if can { 190.0 } else { 12.0 }, row.center().y), Align2::RIGHT_CENTER, "Animated", f(12.0), pal.muted);
        }
        if can {
            let path = format!("/guilds/{}/emojis/{}", g.id, e.id);
            if row_button(ui, row, Id::new(("emoji-del", &e.id)), "Delete", true) {
                acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                    title: "Delete Emoji".into(),
                    body: format!("Are you sure you want to delete :{}:? This can't be undone.", e.name),
                    yes: "Delete",
                    danger: true,
                    act: Some(Do::Rest { method: Method::Delete, path: path.clone(), body: None, done: Done::Say("Emoji deleted.") }),
                })));
            }
            let shifted = row.translate(vec2(-84.0, 0.0));
            if row_button(ui, shifted, Id::new(("emoji-name", &e.id)), "Rename", false) {
                acts.push(Action::OpenModal(Modal::Prompt(super::manage2::Prompt { title: "Rename Emoji", label: "Emoji Name", value: e.name.clone(), path, key: "name", said: "Emoji renamed." })));
            }
        }
    }
}

fn stickers(ui: &mut Ui, g: &Guild, demo: bool, perms: u64, acts: &mut Vec<Action>) {
    let pal = p();
    page_title(ui, "Stickers", "Stickers anyone in this server can use.");
    if perms & MANAGE_EXPRESSIONS != 0 {
        if wide_button(ui, "Upload Sticker", pal.accent, 150.0, true).clicked() {
            super::manage2::upload_sticker(&g.id, acts);
        }
        ui.add_space(6.0);
        ui.label(RichText::new("PNG, APNG or GIF, 320 x 320, up to 512 KB. The file's name becomes the sticker's name.").font(f(12.0)).color(pal.muted));
        ui.add_space(16.0);
    }
    if g.stickers.is_empty() {
        return empty_note(ui, "This server has no stickers.");
    }
    for s in &g.stickers {
        let row = list_row(ui, 80.0);
        if !ui.is_rect_visible(row) {
            continue;
        }
        let pic = Rect::from_center_size(pos2(row.left() + 44.0, row.center().y), Vec2::splat(64.0));
        match s.url(160) {
            Some(url) => egui::Image::new(url).paint_at(ui, pic),
            None if crate::lottie::sticker(ui, pic, &s.id, true, demo) => {}
            None => drop(ui.painter().rect_filled(pic, 8.0, tint(0.122))),
        };
        text_fit(ui.painter(), pos2(row.left() + 92.0, row.center().y - 10.0), Align2::LEFT_CENTER, &s.name, fm(16.0), pal.header, row.width() - 110.0);
        text_fit(ui.painter(), pos2(row.left() + 92.0, row.center().y + 12.0), Align2::LEFT_CENTER, &s.description, f(14.0), pal.secondary, row.width() - 110.0);
    }
}

fn invites(ui: &mut Ui, c: &Client, g: &Guild, acts: &mut Vec<Action>) {
    let pal = p();
    page_title(ui, "Invites", "Every invite link that still works for this server.");
    let Some(list) = c.more.guild_invites.get(&g.id) else { return empty_note(ui, "Loading...") };
    if list.is_empty() {
        return empty_note(ui, "There are no active invites.");
    }
    for inv in list {
        let Some(code) = inv["code"].as_str() else { continue };
        let row = list_row(ui, 56.0);
        let who = inv["inviter"]["global_name"].as_str().or(inv["inviter"]["username"].as_str()).unwrap_or("Unknown");
        let chan = inv["channel"]["name"].as_str().map(|n| format!("#{n}")).unwrap_or_default();
        let uses = inv["uses"].as_u64().unwrap_or(0);
        let max = inv["max_uses"].as_u64().unwrap_or(0);
        let used = if max > 0 { format!("{uses}/{max} uses") } else { format!("{uses} uses") };
        let expires = match inv["expires_at"].as_str() {
            Some(t) => format!("expires {}", format_stamp(t)),
            None => "never expires".to_owned(),
        };
        let hide = c.settings.extra.streamer_mode && c.settings.extra.streamer_hide_invites;
        ui.painter().text(pos2(row.left() + 12.0, row.center().y - 9.0), Align2::LEFT_CENTER, if hide { "••••••••" } else { code }, fm(16.0), pal.header);
        text_fit(ui.painter(), pos2(row.left() + 12.0, row.center().y + 11.0), Align2::LEFT_CENTER, &format!("{who} · {chan} · {used} · {expires}"), f(12.0), pal.secondary, row.width() - 130.0);
        if row_button(ui, row, Id::new(("revoke", code)), "Revoke", true) {
            let (gid, code) = (g.id.clone(), code.to_owned());
            acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                title: "Revoke Invite".into(),
                body: format!("Are you sure you want to revoke the invite {code}? Nobody will be able to join with it any more."),
                yes: "Revoke",
                danger: true,
                act: Some(Do::Revoke { guild_id: gid, code }),
            })));
        }
    }
}

fn bans(ui: &mut Ui, c: &Client, g: &Guild, acts: &mut Vec<Action>) {
    let pal = p();
    page_title(ui, "Bans", "Bans are by account and IP. A banned person can't rejoin until they are unbanned.");
    let Some(list) = c.more.bans.get(&g.id) else { return empty_note(ui, "Loading...") };
    if list.is_empty() {
        return empty_note(ui, "Nobody is banned from this server.");
    }
    for (u, reason) in list {
        let row = list_row(ui, 56.0);
        avatar(ui, Rect::from_center_size(pos2(row.left() + 28.0, row.center().y), Vec2::splat(32.0)), &u.avatar_url_sized(64, false), u.display_name(), None, pal.chat, false);
        text_fit(ui.painter(), pos2(row.left() + 56.0, row.center().y - 9.0), Align2::LEFT_CENTER, u.display_name(), fm(16.0), pal.header, row.width() - 180.0);
        let why = if reason.is_empty() { "No reason given" } else { reason.as_str() };
        text_fit(ui.painter(), pos2(row.left() + 56.0, row.center().y + 11.0), Align2::LEFT_CENTER, why, f(12.0), pal.secondary, row.width() - 180.0);
        if row_button(ui, row, Id::new(("unban", &u.id)), "Revoke Ban", true) {
            acts.push(Action::Do(Do::Unban { guild_id: g.id.clone(), user_id: u.id.clone() }));
        }
    }
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/// "Sat Jan 3 · 7:00 PM" in your own time zone.
pub fn event_time(iso: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(iso) {
        Ok(t) => t.with_timezone(&chrono::Local).format("%a %b %-d · %-I:%M %p").to_string(),
        Err(_) => String::new(),
    }
}

pub fn event_count(n: usize) -> String {
    match n {
        0 => "No Events".to_owned(),
        1 => "1 Event".to_owned(),
        n => format!("{n} Events"),
    }
}

pub fn events(ctx: &egui::Context, c: &Client, guild_id: &str, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(g) = c.guild(guild_id) else { return true };
    let pal = p();
    let width = 560.0;
    let list = c.more.events.get(guild_id);
    dialog(ctx, "events", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            icons::paint(ui.painter(), r, Icon::Calendar, pal.secondary);
            ui.add_space(8.0);
            ui.label(RichText::new(event_count(list.map_or(0, Vec::len))).font(fh(20.0)).color(pal.header));
        });
        if c.guild_perms(g) & super::manage2::MANAGE_EVENTS != 0 {
            ui.add_space(12.0);
            if wide_button(ui, "Create Event", pal.accent, 140.0, true).clicked() {
                acts.push(Action::OpenModal(Modal::NewEvent(super::manage2::NewEvent::new(guild_id))));
            }
        }
        ui.add_space(16.0);
        let Some(list) = list else {
            return empty_note(ui, "Loading...");
        };
        if list.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(width, 160.0), Sense::hover());
            icons::paint(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 30.0), Vec2::splat(48.0)), Icon::Calendar, pal.muted);
            ui.painter().text(r.center() + vec2(0.0, 20.0), Align2::CENTER_CENTER, "There are no upcoming events.", fh(16.0), pal.header);
            ui.painter().text(r.center() + vec2(0.0, 44.0), Align2::CENTER_CENTER, "Events scheduled in this server show up here.", f(14.0), pal.secondary);
            return;
        }
        egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 260.0).show(ui, |ui| {
            for e in list {
                let Some(id) = e["id"].as_str() else { continue };
                let live = e["status"].as_u64() == Some(2);
                let (card, _) = ui.allocate_exact_size(vec2(width, 132.0), Sense::hover());
                ui.painter().rect(card, 8.0, pal.chat, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside);
                let x = card.left() + 16.0;
                let when = if live { "Happening Now".to_owned() } else { event_time(e["scheduled_start_time"].as_str().unwrap_or("")) };
                icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 8.0, card.top() + 24.0), Vec2::splat(16.0)), Icon::Calendar, if live { pal.green } else { pal.secondary });
                ui.painter().text(pos2(x + 24.0, card.top() + 24.0), Align2::LEFT_CENTER, when, fh(12.0), if live { pal.green } else { pal.secondary });
                let going = e["user_count"].as_u64().unwrap_or(0);
                if going > 0 {
                    icons::paint(ui.painter(), Rect::from_center_size(pos2(card.right() - 52.0, card.top() + 24.0), Vec2::splat(16.0)), Icon::People, pal.secondary);
                    ui.painter().text(pos2(card.right() - 16.0, card.top() + 24.0), Align2::RIGHT_CENTER, going.to_string(), fm(14.0), pal.secondary);
                }
                text_fit(ui.painter(), pos2(x, card.top() + 50.0), Align2::LEFT_CENTER, e["name"].as_str().unwrap_or(""), fh(16.0), pal.header, width - 32.0);
                text_fit(ui.painter(), pos2(x, card.top() + 72.0), Align2::LEFT_CENTER, e["description"].as_str().unwrap_or("").lines().next().unwrap_or(""), f(14.0), pal.secondary, width - 32.0);
                hline(ui.painter(), card.left(), card.right(), card.top() + 90.0);
                // Where it happens
                let place = match e["channel_id"].as_str().and_then(|ch| g.channels.iter().find(|x| x.id == ch)) {
                    Some(ch) => (if ch.kind == CH_STAGE { Icon::Stage } else { Icon::Speaker }, ch.name.clone()),
                    None => (Icon::Globe, e["entity_metadata"]["location"].as_str().unwrap_or("Somewhere else").to_owned()),
                };
                icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 8.0, card.bottom() - 21.0), Vec2::splat(16.0)), place.0, pal.secondary);
                text_fit(ui.painter(), pos2(x + 24.0, card.bottom() - 21.0), Align2::LEFT_CENTER, &place.1, fm(14.0), pal.secondary, width - 200.0);
                let on = c.more.interested.contains(id);
                let label = if on { "Interested ✓" } else { "Interested" };
                let bw = text_width(ui.ctx(), label, fm(14.0)) + 28.0;
                let b = Rect::from_min_size(pos2(card.right() - bw - 12.0, card.bottom() - 37.0), vec2(bw, 32.0));
                let resp = ui.interact(b, Id::new(("event-go", id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect(b, 8.0, if on { pal.accent } else if resp.hovered() { tint(0.2) } else { tint(0.122) }, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside);
                ui.painter().text(b.center(), Align2::CENTER_CENTER, label, fm(14.0), pal.header);
                if resp.clicked() {
                    acts.push(Action::Do(Do::Interested { guild_id: guild_id.to_owned(), event_id: id.to_owned(), on: !on }));
                }
                if c.guild_perms(g) & super::manage2::MANAGE_EVENTS != 0 {
                    let d = Rect::from_min_size(pos2(b.left() - 82.0, b.top()), vec2(74.0, 32.0));
                    let del = ui.interact(d, Id::new(("event-del", id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect(d, 8.0, if del.hovered() { pal.red } else { Color32::TRANSPARENT }, Stroke::new(1.0, pal.red), StrokeKind::Inside);
                    ui.painter().text(d.center(), Align2::CENTER_CENTER, "Cancel", fm(14.0), pal.header);
                    let ed = Rect::from_min_size(pos2(d.left() - 62.0, d.top()), vec2(54.0, 32.0));
                    let edit = ui.interact(ed, Id::new(("event-edit", id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().rect(ed, 8.0, if edit.hovered() { tint(0.2) } else { tint(0.122) }, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside);
                    ui.painter().text(ed.center(), Align2::CENTER_CENTER, "Edit", fm(14.0), pal.header);
                    if edit.clicked() {
                        acts.push(Action::OpenModal(Modal::NewEvent(super::manage2::NewEvent::of(g, e))));
                    }
                    if del.clicked() {
                        acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                            title: "Cancel Event".into(),
                            body: "Are you sure you want to cancel this event? This can't be undone.".into(),
                            yes: "Cancel Event",
                            danger: true,
                            act: Some(Do::Rest { method: Method::Delete, path: format!("/guilds/{guild_id}/scheduled-events/{id}"), body: None, done: Done::EventMade(guild_id.to_owned(), "Event cancelled.") }),
                        })));
                    }
                }
                ui.add_space(8.0);
            }
        });
    });
    close
}

// ---------------------------------------------------------------------------
// DM calls
// ---------------------------------------------------------------------------

/// The card for a call that is ringing you.
pub fn incoming_call(ctx: &egui::Context, c: &Client, acts: &mut Vec<Action>) {
    let me = c.me_id();
    let in_call = c.voice.as_ref().map(|v| v.channel_id.as_str());
    let Some((cid, _)) = c.more.calls.iter().find(|(cid, ringing)| ringing.iter().any(|r| r == me) && in_call != Some(cid.as_str())) else { return };
    let Some(ch) = c.find_channel(cid) else { return };
    let pal = p();
    let screen = ctx.content_rect();
    let size = vec2(232.0, 256.0);
    egui::Area::new(Id::new("incoming-call")).order(Order::Foreground).fixed_pos(screen.center() - size / 2.0).show(ctx, |ui| {
        egui::Frame::new()
            .fill(pal.floating)
            .stroke(Stroke::new(1.0, tint(0.122)))
            .corner_radius(12)
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(140) })
            .show(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                let pic = Rect::from_center_size(pos2(r.center().x, r.top() + 72.0), Vec2::splat(80.0));
                match ch.recipients.first().filter(|_| ch.kind == CH_DM) {
                    Some(u) => avatar(ui, pic, &u.avatar_url_sized(160, false), u.display_name(), None, pal.floating, false),
                    None => paint_image(ui, pic, 40.0, ch.group_icon_url().as_deref(), &c.dm_title(ch), pal.accent),
                }
                text_fit(ui.painter(), pos2(r.center().x, r.top() + 136.0), Align2::CENTER_CENTER, &c.dm_title(ch), fh(20.0), pal.header, size.x - 24.0);
                ui.painter().text(pos2(r.center().x, r.top() + 162.0), Align2::CENTER_CENTER, "Incoming Call...", f(14.0), pal.secondary);
                for (i, (icon, tip, fill)) in [(Icon::Hangup, "Decline", pal.red), (Icon::Phone, "Join Call", pal.green)].into_iter().enumerate() {
                    let b = Rect::from_center_size(pos2(r.center().x + if i == 0 { -40.0 } else { 40.0 }, r.bottom() - 48.0), Vec2::splat(56.0));
                    let resp = ui.interact(b, Id::new(("call-answer", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    ui.painter().circle_filled(b.center(), 28.0, if resp.hovered() { fill.gamma_multiply(0.85) } else { fill });
                    icons::paint(ui.painter(), b.shrink(16.0), icon, Color32::WHITE);
                    if resp.on_hover_text(tip).clicked() {
                        if i == 1 {
                            acts.push(Action::JoinVoice(cid.clone()));
                        }
                        acts.push(Action::Do(Do::CallDecline(cid.clone())));
                    }
                }
            });
    });
}

/// Demo data for the screens above.
pub fn demo_events(now_ms: i64, voice_channel: &str) -> Vec<Value> {
    let at = |hours: i64| chrono::DateTime::from_timestamp_millis(now_ms + hours * 3_600_000).unwrap_or_default().to_rfc3339();
    vec![
        json!({ "id": "8101", "name": "Saturday meetup", "description": "Show and tell, then pair programming.", "scheduled_start_time": at(-1), "status": 2, "entity_type": 2, "channel_id": voice_channel, "user_count": 14 }),
        json!({ "id": "8102", "name": "Rust 2024 edition Q&A", "description": "Bring your migration questions.", "scheduled_start_time": at(50), "status": 1, "entity_type": 3, "entity_metadata": { "location": "Community hall, room 2" }, "user_count": 37 }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_powers_are_summarised() {
        assert_eq!(perm_summary(1 << 3), "Administrator");
        assert_eq!(perm_summary(KICK_MEMBERS | BAN_MEMBERS), "Kick Members, Ban Members");
        assert_eq!(perm_summary(SEND_MESSAGES), "No moderation permissions");
    }

    #[test]
    fn channel_names_follow_the_kind() {
        assert_eq!(channel_name(CH_TEXT, " Off Topic  Chat "), "off-topic-chat");
        assert_eq!(channel_name(CH_VOICE, " Movie Night "), "Movie Night");
    }

    #[test]
    fn events_are_counted_and_dated() {
        assert_eq!(event_count(0), "No Events");
        assert_eq!(event_count(1), "1 Event");
        assert_eq!(event_count(3), "3 Events");
        assert_eq!(event_time("not a date"), "");
        assert!(event_time("2026-01-03T19:00:00+00:00").contains("Jan"));
    }
}

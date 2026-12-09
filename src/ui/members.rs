//! Member list, the DM profile side panel and the Friends page.

use super::client::{Action, Client, FriendsTab, SettingsPage};
use super::icons::{self, Icon};
use super::widgets::*;
use crate::backend::Command;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};

pub const MEMBERS_W: f32 = 240.0;
pub const PROFILE_W: f32 = 340.0;

fn group_header(ui: &mut Ui, text: &str) {
    let pal = p();
    ui.add_space(20.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    text_fit(ui.painter(), pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, &text.to_uppercase(), fm(12.0), pal.channel, r.width() - 24.0);
    ui.add_space(4.0);
}

#[allow(clippy::too_many_arguments)]
fn member_row(
    ui: &mut Ui,
    c: &Client,
    guild: Option<&Guild>,
    user: &User,
    nick: Option<&str>,
    roles: &[String],
    presence: &Presence,
    timed_out: Option<&str>,
    acts: &mut Vec<Action>,
) {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let r = Rect::from_min_max(pos2(row.left() + 8.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
    let resp = ui.interact(r, Id::new(("member", &user.id, guild.map(|g| g.id.as_str()))), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, pal.hover);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let offline = presence.status == "offline";
    let fade = |col: Color32| if offline && !resp.hovered() { col.gamma_multiply(0.35) } else { col };
    let ar = Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), Vec2::splat(32.0));
    let ring = if resp.hovered() { pal.hover } else { pal.sidebar };
    let st = if offline { None } else { Some((presence.status.as_str(), presence.mobile && !presence.desktop)) };
    if ui.is_rect_visible(ar) {
        paint_image(ui, ar, 16.0, Some(&user.avatar_url_sized(64, c.on("AlwaysAnimate") || resp.hovered())), user.display_name(), pal.selected);
        if offline && !resp.hovered() {
            ui.painter().circle_filled(ar.center(), 16.5, pal.sidebar.gamma_multiply(0.6));
        }
        if let Some((s, mobile)) = st {
            status_dot(ui.painter(), ar.right_bottom() - vec2(5.0, 5.0), 5.0, s, ring, c.on("ColorSighted"), mobile);
        }
    }
    let name = c.display_name(user, nick);
    let col = fade(c.member_color(guild, &user.id, roles).unwrap_or(pal.channel));
    let tx = r.left() + 48.0;
    let mut room = r.width() - 52.0;
    let has_sub = presence.activity.is_some() && !offline;
    let ny = if has_sub { r.center().y - 8.0 } else { r.center().y };
    let mut x = tx;
    if c.on("BetterRoleDot") {
        if let Some(rc) = guild.and_then(|g| g.role_color(roles)) {
            ui.painter().circle_filled(pos2(x + 4.0, ny), 4.0, fade(rgb(rc)));
            x += 12.0;
            room -= 12.0;
        }
    }
    let nw = text_fit(ui.painter(), pos2(x, ny), Align2::LEFT_CENTER, &name, fm(16.0), col, room - 40.0);
    x += nw + 4.0;
    if user.bot {
        x += tag(ui.painter(), pos2(x, ny), "APP") + 4.0;
    }
    if guild.is_some_and(|g| g.owner_id.as_deref() == Some(&user.id)) {
        icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 7.0, ny), Vec2::splat(14.0)), Icon::Crown, Color32::from_rgb(240, 178, 50));
        x += 18.0;
    }
    if c.on("ShowTimeoutDuration") {
        if let Some(until) = timed_out.and_then(parse_time) {
            if until > chrono::Local::now() {
                icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 7.0, ny), Vec2::splat(14.0)), Icon::Clock, pal.red);
                x += 18.0;
            }
        }
    }
    if c.on("PlatformIndicators") && !offline {
        for (on, icon) in [(presence.desktop, Icon::Monitor), (presence.web, Icon::Globe), (presence.mobile, Icon::Phone)] {
            if on && x < r.right() - 14.0 {
                icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 7.0, ny), Vec2::splat(13.0)), icon, status_color(&presence.status));
                x += 16.0;
            }
        }
    }
    if has_sub {
        if let Some(a) = &presence.activity {
            text_fit(ui.painter(), pos2(tx, r.center().y + 10.0), Align2::LEFT_CENTER, a, f(12.0), pal.secondary, room);
        }
    }
    if resp.clicked() {
        acts.push(Action::OpenProfile { user_id: user.id.clone(), guild_id: guild.map(|g| g.id.clone()), anchor: pos2(r.left() - 12.0, r.top()) });
    }
    resp.context_menu(|ui| super::popups::user_menu(ui, c, user, guild.map(|g| g.id.as_str()), acts));
}

/// Right-hand member list for a server channel or group DM.
pub fn member_list(ui: &mut Ui, rect: Rect, c: &Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    ui.painter().rect_filled(rect, 0.0, pal.sidebar);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.set_clip_rect(rect);
    egui::ScrollArea::vertical().id_salt(("members", &ch.id)).auto_shrink(false).show(&mut ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.set_width(rect.width());
        if ch.guild_id.is_none() {
            group_header(ui, &format!("Members — {}", ch.recipients.len() + 1));
            if let Some(me) = &c.me {
                let pr = c.presence(&me.id);
                member_row(ui, c, None, me, None, &[], &pr, None, acts);
            }
            for u in &ch.recipients {
                let pr = c.presence(&u.id);
                member_row(ui, c, None, u, None, &[], &pr, None, acts);
            }
            return;
        }
        let guild = ch.guild_id.as_deref().and_then(|g| c.guild(g));
        let Some(gid) = ch.guild_id.as_deref() else { return };
        let list = c.member_lists.get(gid);
        let Some(list) = list.filter(|l| !l.items.is_empty()) else {
            ui.add_space(20.0);
            ui.label(RichText::new("   Loading members…").color(pal.muted));
            if !c.subscribed.contains(&(gid.to_owned(), ch.id.clone())) {
                acts.push(Action::FetchOnce(
                    format!("sub:{gid}:{}", ch.id),
                    Command::SubscribeMembers { guild_id: gid.to_owned(), channel_id: ch.id.clone() },
                ));
            }
            return;
        };
        if c.on("MemberCount") {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let (d, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(d.center(), 4.0, pal.green);
                ui.label(RichText::new(format!(" {} Online  ", list.online)).font(fm(12.0)).color(pal.secondary));
                let (d, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(d.center(), 4.0, pal.grey);
                ui.label(RichText::new(format!(" {} Members", list.total.max(guild.and_then(|g| g.member_count).unwrap_or(0)))).font(fm(12.0)).color(pal.secondary));
            });
        }
        for item in list.items.iter() {
            match item {
                Some(MemberItem::Group { id, count }) => {
                    let name = match id.as_str() {
                        "online" => "Online".to_owned(),
                        "offline" => "Offline".to_owned(),
                        rid => guild.and_then(|g| g.role(rid)).map(|r| r.name.clone()).unwrap_or_else(|| "Members".into()),
                    };
                    group_header(ui, &format!("{name} — {count}"));
                }
                Some(MemberItem::Member { user, nick, roles, presence, timed_out_until }) => {
                    member_row(ui, c, guild, user, nick.as_deref(), roles, presence, timed_out_until.as_deref(), acts);
                }
                None => {
                    ui.add_space(44.0);
                }
            }
        }
        ui.add_space(16.0);
    });
}

/// Profile panel shown beside a one-to-one DM.
pub fn dm_profile(ui: &mut Ui, rect: Rect, c: &Client, u: &User, acts: &mut Vec<Action>) {
    let pal = p();
    ui.painter().rect_filled(rect, 0.0, pal.sidebar);
    if !c.profiles.contains_key(&u.id) && !c.demo {
        acts.push(Action::FetchOnce(format!("profile:{}", u.id), Command::FetchProfile { user_id: u.id.clone(), guild_id: None }));
    }
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.set_clip_rect(rect);
    egui::ScrollArea::vertical().id_salt(("dmprof", &u.id)).auto_shrink(false).show(&mut ui, |ui| {
        ui.set_width(rect.width());
        super::popups::profile_body(ui, c, u, None, rect.width(), true, acts);
    });
}

// ---------------------------------------------------------------------------
// Friends
// ---------------------------------------------------------------------------

pub fn friends(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    ui.painter().rect_filled(rect, 0.0, pal.chat);
    // Header with tabs
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), 48.0));
    ui.painter().line_segment([header.left_bottom(), header.right_bottom()], Stroke::new(1.0, Color32::from_black_alpha(if pal.light { 25 } else { 70 })));
    let cy = header.center().y;
    icons::paint(ui.painter(), Rect::from_center_size(pos2(header.left() + 28.0, cy), Vec2::splat(24.0)), Icon::People, pal.muted);
    let mut x = header.left() + 48.0;
    x += text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, "Friends", fh(16.0), pal.header, 100.0) + 16.0;
    ui.painter().circle_filled(pos2(x - 8.0, cy), 2.0, pal.muted);
    x += 4.0;
    let pending_n = c.relationships.iter().filter(|r| r.kind == 3).count() as u32;
    for (tab, label) in [(FriendsTab::Online, "Online"), (FriendsTab::All, "All"), (FriendsTab::Pending, "Pending"), (FriendsTab::Blocked, "Blocked"), (FriendsTab::Add, "Add Friend")] {
        let add = tab == FriendsTab::Add;
        let w = text_width(ui.ctx(), label, fm(16.0)) + 16.0 + if tab == FriendsTab::Pending && pending_n > 0 { 22.0 } else { 0.0 };
        let r = Rect::from_min_size(pos2(x, cy - 13.0), vec2(w, 26.0));
        x += w + 12.0;
        let resp = ui.interact(r, Id::new(("ftab", label)), Sense::click());
        let selected = c.friends_tab == tab;
        let (bg, fg) = if add {
            if selected { (Color32::TRANSPARENT, pal.green) } else { (pal.green.gamma_multiply(if resp.hovered() { 0.85 } else { 1.0 }), Color32::WHITE) }
        } else if selected {
            (pal.selected, pal.header)
        } else if resp.hovered() {
            (pal.hover, pal.text)
        } else {
            (Color32::TRANSPARENT, pal.secondary)
        };
        ui.painter().rect_filled(r, 4.0, bg);
        ui.painter().text(pos2(r.left() + 8.0, cy), Align2::LEFT_CENTER, label, fm(16.0), fg);
        if tab == FriendsTab::Pending && pending_n > 0 && !c.on("NoPendingCount") {
            badge(ui.painter(), pos2(r.right() - 14.0, cy), pending_n, None);
        }
        if resp.clicked() {
            acts.push(Action::FriendsTab(tab));
            if add {
                acts.push(Action::Cmd(Command::FetchFriendInvites));
            }
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    // Active Now column
    let active_w = if rect.width() > 860.0 { (rect.width() * 0.3).clamp(280.0, 360.0) } else { 0.0 };
    let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), pos2(rect.right() - active_w, rect.bottom()));
    if active_w > 0.0 {
        let ar = Rect::from_min_max(pos2(body.right(), header.bottom()), rect.max);
        active_now(ui, ar, c, acts);
    }

    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(20.0, 0.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.set_clip_rect(body);
    if c.friends_tab == FriendsTab::Add {
        add_friend(&mut ui, c, acts);
        return;
    }
    // Search box, like Discord's.
    let q_id = Id::new("friends-search");
    let mut query: String = ui.data(|d| d.get_temp(q_id)).unwrap_or_default();
    ui.add_space(16.0);
    let (sr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    ui.painter().rect_filled(sr, 6.0, if pal.panels { pal.input } else { pal.rail });
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink2(vec2(10.0, 4.0))));
    child.add(
        egui::TextEdit::singleline(&mut query)
            .hint_text(RichText::new("Search").color(pal.muted).font(f(15.0)))
            .frame(egui::Frame::NONE)
            .font(f(15.0))
            .desired_width(sr.width() - 44.0)
            .margin(egui::Margin::symmetric(2, 4)),
    );
    icons::paint(ui.painter(), Rect::from_center_size(pos2(sr.right() - 18.0, sr.center().y), Vec2::splat(18.0)), Icon::Search, pal.muted);
    ui.data_mut(|d| d.insert_temp(q_id, query.clone()));
    let q = query.trim().to_lowercase();

    let mut list: Vec<&Relationship> = c
        .relationships
        .iter()
        .filter(|r| q.is_empty() || c.display_name(&r.user, None).to_lowercase().contains(&q) || r.user.username.to_lowercase().contains(&q))
        .filter(|r| match c.friends_tab {
            FriendsTab::Online => r.kind == 1 && c.presence(&r.user.id).status != "offline",
            FriendsTab::All => r.kind == 1,
            FriendsTab::Pending => r.kind == 3 || r.kind == 4,
            FriendsTab::Blocked => r.kind == 2,
            FriendsTab::Add => false,
        })
        .collect();
    if c.friends_tab == FriendsTab::Pending && c.on("SortFriendRequests") {
        list.sort_by(|a, b| b.since.cmp(&a.since));
    } else {
        list.sort_by_key(|r| c.display_name(&r.user, None).to_lowercase());
    }
    ui.add_space(20.0);
    let label = match c.friends_tab {
        FriendsTab::Online => "Online",
        FriendsTab::All => "All friends",
        FriendsTab::Pending => "Pending",
        FriendsTab::Blocked => "Blocked",
        FriendsTab::Add => "",
    };
    ui.label(RichText::new(format!("{} — {}", label.to_uppercase(), list.len())).font(fm(12.0)).color(pal.secondary));
    ui.add_space(8.0);
    if list.is_empty() {
        ui.add_space(80.0);
        ui.vertical_centered(|ui| {
            let msg = match c.friends_tab {
                FriendsTab::Online => "No one's around to play with right now.",
                FriendsTab::Pending => "There are no pending friend requests.",
                FriendsTab::Blocked => "You haven't blocked anyone.",
                _ => "No friends here yet.",
            };
            ui.label(RichText::new(msg).color(pal.muted));
        });
        return;
    }
    egui::ScrollArea::vertical().id_salt("friends").auto_shrink(false).show(&mut ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for r in list {
            friend_row(ui, c, r, acts);
        }
    });
}

fn friend_row(ui: &mut Ui, c: &Client, rel: &Relationship, acts: &mut Vec<Action>) {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
    let resp = ui.interact(row, Id::new(("friend", &rel.user.id)), Sense::click());
    hline(ui.painter(), row.left(), row.right(), row.top());
    if resp.hovered() {
        ui.painter().rect_filled(row.shrink2(vec2(-10.0, 1.0)), 8.0, pal.hover);
    }
    let u = &rel.user;
    let pr = c.presence(&u.id);
    let ar = Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), Vec2::splat(32.0));
    let ring = if resp.hovered() { pal.hover } else { pal.chat };
    let st = if rel.kind == 1 { Some((pr.status.as_str(), pr.mobile && !pr.desktop)) } else { None };
    avatar(ui, ar, &u.avatar_url_sized(64, c.on("AlwaysAnimate")), u.display_name(), st, ring, c.on("ColorSighted"));
    let tx = row.left() + 44.0;
    let nw = text_fit(ui.painter(), pos2(tx, row.center().y - 9.0), Align2::LEFT_CENTER, &c.display_name(u, None), fh(16.0), pal.header, 300.0);
    if resp.hovered() {
        text_fit(ui.painter(), pos2(tx + nw + 6.0, row.center().y - 9.0), Align2::LEFT_CENTER, &u.username, f(14.0), pal.secondary, 200.0);
    }
    let sub = match rel.kind {
        1 => pr.activity.clone().unwrap_or_else(|| status_label(&pr.status).to_owned()),
        2 => "Blocked".to_owned(),
        3 => {
            let when = if c.on("SortFriendRequests") {
                rel.since.as_deref().map(|s| format!(" · {}", long_date(s))).unwrap_or_default()
            } else {
                String::new()
            };
            format!("Incoming Friend Request{when}")
        }
        _ => "Outgoing Friend Request".to_owned(),
    };
    text_fit(ui.painter(), pos2(tx, row.center().y + 10.0), Align2::LEFT_CENTER, &sub, f(13.0), pal.secondary, 400.0);

    // Round action buttons
    let mut bx = row.right() - 26.0;
    let more_anchor = pos2(row.right() - 200.0, row.top());
    let mut round = |ui: &mut Ui, icon: Icon, tip: &str, hover_col: Color32| -> bool {
        let r = Rect::from_center_size(pos2(bx, row.center().y), Vec2::splat(36.0));
        bx -= 46.0;
        let br = ui.interact(r, Id::new(("fbtn", &u.id, tip)), Sense::click()).on_hover_text(tip);
        ui.painter().circle_filled(r.center(), 18.0, if resp.hovered() || br.hovered() { pal.rail } else { pal.sidebar });
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(20.0)), icon, if br.hovered() { hover_col } else { pal.secondary });
        br.clicked()
    };
    match rel.kind {
        1 => {
            if round(ui, Icon::Dots, "More", pal.header) {
                acts.push(Action::OpenProfile { user_id: u.id.clone(), guild_id: None, anchor: more_anchor });
            }
            if round(ui, Icon::Inbox, "Message", pal.header) {
                acts.push(Action::OpenDmWith(u.id.clone()));
            }
        }
        3 => {
            if round(ui, Icon::Close, "Ignore", pal.red) {
                acts.push(Action::Relationship { user_id: u.id.clone(), accept: false });
            }
            if round(ui, Icon::Check, "Accept", pal.green) {
                acts.push(Action::Relationship { user_id: u.id.clone(), accept: true });
            }
        }
        4 => {
            if round(ui, Icon::Close, "Cancel", pal.red) {
                acts.push(Action::Relationship { user_id: u.id.clone(), accept: false });
            }
        }
        _ => {
            if round(ui, Icon::Close, "Unblock", pal.red) {
                acts.push(Action::Relationship { user_id: u.id.clone(), accept: false });
            }
        }
    }
    if resp.clicked() && rel.kind == 1 {
        acts.push(Action::OpenDmWith(u.id.clone()));
    }
    resp.context_menu(|ui| super::popups::user_menu(ui, c, u, None, acts));
}

fn add_friend(ui: &mut Ui, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    ui.add_space(20.0);
    ui.label(RichText::new("ADD FRIEND").font(fh(16.0)).color(pal.header));
    ui.add_space(8.0);
    ui.label(RichText::new("Adding by username needs a captcha on Discord, which Ferrocord can't show. Share a friend invite link instead — anyone who opens it becomes your friend.").color(pal.secondary));
    ui.add_space(16.0);
    if !c.on("FriendInvites") {
        ui.label(RichText::new("Turn on the FriendInvites plugin to create invite links.").color(pal.muted));
        if button(ui, "Open Plugins", pal.accent, 120.0).clicked() {
            acts.push(Action::OpenSettings(SettingsPage::Plugins));
        }
        return;
    }
    if button(ui, "Create Friend Invite", pal.accent, 180.0).clicked() {
        acts.push(Action::Cmd(Command::CreateFriendInvite));
    }
    ui.add_space(16.0);
    match &c.friend_invites {
        None => {
            ui.label(RichText::new("Loading your invites…").color(pal.muted));
        }
        Some(list) if list.is_empty() => {
            ui.label(RichText::new("You have no active friend invites.").color(pal.muted));
        }
        Some(list) => {
            for (code, expires, uses) in list {
                ui.horizontal(|ui| {
                    let link = format!("https://discord.gg/{code}");
                    ui.label(RichText::new(&link).font(egui::FontId::monospace(14.0)).color(pal.header));
                    ui.label(RichText::new(format!("· used {uses}× · expires {}", if expires.is_empty() { "never".to_owned() } else { long_date(expires) })).color(pal.muted));
                    if ui.link("Copy").clicked() {
                        acts.push(Action::Copy(link, "invite link"));
                    }
                });
            }
        }
    }
}

fn active_now(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    ui.painter().line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0, if pal.panels { pal.border } else { pal.divider }));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(16.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.add_space(8.0);
    ui.label(RichText::new("Active Now").font(fh(20.0)).color(pal.header));
    ui.add_space(16.0);
    let active: Vec<&Relationship> = c
        .relationships
        .iter()
        .filter(|r| r.kind == 1 && c.presence(&r.user.id).activity.is_some() && c.presence(&r.user.id).status != "offline")
        .take(12)
        .collect();
    if active.is_empty() {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("It's quiet for now...").font(fh(16.0)).color(pal.header));
            ui.add_space(4.0);
            ui.label(RichText::new("When a friend starts an activity—like playing a game—we'll show it here!").font(f(14.0)).color(pal.secondary));
        });
        return;
    }
    for r in active {
        let pr = c.presence(&r.user.id);
        let resp = egui::Frame::new().fill(pal.sidebar).corner_radius(8).inner_margin(egui::Margin::same(14)).show(&mut ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (ar, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                avatar(ui, ar, &r.user.avatar_url(), r.user.display_name(), Some((&pr.status, false)), pal.sidebar, c.on("ColorSighted"));
                ui.vertical(|ui| {
                    ui.label(RichText::new(c.display_name(&r.user, None)).font(fh(15.0)).color(pal.header));
                    ui.label(RichText::new(pr.activity.clone().unwrap_or_default()).font(f(13.0)).color(pal.secondary));
                });
            });
        });
        if resp.response.interact(Sense::click()).clicked() {
            acts.push(Action::OpenProfile { user_id: r.user.id.clone(), guild_id: None, anchor: resp.response.rect.left_top() });
        }
        ui.add_space(8.0);
    }
}

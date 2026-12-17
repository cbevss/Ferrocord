//! Left side of the window: server rail, channel / DM sidebar and account panel.

use super::chat::channel_icon;
use super::client::{Action, Client, FriendsTab, Modal, SettingsPage};
use super::icons::{self, Icon};
use super::net::Do;
use super::widgets::*;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Order, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use std::time::Duration;

pub const RAIL_W: f32 = 72.0;
/// How wide the server list and channel list can be together, like Discord's.
pub const SIDE_MIN: f32 = 264.0;
pub const SIDE_MAX: f32 = 432.0;
pub const SIDE_DEFAULT: f32 = 375.0;
/// Server icons.
const TILE: f32 = 40.0;
pub const PANEL_H: f32 = 56.0;

/// Account panel height, taller while in voice.
pub fn panel_h(c: &Client) -> f32 {
    PANEL_H + if c.voice.is_some() { super::voice_ui::VOICE_H } else { 0.0 }
}

/// Width of the channel list next to the server list.
pub fn sidebar_w(c: &Client) -> f32 {
    c.settings.sidebar_width.clamp(SIDE_MIN, SIDE_MAX) - RAIL_W
}

/// Drag handle on the edge between the channel list and the chat.
/// Double-click puts it back to Discord's default width.
pub fn resize_handle(ui: &mut Ui, side: Rect, c: &Client, acts: &mut Vec<Action>) {
    let r = Rect::from_min_max(pos2(side.right() - 3.0, side.top()), pos2(side.right() + 3.0, side.bottom()));
    let resp = ui.interact(r, Id::new("side-resize"), Sense::click_and_drag());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        ui.painter().line_segment([side.right_top(), side.right_bottom()], Stroke::new(2.0, p().accent));
    }
    if resp.double_clicked() {
        acts.push(Action::SidebarWidth(SIDE_DEFAULT));
    } else if resp.dragged() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let w = (pt.x - (side.left() - RAIL_W)).clamp(SIDE_MIN, SIDE_MAX).round();
            if w != c.settings.sidebar_width {
                acts.push(Action::SidebarWidth(w));
            }
        }
    }
}

/// Tooltip bubble to the right of a rail item, like Discord's.
fn rail_tooltip(ui: &Ui, anchor: Rect, text: &str, sub: Option<&str>) {
    let pal = p();
    let layer = egui::LayerId::new(Order::Tooltip, Id::new("rail-tip"));
    let painter = ui.ctx().layer_painter(layer);
    let w = text_width(ui.ctx(), text, fh(16.0)).min(260.0) + 24.0;
    let h = if sub.is_some() { 52.0 } else { 36.0 };
    let r = Rect::from_min_size(pos2(anchor.right() + 14.0, anchor.center().y - h / 2.0), vec2(w.max(60.0), h));
    painter.rect_filled(r.translate(vec2(0.0, 2.0)), 8.0, Color32::from_black_alpha(60));
    painter.rect_filled(r, 8.0, pal.floating);
    let tri = vec![pos2(r.left() - 5.0, r.center().y), pos2(r.left(), r.center().y - 5.0), pos2(r.left(), r.center().y + 5.0)];
    painter.add(egui::Shape::convex_polygon(tri, pal.floating, Stroke::NONE));
    let ty = if sub.is_some() { r.top() + 18.0 } else { r.center().y };
    text_fit(&painter, pos2(r.left() + 12.0, ty), Align2::LEFT_CENTER, text, fh(16.0), pal.header, 260.0);
    if let Some(s) = sub {
        text_fit(&painter, pos2(r.left() + 12.0, r.top() + 38.0), Align2::LEFT_CENTER, s, f(12.0), pal.secondary, 260.0);
    }
}

struct RailItem<'a> {
    id: Id,
    selected: bool,
    unread: bool,
    mentions: u32,
    tip: &'a str,
    tip_sub: Option<String>,
}

/// One server-list button: a 40px rounded tile every 48px.
fn rail_slot(ui: &mut Ui, item: &RailItem, paint: impl FnOnce(&Ui, Rect, f32, bool)) -> egui::Response {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(RAIL_W, TILE + 8.0), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::splat(TILE));
    let resp = ui.interact(rect, item.id, Sense::click());
    let hovered = resp.hovered();
    paint(ui, rect, 12.0, hovered || item.selected);
    // Pill
    let target = if item.selected { 40.0 } else if hovered { 20.0 } else if item.unread { 8.0 } else { 0.0 };
    let h = ui.ctx().animate_value_with_time(item.id.with("pill"), target, 0.12);
    rail_pill(ui.painter(), row.left(), rect.center().y, h);
    if item.mentions > 0 {
        badge(ui.painter(), rect.right_bottom() - vec2(4.0, 4.0), item.mentions, Some(pal.rail));
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        rail_tooltip(ui, rect, item.tip, item.tip_sub.as_deref());
    }
    resp
}

pub fn rail(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    ui.painter().rect_filled(rect, 0.0, pal.rail);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Center)));
    ui.set_clip_rect(rect);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("rail")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink(false)
        .show(&mut ui, |ui| {
            ui.set_width(RAIL_W);
            ui.add_space(4.0);
            // Home
            let home_selected = c.selected_guild.is_none() && c.settings_open.is_none();
            let pending = c.relationships.iter().filter(|r| r.kind == 3).count() as u32;
            let pending_badge = if c.on("NoPendingCount") { 0 } else { pending };
            let item = RailItem { id: Id::new("rail-home"), selected: home_selected, unread: false, mentions: pending_badge, tip: "Direct Messages", tip_sub: None };
            let resp = rail_slot(ui, &item, |ui, r, radius, active| {
                let bg = if active { pal.accent } else { pal.tile() };
                let fg = if active { Color32::WHITE } else { pal.header };
                icons::logo_tile(ui.painter(), r, radius, bg, fg);
            });
            if resp.clicked() {
                acts.push(Action::SelectGuild(None));
            }

            // Unread DMs show up under Home.
            for dm in c.dms.iter().filter(|d| c.mentions(&d.id) > 0).take(8) {
                let title = c.dm_title(dm);
                let item = RailItem {
                    id: Id::new(("rail-dm", &dm.id)),
                    selected: false,
                    unread: true,
                    mentions: c.mentions(&dm.id),
                    tip: &title,
                    tip_sub: None,
                };
                let resp = rail_slot(ui, &item, |ui, r, radius, _| {
                    let url = if dm.kind == CH_DM { dm.recipients.first().map(|u| u.avatar_url_sized(96, false)) } else { dm.group_icon_url() };
                    paint_image(ui, r, radius, url.as_deref(), &title, pal.accent);
                });
                if resp.clicked() {
                    acts.push(Action::SelectGuild(None));
                    acts.push(Action::SelectChannel(dm.id.clone()));
                }
            }

            if c.on("ReadAllNotificationsButton") {
                let (r, resp) = ui.allocate_exact_size(vec2(RAIL_W, 26.0), Sense::click());
                let b = Rect::from_center_size(r.center(), vec2(TILE, 20.0));
                ui.painter().rect_filled(b, 4.0, if resp.hovered() { pal.accent } else { pal.sidebar });
                ui.painter().text(b.center(), Align2::CENTER_CENTER, "Read All", fm(10.0), if resp.hovered() { Color32::WHITE } else { pal.text });
                if resp.on_hover_text("Mark everything as read").clicked() {
                    acts.push(Action::MarkAllRead);
                }
            }

            if c.on("ServerListIndicators") {
                let online = c
                    .relationships
                    .iter()
                    .filter(|r| r.kind == 1 && c.presence(&r.user.id).status != "offline")
                    .count();
                ui.add_space(4.0);
                ui.label(RichText::new(format!("{online} online")).font(fm(10.0)).color(pal.green));
                ui.label(RichText::new(format!("{} servers", c.guilds.len())).font(fm(10.0)).color(pal.muted));
            }

            // Separator
            let (sep, _) = ui.allocate_exact_size(vec2(RAIL_W, 9.0), Sense::hover());
            ui.painter().rect_filled(Rect::from_center_size(sep.center(), vec2(32.0, 1.0)), 0.0, pal.border);

            // Servers, in folder order. Servers not in any folder come first.
            let mut placed: std::collections::HashSet<&str> = std::collections::HashSet::new();
            for f_ in &c.folders {
                for g in &f_.guild_ids {
                    placed.insert(g.as_str());
                }
            }
            for g in c.guilds.iter().filter(|g| !placed.contains(g.id.as_str())) {
                guild_item(ui, c, g, acts);
            }
            for folder in &c.folders {
                let guilds: Vec<&Guild> = folder.guild_ids.iter().filter_map(|id| c.guild(id)).collect();
                if guilds.is_empty() {
                    continue;
                }
                match &folder.id {
                    None => {
                        for g in guilds {
                            guild_item(ui, c, g, acts);
                        }
                    }
                    Some(fid) => folder_item(ui, c, fid, folder, &guilds, acts),
                }
            }

            // Add a server
            let item = RailItem { id: Id::new("rail-add"), selected: false, unread: false, mentions: 0, tip: "Add a Server", tip_sub: None };
            let resp = rail_slot(ui, &item, |ui, r, radius, active| {
                ui.painter().rect_filled(r, radius, if active { pal.green } else { pal.tile() });
                icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(20.0)), Icon::PlusCircle, if active { Color32::WHITE } else { pal.secondary });
                icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(12.0)), Icon::Plus, if active { pal.green } else { pal.tile() });
            });
            if resp.clicked() {
                acts.push(Action::OpenModal(Modal::AddServer(Default::default())));
            }
            let item = RailItem { id: Id::new("rail-discover"), selected: false, unread: false, mentions: 0, tip: "Discover", tip_sub: None };
            let resp = rail_slot(ui, &item, |ui, r, radius, active| {
                ui.painter().rect_filled(r, radius, if active { pal.green } else { pal.tile() });
                icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(20.0)), Icon::Compass, if active { Color32::WHITE } else { pal.secondary });
            });
            if resp.clicked() {
                acts.push(Action::OpenUrl("https://discord.com/servers".into()));
            }
            ui.add_space(if pal.panels { 12.0 } else { panel_h(c) + 16.0 });
        });
}

fn guild_item(ui: &mut Ui, c: &Client, g: &Guild, acts: &mut Vec<Action>) {
    let pal = p();
    let (unread, mentions) = c.guild_unread(g);
    let muted = c.guild_muted(&g.id);
    let show_unread = unread && (!muted || c.on("MutedServersActivityBadge"));
    let selected = c.selected_guild.as_deref() == Some(&g.id) && c.settings_open.is_none();
    let sub = if c.on("MemberCount") { g.member_count.map(|n| format!("{n} members")) } else { None };
    let item = RailItem { id: Id::new(("rail-g", &g.id)), selected, unread: show_unread, mentions, tip: &g.name, tip_sub: sub };
    let animate = c.on("AlwaysAnimate");
    let resp = rail_slot(ui, &item, |ui, r, radius, active| {
        let url = g.icon_url_sized(96, animate || active);
        let tile = if active && url.is_none() { pal.accent } else { pal.tile() };
        paint_image(ui, r, radius, url.as_deref(), &g.initials(), tile);
    });
    if resp.clicked() {
        acts.push(Action::SelectGuild(Some(g.id.clone())));
    }
    resp.context_menu(|ui| super::popups::guild_menu(ui, c, g, acts));
}

fn folder_item(ui: &mut Ui, c: &Client, fid: &str, folder: &GuildFolder, guilds: &[&Guild], acts: &mut Vec<Action>) {
    let pal = p();
    let open = c.open_folders.contains(fid);
    let color = folder.color.filter(|c| *c != 0).map(rgb).unwrap_or(pal.accent);
    let name = folder.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| {
        guilds.iter().take(3).map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ")
    });
    let mut unread = false;
    let mut mentions = 0;
    for g in guilds {
        let (u, m) = c.guild_unread(g);
        unread |= u && !c.guild_muted(&g.id);
        mentions += m;
    }
    let start_y = ui.cursor().top();
    let item = RailItem {
        id: Id::new(("rail-f", fid)),
        selected: false,
        unread: unread && !open,
        mentions: if open { 0 } else { mentions },
        tip: &name,
        tip_sub: None,
    };
    let plain = c.on("PlainFolderIcon");
    let resp = rail_slot(ui, &item, |ui, r, radius, _| {
        if open || plain {
            ui.painter().rect_filled(r, radius, if open { pal.tile() } else { color.gamma_multiply(0.4) });
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(20.0)), Icon::Folder, color);
        } else {
            ui.painter().rect_filled(r, radius, color.gamma_multiply(0.4));
            for (i, g) in guilds.iter().take(4).enumerate() {
                let (col, row) = ((i % 2) as f32, (i / 2) as f32);
                let mr = Rect::from_min_size(r.min + vec2(4.0 + col * 17.0, 4.0 + row * 17.0), Vec2::splat(15.0));
                paint_image(ui, mr, 4.0, g.icon_url_sized(32, false).as_deref(), &g.initials(), pal.tile());
            }
        }
    });
    if resp.clicked() {
        acts.push(Action::ToggleFolder(fid.to_owned()));
    }
    if open {
        for g in guilds {
            guild_item(ui, c, g, acts);
        }
        let end_y = ui.cursor().top();
        let bg = Rect::from_min_max(pos2(16.0 + ui.min_rect().left(), start_y + 4.0), pos2(ui.min_rect().left() + 56.0, end_y - 4.0));
        ui.painter().rect_filled(bg, 12.0, color.gamma_multiply(0.12));
    }
}

// ---------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------

pub fn sidebar(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>, dm_filter: &mut String) {
    let pal = p();
    ui.painter().rect_filled(rect, egui::CornerRadius { nw: 12, ..Default::default() }, pal.sidebar);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    ui.set_clip_rect(rect);
    match c.current_guild() {
        Some(g) => guild_sidebar(&mut ui, rect, c, g, acts),
        None => dm_sidebar(&mut ui, rect, c, acts, dm_filter),
    }
}

fn guild_sidebar(ui: &mut Ui, rect: Rect, c: &Client, g: &Guild, acts: &mut Vec<Action>) {
    let pal = p();
    // Header (with banner if the server has one)
    let banner = g.banner.as_ref().map(|b| format!("{CDN}/banners/{}/{b}.png?size=480", g.id));
    let header_h = if banner.is_some() { 138.0 } else { super::chat::HEADER_H };
    let (hr, hresp) = ui.allocate_exact_size(vec2(rect.width(), header_h), Sense::click());
    if let Some(url) = &banner {
        egui::Image::new(url.as_str()).corner_radius(egui::CornerRadius { nw: 12, ..Default::default() }).paint_at(ui, hr);
        // Fade so the name stays readable
        ui.painter().rect_filled(Rect::from_min_size(hr.min, vec2(hr.width(), 48.0)), egui::CornerRadius { nw: 12, ..Default::default() }, Color32::from_black_alpha(90));
    } else {
        ui.painter().line_segment([pos2(hr.left(), hr.bottom()), pos2(hr.right(), hr.bottom())], Stroke::new(1.0, pal.border));
        if hresp.hovered() {
            ui.painter().rect_filled(hr, egui::CornerRadius { nw: 12, ..Default::default() }, pal.hover.gamma_multiply(0.6));
        }
    }
    let name_col = if banner.is_some() { Color32::WHITE } else { pal.header };
    text_fit(ui.painter(), pos2(hr.left() + 16.0, hr.top() + 24.0), Align2::LEFT_CENTER, &g.name, fh(16.0), name_col, rect.width() - 84.0);
    let nw = text_width(ui.ctx(), &g.name, fh(16.0)).min(rect.width() - 84.0);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(hr.left() + 16.0 + nw + 12.0, hr.top() + 24.0), Vec2::splat(16.0)), Icon::ChevronDown, name_col);
    // Invite button
    let ir = Rect::from_center_size(pos2(hr.right() - 24.0, hr.top() + 24.0), Vec2::splat(32.0));
    let iresp = ui.interact(ir, Id::new("guild-invite"), Sense::click()).on_hover_text("Invite to Server");
    if iresp.hovered() {
        ui.painter().rect_filled(ir, 8.0, pal.hover);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    icons::paint(ui.painter(), Rect::from_center_size(ir.center(), Vec2::splat(18.0)), Icon::PersonPlus, if iresp.hovered() { pal.header } else { name_col.gamma_multiply(0.75) });
    if iresp.clicked() {
        acts.push(Action::OpenInvite(g.id.clone(), None));
    }
    // Demo screenshots can ask for a menu to start open.
    if c.demo && ui.data(|d| d.get_temp::<&'static str>(egui::Id::new("demo-open")) == Some("guild-menu")) {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&hresp));
    }
    egui::Popup::menu(&hresp).show(|ui| super::popups::guild_menu(ui, c, g, acts));

    let typing_on = c.on("TypingIndicator");
    egui::ScrollArea::vertical()
        .id_salt(("chans", &g.id))
        .auto_shrink(false)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(8.0);
            {
                // Events, above the channels.
                let (row, _) = ui.allocate_exact_size(vec2(rect.width(), 34.0), Sense::hover());
                let r = Rect::from_min_max(pos2(row.left() + 8.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
                let resp = ui.interact(r, Id::new(("events-row", &g.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(r, 8.0, pal.hover);
                }
                let col = if resp.hovered() { pal.text } else { pal.channel };
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), Vec2::splat(20.0)), Icon::Calendar, col);
                ui.painter().text(pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, "Events", fm(16.0), col);
                if resp.clicked() {
                    acts.push(Action::Do(Do::Events(g.id.clone())));
                }
            }
            for (cat, chans) in c.sidebar_order(g) {
                let collapsed = cat.as_ref().is_some_and(|ct| c.collapsed.contains(&ct.id));
                if let Some(cat) = &cat {
                    ui.add_space(16.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(rect.width(), 24.0), Sense::click());
                    let col = if resp.hovered() { pal.text } else { pal.channel };
                    let chev = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
                    let nw = text_fit(ui.painter(), pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, &cat.name, fm(14.0), col, rect.width() - 48.0);
                    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 16.0 + nw + 10.0, r.center().y), Vec2::splat(12.0)), chev, col);
                    if resp.clicked() {
                        acts.push(Action::ToggleCategory(cat.id.clone()));
                    }
                }
                for (ch, visible) in chans {
                    let selected = c.selected_channel.as_deref() == Some(&ch.id);
                    let unread = visible && ch.is_text_like() && c.is_unread(&ch) && !c.channel_muted(&ch.id);
                    let mentions = if visible { c.mentions(&ch.id) } else { 0 };
                    if collapsed && !selected && !unread && mentions == 0 {
                        continue;
                    }
                    let typing = typing_on && c.typing.get(&ch.id).is_some_and(|l| l.iter().any(|(id, _, _)| id != c.me_id()));
                    channel_row(ui, c, &ch, visible, selected, unread, mentions, typing, rect.width(), acts);
                    if visible && !collapsed {
                        thread_rows(ui, c, g, &ch, rect.width(), acts);
                    }
                }
            }
            ui.add_space(if p().panels { 12.0 } else { panel_h(c) + 24.0 });
        });
}

/// Threads you're in, listed under their channel on a little branch line.
fn thread_rows(ui: &mut Ui, c: &Client, g: &Guild, ch: &Channel, width: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let list = c.sidebar_threads(g, &ch.id);
    let n = list.len();
    for (i, t) in list.into_iter().enumerate() {
        let (row, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
        let r = Rect::from_min_max(pos2(row.left() + 40.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
        let resp = ui.interact(r, Id::new(("thread", &t.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        // The branch: down the side, with a rounded turn into each row.
        let (x, cy) = (row.left() + 25.0, row.center().y);
        let line = Stroke::new(2.0, tint(0.2));
        let turn = vec![pos2(x, row.top() - 1.0), pos2(x, cy - 8.0), pos2(x + 0.6, cy - 4.9), pos2(x + 2.3, cy - 2.3), pos2(x + 4.9, cy - 0.6), pos2(x + 8.0, cy), pos2(x + 11.0, cy)];
        ui.painter().add(egui::Shape::line(turn, line));
        if i + 1 < n {
            ui.painter().line_segment([pos2(x, cy - 8.0), pos2(x, row.bottom() + 1.0)], line);
        }
        let selected = c.selected_channel.as_deref() == Some(t.id.as_str()) || c.side_thread() == Some(t.id.as_str());
        let unread = c.is_unread(t) && c.notify_level(t) != 2;
        let mentions = c.mentions(&t.id);
        if selected {
            ui.painter().rect_filled(r, 8.0, pal.selected);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 8.0, pal.hover);
        }
        if unread && !selected {
            rail_pill(ui.painter(), row.left(), cy, 8.0);
        }
        let col = if selected || unread { pal.header } else if resp.hovered() { pal.text } else { pal.channel };
        let mut room = r.width() - 20.0;
        if mentions > 0 {
            room -= 24.0;
            badge(ui.painter(), pos2(r.right() - 16.0, cy), mentions, None);
        }
        text_fit(ui.painter(), pos2(r.left() + 10.0, cy), Align2::LEFT_CENTER, &t.name, fm(16.0), col, room);
        if resp.clicked() {
            acts.push(Action::Do(Do::OpenThread { id: t.id.clone(), beside: false }));
        }
        resp.context_menu(|ui| super::popups::channel_menu(ui, c, t, acts));
    }
}

#[allow(clippy::too_many_arguments)]
fn channel_row(ui: &mut Ui, c: &Client, ch: &Channel, visible: bool, selected: bool, unread: bool, mentions: u32, typing: bool, width: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    let r = Rect::from_min_max(pos2(row.left() + 8.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
    let resp = ui.interact(r, Id::new(("ch", &ch.id)), Sense::click());
    let muted = c.channel_muted(&ch.id);
    if selected {
        ui.painter().rect_filled(r, 8.0, pal.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, 8.0, pal.hover);
    }
    if unread && !selected {
        rail_pill(ui.painter(), row.left(), r.center().y, 8.0);
    }
    let col = if selected {
        pal.header
    } else if unread {
        pal.header
    } else if resp.hovered() {
        pal.text
    } else if muted || !visible {
        pal.channel.gamma_multiply(0.55)
    } else {
        pal.channel
    };
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), Vec2::splat(20.0)), channel_icon(ch, visible), col);
    let mut room = r.width() - 40.0;
    if mentions > 0 {
        room -= 24.0;
        badge(ui.painter(), pos2(r.right() - 16.0, r.center().y), mentions, None);
    }
    if typing {
        room -= 24.0;
        let t = ui.input(|i| i.time);
        let base = pos2(r.right() - if mentions > 0 { 50.0 } else { 26.0 }, r.center().y);
        let animate = !c.on("NoTypingAnimation");
        for i in 0..3 {
            let ph = if animate { ((t * 4.0 - i as f64 * 0.6).sin() * 0.5 + 0.5) as f32 } else { 1.0 };
            ui.painter().circle_filled(base + vec2(i as f32 * 6.0, 0.0), 2.2, pal.header.gamma_multiply(0.35 + 0.65 * ph));
        }
        if animate {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }
    }
    text_fit(ui.painter(), pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, &ch.name, fm(16.0), col, room);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        if !visible {
            acts.push(Action::Toast("You don't have access to this channel — it's only listed because ShowHiddenChannels is on.".into()));
        } else if ch.is_voice() {
            if !c.on("VoiceChatDoubleClick") {
                acts.push(Action::JoinVoice(ch.id.clone()));
            }
        } else {
            acts.push(Action::SelectChannel(ch.id.clone()));
        }
    }
    if ch.is_voice() && visible && c.on("VoiceChatDoubleClick") && resp.double_clicked() {
        acts.push(Action::JoinVoice(ch.id.clone()));
    }
    resp.context_menu(|ui| super::popups::channel_menu(ui, c, ch, acts));
    if ch.is_voice() {
        super::voice_ui::participants(ui, c, &ch.id, width, acts);
    }
}

fn dm_sidebar(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>, filter: &mut String) {
    let pal = p();
    // Search box
    let (hr, _) = ui.allocate_exact_size(vec2(rect.width(), super::chat::HEADER_H), Sense::hover());
    ui.painter().line_segment([hr.left_bottom(), hr.right_bottom()], Stroke::new(1.0, pal.border));
    let sr = Rect::from_center_size(hr.center(), vec2(rect.width() - 16.0, 32.0));
    ui.painter().rect_filled(sr, 8.0, if pal.rail == pal.sidebar { pal.floating } else { pal.rail });
    let filter_empty = filter.is_empty();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink2(vec2(6.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.add(
        egui::TextEdit::singleline(filter)
            .hint_text(RichText::new("Find or start a conversation").color(pal.secondary).font(fm(14.0)))
            .horizontal_align(if filter_empty { egui::Align::Center } else { egui::Align::Min })
            .frame(egui::Frame::NONE)
            .font(f(14.0))
            .desired_width(sr.width() - 12.0)
            .margin(egui::Margin::symmetric(2, 4)),
    );

    let friends_page = c.selected_channel.is_none();
    egui::ScrollArea::vertical().id_salt("dms").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add_space(8.0);
        // Friends nav item
        let (row, _) = ui.allocate_exact_size(vec2(rect.width(), 44.0), Sense::hover());
        let r = Rect::from_min_max(pos2(row.left() + 8.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
        let resp = ui.interact(r, Id::new("nav-friends"), Sense::click());
        if friends_page {
            ui.painter().rect_filled(r, 8.0, pal.selected);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 8.0, pal.hover);
        }
        let col = if friends_page || resp.hovered() { pal.header } else { pal.channel };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 22.0, r.center().y), Vec2::splat(20.0)), Icon::People, col);
        ui.painter().text(pos2(r.left() + 48.0, r.center().y), Align2::LEFT_CENTER, "Friends", fm(16.0), col);
        let pending = c.relationships.iter().filter(|r| r.kind == 3).count() as u32;
        if pending > 0 && !c.on("NoPendingCount") {
            badge(ui.painter(), pos2(r.right() - 16.0, r.center().y), pending, None);
        }
        if resp.clicked() {
            acts.push(Action::FriendsTab(FriendsTab::Online));
        }

        let q = filter.trim().to_lowercase();
        let matches = |d: &&Channel| q.is_empty() || c.dm_title(d).to_lowercase().contains(&q);
        let pinned: Vec<&Channel> = if c.on("PinDMs") {
            c.settings.pinned_dms.iter().filter_map(|id| c.dms.iter().find(|d| &d.id == id)).filter(matches).collect()
        } else {
            Vec::new()
        };
        if !pinned.is_empty() {
            dm_section(ui, "Pinned");
            for d in &pinned {
                dm_row(ui, c, d, rect.width(), true, acts);
            }
        }
        dm_section(ui, "Direct Messages");
        let mut list: Vec<&Channel> = c.dms.iter().filter(|d| !pinned.iter().any(|p_| p_.id == d.id)).filter(matches).collect();
        list.sort_by_key(|d| std::cmp::Reverse(d.last_message().max(snowflake(&d.id))));
        for d in list {
            dm_row(ui, c, d, rect.width(), false, acts);
        }
        ui.add_space(if p().panels { 12.0 } else { panel_h(c) + 24.0 });
    });
}

fn dm_section(ui: &mut Ui, label: &str) {
    let pal = p();
    ui.add_space(16.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().text(pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, label, fm(14.0), pal.channel);
    ui.add_space(2.0);
}

fn dm_row(ui: &mut Ui, c: &Client, d: &Channel, width: f32, pinned: bool, acts: &mut Vec<Action>) {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover());
    let r = Rect::from_min_max(pos2(row.left() + 8.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
    let resp = ui.interact(r, Id::new(("dm", &d.id)), Sense::click());
    let selected = c.selected_channel.as_deref() == Some(&d.id);
    let unread = c.mentions(&d.id) > 0 || c.is_unread(d);
    if selected {
        ui.painter().rect_filled(r, 8.0, pal.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, 8.0, pal.hover);
    }
    let title = c.dm_title(d);
    let ar = Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), Vec2::splat(32.0));
    let ring = if selected { pal.selected } else if resp.hovered() { pal.hover } else { pal.sidebar };
    let mut sub: Option<String> = None;
    if d.kind == CH_DM {
        if let Some(u) = d.recipients.first() {
            let pr = c.presence(&u.id);
            avatar(ui, ar, &u.avatar_url_sized(64, c.on("AlwaysAnimate")), u.display_name(), Some((&pr.status, pr.mobile && !pr.desktop)), ring, c.on("ColorSighted"));
            sub = pr.activity.clone();
        }
    } else {
        paint_image(ui, ar, 16.0, d.group_icon_url().as_deref(), &title, pal.accent);
        sub = Some(format!("{} Members", d.recipients.len() + 1));
    }
    let col = if selected || unread || resp.hovered() { pal.header } else { pal.channel };
    let room = r.width() - 52.0 - if resp.hovered() { 22.0 } else { 0.0 };
    match &sub {
        Some(s) => {
            text_fit(ui.painter(), pos2(r.left() + 48.0, r.center().y - 8.0), Align2::LEFT_CENTER, &title, fm(16.0), col, room);
            text_fit(ui.painter(), pos2(r.left() + 48.0, r.center().y + 10.0), Align2::LEFT_CENTER, s, f(12.0), pal.muted, room);
        }
        None => {
            text_fit(ui.painter(), pos2(r.left() + 48.0, r.center().y), Align2::LEFT_CENTER, &title, fm(16.0), col, room);
        }
    }
    let mentions = c.mentions(&d.id);
    if mentions > 0 && !resp.hovered() {
        badge(ui.painter(), pos2(r.right() - 16.0, r.center().y), mentions, None);
    }
    let mut close_clicked = false;
    if resp.hovered() {
        let cr = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), Vec2::splat(16.0));
        let hov = ui.rect_contains_pointer(cr);
        icons::paint(ui.painter(), cr, Icon::Close, if hov { pal.header } else { pal.muted });
        if hov && ui.input(|i| i.pointer.primary_clicked()) {
            close_clicked = true;
        }
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if close_clicked {
        acts.push(Action::CloseDm(d.id.clone()));
    } else if resp.clicked() {
        acts.push(Action::SelectChannel(d.id.clone()));
    }
    resp.context_menu(|ui| {
        if c.on("PinDMs") {
            let label = if pinned { "Unpin DM" } else { "Pin DM" };
            if super::popups::menu_item(ui, label, Some(Icon::Pin), false) {
                acts.push(Action::PinDm(d.id.clone(), !pinned));
                ui.close();
            }
        }
        if super::popups::menu_item(ui, "Mark As Read", None, false) {
            acts.push(Action::MarkChannelRead(d.id.clone()));
            ui.close();
        }
        if d.kind == CH_DM {
            if let Some(u) = d.recipients.first() {
                super::popups::menu_sep(ui);
                super::popups::user_menu(ui, c, u, None, acts);
            }
        }
        super::popups::menu_sep(ui);
        if super::popups::menu_item(ui, if d.kind == CH_GROUP_DM { "Leave Group" } else { "Close DM" }, None, true) {
            acts.push(Action::CloseDm(d.id.clone()));
            ui.close();
        }
        if c.settings.extra.developer_mode && super::popups::menu_item(ui, "Copy Channel ID", Some(Icon::Copy), false) {
            acts.push(Action::Copy(d.id.clone(), "channel ID"));
            ui.close();
        }
    });
}

// ---------------------------------------------------------------------------
// Account panel
// ---------------------------------------------------------------------------

pub fn account_panel(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    let Some(me) = &c.me else { return };
    let (radius, outline) = if pal.panels { (CARD_R, pal.border) } else { (8.0, pal.divider.gamma_multiply(0.6)) };
    if !pal.panels {
        ui.painter().rect_filled(rect.translate(vec2(0.0, 1.0)), 8.0, Color32::from_black_alpha(50));
    }
    ui.painter().rect_filled(rect, radius, pal.account);
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, outline), egui::StrokeKind::Inside);
    let rect = if c.voice.is_some() {
        let vr = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + super::voice_ui::VOICE_H));
        super::voice_ui::panel(ui, vr, c, acts);
        Rect::from_min_max(pos2(rect.left(), vr.bottom()), rect.max)
    } else {
        rect
    };

    let mut right = rect.right() - 8.0;
    let vs = &c.settings.voice;
    let mut buttons: Vec<(Icon, &str, bool, u8)> = vec![
        (Icon::Gear, "User Settings", false, 0),
        (Icon::Headphones, if vs.self_deaf { "Undeafen" } else { "Deafen" }, vs.self_deaf, 3),
        (Icon::Mic, if vs.self_mute { "Unmute" } else { "Mute" }, vs.self_mute, 4),
    ];
    if c.on("GameActivityToggle") {
        let tip = if c.activity_on { "Hide your activity" } else { "Show your activity" };
        buttons.push((Icon::Monitor, tip, !c.activity_on, 1));
    }
    if c.on("VencordToolbox") {
        buttons.push((Icon::Toolbox, "Toolbox", false, 2));
    }
    for (icon, tip, crossed, kind) in buttons {
        let r = Rect::from_center_size(pos2(right - 16.0, rect.center().y), Vec2::splat(32.0));
        right -= 32.0;
        let resp = ui.interact(r, Id::new(("acct", tip)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 6.0, pal.hover);
        }
        let col = if crossed { pal.red } else if resp.hovered() { pal.header } else { pal.secondary };
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(20.0)), icon, col);
        if crossed {
            ui.painter().line_segment([r.left_top() + vec2(8.0, 8.0), r.right_bottom() - vec2(8.0, 8.0)], Stroke::new(2.0, pal.red));
        }
        let resp = resp.on_hover_text(tip);
        match kind {
            0 if resp.clicked() => acts.push(Action::OpenSettings(SettingsPage::Account)),
            1 if resp.clicked() => acts.push(Action::ToggleActivity),
            3 if resp.clicked() => acts.push(Action::ToggleDeaf),
            4 if resp.clicked() => acts.push(Action::ToggleMute),
            2 => {
                egui::Popup::menu(&resp).show(|ui| super::popups::toolbox_menu(ui, c, acts));
            }
            _ => {}
        }
    }

    // Avatar + name (click: status menu or server profile)
    let area = Rect::from_min_max(rect.min + vec2(6.0, 8.0), pos2(right - 4.0, rect.bottom() - 8.0));
    let resp = ui.interact(area, Id::new("acct-me"), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(area, 6.0, pal.hover);
    }
    let pr = c.presence(&me.id);
    let status = if c.settings.status == "invisible" { "offline".to_owned() } else { pr.status.clone() };
    let ar = Rect::from_center_size(pos2(area.left() + 20.0, area.center().y), Vec2::splat(32.0));
    let ring = if resp.hovered() { pal.hover } else { pal.account };
    avatar(ui, ar, &me.avatar_url_sized(64, c.on("AlwaysAnimate") || resp.hovered()), me.display_name(), Some((&status, false)), ring, c.on("ColorSighted"));
    let tx = area.left() + 44.0;
    let room = area.right() - tx - 4.0;
    text_fit(ui.painter(), pos2(tx, area.center().y - 8.0), Align2::LEFT_CENTER, me.display_name(), fm(14.0), pal.header, room);
    let sub = if resp.hovered() {
        me.username.clone()
    } else if c.idle && c.settings.status == "online" {
        "Idle".to_owned()
    } else {
        status_label(&c.settings.status).to_owned()
    };
    text_fit(ui.painter(), pos2(tx, area.center().y + 9.0), Align2::LEFT_CENTER, &sub, f(12.0), pal.secondary, room);

    let server_profile = c.on("AccountPanelServerProfile") && c.selected_guild.is_some();
    if server_profile {
        if resp.clicked() {
            acts.push(Action::OpenProfile { user_id: me.id.clone(), guild_id: c.selected_guild.clone(), anchor: pos2(rect.left(), rect.top() - 8.0) });
        }
        resp.context_menu(|ui| status_menu(ui, c, acts));
    } else {
        egui::Popup::menu(&resp).show(|ui| status_menu(ui, c, acts));
    }
}

fn status_menu(ui: &mut Ui, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    ui.set_min_width(220.0);
    for (s, label, desc) in [
        ("online", "Online", ""),
        ("idle", "Idle", ""),
        ("dnd", "Do Not Disturb", "You won't get desktop notifications"),
        ("invisible", "Invisible", "You'll look offline, but still have full access"),
    ] {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if desc.is_empty() { 32.0 } else { 46.0 }), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 2.0, pal.accent);
        }
        let fg = if resp.hovered() { Color32::WHITE } else { pal.text };
        let dot_status = if s == "invisible" { "offline" } else { s };
        status_dot(ui.painter(), pos2(r.left() + 16.0, r.top() + 16.0), 5.0, dot_status, if resp.hovered() { pal.accent } else { pal.floating }, c.on("ColorSighted"), false);
        ui.painter().text(pos2(r.left() + 32.0, r.top() + 16.0), Align2::LEFT_CENTER, label, fm(14.0), fg);
        if c.settings.status == s {
            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 14.0, r.top() + 16.0), Vec2::splat(14.0)), Icon::Check, fg);
        }
        if !desc.is_empty() {
            ui.painter().text(pos2(r.left() + 32.0, r.top() + 34.0), Align2::LEFT_CENTER, desc, f(12.0), if resp.hovered() { Color32::WHITE } else { pal.muted });
        }
        if resp.clicked() {
            acts.push(Action::SetStatus(s.to_owned()));
            ui.close();
        }
    }
    super::popups::menu_sep(ui);
    if let Some(me) = &c.me {
        if super::popups::menu_item(ui, "View Profile", Some(Icon::Person), false) {
            acts.push(Action::OpenProfile { user_id: me.id.clone(), guild_id: c.selected_guild.clone(), anchor: ui.min_rect().left_top() });
            ui.close();
        }
        if c.settings.extra.developer_mode && super::popups::menu_item(ui, "Copy User ID", Some(Icon::Copy), false) {
            acts.push(Action::Copy(me.id.clone(), "user ID"));
            ui.close();
        }
    }
}

//! Left side of the window: server rail, channel / DM sidebar and account panel.

use super::chat::channel_icon;
use super::client::{Action, Client, FriendsTab, SettingsPage};
use super::icons::{self, Icon};
use super::widgets::*;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Order, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use std::time::Duration;

pub const RAIL_W: f32 = 72.0;
pub const SIDEBAR_W: f32 = 240.0;
pub const PANEL_H: f32 = 56.0;

/// Account panel height, taller while in voice.
pub fn panel_h(c: &Client) -> f32 {
    PANEL_H + if c.voice.is_some() { super::voice_ui::VOICE_H } else { 0.0 }
}

/// Tooltip bubble to the right of a rail item, like Discord's.
fn rail_tooltip(ui: &Ui, anchor: Rect, text: &str, sub: Option<&str>) {
    let pal = p();
    let layer = egui::LayerId::new(Order::Tooltip, Id::new("rail-tip"));
    let painter = ui.ctx().layer_painter(layer);
    let w = text_width(ui.ctx(), text, fh(16.0)).min(260.0) + 24.0;
    let h = if sub.is_some() { 52.0 } else { 36.0 };
    let r = Rect::from_min_size(pos2(anchor.right() + 14.0, anchor.center().y - h / 2.0), vec2(w.max(60.0), h));
    painter.rect_filled(r.translate(vec2(0.0, 2.0)), 5.0, Color32::from_black_alpha(60));
    painter.rect_filled(r, 5.0, pal.floating);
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

/// One 48px rail button. Returns (response, rect, hover radius anim).
fn rail_slot(ui: &mut Ui, item: &RailItem, paint: impl FnOnce(&Ui, Rect, f32, bool)) -> egui::Response {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(RAIL_W, 56.0), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::splat(48.0));
    let resp = ui.interact(rect, item.id, Sense::click());
    let hovered = resp.hovered();
    let t = ui.ctx().animate_bool_with_time(item.id.with("r"), hovered || item.selected, 0.12);
    let radius = egui::lerp(24.0..=16.0, t);
    paint(ui, rect, radius, hovered || item.selected);
    // Pill
    let target = if item.selected { 40.0 } else if hovered { 20.0 } else if item.unread { 8.0 } else { 0.0 };
    let h = ui.ctx().animate_value_with_time(item.id.with("pill"), target, 0.12);
    rail_pill(ui.painter(), row.left(), rect.center().y, h);
    if item.mentions > 0 {
        badge(ui.painter(), rect.right_bottom() - vec2(6.0, 6.0), item.mentions, Some(pal.rail));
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
                let bg = if active { pal.accent } else { pal.sidebar };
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
                let b = Rect::from_center_size(r.center(), vec2(48.0, 20.0));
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
            let (sep, _) = ui.allocate_exact_size(vec2(RAIL_W, 10.0), Sense::hover());
            ui.painter().rect_filled(Rect::from_center_size(sep.center(), vec2(32.0, 2.0)), 1.0, pal.divider);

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
                ui.painter().rect_filled(r, radius, if active { pal.green } else { pal.sidebar });
                icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(24.0)), Icon::Plus, if active { Color32::WHITE } else { pal.green });
            });
            if resp.clicked() {
                acts.push(Action::Toast("Creating or joining servers isn't built yet — use an invite link in a browser.".into()));
            }
            ui.add_space(12.0);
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
        let tile = if active && url.is_none() { pal.accent } else { pal.sidebar };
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
            ui.painter().rect_filled(r, radius, if open { pal.sidebar } else { color.gamma_multiply(0.4) });
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(24.0)), Icon::Folder, color);
        } else {
            ui.painter().rect_filled(r, radius, color.gamma_multiply(0.4));
            for (i, g) in guilds.iter().take(4).enumerate() {
                let (col, row) = ((i % 2) as f32, (i / 2) as f32);
                let mr = Rect::from_min_size(r.min + vec2(6.0 + col * 19.0, 6.0 + row * 19.0), Vec2::splat(16.0));
                paint_image(ui, mr, 8.0, g.icon_url_sized(32, false).as_deref(), &g.initials(), pal.sidebar);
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
        let bg = Rect::from_min_max(pos2(12.0 + ui.min_rect().left(), start_y + 4.0), pos2(ui.min_rect().left() + 60.0, end_y - 4.0));
        ui.painter().rect_filled(bg, 16.0, color.gamma_multiply(0.12));
    }
}

// ---------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------

pub fn sidebar(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>, dm_filter: &mut String) {
    let pal = p();
    ui.painter().rect_filled(rect, egui::CornerRadius { nw: 8, ..Default::default() }, pal.sidebar);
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
    let header_h = if banner.is_some() { 138.0 } else { 48.0 };
    let (hr, hresp) = ui.allocate_exact_size(vec2(rect.width(), header_h), Sense::click());
    if let Some(url) = &banner {
        egui::Image::new(url.as_str()).corner_radius(egui::CornerRadius { nw: 8, ..Default::default() }).paint_at(ui, hr);
        // Fade so the name stays readable
        ui.painter().rect_filled(Rect::from_min_size(hr.min, vec2(hr.width(), 48.0)), egui::CornerRadius { nw: 8, ..Default::default() }, Color32::from_black_alpha(90));
    } else {
        ui.painter().line_segment([pos2(hr.left(), hr.bottom()), pos2(hr.right(), hr.bottom())], Stroke::new(1.0, Color32::from_black_alpha(if pal.light { 25 } else { 70 })));
        if hresp.hovered() {
            ui.painter().rect_filled(hr, egui::CornerRadius { nw: 8, ..Default::default() }, pal.hover.gamma_multiply(0.6));
        }
    }
    let name_col = if banner.is_some() { Color32::WHITE } else { pal.header };
    text_fit(ui.painter(), pos2(hr.left() + 16.0, hr.top() + 24.0), Align2::LEFT_CENTER, &g.name, fh(16.0), name_col, rect.width() - 52.0);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(hr.right() - 22.0, hr.top() + 24.0), Vec2::splat(18.0)), Icon::ChevronDown, name_col);
    egui::Popup::menu(&hresp).show(|ui| super::popups::guild_menu(ui, c, g, acts));

    let typing_on = c.on("TypingIndicator");
    egui::ScrollArea::vertical()
        .id_salt(("chans", &g.id))
        .auto_shrink(false)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(8.0);
            for (cat, chans) in c.sidebar_order(g) {
                let collapsed = cat.as_ref().is_some_and(|ct| c.collapsed.contains(&ct.id));
                if let Some(cat) = &cat {
                    ui.add_space(16.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(rect.width(), 24.0), Sense::click());
                    let col = if resp.hovered() { pal.text } else { pal.channel };
                    let chev = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
                    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 12.0, r.center().y), Vec2::splat(12.0)), chev, col);
                    text_fit(ui.painter(), pos2(r.left() + 20.0, r.center().y), Align2::LEFT_CENTER, &cat.name.to_uppercase(), fm(12.0), col, rect.width() - 40.0);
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
                }
            }
            ui.add_space(if p().panels { 12.0 } else { panel_h(c) + 24.0 });
        });
}

#[allow(clippy::too_many_arguments)]
fn channel_row(ui: &mut Ui, c: &Client, ch: &Channel, visible: bool, selected: bool, unread: bool, mentions: u32, typing: bool, width: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    let r = Rect::from_min_max(pos2(row.left() + 8.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
    let resp = ui.interact(r, Id::new(("ch", &ch.id)), Sense::click());
    let muted = c.channel_muted(&ch.id);
    if selected {
        ui.painter().rect_filled(r, 4.0, pal.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, pal.hover);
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
    let font = if unread || selected { fm(16.0) } else { fm(16.0) };
    text_fit(ui.painter(), pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, &ch.name, font, col, room);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        if let Some(t) = ch.topic.as_deref().filter(|t| !t.is_empty() && false) {
            let _ = t;
        }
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
    let (hr, _) = ui.allocate_exact_size(vec2(rect.width(), 48.0), Sense::hover());
    ui.painter().line_segment([hr.left_bottom(), hr.right_bottom()], Stroke::new(1.0, Color32::from_black_alpha(if pal.light { 25 } else { 70 })));
    let sr = Rect::from_center_size(hr.center(), vec2(rect.width() - 20.0, 28.0));
    ui.painter().rect_filled(sr, 4.0, pal.rail);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink2(vec2(6.0, 2.0))));
    child.add(
        egui::TextEdit::singleline(filter)
            .hint_text(RichText::new("Find a conversation").color(pal.muted).font(f(14.0)))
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
            ui.painter().rect_filled(r, 4.0, pal.selected);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, pal.hover);
        }
        let col = if friends_page || resp.hovered() { pal.header } else { pal.channel };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), Vec2::splat(24.0)), Icon::People, col);
        ui.painter().text(pos2(r.left() + 52.0, r.center().y), Align2::LEFT_CENTER, "Friends", fm(16.0), col);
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
            dm_section(ui, "PINNED");
            for d in &pinned {
                dm_row(ui, c, d, rect.width(), true, acts);
            }
        }
        dm_section(ui, "DIRECT MESSAGES");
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
    ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, label, fm(12.0), pal.channel);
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
        ui.painter().rect_filled(r, 4.0, pal.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, pal.hover);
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
        if super::popups::menu_item(ui, "Copy Channel ID", Some(Icon::Copy), false) {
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
        if super::popups::menu_item(ui, "Copy User ID", Some(Icon::Copy), false) {
            acts.push(Action::Copy(me.id.clone(), "user ID"));
            ui.close();
        }
    }
}

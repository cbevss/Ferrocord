//! The chat column: channel header, message list and message box.

use super::client::{Action, Client, Modal, PickerTarget, ReplyTarget, message_link_ids};
use super::icons::{self, Icon};
use super::markup::{self, Block, Cx};
use super::widgets::*;
use crate::backend::{Command, Upload};
use crate::model::*;
use crate::theme::p;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Key, Modifiers, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, UiBuilder,
    Vec2, pos2, vec2,
};
use std::time::Duration;

pub const HEADER_H: f32 = 48.0;

/// Channel header bar.
pub fn header(ui: &mut Ui, rect: Rect, c: &Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, pal.chat);
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, if pal.light { Color32::from_black_alpha(25) } else { Color32::from_black_alpha(70) }),
    );
    let cy = rect.center().y;
    let mut x = rect.left() + 16.0;
    let is_dm = ch.guild_id.is_none();
    if ch.kind == CH_DM {
        if let Some(u) = ch.recipients.first() {
            let r = Rect::from_center_size(pos2(x + 12.0, cy), Vec2::splat(24.0));
            let pr = c.presence(&u.id);
            avatar(ui, r, &u.avatar_url(), u.display_name(), Some((&pr.status, pr.mobile && !pr.desktop)), pal.chat, c.on("ColorSighted"));
            x += 32.0;
        }
    } else if ch.kind == CH_GROUP_DM {
        let r = Rect::from_center_size(pos2(x + 12.0, cy), Vec2::splat(24.0));
        paint_image(ui, r, 12.0, ch.group_icon_url().as_deref(), &ch.dm_title(), pal.accent);
        x += 32.0;
    } else {
        icons::paint(&painter, Rect::from_center_size(pos2(x + 12.0, cy), Vec2::splat(24.0)), channel_icon(ch, true), pal.muted);
        x += 32.0;
    }
    let title = if is_dm { c.dm_title(ch) } else { ch.name.clone() };
    let w = text_fit(&painter, pos2(x, cy), Align2::LEFT_CENTER, &title, fh(16.0), pal.header, 320.0);
    x += w + 8.0;
    if ch.kind == CH_DM {
        if let Some(u) = ch.recipients.first() {
            if u.bot {
                x += tag(&painter, pos2(x, cy), "APP") + 8.0;
            }
        }
    }

    // Right-side buttons
    let mut right = rect.right() - 16.0;
    let mut btn = |ui: &mut Ui, icon: Icon, tip: &str, active: bool| -> egui::Response {
        let r = Rect::from_center_size(pos2(right - 12.0, cy), Vec2::splat(24.0));
        right -= 40.0;
        let resp = ui.interact(r, ui.id().with(("hdr", tip)), Sense::click()).on_hover_text(tip);
        let col = if active { pal.header } else if resp.hovered() { pal.text } else { pal.secondary };
        icons::paint(ui.painter(), r, icon, col);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        resp
    };
    let members_tip = if is_dm && ch.kind == CH_DM { "Show User Profile" } else { "Show Member List" };
    let show_icon = if ch.kind == CH_DM { Icon::Person } else { Icon::People };
    if btn(ui, show_icon, members_tip, c.show_members).clicked() {
        acts.push(Action::ToggleMembers);
    }
    if btn(ui, Icon::Pin, "Pinned Messages (coming soon)", false).clicked() {
        acts.push(Action::Toast("Pinned messages aren't built yet.".into()));
    }
    if !is_dm {
        let muted = c.channel_muted(&ch.id);
        if btn(ui, if muted { Icon::BellOff } else { Icon::Bell }, "Notification Settings", muted).clicked() {
            acts.push(Action::Toast("Per-channel notification settings aren't built yet.".into()));
        }
    }
    if c.on("JumpToTop") && btn(ui, Icon::ArrowUp, "Jump to first message", false).clicked() {
        acts.push(Action::JumpToStart);
    }

    // Topic
    if let Some(topic) = ch.topic.as_deref().filter(|t| !t.is_empty()) {
        let room = right - x - 8.0;
        if room > 60.0 {
            painter.line_segment([pos2(x, cy - 12.0), pos2(x, cy + 12.0)], Stroke::new(1.0, pal.divider));
            x += 12.0;
            let preview = markup::plain_preview(topic, c);
            text_fit(&painter, pos2(x, cy), Align2::LEFT_CENTER, &preview, f(14.0), pal.secondary, room - 12.0);
            let r = Rect::from_min_max(pos2(x, rect.top()), pos2(right, rect.bottom()));
            let resp = ui.interact(r, ui.id().with("topic"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                acts.push(Action::OpenModal(Modal::Text { title: format!("#{}", ch.name), body: topic.to_owned(), mono: false }));
            }
        }
    } else if ch.kind == CH_DM {
        if let Some(u) = ch.recipients.first() {
            let pr = c.presence(&u.id);
            if let Some(a) = pr.activity {
                text_fit(&painter, pos2(x + 4.0, cy), Align2::LEFT_CENTER, &a, f(14.0), pal.secondary, (right - x - 8.0).max(0.0));
            }
        }
    }
}

pub fn channel_icon(ch: &Channel, visible: bool) -> Icon {
    if !visible {
        return Icon::HashLock;
    }
    match ch.kind {
        CH_VOICE | CH_STAGE => Icon::Speaker,
        CH_ANNOUNCEMENT => Icon::Megaphone,
        CH_FORUM => Icon::Forum,
        CH_DM | CH_GROUP_DM => Icon::At,
        _ => {
            let private = ch.overwrites.iter().any(|o| !o.is_member && o.id == ch.guild_id.clone().unwrap_or_default() && o.deny & VIEW_CHANNEL != 0);
            if private { Icon::HashLock } else { Icon::Hash }
        }
    }
}

// ---------------------------------------------------------------------------
// Message list
// ---------------------------------------------------------------------------

pub fn messages(ui: &mut Ui, c: &mut Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    let cid = ch.id.clone();

    // Make sure history is loaded.
    {
        let need = c.logs.get(&cid).is_none_or(|l| !l.loaded && !l.loading);
        if need && !c.demo {
            let log = c.logs.entry(cid.clone()).or_default();
            log.loading = true;
            c.send(Command::LoadMessages { channel_id: cid.clone(), before: None, after: None });
        }
    }
    let (scroll_bottom, scroll_top, fix, old_h, old_off) = {
        let log = c.logs.entry(cid.clone()).or_default();
        let r = (log.scroll_to_bottom, log.scroll_to_top, log.fix_offset, log.content_h, log.offset);
        log.scroll_to_bottom = false;
        log.scroll_to_top = false;
        log.fix_offset = false;
        r
    };

    let mut editing = c.editing.take();
    let guild = ch.guild_id.as_deref().and_then(|g| c.guild(g));
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("messages", &cid))
        .auto_shrink(false)
        .stick_to_bottom(true);
    if scroll_bottom {
        area = area.vertical_scroll_offset(1.0e7);
    } else if scroll_top {
        area = area.vertical_scroll_offset(0.0);
    } else if fix {
        // Keep position after older messages were added above (height grows next frame).
        area = area.vertical_scroll_offset(old_off);
    }

    let log = c.logs.get(&cid);
    let detached = log.is_some_and(|l| l.detached);
    let out = area.show(ui, |ui| {
        let width = ui.available_width();
        ui.set_width(width);
        let Some(log) = log else { return };
        if log.reached_start {
            channel_start(ui, c, ch);
        } else {
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(if log.loading || !log.loaded { "Loading messages…" } else { "Scroll up for older messages" }).color(pal.muted));
            });
            ui.add_space(16.0);
        }
        let mut prev: Option<&Message> = None;
        let quick_reply_id = c.quick_reply.and_then(|n| log.messages.iter().rev().filter(|m| !m.deleted).nth(n)).map(|m| m.id.clone());
        let reply_target = c.drafts.get(&cid).and_then(|d| d.reply.as_ref()).map(|r| r.message_id.clone());
        for m in &log.messages {
            if c.is_blocked(&m.author.id) {
                if !c.on("NoBlockedMessages") {
                    blocked_row(ui, m);
                }
                prev = Some(m);
                continue;
            }
            // Day divider
            let new_day = prev.is_none_or(|pm| local_day(&pm.timestamp) != local_day(&m.timestamp));
            if new_day {
                day_divider(ui, &m.timestamp);
            }
            let group_start = new_day
                || m.is_reply()
                || !matches!(m.kind, 0 | 19)
                || prev.is_none_or(|pm| {
                    pm.author.id != m.author.id
                        || minutes_between(&pm.timestamp, &m.timestamp) > 7
                        || !matches!(pm.kind, 0 | 19)
                        || pm.deleted != m.deleted && false
                });
            let edit_text = match &mut editing {
                Some((id, text)) if *id == m.id => Some(text),
                _ => None,
            };
            let highlight = Some(&m.id) == quick_reply_id.as_ref() || Some(&m.id) == reply_target.as_ref();
            message(ui, c, m, guild, group_start, edit_text, highlight, acts);
            prev = Some(m);
        }
        ui.add_space(if c.settings.compact { 12.0 } else { 20.0 });
    });
    // Restore editing state (actions applied after the frame may change it).
    if c.editing.is_none() {
        c.editing = editing;
    }

    let content_h = out.content_size.y;
    let offset = out.state.offset().y;
    if let Some(log) = c.logs.get_mut(&cid) {
        if fix {
            // Next frame: shift by the height that was added.
            log.offset = old_off + (content_h - old_h).max(0.0);
            log.fix_offset = content_h > old_h + 1.0 && (content_h - old_h) > 0.0 && old_h > 0.0 && false;
            if content_h > old_h + 1.0 {
                log.offset = old_off + (content_h - old_h);
                log.fix_offset = true;
                log.content_h = content_h;
                return;
            }
        }
        log.content_h = content_h;
        log.offset = offset;
    }
    // Infinite scroll
    if offset < 300.0 && out.content_size.y > out.inner_rect.height() {
        acts.push(Action::LoadOlder);
    }
    if detached && offset + out.inner_rect.height() > content_h - 300.0 {
        acts.push(Action::LoadNewer);
    }
}

fn channel_start(ui: &mut Ui, c: &Client, ch: &Channel) {
    let pal = p();
    ui.add_space(16.0);
    let left = ui.min_rect().left() + 16.0;
    match ch.kind {
        CH_DM => {
            let Some(u) = ch.recipients.first() else { return };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 80.0), Sense::hover());
            let ar = Rect::from_min_size(pos2(left, r.top()), Vec2::splat(80.0));
            avatar(ui, ar, &u.avatar_url_sized(160, c.on("AlwaysAnimate")), u.display_name(), None, pal.chat, false);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(c.display_name(u, None)).font(fh(32.0)).color(pal.header));
            });
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(&u.username).font(fm(20.0)).color(pal.header));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(format!("This is the beginning of your direct message history with {}.", c.display_name(u, None))).color(pal.secondary));
            });
        }
        CH_GROUP_DM => {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(c.dm_title(ch)).font(fh(32.0)).color(pal.header));
            });
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(format!("Welcome to the beginning of the {} group.", c.dm_title(ch))).color(pal.secondary));
            });
        }
        _ => {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::hover());
            let circle = Rect::from_min_size(pos2(left, r.top()), Vec2::splat(68.0));
            ui.painter().circle_filled(circle.center(), 34.0, pal.selected);
            icons::paint(ui.painter(), circle.shrink(17.0), channel_icon(ch, true), pal.header);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(format!("Welcome to #{}!", ch.name)).font(fh(32.0)).color(pal.header));
            });
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(format!("This is the start of the #{} channel.", ch.name)).color(pal.secondary));
            });
        }
    }
    ui.add_space(16.0);
}

fn day_divider(ui: &mut Ui, ts: &str) {
    let pal = p();
    ui.add_space(12.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    let text = long_date(ts);
    let w = text_width(ui.ctx(), &text, fm(12.0)) + 8.0;
    let cy = r.center().y;
    let cx = r.center().x;
    let line = Stroke::new(1.0, pal.divider);
    ui.painter().line_segment([pos2(r.left() + 16.0, cy), pos2(cx - w / 2.0, cy)], line);
    ui.painter().line_segment([pos2(cx + w / 2.0, cy), pos2(r.right() - 14.0, cy)], line);
    ui.painter().text(pos2(cx, cy), Align2::CENTER_CENTER, text, fm(12.0), pal.muted);
    ui.add_space(4.0);
}

fn blocked_row(ui: &mut Ui, m: &Message) {
    let pal = p();
    let _ = m;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(72.0);
        ui.label(RichText::new("1 Blocked Message").font(f(14.0)).color(pal.muted));
    });
    ui.add_space(4.0);
}

fn system_text(m: &Message, name: &str) -> Option<(Icon, String, Color32)> {
    let pal = p();
    let s = match m.kind {
        1 => (Icon::Plus, format!("{name} added someone to the group."), pal.green),
        2 => (Icon::Close, format!("{name} left the group."), pal.red),
        3 => (Icon::Phone, format!("{name} started a call."), pal.green),
        4 => (Icon::Pencil, format!("{name} changed the channel name: {}", m.content), pal.muted),
        5 => (Icon::Pencil, format!("{name} changed the channel icon."), pal.muted),
        6 => (Icon::Pin, format!("{name} pinned a message to this channel."), pal.muted),
        7 => (Icon::ArrowDown, format!("{name} joined the server."), pal.green),
        8..=11 => (Icon::Crown, format!("{name} boosted the server!"), Color32::from_rgb(255, 115, 250)),
        12 => (Icon::Megaphone, format!("{name} added a channel follower."), pal.muted),
        18 => (Icon::Thread, format!("{name} started a thread: {}", m.content), pal.muted),
        _ => return None,
    };
    Some(s)
}

/// One message row (cozy or compact).
#[allow(clippy::too_many_arguments)]
fn message(
    ui: &mut Ui,
    c: &Client,
    m: &Message,
    guild: Option<&Guild>,
    group_start: bool,
    editing: Option<&mut String>,
    highlight: bool,
    acts: &mut Vec<Action>,
) {
    let pal = p();
    let compact = c.settings.compact;
    let me = c.me_id();
    let own = m.author.id == me;
    let my_roles: Vec<String> = guild.and_then(|g| g.my_roles.clone()).unwrap_or_default();
    let suppress = m.guild_id.as_ref().is_some_and(|g| c.mutes.suppress_everyone.contains(g));
    let mentioned = !m.deleted
        && (m.mentions.iter().any(|u| u.id == me)
            || m.mention_roles.iter().any(|r| my_roles.contains(r))
            || (m.mention_everyone && !suppress));

    if group_start {
        ui.add_space(if compact { 4.0 } else { 17.0 });
    }
    let full = ui.available_rect_before_wrap();
    let left = full.left();
    let right = full.right();
    let top = ui.cursor().top();
    let row_id = ui.id().with(("msg", &m.id));
    let prev_h: f32 = ui.data(|d| d.get_temp(row_id)).unwrap_or(0.0);
    let row_guess = Rect::from_min_max(pos2(left, top), pos2(right, top + prev_h));
    let row_resp = ui.interact(row_guess, row_id.with("row"), Sense::click());
    let bg_slot = ui.painter().add(Shape::Noop);

    let name = c.author_name(&m.author, m.nick.as_deref());
    let role_color = c.member_color(guild, &m.author.id, &m.member_roles);
    let name_color = role_color.unwrap_or(pal.header);
    let content_left = left + 72.0;
    let content_w = (right - content_left - 48.0).max(100.0);
    let mut avatar_click: Option<Rect> = None;
    let mut name_click: Option<Rect> = None;

    // System messages
    if let Some((icon, text, col)) = system_text(m, &name) {
        ui.add_space(2.0);
        let (r, _) = ui.allocate_exact_size(vec2(full.width(), 22.0), Sense::hover());
        icons::paint(ui.painter(), Rect::from_center_size(pos2(left + 36.0, r.center().y), Vec2::splat(16.0)), icon, col);
        let w = text_fit(ui.painter(), pos2(content_left, r.center().y), Align2::LEFT_CENTER, &text, f(16.0), pal.secondary, content_w);
        ui.painter().text(pos2(content_left + w + 8.0, r.center().y), Align2::LEFT_CENTER, format_stamp(&m.timestamp), f(12.0), pal.muted);
        ui.add_space(2.0);
        finish_row(ui, c, m, row_id, row_resp, bg_slot, top, left, right, false, false, highlight, acts);
        return;
    }

    ui.add_space(2.0);
    // Reply preview
    if group_start && !compact && (m.reply_to.is_some() || m.reply_id.is_some()) {
        let (r, _) = ui.allocate_exact_size(vec2(full.width(), 22.0), Sense::hover());
        reply_preview(ui, c, m, guild, r, acts);
    } else if let (true, false, Some((u, cmd))) = (group_start, compact, &m.interaction) {
        // "<user> used /command" above a bot's slash-command reply.
        let (r, _) = ui.allocate_exact_size(vec2(full.width(), 22.0), Sense::hover());
        let cy = r.center().y;
        let line = egui::Shape::line(
            vec![pos2(left + 36.0, cy + 9.0), pos2(left + 36.0, cy + 2.0), pos2(left + 40.0, cy - 2.0), pos2(content_left - 6.0, cy - 2.0)],
            Stroke::new(2.0, pal.divider),
        );
        ui.painter().add(line);
        let ar = Rect::from_center_size(pos2(content_left + 8.0, cy), Vec2::splat(16.0));
        let who = c.display_name(u, None);
        paint_image(ui, ar, 8.0, Some(&u.avatar_url_sized(32, false)), &who, pal.selected);
        let w = text_fit(ui.painter(), pos2(content_left + 22.0, cy), Align2::LEFT_CENTER, &who, fm(14.0), pal.header, 220.0);
        let w2 = text_fit(ui.painter(), pos2(content_left + 26.0 + w, cy), Align2::LEFT_CENTER, "used", f(14.0), pal.secondary, 60.0);
        if !cmd.is_empty() {
            text_fit(ui.painter(), pos2(content_left + 30.0 + w + w2, cy), Align2::LEFT_CENTER, &format!("/{cmd}"), fm(14.0), pal.link, 300.0);
        }
    }

    let header_top = ui.cursor().top();
    if group_start && !compact {
        // Avatar
        let ar = Rect::from_min_size(pos2(left + 16.0, header_top), Vec2::splat(40.0));
        if ui.is_rect_visible(ar) {
            let hovered = ui.rect_contains_pointer(row_guess);
            let animate = c.on("AlwaysAnimate") || hovered;
            paint_image(ui, ar, 20.0, Some(&m.author.avatar_url_sized(80, animate)), &name, pal.selected);
        }
        avatar_click = Some(ar);
        // Name line
        let (line, _) = ui.allocate_exact_size(vec2(full.width(), 22.0), Sense::hover());
        let mut x = content_left;
        let cy = line.center().y;
        let nw = text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &name, fm(16.0), name_color, content_w * 0.7);
        name_click = Some(Rect::from_min_size(pos2(x, line.top()), vec2(nw, 22.0)));
        x += nw + 4.0;
        x = name_extras(ui, c, m, guild, x, cy);
        let stamp = format_stamp(&m.timestamp);
        let sw = text_fit(ui.painter(), pos2(x + 2.0, cy + 1.0), Align2::LEFT_CENTER, &stamp, f(12.0), pal.muted, 300.0);
        let sr = Rect::from_min_size(pos2(x + 2.0, line.top()), vec2(sw, 22.0));
        if ui.rect_contains_pointer(sr) {
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), row_id.with("stamp"), egui::PopupAnchor::Pointer)
                .show(|ui| ui.label(full_stamp(&m.timestamp)));
        }
        x += sw + 6.0;
        latency_badge(ui, c, m, x, cy);
    } else if compact {
        // [time] name: content
    }

    // Content
    let content_top = ui.cursor().top();
    if compact {
        let (line, _) = ui.allocate_exact_size(vec2(full.width(), 0.0), Sense::hover());
        let cy = line.top() + 11.0;
        let stamp = short_time(&m.timestamp);
        ui.painter().text(pos2(left + 16.0, cy), Align2::LEFT_CENTER, stamp, f(12.0), pal.muted);
        let mut x = left + 80.0;
        if c.settings.show_avatars_in_compact {
            let ar = Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(16.0));
            paint_image(ui, ar, 8.0, Some(&m.author.avatar_url_sized(32, false)), &name, pal.selected);
            avatar_click = Some(ar);
            x += 22.0;
        }
        let nw = text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &name, fm(16.0), name_color, 220.0);
        name_click = Some(Rect::from_min_size(pos2(x, cy - 11.0), vec2(nw, 22.0)));
        ui.painter().text(pos2(x + nw + 4.0, cy), Align2::LEFT_CENTER, ":", fm(16.0), name_color);
    } else if !group_start {
        if ui.rect_contains_pointer(row_guess) {
            ui.painter().text(pos2(left + 36.0, content_top + 11.0), Align2::CENTER_CENTER, short_time(&m.timestamp), f(11.0), pal.muted);
        }
    }

    let indent = if compact {
        let nw = text_width(ui.ctx(), &name, fm(16.0));
        80.0 + nw + 12.0 + if c.settings.show_avatars_in_compact { 22.0 } else { 0.0 }
    } else {
        72.0
    };
    let body_w = (right - left - indent - 48.0).max(100.0);
    let body = Rect::from_min_max(pos2(left + indent, content_top), pos2(left + indent + body_w, content_top + 100000.0));
    let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
    body_ui.spacing_mut().item_spacing.y = 4.0;
    message_body(&mut body_ui, c, m, guild, editing, body_w, acts);
    let used = body_ui.min_rect();
    let bottom = used.bottom().max(if group_start && !compact { content_top } else { content_top + 22.0 });
    ui.advance_cursor_after_rect(Rect::from_min_max(pos2(left, content_top), pos2(right, bottom)));
    ui.add_space(2.0);

    // Avatar / name clicks open the profile.
    for r in [avatar_click, name_click].into_iter().flatten() {
        let resp = ui.interact(r, row_id.with(("who", r.left() as i32)), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if name_click == Some(r) {
                ui.painter().line_segment([pos2(r.left(), r.center().y + 9.0), pos2(r.right(), r.center().y + 9.0)], Stroke::new(1.0, name_color));
            }
        }
        if resp.clicked() {
            acts.push(Action::OpenProfile { user_id: m.author.id.clone(), guild_id: m.guild_id.clone(), anchor: pos2(r.right() + 8.0, r.top()) });
        }
        resp.context_menu(|ui| super::popups::user_menu(ui, c, &m.author, m.guild_id.as_deref(), acts));
    }

    finish_row(ui, c, m, row_id, row_resp, bg_slot, top, left, right, mentioned, own, highlight, acts);
}

#[allow(clippy::too_many_arguments)]
fn finish_row(
    ui: &mut Ui,
    c: &Client,
    m: &Message,
    row_id: egui::Id,
    row_resp: egui::Response,
    bg_slot: egui::layers::ShapeIdx,
    top: f32,
    left: f32,
    right: f32,
    mentioned: bool,
    own: bool,
    highlight: bool,
    acts: &mut Vec<Action>,
) {
    let pal = p();
    let bottom = ui.cursor().top();
    let row = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
    ui.data_mut(|d| d.insert_temp(row_id, bottom - top));
    // The hover bar is its own layer on top of the chat, so while the mouse is
    // on it the row underneath no longer counts as hovered. Treat "on this
    // message's bar" as hovered too, or the bar flickers on and off.
    let bar_layer = egui::LayerId::new(egui::Order::Middle, row_id.with("bar"));
    let over_bar = ui.input(|i| i.pointer.hover_pos()).is_some_and(|pt| ui.ctx().layer_id_at(pt) == Some(bar_layer));
    let hovered = (ui.rect_contains_pointer(row) || over_bar) && ui.ctx().dragged_id().is_none();
    let menu_open = egui::Popup::is_id_open(ui.ctx(), row_id.with("more-menu")) || row_resp.context_menu_opened();
    if mentioned || highlight {
        let (bgc, bar) = if highlight { (pal.mention_pill.gamma_multiply(0.6), pal.accent) } else { (pal.mention_row, pal.mention_bar) };
        let bgc = if hovered { bgc.gamma_multiply(1.2) } else { bgc };
        ui.painter().set(bg_slot, Shape::rect_filled(row, 0.0, bgc));
        ui.painter().rect_filled(Rect::from_min_size(row.min, vec2(2.0, row.height())), 0.0, bar);
    } else if m.deleted {
        ui.painter().set(bg_slot, Shape::rect_filled(row, 0.0, pal.red.gamma_multiply(0.08)));
    } else if hovered || menu_open {
        ui.painter().set(bg_slot, Shape::rect_filled(row, 0.0, pal.message_hover));
    }

    // Click actions
    if c.on("MessageClickActions") && !m.deleted {
        if row_resp.double_clicked() {
            if own {
                acts.push(Action::StartEdit(m.clone()));
            } else {
                acts.push(Action::Reply(m.clone()));
            }
        } else if row_resp.clicked() && own && ui.input(|i| i.key_down(Key::Backspace)) {
            acts.push(Action::Delete { channel_id: m.channel_id.clone(), message_id: m.id.clone() });
        }
    }
    if row_resp.clicked() && ui.input(|i| i.modifiers.ctrl) {
        acts.push(Action::RevealSpoiler { message_id: m.id.clone(), index: 0, all: true });
    }
    row_resp.context_menu(|ui| super::popups::message_menu(ui, c, m, acts));

    // Hover toolbar
    if (hovered || menu_open) && !m.deleted && m.kind != 7 {
        hover_bar(ui, c, m, row, row_id, own, acts);
    }
}

fn name_extras(ui: &mut Ui, c: &Client, m: &Message, guild: Option<&Guild>, mut x: f32, cy: f32) -> f32 {
    let pal = p();
    if m.author.bot {
        x += tag(ui.painter(), pos2(x, cy), "APP") + 4.0;
    }
    if guild.is_some_and(|g| g.owner_id.as_deref() == Some(&m.author.id)) && c.on("ForceOwnerCrown") {
        icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 7.0, cy), Vec2::splat(14.0)), Icon::Crown, Color32::from_rgb(240, 178, 50));
        x += 18.0;
    }
    if c.on("PlatformIndicators") {
        let pr = c.presence(&m.author.id);
        for (on, icon, tip) in [(pr.desktop, Icon::Monitor, "Desktop"), (pr.web, Icon::Globe, "Web"), (pr.mobile, Icon::Phone, "Mobile")] {
            if on {
                let r = Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(15.0));
                icons::paint(ui.painter(), r, icon, status_color(&pr.status));
                if ui.rect_contains_pointer(r) {
                    egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new(("plat", &m.id, tip)), egui::PopupAnchor::Pointer)
                        .show(|ui| ui.label(format!("{tip} — {}", status_label(&pr.status))));
                }
                x += 18.0;
            }
        }
    }
    if c.on("ShowTimeoutDuration") {
        if let Some(until) = m.timed_out_until.as_deref().and_then(parse_time) {
            let left = until.signed_duration_since(chrono::Local::now()).num_seconds();
            if left > 0 {
                let r = Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(15.0));
                icons::paint(ui.painter(), r, Icon::Clock, pal.red);
                let tw = text_fit(ui.painter(), pos2(x + 18.0, cy), Align2::LEFT_CENTER, &format!("timed out {}", relative(-left, !c.on("DontRoundMyTimestamps")).replace(" ago", "")), f(12.0), pal.red, 160.0);
                x += 22.0 + tw;
            }
        }
    }
    if c.on("UserMessagesPronouns") {
        if let Some(pn) = c.profiles.get(&m.author.id).and_then(|pr| pr.pronouns.clone()).filter(|s| !s.is_empty()) {
            let tw = text_fit(ui.painter(), pos2(x, cy + 1.0), Align2::LEFT_CENTER, &format!("• {pn}"), f(12.0), pal.muted, 120.0);
            x += tw + 6.0;
        }
    }
    x
}

fn latency_badge(ui: &mut Ui, c: &Client, m: &Message, x: f32, cy: f32) {
    if !c.on("MessageLatency") {
        return;
    }
    let Some(nonce) = &m.nonce else { return };
    if !nonce.chars().all(|ch| ch.is_ascii_digit()) || nonce.len() < 15 {
        return;
    }
    let delay = (snowflake_ms(&m.id) - snowflake_ms(nonce)) as f32 / 1000.0;
    let limit = c.settings.options.message_latency_seconds as f32;
    if delay.abs() < limit.max(0.5) || delay.abs() > 3600.0 {
        return;
    }
    let r = Rect::from_center_size(pos2(x + 7.0, cy), Vec2::splat(14.0));
    let col = if delay > 10.0 { p().red } else { p().yellow };
    icons::paint(ui.painter(), r, Icon::Clock, col);
    if ui.rect_contains_pointer(r) {
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new(("lat", &m.id)), egui::PopupAnchor::Pointer)
            .show(|ui| ui.label(format!("This message was delayed by {delay:.1}s.")));
    }
}

fn full_stamp(ts: &str) -> String {
    parse_time(ts).map(|t| t.format("%A, %B %-d, %Y at %-I:%M %p").to_string()).unwrap_or_default()
}

fn reply_preview(ui: &mut Ui, c: &Client, m: &Message, guild: Option<&Guild>, r: Rect, acts: &mut Vec<Action>) {
    let pal = p();
    let left = r.left();
    // The spine
    let spine = Stroke::new(2.0, pal.grey.gamma_multiply(0.6));
    let x0 = left + 36.0;
    let y0 = r.bottom() + 2.0;
    let y1 = r.center().y;
    let x1 = left + 68.0;
    ui.painter().add(Shape::line(
        vec![pos2(x0, y0), pos2(x0, y1 + 6.0), pos2(x0 + 1.5, y1 + 1.5), pos2(x0 + 6.0, y1), pos2(x1, y1)],
        spine,
    ));
    let mut x = left + 72.0;
    let cy = r.center().y;

    let target: Option<(User, String, String)> = m.reply_to.clone().or_else(|| {
        let key = format!("reply:{}", m.reply_id.as_deref().unwrap_or(""));
        c.linked.get(&key).and_then(|o| o.as_ref()).map(|rm| (rm.author.clone(), rm.content.clone(), rm.timestamp.clone()))
    });
    match target {
        Some((u, content, ts)) => {
            let ar = Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(16.0));
            paint_image(ui, ar, 8.0, Some(&u.avatar_url_sized(32, false)), u.display_name(), pal.selected);
            x += 20.0;
            let pinged = m.mentions.iter().any(|x| x.id == u.id);
            let name = format!("{}{}", if pinged { "@" } else { "" }, c.display_name(&u, None));
            let col = guild.and_then(|_| None::<Color32>).unwrap_or(pal.header);
            let nw = text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &name, fm(14.0), col, 200.0);
            x += nw + 4.0;
            if c.on("ReplyTimestamp") && !ts.is_empty() {
                let tw = text_fit(ui.painter(), pos2(x, cy + 1.0), Align2::LEFT_CENTER, &short_time(&ts), f(11.0), pal.muted, 80.0);
                x += tw + 6.0;
            }
            let preview = if content.is_empty() { "Click to see attachment".to_owned() } else { markup::plain_preview(&content, c) };
            text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &preview, f(14.0), pal.secondary, (r.right() - x - 48.0).max(10.0));
        }
        None => {
            if c.on("ValidReply") {
                if let Some(rid) = &m.reply_id {
                    let key = format!("reply:{rid}");
                    if !c.linked.contains_key(&key) {
                        acts.push(Action::FetchOnce(
                            key.clone(),
                            Command::FetchMessage { key, channel_id: m.reply_channel.clone().unwrap_or(m.channel_id.clone()), message_id: rid.clone() },
                        ));
                    }
                }
            }
            let circle = Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(16.0));
            ui.painter().circle_filled(circle.center(), 8.0, pal.selected);
            icons::paint(ui.painter(), circle.shrink(3.0), Icon::Reply, pal.muted);
            x += 20.0;
            ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, "Original message was deleted", egui::FontId::proportional(14.0), pal.muted);
        }
    }
    let resp = ui.interact(Rect::from_min_max(pos2(left + 72.0, r.top()), pos2(r.right() - 48.0, r.bottom())), ui.id().with(("reply", &m.id)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        acts.push(Action::Toast("Jumping to replies in older history isn't built yet.".into()));
    }
}

/// Everything below the name line: text, edits, attachments, embeds, reactions.
fn message_body(ui: &mut Ui, c: &Client, m: &Message, guild: Option<&Guild>, editing: Option<&mut String>, width: f32, acts: &mut Vec<Action>) {
    let pal = p();

    // MessageLogger edit history
    if c.on("MessageLogger") {
        for old in &m.edit_history {
            let cx = Cx { client: c, guild, key: &m.id, size: 16.0, color: pal.muted, allow_jumbo: false, inline_only: false };
            let mut blocks = markup::parse(old, &cx);
            if !markup::append_note(&mut blocks, "(edited)", pal.muted) {
                markup::show_blocks(ui, &blocks, width, &m.id, acts, c);
                ui.label(RichText::new("(edited)").font(f(10.0)).color(pal.muted));
                continue;
            }
            markup::show_blocks(ui, &blocks, width, &m.id, acts, c);
        }
    }

    if let Some(text) = editing {
        edit_box(ui, c, m, text, width, acts);
    } else if !m.content.is_empty() {
        let color = if m.deleted { pal.red } else { pal.text };
        let cx = Cx { client: c, guild, key: &m.id, size: 16.0, color, allow_jumbo: true, inline_only: false };
        let mut blocks = markup::parse(&m.content, &cx);
        let mut notes = Vec::new();
        if m.edited {
            notes.push("(edited)");
        }
        if m.deleted {
            notes.push("(deleted)");
        }
        if m.flags & FLAG_SILENT != 0 {
            notes.push("(silent)");
        }
        let note = notes.join(" ");
        let inline = !note.is_empty() && markup::append_note(&mut blocks, &note, pal.muted);
        markup::show_blocks(ui, &blocks, width, &m.id, acts, c);
        if !note.is_empty() && !inline {
            ui.label(RichText::new(note).font(f(10.0)).color(pal.muted));
        }
        // Unknown user mentions → look them up (ValidUser).
        if c.on("ValidUser") {
            for part in m.content.split("<@").skip(1) {
                let id: String = part.trim_start_matches('!').chars().take_while(|ch| ch.is_ascii_digit()).collect();
                if !id.is_empty() && !c.users.contains_key(&id) {
                    acts.push(Action::FetchOnce(format!("user:{id}"), Command::FetchUser { user_id: id }));
                }
            }
        }
    } else if m.deleted {
        ui.label(RichText::new("(deleted)").font(f(10.0)).color(pal.red));
    }

    // Translation
    if let Some((text, from)) = c.translations.get(&m.id) {
        ui.horizontal_wrapped(|ui| {
            icons::paint(ui.painter(), Rect::from_min_size(ui.cursor().min + vec2(0.0, 2.0), Vec2::splat(14.0)), Icon::Translate, pal.muted);
            ui.add_space(18.0);
            ui.label(RichText::new(text).font(f(15.0)).color(pal.text));
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Translated from {from} · ")).font(f(11.0)).color(pal.muted));
            if ui.link(RichText::new("Dismiss").font(f(11.0))).clicked() {
                acts.push(Action::Translate(m.clone()));
            }
        });
    }

    let hidden = c.hidden_media.contains(&m.id);
    if hidden && (!m.attachments.is_empty() || !m.embeds.is_empty()) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Media hidden").font(f(13.0)).color(pal.muted));
            if ui.link(RichText::new("Show").font(f(13.0))).clicked() {
                acts.push(Action::ToggleHideMedia(m.id.clone()));
            }
        });
    } else {
        let nsfw = c.find_channel(&m.channel_id).is_some_and(|ch| ch.nsfw);
        for a in &m.attachments {
            attachment(ui, c, m, a, width, nsfw, acts);
        }
        if m.flags & FLAG_SUPPRESS_EMBEDS == 0 {
            for e in &m.embeds {
                embed(ui, c, m, e, guild, width, nsfw, acts);
            }
        }
        // ImageLink: image links Discord didn't embed
        if c.on("ImageLink") {
            for word in m.content.split_whitespace() {
                let w = word.trim_matches(['<', '>']);
                let lower = w.to_lowercase();
                let is_img = w.starts_with("http") && [".png", ".jpg", ".jpeg", ".gif", ".webp"].iter().any(|e| lower.split('?').next().unwrap_or("").ends_with(e));
                if is_img && !m.embeds.iter().any(|e| e.url.as_deref() == Some(w)) {
                    image_box(ui, c, &m.id, w, w, 400, 300, width, nsfw, acts);
                }
            }
        }
        // MessageLinkEmbeds
        if c.on("MessageLinkEmbeds") {
            for word in m.content.split_whitespace() {
                if let Some((_, ch, mid)) = message_link_ids(word.trim_matches(['<', '>'])) {
                    linked_message(ui, c, word, &ch, &mid, width, acts);
                }
            }
        }
    }

    if !m.components.is_empty() && !hidden {
        super::components::show(ui, c, m, guild, width, acts);
    }

    // A slash command whose bot is still working on the answer.
    if m.flags & FLAG_LOADING != 0 && m.content.is_empty() && m.embeds.is_empty() && m.components.is_empty() {
        let t = ui.input(|i| i.time);
        let dots = ".".repeat(1 + (t * 3.0) as usize % 3);
        ui.label(RichText::new(format!("{} is thinking{dots}", m.author.display_name())).font(f(15.0)).color(pal.secondary).italics());
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }

    for s in &m.stickers {
        ui.label(RichText::new(format!("[sticker: {s}]")).color(pal.muted));
    }

    if m.flags & FLAG_EPHEMERAL != 0 {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            icons::paint(ui.painter(), r, Icon::Eye, pal.secondary);
            ui.label(RichText::new("Only you can see this ·").font(f(12.0)).color(pal.secondary));
            if ui.link(RichText::new("Dismiss message").font(f(12.0))).clicked() {
                acts.push(Action::DismissMessage { channel_id: m.channel_id.clone(), message_id: m.id.clone() });
            }
        });
    }

    if !m.reactions.is_empty() {
        reactions(ui, c, m, acts);
    }
}

fn edit_box(ui: &mut Ui, c: &Client, m: &Message, text: &mut String, width: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let id = ui.id().with(("edit", &m.id));
    let enter = ui.memory(|mem| mem.has_focus(id)) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let esc = ui.input(|i| i.key_pressed(Key::Escape));
    egui::Frame::new().fill(pal.input).corner_radius(8).inner_margin(egui::Margin::symmetric(16, 11)).show(ui, |ui| {
        ui.set_width(width - 32.0);
        let resp = ui.add(
            egui::TextEdit::multiline(text)
                .id(id)
                .desired_rows(1)
                .desired_width(f32::INFINITY)
                .frame(egui::Frame::NONE)
                .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                .font(f(16.0)),
        );
        if !resp.has_focus() && !ui.memory(|mm| mm.focused().is_some()) {
            resp.request_focus();
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("escape to ").font(f(12.0)).color(pal.text));
        if ui.link(RichText::new("cancel").font(f(12.0))).clicked() || esc {
            acts.push(Action::CancelEdit);
        }
        ui.label(RichText::new(" • enter to ").font(f(12.0)).color(pal.text));
        if ui.link(RichText::new("save").font(f(12.0))).clicked() || enter {
            acts.push(Action::SaveEdit(m.channel_id.clone()));
        }
    });
    let _ = c;
}

/// Turn a CDN link into a resized media-proxy link.
pub fn proxied(url: &str, w: u32, h: u32) -> String {
    let base = url.replace("https://cdn.discordapp.com/", "https://media.discordapp.net/");
    if !base.starts_with("https://media.discordapp.net/") || base.contains("width=") {
        return base;
    }
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}format=webp&width={w}&height={h}")
}

fn fit(w: u32, h: u32, max_w: f32, max_h: f32) -> Vec2 {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let s = (max_w / w).min(max_h / h).min(1.0);
    vec2((w * s).max(40.0), (h * s).max(40.0))
}

#[allow(clippy::too_many_arguments)]
fn image_box(ui: &mut Ui, c: &Client, mid: &str, url: &str, open_url: &str, w: u32, h: u32, width: f32, nsfw: bool, acts: &mut Vec<Action>) -> egui::Response {
    let pal = p();
    let size = fit(w, h, width.min(550.0), 350.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let blurred = nsfw && c.on("BlurNSFW") && !c.revealed_images.contains(url);
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 8.0, pal.sidebar);
        if blurred {
            ui.painter().rect_filled(rect, 8.0, if pal.light { Color32::from_gray(200) } else { Color32::from_gray(24) });
            icons::paint(ui.painter(), Rect::from_center_size(rect.center() - vec2(0.0, 10.0), Vec2::splat(28.0)), Icon::Eye, pal.text);
            ui.painter().text(rect.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, "NSFW — click to show", fm(13.0), pal.text);
        } else {
            let pw = (size.x * 1.5) as u32;
            let ph = (size.y * 1.5) as u32;
            egui::Image::new(proxied(url, pw, ph)).corner_radius(8.0).paint_at(ui, rect);
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        if c.on("ImageFilename") {
            let name = url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("");
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new(("fname", mid, url)), egui::PopupAnchor::Pointer)
                .show(|ui| ui.label(name));
        }
    }
    if resp.clicked() {
        if blurred {
            acts.push(Action::RevealImage(url.to_owned()));
        } else {
            let filename = url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("image").to_owned();
            acts.push(Action::OpenModal(Modal::Image { url: open_url.to_owned(), filename, zoom: 1.0, offset: Vec2::ZERO, avatar: false }));
        }
    }
    let menu_url = open_url.to_owned();
    resp.context_menu(|ui| super::popups::image_menu(ui, c, &menu_url, acts));
    resp
}

fn attachment(ui: &mut Ui, c: &Client, m: &Message, a: &Attachment, width: f32, nsfw: bool, acts: &mut Vec<Action>) {
    let pal = p();
    if a.is_image() {
        let spoiler = a.is_spoiler() && !c.revealed_images.contains(&a.url) && !c.on("RevealAllSpoilers");
        if spoiler {
            let size = fit(a.width.unwrap_or(400), a.height.unwrap_or(300), width.min(550.0), 350.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            ui.painter().rect_filled(rect, 8.0, if pal.light { Color32::from_gray(190) } else { Color32::from_gray(20) });
            let pill = Rect::from_center_size(rect.center(), vec2(90.0, 28.0));
            ui.painter().rect_filled(pill, 14.0, Color32::from_black_alpha(150));
            ui.painter().text(pill.center(), Align2::CENTER_CENTER, "SPOILER", fh(14.0), Color32::WHITE);
            if resp.clicked() {
                acts.push(Action::RevealImage(a.url.clone()));
            }
            return;
        }
        image_box(ui, c, &m.id, &a.url, &a.url, a.width.unwrap_or(400), a.height.unwrap_or(300), width, nsfw, acts);
        return;
    }
    // File card
    let voice = m.flags & FLAG_VOICE_MESSAGE != 0;
    let w = width.min(432.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 72.0), Sense::hover());
    ui.painter().rect_filled(rect, 8.0, pal.sidebar);
    ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, pal.divider), egui::StrokeKind::Inside);
    let icon = if voice || a.is_audio() { Icon::Mic } else { Icon::File };
    icons::paint(ui.painter(), Rect::from_min_size(rect.min + vec2(14.0, 18.0), vec2(28.0, 36.0)), icon, pal.accent);
    let tx = rect.left() + 52.0;
    let title = if voice { "Voice message".to_owned() } else { a.filename.clone() };
    let nr = Rect::from_min_size(pos2(tx, rect.top() + 16.0), vec2(w - 110.0, 20.0));
    let nw = text_fit(ui.painter(), pos2(tx, nr.center().y), Align2::LEFT_CENTER, &title, fm(16.0), pal.link, nr.width());
    ui.painter().text(pos2(tx, rect.top() + 46.0), Align2::LEFT_CENTER, human_size(a.size), f(12.0), pal.muted);
    let name_resp = ui.interact(Rect::from_min_size(nr.min, vec2(nw, 20.0)), ui.id().with(("att", &a.url)), Sense::click());
    if name_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut bx = rect.right() - 36.0;
    let mut small_btn = |ui: &mut Ui, icon: Icon, tip: &str| -> bool {
        let r = Rect::from_center_size(pos2(bx, rect.center().y), Vec2::splat(24.0));
        bx -= 30.0;
        let resp = ui.interact(r, ui.id().with(("attbtn", &a.url, tip)), Sense::click()).on_hover_text(tip);
        icons::paint(ui.painter(), r, icon, if resp.hovered() { pal.header } else { pal.secondary });
        resp.clicked()
    };
    if small_btn(ui, Icon::Download, "Download") || name_resp.clicked() {
        acts.push(Action::Download { url: a.url.clone(), filename: a.filename.clone() });
    }
    if voice && c.on("VoiceDownload") && small_btn(ui, Icon::Play, "Play in your media player") {
        acts.push(Action::OpenUrl(a.url.clone()));
    }
    if a.is_text() && c.on("CopyFileContents") && small_btn(ui, Icon::Copy, "Copy file contents") {
        acts.push(Action::CopyFileText(a.url.clone()));
    }
}

#[allow(clippy::too_many_arguments)]
fn embed(ui: &mut Ui, c: &Client, m: &Message, e: &Embed, guild: Option<&Guild>, width: f32, nsfw: bool, acts: &mut Vec<Action>) {
    let pal = p();
    // Plain image / gifv embeds show just the media.
    if matches!(e.kind.as_str(), "image" | "gifv") && e.title.is_none() && e.description.is_none() {
        if let Some((url, w, h)) = e.thumbnail.as_ref().or(e.image.as_ref()) {
            let open = e.url.clone().unwrap_or(url.clone());
            image_box(ui, c, &m.id, url, &open, *w, *h, width, nsfw, acts);
        }
        return;
    }
    let max_w = width.min(516.0);
    let bar = e.color.map(rgb).unwrap_or(if pal.light { Color32::from_gray(200) } else { Color32::from_rgb(30, 31, 34) });
    let frame = egui::Frame::new().fill(pal.sidebar).corner_radius(4).inner_margin(egui::Margin { left: 16, right: 16, top: 8, bottom: 16 });
    let resp = frame.show(ui, |ui| {
        ui.set_max_width(max_w - 32.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        let yt = e.youtube_id();
        let has_thumb = e.thumbnail.is_some() && e.kind != "video" && yt.is_none() && e.image.is_none();
        let text_w = if has_thumb { max_w - 32.0 - 96.0 } else { max_w - 32.0 };
        row_top(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_max_width(text_w);
                ui.add_space(8.0);
                if let Some(p_) = &e.provider {
                    ui.label(RichText::new(p_).font(f(12.0)).color(pal.secondary));
                }
                if let Some(a) = &e.author {
                    ui.label(RichText::new(a).font(fm(14.0)).color(pal.header));
                }
                // Title (DeArrow replaces YouTube titles)
                let mut title = e.title.clone();
                if let (Some(id), true) = (&yt, c.on("Dearrow")) {
                    match c.dearrow.get(id) {
                        Some(t) if !c.dearrow_original.contains(id) => title = Some(t.clone()),
                        None => acts.push(Action::FetchOnce(format!("dearrow:{id}"), Command::Dearrow { video_id: id.clone() })),
                        _ => {}
                    }
                }
                if let Some(t) = title {
                    let col = if e.url.is_some() { pal.link } else { pal.header };
                    let r = ui.add(egui::Label::new(RichText::new(&t).font(fm(16.0)).color(col)).sense(Sense::click()));
                    if r.hovered() && e.url.is_some() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if r.clicked() {
                        if let Some(u) = &e.url {
                            acts.push(Action::OpenUrl(u.clone()));
                        }
                    }
                }
                if let Some(d) = &e.description {
                    let cx = Cx { client: c, guild, key: &m.id, size: 14.0, color: pal.text, allow_jumbo: false, inline_only: false };
                    let blocks = markup::parse(d, &cx);
                    markup::show_blocks(ui, &blocks, text_w, &m.id, acts, c);
                }
                if !e.fields.is_empty() {
                    let mut i = 0;
                    while i < e.fields.len() {
                        let mut row = vec![&e.fields[i]];
                        while e.fields[i].2 && i + 1 < e.fields.len() && e.fields[i + 1].2 && row.len() < 3 {
                            i += 1;
                            row.push(&e.fields[i]);
                        }
                        i += 1;
                        let col_w = (text_w - 8.0 * (row.len() as f32 - 1.0)) / row.len() as f32;
                        row_top(ui, |ui| {
                            for (name, value, _) in row {
                                ui.vertical(|ui| {
                                    ui.set_width(col_w);
                                    ui.label(RichText::new(name).font(fh(14.0)).color(pal.header));
                                    let cx = Cx { client: c, guild, key: &m.id, size: 14.0, color: pal.text, allow_jumbo: false, inline_only: false };
                                    let blocks = markup::parse(value, &cx);
                                    markup::show_blocks(ui, &blocks, col_w, &m.id, acts, c);
                                });
                            }
                        });
                    }
                }
            });
            if has_thumb {
                if let Some((url, w, h)) = &e.thumbnail {
                    ui.add_space(16.0);
                    let s = fit(*w, *h, 80.0, 80.0);
                    let (r, resp) = ui.allocate_exact_size(s, Sense::click());
                    egui::Image::new(proxied(url, 160, 160)).corner_radius(4.0).paint_at(ui, r);
                    if resp.clicked() {
                        acts.push(Action::OpenModal(Modal::Image { url: url.clone(), filename: "image".into(), zoom: 1.0, offset: Vec2::ZERO, avatar: false }));
                    }
                }
            }
        });
        // Big media
        let media = e.image.as_ref().or(if !has_thumb { e.thumbnail.as_ref() } else { None });
        if let Some((url, w, h)) = media {
            let r = image_box(ui, c, &m.id, url, url, *w, *h, max_w - 32.0, nsfw, acts);
            if yt.is_some() || e.kind == "video" {
                let center = r.rect.center();
                ui.painter().circle_filled(center, 24.0, Color32::from_black_alpha(180));
                icons::paint(ui.painter(), Rect::from_center_size(center + vec2(2.0, 0.0), Vec2::splat(24.0)), Icon::Play, Color32::WHITE);
            }
            if let (Some(id), true) = (&yt, c.on("Dearrow") && c.dearrow.contains_key(yt.as_deref().unwrap_or(""))) {
                let b = Rect::from_min_size(r.rect.right_top() + vec2(-36.0, 8.0), Vec2::splat(28.0));
                ui.painter().rect_filled(b, 4.0, Color32::from_black_alpha(160));
                icons::paint(ui.painter(), b.shrink(5.0), Icon::Eye, Color32::WHITE);
                let br = ui.interact(b, ui.id().with(("dearrow", id)), Sense::click()).on_hover_text("Toggle DeArrow title");
                if br.clicked() {
                    acts.push(Action::ToggleDearrow(id.clone()));
                }
            }
        }
        if let Some(ft) = &e.footer {
            ui.label(RichText::new(ft).font(f(12.0)).color(pal.secondary));
        }
    });
    let r = resp.response.rect;
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(4.0, r.height())), egui::CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, bar);
}

fn linked_message(ui: &mut Ui, c: &Client, url: &str, channel_id: &str, message_id: &str, width: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let key = format!("link:{message_id}");
    let Some(found) = c.linked.get(&key) else {
        acts.push(Action::FetchOnce(
            key.clone(),
            Command::FetchMessage { key, channel_id: channel_id.to_owned(), message_id: message_id.to_owned() },
        ));
        return;
    };
    let Some(lm) = found else { return };
    let frame = egui::Frame::new().fill(pal.sidebar).corner_radius(4).inner_margin(egui::Margin { left: 16, right: 16, top: 10, bottom: 12 });
    let resp = frame.show(ui, |ui| {
        ui.set_max_width(width.min(516.0) - 32.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            paint_image(ui, r, 10.0, Some(&lm.author.avatar_url_sized(40, false)), lm.author.display_name(), pal.selected);
            ui.label(RichText::new(c.author_name(&lm.author, lm.nick.as_deref())).font(fm(14.0)).color(pal.header));
            ui.label(RichText::new(format_stamp(&lm.timestamp)).font(f(11.0)).color(pal.muted));
        });
        let cx = Cx { client: c, guild: None, key: &lm.id, size: 14.0, color: pal.text, allow_jumbo: false, inline_only: false };
        let blocks = markup::parse(&lm.content, &cx);
        markup::show_blocks(ui, &blocks, width.min(516.0) - 32.0, &lm.id, acts, c);
        if !lm.attachments.is_empty() {
            ui.label(RichText::new(format!("{} attachment(s)", lm.attachments.len())).font(f(12.0)).color(pal.muted));
        }
        if ui.link(RichText::new("Jump to message").font(f(12.0))).clicked() {
            acts.push(Action::OpenUrl(url.to_owned()));
        }
    });
    let r = resp.response.rect;
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(4.0, r.height())), egui::CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, pal.grey);
}

fn reactions(ui: &mut Ui, c: &Client, m: &Message, acts: &mut Vec<Action>) {
    let pal = p();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for r in &m.reactions {
            let key = (m.id.clone(), r.emoji.api_form());
            let who = if c.on("WhoReacted") { c.reactors.get(&key) } else { None };
            let count = r.count.to_string();
            let tw = text_width(ui.ctx(), &count, fm(14.0));
            let faces = who.map(|w| w.len().min(3)).unwrap_or(0) as f32;
            let w = 8.0 + 16.0 + 6.0 + tw + 8.0 + if faces > 0.0 { faces * 12.0 + 8.0 } else { 0.0 };
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
            let (bg, border) = if r.me {
                (pal.accent.gamma_multiply(0.15), pal.accent)
            } else if resp.hovered() {
                (pal.hover, pal.grey)
            } else {
                (pal.sidebar, Color32::TRANSPARENT)
            };
            ui.painter().rect_filled(rect, 8.0, bg);
            ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
            let er = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), Vec2::splat(16.0));
            let url = r.emoji.image_url().unwrap_or_else(|| twemoji_url(&r.emoji.name));
            if ui.is_rect_visible(er) {
                egui::Image::new(url).paint_at(ui, er);
            }
            let tc = if r.me { pal.mention_text } else { pal.secondary };
            ui.painter().text(pos2(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, &count, fm(14.0), tc);
            if let Some(list) = who {
                let mut x = rect.left() + 30.0 + tw + 8.0;
                for u in list.iter().take(3) {
                    let ar = Rect::from_center_size(pos2(x + 8.0, rect.center().y), Vec2::splat(16.0));
                    ui.painter().circle_filled(ar.center(), 9.0, bg);
                    paint_image(ui, ar, 8.0, Some(&u.avatar_url_sized(32, false)), u.display_name(), pal.selected);
                    x += 12.0;
                }
            }
            if resp.hovered() {
                if c.on("WhoReacted") && who.is_none() {
                    acts.push(Action::FetchOnce(
                        format!("reactors:{}:{}", m.id, r.emoji.api_form()),
                        Command::FetchReactors { channel_id: m.channel_id.clone(), message_id: m.id.clone(), emoji: r.emoji.api_form() },
                    ));
                }
                let name = if r.emoji.id.is_some() { format!(":{}:", r.emoji.name) } else { r.emoji.name.clone() };
                let tip = match who {
                    Some(list) if !list.is_empty() => {
                        let names: Vec<String> = list.iter().take(6).map(|u| c.display_name(u, None)).collect();
                        let more = list.len().saturating_sub(6);
                        if more > 0 { format!("{} and {more} others reacted with {name}", names.join(", ")) } else { format!("{} reacted with {name}", names.join(", ")) }
                    }
                    _ => format!("{} reacted with {name}", r.count),
                };
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new(("react", &m.id, r.emoji.api_form())), egui::PopupAnchor::Pointer)
                    .show(|ui| ui.label(tip));
            }
            if resp.clicked() {
                acts.push(Action::React { channel_id: m.channel_id.clone(), message_id: m.id.clone(), emoji: r.emoji.api_form(), add: !r.me });
            }
            if resp.secondary_clicked() && c.on("CopyEmojiMarkdown") {
                acts.push(Action::Copy(r.emoji.markdown(), "emoji markdown"));
            }
        }
        // Add reaction
        let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 26.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 8.0, pal.sidebar);
            icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(18.0)), Icon::AddReaction, pal.secondary);
        }
        if resp.clicked() {
            acts.push(Action::OpenEmojiPicker { target: PickerTarget::Reaction, message: Some((m.channel_id.clone(), m.id.clone())), anchor: rect.left_top() });
        }
    });
}

/// Floating hover toolbar at the top-right of a message.
fn hover_bar(ui: &mut Ui, c: &Client, m: &Message, row: Rect, row_id: egui::Id, own: bool, acts: &mut Vec<Action>) {
    let pal = p();
    let show_all = c.on("ShowAllMessageButtons") || ui.input(|i| i.modifiers.shift);
    let mut items: Vec<(Option<Icon>, Option<String>, &'static str)> = Vec::new();
    let qr = &c.settings.options.quick_reactions;
    let n_quick = if c.on("MoreQuickReactions") { qr.len().min(6) } else { 3 };
    for e in qr.iter().take(n_quick) {
        items.push((None, Some(e.clone()), "react"));
    }
    items.push((Some(Icon::AddReaction), None, "Add Reaction"));
    if own {
        items.push((Some(Icon::Pencil), None, "Edit"));
    }
    items.push((Some(Icon::Reply), None, "Reply"));
    if c.on("QuickMention") && !own {
        items.push((Some(Icon::At), None, "Mention"));
    }
    if c.on("Translate") && !m.content.is_empty() {
        items.push((Some(Icon::Translate), None, "Translate"));
    }
    if show_all {
        if !m.content.is_empty() {
            items.push((Some(Icon::Copy), None, "Copy Text"));
        }
        items.push((Some(Icon::Link), None, "Copy Message Link"));
        if c.on("ViewRaw") {
            items.push((Some(Icon::File), None, "View Raw"));
        }
        if own {
            items.push((Some(Icon::Trash), None, "Delete Message"));
        }
    }
    items.push((Some(Icon::Dots), None, "More"));

    let bw = 32.0;
    let w = items.len() as f32 * bw + 4.0;
    let bar = Rect::from_min_size(pos2(row.right() - 14.0 - w, row.top() - 16.0), vec2(w, 36.0));
    let bar = if bar.top() < ui.clip_rect().top() { bar.translate(vec2(0.0, ui.clip_rect().top() - bar.top())) } else { bar };
    // One foreground area holds the whole bar, so its buttons draw above its background.
    let clip = ui.clip_rect();
    let results: Vec<(egui::Response, Rect, Option<String>, &'static str)> = egui::Area::new(row_id.with("bar"))
        .order(egui::Order::Middle)
        .fixed_pos(bar.min)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(clip.expand2(vec2(0.0, 20.0)));
            ui.painter().rect_filled(bar.expand(1.0), 8.0, pal.divider);
            ui.painter().rect_filled(bar, 8.0, pal.chat);
            let mut out = Vec::new();
            let mut x = bar.left() + 2.0;
            for (icon, emoji, tip) in items {
                let r = Rect::from_min_size(pos2(x, bar.top() + 2.0), vec2(bw, 32.0));
                x += bw;
                let resp = ui.interact(r, row_id.with(("barbtn", tip, emoji.clone())), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r.shrink(1.0), 4.0, pal.hover);
                }
                match (&icon, &emoji) {
                    (Some(ic), _) => {
                        let col = if tip == "Delete Message" && resp.hovered() { pal.red } else if resp.hovered() { pal.header } else { pal.secondary };
                        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(20.0)), *ic, col);
                    }
                    (None, Some(e)) => {
                        egui::Image::new(twemoji_url(e)).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(20.0)));
                    }
                    _ => {}
                }
                out.push((resp, r, emoji, tip));
            }
            ui.allocate_rect(bar, Sense::hover());
            out
        })
        .inner;
    for (resp, r, emoji, tip) in results {
        let resp = if tip == "react" { resp.on_hover_text(format!("React with {}", emoji.clone().unwrap_or_default())) } else { resp.on_hover_text(tip) };
        if tip == "More" {
            egui::Popup::menu(&resp).id(row_id.with("more-menu")).show(|ui| super::popups::message_menu(ui, c, m, acts));
            continue;
        }
        if !resp.clicked() {
            continue;
        }
        match tip {
            "react" => acts.push(Action::React { channel_id: m.channel_id.clone(), message_id: m.id.clone(), emoji: emoji.unwrap_or_default(), add: true }),
            "Add Reaction" => acts.push(Action::OpenEmojiPicker { target: PickerTarget::Reaction, message: Some((m.channel_id.clone(), m.id.clone())), anchor: r.left_bottom() }),
            "Edit" => acts.push(Action::StartEdit(m.clone())),
            "Reply" => acts.push(Action::Reply(m.clone())),
            "Mention" => acts.push(Action::Mention(m.author.id.clone())),
            "Translate" => acts.push(Action::Translate(m.clone())),
            "Copy Text" => acts.push(Action::Copy(m.content.clone(), "text")),
            "Copy Message Link" => acts.push(Action::Copy(message_link(m), "message link")),
            "View Raw" => acts.push(Action::ViewRaw(m.clone())),
            "Delete Message" => acts.push(Action::Delete { channel_id: m.channel_id.clone(), message_id: m.id.clone() }),
            _ => {}
        }
    }
}

pub fn message_link(m: &Message) -> String {
    format!("https://discord.com/channels/{}/{}/{}", m.guild_id.as_deref().unwrap_or("@me"), m.channel_id, m.id)
}

// ---------------------------------------------------------------------------
// Message box
// ---------------------------------------------------------------------------

pub fn composer(ui: &mut Ui, c: &mut Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    let cid = ch.id.clone();
    let title = if ch.guild_id.is_some() { format!("#{}", ch.name) } else { format!("@{}", c.dm_title(ch)) };
    let mut draft = c.drafts.remove(&cid).unwrap_or_default();
    let id = ui.id().with(("composer", &cid));
    let focused = ui.memory(|m| m.has_focus(id));
    let editing_any = c.editing.is_some();

    // Suggestions (emoji, mentions, channels, slash commands) take the arrow keys,
    // Tab and Enter while they're showing.
    let cursor = egui::TextEdit::load_state(ui.ctx(), id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| draft.text.char_indices().nth(r.primary.index.0).map_or(draft.text.len(), |(b, _)| b))
        .unwrap_or(draft.text.len());
    let mut popup = if focused && !editing_any { super::suggest::compute(c, ch, &draft.text, cursor) } else { None };
    match &popup {
        Some(pop) if c.suggest_dismissed.as_deref() == Some(pop.key.as_str()) => popup = None,
        Some(_) => {}
        None => c.suggest_dismissed = None,
    }
    let last_key = ui.data(|d| d.get_temp::<String>(id.with("suggest-key")));
    let key_now = popup.as_ref().map(|p| p.key.clone());
    if last_key != key_now {
        c.suggest_sel = 0;
        ui.data_mut(|d| d.insert_temp(id.with("suggest-key"), key_now.unwrap_or_default()));
    }
    let mut pick: Option<usize> = None;
    if let Some(pop) = popup.as_ref().filter(|p| !p.items.is_empty()) {
        let n = pop.items.len();
        c.suggest_sel = c.suggest_sel.min(n - 1);
        let (up, down, tab, ent, esc) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Tab),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if up {
            c.suggest_sel = (c.suggest_sel + n - 1) % n;
        }
        if down {
            c.suggest_sel = (c.suggest_sel + 1) % n;
        }
        if tab || ent {
            pick = Some(c.suggest_sel);
        }
        if esc {
            c.suggest_dismissed = Some(pop.key.clone());
        }
    }
    if c.autocomplete.as_ref().is_some_and(|a| !a.sent) {
        ui.ctx().request_repaint_after(Duration::from_millis(300));
    }
    if let (Some(i), Some(pop)) = (pick, &popup) {
        apply_pick(ui.ctx(), id, c, &mut draft.text, pop, i);
        popup = None;
    }
    let enter = focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));

    // Detached history bar
    if c.logs.get(&cid).is_some_and(|l| l.detached) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
        let r = r.shrink2(vec2(16.0, 0.0));
        ui.painter().rect_filled(r, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, pal.accent.gamma_multiply(0.9));
        ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "You're viewing older messages", fm(14.0), Color32::WHITE);
        ui.painter().text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "Jump To Present", fh(14.0), Color32::WHITE);
        if resp.clicked() {
            acts.push(Action::JumpToPresent);
        }
    }

    let margin = 16.0;
    let full_w = ui.available_width();

    // Reply bar
    if let Some(r) = draft.reply.clone() {
        let (rect, _) = ui.allocate_exact_size(vec2(full_w, 34.0), Sense::hover());
        let rect = Rect::from_min_max(pos2(rect.left() + margin, rect.top()), pos2(rect.right() - margin, rect.bottom() + 8.0));
        ui.painter().rect_filled(rect, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, pal.sidebar);
        let cy = rect.top() + 17.0;
        let pre = "Replying to ";
        let pw = text_fit(ui.painter(), pos2(rect.left() + 16.0, cy), Align2::LEFT_CENTER, pre, f(14.0), pal.secondary, 200.0);
        text_fit(ui.painter(), pos2(rect.left() + 16.0 + pw, cy), Align2::LEFT_CENTER, &r.author_name, fh(14.0), pal.text, 300.0);
        // @ON toggle
        let tr = Rect::from_center_size(pos2(rect.right() - 76.0, cy), vec2(56.0, 22.0));
        let tresp = ui.interact(tr, id.with("ping"), Sense::click()).on_hover_text("Click to toggle mentioning the author");
        let ping_col = if r.ping { pal.link } else { pal.muted };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(tr.left() + 10.0, cy), Vec2::splat(16.0)), Icon::At, ping_col);
        ui.painter().text(pos2(tr.left() + 22.0, cy), Align2::LEFT_CENTER, if r.ping { "ON" } else { "OFF" }, fh(12.0), ping_col);
        if tresp.clicked() {
            if let Some(rr) = &mut draft.reply {
                rr.ping = !rr.ping;
            }
        }
        let cr = Rect::from_center_size(pos2(rect.right() - 22.0, cy), Vec2::splat(18.0));
        let cresp = ui.interact(cr, id.with("cancel-reply"), Sense::click());
        ui.painter().circle_filled(cr.center(), 9.0, if cresp.hovered() { pal.text } else { pal.secondary });
        icons::paint(ui.painter(), cr.shrink(5.0), Icon::Close, pal.sidebar);
        if cresp.clicked() || (focused && ui.input(|i| i.key_pressed(Key::Escape))) {
            draft.reply = None;
            acts.push(Action::QuickReply(None));
        }
    }

    // Attachment tray
    if !draft.files.is_empty() {
        let mut remove = None;
        egui::Frame::new().fill(pal.input).inner_margin(egui::Margin::symmetric(16, 12)).outer_margin(egui::Margin::symmetric(16, 0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, f_) in draft.files.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(vec2(180.0, 180.0), Sense::hover());
                    ui.painter().rect_filled(r, 4.0, pal.sidebar);
                    icons::paint(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 16.0), Vec2::splat(56.0)), Icon::File, pal.accent);
                    let name = if c.on("AnonymiseFileNames") { format!("{} (name hidden)", f_.name) } else { f_.name.clone() };
                    text_fit(ui.painter(), pos2(r.left() + 8.0, r.bottom() - 30.0), Align2::LEFT_CENTER, &name, f(14.0), pal.text, 164.0);
                    ui.painter().text(pos2(r.left() + 8.0, r.bottom() - 12.0), Align2::LEFT_CENTER, human_size(f_.bytes.len() as u64), f(12.0), pal.muted);
                    let del = Rect::from_min_size(pos2(r.right() - 30.0, r.top() + 4.0), Vec2::splat(26.0));
                    let dr = ui.interact(del, id.with(("rm", i)), Sense::click()).on_hover_text("Remove");
                    ui.painter().rect_filled(del, 4.0, pal.chat);
                    icons::paint(ui.painter(), del.shrink(5.0), Icon::Trash, if dr.hovered() { pal.red } else { pal.secondary });
                    if dr.clicked() {
                        remove = Some(i);
                    }
                }
            });
        });
        if let Some(i) = remove {
            draft.files.remove(i);
        }
    }

    // Preview (PreviewMessage)
    if c.preview_open && c.on("PreviewMessage") && !draft.text.trim().is_empty() {
        egui::Frame::new().fill(pal.message_hover).inner_margin(egui::Margin::symmetric(16, 8)).outer_margin(egui::Margin::symmetric(16, 0)).corner_radius(4).show(ui, |ui| {
            ui.label(RichText::new("PREVIEW").font(fh(11.0)).color(pal.muted));
            let text = c.transform_outgoing(&draft.text);
            let cx = Cx { client: c, guild: ch.guild_id.as_deref().and_then(|g| c.guild(g)), key: "preview", size: 16.0, color: pal.text, allow_jumbo: true, inline_only: false };
            let blocks = markup::parse(&text, &cx);
            markup::show_blocks(ui, &blocks, full_w - 64.0, "preview", acts, c);
        });
        ui.add_space(4.0);
    }

    // The input itself
    let top_flat = draft.reply.is_some();
    let radius = if top_flat { egui::CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 } } else { egui::CornerRadius::same(8) };
    let mut changed = false;
    let mut input_rect = Rect::NOTHING;
    ui.horizontal(|ui| {
        ui.add_space(margin);
        let frame = egui::Frame::new().fill(pal.input).corner_radius(radius).inner_margin(egui::Margin { left: 0, right: 8, top: 0, bottom: 0 });
        let r = frame.show(ui, |ui| {
            ui.set_width(full_w - margin * 2.0 - 8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Upload button
                let (pr, presp) = ui.allocate_exact_size(vec2(56.0, 44.0), Sense::click());
                let pc = Rect::from_center_size(pr.center(), Vec2::splat(24.0));
                ui.painter().circle_filled(pc.center(), 12.0, if presp.hovered() { pal.header } else { pal.secondary });
                icons::paint(ui.painter(), pc.shrink(6.0), Icon::Plus, pal.input);
                let presp = presp.on_hover_text("Upload a file");
                if presp.clicked() {
                    acts.push(Action::PickFiles);
                }
                presp.context_menu(|ui| {
                    if super::popups::menu_item(ui, "Upload a File", Some(Icon::Upload), false) {
                        acts.push(Action::PickFiles);
                        ui.close();
                    }
                });

                let mut right_buttons: Vec<(Icon, &'static str, bool)> = Vec::new();
                if c.on("SilentMessageToggle") {
                    right_buttons.push((if draft.silent { Icon::BellOff } else { Icon::Bell }, "Toggle silent message", draft.silent));
                }
                if c.on("SilentTyping") {
                    right_buttons.push((Icon::Keyboard, "Silent typing is on", true));
                }
                if c.on("PreviewMessage") {
                    right_buttons.push((Icon::Eye, "Preview message", c.preview_open));
                }
                right_buttons.push((Icon::Smiley, "Select emoji", false));
                let rb_w = right_buttons.len() as f32 * 40.0;
                let te_w = ui.available_width() - rb_w;
                let hint = format!("Message {title}");
                let resp = ui.add_sized(
                    vec2(te_w, 44.0),
                    egui::TextEdit::multiline(&mut draft.text)
                        .id(id)
                        .hint_text(RichText::new(hint).color(pal.muted).font(f(16.0)))
                        .desired_rows(1)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::symmetric(0, 11))
                        .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                        .font(f(16.0)),
                );
                changed = resp.changed();
                if !editing_any && !focused && c.popout.is_none() && c.modal.is_none() && c.emoji_picker.is_none() && c.settings_open.is_none() {
                    // Typing anywhere focuses the box, like Discord.
                    let typed = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_))));
                    if (typed || ui.memory(|m| m.focused().is_none())) && !egui::Popup::is_any_open(ui.ctx()) {
                        resp.request_focus();
                    }
                }
                for (icon, tip, active) in right_buttons {
                    let (br, bresp) = ui.allocate_exact_size(vec2(40.0, 44.0), Sense::click());
                    let col = if active { pal.header } else if bresp.hovered() { pal.text } else { pal.secondary };
                    icons::paint(ui.painter(), Rect::from_center_size(br.center(), Vec2::splat(24.0)), icon, col);
                    let bresp = bresp.on_hover_text(tip);
                    if bresp.clicked() {
                        match icon {
                            Icon::Bell | Icon::BellOff => draft.silent = !draft.silent,
                            Icon::Eye => acts.push(Action::TogglePreview),
                            Icon::Smiley => acts.push(Action::OpenEmojiPicker { target: PickerTarget::Composer, message: None, anchor: br.left_top() }),
                            Icon::Keyboard => acts.push(Action::SetPlugin("SilentTyping".into(), false)),
                            _ => {}
                        }
                    }
                }
            });
        });
        input_rect = r.response.rect;
    });

    if let Some(pop) = &popup {
        if !pop.items.is_empty() || !pop.options.is_empty() {
            let (clicked, hovered) = super::suggest::show(ui, pop, c.suggest_sel, input_rect);
            if let Some(h) = hovered {
                c.suggest_sel = h;
            }
            if let Some(i) = clicked {
                apply_pick(ui.ctx(), id, c, &mut draft.text, pop, i);
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    // Character counter
    if c.on("CharacterCounter") && !draft.text.is_empty() {
        let n = draft.text.chars().count();
        let col = if n > 2000 { pal.red } else if n > 1800 { pal.yellow } else { pal.muted };
        ui.painter().text(input_rect.right_bottom() - vec2(10.0, 4.0), Align2::RIGHT_BOTTOM, format!("{n}/2000"), f(11.0), col);
    }

    // Keys
    if focused {
        let (up, down, ctrl) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.modifiers.ctrl));
        if ctrl && c.on("QuickReply") && (up || down) {
            let total = c.logs.get(&cid).map(|l| l.messages.iter().filter(|m| !m.deleted).count()).unwrap_or(0);
            let next = match (c.quick_reply, up) {
                (None, true) => Some(0),
                (Some(n), true) => Some((n + 1).min(total.saturating_sub(1))),
                (Some(0), false) | (None, false) => None,
                (Some(n), false) => Some(n - 1),
            };
            match next.and_then(|n| c.logs.get(&cid).and_then(|l| l.messages.iter().rev().filter(|m| !m.deleted).nth(n))) {
                Some(m) => {
                    let ping = !c.on("NoReplyMention") && m.author.id != c.me_id();
                    draft.reply = Some(ReplyTarget { message_id: m.id.clone(), author_id: m.author.id.clone(), author_name: c.display_name(&m.author, m.nick.as_deref()), ping });
                    acts.push(Action::QuickReply(next));
                }
                None => {
                    draft.reply = None;
                    acts.push(Action::QuickReply(None));
                }
            }
        } else if up && draft.text.is_empty() && !ctrl {
            let me = c.me_id().to_owned();
            if let Some(m) = c.logs.get(&cid).and_then(|l| l.messages.iter().rev().find(|m| m.author.id == me && !m.deleted && m.kind == 0)) {
                acts.push(Action::StartEdit(m.clone()));
            }
        }
    }

    let send_now = enter && (!draft.text.trim().is_empty() || !draft.files.is_empty());
    let typed = changed && !draft.text.is_empty();
    c.drafts.insert(cid.clone(), draft);
    if send_now {
        acts.push(Action::SendDraft(cid.clone()));
    } else if typed {
        acts.push(Action::Typing(cid.clone()));
    }

    typing_line(ui, c, &cid);
}

/// Put a suggestion into the message box and move the cursor after it.
fn apply_pick(ctx: &egui::Context, id: egui::Id, c: &mut Client, text: &mut String, pop: &super::suggest::Popup, i: usize) {
    let Some(it) = pop.items.get(i) else { return };
    if pop.end > text.len() || pop.start > pop.end {
        return;
    }
    text.replace_range(pop.start..pop.end, &it.insert);
    let ci = text[..pop.start + it.insert.len()].chars().count();
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(ci))));
    st.store(ctx, id);
    if let Some((opt, shown, v)) = &it.remember {
        c.ac_values.insert((opt.clone(), shown.clone()), v.clone());
    }
}

fn typing_line(ui: &mut Ui, c: &Client, cid: &str) {
    let pal = p();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    // A slash command or button press waiting on the bot.
    if let Some(pend) = c.pending_cmds.values().find(|x| x.channel_id == cid) {
        let t = ui.input(|i| i.time);
        let dots = ".".repeat(1 + (t * 3.0) as usize % 3);
        let label = pend.label.trim_end_matches('…');
        ui.painter().text(pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, format!("{label}{dots}"), fm(12.0), pal.secondary);
        ui.ctx().request_repaint_after(Duration::from_millis(150));
        return;
    }
    let me = c.me_id();
    let list: Vec<&(String, String, std::time::Instant)> = c
        .typing
        .get(cid)
        .map(|l| l.iter().filter(|(id, _, _)| id != me && !c.is_blocked(id)).collect())
        .unwrap_or_default();
    if list.is_empty() {
        return;
    }
    let cy = rect.center().y;
    let mut x = rect.left() + 16.0;
    // Dots
    let t = ui.input(|i| i.time);
    let animate = !c.on("NoTypingAnimation");
    for i in 0..3 {
        let phase = if animate { ((t * 4.0 - i as f64 * 0.6).sin() * 0.5 + 0.5) as f32 } else { 1.0 };
        let col = pal.header.gamma_multiply(0.4 + 0.6 * phase);
        ui.painter().circle_filled(pos2(x + 4.0 + i as f32 * 7.0, cy), 2.6, col);
    }
    if animate {
        ui.ctx().request_repaint_after(Duration::from_millis(80));
    }
    x += 28.0;
    let tweaks = c.on("TypingTweaks");
    let guild = c.current_guild();
    let names: Vec<(String, String, Color32)> = list
        .iter()
        .map(|(id, name, _)| {
            let col = if tweaks { guild.and_then(|_| None).unwrap_or(pal.header) } else { pal.header };
            (id.clone(), name.clone(), col)
        })
        .collect();
    if names.len() > 3 {
        ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, "Several people are typing…", fm(12.0), pal.text);
        return;
    }
    for (i, (id, name, col)) in names.iter().enumerate() {
        if tweaks {
            if let Some(u) = c.users.get(id) {
                let r = Rect::from_center_size(pos2(x + 7.0, cy), Vec2::splat(14.0));
                paint_image(ui, r, 7.0, Some(&u.avatar_url_sized(32, false)), name, pal.selected);
                x += 18.0;
            }
        }
        x += text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, name, fh(12.0), *col, 200.0);
        let sep = if i + 2 == names.len() { " and " } else if i + 1 < names.len() { ", " } else { "" };
        if !sep.is_empty() {
            x += text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, sep, f(12.0), pal.text, 60.0);
        }
    }
    let verb = if names.len() == 1 { " is typing…" } else { " are typing…" };
    ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, verb, f(12.0), pal.text);
}

/// Files dropped onto the window.
pub fn dropped_files(ctx: &egui::Context) -> Vec<Upload> {
    ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f_| {
                let bytes = f_.bytes().ok()?;
                let name = f_.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
                Some(Upload { name, bytes })
            })
            .collect()
    })
}

#[allow(dead_code)]
fn unused(_: Pos2) {}

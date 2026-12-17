//! The chat column: channel header, message list and message box.

use super::client::{Action, Client, Modal, PickerTab, PickerTarget, ReplyTarget, message_link_ids};
use super::icons::{self, Icon};
use super::markup::{self, Cx};
use super::net::Do;
use super::state::Popover;
use super::widgets::*;
use crate::backend::{Command, Upload};
use crate::model::*;
use crate::theme::p;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Key, Modifiers, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, UiBuilder,
    Vec2, pos2, vec2,
};
use std::time::Duration;

pub const HEADER_H: f32 = 49.0;

/// Channel header bar. `side` is the one on a thread opened beside the chat.
pub fn header(ui: &mut Ui, rect: Rect, c: &Client, ch: &Channel, side: bool, acts: &mut Vec<Action>) {
    let pal = p();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, pal.chat);
    painter.line_segment([pos2(rect.left(), rect.bottom() - 0.5), pos2(rect.right(), rect.bottom() - 0.5)], Stroke::new(1.0, tint(0.122)));
    let cy = rect.top() + 24.0;
    let is_dm = ch.guild_id.is_none();
    let guild = ch.guild_id.as_deref().and_then(|g| c.guild(g));

    // The search box sits at the far right of a full-width header.
    let search_w = if side || rect.width() < 560.0 {
        0.0
    } else if rect.width() < 760.0 {
        144.0
    } else {
        240.0
    };
    if search_w > 0.0 {
        search_box(ui, Rect::from_min_size(pos2(rect.right() - 8.0 - search_w, cy - 16.0), vec2(search_w, 32.0)), c, acts);
    }

    // Buttons, from the right edge in.
    let mut right = rect.right() - 8.0 - if search_w > 0.0 { search_w + 8.0 } else { 0.0 };
    let mut btn = |ui: &mut Ui, icon: Icon, tip: &str, active: bool| -> egui::Response {
        let r = Rect::from_min_size(pos2(right - 32.0, cy - 16.0), Vec2::splat(32.0));
        right -= 40.0;
        let resp = ui.interact(r, ui.id().with(("hdr", &ch.id, tip)), Sense::click());
        let col = if active { pal.header } else if resp.hovered() { pal.secondary } else { pal.muted };
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(20.0)), icon, col);
        resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand)
    };
    let shown = |what: &str| match &c.more.popover {
        Some(Popover::Pins { channel_id, .. }) => what == "pins" && *channel_id == ch.id,
        Some(Popover::Threads { channel_id, .. }) => what == "threads" && *channel_id == ch.id,
        Some(Popover::Notify { channel_id, .. }) => what == "notify" && *channel_id == ch.id,
        _ => false,
    };
    let toggle = |what: &str, p: Popover| Action::Do(if shown(what) { Do::ClosePopover } else { Do::Popover(p) });
    let id = || ch.id.clone();

    if side && btn(ui, Icon::Close, "Close", false).clicked() {
        acts.push(Action::Do(Do::CloseSide));
    }
    if ch.is_thread() {
        let r = btn(ui, Icon::Dots, "More", false);
        if c.demo && ui.data(|d| d.get_temp::<&'static str>(egui::Id::new("demo-open"))) == Some("thread-menu") {
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&r));
        }
        egui::Popup::menu(&r).show(|ui| super::popups::channel_menu(ui, c, ch, acts));
    }
    if !side && !ch.is_forum() && ch.kind != CH_GROUP_DM {
        let (icon, what) = if ch.kind == CH_DM { (Icon::Person, "User Profile") } else { (Icon::People, "Member List") };
        let tip = format!("{} {what}", if c.show_members { "Hide" } else { "Show" });
        if btn(ui, icon, &tip, c.show_members).clicked() {
            acts.push(Action::ToggleMembers);
        }
    }
    if !ch.is_forum() {
        let r = btn(ui, Icon::Pin, "Pinned Messages", shown("pins"));
        if r.clicked() {
            acts.push(toggle("pins", Popover::Pins { channel_id: id(), anchor: r.rect.right_bottom() }));
        }
    }
    if !is_dm {
        let quiet = c.channel_muted(&ch.id) || c.notify_level(ch) == 2;
        let r = btn(ui, if quiet { Icon::BellOff } else { Icon::Bell }, "Notification Settings", shown("notify"));
        if r.clicked() {
            acts.push(toggle("notify", Popover::Notify { channel_id: id(), anchor: r.rect.right_bottom() }));
        }
        if !side && matches!(ch.kind, CH_TEXT | CH_ANNOUNCEMENT) {
            let r = btn(ui, Icon::Thread, "Threads", shown("threads"));
            if r.clicked() {
                acts.push(toggle("threads", Popover::Threads { channel_id: id(), search: String::new(), anchor: r.rect.right_bottom() }));
            }
        }
    }
    if !side && is_dm {
        let ongoing = c.more.calls.contains_key(&ch.id);
        let mine = c.voice.as_ref().is_some_and(|v| v.channel_id == ch.id);
        if !mine && btn(ui, Icon::Phone, if ongoing { "Join Call" } else { "Start Voice Call" }, ongoing).clicked() {
            acts.push(Action::Do(Do::Call(ch.id.clone())));
        }
    }
    if !side && c.on("JumpToTop") && !ch.is_forum() && btn(ui, Icon::ArrowUp, "Jump to first message", false).clicked() {
        acts.push(Action::JumpToStart(ch.id.clone()));
    }
    let end = right;

    // Name on the left
    let mut x = rect.left() + 16.0;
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
        // A thread in full view: "# general > thread name"
        let parent = if side { None } else { guild.filter(|_| ch.is_thread()).and_then(|g| g.parent_of(ch)) };
        if let Some(up) = parent {
            icons::paint(&painter, Rect::from_center_size(pos2(x + 9.0, cy), Vec2::splat(20.0)), channel_icon(up, true), pal.channel);
            x += 28.0;
            let w = text_width(ui.ctx(), &up.name, fm(16.0)).min(200.0);
            let r = Rect::from_min_size(pos2(x, cy - 12.0), vec2(w, 24.0));
            let resp = ui.interact(r, ui.id().with(("hdr-up", &ch.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            text_fit(&painter, pos2(x, cy), Align2::LEFT_CENTER, &up.name, fm(16.0), if resp.hovered() { pal.header } else { pal.text }, 200.0);
            if resp.clicked() {
                acts.push(Action::SelectChannel(up.id.clone()));
            }
            x += w + 8.0;
            icons::paint(&painter, Rect::from_center_size(pos2(x + 5.0, cy), Vec2::splat(12.0)), Icon::ChevronRight, pal.muted);
            x += 18.0;
        }
        icons::paint(&painter, Rect::from_center_size(pos2(x + 9.0, cy), Vec2::splat(20.0)), channel_icon(ch, true), pal.channel);
        x += 28.0;
    }
    let title = if is_dm { c.dm_title(ch) } else { ch.name.clone() };
    x += text_fit(&painter, pos2(x, cy), Align2::LEFT_CENTER, &title, fm(16.0), pal.header, (end - x - 8.0).clamp(20.0, 420.0)) + 8.0;
    if ch.kind == CH_DM && ch.recipients.first().is_some_and(|u| u.bot) {
        x += tag(&painter, pos2(x, cy), "APP") + 8.0;
    }
    if side || ch.is_thread() || ch.is_forum() {
        return;
    }

    // Topic
    if let Some(topic) = ch.topic.as_deref().filter(|t| !t.is_empty()) {
        let room = end - x - 16.0;
        if room > 60.0 {
            painter.circle_filled(pos2(x + 2.0, cy), 2.0, tint(0.2));
            x += 12.0;
            let preview = markup::plain_preview(topic, c);
            let w = text_fit(&painter, pos2(x, cy), Align2::LEFT_CENTER, &preview, f(14.0), pal.secondary, room - 12.0);
            let r = Rect::from_min_max(pos2(x, rect.top() + 8.0), pos2(x + w, rect.bottom() - 8.0));
            let resp = ui.interact(r, ui.id().with(("topic", &ch.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                acts.push(Action::OpenModal(Modal::Text { title: format!("#{}", ch.name), body: topic.to_owned(), mono: false }));
            }
        }
    } else if ch.kind == CH_DM {
        if let Some(a) = ch.recipients.first().and_then(|u| c.presence(&u.id).activity) {
            text_fit(&painter, pos2(x + 4.0, cy), Align2::LEFT_CENTER, &a, f(14.0), pal.secondary, (end - x - 16.0).max(0.0));
        }
    }
}

/// The search field in the header. Enter runs the search.
fn search_box(ui: &mut Ui, r: Rect, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    let id = egui::Id::new("header-search");
    let focused = ui.memory(|m| m.has_focus(id));
    let border = if focused { pal.accent } else { tint(0.2) };
    ui.painter().rect(r, 8.0, Color32::from_black_alpha(31), Stroke::new(1.0, border), egui::StrokeKind::Inside);
    let mut text = c.more.search.text.clone();
    let field = Rect::from_min_max(pos2(r.left() + 9.0, r.top() + 1.0), pos2(r.right() - 28.0, r.bottom() - 1.0));
    let resp = ui.put(
        field,
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .frame(egui::Frame::NONE)
            .hint_text(RichText::new("Search").color(pal.muted).font(f(14.0)))
            .vertical_align(egui::Align::Center)
            .font(f(14.0)),
    );
    if resp.changed() {
        acts.push(Action::Do(Do::SearchText(text.clone())));
    }
    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !text.trim().is_empty() {
        acts.push(Action::Do(Do::Search { offset: 0, oldest_first: false }));
    }
    let ir = Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), Vec2::splat(16.0));
    if text.is_empty() && !c.more.search.open {
        icons::paint(ui.painter(), ir, Icon::Search, pal.muted);
    } else {
        let x = ui.interact(ir.expand(4.0), id.with("clear"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        icons::paint(ui.painter(), ir, Icon::Close, if x.hovered() { pal.header } else { pal.secondary });
        if x.clicked() {
            acts.push(Action::Do(Do::CloseSearch));
        }
    }
}

pub fn channel_icon(ch: &Channel, visible: bool) -> Icon {
    if !visible {
        return Icon::HashLock;
    }
    match ch.kind {
        CH_VOICE => Icon::Speaker,
        CH_STAGE => Icon::Stage,
        CH_ANNOUNCEMENT => Icon::Megaphone,
        CH_FORUM => Icon::Forum,
        CH_MEDIA => Icon::Image,
        CH_DM | CH_GROUP_DM => Icon::At,
        _ if ch.is_thread() => Icon::Thread,
        _ => {
            let private = ch.overwrites.iter().any(|o| !o.is_member && o.id == ch.guild_id.clone().unwrap_or_default() && o.deny & VIEW_CHANNEL != 0);
            if private { Icon::HashLock } else { Icon::Hash }
        }
    }
}

// ---------------------------------------------------------------------------
// Message list
// ---------------------------------------------------------------------------

/// Messages with the message box under them: the main chat, or a thread beside it.
pub fn column(ui: &mut Ui, rect: Rect, c: &mut Client, ch: &Channel, acts: &mut Vec<Action>) {
    // The box goes first, anchored to the bottom using last frame's height.
    let h_id = egui::Id::new(("composer-h", &ch.id));
    let prev_h: f32 = ui.data(|d| d.get_temp(h_id)).unwrap_or(64.0);
    let top = rect.bottom() - prev_h;
    let area = Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), top + 900.0));
    let mut cui = ui.new_child(UiBuilder::new().id_salt(("box", &ch.id)).max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
    cui.set_clip_rect(rect.intersect(ui.clip_rect()));
    composer(&mut cui, c, ch, acts);
    let used = cui.min_rect().height();
    if (used - prev_h).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(h_id, used));
        ui.ctx().request_discard("composer height changed");
    }
    let msg_r = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - used));
    let mut mui = ui.new_child(UiBuilder::new().id_salt(("list", &ch.id)).max_rect(msg_r).layout(egui::Layout::top_down(egui::Align::Min)));
    mui.set_clip_rect(msg_r.intersect(ui.clip_rect()));
    messages(&mut mui, c, ch, acts);
    // The typing line sits over the last bit of the list.
    let strip = Rect::from_min_max(pos2(msg_r.left(), msg_r.bottom() - 24.0), pos2(msg_r.right() - 12.0, msg_r.bottom()));
    typing_line(ui, c, ch, strip);
}

/// How far past the edges of the view messages are still drawn.
const OVERDRAW: f32 = 600.0;

pub fn messages(ui: &mut Ui, c: &mut Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    let cid = ch.id.clone();
    let view = ui.max_rect();

    // Make sure history is loaded.
    {
        let need = c.logs.get(&cid).is_none_or(|l| !l.loaded && !l.loading);
        if need && !c.demo {
            let log = c.logs.entry(cid.clone()).or_default();
            log.loading = true;
            c.send(Command::LoadMessages { channel_id: cid.clone(), before: None, after: None });
        }
    }
    let (scroll_bottom, scroll_top, fix, old_h, old_off, target) = {
        let log = c.logs.entry(cid.clone()).or_default();
        let target = log.scroll_to.clone().filter(|id| log.messages.iter().any(|m| m.id == *id));
        if target.is_some() {
            log.scroll_to = None;
        }
        let r = (log.scroll_to_bottom, log.scroll_to_top, log.fix_offset, log.content_h, log.offset, target);
        log.scroll_to_bottom = false;
        log.scroll_to_top = false;
        log.fix_offset = false;
        r
    };
    // Writing something yourself means you've caught up.
    let mine_last = c.logs.get(&cid).and_then(|l| l.messages.last()).is_some_and(|m| m.author.id == c.me_id());
    if mine_last && c.more.keep_unread.as_deref() != Some(cid.as_str()) {
        c.more.new_from.remove(&cid);
    }
    let new_from = c.more.new_from.get(&cid).copied();
    let flash = c.more.flash.as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(2)).map(|(id, _)| id.clone());
    if flash.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    let mut editing = c.editing.take();
    let guild = ch.guild_id.as_deref().and_then(|g| c.guild(g));
    let mut area = egui::ScrollArea::vertical().id_salt(("messages", &cid)).auto_shrink(false).stick_to_bottom(true);
    if scroll_bottom && target.is_none() {
        area = area.vertical_scroll_offset(1.0e7);
    } else if scroll_top {
        area = area.vertical_scroll_offset(0.0);
    } else if fix {
        // Keep position after older messages were added above (height grows next frame).
        area = area.vertical_scroll_offset(old_off);
    }

    let log = c.logs.get(&cid);
    let detached = log.is_some_and(|l| l.detached);
    // The red line goes above the first message you haven't read.
    let me = c.me_id();
    let new_at = new_from.and_then(|n| log.and_then(|l| l.messages.iter().position(|m| snowflake(&m.id) > n && m.author.id != me)));
    let mut new_y: Option<f32> = None;
    let out = area.show(ui, |ui| {
        let width = ui.available_width();
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let Some(log) = log else { return };
        let w_key = width.round() as i32;
        if log.reached_start {
            channel_start(ui, c, ch, acts);
        } else {
            placeholders(ui);
        }
        let quick_reply_id = c.quick_reply.and_then(|n| log.messages.iter().rev().filter(|m| !m.deleted).nth(n)).map(|m| m.id.clone());
        let reply_target = c.drafts.get(&cid).and_then(|d| d.reply.as_ref()).map(|r| r.message_id.clone());
        let blocked = |m: &Message| c.is_blocked(&m.author.id);
        let n = log.messages.len();
        let mut i = 0;
        let mut shown_until = 0;
        while i < n {
            let m = &log.messages[i];
            let top = ui.cursor().top();
            if new_at == Some(i) {
                new_y = Some(top);
            }
            // Rows far outside the view only take up their space.
            let hid = ui.id().with(("row-h", &m.id));
            let known = ui.data(|d| d.get_temp::<(i32, f32)>(hid)).filter(|(w, _)| *w == w_key).map(|(_, h)| h);
            let being_edited = matches!(&editing, Some((id, _)) if *id == m.id);
            if let Some(h) = known.filter(|_| !being_edited && !blocked(m)) {
                if top + h < view.top() - OVERDRAW || top > view.bottom() + OVERDRAW {
                    let (r, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
                    if target.as_ref() == Some(&m.id) {
                        ui.scroll_to_rect(r, Some(egui::Align::Center));
                    }
                    i += 1;
                    continue;
                }
            }
            let prev = i.checked_sub(1).map(|k| &log.messages[k]);
            let new_day = prev.is_none_or(|pm| local_day(&pm.timestamp) != local_day(&m.timestamp));
            if new_day || new_at == Some(i) {
                divider(ui, new_day.then(|| long_date(&m.timestamp)), new_at == Some(i));
            }
            if i >= shown_until && blocked(m) {
                let run = log.messages[i..].iter().take_while(|m| blocked(m)).count();
                if c.on("NoBlockedMessages") || !blocked_row(ui, &m.id, run) {
                    i += run;
                    continue;
                }
                shown_until = i + run;
            }
            let group_start = new_day
                || new_at == Some(i)
                || m.is_reply()
                || !matches!(m.kind, 0 | 19)
                || prev.is_none_or(|pm| {
                    pm.author.id != m.author.id || minutes_between(&pm.timestamp, &m.timestamp) > 7 || !matches!(pm.kind, 0 | 19 | 20)
                });
            let edit_text = match &mut editing {
                Some((id, text)) if *id == m.id => Some(text),
                _ => None,
            };
            let highlight = Some(&m.id) == quick_reply_id.as_ref() || Some(&m.id) == reply_target.as_ref() || Some(&m.id) == flash.as_ref();
            message(ui, c, m, guild, group_start, edit_text, highlight, acts);
            let bottom = ui.cursor().top();
            if !blocked(m) {
                ui.data_mut(|d| d.insert_temp(hid, (w_key, bottom - top)));
            }
            if target.as_ref() == Some(&m.id) {
                let r = Rect::from_min_max(pos2(view.left(), top), pos2(view.right(), bottom));
                ui.scroll_to_rect(r, Some(egui::Align::Center));
            }
            i += 1;
        }
        if detached {
            placeholders(ui);
        }
        ui.add_space(if c.settings.compact { 20.0 } else { 26.0 });
    });
    // Restore editing state (actions applied after the frame may change it).
    if c.editing.is_none() {
        c.editing = editing;
    }

    let content_h = out.content_size.y;
    let offset = out.state.offset().y;
    let view_h = out.inner_rect.height();
    let gap = content_h - offset - view_h;
    if target.is_some() {
        ui.ctx().request_repaint();
    }

    // "12 new messages since 4:20 PM" across the top, until the red line is in view.
    if let (Some(i), Some(log)) = (new_at, c.logs.get(&cid)) {
        if new_y.is_some_and(|y| y < view.top()) {
            let count = log.messages[i..].iter().filter(|m| m.author.id != c.me_id()).count();
            let m = &log.messages[i];
            let many = if count >= 50 { "50+".to_owned() } else { count.to_string() };
            let mut text = format!("{many} new message{} since {}", if count == 1 { "" } else { "s" }, short_time(&m.timestamp));
            if local_day(&m.timestamp) != local_day(&chrono::Local::now().to_rfc3339()) {
                text += &format!(" on {}", long_date(&m.timestamp));
            }
            let bar = Rect::from_min_max(pos2(view.left() + 8.0, view.top()), pos2(view.right() - 16.0, view.top() + 32.0));
            ui.painter().rect_filled(bar, egui::CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 }, pal.accent);
            let mark_w = text_width(ui.ctx(), "Mark As Read", fh(14.0)) + 48.0;
            let mark = Rect::from_min_max(pos2(bar.right() - mark_w, bar.top()), bar.max);
            let main = ui.interact(Rect::from_min_max(bar.min, pos2(mark.left(), bar.bottom())), ui.id().with(("new-bar", &cid)), Sense::click());
            let done = ui.interact(mark, ui.id().with(("new-read", &cid)), Sense::click());
            text_fit(ui.painter(), pos2(bar.left() + 16.0, bar.center().y), Align2::LEFT_CENTER, &text, fm(14.0), Color32::WHITE, bar.width() - mark_w - 24.0);
            ui.painter().text(pos2(mark.right() - 40.0, bar.center().y), Align2::RIGHT_CENTER, "Mark As Read", fh(14.0), Color32::WHITE);
            icons::paint(ui.painter(), Rect::from_center_size(pos2(mark.right() - 24.0, bar.center().y), Vec2::splat(16.0)), Icon::Check, Color32::WHITE);
            if main.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                acts.push(Action::Do(Do::Jump { channel_id: cid.clone(), message_id: m.id.clone() }));
            }
            if done.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                acts.push(Action::Do(Do::ClearNew(cid.clone())));
            }
        }
    }
    // "You're viewing older messages" near the bottom, when you're far back.
    if (detached || gap > view_h * 3.0) && !fix && old_h > 0.0 {
        let w = (view.width() - 32.0).min(420.0);
        let bar = Rect::from_min_size(pos2(view.center().x - w / 2.0, view.bottom() - 28.0 - 44.0), vec2(w, 44.0));
        let resp = ui.interact(bar, ui.id().with(("to-present", &cid)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().add(egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(80) }.as_shape(bar, 16.0));
        ui.painter().rect(bar, 16.0, pal.floating, Stroke::new(1.0, tint(0.2)), egui::StrokeKind::Inside);
        ui.painter().text(pos2(bar.left() + 16.0, bar.center().y), Align2::LEFT_CENTER, "You're viewing older messages", fm(14.0), pal.text);
        let label = "Jump To Present";
        let bw = text_width(ui.ctx(), label, fh(14.0)) + 16.0;
        let b = Rect::from_center_size(pos2(bar.right() - 12.0 - bw / 2.0, bar.center().y), vec2(bw, 28.0));
        if resp.hovered() {
            ui.painter().rect_filled(b, 8.0, tint(0.122));
        }
        ui.painter().text(b.center(), Align2::CENTER_CENTER, label, fh(14.0), pal.header);
        if resp.clicked() {
            acts.push(Action::JumpToPresent(cid.clone()));
        }
    }

    let focused = ui.input(|i| i.viewport().focused.unwrap_or(true));
    if let Some(log) = c.logs.get_mut(&cid) {
        if fix {
            // Next frame: shift by the height that was added.
            log.offset = old_off + (content_h - old_h).max(0.0);
            if content_h > old_h + 1.0 {
                log.fix_offset = true;
                log.content_h = content_h;
                return;
            }
        }
        log.content_h = content_h;
        log.offset = offset;
        // Reading the newest message marks the channel read.
        if log.loaded && !detached && gap < 40.0 && focused && target.is_none() {
            acts.push(Action::Do(Do::Seen(cid.clone())));
        }
    }
    // Infinite scroll
    if offset < 300.0 && content_h > view_h {
        acts.push(Action::LoadOlder(ch.id.clone()));
    }
    if detached && gap < 300.0 {
        acts.push(Action::LoadNewer(ch.id.clone()));
    }
}

/// Grey shapes standing in for messages that are still loading.
fn placeholders(ui: &mut Ui) {
    let pal = p();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 420.0), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let mut y = r.top() + 17.0;
    for (name, lines) in [(96.0, [0.62, 0.0]), (132.0, [0.48, 0.71]), (80.0, [0.35, 0.0]), (110.0, [0.66, 0.42]), (124.0, [0.54, 0.0])] {
        let left = r.left() + 72.0;
        ui.painter().circle_filled(pos2(r.left() + 36.0, y + 20.0), 20.0, pal.hover);
        ui.painter().rect_filled(Rect::from_min_size(pos2(left, y + 3.0), vec2(name, 16.0)), 8.0, pal.selected);
        y += 26.0;
        for l in lines.into_iter().filter(|l| *l > 0.0) {
            ui.painter().rect_filled(Rect::from_min_size(pos2(left, y), vec2((r.width() - 120.0).min(560.0) * l, 16.0)), 8.0, pal.hover);
            y += 22.0;
        }
        y += 26.0;
    }
}

/// What's above the very first message.
fn channel_start(ui: &mut Ui, c: &Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    if ch.is_thread() {
        return super::threads::start(ui, c, ch, acts);
    }
    ui.add_space(16.0);
    let left = ui.min_rect().left() + 16.0;
    let room = ui.available_width() - 32.0;
    let line = |ui: &mut Ui, text: String, font: egui::FontId, color: Color32| {
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 0)).show(ui, |ui| {
            ui.set_max_width(room);
            ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap());
        });
    };
    match ch.kind {
        CH_DM => {
            let Some(u) = ch.recipients.first() else { return };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 80.0), Sense::hover());
            let ar = Rect::from_min_size(pos2(left, r.top()), Vec2::splat(80.0));
            avatar(ui, ar, &u.avatar_url_sized(160, c.on("AlwaysAnimate")), u.display_name(), None, pal.chat, false);
            ui.add_space(8.0);
            line(ui, c.display_name(u, None), fh(32.0), pal.header);
            ui.add_space(4.0);
            line(ui, u.username.clone(), fm(24.0), pal.header);
            ui.add_space(12.0);
            line(ui, format!("This is the beginning of your direct message history with {}.", c.display_name(u, None)), f(16.0), pal.secondary);
        }
        CH_GROUP_DM => {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 80.0), Sense::hover());
            paint_image(ui, Rect::from_min_size(pos2(left, r.top()), Vec2::splat(80.0)), 40.0, ch.group_icon_url().as_deref(), &ch.dm_title(), pal.accent);
            ui.add_space(8.0);
            line(ui, c.dm_title(ch), fh(32.0), pal.header);
            ui.add_space(8.0);
            line(ui, format!("Welcome to the beginning of the {} group.", c.dm_title(ch)), f(16.0), pal.secondary);
        }
        _ => {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::hover());
            let circle = Rect::from_min_size(pos2(left, r.top()), Vec2::splat(68.0));
            ui.painter().circle_filled(circle.center(), 34.0, tint(0.2));
            icons::paint(ui.painter(), Rect::from_center_size(circle.center(), Vec2::splat(44.0)), channel_icon(ch, true), pal.header);
            ui.add_space(8.0);
            line(ui, format!("Welcome to #{}!", ch.name), fh(32.0), pal.header);
            ui.add_space(8.0);
            let topic = ch.topic.as_deref().map(|t| markup::plain_preview(t, c)).unwrap_or_default();
            line(ui, format!("This is the start of the #{} channel. {topic}", ch.name), f(16.0), pal.secondary);
        }
    }
    ui.add_space(8.0);
}

/// The line between days, the red "NEW" line, or both at once.
fn divider(ui: &mut Ui, date: Option<String>, new: bool) {
    let pal = p();
    let (above, below) = if date.is_some() { (24.0, 8.0) } else { (4.0, 4.0) };
    ui.add_space(above);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    let cy = r.center().y;
    let (x0, x1) = (r.left() + 16.0, r.right() - 14.0);
    let line = Stroke::new(1.0, if new { pal.red } else { tint(0.122) });
    match date {
        Some(text) => {
            let w = text_width(ui.ctx(), &text, fh(12.0)) + 8.0;
            let cx = (x0 + x1) / 2.0;
            ui.painter().line_segment([pos2(x0, cy), pos2(cx - w / 2.0, cy)], line);
            ui.painter().line_segment([pos2(cx + w / 2.0, cy), pos2(x1, cy)], line);
            ui.painter().text(pos2(cx, cy), Align2::CENTER_CENTER, text, fh(12.0), if new { pal.red } else { pal.muted });
        }
        None => {
            ui.painter().line_segment([pos2(x0, cy), pos2(x1, cy)], line);
        }
    }
    if new {
        let b = Rect::from_min_max(pos2(x1 - 30.0, cy - 6.5), pos2(x1, cy + 6.5));
        ui.painter().rect_filled(b, egui::CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, pal.red);
        ui.painter().add(Shape::convex_polygon(vec![pos2(b.left(), b.top()), pos2(b.left(), b.bottom()), pos2(b.left() - 7.0, cy)], pal.red, Stroke::NONE));
        ui.painter().text(b.center() - vec2(1.5, 0.0), Align2::CENTER_CENTER, "NEW", fh(10.0), Color32::WHITE);
    }
    ui.add_space(below);
}

/// "3 Blocked Messages — Show Messages". Returns whether they're being shown.
fn blocked_row(ui: &mut Ui, first: &str, n: usize) -> bool {
    let pal = p();
    let id = ui.id().with(("blocked", first));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let s = if n == 1 { "" } else { "s" };
    ui.add_space(6.0);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(if resp.hovered() { 20 } else { 10 }));
    let cy = r.center().y;
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 36.0, cy), Vec2::splat(16.0)), Icon::Close, pal.muted);
    let w = text_fit(ui.painter(), pos2(r.left() + 72.0, cy), Align2::LEFT_CENTER, &format!("{n} Blocked Message{s} — "), fm(12.0), pal.muted, 300.0);
    let act = format!("{} Message{s}", if open { "Hide" } else { "Show" });
    text_fit(ui.painter(), pos2(r.left() + 72.0 + w, cy), Align2::LEFT_CENTER, &act, fm(12.0), if resp.hovered() { pal.header } else { pal.secondary }, 200.0);
    ui.add_space(6.0);
    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    open
}

/// A piece of a system message.
enum Part {
    Plain(String),
    /// The person it's about; opens their profile.
    Name(String),
    Bold(String),
    /// White, underlined on hover.
    Go(String, Goes),
}

#[derive(Clone)]
enum Goes {
    Message(String),
    Pins,
    Thread(String),
    Threads,
}

fn system_text(m: &Message, name: &str) -> Option<(Icon, Color32, Vec<Part>)> {
    use Part::*;
    let pal = p();
    let who = || Name(name.to_owned());
    let t = |s: &str| Plain(s.to_owned());
    let other = || Bold(m.mentions.first().map(|u| u.display_name().to_owned()).unwrap_or_else(|| "someone".into()));
    let alone = m.mentions.first().is_none_or(|u| u.id == m.author.id);
    let pink = Color32::from_rgb(255, 115, 250);
    let s = match m.kind {
        1 => (Icon::ArrowRight, pal.green, vec![who(), t(" added "), other(), t(" to the group.")]),
        2 if alone => (Icon::ArrowLeft, pal.red, vec![who(), t(" left the group.")]),
        2 => (Icon::ArrowLeft, pal.red, vec![who(), t(" removed "), other(), t(" from the group.")]),
        3 => (Icon::Phone, pal.green, vec![who(), t(" started a call.")]),
        4 => (Icon::Pencil, pal.muted, vec![who(), t(" changed the channel name: "), Bold(m.content.clone())]),
        5 => (Icon::Pencil, pal.muted, vec![who(), t(" changed the channel icon.")]),
        6 => {
            let msg = Go("a message".into(), Goes::Message(m.reply_id.clone().unwrap_or_default()));
            (Icon::Pin, pal.muted, vec![who(), t(" pinned "), msg, t(" to this channel. See all "), Go("pinned messages".into(), Goes::Pins), t(".")])
        }
        7 => (Icon::ArrowRight, pal.green, vec![who(), t(" joined the server.")]),
        8 => (Icon::Crown, pink, vec![who(), t(" just boosted the server!")]),
        9..=11 => {
            let level = format!("Level {}!", m.kind - 8);
            (Icon::Crown, pink, vec![who(), t(" just boosted the server! It has reached "), Bold(level)])
        }
        12 => {
            let text = " to this channel. Its updates will show up here.";
            (Icon::Megaphone, pal.muted, vec![who(), t(" has added "), Bold(m.content.clone()), t(text)])
        }
        18 => {
            let thread = Go(m.content.clone(), Goes::Thread(m.reply_channel.clone().unwrap_or_default()));
            (Icon::Thread, pal.muted, vec![who(), t(" started a thread: "), thread, t(". See all "), Go("threads".into(), Goes::Threads), t(".")])
        }
        _ => return None,
    };
    Some(s)
}

/// Draw a system message's line. Returns its right edge.
#[allow(clippy::too_many_arguments)]
fn system_line(ui: &mut Ui, c: &Client, m: &Message, parts: Vec<Part>, name_color: Color32, mut x: f32, cy: f32, max_x: f32, acts: &mut Vec<Action>) -> f32 {
    let pal = p();
    for (i, part) in parts.into_iter().enumerate() {
        let (text, font, color) = match &part {
            Part::Plain(s) => (s, f(16.0), pal.secondary),
            Part::Name(s) => (s, fm(16.0), name_color),
            Part::Bold(s) | Part::Go(s, _) => (s, fm(16.0), pal.header),
        };
        if text.is_empty() || max_x - x < 8.0 {
            continue;
        }
        let w = text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, text, font, color, max_x - x);
        if matches!(part, Part::Name(_) | Part::Go(..)) {
            let r = Rect::from_min_max(pos2(x, cy - 11.0), pos2(x + w, cy + 11.0));
            let resp = ui.interact(r, ui.id().with(("sys", &m.id, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter().line_segment([pos2(x, cy + 9.0), pos2(x + w, cy + 9.0)], Stroke::new(1.0, color));
            }
            if resp.clicked() {
                let cid = m.channel_id.clone();
                let corner = pos2(ui.clip_rect().right() - 8.0, ui.clip_rect().top());
                acts.push(match &part {
                    Part::Go(_, Goes::Message(id)) => Action::Do(Do::Jump { channel_id: cid, message_id: id.clone() }),
                    Part::Go(_, Goes::Pins) => Action::Do(Do::Popover(Popover::Pins { channel_id: cid, anchor: corner })),
                    Part::Go(_, Goes::Threads) => Action::Do(Do::Popover(Popover::Threads { channel_id: cid, search: String::new(), anchor: corner })),
                    Part::Go(_, Goes::Thread(id)) => Action::Do(Do::OpenThread { id: id.clone(), beside: true }),
                    _ => Action::OpenProfile { user_id: m.author.id.clone(), guild_id: m.guild_id.clone(), anchor: pos2(r.right() + 8.0, r.top()) },
                });
            }
            if matches!(part, Part::Name(_)) {
                resp.context_menu(|ui| super::popups::user_menu(ui, c, &m.author, m.guild_id.as_deref(), acts));
            }
        }
        x += w;
    }
    x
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
    if let Some((icon, col, parts)) = system_text(m, &name) {
        ui.add_space(2.0);
        let (r, _) = ui.allocate_exact_size(vec2(full.width(), 22.0), Sense::hover());
        icons::paint(ui.painter(), Rect::from_center_size(pos2(left + 36.0, r.center().y), Vec2::splat(16.0)), icon, col);
        let stamp = format_stamp(&m.timestamp);
        let room = right - 48.0 - text_width(ui.ctx(), &stamp, fm(12.0)) - 4.0;
        let x = system_line(ui, c, m, parts, name_color, content_left, r.center().y, room, acts);
        ui.painter().text(pos2(x + 4.0, r.center().y + 1.0), Align2::LEFT_CENTER, stamp, fm(12.0), pal.channel);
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
        let sw = text_fit(ui.painter(), pos2(x, cy + 1.0), Align2::LEFT_CENTER, &stamp, fm(12.0), pal.channel, 300.0);
        let sr = Rect::from_min_size(pos2(x, line.top()), vec2(sw, 22.0));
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
            ui.painter().text(pos2(left + 60.0, content_top + 11.0), Align2::RIGHT_CENTER, short_time(&m.timestamp), fm(11.0), pal.channel);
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
        // Replied-to and jumped-to rows are blurple; rows that mention you are amber.
        let (bgc, bar) = if highlight {
            (pal.accent.gamma_multiply(if hovered { 0.122 } else { 0.161 }), pal.accent)
        } else {
            (if hovered { pal.mention_row.gamma_multiply(0.5) } else { pal.mention_row }, pal.mention_bar)
        };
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
    let cy = r.top() + 9.0;
    // The spine from the avatar up to the preview.
    let spine = Stroke::new(2.0, if pal.light { Color32::from_gray(196) } else { Color32::from_rgb(0x47, 0x48, 0x51) });
    let x0 = left + 36.0;
    let x1 = left + 68.0;
    ui.painter().add(Shape::line(vec![pos2(x0, r.bottom() + 1.0), pos2(x0, cy + 6.0), pos2(x0 + 1.8, cy + 1.8), pos2(x0 + 6.0, cy), pos2(x1, cy)], spine));
    let mut x = left + 72.0;
    let max_x = r.right() - 48.0;
    let hit = Rect::from_min_max(pos2(x, r.top()), pos2(max_x, r.top() + 18.0));
    let resp = ui.interact(hit, ui.id().with(("reply", &m.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let _ = guild;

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
            x += text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &name, fm(14.0), pal.header.gamma_multiply(0.64), 200.0) + 4.0;
            if c.on("ReplyTimestamp") && !ts.is_empty() {
                x += text_fit(ui.painter(), pos2(x, cy + 1.0), Align2::LEFT_CENTER, &short_time(&ts), f(11.0), pal.muted, 80.0) + 6.0;
            }
            let col = if resp.hovered() { pal.header } else { pal.secondary };
            if content.is_empty() {
                let w = text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, "Click to see attachment", f(14.0), col, (max_x - x - 24.0).max(10.0));
                icons::paint(ui.painter(), Rect::from_center_size(pos2(x + w + 14.0, cy), Vec2::splat(16.0)), Icon::Image, col);
            } else {
                text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &markup::plain_preview(&content, c), f(14.0), col, (max_x - x).max(10.0));
            }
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
            ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, "Original message was deleted", f(14.0), pal.muted);
        }
    }
    if resp.clicked() {
        if let Some(rid) = &m.reply_id {
            acts.push(Action::Do(Do::Jump { channel_id: m.reply_channel.clone().unwrap_or(m.channel_id.clone()), message_id: rid.clone() }));
        }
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
            ui.label(RichText::new(format!("Translated from {} · ", super::translate::lang_name(from))).font(f(11.0)).color(pal.muted));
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
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(160.0), Sense::hover());
        if ui.is_rect_visible(r) {
            match s.url(320) {
                Some(url) => {
                    egui::Image::new(url).paint_at(ui, r);
                }
                None if crate::lottie::sticker(ui, r, &s.id, match c.settings.extra.sticker_animation { 0 => true, 1 => resp.hovered(), _ => false }, c.demo) => {}
                None => {
                    // Shown until the animation has loaded, or if it can't be drawn.
                    ui.painter().rect_filled(r, 8.0, tint(0.078));
                    icons::paint(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 12.0), Vec2::splat(48.0)), Icon::Sticker, pal.muted);
                    text_fit(ui.painter(), r.center() + vec2(0.0, 32.0), Align2::CENTER_CENTER, &s.name, fm(14.0), pal.secondary, 144.0);
                }
            }
        }
        resp.on_hover_text(&s.name);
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
    if m.thread.is_some() {
        super::threads::embed(ui, c, m, width, acts);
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
    ui.painter().rect(rect, 8.0, pal.floating, Stroke::new(1.0, tint(0.122)), egui::StrokeKind::Inside);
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
            let tw = text_width(ui.ctx(), &count, fh(14.0));
            let faces = who.map(|w| w.len().min(3)).unwrap_or(0) as f32;
            let w = 7.0 + 20.0 + 6.0 + tw + 7.0 + if faces > 0.0 { faces * 12.0 + 8.0 } else { 0.0 };
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let hov = resp.hovered();
            let (bg, border) = if r.me {
                (pal.accent.gamma_multiply(0.15), pal.accent)
            } else {
                (tint(if hov { 0.122 } else { 0.078 }), if hov { tint(0.2) } else { Color32::TRANSPARENT })
            };
            ui.painter().rect(rect, 8.0, bg, Stroke::new(1.0, border), egui::StrokeKind::Inside);
            let er = Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), Vec2::splat(20.0));
            let url = r.emoji.image_url().unwrap_or_else(|| twemoji_url(&r.emoji.name));
            if ui.is_rect_visible(er) {
                egui::Image::new(url).paint_at(ui, er);
            }
            let tc = if r.me { pal.mention_text } else { pal.secondary };
            ui.painter().text(pos2(rect.left() + 33.0, rect.center().y), Align2::LEFT_CENTER, &count, fh(14.0), tc);
            if let Some(list) = who {
                let mut x = rect.left() + 33.0 + tw + 6.0;
                for u in list.iter().take(3) {
                    let ar = Rect::from_center_size(pos2(x + 8.0, rect.center().y), Vec2::splat(16.0));
                    ui.painter().circle_filled(ar.center(), 9.0, pal.chat);
                    paint_image(ui, ar, 8.0, Some(&u.avatar_url_sized(32, false)), u.display_name(), pal.selected);
                    x += 12.0;
                }
            }
            if hov {
                // The tooltip names the first few people.
                if !c.reactors.contains_key(&key) && !c.demo {
                    acts.push(Action::FetchOnce(
                        format!("reactors:{}:{}", m.id, r.emoji.api_form()),
                        Command::FetchReactors { channel_id: m.channel_id.clone(), message_id: m.id.clone(), emoji: r.emoji.api_form() },
                    ));
                }
                let name = match (&r.emoji.id, emojis::get(&r.emoji.name).and_then(|e| e.shortcode())) {
                    (Some(_), _) => format!(":{}:", r.emoji.name),
                    (None, Some(code)) => format!(":{code}:"),
                    (None, None) => r.emoji.name.clone(),
                };
                let names: Vec<String> = c.reactors.get(&key).map(|l| l.iter().take(3).map(|u| c.display_name(u, None)).collect()).unwrap_or_default();
                let tip = reacted_by(&name, &names, r.count as usize);
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new(("react", &m.id, r.emoji.api_form())), egui::PopupAnchor::Pointer)
                    .show(|ui| ui.label(RichText::new(tip).font(fm(14.0))));
            }
            if resp.clicked() {
                acts.push(Action::React { channel_id: m.channel_id.clone(), message_id: m.id.clone(), emoji: r.emoji.api_form(), add: !r.me });
            }
            if resp.secondary_clicked() && c.on("CopyEmojiMarkdown") {
                acts.push(Action::Copy(r.emoji.markdown(), "emoji markdown"));
            }
        }
        // Add reaction: only there while the mouse is over the row.
        let row = ui.min_rect().expand2(vec2(40.0, 4.0));
        let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
        if ui.rect_contains_pointer(row.union(rect)) {
            let col = if resp.hovered() { pal.header } else { pal.secondary };
            icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(18.0)), Icon::AddReaction, col);
        }
        if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Add Reaction").clicked() {
            acts.push(Action::OpenEmojiPicker { target: PickerTarget::Reaction, tab: PickerTab::Emoji, message: Some((m.channel_id.clone(), m.id.clone())), anchor: rect.left_top() });
        }
    });
}

/// "nova, milo, and 3 others reacted with :crab:"
pub fn reacted_by(emoji: &str, names: &[String], total: usize) -> String {
    let rest = total.saturating_sub(names.len());
    let others = format!("{rest} other{}", if rest == 1 { "" } else { "s" });
    let who = match (names, rest) {
        ([], _) => format!("{total} {}", if total == 1 { "person" } else { "people" }),
        ([a], 0) => a.clone(),
        ([a], _) => format!("{a} and {others}"),
        ([a, b], 0) => format!("{a} and {b}"),
        (_, 0) => {
            let (last, first) = names.split_last().unwrap();
            format!("{}, and {last}", first.join(", "))
        }
        _ => format!("{}, and {others}", names.join(", ")),
    };
    format!("{who} reacted with {emoji}")
}

/// Floating hover toolbar at the top-right of a message.
fn hover_bar(ui: &mut Ui, c: &Client, m: &Message, row: Rect, row_id: egui::Id, own: bool, acts: &mut Vec<Action>) {
    let pal = p();
    let show_all = c.on("ShowAllMessageButtons") || ui.input(|i| i.modifiers.shift);
    let can_send = c.find_channel(&m.channel_id).is_none_or(|ch| c.can_send(ch));
    // (icon, emoji, what it does); a bare "|" is the thin divider.
    let mut items: Vec<(Option<Icon>, Option<String>, &'static str)> = Vec::new();
    let qr = &c.settings.options.quick_reactions;
    let n_quick = if c.on("MoreQuickReactions") { qr.len().min(6) } else { 3 };
    for e in qr.iter().take(n_quick) {
        items.push((None, Some(e.clone()), "react"));
    }
    if !items.is_empty() {
        items.push((None, None, "|"));
    }
    items.push((Some(Icon::AddReaction), None, "Add Reaction"));
    if own && matches!(m.kind, 0 | 19) {
        items.push((Some(Icon::Pencil), None, "Edit"));
    }
    if can_send {
        items.push((Some(Icon::Reply), None, "Reply"));
    }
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

    const B: f32 = 28.0;
    let w = items.iter().map(|(_, _, tip)| if *tip == "|" { 9.0 } else { B }).sum::<f32>() + 6.0;
    let bar = Rect::from_min_size(pos2(row.right() - 14.0 - w, row.top() - 16.0), vec2(w, B + 6.0));
    let bar = if bar.top() < ui.clip_rect().top() { bar.translate(vec2(0.0, ui.clip_rect().top() - bar.top())) } else { bar };
    // One area holds the whole bar, so its buttons draw above its background.
    let clip = ui.clip_rect();
    let results: Vec<(egui::Response, Rect, Option<String>, &'static str)> = egui::Area::new(row_id.with("bar"))
        .order(egui::Order::Middle)
        .fixed_pos(bar.min)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(clip.expand2(vec2(0.0, 20.0)));
            let over = ui.rect_contains_pointer(bar);
            ui.painter().add(egui::epaint::Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha(40) }.as_shape(bar, 8.0));
            ui.painter().rect(bar, 8.0, pal.floating, Stroke::new(1.0, tint(if over { 0.122 } else { 0.039 })), egui::StrokeKind::Inside);
            let mut out = Vec::new();
            let mut x = bar.left() + 3.0;
            for (icon, emoji, tip) in items {
                if tip == "|" {
                    ui.painter().line_segment([pos2(x + 4.5, bar.top() + 5.0), pos2(x + 4.5, bar.bottom() - 5.0)], Stroke::new(1.0, tint(0.122)));
                    x += 9.0;
                    continue;
                }
                let r = Rect::from_min_size(pos2(x, bar.top() + 3.0), Vec2::splat(B));
                x += B;
                let resp = ui.interact(r, row_id.with(("barbtn", tip, emoji.clone())), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                let hov = resp.hovered();
                if hov {
                    ui.painter().rect_filled(r, 6.0, tint(0.122));
                }
                let size = if hov { 22.0 } else { 20.0 };
                match (&icon, &emoji) {
                    (Some(ic), _) => {
                        let col = if tip == "Delete Message" { pal.red } else if hov { pal.header } else { pal.secondary };
                        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(size)), *ic, col);
                    }
                    (None, Some(e)) => {
                        egui::Image::new(twemoji_url(e)).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(size)));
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
        let resp = if tip == "react" { resp.on_hover_text(format!("Click to react with {}", emoji.clone().unwrap_or_default())) } else { resp.on_hover_text(tip) };
        if tip == "More" {
            egui::Popup::menu(&resp).id(row_id.with("more-menu")).show(|ui| super::popups::message_menu(ui, c, m, acts));
            continue;
        }
        if !resp.clicked() {
            continue;
        }
        match tip {
            "react" => acts.push(Action::React { channel_id: m.channel_id.clone(), message_id: m.id.clone(), emoji: emoji.unwrap_or_default(), add: true }),
            "Add Reaction" => acts.push(Action::OpenEmojiPicker { target: PickerTarget::Reaction, tab: PickerTab::Emoji, message: Some((m.channel_id.clone(), m.id.clone())), anchor: r.left_bottom() }),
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

/// Gap between the chat column's edges and the message box.
const BOX_MARGIN: f32 = 8.0;
/// Height of the message box with one line of text.
const BOX_H: f32 = 56.0;

/// The box you can't type in: no permission, or a locked thread.
fn locked_box(ui: &mut Ui, ch: &Channel) {
    let pal = p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), BOX_H), Sense::hover());
    let r = r.shrink2(vec2(BOX_MARGIN, 0.0));
    ui.painter().rect(r, 8.0, pal.input, Stroke::new(1.0, tint(0.039)), egui::StrokeKind::Inside);
    let text = if ch.is_thread() && ch.locked() {
        "This thread is locked. Only moderators can send messages here."
    } else if ch.is_thread() && ch.archived() {
        "This thread is archived."
    } else {
        "You do not have permission to send messages in this channel."
    };
    text_fit(ui.painter(), pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, text, f(16.0), pal.muted, r.width() - 32.0);
    resp.on_hover_cursor(CursorIcon::NotAllowed);
    ui.add_space(BOX_MARGIN);
}

pub fn composer(ui: &mut Ui, c: &mut Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    let cid = ch.id.clone();
    ui.spacing_mut().item_spacing.y = 0.0;
    if !c.can_send(ch) {
        return locked_box(ui, ch);
    }
    let title = if ch.guild_id.is_some() { format!("#{}", ch.name) } else { format!("@{}", c.dm_title(ch)) };
    let mut draft = c.drafts.remove(&cid).unwrap_or_default();
    let id = ui.id().with(("composer", &cid));
    let focused = ui.memory(|m| m.has_focus(id));
    let editing_any = c.editing.is_some();
    // With a thread open beside the chat there are two boxes; keys go to the one last used.
    let active = c.composer_channel().as_deref() == Some(cid.as_str());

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
        None if focused => c.suggest_dismissed = None,
        None => {}
    }
    let last_key = ui.data(|d| d.get_temp::<String>(id.with("suggest-key")));
    let key_now = popup.as_ref().map(|p| p.key.clone());
    if focused && last_key != key_now {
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

    let full_w = ui.available_width();
    let border = Stroke::new(1.0, tint(if focused { 0.122 } else { 0.039 }));
    // Bars stacked on top of the box share its outline; the top one has the round corners.
    let mut stacked = false;
    let top_radius = |stacked: bool| if stacked { egui::CornerRadius::ZERO } else { egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 } };

    // Reply bar
    if let Some(r) = draft.reply.clone() {
        let (rect, _) = ui.allocate_exact_size(vec2(full_w, 40.0), Sense::hover());
        let rect = Rect::from_min_max(pos2(rect.left() + BOX_MARGIN, rect.top()), pos2(rect.right() - BOX_MARGIN, rect.bottom() + 1.0));
        ui.painter().rect(rect, top_radius(stacked), pal.floating, border, egui::StrokeKind::Inside);
        stacked = true;
        let cy = rect.top() + 20.0;
        let pw = text_fit(ui.painter(), pos2(rect.left() + 16.0, cy), Align2::LEFT_CENTER, "Replying to ", f(14.0), pal.secondary, 200.0);
        let name_col = ch.guild_id.as_deref().and_then(|g| c.guild(g)).and_then(|g| c.member_color(Some(g), &r.author_id, &super::popups::member_roles(c, g, &r.author_id))).unwrap_or(pal.header);
        text_fit(ui.painter(), pos2(rect.left() + 16.0 + pw, cy), Align2::LEFT_CENTER, &r.author_name, fh(14.0), name_col, rect.width() - pw - 150.0);
        // Close
        let cr = Rect::from_center_size(pos2(rect.right() - 20.0, cy), Vec2::splat(32.0));
        let cresp = ui.interact(cr, id.with("cancel-reply"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().circle_filled(cr.center(), 8.0, if cresp.hovered() { pal.header } else { pal.secondary });
        icons::paint(ui.painter(), Rect::from_center_size(cr.center(), Vec2::splat(9.0)), Icon::Close, pal.floating);
        if cresp.clicked() || (focused && popup.is_none() && ui.input(|i| i.key_pressed(Key::Escape))) {
            draft.reply = None;
            acts.push(Action::QuickReply(None));
        }
        // "@ ON": whether the reply pings them.
        if r.author_id != c.me_id() {
            ui.painter().line_segment([pos2(rect.right() - 36.5, cy - 10.0), pos2(rect.right() - 36.5, cy + 10.0)], Stroke::new(1.0, tint(0.122)));
            let label = if r.ping { "ON" } else { "OFF" };
            let lw = text_width(ui.ctx(), label, fh(14.0));
            let tr = Rect::from_min_max(pos2(rect.right() - 37.0 - lw - 44.0, cy - 16.0), pos2(rect.right() - 37.0, cy + 16.0));
            let tresp = ui.interact(tr, id.with("ping"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let col = if r.ping { pal.link } else { pal.muted };
            icons::paint(ui.painter(), Rect::from_center_size(pos2(tr.left() + 20.0, cy), Vec2::splat(16.0)), Icon::At, col);
            ui.painter().text(pos2(tr.left() + 32.0, cy), Align2::LEFT_CENTER, label, fh(14.0), col);
            if tresp.on_hover_text("Click to toggle whether this reply mentions them").clicked() {
                if let Some(rr) = &mut draft.reply {
                    rr.ping = !rr.ping;
                }
            }
        }
    }

    // Attachment tray
    if !draft.files.is_empty() {
        let mut remove = None;
        let top = ui.cursor().top();
        let slot = ui.painter().add(Shape::Noop);
        egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 16)).outer_margin(egui::Margin::symmetric(BOX_MARGIN as i8, 0)).show(ui, |ui| {
            ui.set_width(full_w - BOX_MARGIN * 2.0 - 32.0);
            egui::ScrollArea::horizontal().id_salt(("files", &cid)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    for (i, f_) in draft.files.iter().enumerate() {
                        let (r, _) = ui.allocate_exact_size(vec2(200.0, 200.0), Sense::hover());
                        ui.painter().rect(r, 8.0, pal.chat, Stroke::new(1.0, tint(0.122)), egui::StrokeKind::Inside);
                        icons::paint(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 16.0), vec2(72.0, 96.0)), Icon::File, pal.accent);
                        let name = if c.on("AnonymiseFileNames") { format!("{} (name hidden)", f_.name) } else { f_.name.clone() };
                        text_fit(ui.painter(), pos2(r.left() + 8.0, r.bottom() - 20.0), Align2::LEFT_CENTER, &name, f(14.0), pal.text, 184.0);
                        let del = Rect::from_min_size(pos2(r.right() - 28.0, r.top() - 8.0), vec2(36.0, 32.0));
                        let dr = ui.interact(del, id.with(("rm", i)), Sense::click()).on_hover_text("Remove Attachment").on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().rect(del, 8.0, pal.floating, Stroke::new(1.0, tint(0.122)), egui::StrokeKind::Inside);
                        icons::paint(ui.painter(), Rect::from_center_size(del.center(), Vec2::splat(20.0)), Icon::Trash, if dr.hovered() { pal.header } else { pal.red });
                        if dr.clicked() {
                            remove = Some(i);
                        }
                    }
                });
            });
        });
        let rect = Rect::from_min_max(pos2(ui.max_rect().left() + BOX_MARGIN, top), pos2(ui.max_rect().left() + full_w - BOX_MARGIN, ui.cursor().top() + 1.0));
        ui.painter().set(slot, egui::epaint::RectShape::new(rect, top_radius(stacked), pal.input, border, egui::StrokeKind::Inside));
        stacked = true;
        if let Some(i) = remove {
            draft.files.remove(i);
        }
    }

    // Preview (PreviewMessage)
    if c.preview_open && c.on("PreviewMessage") && !draft.text.trim().is_empty() {
        egui::Frame::new().fill(pal.message_hover).inner_margin(egui::Margin::symmetric(16, 8)).outer_margin(egui::Margin::symmetric(BOX_MARGIN as i8, 0)).show(ui, |ui| {
            ui.set_width(full_w - BOX_MARGIN * 2.0 - 32.0);
            ui.label(RichText::new("PREVIEW").font(fh(11.0)).color(pal.muted));
            let text = c.transform_outgoing(&draft.text);
            let cx = Cx { client: c, guild: ch.guild_id.as_deref().and_then(|g| c.guild(g)), key: "preview", size: 16.0, color: pal.text, allow_jumbo: true, inline_only: false };
            let blocks = markup::parse(&text, &cx);
            markup::show_blocks(ui, &blocks, full_w - 64.0, "preview", acts, c);
        });
        stacked = true;
    }

    // The box itself
    let radius = if stacked { egui::CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 } } else { egui::CornerRadius::same(8) };
    let mut changed = false;
    let mut input_rect = Rect::NOTHING;
    let picker = c.emoji_picker.as_ref().filter(|p| p.target == PickerTarget::Composer).map(|p| p.tab);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(BOX_MARGIN);
        let frame = egui::Frame::new().fill(pal.input).stroke(border).corner_radius(radius);
        let r = frame.show(ui, |ui| {
            ui.set_width(full_w - BOX_MARGIN * 2.0 - 2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Upload button
                let (pr, presp) = ui.allocate_exact_size(vec2(55.0, BOX_H - 2.0), Sense::click());
                let presp = presp.on_hover_cursor(CursorIcon::PointingHand);
                let pc = Rect::from_center_size(pos2(pr.left() + 27.0, pr.top() + 27.0), Vec2::splat(24.0));
                icons::paint(ui.painter(), pc, Icon::PlusCircle, if presp.hovered() { pal.header } else { pal.secondary });
                icons::paint(ui.painter(), pc.shrink(5.0), Icon::Plus, pal.input);
                if presp.clicked() {
                    acts.push(Action::PickFiles);
                }
                egui::Popup::context_menu(&presp).show(|ui| {
                    if super::popups::menu_item(ui, "Upload a File", Some(Icon::Upload), false) {
                        acts.push(Action::PickFiles);
                        ui.close();
                    }
                    if ch.guild_id.is_some() && matches!(ch.kind, CH_TEXT | CH_ANNOUNCEMENT) && super::popups::menu_item(ui, "Create Thread", Some(Icon::Thread), false) {
                        acts.push(Action::Do(Do::NewThread { parent: ch.id.clone(), message: None }));
                        ui.close();
                    }
                });

                let mut right_buttons: Vec<(Icon, &'static str, bool)> = Vec::new();
                if c.on("SilentMessageToggle") {
                    right_buttons.push((if draft.silent { Icon::BellOff } else { Icon::Bell }, "Toggle silent message", draft.silent));
                }
                if c.on("Translate") {
                    let tip = if c.more.translating.contains(cid.as_str()) {
                        "Translating your message…"
                    } else if c.settings.options.translate_auto {
                        "Auto Translate is on. Click for translation settings"
                    } else {
                        "Translation settings"
                    };
                    right_buttons.push((Icon::Translate, tip, c.settings.options.translate_auto));
                }
                if c.on("SilentTyping") {
                    right_buttons.push((Icon::Keyboard, "Silent typing is on", true));
                }
                if c.on("PreviewMessage") {
                    right_buttons.push((Icon::Eye, "Preview message", c.preview_open));
                }
                right_buttons.push((Icon::Gif, "Open GIF picker", picker == Some(PickerTab::Gifs)));
                right_buttons.push((Icon::Sticker, "Open sticker picker", picker == Some(PickerTab::Stickers)));
                right_buttons.push((Icon::Smiley, "Select emoji", picker == Some(PickerTab::Emoji)));
                if c.settings.extra.send_button {
                    right_buttons.push((Icon::ArrowRight, "Send Message", !draft.text.trim().is_empty() || !draft.files.is_empty()));
                }
                let rb_w = right_buttons.len() as f32 * 40.0 + 2.0;
                let te_w = (ui.available_width() - rb_w).max(40.0);
                // One line only: a long name is cut short rather than wrapped.
                let mut hint = format!("Message {title}");
                if text_width(ui.ctx(), &hint, f(16.0)) > te_w - 4.0 {
                    while hint.chars().count() > 9 && text_width(ui.ctx(), &format!("{hint}…"), f(16.0)) > te_w - 4.0 {
                        hint.pop();
                    }
                    hint.push('…');
                }
                let max_h = (ui.ctx().content_rect().height() * 0.5).max(BOX_H);
                let resp = egui::ScrollArea::vertical()
                    .id_salt(("box-scroll", &cid))
                    .max_height(max_h)
                    .min_scrolled_height(BOX_H - 2.0)
                    .show(ui, |ui| {
                        ui.add_sized(
                            vec2(te_w, BOX_H - 2.0),
                            egui::TextEdit::multiline(&mut draft.text)
                                .id(id)
                                .hint_text(RichText::new(hint).color(pal.muted).font(f(16.0)))
                                .desired_rows(1)
                                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 16)))
                                .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                                .font(f(16.0)),
                        )
                    })
                    .inner;
                changed = resp.changed();
                if resp.gained_focus() || resp.clicked() {
                    acts.push(Action::Do(Do::Composer(cid.clone())));
                }
                let nothing_open = c.popout.is_none() && c.modal.is_none() && c.emoji_picker.is_none() && c.settings_open.is_none() && c.more.popover.is_none();
                if active && !editing_any && !focused && nothing_open {
                    // Typing anywhere focuses the box, like Discord.
                    let typed = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_))));
                    if (typed || ui.memory(|m| m.focused().is_none())) && !egui::Popup::is_any_open(ui.ctx()) {
                        resp.request_focus();
                    }
                }
                for (icon, tip, on) in right_buttons {
                    let (br, bresp) = ui.allocate_exact_size(vec2(40.0, BOX_H - 2.0), Sense::click());
                    let bresp = bresp.on_hover_cursor(CursorIcon::PointingHand);
                    let b = Rect::from_center_size(pos2(br.center().x, br.top() + 27.0), Vec2::splat(32.0));
                    if on && !matches!(icon, Icon::Bell | Icon::BellOff | Icon::Keyboard | Icon::Eye) {
                        ui.painter().rect_filled(b, 8.0, tint(0.2));
                    }
                    let col = if on || bresp.hovered() { pal.header } else { pal.secondary };
                    icons::paint(ui.painter(), Rect::from_center_size(b.center(), Vec2::splat(if bresp.hovered() { 22.0 } else { 20.0 })), icon, col);
                    if bresp.on_hover_text(tip).clicked() {
                        let open = |tab: PickerTab| {
                            if picker == Some(tab) { Action::CloseEmojiPicker } else { Action::OpenEmojiPicker { target: PickerTarget::Composer, tab, message: None, anchor: pos2(ui.max_rect().right(), br.top()) } }
                        };
                        match icon {
                            Icon::Bell | Icon::BellOff => draft.silent = !draft.silent,
                            Icon::Eye => acts.push(Action::TogglePreview),
                            Icon::Translate => acts.push(Action::OpenModal(Modal::Translate(super::translate::TranslateSettings::of(&c.settings.options)))),
                            Icon::Gif => acts.push(open(PickerTab::Gifs)),
                            Icon::Sticker => acts.push(open(PickerTab::Stickers)),
                            Icon::Smiley => acts.push(open(PickerTab::Emoji)),
                            Icon::ArrowRight => drop(ui.data_mut(|d| d.insert_temp(egui::Id::new("send-click"), true))),
                            Icon::Keyboard => acts.push(Action::SetPlugin("SilentTyping".into(), false)),
                            _ => {}
                        }
                        acts.push(Action::Do(Do::Composer(cid.clone())));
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

    let send_clicked = ui.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("send-click"))).unwrap_or(false);
    let send_now = (enter || send_clicked) && (!draft.text.trim().is_empty() || !draft.files.is_empty());
    let typed = changed && !draft.text.is_empty();
    c.drafts.insert(cid.clone(), draft);
    if send_now {
        acts.push(Action::SendDraft(cid.clone()));
    } else if typed {
        acts.push(Action::Typing(cid.clone()));
    }
    ui.add_space(BOX_MARGIN);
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

/// "nova is typing..." just above the message box, and the slowmode note.
fn typing_line(ui: &mut Ui, c: &Client, ch: &Channel, rect: Rect) {
    let pal = p();
    let cid = ch.id.as_str();
    let cy = rect.center().y;
    let left = rect.left() + 24.0;
    // Keep the text readable over whatever has scrolled under it.
    let strip = |ui: &Ui| ui.painter().rect_filled(rect, 0.0, pal.chat);
    let mut max_x = rect.right() - 8.0;
    let slow = ch.slowmode > 0 && ch.guild_id.is_some() && c.perms(ch) & (MANAGE_MESSAGES | MANAGE_CHANNELS) == 0;
    let me = c.me_id();
    let list: Vec<&(String, String, std::time::Instant)> =
        c.typing.get(cid).map(|l| l.iter().filter(|(id, _, _)| id != me && !c.is_blocked(id)).collect()).unwrap_or_default();
    let pending = c.pending_cmds.values().find(|x| x.channel_id == cid);
    if !slow && list.is_empty() && pending.is_none() {
        return;
    }
    strip(ui);
    if slow {
        let w = text_width(ui.ctx(), "Slowmode is enabled", fm(12.0));
        ui.painter().text(pos2(max_x - 22.0, cy), Align2::RIGHT_CENTER, "Slowmode is enabled", fm(12.0), pal.secondary);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(max_x - 8.0, cy), Vec2::splat(16.0)), Icon::Clock, pal.secondary);
        let tip = format!("Members can send one message every {}.", super::threads::duration(ch.slowmode as u64));
        ui.interact(Rect::from_min_max(pos2(max_x - w - 26.0, rect.top()), pos2(max_x, rect.bottom())), ui.id().with(("slow", cid)), Sense::hover()).on_hover_text(tip);
        max_x -= w + 40.0;
    }
    let animate = !c.on("NoTypingAnimation");
    let t = ui.input(|i| i.time);
    let dots = |ui: &Ui| {
        for i in 0..3 {
            // Each dot brightens in turn, 0.15 s apart, over 1.2 s.
            let phase = ((t - i as f64 * 0.15) / 1.2).rem_euclid(1.0) as f32;
            let a = if animate { 0.32 + 0.68 * (phase * std::f32::consts::PI).sin().powi(2) } else { 1.0 };
            ui.painter().circle_filled(pos2(left + 3.5 + i as f32 * 9.0, cy), 3.5, pal.text.gamma_multiply(a));
        }
        if animate {
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        }
    };
    let mut x = left + 49.0;
    // A slash command or button press waiting on the bot.
    if let Some(pend) = pending {
        dots(ui);
        text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, pend.label.trim_end_matches('…'), fm(12.0), pal.secondary, max_x - x);
        return;
    }
    if list.is_empty() {
        return;
    }
    dots(ui);
    if list.len() > 3 {
        ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, "Several people are typing...", fm(12.0), pal.secondary);
        return;
    }
    let tweaks = c.on("TypingTweaks");
    let guild = ch.guild_id.as_deref().and_then(|g| c.guild(g));
    let n = list.len();
    for (i, (id, name, _)) in list.iter().enumerate() {
        let mut col = pal.text;
        if tweaks {
            if let Some(g) = guild {
                col = c.member_color(Some(g), id, &super::popups::member_roles(c, g, id)).unwrap_or(col);
            }
            if let Some(u) = c.users.get(id) {
                let r = Rect::from_center_size(pos2(x + 7.0, cy), Vec2::splat(14.0));
                paint_image(ui, r, 7.0, Some(&u.avatar_url_sized(32, false)), name, pal.selected);
                x += 18.0;
            }
        }
        x += text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, name, fh(12.0), col, (max_x - x - 60.0).clamp(20.0, 200.0));
        let sep = match (n, i + 1) {
            (_, k) if k == n => "",
            (2, _) => " and ",
            (_, k) if k + 1 == n => ", and ",
            _ => ", ",
        };
        if !sep.is_empty() {
            x += text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, sep, fm(12.0), pal.secondary, 60.0);
        }
    }
    let verb = if n == 1 { " is typing..." } else { " are typing..." };
    ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, verb, fm(12.0), pal.secondary);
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

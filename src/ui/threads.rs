//! Threads: the top of a thread, and the box under a message that leads to one.

use super::client::{Action, Client};
use super::icons::{self, Icon};
use super::markup;
use super::net::Do;
use super::state::{NewThread, Side};
use super::widgets::*;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, CursorIcon, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

/// "5 seconds", "1 minute", "6 hours": how slowmode and auto-archive are worded.
pub fn duration(secs: u64) -> String {
    let (n, unit) = match secs {
        s if s >= 86_400 => (s / 86_400, "day"),
        s if s >= 3_600 => (s / 3_600, "hour"),
        s if s >= 60 => (s / 60, "minute"),
        s => (s, "second"),
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

/// "1 Message", "12 Messages", "50+ Messages" on the box under a message.
pub fn count_label(n: u64) -> String {
    match n {
        1 => "1 Message".to_owned(),
        n if n > 50 => "50+ Messages".to_owned(),
        n => format!("{n} Messages"),
    }
}

/// What's above the first message of a thread.
pub fn start(ui: &mut Ui, c: &Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    ui.add_space(16.0);
    let left = ui.min_rect().left() + 16.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let circle = Rect::from_min_size(pos2(left, r.top()), Vec2::splat(64.0));
    ui.painter().circle_filled(circle.center(), 32.0, tint(0.2));
    icons::paint(ui.painter(), Rect::from_center_size(circle.center(), Vec2::splat(32.0)), Icon::Thread, pal.secondary);
    ui.add_space(16.0);
    let room = ui.available_width() - 32.0;
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 0)).show(ui, |ui| {
        ui.set_max_width(room);
        ui.add(egui::Label::new(RichText::new(&ch.name).font(fh(32.0)).color(pal.header)).wrap());
    });
    ui.add_space(8.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let cy = line.center().y;
    let mut x = left + text_fit(ui.painter(), pos2(left, cy), Align2::LEFT_CENTER, "Started by ", f(16.0), pal.secondary, 200.0);
    if let Some(owner) = ch.owner_id.as_deref() {
        let name = c.users.get(owner).map(|u| c.display_name(u, None)).unwrap_or_else(|| "someone".to_owned());
        let w = text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &name, fh(16.0), pal.header, (room - 120.0).max(60.0));
        let hit = Rect::from_min_max(pos2(x, line.top()), pos2(x + w, line.bottom()));
        let resp = ui.interact(hit, ui.id().with(("thread-owner", &ch.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter().line_segment([pos2(x, cy + 9.0), pos2(x + w, cy + 9.0)], Stroke::new(1.0, pal.header));
        }
        if resp.clicked() {
            acts.push(Action::OpenProfile { user_id: owner.to_owned(), guild_id: ch.guild_id.clone(), anchor: pos2(hit.right() + 8.0, hit.top()) });
        }
        x += w;
    }
    let _ = x;
    ui.add_space(8.0);
}

/// The box under a message that a thread was started from.
pub fn embed(ui: &mut Ui, c: &Client, m: &Message, width: f32, acts: &mut Vec<Action>) {
    let Some(stub) = m.thread.as_deref() else { return };
    let t = c.find_channel(&stub.id).unwrap_or(stub);
    let pal = p();
    ui.add_space(4.0);
    let w = width.min(480.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return;
    }
    // The line from under the avatar round to the box.
    let sx = rect.left() - 39.0;
    let sy = rect.bottom() - 29.0;
    let spine = Stroke::new(2.0, if pal.light { egui::Color32::from_gray(196) } else { egui::Color32::from_rgb(0x47, 0x48, 0x51) });
    ui.painter().add(Shape::line(vec![pos2(sx, rect.top() - 6.0), pos2(sx, sy - 8.0), pos2(sx + 2.4, sy - 2.4), pos2(sx + 8.0, sy), pos2(rect.left() - 4.0, sy)], spine));

    ui.painter().rect(rect, 4.0, pal.floating, Stroke::new(1.0, tint(if resp.hovered() { 0.2 } else { 0.122 })), egui::StrokeKind::Inside);
    let y1 = rect.top() + 18.0;
    let count = count_label(t.message_count);
    let cw = text_width(ui.ctx(), &format!("{count} ›"), fh(14.0));
    let nw = text_fit(ui.painter(), pos2(rect.left() + 8.0, y1), Align2::LEFT_CENTER, &t.name, fh(14.0), pal.header, w - 32.0 - cw);
    ui.painter().text(pos2(rect.left() + 16.0 + nw, y1), Align2::LEFT_CENTER, format!("{count} ›"), fh(14.0), pal.link);

    let y2 = rect.bottom() - 18.0;
    let mut x = rect.left() + 8.0;
    let last = c.logs.get(&t.id).and_then(|l| l.messages.iter().rev().find(|x| !x.deleted));
    match last {
        Some(lm) => {
            let who = c.author_name(&lm.author, lm.nick.as_deref());
            paint_image(ui, Rect::from_center_size(pos2(x + 8.0, y2), Vec2::splat(16.0)), 8.0, Some(&lm.author.avatar_url_sized(32, false)), &who, pal.selected);
            x += 24.0;
            let guild = t.guild_id.as_deref().and_then(|g| c.guild(g));
            let col = c.member_color(guild, &lm.author.id, &lm.member_roles).unwrap_or(pal.header);
            x += text_fit(ui.painter(), pos2(x, y2), Align2::LEFT_CENTER, &who, fm(14.0), col, 140.0) + 8.0;
            let when = ago(snowflake_ms(&lm.id));
            let ww = text_width(ui.ctx(), &when, f(12.0));
            let text = if lm.content.is_empty() { "Sent an attachment".to_owned() } else { markup::plain_preview(&lm.content, c) };
            text_fit(ui.painter(), pos2(x, y2), Align2::LEFT_CENTER, &text, f(14.0), pal.secondary, (rect.right() - 16.0 - ww - x).max(10.0));
            ui.painter().text(pos2(rect.right() - 8.0, y2), Align2::RIGHT_CENTER, when, f(12.0), pal.muted);
        }
        None => {
            let text = if t.archived() { "This thread is archived." } else { "There are no recent messages in this thread." };
            text_fit(ui.painter(), pos2(x, y2), Align2::LEFT_CENTER, text, f(14.0), pal.muted, w - 16.0);
        }
    }
    if resp.clicked() {
        acts.push(Action::Do(Do::OpenThread { id: t.id.clone(), beside: true }));
    }
}

/// The panel for starting a thread, shown beside the chat.
pub fn new_form(ui: &mut Ui, rect: Rect, c: &mut Client, mut nt: NewThread, acts: &mut Vec<Action>) {
    let pal = p();
    let before = (nt.name.clone(), nt.private);
    let hr = Rect::from_min_size(rect.min, vec2(rect.width(), super::chat::HEADER_H));
    ui.painter().line_segment([pos2(hr.left(), hr.bottom() - 0.5), pos2(hr.right(), hr.bottom() - 0.5)], Stroke::new(1.0, tint(0.122)));
    let cy = hr.top() + 24.0;
    icons::paint(ui.painter(), Rect::from_center_size(pos2(hr.left() + 25.0, cy), Vec2::splat(20.0)), Icon::Thread, pal.channel);
    ui.painter().text(pos2(hr.left() + 44.0, cy), Align2::LEFT_CENTER, "New Thread", fm(16.0), pal.header);
    let x = Rect::from_min_size(pos2(hr.right() - 40.0, cy - 16.0), Vec2::splat(32.0));
    let xr = ui.interact(x, ui.id().with("new-thread-close"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Close");
    icons::paint(ui.painter(), Rect::from_center_size(x.center(), Vec2::splat(20.0)), Icon::Close, if xr.hovered() { pal.secondary } else { pal.muted });
    if xr.clicked() {
        acts.push(Action::Do(Do::CloseSide));
        return;
    }

    let parent = c.find_channel(&nt.parent).cloned();
    let can_private = nt.message.is_none() && parent.as_ref().is_some_and(|ch| ch.kind == CH_TEXT && c.perms(ch) & CREATE_PRIVATE_THREADS != 0);
    let body = Rect::from_min_max(pos2(rect.left(), hr.bottom()), rect.max);
    let w = body.width() - 32.0;
    let mut b = ui.new_child(egui::UiBuilder::new().id_salt("new-thread").max_rect(body.shrink2(vec2(16.0, 0.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    b.set_clip_rect(body.intersect(ui.clip_rect()));
    b.spacing_mut().item_spacing.y = 0.0;
    b.add_space(16.0);
    let (circle, _) = b.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
    b.painter().circle_filled(circle.center(), 32.0, tint(0.2));
    icons::paint(b.painter(), Rect::from_center_size(circle.center(), Vec2::splat(32.0)), Icon::Thread, pal.secondary);
    b.add_space(16.0);
    form_label(&mut b, "Thread Name", false);
    field(&mut b, &mut nt.name, "New Thread", w);
    b.add_space(16.0);

    if let Some(m) = &nt.message {
        // The message the thread hangs off.
        let (r, _) = b.allocate_exact_size(vec2(w, 44.0), Sense::hover());
        b.painter().rect(r, 8.0, pal.floating, Stroke::new(1.0, tint(0.122)), egui::StrokeKind::Inside);
        let who = c.author_name(&m.author, m.nick.as_deref());
        paint_image(&b, Rect::from_center_size(pos2(r.left() + 22.0, r.center().y), Vec2::splat(24.0)), 12.0, Some(&m.author.avatar_url_sized(48, false)), &who, pal.selected);
        let nw = text_fit(b.painter(), pos2(r.left() + 42.0, r.center().y), Align2::LEFT_CENTER, &who, fm(14.0), pal.header, w * 0.35);
        let text = if m.content.is_empty() { "Attachment".to_owned() } else { markup::plain_preview(&m.content, c) };
        text_fit(b.painter(), pos2(r.left() + 50.0 + nw, r.center().y), Align2::LEFT_CENTER, &text, f(14.0), pal.secondary, w - nw - 62.0);
        b.add_space(16.0);
    } else if can_private {
        check(&mut b, &mut nt.private, RichText::new("Private Thread").font(fm(16.0)).color(pal.header));
        b.add_space(4.0);
        b.add(egui::Label::new(RichText::new("Only people you invite and moderators can see it.").font(f(14.0)).color(pal.secondary)).wrap());
        b.add_space(16.0);
    }

    form_label(&mut b, "Starter Message", nt.message.is_none());
    let key = format!("new:{}", nt.parent);
    let draft = c.drafts.entry(key).or_default();
    let frame = egui::Frame::new().fill(pal.input).corner_radius(8).stroke(Stroke::new(1.0, tint(0.122))).inner_margin(egui::Margin::symmetric(11, 9));
    b.add(
        egui::TextEdit::multiline(&mut draft.text)
            .frame(frame)
            .hint_text(RichText::new("Enter a message to start the conversation!").color(pal.muted).font(f(16.0)))
            .desired_width(w - 24.0)
            .desired_rows(3)
            .font(f(16.0)),
    );
    let ready = (nt.message.is_some() || !draft.text.trim().is_empty()) && !nt.sending;
    b.add_space(16.0);
    let label = if nt.sending { "Creating..." } else { "Create Thread" };
    let go = wide_button(&mut b, label, pal.accent, w, ready).clicked();
    if before != (nt.name.clone(), nt.private) || go {
        acts.push(Action::Do(Do::SetSide(Side::New(nt))));
    }
    if go {
        acts.push(Action::Do(Do::CreateThread));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(5), "5 seconds");
        assert_eq!(duration(60), "1 minute");
        assert_eq!(duration(120), "2 minutes");
        assert_eq!(duration(21_600), "6 hours");
        assert_eq!(duration(259_200), "3 days");
    }

    #[test]
    fn counts_cap_at_fifty() {
        assert_eq!(count_label(0), "0 Messages");
        assert_eq!(count_label(1), "1 Message");
        assert_eq!(count_label(50), "50 Messages");
        assert_eq!(count_label(51), "50+ Messages");
    }
}

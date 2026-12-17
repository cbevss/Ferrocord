//! Search results: the panel that takes the member list's place.

use super::client::{Action, Client};
use super::icons::{self, Icon};
use super::net::Do;
use super::popovers::mini_message;
use super::widgets::*;
use crate::theme::p;
use eframe::egui::{self, Align2, CursorIcon, Id, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

pub const W: f32 = 418.0;
/// Discord answers with this many messages at a time.
const PAGE: usize = 25;

fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn result_count(n: u64) -> String {
    match n {
        0 => "No Results".to_owned(),
        1 => "1 Result".to_owned(),
        n => format!("{} Results", commas(n)),
    }
}

pub fn panel(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    let s = &c.more.search;
    ui.painter().rect_filled(rect, 0.0, pal.sidebar);
    ui.painter().line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0, tint(0.078)));

    // "12 Results" and the order they come in.
    let head = Rect::from_min_size(rect.min, vec2(rect.width(), 56.0));
    let title = if s.loading { "Searching...".to_owned() } else { result_count(s.total) };
    ui.painter().text(pos2(head.left() + 16.0, head.center().y), Align2::LEFT_CENTER, title, f(16.0), pal.header);
    let mut x = head.right() - 16.0;
    for (label, oldest) in [("Old", true), ("New", false)] {
        let w = text_width(ui.ctx(), label, fm(14.0)) + 16.0;
        let r = Rect::from_min_size(pos2(x - w, head.center().y - 14.0), vec2(w, 28.0));
        let resp = ui.interact(r, Id::new(("search-order", label)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let on = s.oldest_first == oldest;
        if on || resp.hovered() {
            ui.painter().rect_filled(r, 4.0, tint(if on { 0.2 } else { 0.122 }));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, fm(14.0), if on || resp.hovered() { pal.header } else { pal.secondary });
        if resp.clicked() && !on {
            acts.push(Action::Do(Do::Search { offset: 0, oldest_first: oldest }));
        }
        x -= w + 4.0;
    }
    hline(ui.painter(), head.left(), head.right(), head.bottom());

    let body = Rect::from_min_max(pos2(rect.left(), head.bottom() + 1.0), rect.max);
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("search-results").max_rect(body));
    if let Some(e) = &s.error {
        inner.painter().text(body.center_top() + vec2(0.0, 80.0), Align2::CENTER_CENTER, format!("Search failed: {e}"), f(14.0), pal.red);
        return;
    }
    if s.loading {
        inner.painter().text(body.center_top() + vec2(0.0, 80.0), Align2::CENTER_CENTER, "Searching...", f(16.0), pal.muted);
        return;
    }
    if s.hits.is_empty() {
        let at = body.center_top() + vec2(0.0, 80.0);
        icons::paint(inner.painter(), Rect::from_center_size(at, Vec2::splat(40.0)), Icon::Search, pal.muted);
        inner.painter().text(at + vec2(0.0, 44.0), Align2::CENTER_CENTER, "No results found.", f(16.0), pal.secondary);
        return;
    }
    egui::ScrollArea::vertical().id_salt(("search-scroll", s.seq)).auto_shrink([false, false]).show(&mut inner, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let width = ui.available_width() - 32.0;
        let mut last_channel: Option<&str> = None;
        for m in &s.hits {
            // A heading whenever the channel changes.
            if last_channel != Some(m.channel_id.as_str()) {
                last_channel = Some(m.channel_id.as_str());
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                let name = match c.find_channel(&m.channel_id) {
                    Some(ch) if ch.guild_id.is_some() => format!("#{}", ch.name),
                    Some(ch) => c.dm_title(ch),
                    None => "Unknown channel".to_owned(),
                };
                text_fit(ui.painter(), pos2(r.left() + 16.0, r.bottom() - 12.0), Align2::LEFT_CENTER, &name, fh(14.0), pal.header, width);
            }
            ui.add_space(4.0);
            let top = ui.cursor().top();
            let slot = ui.painter().add(egui::Shape::Noop);
            let (_, hovered) = ui
                .scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(ui.cursor().left() + 16.0, top), vec2(width, f32::INFINITY))), |ui| mini_message(ui, c, m, width, "search", acts))
                .inner;
            let card = Rect::from_min_max(pos2(ui.min_rect().left() + 16.0, top), pos2(ui.min_rect().left() + 16.0 + width, ui.cursor().top() + 6.0));
            ui.painter().set(slot, egui::Shape::rect_filled(card, 8.0, if hovered { pal.message_hover } else { pal.chat }));
            ui.painter().rect_stroke(card, 8.0, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside);
            ui.add_space(6.0);
            if hovered {
                let r = Rect::from_min_size(pos2(card.right() - 52.0, card.top() + 8.0), vec2(44.0, 24.0));
                let resp = ui.interact(r, Id::new(("search-jump", &m.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect(r, 4.0, if resp.hovered() { pal.selected } else { pal.rail }, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "Jump", fm(12.0), pal.header);
                if resp.clicked() {
                    acts.push(Action::Do(Do::Jump { channel_id: m.channel_id.clone(), message_id: m.id.clone() }));
                }
            }
        }
        // Pages
        let pages = (s.total as usize).div_ceil(PAGE).max(1);
        if pages > 1 {
            let page = s.offset / PAGE;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
            let mut go = |ui: &mut Ui, cx: f32, label: &str, target: Option<usize>| {
                let w = text_width(ui.ctx(), label, fm(14.0)) + 20.0;
                let b = Rect::from_center_size(pos2(cx, r.center().y), vec2(w, 32.0));
                let resp = ui.interact(b, Id::new(("search-page", label)), if target.is_some() { Sense::click() } else { Sense::hover() });
                let live = target.is_some();
                ui.painter().rect(b, 8.0, if live && resp.hovered() { tint(0.2) } else { tint(0.078) }, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside);
                ui.painter().text(b.center(), Align2::CENTER_CENTER, label, fm(14.0), if live { pal.header } else { pal.muted });
                if let Some(t) = target.filter(|_| resp.on_hover_cursor(CursorIcon::PointingHand).clicked()) {
                    acts.push(Action::Do(Do::Search { offset: t * PAGE, oldest_first: s.oldest_first }));
                }
            };
            go(ui, r.center().x - 110.0, "Back", page.checked_sub(1));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("Page {} of {}", page + 1, pages), fm(14.0), pal.secondary);
            go(ui, r.center().x + 110.0, "Next", (page + 1 < pages).then_some(page + 1));
        }
        ui.add_space(16.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_like_discord() {
        assert_eq!(result_count(0), "No Results");
        assert_eq!(result_count(1), "1 Result");
        assert_eq!(result_count(1284), "1,284 Results");
        assert_eq!(result_count(1_000_000), "1,000,000 Results");
    }
}

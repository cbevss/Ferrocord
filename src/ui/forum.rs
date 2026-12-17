//! Forum channels: the post list, the new post form, and tags.

use super::client::{Action, Client};
use super::icons::{self, Icon};
use super::markup::{self, Cx};
use super::net::Do;
use super::state::{ForumUi, Popover};
use super::widgets::*;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};

/// One forum tag as a pill. `on` fills it with the accent colour.
pub fn tag_pill(ui: &mut Ui, t: &ForumTag, height: f32, radius: f32, on: bool, clickable: bool) -> eframe::egui::Response {
    let pal = p();
    let size = if height >= 30.0 { 14.0 } else { 12.0 };
    let emoji = t.emoji.as_ref().map(|e| e.image_url().unwrap_or_else(|| twemoji_url(&e.name)));
    let lead = if emoji.is_some() { size + 6.0 } else { 0.0 };
    let w = text_width(ui.ctx(), &t.name, fm(size)) + lead + if height >= 30.0 { 24.0 } else { 16.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, height), if clickable { Sense::click() } else { Sense::hover() });
    let fill = if on { pal.accent } else if clickable && resp.hovered() { pal.selected } else { pal.hover };
    ui.painter().rect_filled(r, radius, fill);
    if clickable && !on {
        ui.painter().rect_stroke(r, radius, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    }
    let mut x = r.left() + if height >= 30.0 { 12.0 } else { 8.0 };
    if let Some(url) = emoji {
        paint_url(ui.painter(), &url, Rect::from_center_size(pos2(x + size / 2.0 + 1.0, r.center().y), Vec2::splat(size + 2.0)));
        x += lead;
    }
    let fg = if on { eframe::egui::Color32::WHITE } else { pal.text };
    ui.painter().text(pos2(x, r.center().y), Align2::LEFT_CENTER, &t.name, fm(size), fg);
    if clickable { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// Pick up to five tags for a post.
pub fn tag_picker(ui: &mut Ui, tags: &[ForumTag], picked: &mut Vec<String>, width: f32) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), eframe::egui::Layout::left_to_right(eframe::egui::Align::Min).with_main_wrap(true), |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for t in tags {
            let on = picked.contains(&t.id);
            if tag_pill(ui, t, 30.0, 15.0, on, true).clicked() {
                if on {
                    picked.retain(|id| id != &t.id);
                } else if picked.len() < 5 {
                    picked.push(t.id.clone());
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------
// The forum page
// ---------------------------------------------------------------------------

const PAD: f32 = 16.0;

/// A forum channel: search and "New Post", tag filters, then the posts.
pub fn view(ui: &mut Ui, rect: Rect, c: &mut Client, forum: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    let (open, old, gallery) = {
        let Some(g) = forum.guild_id.as_deref().and_then(|g| c.guild(g)) else { return };
        let (open, old) = c.forum_posts(g, forum);
        (open, old, c.forum_gallery(forum))
    };
    // The form's state is edited in place, so take it out while drawing.
    let mut f = c.more.forums.remove(&forum.id).unwrap_or_default();
    let before = (f.tags.clone(), f.search.clone());
    let can_post = c.can_send(forum);
    let page = c.more.pages.get(&forum.id);
    let (loading, has_more, loaded_old) = (page.is_some_and(|p| p.loading), page.is_some_and(|p| p.has_more), page.map(|p| p.archived.len()));
    let mut missing: Vec<String> = Vec::new();

    let mut child = ui.new_child(UiBuilder::new().id_salt(("forum", &forum.id)).max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    let out = egui::ScrollArea::vertical().id_salt(("forum-scroll", &forum.id)).auto_shrink(false).show(&mut child, |ui| {
        let c: &Client = c;
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width() - PAD * 2.0;
        let left = ui.cursor().left() + PAD;
        ui.add_space(PAD);

        if f.composing {
            new_post(ui, c, forum, &mut f, left, w, acts);
        } else {
            // Search, with "New Post" at its right end.
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
            let r = Rect::from_min_max(pos2(left, r.top()), pos2(left + w, r.bottom()));
            ui.painter().rect(r, 8.0, pal.input, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside);
            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), Vec2::splat(20.0)), Icon::Search, pal.muted);
            let btn_w = if can_post { 116.0 } else { 0.0 };
            let field = Rect::from_min_max(pos2(r.left() + 44.0, r.top() + 4.0), pos2(r.right() - btn_w - 8.0, r.bottom() - 4.0));
            let hint = if can_post { "Search or create a post..." } else { "Search posts..." };
            let edit = egui::TextEdit::singleline(&mut f.search)
                .id(egui::Id::new(("forum-search", &forum.id)))
                .frame(egui::Frame::NONE)
                .hint_text(RichText::new(hint).color(pal.muted).font(f16()))
                .vertical_align(egui::Align::Center)
                .font(f16());
            let resp = ui.put(field, edit);
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if can_post {
                let b = Rect::from_min_max(pos2(r.right() - btn_w, r.top() + 8.0), pos2(r.right() - 8.0, r.bottom() - 8.0));
                let br = ui.interact(b, egui::Id::new(("new-post", &forum.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect_filled(b, 8.0, if br.hovered() { pal.accent.gamma_multiply(0.85) } else { pal.accent });
                icons::paint(ui.painter(), Rect::from_center_size(pos2(b.left() + 18.0, b.center().y), Vec2::splat(16.0)), Icon::Message, Color32::WHITE);
                ui.painter().text(pos2(b.left() + 32.0, b.center().y), Align2::LEFT_CENTER, "New Post", fm(14.0), Color32::WHITE);
                if br.clicked() || (enter && !f.search.trim().is_empty()) {
                    f.composing = true;
                    f.title = std::mem::take(&mut f.search);
                }
            }
        }
        ui.add_space(PAD);

        // "Sort & View" and the tag filters
        let row_top = ui.cursor().top();
        let mut row = ui.new_child(
            UiBuilder::new().max_rect(Rect::from_min_size(pos2(left, row_top), vec2(w, 10_000.0))).layout(egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true)),
        );
        row.spacing_mut().item_spacing = Vec2::splat(8.0);
        let label_w = text_width(row.ctx(), "Sort & View", fm(14.0));
        let (sr, sresp) = row.allocate_exact_size(vec2(label_w + 48.0, 32.0), Sense::click());
        let sresp = sresp.on_hover_cursor(CursorIcon::PointingHand);
        row.painter().rect_filled(sr, 16.0, tint(if sresp.hovered() { 0.161 } else { 0.078 }));
        icons::paint(row.painter(), Rect::from_center_size(pos2(sr.left() + 20.0, sr.center().y), Vec2::splat(16.0)), Icon::Sort, pal.text);
        row.painter().text(pos2(sr.left() + 34.0, sr.center().y), Align2::LEFT_CENTER, "Sort & View", fm(14.0), pal.text);
        if sresp.clicked() {
            acts.push(Action::Do(Do::Popover(Popover::ForumView { channel_id: forum.id.clone(), anchor: pos2(sr.left() + 236.0, sr.bottom()) })));
        }
        for t in &forum.tags {
            let on = f.tags.contains(&t.id);
            if tag_pill(&mut row, t, 32.0, 16.0, on, true).clicked() {
                if on {
                    f.tags.retain(|id| id != &t.id);
                } else {
                    f.tags.push(t.id.clone());
                }
            }
        }
        if !f.tags.is_empty() && link(&mut row, "Clear all") {
            f.tags.clear();
        }
        ui.advance_cursor_after_rect(Rect::from_min_max(pos2(left, row_top), pos2(left + w, row.min_rect().bottom())));
        ui.add_space(PAD);

        // The channel topic doubles as the forum's guidelines.
        if let Some(topic) = forum.topic.as_deref().filter(|t| !t.is_empty() && f.search.is_empty() && f.tags.is_empty()) {
            let top = ui.cursor().top();
            let slot = ui.painter().add(Shape::Noop);
            let inner = Rect::from_min_size(pos2(left + PAD, top + PAD), vec2(w - PAD * 2.0, 10_000.0));
            let mut g = ui.new_child(UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            g.label(RichText::new("Post Guidelines").font(fh(16.0)).color(pal.header));
            g.add_space(8.0);
            let guild = forum.guild_id.as_deref().and_then(|g| c.guild(g));
            let cx = Cx { client: c, guild, key: "guidelines", size: 14.0, color: pal.secondary, allow_jumbo: false, inline_only: false };
            markup::show_blocks(&mut g, &markup::parse(topic, &cx), inner.width(), "guidelines", acts, c);
            let card = Rect::from_min_max(pos2(left, top), pos2(left + w, g.min_rect().bottom() + PAD));
            ui.painter().set(slot, egui::epaint::RectShape::new(card, 8.0, pal.floating, Stroke::new(1.0, tint(0.122)), StrokeKind::Inside));
            ui.advance_cursor_after_rect(card);
            ui.add_space(PAD);
        }

        if open.is_empty() && old.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
            let (title, hint) = if loading {
                ("Loading posts...", "")
            } else if f.search.is_empty() && f.tags.is_empty() {
                ("No posts yet", "Start the first conversation with New Post.")
            } else {
                ("No posts found", "Try another search, or clear the tag filters.")
            };
            ui.painter().circle_filled(pos2(r.center().x, r.top() + 64.0), 36.0, tint(0.122));
            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.center().x, r.top() + 64.0), Vec2::splat(36.0)), Icon::Forum, pal.muted);
            ui.painter().text(pos2(r.center().x, r.top() + 128.0), Align2::CENTER_CENTER, title, fm(16.0), pal.header);
            ui.painter().text(pos2(r.center().x, r.top() + 154.0), Align2::CENTER_CENTER, hint, f14(), pal.secondary);
            return;
        }
        for (i, list) in [&open, &old].into_iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            if i == 1 {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                let tw = text_width(ui.ctx(), "Older Posts", fh(12.0)) + 16.0;
                let line = Stroke::new(1.0, tint(0.122));
                ui.painter().line_segment([pos2(left, r.center().y), pos2(r.center().x - tw / 2.0, r.center().y)], line);
                ui.painter().line_segment([pos2(r.center().x + tw / 2.0, r.center().y), pos2(left + w, r.center().y)], line);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "Older Posts", fh(12.0), pal.muted);
                ui.add_space(8.0);
            }
            if gallery {
                let cols = ((w + PAD) / (260.0 + PAD)).floor().max(1.0);
                let cw = (w - PAD * (cols - 1.0)) / cols;
                for chunk in list.chunks(cols as usize) {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), cw * 0.5625 + 92.0), Sense::hover());
                    for (k, t) in chunk.iter().enumerate() {
                        let card = Rect::from_min_size(pos2(left + k as f32 * (cw + PAD), r.top()), vec2(cw, r.height()));
                        post_card(ui, c, forum, t, card, true, acts, &mut missing);
                    }
                    ui.add_space(PAD);
                }
            } else {
                for t in list {
                    let h = if t.applied_tags.is_empty() { 108.0 } else { 140.0 };
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
                    post_card(ui, c, forum, t, Rect::from_min_max(pos2(left, r.top()), pos2(left + w, r.bottom())), false, acts, &mut missing);
                    ui.add_space(8.0);
                }
            }
        }
        if loading {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "Loading more posts...", f14(), pal.muted);
        }
        ui.add_space(PAD);
    });

    // Fetch what the page still needs: opening messages, and older posts as you reach the end.
    if !missing.is_empty() {
        acts.push(Action::Do(Do::Openers { forum_id: forum.id.clone(), ids: missing }));
    }
    let near_end = out.state.clamped_offset().y + out.inner_rect.height() > out.content_size.y - 300.0;
    let changed = before != (f.tags.clone(), f.search.clone());
    let offset = match loaded_old {
        None => Some(0),
        Some(_) if changed => Some(0),
        Some(n) if has_more && near_end && !loading => Some(n),
        _ => None,
    };
    if let Some(offset) = offset.filter(|_| !loading || changed) {
        acts.push(Action::Do(Do::ThreadPage { channel_id: forum.id.clone(), tags: f.tags.clone(), match_all: f.match_all, offset }));
    }
    c.more.forums.insert(forum.id.clone(), f);
}

fn f14() -> egui::FontId {
    f(14.0)
}

fn f16() -> egui::FontId {
    f(16.0)
}

/// Underlined-on-hover text that acts as a button.
fn link(ui: &mut Ui, text: &str) -> bool {
    let pal = p();
    let w = text_width(ui.ctx(), text, fm(14.0));
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, fm(14.0), pal.link);
    if resp.hovered() {
        ui.painter().line_segment([pos2(r.left(), r.center().y + 9.0), pos2(r.right(), r.center().y + 9.0)], Stroke::new(1.0, pal.link));
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// The form that replaces the search box while you write a post.
fn new_post(ui: &mut Ui, c: &Client, forum: &Channel, f: &mut ForumUi, left: f32, w: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let top = ui.cursor().top();
    let slot = ui.painter().add(Shape::Noop);
    let inner = Rect::from_min_size(pos2(left + PAD, top + PAD), vec2(w - PAD * 2.0, 10_000.0));
    let mut b = ui.new_child(UiBuilder::new().id_salt(("new-post-form", &forum.id)).max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    b.spacing_mut().item_spacing.y = 0.0;
    let title = egui::TextEdit::singleline(&mut f.title)
        .id(egui::Id::new(("post-title", &forum.id)))
        .frame(egui::Frame::NONE)
        .hint_text(RichText::new("Title").color(pal.muted).font(fh(20.0)))
        .desired_width(inner.width() - 40.0)
        .char_limit(100)
        .font(fh(20.0));
    let tr = b.add(title);
    if f.title.is_empty() && f.text.is_empty() && !b.memory(|m| m.focused().is_some()) {
        tr.request_focus();
    }
    // Close, at the top-right corner.
    let x = Rect::from_min_size(pos2(inner.right() - 28.0, inner.top()), Vec2::splat(28.0));
    let xr = ui.interact(x, egui::Id::new(("post-close", &forum.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Close");
    icons::paint(ui.painter(), x.shrink(5.0), Icon::Close, if xr.hovered() { pal.header } else { pal.secondary });
    b.add_space(12.0);
    let text = egui::TextEdit::multiline(&mut f.text)
        .id(egui::Id::new(("post-text", &forum.id)))
        .frame(egui::Frame::NONE)
        .hint_text(RichText::new("Enter a message...").color(pal.muted).font(f16()))
        .desired_width(inner.width())
        .desired_rows(4)
        .font(f16());
    b.add(text);
    b.add_space(12.0);
    let must_tag = forum.flags & CH_FLAG_REQUIRE_TAG != 0;
    if !forum.tags.is_empty() {
        hline(b.painter(), inner.left(), inner.right(), b.cursor().top());
        b.add_space(12.0);
        let note = if must_tag { "Tags (pick at least one)" } else { "Tags" };
        b.label(RichText::new(note).font(fm(12.0)).color(pal.muted));
        b.add_space(8.0);
        let allowed: Vec<ForumTag> = forum.tags.iter().filter(|t| !t.moderated || c.perms(forum) & MANAGE_THREADS != 0).cloned().collect();
        tag_picker(&mut b, &allowed, &mut f.post_tags, inner.width());
        b.add_space(12.0);
    }
    hline(b.painter(), inner.left(), inner.right(), b.cursor().top());
    b.add_space(12.0);
    let ready = !f.title.trim().is_empty() && !f.text.trim().is_empty() && (!must_tag || !f.post_tags.is_empty()) && !f.sending;
    let (row, _) = b.allocate_exact_size(vec2(inner.width(), 32.0), Sense::hover());
    let pb = Rect::from_min_max(pos2(row.right() - 80.0, row.top()), row.max);
    let pr = ui.interact(pb, egui::Id::new(("post-send", &forum.id)), if ready { Sense::click() } else { Sense::hover() });
    let fill = if !ready { pal.accent.gamma_multiply(0.5) } else if pr.hovered() { pal.accent.gamma_multiply(0.85) } else { pal.accent };
    ui.painter().rect_filled(pb, 8.0, fill);
    ui.painter().text(pb.center(), Align2::CENTER_CENTER, if f.sending { "Posting..." } else { "Post" }, fm(14.0), Color32::WHITE);
    if ready && pr.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        acts.push(Action::Do(Do::CreatePost(forum.id.clone())));
    }
    let card = Rect::from_min_max(pos2(left, top), pos2(left + w, b.min_rect().bottom() + PAD));
    ui.painter().set(slot, egui::epaint::RectShape::new(card, 8.0, pal.input, Stroke::new(1.0, tint(0.2)), StrokeKind::Inside));
    ui.advance_cursor_after_rect(card);
    if xr.clicked() || (b.input(|i| i.key_pressed(egui::Key::Escape)) && !f.sending) {
        f.composing = false;
    }
}

/// One post in the list (wide) or the gallery (tall, picture on top).
#[allow(clippy::too_many_arguments)]
fn post_card(ui: &mut Ui, c: &Client, forum: &Channel, t: &Channel, card: Rect, tall: bool, acts: &mut Vec<Action>, missing: &mut Vec<String>) {
    let pal = p();
    if !ui.is_rect_visible(card) {
        return;
    }
    let resp = ui.interact(card, egui::Id::new(("post", &t.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let showing = c.side_thread() == Some(t.id.as_str());
    let fill = if showing { pal.selected } else if resp.hovered() { pal.message_hover } else { pal.floating };
    ui.painter().rect(card, 8.0, fill, Stroke::new(1.0, tint(if showing { 0.2 } else { 0.122 })), StrokeKind::Inside);
    let opener = c.more.openers.get(&t.id);
    if opener.is_none() {
        missing.push(t.id.clone());
    }
    let first = opener.and_then(|o| o.as_ref());
    let picture = first.and_then(|m| m.attachments.iter().find(|a| a.is_image() && !a.is_spoiler()));
    let mut text_r = card.shrink(PAD);
    if tall {
        let pic = Rect::from_min_size(card.min, vec2(card.width(), card.width() * 0.5625));
        let corners = egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
        ui.painter().rect_filled(pic.shrink(1.0), corners, tint(0.078));
        match picture {
            Some(a) => egui::Image::new(super::chat::proxied(&a.url, 520, 292)).corner_radius(corners).paint_at(ui, pic.shrink(1.0)),
            None => icons::paint(ui.painter(), Rect::from_center_size(pic.center(), Vec2::splat(40.0)), Icon::Image, pal.muted),
        }
        text_r.min.y = pic.bottom() + 12.0;
    } else if let Some(a) = picture {
        let pic = Rect::from_min_size(pos2(card.right() - PAD - 76.0, card.center().y - 38.0), Vec2::splat(76.0));
        egui::Image::new(super::chat::proxied(&a.url, 152, 152)).corner_radius(8.0).paint_at(ui, pic);
        text_r.max.x = pic.left() - PAD;
    }
    let mut y = text_r.top();
    if !tall && !t.applied_tags.is_empty() {
        let mut row = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(text_r.left(), y), vec2(text_r.width(), 24.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        row.spacing_mut().item_spacing.x = 8.0;
        for tag in forum.tags.iter().filter(|tag| t.applied_tags.contains(&tag.id)).take(4) {
            tag_pill(&mut row, tag, 24.0, 4.0, false, false);
        }
        y += 32.0;
    }
    // Title, with pinned and locked marks.
    let unread = c.is_unread(t) && !t.archived();
    let mut x = text_r.left();
    for (on, icon) in [(t.pinned_post(), Icon::Pin), (t.locked(), Icon::Lock)] {
        if on {
            icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 8.0, y + 11.0), Vec2::splat(16.0)), icon, pal.secondary);
            x += 22.0;
        }
    }
    text_fit(ui.painter(), pos2(x, y + 11.0), Align2::LEFT_CENTER, &t.name, fh(16.0), if unread { pal.header } else { pal.text }, text_r.right() - x);
    y += 26.0;
    // Who wrote it and how it starts.
    match opener {
        Some(Some(m)) => {
            let guild = forum.guild_id.as_deref().and_then(|g| c.guild(g));
            let name = c.author_name(&m.author, m.nick.as_deref());
            let col = c.member_color(guild, &m.author.id, &m.member_roles).unwrap_or(pal.header);
            let nw = text_fit(ui.painter(), pos2(text_r.left(), y + 10.0), Align2::LEFT_CENTER, &format!("{name}:"), fm(14.0), col, text_r.width() * 0.4);
            let body = if m.content.is_empty() { "(attachment)".to_owned() } else { markup::plain_preview(&m.content, c).replace("**", "").replace("__", "").replace("~~", "").replace("||", "").replace('`', "") };
            text_fit(ui.painter(), pos2(text_r.left() + nw + 4.0, y + 10.0), Align2::LEFT_CENTER, &body, f14(), pal.secondary, text_r.width() - nw - 4.0);
        }
        Some(None) => {
            ui.painter().text(pos2(text_r.left(), y + 10.0), Align2::LEFT_CENTER, "Original message was deleted", f14(), pal.muted);
        }
        None => {
            ui.painter().rect_filled(Rect::from_min_size(pos2(text_r.left(), y + 4.0), vec2((text_r.width() * 0.6).min(320.0), 12.0)), 6.0, tint(0.122));
        }
    }
    // Message count and last activity along the bottom.
    let fy = text_r.bottom() - 10.0;
    icons::paint(ui.painter(), Rect::from_center_size(pos2(text_r.left() + 8.0, fy), Vec2::splat(16.0)), Icon::Message, pal.muted);
    let count = if t.message_count > 50 { "50+".to_owned() } else { t.message_count.to_string() };
    let cw = text_fit(ui.painter(), pos2(text_r.left() + 22.0, fy), Align2::LEFT_CENTER, &count, fm(12.0), pal.muted, 60.0);
    ui.painter().circle_filled(pos2(text_r.left() + 32.0 + cw, fy), 2.0, tint(0.4));
    ui.painter().text(pos2(text_r.left() + 42.0 + cw, fy), Align2::LEFT_CENTER, ago(t.last_activity_ms()), fm(12.0), pal.muted);
    if unread {
        ui.painter().text(pos2(text_r.right(), fy), Align2::RIGHT_CENTER, "New", fh(12.0), pal.link);
    }
    if resp.clicked() {
        acts.push(Action::Do(Do::OpenThread { id: t.id.clone(), beside: true }));
    }
    resp.context_menu(|ui| super::popups::channel_menu(ui, c, t, acts));
}

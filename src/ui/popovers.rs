//! Small windows that hang off header buttons: threads, pinned messages,
//! notification settings, the inbox and a forum's "Sort & View".

use super::client::{Action, Client};
use super::icons::{self, Icon};
use super::markup::{self, Cx};
use super::net::Do;
use super::popups::{menu_item, menu_radio, menu_sep};
use super::state::{ForumSort, InboxTab, Popover};
use super::widgets::*;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Key, Order, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};

pub fn show(ctx: &egui::Context, c: &mut Client, acts: &mut Vec<Action>) {
    let Some(pop) = c.more.popover.clone() else { return };
    match pop {
        Popover::Threads { channel_id, anchor, .. } => threads(ctx, c, &channel_id, anchor, acts),
        Popover::Pins { channel_id, anchor } => pins(ctx, c, &channel_id, anchor, acts),
        Popover::Notify { channel_id, anchor } => notify(ctx, c, &channel_id, anchor, acts),
        Popover::Inbox { tab, anchor } => inbox(ctx, c, tab, anchor, acts),
        Popover::ForumView { channel_id, anchor } => forum_view(ctx, c, &channel_id, anchor, acts),
    }
}

/// The floating card. Its top-right corner hangs just under `anchor`.
fn shell(ctx: &egui::Context, name: &str, anchor: Pos2, width: f32, acts: &mut Vec<Action>, add: impl FnOnce(&mut Ui, &mut Vec<Action>)) {
    let pal = p();
    let screen = ctx.content_rect();
    let x = (anchor.x - width).clamp(screen.left() + 8.0, (screen.right() - width - 8.0).max(screen.left() + 8.0));
    let out = egui::Area::new(Id::new(("popover", name))).order(Order::Foreground).fixed_pos(pos2(x, anchor.y + 8.0)).show(ctx, |ui| {
        egui::Frame::new()
            .fill(pal.floating)
            .stroke(Stroke::new(1.0, tint(0.122)))
            .corner_radius(8)
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
            .show(ui, |ui| {
                ui.set_width(width - 2.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                add(ui, acts);
            });
    });
    if ctx.input(|i| i.key_pressed(Key::Escape)) || out.response.clicked_elsewhere() {
        acts.push(Action::Do(Do::ClosePopover));
    }
}

/// How tall a popover's list may get.
fn list_h(ctx: &egui::Context, anchor: Pos2, used: f32) -> f32 {
    (ctx.content_rect().bottom() - anchor.y - used - 24.0).clamp(160.0, 640.0)
}

/// Icon and title at the top of a popover. Returns the rest of the row for extra controls.
fn title_row(ui: &mut Ui, icon: Icon, title: &str) -> Rect {
    let pal = p();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 28.0, r.center().y), Vec2::splat(24.0)), icon, pal.secondary);
    let w = text_fit(ui.painter(), pos2(r.left() + 48.0, r.center().y), Align2::LEFT_CENTER, title, fh(16.0), pal.header, 200.0);
    Rect::from_min_max(pos2(r.left() + 48.0 + w + 16.0, r.top()), pos2(r.right() - 16.0, r.bottom()))
}

fn empty(ui: &mut Ui, icon: Icon, title: &str, hint: &str) {
    let pal = p();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 200.0), Sense::hover());
    let circle = pos2(r.center().x, r.top() + 64.0);
    ui.painter().circle_filled(circle, 36.0, tint(0.122));
    icons::paint(ui.painter(), Rect::from_center_size(circle, Vec2::splat(36.0)), icon, pal.muted);
    ui.painter().text(pos2(r.center().x, r.top() + 128.0), Align2::CENTER_CENTER, title, fm(16.0), pal.header);
    text_fit(ui.painter(), pos2(r.center().x, r.top() + 154.0), Align2::CENTER_CENTER, hint, f(14.0), pal.secondary, r.width() - 48.0);
}

/// A small quiet button drawn at a fixed place.
fn chip(ui: &mut Ui, r: Rect, id: Id, label: &str) -> bool {
    let pal = p();
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().rect(r, 4.0, if resp.hovered() { pal.selected } else { pal.rail }, Stroke::new(1.0, tint(0.122)), egui::StrokeKind::Inside);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, fh(12.0), if resp.hovered() { pal.header } else { pal.secondary });
    resp.clicked()
}

/// A message shown outside its channel: in pins, the inbox and search results.
/// Returns its rectangle and whether the mouse is over it.
pub fn mini_message(ui: &mut Ui, c: &Client, m: &Message, width: f32, key: &str, acts: &mut Vec<Action>) -> (Rect, bool) {
    let pal = p();
    let guild = m.guild_id.as_deref().and_then(|g| c.guild(g));
    let (left, top) = (ui.cursor().left(), ui.cursor().top());
    let slot = ui.painter().add(Shape::Noop);
    let body = Rect::from_min_max(pos2(left + 64.0, top + 10.0), pos2(left + width - 12.0, top + 100_000.0));
    let mut b = ui.new_child(UiBuilder::new().id_salt((key, &m.id)).max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
    b.spacing_mut().item_spacing.y = 2.0;
    let (line, _) = b.allocate_exact_size(vec2(body.width(), 22.0), Sense::hover());
    let name = c.author_name(&m.author, m.nick.as_deref());
    let col = c.member_color(guild, &m.author.id, &m.member_roles).unwrap_or(pal.header);
    let mut x = line.left() + text_fit(b.painter(), pos2(line.left(), line.center().y), Align2::LEFT_CENTER, &name, fm(16.0), col, body.width() * 0.6) + 4.0;
    if m.author.bot {
        x += tag(b.painter(), pos2(x, line.center().y), "APP") + 4.0;
    }
    b.painter().text(pos2(x, line.center().y + 1.0), Align2::LEFT_CENTER, format_stamp(&m.timestamp), fm(12.0), pal.channel);
    let id_key = format!("{key}:{}", m.id);
    if !m.content.is_empty() {
        let cx = Cx { client: c, guild, key: &id_key, size: 16.0, color: pal.text, allow_jumbo: false, inline_only: false };
        let blocks = markup::parse(&m.content, &cx);
        markup::show_blocks(&mut b, &blocks, body.width(), &id_key, acts, c);
    }
    for a in &m.attachments {
        if a.is_image() && !a.is_spoiler() {
            let (w, h) = (a.width.unwrap_or(400).max(1) as f32, a.height.unwrap_or(300).max(1) as f32);
            let s = (body.width().min(300.0) / w).min(200.0 / h).min(1.0);
            let (r, _) = b.allocate_exact_size(vec2(w * s, h * s), Sense::hover());
            if b.is_rect_visible(r) {
                egui::Image::new(super::chat::proxied(&a.url, (r.width() * 1.5) as u32, (r.height() * 1.5) as u32)).corner_radius(8.0).paint_at(&b, r);
            }
        } else {
            let (r, _) = b.allocate_exact_size(vec2(body.width(), 22.0), Sense::hover());
            icons::paint(b.painter(), Rect::from_center_size(pos2(r.left() + 8.0, r.center().y), Vec2::splat(16.0)), Icon::File, pal.secondary);
            text_fit(b.painter(), pos2(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, &a.filename, f(14.0), pal.link, r.width() - 24.0);
        }
    }
    if m.content.is_empty() && m.attachments.is_empty() {
        let what = if !m.stickers.is_empty() { "Sticker" } else if !m.embeds.is_empty() { "Embed" } else { "Message" };
        b.label(RichText::new(what).font(f(14.0)).color(pal.muted).italics());
    }
    let rect = Rect::from_min_max(pos2(left, top), pos2(left + width, b.min_rect().bottom() + 10.0));
    ui.advance_cursor_after_rect(rect);
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter().set(slot, Shape::rect_filled(rect, 4.0, pal.message_hover));
    }
    paint_image(ui, Rect::from_min_size(pos2(left + 12.0, top + 12.0), Vec2::splat(40.0)), 20.0, Some(&m.author.avatar_url_sized(80, false)), &name, pal.selected);
    (rect, hovered)
}

/// "Jump" at the top-right of a hovered message card.
fn jump_chip(ui: &mut Ui, card: Rect, m: &Message, key: &str, acts: &mut Vec<Action>) {
    let r = Rect::from_min_size(pos2(card.right() - 56.0, card.top() + 8.0), vec2(44.0, 24.0));
    if chip(ui, r, Id::new((key, "jump", &m.id)), "Jump") {
        acts.push(Action::Do(Do::ClosePopover));
        acts.push(Action::Do(Do::Jump { channel_id: m.channel_id.clone(), message_id: m.id.clone() }));
    }
}

// ---------------------------------------------------------------------------
// Pinned messages
// ---------------------------------------------------------------------------

fn pins(ctx: &egui::Context, c: &Client, channel_id: &str, anchor: Pos2, acts: &mut Vec<Action>) {
    let pal = p();
    let can_unpin = c.find_channel(channel_id).is_some_and(|ch| ch.guild_id.is_none() || c.perms(ch) & MANAGE_MESSAGES != 0);
    shell(ctx, "pins", anchor, 420.0, acts, |ui, acts| {
        title_row(ui, Icon::Pin, "Pinned Messages");
        hline(ui.painter(), ui.min_rect().left(), ui.min_rect().right(), ui.cursor().top());
        let Some(list) = c.more.pins.get(channel_id) else {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "Loading pinned messages...", f(14.0), pal.muted);
            return;
        };
        if list.is_empty() {
            return empty(ui, Icon::Pin, "No pinned messages yet", "Pin a message from its menu to keep it here.");
        }
        egui::ScrollArea::vertical().max_height(list_h(ctx, anchor, 60.0)).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let w = ui.available_width();
            for m in list {
                ui.add_space(8.0);
                let (left, top) = (ui.cursor().left() + 8.0, ui.cursor().top());
                let mut card = ui.new_child(UiBuilder::new().id_salt(("pin", &m.id)).max_rect(Rect::from_min_size(pos2(left, top), vec2(w - 16.0, 100_000.0))));
                let (rect, hovered) = mini_message(&mut card, c, m, w - 16.0, "pin", acts);
                ui.advance_cursor_after_rect(rect);
                ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, tint(0.122)), egui::StrokeKind::Inside);
                if hovered {
                    jump_chip(ui, Rect::from_min_max(rect.min, pos2(rect.right() - if can_unpin { 28.0 } else { 0.0 }, rect.bottom())), m, "pin", acts);
                    if can_unpin {
                        let x = Rect::from_min_size(pos2(rect.right() - 32.0, rect.top() + 8.0), Vec2::splat(24.0));
                        let resp = ui.interact(x, Id::new(("unpin", &m.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Unpin");
                        icons::paint(ui.painter(), x.shrink(5.0), Icon::Close, if resp.hovered() { pal.header } else { pal.secondary });
                        if resp.clicked() {
                            acts.push(super::popups::pin_toggle(m, !ui.input(|i| i.modifiers.shift)));
                        }
                    }
                }
            }
            ui.add_space(8.0);
        });
    });
}

// ---------------------------------------------------------------------------
// Threads
// ---------------------------------------------------------------------------

fn thread_row(ui: &mut Ui, c: &Client, t: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let r = r.shrink2(vec2(8.0, 2.0));
    if resp.hovered() {
        ui.painter().rect_filled(r, 8.0, tint(0.122));
    }
    let unread = c.is_unread(t) && !t.archived();
    text_fit(ui.painter(), pos2(r.left() + 12.0, r.top() + 20.0), Align2::LEFT_CENTER, &t.name, fh(16.0), if unread { pal.header } else { pal.text }, r.width() - 110.0);
    let mut x = r.left() + 12.0;
    let y = r.bottom() - 18.0;
    if let Some(u) = t.owner_id.as_deref().and_then(|id| c.users.get(id)) {
        let name = c.display_name(u, None);
        paint_image(ui, Rect::from_center_size(pos2(x + 8.0, y), Vec2::splat(16.0)), 8.0, Some(&u.avatar_url_sized(32, false)), &name, pal.selected);
        x += 22.0;
        x += text_fit(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, &name, fm(14.0), pal.secondary, 180.0);
        ui.painter().circle_filled(pos2(x + 8.0, y), 2.0, tint(0.4));
        x += 16.0;
    }
    ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, ago(t.last_activity_ms()), f(14.0), pal.muted);
    let count = super::threads::count_label(t.message_count);
    ui.painter().text(pos2(r.right() - 12.0, r.top() + 20.0), Align2::RIGHT_CENTER, count, fm(12.0), pal.muted);
    if resp.clicked() {
        acts.push(Action::Do(Do::OpenThread { id: t.id.clone(), beside: true }));
    }
    resp.context_menu(|ui| super::popups::channel_menu(ui, c, t, acts));
}

fn section(ui: &mut Ui, text: String) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    ui.painter().text(pos2(r.left() + 20.0, r.bottom() - 12.0), Align2::LEFT_CENTER, text.to_uppercase(), fh(12.0), p().muted);
}

fn threads(ctx: &egui::Context, c: &Client, channel_id: &str, anchor: Pos2, acts: &mut Vec<Action>) {
    let pal = p();
    let Some(ch) = c.find_channel(channel_id) else { return };
    let Some(g) = ch.guild_id.as_deref().and_then(|g| c.guild(g)) else { return };
    let can_create = c.perms(ch) & (CREATE_PUBLIC_THREADS | CREATE_PRIVATE_THREADS) != 0;
    shell(ctx, "threads", anchor, 510.0, acts, |ui, acts| {
        let rest = title_row(ui, Icon::Thread, "Threads");
        let sid = Id::new(("thread-search", channel_id));
        let mut q = ui.data(|d| d.get_temp::<String>(sid)).unwrap_or_default();
        let create_w = if can_create { 76.0 } else { 0.0 };
        let field_r = Rect::from_min_max(pos2(rest.left(), rest.center().y - 16.0), pos2(rest.right() - create_w, rest.center().y + 16.0));
        ui.painter().rect(field_r, 8.0, Color32::from_black_alpha(31), Stroke::new(1.0, tint(0.2)), egui::StrokeKind::Inside);
        let edit = egui::TextEdit::singleline(&mut q)
            .frame(egui::Frame::NONE)
            .hint_text(RichText::new("Search for Thread Name").color(pal.muted).font(f(14.0)))
            .vertical_align(egui::Align::Center)
            .font(f(14.0));
        if ui.put(Rect::from_min_max(pos2(field_r.left() + 9.0, field_r.top() + 1.0), pos2(field_r.right() - 28.0, field_r.bottom() - 1.0)), edit).changed() {
            ui.data_mut(|d| d.insert_temp(sid, q.clone()));
        }
        icons::paint(ui.painter(), Rect::from_center_size(pos2(field_r.right() - 16.0, field_r.center().y), Vec2::splat(16.0)), Icon::Search, pal.muted);
        if can_create {
            let b = Rect::from_min_max(pos2(rest.right() - 64.0, rest.center().y - 16.0), pos2(rest.right(), rest.center().y + 16.0));
            let resp = ui.interact(b, Id::new("thread-create"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(b, 8.0, if resp.hovered() { pal.accent.gamma_multiply(0.85) } else { pal.accent });
            ui.painter().text(b.center(), Align2::CENTER_CENTER, "Create", fm(14.0), Color32::WHITE);
            if resp.clicked() {
                acts.push(Action::Do(Do::NewThread { parent: channel_id.to_owned(), message: None }));
            }
        }
        hline(ui.painter(), ui.min_rect().left(), ui.min_rect().right(), ui.cursor().top());

        let needle = q.trim().to_lowercase();
        let hit = |t: &&Channel| needle.is_empty() || t.name.to_lowercase().contains(&needle);
        let active = c.active_threads(g, channel_id);
        let joined: Vec<&Channel> = active.iter().copied().filter(|t| t.joined).filter(hit).collect();
        let others: Vec<&Channel> = active.iter().copied().filter(|t| !t.joined).filter(hit).collect();
        let page = c.more.pages.get(channel_id);
        let older: Vec<&Channel> = page.map(|p| p.archived.iter().filter(hit).collect()).unwrap_or_default();
        let loading = page.is_some_and(|p| p.loading);
        if joined.is_empty() && others.is_empty() && older.is_empty() {
            if loading {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "Loading threads...", f(14.0), pal.muted);
            } else if needle.is_empty() {
                empty(ui, Icon::Thread, "No threads here yet", "Start one from any message, or with Create.");
            } else {
                empty(ui, Icon::Search, "No threads found", "Try a different name.");
            }
            return;
        }
        let plural = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let out = egui::ScrollArea::vertical().max_height(list_h(ctx, anchor, 60.0)).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if !joined.is_empty() {
                section(ui, plural(joined.len(), "Joined Thread"));
                joined.iter().for_each(|t| thread_row(ui, c, t, acts));
            }
            if !others.is_empty() {
                section(ui, plural(others.len(), "Other Active Thread"));
                others.iter().for_each(|t| thread_row(ui, c, t, acts));
            }
            if !older.is_empty() {
                section(ui, "Older Threads".to_owned());
                older.iter().for_each(|t| thread_row(ui, c, t, acts));
            }
            ui.add_space(8.0);
        });
        // Near the end of the list: fetch the next page of older threads.
        let near_end = out.state.clamped_offset().y + out.inner_rect.height() > out.content_size.y - 200.0;
        if let Some(p) = page.filter(|p| p.has_more && !p.loading && near_end) {
            acts.push(Action::Do(Do::ThreadPage { channel_id: channel_id.to_owned(), tags: Vec::new(), match_all: false, offset: p.archived.len() }));
        }
    });
}

// ---------------------------------------------------------------------------
// Notification settings
// ---------------------------------------------------------------------------

fn notify(ctx: &egui::Context, c: &Client, channel_id: &str, anchor: Pos2, acts: &mut Vec<Action>) {
    let Some(ch) = c.find_channel(channel_id) else { return };
    let Some(gid) = ch.guild_id.clone() else { return };
    shell(ctx, "notify", anchor, 236.0, acts, |ui, acts| {
        egui::Frame::new().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let close = |acts: &mut Vec<Action>| acts.push(Action::Do(Do::ClosePopover));
            if ch.is_thread() {
                let level = c.notify_level(ch);
                for (i, (label, flag)) in [("All Messages", THREAD_ALL_MESSAGES), ("Only @mentions", THREAD_ONLY_MENTIONS), ("Nothing", THREAD_NO_MESSAGES)].into_iter().enumerate() {
                    if menu_radio(ui, label, None, level == i as u8) {
                        if !ch.joined {
                            acts.push(Action::Do(Do::JoinThread { id: ch.id.clone(), join: true }));
                        }
                        acts.push(Action::Do(Do::ThreadNotify { id: ch.id.clone(), flags: flag }));
                        close(acts);
                    }
                }
                return;
            }
            let muted = c.channel_muted(&ch.id);
            let what = if ch.is_forum() { "Forum" } else { "Channel" };
            if menu_item(ui, &format!("{} {what}", if muted { "Unmute" } else { "Mute" }), Some(if muted { Icon::Bell } else { Icon::BellOff }), false) {
                acts.push(Action::Do(Do::ChannelMute { guild_id: gid.clone(), channel_id: ch.id.clone(), muted: !muted }));
                close(acts);
            }
            menu_sep(ui);
            let set = c.mutes.notify.get(&ch.id).copied();
            let default = match c.mutes.notify.get(&gid).copied().unwrap_or(0) {
                0 => "All Messages",
                1 => "Only @mentions",
                _ => "Nothing",
            };
            let rows: [(&str, Option<&str>, Option<u8>); 4] =
                [("Use Server Default", Some(default), None), ("All Messages", None, Some(0)), ("Only @mentions", None, Some(1)), ("Nothing", None, Some(2))];
            for (label, sub, level) in rows {
                if menu_radio(ui, label, sub, set == level) {
                    acts.push(Action::Do(Do::ChannelNotify { guild_id: gid.clone(), channel_id: ch.id.clone(), level }));
                    close(acts);
                }
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Forum "Sort & View"
// ---------------------------------------------------------------------------

fn forum_view(ctx: &egui::Context, c: &Client, channel_id: &str, anchor: Pos2, acts: &mut Vec<Action>) {
    let Some(ch) = c.find_channel(channel_id) else { return };
    let (sort, gallery) = (c.forum_sort(ch), c.forum_gallery(ch));
    let id = channel_id.to_owned();
    shell(ctx, "forum-view", anchor, 236.0, acts, |ui, acts| {
        egui::Frame::new().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let label = |ui: &mut Ui, text: &str| {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                ui.painter().text(pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, text.to_uppercase(), fh(12.0), p().muted);
            };
            label(ui, "Sort by");
            for (text, s) in [("Recently Active", ForumSort::Active), ("Date Posted", ForumSort::Posted)] {
                if menu_radio(ui, text, None, sort == s) {
                    acts.push(Action::Do(Do::Forum(id.clone(), Box::new(move |f| f.sort = Some(s)))));
                }
            }
            menu_sep(ui);
            label(ui, "View as");
            for (text, g) in [("List", false), ("Gallery", true)] {
                if menu_radio(ui, text, None, gallery == g) {
                    acts.push(Action::Do(Do::Forum(id.clone(), Box::new(move |f| f.gallery = Some(g)))));
                }
            }
            menu_sep(ui);
            if menu_item(ui, "Reset to default", None, false) {
                acts.push(Action::Do(Do::Forum(id.clone(), Box::new(|f| (f.sort, f.gallery) = (None, None)))));
                acts.push(Action::Do(Do::ClosePopover));
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Inbox
// ---------------------------------------------------------------------------

/// "#general" and the server it's in, above a message shown out of place.
fn place_row(ui: &mut Ui, c: &Client, channel_id: &str, right: f32) -> egui::Response {
    let pal = p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let Some(ch) = c.find_channel(channel_id) else { return resp };
    let cy = r.center().y + 2.0;
    let mut x = r.left() + 16.0;
    let name = if ch.guild_id.is_some() {
        icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(16.0)), super::chat::channel_icon(ch, true), pal.channel);
        x += 20.0;
        ch.name.clone()
    } else {
        c.dm_title(ch)
    };
    x += text_fit(ui.painter(), pos2(x, cy), Align2::LEFT_CENTER, &name, fh(14.0), if resp.hovered() { pal.header } else { pal.text }, 220.0);
    if let Some(g) = ch.guild_id.as_deref().and_then(|g| c.guild(g)) {
        text_fit(ui.painter(), pos2(x + 8.0, cy), Align2::LEFT_CENTER, &g.name, f(12.0), pal.muted, (r.right() - right - x - 16.0).max(20.0));
    }
    resp
}

fn inbox(ctx: &egui::Context, c: &Client, tab: InboxTab, anchor: Pos2, acts: &mut Vec<Action>) {
    let pal = p();
    shell(ctx, "inbox", anchor, 480.0, acts, |ui, acts| {
        title_row(ui, Icon::Inbox, "Inbox");
        // Tabs
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let mut x = r.left() + 16.0;
        for (label, t) in [("For You", InboxTab::ForYou), ("Unreads", InboxTab::Unreads), ("Mentions", InboxTab::Mentions)] {
            let w = text_width(ui.ctx(), label, fm(14.0)) + 16.0;
            let tr = Rect::from_min_size(pos2(x, r.top()), vec2(w, 34.0));
            let resp = ui.interact(tr, Id::new(("inbox-tab", label)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let on = tab == t;
            ui.painter().text(pos2(tr.center().x, tr.top() + 10.0), Align2::CENTER_CENTER, label, fm(14.0), if on { pal.header } else if resp.hovered() { pal.text } else { pal.secondary });
            if on || resp.hovered() {
                let bar = Rect::from_min_max(pos2(tr.left(), tr.bottom() - 2.0), tr.max);
                ui.painter().rect_filled(bar, 1.0, if on { pal.accent } else { tint(0.4) });
            }
            if resp.clicked() && !on {
                acts.push(Action::Do(Do::Popover(Popover::Inbox { tab: t, anchor })));
            }
            x += w + 16.0;
        }
        hline(ui.painter(), r.left(), r.right(), r.bottom());
        let h = list_h(ctx, anchor, 96.0);
        match tab {
            InboxTab::ForYou => inbox_for_you(ui, c, h, acts),
            InboxTab::Unreads => inbox_unreads(ui, c, h, acts),
            InboxTab::Mentions => inbox_mentions(ui, c, h, acts),
        }
    });
}

fn inbox_for_you(ui: &mut Ui, c: &Client, h: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let asks: Vec<&Relationship> = c.relationships.iter().filter(|r| r.kind == 3).collect();
    if asks.is_empty() {
        return empty(ui, Icon::Inbox, "Nothing here yet", "Friend requests and other news will show up here.");
    }
    egui::ScrollArea::vertical().max_height(h).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for r in asks {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
            let name = c.display_name(&r.user, None);
            paint_image(ui, Rect::from_center_size(pos2(row.left() + 36.0, row.center().y), Vec2::splat(40.0)), 20.0, Some(&r.user.avatar_url_sized(80, false)), &name, pal.selected);
            let w = text_fit(ui.painter(), pos2(row.left() + 68.0, row.center().y), Align2::LEFT_CENTER, &name, fh(14.0), pal.header, 160.0);
            text_fit(ui.painter(), pos2(row.left() + 72.0 + w, row.center().y), Align2::LEFT_CENTER, "sent you a friend request.", f(14.0), pal.secondary, row.width() - w - 250.0);
            let yes = Rect::from_min_size(pos2(row.right() - 152.0, row.center().y - 12.0), vec2(64.0, 24.0));
            let no = Rect::from_min_size(pos2(row.right() - 80.0, row.center().y - 12.0), vec2(64.0, 24.0));
            if chip(ui, yes, Id::new(("fr-yes", &r.user.id)), "Accept") {
                acts.push(Action::Relationship { user_id: r.user.id.clone(), accept: true });
            }
            if chip(ui, no, Id::new(("fr-no", &r.user.id)), "Ignore") {
                acts.push(Action::Relationship { user_id: r.user.id.clone(), accept: false });
            }
        }
    });
}

fn inbox_unreads(ui: &mut Ui, c: &Client, h: f32, acts: &mut Vec<Action>) {
    let mut list: Vec<&Channel> = c.dms.iter().filter(|ch| c.is_unread(ch) && !c.channel_muted(&ch.id)).collect();
    for g in c.guilds.iter().filter(|g| !c.guild_muted(&g.id)) {
        list.extend(g.channels.iter().chain(g.threads.iter().filter(|t| t.joined && !t.archived())).filter(|ch| ch.is_text_like() && c.can_view(g, ch) && !c.channel_muted(&ch.id) && c.is_unread(ch)));
    }
    if list.is_empty() {
        return empty(ui, Icon::Check, "You're all caught up", "Unread channels will be listed here.");
    }
    egui::ScrollArea::vertical().max_height(h).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        for ch in list {
            let place = place_row(ui, c, &ch.id, 110.0);
            let mark = Rect::from_min_size(pos2(place.rect.right() - 112.0, place.rect.center().y - 10.0), vec2(96.0, 24.0));
            if chip(ui, mark, Id::new(("inbox-read", &ch.id)), "Mark as Read") {
                acts.push(Action::MarkChannelRead(ch.id.clone()));
            } else if place.clicked() {
                acts.push(Action::Do(Do::ClosePopover));
                acts.push(Action::SelectGuild(ch.guild_id.clone()));
                acts.push(Action::SelectChannel(ch.id.clone()));
            }
            // The newest few messages, when this channel's history is loaded.
            let read = c.read.get(&ch.id).map(|r| r.last_read).unwrap_or(0);
            if let Some(log) = c.logs.get(&ch.id) {
                let new: Vec<&Message> = log.messages.iter().filter(|m| snowflake(&m.id) > read && !m.deleted).collect();
                for m in new.iter().rev().take(3).rev() {
                    let (rect, hovered) = mini_message(ui, c, m, w, "unread", acts);
                    if hovered {
                        jump_chip(ui, rect, m, "unread", acts);
                    }
                }
            }
            ui.add_space(8.0);
            hline(ui.painter(), ui.min_rect().left(), ui.min_rect().right(), ui.cursor().top());
        }
    });
}

fn inbox_mentions(ui: &mut Ui, c: &Client, h: f32, acts: &mut Vec<Action>) {
    let pal = p();
    if c.more.mentions.is_empty() {
        if c.more.mentions_loading || (!c.more.mentions_loaded && !c.demo) {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "Loading mentions...", f(14.0), pal.muted);
            return;
        }
        return empty(ui, Icon::At, "No recent mentions", "Messages that mention you will be kept here.");
    }
    let out = egui::ScrollArea::vertical().max_height(h).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        for m in &c.more.mentions {
            let place = place_row(ui, c, &m.channel_id, 40.0);
            let x = Rect::from_center_size(pos2(place.rect.right() - 24.0, place.rect.center().y + 2.0), Vec2::splat(24.0));
            let drop = ui.interact(x, Id::new(("mention-x", &m.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Remove from Inbox");
            icons::paint(ui.painter(), x.shrink(5.0), Icon::Close, if drop.hovered() { pal.header } else { pal.secondary });
            if drop.clicked() {
                acts.push(Action::Do(Do::DropMention(m.id.clone())));
            } else if place.clicked() {
                acts.push(Action::Do(Do::ClosePopover));
                acts.push(Action::Do(Do::Jump { channel_id: m.channel_id.clone(), message_id: m.id.clone() }));
            }
            let (rect, hovered) = mini_message(ui, c, m, w, "mention", acts);
            if hovered {
                jump_chip(ui, rect, m, "mention", acts);
            }
            ui.add_space(8.0);
            hline(ui.painter(), ui.min_rect().left(), ui.min_rect().right(), ui.cursor().top());
        }
    });
    let near_end = out.state.clamped_offset().y + out.inner_rect.height() > out.content_size.y - 200.0;
    if near_end && !c.more.mentions_end && !c.more.mentions_loading {
        acts.push(Action::Do(Do::Mentions { more: true }));
    }
}

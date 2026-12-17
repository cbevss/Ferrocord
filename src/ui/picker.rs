//! The expression picker above the message box: GIFs, stickers and emoji in
//! one window with tabs. Adding a reaction uses the emoji part on its own.

use super::client::{Action, Client, EmojiPicker, PickerTab, PickerTarget};
use super::icons::{self, Icon};
use super::net::{Do, TRENDING};
use super::popups::{emoji_supported, group_label};
use super::state::Gif;
use super::widgets::*;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Key, Order, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

const W: f32 = 498.0;
const H: f32 = 486.0;
const RAIL: f32 = 48.0;
const PAD: f32 = 8.0;
const EMOJI: f32 = 48.0;
const STICKER: f32 = 96.0;
const INSPECT: f32 = 48.0;

/// What a click picked.
enum Picked {
    /// (text to insert, the form reactions use)
    Emoji(String, String),
}

pub fn show(ctx: &egui::Context, c: &mut Client, acts: &mut Vec<Action>) {
    let Some(mut picker) = c.emoji_picker.take() else { return };
    draw(ctx, c, &mut picker, acts);
    c.emoji_picker = Some(picker);
}

fn draw(ctx: &egui::Context, c: &Client, picker: &mut EmojiPicker, acts: &mut Vec<Action>) {
    let pal = p();
    let screen = ctx.content_rect();
    let tabs = picker.target == PickerTarget::Composer;
    let size = vec2(W, if tabs { H } else { H - 44.0 });
    let mut pos = if tabs { picker.anchor - vec2(size.x, size.y + 8.0) } else { picker.anchor - vec2(size.x - 40.0, size.y + 8.0) };
    pos.x = pos.x.clamp(8.0, (screen.right() - size.x - 8.0).max(8.0));
    pos.y = pos.y.clamp(40.0, (screen.bottom() - size.y - 8.0).max(40.0));
    let mut picked: Option<Picked> = None;
    let resp = egui::Area::new(Id::new("emoji-picker")).order(Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::new()
            .fill(pal.floating)
            .stroke(Stroke::new(1.0, tint(0.122)))
            .corner_radius(8)
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
            .show(ui, |ui| {
                ui.set_width(size.x - 2.0);
                ui.set_height(size.y - 2.0);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let top = ui.cursor().top();
                if tabs {
                    tab_row(ui, picker);
                }
                search_row(ui, c, picker, acts);
                let left = size.y - 2.0 - (ui.cursor().top() - top);
                match picker.tab {
                    PickerTab::Gifs => gifs(ui, c, picker, left, acts),
                    PickerTab::Stickers => stickers(ui, c, picker, left, acts),
                    PickerTab::Emoji => picked = emoji(ui, c, picker, left),
                }
            });
    });
    let rect = resp.response.rect;
    let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !rect.contains(at)));
    if let Some(Picked::Emoji(text, api)) = picked {
        match (picker.target, picker.message.clone()) {
            (PickerTarget::Reaction, Some((cid, mid))) => {
                acts.push(Action::React { channel_id: cid, message_id: mid, emoji: api, add: true });
                acts.push(Action::CloseEmojiPicker);
            }
            _ => {
                acts.push(Action::InsertText(text));
                if !ctx.input(|i| i.modifiers.shift) {
                    acts.push(Action::CloseEmojiPicker);
                }
            }
        }
    } else if outside || ctx.input(|i| i.key_pressed(Key::Escape)) {
        acts.push(Action::CloseEmojiPicker);
    }
}

/// "GIFs  Stickers  Emoji" along the top.
fn tab_row(ui: &mut Ui, picker: &mut EmojiPicker) {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
    let mut x = row.left() + 16.0;
    for (tab, label) in [(PickerTab::Gifs, "GIFs"), (PickerTab::Stickers, "Stickers"), (PickerTab::Emoji, "Emoji")] {
        let w = text_width(ui.ctx(), label, fh(16.0)) + 16.0;
        let r = Rect::from_min_size(pos2(x, row.top() + 16.0), vec2(w, 28.0));
        let resp = ui.interact(r, Id::new(("picker-tab", label)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let on = picker.tab == tab;
        if on || resp.hovered() {
            ui.painter().rect_filled(r, 4.0, tint(if on { 0.2 } else { 0.122 }));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, fh(16.0), if on || resp.hovered() { pal.header } else { pal.secondary });
        if resp.clicked() && !on {
            picker.tab = tab;
            picker.search.clear();
        }
        x += w + 8.0;
    }
}

fn search_row(ui: &mut Ui, c: &Client, picker: &mut EmojiPicker, acts: &mut Vec<Action>) {
    let pal = p();
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
    let r = Rect::from_min_max(pos2(row.left() + 16.0, row.top() + 12.0), pos2(row.right() - 16.0, row.bottom() - 12.0));
    let id = Id::new("picker-search");
    let focused = ui.memory(|m| m.has_focus(id));
    ui.painter().rect(r, 8.0, Color32::from_black_alpha(31), Stroke::new(1.0, if focused { pal.accent } else { tint(0.2) }), StrokeKind::Inside);
    let hint = match picker.tab {
        PickerTab::Gifs => "Search Tenor",
        PickerTab::Stickers => "Search stickers",
        PickerTab::Emoji => "Find the perfect emoji",
    };
    let field = Rect::from_min_max(pos2(r.left() + 10.0, r.top() + 1.0), pos2(r.right() - 32.0, r.bottom() - 1.0));
    let resp = ui.put(
        field,
        egui::TextEdit::singleline(&mut picker.search)
            .id(id)
            .frame(egui::Frame::NONE)
            .hint_text(RichText::new(hint).color(pal.muted).font(f(16.0)))
            .align(Align2::LEFT_CENTER)
            .font(f(16.0)),
    );
    if !focused && !ui.memory(|m| m.focused().is_some()) {
        resp.request_focus();
    }
    let ir = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(18.0));
    if picker.search.is_empty() {
        icons::paint(ui.painter(), ir, Icon::Search, pal.muted);
    } else {
        let x = ui.interact(ir.expand(4.0), id.with("clear"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        icons::paint(ui.painter(), ir, Icon::Close, if x.hovered() { pal.header } else { pal.secondary });
        if x.clicked() {
            picker.search.clear();
        }
    }
    // GIFs are looked up as you type, a moment after the last key.
    if picker.tab == PickerTab::Gifs {
        let q = picker.search.trim().to_owned();
        let key = Id::new("gif-typed");
        let now = ui.input(|i| i.time);
        if resp.changed() || (picker.search.is_empty() && ui.data(|d| d.get_temp::<f64>(key)).is_some()) {
            if q.is_empty() {
                ui.data_mut(|d| d.remove::<f64>(key));
                acts.push(Action::Do(Do::Gifs(Box::new(|g| {
                    g.shown_for = None;
                    g.list.clear();
                }))));
            } else {
                ui.data_mut(|d| d.insert_temp(key, now));
            }
        }
        if !q.is_empty() && c.more.gifs.shown_for.as_deref() != Some(q.as_str()) {
            let since = ui.data(|d| d.get_temp::<f64>(key)).unwrap_or(0.0);
            if now - since >= 0.3 {
                acts.push(Action::Do(Do::LoadGifs(q)));
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }
}

fn note(ui: &mut Ui, height: f32, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, f(16.0), p().muted);
}

// ---------------------------------------------------------------------------
// GIFs
// ---------------------------------------------------------------------------

fn gifs(ui: &mut Ui, c: &Client, picker: &EmojiPicker, height: f32, acts: &mut Vec<Action>) {
    let pal = p();
    let g = &c.more.gifs;
    acts.push(Action::Do(Do::GifHome));
    let searching = !picker.search.trim().is_empty();
    let favourites: Vec<Gif> = c.settings.favourite_gifs.iter().map(|(url, src, w, h)| Gif { url: url.clone(), src: src.clone(), w: *w, h: *h }).collect();
    // A category or the favourites: a title with a way back.
    let title = if searching {
        None
    } else if g.favourites_open {
        Some("Favorites".to_owned())
    } else {
        g.shown_for.clone()
    };
    let mut body_h = height;
    if let Some(title) = &title {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        body_h -= 36.0;
        let back = Rect::from_center_size(pos2(row.left() + 28.0, row.center().y - 4.0), Vec2::splat(24.0));
        let resp = ui.interact(back.expand(4.0), Id::new("gif-back"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        icons::paint(ui.painter(), back, Icon::ArrowLeft, if resp.hovered() { pal.header } else { pal.secondary });
        ui.painter().text(pos2(back.right() + 8.0, back.center().y), Align2::LEFT_CENTER, title, fh(16.0), pal.header);
        if resp.clicked() {
            acts.push(Action::Do(Do::Gifs(Box::new(|g| {
                g.favourites_open = false;
                g.shown_for = None;
                g.list.clear();
            }))));
        }
    }
    egui::ScrollArea::vertical().id_salt("gif-scroll").max_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
        let left = ui.cursor().left() + 16.0;
        let col_w = (ui.available_width() - 32.0 - PAD) / 2.0;
        if !searching && title.is_none() {
            // Home: favourites, then what's popular.
            let mut tiles: Vec<(String, &str)> = vec![("Favorites".to_owned(), "")];
            tiles.extend(g.categories.iter().map(|(name, src)| (name.clone(), src.as_str())));
            let rows = tiles.len().div_ceil(2);
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (110.0 + PAD) + PAD), Sense::hover());
            for (i, (name, src)) in tiles.iter().enumerate() {
                let r = Rect::from_min_size(pos2(left + (i % 2) as f32 * (col_w + PAD), area.top() + (i / 2) as f32 * (110.0 + PAD)), vec2(col_w, 110.0));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let resp = ui.interact(r, Id::new(("gif-cat", name)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                let fav = i == 0;
                ui.painter().rect_filled(r, 8.0, if fav { pal.accent } else { tint(0.2) });
                if !src.is_empty() {
                    egui::Image::new(*src).corner_radius(8).paint_at(ui, r);
                }
                if !fav {
                    ui.painter().rect_filled(r, 8.0, Color32::from_black_alpha(if resp.hovered() { 150 } else { 100 }));
                }
                if resp.hovered() {
                    ui.painter().rect_stroke(r, 8.0, Stroke::new(2.0, pal.accent), StrokeKind::Inside);
                }
                let tw = text_width(ui.ctx(), name, fh(16.0));
                let mut tx = r.center().x - tw / 2.0;
                if fav {
                    icons::paint(ui.painter(), Rect::from_center_size(pos2(tx - 2.0, r.center().y), Vec2::splat(20.0)), Icon::Star, Color32::WHITE);
                    tx += 12.0;
                }
                ui.painter().text(pos2(tx, r.center().y), Align2::LEFT_CENTER, name, fh(16.0), Color32::WHITE);
                if resp.clicked() {
                    if fav {
                        acts.push(Action::Do(Do::Gifs(Box::new(|g| g.favourites_open = true))));
                    } else {
                        acts.push(Action::Do(Do::LoadGifs(name.clone())));
                    }
                }
            }
            if g.categories.is_empty() && !c.demo {
                note(ui, 60.0, "Loading...");
            }
            return;
        }
        let list: &[Gif] = if !searching && g.favourites_open { &favourites } else { &g.list };
        if list.is_empty() {
            let text = if g.loading {
                "Loading..."
            } else if !searching && g.favourites_open {
                "GIFs you star show up here."
            } else {
                "No GIFs found."
            };
            return note(ui, 120.0, text);
        }
        // Two columns, each new picture under the shorter one.
        let mut tops = [0.0f32; 2];
        let places: Vec<Rect> = list
            .iter()
            .map(|gif| {
                let col = if tops[1] < tops[0] { 1 } else { 0 };
                let h = (col_w * gif.h / gif.w.max(1.0)).clamp(40.0, 400.0);
                let r = Rect::from_min_size(pos2(col as f32 * (col_w + PAD), tops[col]), vec2(col_w, h));
                tops[col] += h + PAD;
                r
            })
            .collect();
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), tops[0].max(tops[1]) + PAD), Sense::hover());
        for (gif, place) in list.iter().zip(places) {
            let r = place.translate(vec2(left, area.top()));
            if !ui.is_rect_visible(r) {
                continue;
            }
            let resp = ui.interact(r, Id::new(("gif", &gif.url)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(r, 5.0, tint(0.122));
            egui::Image::new(gif.src.as_str()).corner_radius(5).paint_at(ui, r);
            let starred = favourites.iter().any(|x| x.url == gif.url);
            let star = Rect::from_min_size(pos2(r.right() - 32.0, r.top() + 4.0), Vec2::splat(28.0));
            let mut on_star = false;
            if resp.hovered() || starred {
                let s = ui.interact(star, Id::new(("gif-star", &gif.url)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                on_star = s.hovered();
                ui.painter().rect_filled(star, 4.0, Color32::from_black_alpha(150));
                let col = if starred { Color32::from_rgb(0xF0, 0xB1, 0x32) } else if s.hovered() { Color32::WHITE } else { Color32::from_white_alpha(200) };
                icons::paint(ui.painter(), star.shrink(5.0), Icon::Star, col);
                if s.on_hover_text(if starred { "Remove from Favorites" } else { "Add to Favorites" }).clicked() {
                    acts.push(Action::Do(Do::FavouriteGif(gif.clone())));
                }
            }
            if resp.hovered() {
                ui.painter().rect_stroke(r, 5.0, Stroke::new(2.0, pal.accent), StrokeKind::Inside);
            }
            if resp.clicked() && !on_star {
                acts.push(Action::Do(Do::SendGif(gif.url.clone())));
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Sections with a rail of shortcuts down the left (stickers and emoji)
// ---------------------------------------------------------------------------

/// The strip of section shortcuts. Returns the section that was clicked.
fn rail(ui: &mut Ui, r: Rect, items: &[(Option<String>, String)]) -> Option<usize> {
    let pal = p();
    ui.painter().rect_filled(r, egui::CornerRadius { nw: 0, ne: 0, sw: 8, se: 0 }, Color32::from_black_alpha(40));
    let mut clicked = None;
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("picker-rail").max_rect(r));
    egui::ScrollArea::vertical().id_salt("picker-rail").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).auto_shrink([false, false]).show(&mut inner, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add_space(4.0);
        for (i, (url, name)) in items.iter().enumerate() {
            let (slot, resp) = ui.allocate_exact_size(vec2(RAIL, 40.0), Sense::click());
            if !ui.is_rect_visible(slot) {
                continue;
            }
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let icon = Rect::from_center_size(slot.center(), Vec2::splat(32.0));
            if resp.hovered() {
                ui.painter().rect_filled(icon.expand(2.0), 8.0, tint(0.2));
            }
            match url {
                Some(u) if u.contains("twemoji") || u.ends_with(".svg") => egui::Image::new(u.as_str()).paint_at(ui, icon.shrink(5.0)),
                other => paint_image(ui, icon, 16.0, other.as_deref(), name, pal.tile()),
            }
            if resp.on_hover_text(name).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

fn section_head(ui: &mut Ui, index: usize, title: &str, jump: Option<usize>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().text(pos2(r.left() + 4.0, r.center().y), Align2::LEFT_CENTER, title, fh(12.0), p().secondary);
    if jump == Some(index) {
        ui.scroll_to_rect(r, Some(egui::Align::TOP));
    }
}

fn stickers(ui: &mut Ui, c: &Client, picker: &EmojiPicker, height: f32, acts: &mut Vec<Action>) {
    let pal = p();
    acts.push(Action::Do(Do::LoadPacks));
    let q = picker.search.trim().to_lowercase();
    let wanted = |s: &&Sticker| q.is_empty() || s.name.to_lowercase().contains(&q) || s.description.to_lowercase().contains(&q);
    // This server first, then your other servers, then Discord's own packs.
    let mut sections: Vec<(Option<String>, String, Vec<&Sticker>)> = Vec::new();
    let here = c.selected_guild.as_deref();
    let ordered = c.guilds.iter().filter(|g| Some(g.id.as_str()) == here).chain(c.guilds.iter().filter(|g| Some(g.id.as_str()) != here));
    for g in ordered {
        let list: Vec<&Sticker> = g.stickers.iter().filter(wanted).collect();
        if !list.is_empty() {
            sections.push((g.icon_url(), g.name.clone(), list));
        }
    }
    for (name, list) in c.more.packs.iter().flatten() {
        let list: Vec<&Sticker> = list.iter().filter(wanted).collect();
        if !list.is_empty() {
            sections.push((list[0].url(64), name.clone(), list));
        }
    }
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if sections.is_empty() {
        let text = if c.more.packs.is_none() && !c.demo { "Loading..." } else { "No stickers found." };
        ui.painter().text(area.center(), Align2::CENTER_CENTER, text, f(16.0), pal.muted);
        return;
    }
    let rail_r = Rect::from_min_size(area.min, vec2(RAIL, area.height()));
    let shortcuts: Vec<(Option<String>, String)> = sections.iter().map(|(icon, name, _)| (icon.clone(), name.clone())).collect();
    let jump = rail(ui, rail_r, &shortcuts);
    let body = Rect::from_min_max(pos2(rail_r.right() + PAD, area.top()), pos2(area.right() - 4.0, area.bottom()));
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("sticker-body").max_rect(body));
    egui::ScrollArea::vertical().id_salt("sticker-scroll").auto_shrink([false, false]).show(&mut inner, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let gap = 12.0;
        let cols = (((ui.available_width() - 8.0 + gap) / (STICKER + gap)).floor() as usize).max(1);
        for (i, (_, name, list)) in sections.iter().enumerate() {
            section_head(ui, i, name, jump);
            let rows = list.len().div_ceil(cols);
            let (grid, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (STICKER + gap)), Sense::hover());
            for (n, s) in list.iter().enumerate() {
                let r = Rect::from_min_size(pos2(grid.left() + (n % cols) as f32 * (STICKER + gap), grid.top() + (n / cols) as f32 * (STICKER + gap)), Vec2::splat(STICKER));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let resp = ui.interact(r, Id::new(("sticker-pick", &s.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(r.expand(4.0), 8.0, tint(0.2));
                }
                match s.url(160) {
                    Some(url) => egui::Image::new(url).paint_at(ui, r),
                    None if crate::lottie::sticker(ui, r, &s.id, resp.hovered() && c.settings.extra.sticker_animation != 2, c.demo) => {}
                    None => {
                        ui.painter().rect_filled(r, 8.0, tint(0.122));
                        text_fit(ui.painter(), pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, &s.name, f(12.0), pal.secondary, STICKER - 12.0);
                    }
                }
                if resp.on_hover_text(&s.name).clicked() {
                    acts.push(Action::Do(Do::SendSticker((*s).clone())));
                }
            }
        }
        ui.add_space(8.0);
    });
}

fn emoji(ui: &mut Ui, c: &Client, picker: &EmojiPicker, height: f32) -> Option<Picked> {
    let pal = p();
    let q = picker.search.trim().to_lowercase();
    let mut picked = None;
    // (rail icon, title, cells): a cell is (picture, name, text to insert, reaction form).
    type Cell = (String, String, String, String);
    let mut sections: Vec<(Option<String>, String, Vec<Cell>)> = Vec::new();
    let here = c.selected_guild.as_deref();
    let ordered = c.guilds.iter().filter(|g| Some(g.id.as_str()) == here).chain(c.guilds.iter().filter(|g| Some(g.id.as_str()) != here));
    for g in ordered {
        let cells: Vec<Cell> = g
            .emojis
            .iter()
            .filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q))
            .map(|e| {
                let ext = if e.animated { "gif" } else { "webp" };
                let md = format!("<{}:{}:{}>", if e.animated { "a" } else { "" }, e.name, e.id);
                (format!("{CDN}/emojis/{}.{ext}?size=48", e.id), format!(":{}:", e.name), md, format!("{}:{}", e.name, e.id))
            })
            .collect();
        if !cells.is_empty() {
            sections.push((g.icon_url(), g.name.clone(), cells));
        }
    }
    for group in emojis::Group::iter() {
        let cells: Vec<Cell> = group
            .emojis()
            .filter(|e| emoji_supported(e) && matches!(e.skin_tone(), None | Some(emojis::SkinTone::Default)))
            .filter(|e| q.is_empty() || e.name().contains(&q) || e.shortcodes().any(|s| s.contains(&q)))
            .map(|e| {
                let label = e.shortcode().map(|s| format!(":{s}:")).unwrap_or_else(|| e.name().to_owned());
                (twemoji_url(e.as_str()), label, e.as_str().to_owned(), e.as_str().to_owned())
            })
            .collect();
        if !cells.is_empty() {
            sections.push((Some(cells[0].0.clone()), group_label(group).to_owned(), cells));
        }
    }
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if sections.is_empty() {
        ui.painter().text(area.center(), Align2::CENTER_CENTER, "No emoji match your search.", f(16.0), pal.muted);
        return None;
    }
    let rail_r = Rect::from_min_size(area.min, vec2(RAIL, area.height()));
    let shortcuts: Vec<(Option<String>, String)> = sections.iter().map(|(icon, name, _)| (icon.clone(), name.clone())).collect();
    let jump = rail(ui, rail_r, &shortcuts);
    let bar = Rect::from_min_max(pos2(rail_r.right(), area.bottom() - INSPECT), area.max);
    let body = Rect::from_min_max(pos2(rail_r.right() + PAD, area.top()), pos2(area.right(), bar.top()));
    let seen = Id::new("emoji-inspect");
    let mut over: Option<(String, String)> = None;
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("emoji-body").max_rect(body));
    egui::ScrollArea::vertical().id_salt("emoji-scroll").auto_shrink([false, false]).show(&mut inner, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let cols = ((ui.available_width() / EMOJI).floor() as usize).max(1);
        for (i, (_, name, cells)) in sections.iter().enumerate() {
            section_head(ui, i, name, jump);
            let rows = cells.len().div_ceil(cols);
            let (grid, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * EMOJI), Sense::hover());
            if !ui.is_rect_visible(grid) {
                continue;
            }
            for (n, (url, label, text, api)) in cells.iter().enumerate() {
                let r = Rect::from_min_size(pos2(grid.left() + (n % cols) as f32 * EMOJI, grid.top() + (n / cols) as f32 * EMOJI), Vec2::splat(EMOJI));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let resp = ui.interact(r, Id::new(("emoji-pick", i, n)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(r, 4.0, tint(0.2));
                    over = Some((url.clone(), label.clone()));
                }
                egui::Image::new(url.as_str()).paint_at(ui, r.shrink(4.0));
                if resp.clicked() {
                    picked = Some(Picked::Emoji(text.clone(), api.clone()));
                }
            }
        }
        ui.add_space(8.0);
    });
    // The strip along the bottom names the emoji under the mouse.
    if let Some(o) = &over {
        ui.data_mut(|d| d.insert_temp(seen, o.clone()));
    }
    let shown = over.or_else(|| ui.data(|d| d.get_temp::<(String, String)>(seen))).or_else(|| sections.first().and_then(|s| s.2.first()).map(|cell| (cell.0.clone(), cell.1.clone())));
    ui.painter().rect_filled(bar, egui::CornerRadius { nw: 0, ne: 0, sw: 0, se: 8 }, Color32::from_black_alpha(40));
    if let Some((url, label)) = shown {
        egui::Image::new(url).paint_at(ui, Rect::from_center_size(pos2(bar.left() + 28.0, bar.center().y), Vec2::splat(28.0)));
        text_fit(ui.painter(), pos2(bar.left() + 52.0, bar.center().y), Align2::LEFT_CENTER, &label, fh(16.0), pal.header, bar.width() - 64.0);
    }
    picked
}

/// The start of the GIF tab in demo mode, which has no network to ask.
pub fn demo_categories() -> Vec<(String, String)> {
    [TRENDING, "happy", "thank you", "laughing", "good morning", "applause", "yes", "no", "cat", "dance"].iter().map(|n| ((*n).to_owned(), String::new())).collect()
}

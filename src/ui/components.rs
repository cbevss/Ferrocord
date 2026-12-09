//! Drawing bot message components: buttons, select menus, and the Components V2
//! layout blocks (containers, sections, text, media galleries, separators).

use super::client::{Action, Client};
use super::icons::{self, Icon};
use super::markup::{self, Cx};
use super::widgets::*;
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};

pub fn show(ui: &mut Ui, c: &Client, m: &Message, guild: Option<&Guild>, width: f32, acts: &mut Vec<Action>) {
    for (i, comp) in m.components.iter().enumerate() {
        block(ui, c, m, comp, guild, width, &format!("{i}"), acts);
    }
}

#[allow(clippy::too_many_arguments)]
fn block(ui: &mut Ui, c: &Client, m: &Message, comp: &Component, guild: Option<&Guild>, width: f32, path: &str, acts: &mut Vec<Action>) {
    let pal = p();
    match comp.kind {
        COMP_ROW => {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for (i, child) in comp.children.iter().enumerate() {
                    interactive(ui, m, child, width, &format!("{path}.{i}"), acts);
                }
            });
        }
        COMP_BUTTON | 3 | 5..=8 => interactive(ui, m, comp, width, path, acts),
        COMP_TEXT => {
            if let Some(t) = &comp.content {
                let cx = Cx { client: c, guild, key: &m.id, size: 16.0, color: pal.text, allow_jumbo: false, inline_only: false };
                let blocks = markup::parse(t, &cx);
                markup::show_blocks(ui, &blocks, width, &format!("{}-{path}", m.id), acts, c);
            }
        }
        COMP_SECTION => {
            let acc_w = match comp.accessory.as_deref() {
                Some(a) if a.kind == COMP_THUMBNAIL => 96.0,
                Some(a) if a.kind == COMP_BUTTON => button_width(ui, a) + 12.0,
                _ => 0.0,
            };
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(width - acc_w);
                    for (i, child) in comp.children.iter().enumerate() {
                        block(ui, c, m, child, guild, width - acc_w, &format!("{path}.{i}"), acts);
                    }
                });
                if let Some(a) = comp.accessory.as_deref() {
                    if a.kind == COMP_THUMBNAIL {
                        if let Some((url, _, _)) = a.media.first() {
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(84.0), Sense::click());
                            paint_url(ui.painter(), url, r);
                            if resp.clicked() {
                                acts.push(Action::OpenModal(super::client::Modal::Image { url: url.clone(), filename: "image.png".into(), zoom: 1.0, offset: Vec2::ZERO, avatar: false }));
                            }
                        }
                    } else {
                        interactive(ui, m, a, width, &format!("{path}.acc"), acts);
                    }
                }
            });
        }
        COMP_THUMBNAIL | COMP_GALLERY => {
            let n = comp.media.len().max(1);
            let cols = if n == 1 { 1 } else { 2.min(n) };
            let w = (width.min(520.0) - (cols - 1) as f32 * 4.0) / cols as f32;
            let h = if n == 1 { w * 0.6 } else { w * 0.66 };
            ui.add_space(4.0);
            for row in comp.media.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (url, desc, _) in row {
                        let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                        ui.painter().rect_filled(r, 6.0, pal.sidebar);
                        let img = egui::Image::new(url.as_str()).corner_radius(6.0).fit_to_exact_size(r.size());
                        let sized = img.load_and_calc_size(ui, r.size()).unwrap_or(r.size());
                        egui::Image::new(url.as_str()).corner_radius(6.0).paint_at(ui, Rect::from_center_size(r.center(), sized));
                        let mut resp = resp;
                        if let Some(d) = desc {
                            resp = resp.on_hover_text(d);
                        }
                        if resp.clicked() {
                            acts.push(Action::OpenModal(super::client::Modal::Image { url: url.clone(), filename: "image.png".into(), zoom: 1.0, offset: Vec2::ZERO, avatar: false }));
                        }
                    }
                });
            }
        }
        COMP_FILE => {
            for (url, name, _) in &comp.media {
                let name = name.clone().unwrap_or_else(|| url.rsplit('/').next().unwrap_or("file").split('?').next().unwrap_or("file").to_owned());
                let w = width.min(432.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 56.0), Sense::click());
                ui.painter().rect_filled(rect, 8.0, pal.sidebar);
                ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, pal.divider), egui::StrokeKind::Inside);
                icons::paint(ui.painter(), Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(24.0, 32.0)), Icon::File, pal.accent);
                text_fit(ui.painter(), pos2(rect.left() + 48.0, rect.center().y), Align2::LEFT_CENTER, &name, fm(15.0), pal.link, w - 64.0);
                if resp.clicked() {
                    acts.push(Action::Download { url: url.clone(), filename: name.clone() });
                }
            }
        }
        COMP_SEPARATOR => {
            let gap = if comp.spacing >= 2 { 16.0 } else { 8.0 };
            let (r, _) = ui.allocate_exact_size(vec2(width, gap * 2.0), Sense::hover());
            if comp.divider {
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, pal.divider));
            }
        }
        COMP_CONTAINER => {
            let fill = if pal.light { Color32::from_black_alpha(10) } else { Color32::from_white_alpha(6) };
            ui.add_space(4.0);
            let resp = egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, pal.divider))
                .corner_radius(8)
                .inner_margin(egui::Margin { left: 16, right: 16, top: 12, bottom: 12 })
                .show(ui, |ui| {
                    let inner = width.min(600.0) - 32.0;
                    ui.set_width(inner);
                    if comp.spoiler && !c.revealed_images.contains(&format!("{}-{path}", m.id)) {
                        let (r, resp) = ui.allocate_exact_size(vec2(inner, 60.0), Sense::click());
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, "SPOILER", fh(14.0), pal.header);
                        if resp.clicked() {
                            acts.push(Action::RevealImage(format!("{}-{path}", m.id)));
                        }
                        return;
                    }
                    for (i, child) in comp.children.iter().enumerate() {
                        block(ui, c, m, child, guild, inner, &format!("{path}.{i}"), acts);
                    }
                });
            if let Some(col) = comp.accent {
                let r = resp.response.rect;
                let bar = Rect::from_min_max(r.min, pos2(r.left() + 4.0, r.bottom()));
                ui.painter().rect_filled(bar, egui::CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, rgb(col));
            }
        }
        _ => {}
    }
}

fn button_width(ui: &Ui, b: &Component) -> f32 {
    let label = b.label.as_deref().unwrap_or("");
    let mut w = if label.is_empty() { 0.0 } else { text_width(ui.ctx(), label, fm(14.0)) };
    if b.emoji.is_some() {
        w += if label.is_empty() { 20.0 } else { 26.0 };
    }
    if b.style == 5 {
        w += 22.0;
    }
    (w + 32.0).max(60.0)
}

fn paint_emoji(painter: &egui::Painter, e: &ReactionEmoji, rect: Rect) {
    match e.image_url() {
        Some(u) => paint_url(painter, &u, rect),
        None => paint_url(painter, &twemoji_url(&e.name), rect),
    }
}

/// A button or a select menu.
fn interactive(ui: &mut Ui, m: &Message, comp: &Component, width: f32, path: &str, acts: &mut Vec<Action>) {
    let pal = p();
    let id = ui.id().with(("comp", &m.id, path));
    match comp.kind {
        COMP_BUTTON => {
            let w = button_width(ui, comp);
            let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), if comp.disabled { Sense::hover() } else { Sense::click() });
            let base = match comp.style {
                1 => pal.accent,
                3 => Color32::from_rgb(0, 134, 58),
                4 => Color32::from_rgb(218, 55, 60),
                _ => if pal.light { Color32::from_rgb(110, 114, 122) } else { Color32::from_rgb(78, 80, 88) },
            };
            let mut fill = if resp.hovered() { base.gamma_multiply(0.85) } else { base };
            if comp.disabled {
                fill = fill.gamma_multiply(0.5);
            }
            ui.painter().rect_filled(r, 8.0, fill);
            let text_col = if comp.disabled { Color32::from_white_alpha(140) } else { Color32::WHITE };
            let label = comp.label.as_deref().unwrap_or("");
            let mut x = r.left() + 16.0;
            if let Some(e) = &comp.emoji {
                let er = Rect::from_min_size(pos2(if label.is_empty() { r.center().x - 10.0 } else { x }, r.center().y - 10.0), Vec2::splat(20.0));
                paint_emoji(ui.painter(), e, er);
                x += 26.0;
            }
            if !label.is_empty() {
                ui.painter().text(pos2(x, r.center().y), Align2::LEFT_CENTER, label, fm(14.0), text_col);
            }
            if comp.style == 5 {
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(14.0)), Icon::Link, text_col);
            }
            if resp.hovered() && !comp.disabled {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                if comp.style == 5 {
                    if let Some(u) = &comp.url {
                        acts.push(Action::OpenUrl(u.clone()));
                    }
                } else if comp.style != 6 {
                    if let Some(cid) = &comp.custom_id {
                        acts.push(Action::Component { message: Box::new(m.clone()), kind: COMP_BUTTON, custom_id: cid.clone(), values: None });
                    }
                }
            }
        }
        3 | 5..=8 => {
            let w = width.min(400.0);
            let (r, resp) = ui.allocate_exact_size(vec2(w, 40.0), if comp.disabled { Sense::hover() } else { Sense::click() });
            let picked_key = id.with("picked");
            let mut picked: Vec<String> = ui.data(|d| d.get_temp(picked_key)).unwrap_or_else(|| comp.options.iter().filter(|o| o.default).map(|o| o.value.clone()).collect());
            ui.painter().rect_filled(r, 8.0, pal.input);
            ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, if resp.hovered() { pal.secondary } else { pal.divider }), egui::StrokeKind::Inside);
            let shown: Vec<&str> = comp.options.iter().filter(|o| picked.contains(&o.value)).map(|o| o.label.as_str()).collect();
            let (text, col) = if shown.is_empty() {
                let ph = comp.placeholder.clone().unwrap_or_else(|| if comp.kind == 3 { "Make a selection".into() } else { "Select…".into() });
                (ph, pal.muted)
            } else {
                (shown.join(", "), pal.text)
            };
            text_fit(ui.painter(), pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, &text, f(15.0), if comp.disabled { pal.muted } else { col }, w - 48.0);
            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), Vec2::splat(16.0)), Icon::ChevronDown, pal.secondary);
            if comp.kind != 3 {
                // User/role/channel pickers need the full member search; say so honestly.
                if resp.clicked() {
                    acts.push(Action::Toast("This kind of select menu (users, roles or channels) isn't supported yet.".into()));
                }
                return;
            }
            let multi = comp.max_values > 1;
            let mut send: Option<Vec<String>> = None;
            egui::Popup::menu(&resp).id(id.with("menu")).width(w).close_behavior(if multi { egui::PopupCloseBehavior::CloseOnClickOutside } else { egui::PopupCloseBehavior::CloseOnClick }).show(|ui| {
                ui.set_min_width(w - 12.0);
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for o in &comp.options {
                        let on = picked.contains(&o.value);
                        let h = if o.description.is_some() { 44.0 } else { 32.0 };
                        let (rr, rresp) = ui.allocate_exact_size(vec2(w - 16.0, h), Sense::click());
                        if rresp.hovered() || on {
                            ui.painter().rect_filled(rr, 4.0, if rresp.hovered() { pal.hover } else { pal.selected });
                        }
                        let mut x = rr.left() + 8.0;
                        if let Some(e) = &o.emoji {
                            paint_emoji(ui.painter(), e, Rect::from_center_size(pos2(x + 10.0, rr.center().y), Vec2::splat(20.0)));
                            x += 28.0;
                        }
                        let ty = if o.description.is_some() { rr.top() + 14.0 } else { rr.center().y };
                        text_fit(ui.painter(), pos2(x, ty), Align2::LEFT_CENTER, &o.label, fm(14.0), pal.header, rr.right() - x - 30.0);
                        if let Some(d) = &o.description {
                            text_fit(ui.painter(), pos2(x, rr.top() + 32.0), Align2::LEFT_CENTER, d, f(12.0), pal.secondary, rr.right() - x - 30.0);
                        }
                        if on {
                            icons::paint(ui.painter(), Rect::from_center_size(pos2(rr.right() - 14.0, rr.center().y), Vec2::splat(16.0)), Icon::Check, pal.accent);
                        }
                        if rresp.clicked() {
                            if multi {
                                if on {
                                    picked.retain(|v| v != &o.value);
                                } else if (picked.len() as u32) < comp.max_values {
                                    picked.push(o.value.clone());
                                }
                            } else {
                                picked = vec![o.value.clone()];
                                send = Some(picked.clone());
                            }
                        }
                    }
                });
                if multi {
                    ui.add_space(4.0);
                    let ok = (picked.len() as u32) >= comp.min_values;
                    if ui.add_enabled(ok, egui::Button::new(RichText::new("Done").font(fm(14.0)))).clicked() {
                        send = Some(picked.clone());
                        ui.close();
                    }
                }
            });
            ui.data_mut(|d| d.insert_temp(picked_key, picked));
            if let (Some(values), Some(cid)) = (send, &comp.custom_id) {
                acts.push(Action::Component { message: Box::new(m.clone()), kind: 3, custom_id: cid.clone(), values: Some(values) });
            }
        }
        _ => {}
    }
}

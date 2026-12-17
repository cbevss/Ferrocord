//! Server windows: create or join a server, invites, new channels, leaving,
//! and a thread's or post's settings.

use super::client::{Action, Client};
use super::icons::{self, Icon};
use super::net::Do;
use super::popups::{backdrop, dialog};
use super::widgets::*;
use crate::backend::{Done, Method};
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, CursorIcon, Key, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// "Invite friends to …".
pub struct InviteWindow {
    pub guild_id: String,
    pub channel_id: String,
    pub search: String,
    pub sent: HashSet<String>,
    editing: bool,
    copied: bool,
    max_age: u32,
    max_uses: u32,
    temporary: bool,
}

impl InviteWindow {
    pub fn new(guild_id: String, channel_id: String) -> Self {
        InviteWindow {
            guild_id,
            channel_id,
            search: String::new(),
            sent: HashSet::new(),
            editing: false,
            copied: false,
            max_age: 604_800,
            max_uses: 0,
            temporary: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    #[default]
    Start,
    Purpose,
    Name,
    Join,
}

/// Create a server, or join one.
#[derive(Default)]
pub struct AddServer {
    step: Step,
    name: String,
    /// The picked icon, once the file window closes.
    icon: Arc<Mutex<Option<Icon64>>>,
    template: usize,
    invite: String,
}

/// An icon ready to send, and its decoded bytes for the preview.
struct Icon64 {
    data_url: String,
    uri: String,
    bytes: Arc<[u8]>,
}

pub struct CreateChannel {
    guild_id: String,
    parent: Option<String>,
    kind: u8,
    name: String,
    private: bool,
}

impl CreateChannel {
    pub fn new(guild_id: String, parent: Option<String>) -> Self {
        CreateChannel { guild_id, parent, kind: CH_TEXT, name: String::new(), private: false }
    }
}

/// A yes/no question.
pub struct Confirm {
    pub title: String,
    pub body: String,
    pub yes: &'static str,
    /// Red button: this can't be undone.
    pub danger: bool,
    pub act: Option<Do>,
}

/// A thread's or post's own settings.
pub struct EditThread {
    id: String,
    name: String,
    tags: Vec<String>,
    slowmode: u32,
    auto_archive: u32,
}

impl EditThread {
    pub fn new(t: &Channel) -> Self {
        EditThread {
            id: t.id.clone(),
            name: t.name.clone(),
            tags: t.applied_tags.clone(),
            slowmode: t.slowmode,
            auto_archive: t.thread.as_ref().map(|m| m.auto_archive).filter(|n| *n > 0).unwrap_or(4320),
        }
    }
}

// ---------------------------------------------------------------------------
// Pieces
// ---------------------------------------------------------------------------

fn centred(ui: &mut Ui, text: &str, font: egui::FontId, color: Color32) {
    ui.vertical_centered(|ui| ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap()));
}

/// Close button in the window's corner.
pub(super) fn corner_close(ui: &mut Ui, width: f32) -> bool {
    let at = ui.min_rect().left_top() + vec2(width + 24.0 - 14.0 - 24.0, -24.0 + 12.0);
    let r = Rect::from_min_size(at, Vec2::splat(24.0));
    let resp = ui.interact(r, ui.id().with("close-x"), Sense::click());
    icons::paint(ui.painter(), r.shrink(3.0), Icon::Close, if resp.hovered() { p().header } else { p().secondary });
    resp.clicked()
}

/// A row with a picture, a label and a chevron (the "start from a template" list).
fn option_row(ui: &mut Ui, emoji: &str, label: &str, width: f32) -> bool {
    let pal = p();
    let (r, resp) = ui.allocate_exact_size(vec2(width, 64.0), Sense::click());
    ui.painter().rect_filled(r, 8.0, if resp.hovered() { pal.hover } else { pal.floating });
    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    egui::Image::new(twemoji_url(emoji)).paint_at(ui, Rect::from_center_size(pos2(r.left() + 32.0, r.center().y), Vec2::splat(36.0)));
    ui.painter().text(pos2(r.left() + 64.0, r.center().y), Align2::LEFT_CENTER, label, fm(16.0), pal.header);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 24.0, r.center().y), Vec2::splat(20.0)), Icon::ChevronRight, pal.secondary);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Drop-down with Discord's box look.
pub(super) fn choice<T: PartialEq + Copy>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)], width: f32) {
    let pal = p();
    let shown = options.iter().find(|o| o.0 == *value).map(|o| o.1).unwrap_or("");
    let (r, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    ui.painter().rect_filled(r, 8.0, pal.input);
    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    ui.painter().text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, shown, f(16.0), pal.text);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), Vec2::splat(18.0)), Icon::ChevronDown, pal.secondary);
    egui::Popup::menu(&resp).id(ui.id().with(id)).width(width).show(|ui| {
        for (v, label) in options {
            if super::popups::menu_item(ui, label, (*v == *value).then_some(Icon::Check), false) {
                *value = *v;
                ui.close();
            }
        }
    });
}

const AGES: &[(u32, &str)] =
    &[(1800, "30 minutes"), (3600, "1 hour"), (21_600, "6 hours"), (43_200, "12 hours"), (86_400, "1 day"), (604_800, "7 days"), (0, "Never")];
const USES: &[(u32, &str)] =
    &[(0, "No limit"), (1, "1 use"), (5, "5 uses"), (10, "10 uses"), (25, "25 uses"), (50, "50 uses"), (100, "100 uses")];
pub(super) const SLOWMODES: &[(u32, &str)] = &[
    (0, "Off"),
    (5, "5 seconds"),
    (10, "10 seconds"),
    (15, "15 seconds"),
    (30, "30 seconds"),
    (60, "1 minute"),
    (120, "2 minutes"),
    (300, "5 minutes"),
    (600, "10 minutes"),
    (900, "15 minutes"),
    (1800, "30 minutes"),
    (3600, "1 hour"),
    (7200, "2 hours"),
    (21_600, "6 hours"),
];
const ARCHIVE: &[(u32, &str)] = &[(60, "1 Hour"), (1440, "24 Hours"), (4320, "3 Days"), (10_080, "1 Week")];

// ---------------------------------------------------------------------------
// Invite
// ---------------------------------------------------------------------------

pub fn invite(ctx: &egui::Context, c: &Client, w: &mut InviteWindow, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let (Some(g), Some(ch)) = (c.guild(&w.guild_id), c.find_channel(&w.channel_id)) else { return true };
    let pal = p();
    let width = 392.0;
    let code = c.more.invites.get(&w.channel_id).cloned();
    dialog(ctx, "invite", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        if w.editing {
            ui.label(RichText::new("Server invite link settings").font(fh(20.0)).color(pal.header));
            ui.add_space(20.0);
            form_label(ui, "Expire After", false);
            choice(ui, "age", &mut w.max_age, AGES, width);
            ui.add_space(20.0);
            form_label(ui, "Max Number of Uses", false);
            choice(ui, "uses", &mut w.max_uses, USES, width);
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Grant temporary membership").font(fm(16.0)).color(pal.header));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| switch(ui, &mut w.temporary));
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(RichText::new("Temporary members are automatically kicked when they disconnect unless a role has been assigned").font(f(14.0)).color(pal.secondary))
                    .wrap(),
            );
            ui.add_space(24.0);
            match button_row(ui, width, &[("Cancel", pal.input), ("Generate a New Link", pal.accent)]) {
                Some(0) => w.editing = false,
                Some(_) => {
                    w.editing = false;
                    acts.push(Action::Do(Do::MakeInvite { channel_id: w.channel_id.clone(), max_age: w.max_age, max_uses: w.max_uses, temporary: w.temporary }));
                }
                None => {}
            }
            return;
        }
        ui.add(egui::Label::new(RichText::new(format!("Invite friends to {}", g.name)).font(fh(20.0)).color(pal.header)).wrap());
        ui.add_space(4.0);
        let (r, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
        let lead = "Recipients will land in";
        let lw = text_fit(ui.painter(), r.left_center(), Align2::LEFT_CENTER, lead, f(14.0), pal.secondary, width);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + lw + 13.0, r.center().y), Vec2::splat(16.0)), super::chat::channel_icon(ch, true), pal.secondary);
        text_fit(ui.painter(), pos2(r.left() + lw + 24.0, r.center().y), Align2::LEFT_CENTER, &ch.name, fm(14.0), pal.text, width - lw - 24.0);
        ui.add_space(16.0);

        let friends = c.invitable(&w.search);
        if !friends.is_empty() || !w.search.is_empty() {
            search_field(ui, &mut w.search, "Search for friends", width);
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(200.0).min_scrolled_height(200.0).show(ui, |ui| {
                ui.set_width(width);
                if friends.is_empty() {
                    ui.add_space(64.0);
                    centred(ui, "No results found", fm(16.0), pal.secondary);
                }
                for u in &friends {
                    let (r, resp) = ui.allocate_exact_size(vec2(width, 48.0), Sense::hover());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    if resp.contains_pointer() {
                        ui.painter().rect_filled(r, 8.0, pal.hover);
                    }
                    let ar = Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), Vec2::splat(32.0));
                    avatar(ui, ar, &u.avatar_url_sized(64, false), u.display_name(), None, pal.floating, false);
                    text_fit(ui.painter(), pos2(r.left() + 52.0, r.center().y), Align2::LEFT_CENTER, &c.display_name(u, None), fm(16.0), pal.header, width - 150.0);
                    let sent = w.sent.contains(&u.id);
                    let b = Rect::from_center_size(pos2(r.right() - 44.0, r.center().y), vec2(72.0, 32.0));
                    let br = ui.interact(b, ui.id().with(("inv", &u.id)), Sense::click());
                    if !sent {
                        ui.painter().rect_filled(b, 8.0, if br.hovered() { pal.green } else { pal.input });
                        ui.painter().rect_stroke(b, 8.0, Stroke::new(1.0, if br.hovered() { pal.green } else { pal.border }), egui::StrokeKind::Inside);
                    }
                    let col = if sent { pal.secondary } else if br.hovered() { Color32::WHITE } else { pal.header };
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, if sent { "Sent" } else { "Invite" }, fm(14.0), col);
                    if let (true, false, Some(code)) = (br.clicked(), sent, &code) {
                        acts.push(Action::Do(Do::SendInvite { user_id: u.id.clone(), code: code.clone() }));
                    }
                }
            });
            ui.add_space(16.0);
        }
        form_label(ui, "Or, send a server invite link to a friend", false);
        let (r, _) = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover());
        ui.painter().rect_filled(r, 8.0, pal.input);
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        let link = match (&code, &c.more.invite_error) {
            (Some(code), _) => format!("https://discord.gg/{code}"),
            (None, Some(e)) => e.clone(),
            (None, None) => "Making a link…".into(),
        };
        text_fit(ui.painter(), pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, &link, f(16.0), pal.text, width - 110.0);
        let b = Rect::from_min_max(pos2(r.right() - 82.0, r.top() + 6.0), pos2(r.right() - 6.0, r.bottom() - 6.0));
        let br = ui.interact(b, ui.id().with("copy-link"), Sense::click());
        ui.painter().rect_filled(b, 6.0, if w.copied { pal.green } else if br.hovered() { pal.accent.gamma_multiply(0.85) } else { pal.accent });
        ui.painter().text(b.center(), Align2::CENTER_CENTER, if w.copied { "Copied" } else { "Copy" }, fm(14.0), Color32::WHITE);
        if br.clicked() && code.is_some() {
            w.copied = true;
            ui.ctx().copy_text(link);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let age = AGES.iter().find(|a| a.0 == w.max_age).map(|a| a.1).unwrap_or("7 days");
            let text = match (w.max_age, w.max_uses) {
                (0, 0) => "Your invite link will never expire. ".to_owned(),
                (0, n) => format!("Your invite link expires after {n} use{}. ", if n == 1 { "" } else { "s" }),
                (_, 0) => format!("Your invite link expires in {age}. "),
                (_, n) => format!("Your invite link expires in {age} or after {n} use{}. ", if n == 1 { "" } else { "s" }),
            };
            ui.label(RichText::new(text).font(f(12.0)).color(pal.secondary));
            if ui.link(RichText::new("Edit invite link.").font(f(12.0))).clicked() {
                w.editing = true;
                w.copied = false;
            }
        });
    });
    close
}

// ---------------------------------------------------------------------------
// Create or join
// ---------------------------------------------------------------------------

const TEMPLATES: &[(&str, &str, &[&str], &[&str])] = &[
    // (emoji, label, text channels, voice channels); the first is "Create My Own".
    ("🌍", "Create My Own", &[], &[]),
    ("🎮", "Gaming", &["general", "clips-and-highlights"], &["Lobby", "Gaming"]),
    ("🍎", "School Club", &["general", "meeting-plans", "off-topic"], &["Lounge", "Meeting Room 1"]),
    ("📚", "Study Group", &["general", "homework-help", "session-planning", "off-topic"], &["Lounge", "Study Room 1", "Study Room 2"]),
    ("💖", "Friends", &["general", "game", "music"], &["Lounge", "Stream Room"]),
    ("🎨", "Artists & Creators", &["general", "events", "ideas-and-feedback"], &["Lounge", "Community Hangout"]),
    ("🌱", "Local Community", &["general", "events", "introductions", "resources"], &["Lounge", "Meeting Room"]),
];

/// A new server's channels: what the picked template adds.
fn new_server(name: &str, icon: Option<&str>, template: usize) -> Value {
    let mut body = json!({ "name": name, "icon": icon, "channels": [], "system_channel_id": null });
    let Some((_, _, text, voice)) = TEMPLATES.get(template).filter(|t| !t.2.is_empty()) else { return body };
    let mut list = vec![json!({ "id": "1", "name": "Text Channels", "type": CH_CATEGORY }), json!({ "id": "2", "name": "Voice Channels", "type": CH_CATEGORY })];
    for (i, n) in text.iter().enumerate() {
        list.push(json!({ "id": (10 + i).to_string(), "parent_id": "1", "name": n, "type": CH_TEXT }));
    }
    for (i, n) in voice.iter().enumerate() {
        list.push(json!({ "id": (30 + i).to_string(), "parent_id": "2", "name": n, "type": CH_VOICE }));
    }
    body["channels"] = Value::Array(list);
    body["system_channel_id"] = json!("10");
    body
}

fn pick_icon(ctx: &egui::Context, slot: Arc<Mutex<Option<Icon64>>>) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        use base64::Engine;
        let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file() else { return };
        let Ok(bytes) = std::fs::read(&path) else { return };
        // Discord wants a square up to 512 px; shrinking also keeps the request small.
        let Ok(img) = image::load_from_memory(&bytes) else { return };
        let mut png = std::io::Cursor::new(Vec::new());
        if img.resize_to_fill(512, 512, image::imageops::FilterType::Triangle).write_to(&mut png, image::ImageFormat::Png).is_err() {
            return;
        }
        let png: Arc<[u8]> = png.into_inner().into();
        let data_url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        let uri = format!("bytes://icon-{:x}.png", data_url.len() as u64 ^ png.iter().fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(*b as u64)));
        if let Ok(mut s) = slot.lock() {
            *s = Some(Icon64 { data_url, uri, bytes: png });
        }
        ctx.request_repaint();
    });
}

pub fn add_server(ctx: &egui::Context, c: &Client, w: &mut AddServer, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let pal = p();
    let width = 392.0;
    let next_name = || format!("{}'s server", c.me.as_ref().map(|u| u.display_name()).unwrap_or("My"));
    dialog(ctx, "add-server", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        match w.step {
            Step::Start => {
                centred(ui, "Create Your Server", fh(24.0), pal.header);
                ui.add_space(8.0);
                centred(ui, "Your server is where you and your friends hang out. Make yours and start talking.", f(16.0), pal.secondary);
                ui.add_space(24.0);
                egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                    for (i, (emoji, label, ..)) in TEMPLATES.iter().enumerate() {
                        if i == 1 {
                            ui.add_space(8.0);
                            ui.label(RichText::new("Start from a template").font(fm(14.0)).color(pal.header));
                            ui.add_space(8.0);
                        }
                        if option_row(ui, emoji, label, width - 12.0) {
                            w.template = i;
                            w.step = Step::Purpose;
                            w.name = next_name();
                        }
                        ui.add_space(8.0);
                    }
                });
                ui.add_space(16.0);
                centred(ui, "Have an invite already?", fh(20.0), pal.header);
                ui.add_space(8.0);
                if wide_button(ui, "Join a Server", pal.input, width, true).clicked() {
                    w.step = Step::Join;
                }
            }
            Step::Purpose => {
                centred(ui, "Tell Us More About Your Server", fh(24.0), pal.header);
                ui.add_space(8.0);
                centred(ui, "In order to help you with your setup, is your new server for just a few friends or a larger community?", f(16.0), pal.secondary);
                ui.add_space(24.0);
                for (emoji, label) in [("🌐", "For a club or community"), ("🧑‍🤝‍🧑", "For me and my friends")] {
                    if option_row(ui, emoji, label, width) {
                        w.step = Step::Name;
                    }
                    ui.add_space(8.0);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(RichText::new("Not sure? You can ").font(f(14.0)).color(pal.secondary));
                    if ui.link(RichText::new("skip this question").font(f(14.0))).clicked() {
                        w.step = Step::Name;
                    }
                    ui.label(RichText::new(" for now.").font(f(14.0)).color(pal.secondary));
                });
                ui.add_space(24.0);
                if button(ui, "Back", Color32::TRANSPARENT, 0.0).clicked() {
                    w.step = Step::Start;
                }
            }
            Step::Name => {
                centred(ui, "Customize Your Server", fh(24.0), pal.header);
                ui.add_space(8.0);
                centred(ui, "Give your new server a personality with a name and an icon. You can always change it later.", f(16.0), pal.secondary);
                ui.add_space(24.0);
                let (row, _) = ui.allocate_exact_size(vec2(width, 80.0), Sense::hover());
                let circle = Rect::from_center_size(row.center(), Vec2::splat(80.0));
                let resp = ui.interact(circle, ui.id().with("icon"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                let picked = w.icon.lock().ok().and_then(|i| i.as_ref().map(|i| (i.uri.clone(), i.bytes.clone())));
                match picked {
                    Some((uri, bytes)) => {
                        egui::Image::new(egui::ImageSource::Bytes { uri: uri.into(), bytes: bytes.into() }).corner_radius(40.0).paint_at(ui, circle);
                    }
                    None => {
                        let pts: Vec<_> = (0..=96).map(|i| circle.center() + Vec2::angled(i as f32 / 96.0 * std::f32::consts::TAU) * 39.0).collect();
                        ui.painter().extend(egui::Shape::dashed_line(&pts, Stroke::new(2.0, pal.secondary), 6.0, 5.0));
                        icons::paint(ui.painter(), Rect::from_center_size(circle.center() - vec2(0.0, 10.0), Vec2::splat(24.0)), Icon::Image, pal.secondary);
                        ui.painter().text(circle.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, "UPLOAD", fh(12.0), pal.secondary);
                        let plus = circle.right_top() + vec2(-10.0, 10.0);
                        ui.painter().circle_filled(plus, 12.0, pal.accent);
                        icons::paint(ui.painter(), Rect::from_center_size(plus, Vec2::splat(14.0)), Icon::Plus, Color32::WHITE);
                    }
                }
                if resp.clicked() {
                    pick_icon(ui.ctx(), w.icon.clone());
                }
                ui.add_space(24.0);
                form_label(ui, "Server Name", true);
                let fr = field(ui, &mut w.name, "", width);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(RichText::new("By creating a server, you agree to Discord's ").font(f(12.0)).color(pal.secondary));
                    if ui.link(RichText::new("Community Guidelines").font(f(12.0))).clicked() {
                        acts.push(Action::OpenUrl("https://discord.com/guidelines".into()));
                    }
                    ui.label(RichText::new(".").font(f(12.0)).color(pal.secondary));
                });
                ui.add_space(24.0);
                let ok = w.name.trim().chars().count() >= 2;
                let enter = fr.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                match footer(ui, width, "Create", ok) {
                    Some(0) => w.step = Step::Start,
                    Some(_) if ok => create(c, w, acts),
                    _ if enter && ok => create(c, w, acts),
                    _ => {}
                }
            }
            Step::Join => {
                centred(ui, "Join a Server", fh(24.0), pal.header);
                ui.add_space(8.0);
                centred(ui, "Enter an invite below to join an existing server", f(16.0), pal.secondary);
                ui.add_space(24.0);
                form_label(ui, "Invite link", true);
                let fr = field(ui, &mut w.invite, "https://discord.gg/hTKzmak", width);
                ui.add_space(16.0);
                form_label(ui, "Invites should look like", false);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for s in ["hTKzmak", "https://discord.gg/hTKzmak", "https://discord.gg/wumpus-friends"] {
                        let tw = text_width(ui.ctx(), s, f(12.0)) + 16.0;
                        let (r, _) = ui.allocate_exact_size(vec2(tw, 24.0), Sense::hover());
                        ui.painter().rect_filled(r, 4.0, pal.selected);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, s, f(12.0), pal.text);
                    }
                });
                ui.add_space(16.0);
                let (r, resp) = ui.allocate_exact_size(vec2(width, 72.0), Sense::click());
                ui.painter().rect_filled(r, 8.0, if resp.hovered() { pal.hover } else { pal.input });
                ui.painter().circle_filled(pos2(r.left() + 36.0, r.center().y), 20.0, pal.green);
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 36.0, r.center().y), Vec2::splat(24.0)), Icon::Compass, Color32::WHITE);
                ui.painter().text(pos2(r.left() + 70.0, r.center().y - 10.0), Align2::LEFT_CENTER, "Don't have an invite?", fm(16.0), pal.header);
                text_fit(ui.painter(), pos2(r.left() + 70.0, r.center().y + 11.0), Align2::LEFT_CENTER, "Check out Discoverable communities in Server Discovery.", f(12.0), pal.secondary, width - 110.0);
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), Vec2::splat(20.0)), Icon::ChevronRight, pal.secondary);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    acts.push(Action::OpenUrl("https://discord.com/servers".into()));
                }
                ui.add_space(24.0);
                let ok = !w.invite.trim().is_empty();
                let enter = fr.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                match footer(ui, width, "Join Server", ok) {
                    Some(0) => w.step = Step::Start,
                    Some(_) if ok => acts.push(Action::Do(Do::JoinInvite(w.invite.clone()))),
                    _ if enter && ok => acts.push(Action::Do(Do::JoinInvite(w.invite.clone()))),
                    _ => {}
                }
            }
        }
    });
    close
}

fn create(c: &Client, w: &AddServer, acts: &mut Vec<Action>) {
    if c.demo {
        acts.push(Action::Toast("This is the demo, so no server was made.".into()));
        return;
    }
    let icon = w.icon.lock().ok().and_then(|i| i.as_ref().map(|i| i.data_url.clone()));
    let body = new_server(w.name.trim(), icon.as_deref(), w.template);
    acts.push(Action::Do(Do::Rest { method: Method::Post, path: "/guilds".into(), body: Some(body), done: Done::GuildReady }));
}

/// "Back" on the left, the main button on the right. Gives which was clicked.
fn footer(ui: &mut Ui, width: f32, main: &str, on: bool) -> Option<usize> {
    let pal = p();
    let mut out = None;
    ui.allocate_ui_with_layout(vec2(width, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        if button(ui, "Back", Color32::TRANSPARENT, 0.0).clicked() {
            out = Some(0);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(ui, main, if on { pal.accent } else { pal.accent.gamma_multiply(0.5) }, 96.0).clicked() {
                out = Some(1);
            }
        });
    });
    out
}

/// Someone's invite link: join that server?
pub fn accept_invite(ctx: &egui::Context, c: &Client, code: &str, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let pal = p();
    let width = 392.0;
    dialog(ctx, "accept-invite", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        match c.more.invite_info.get(code) {
            None => {
                ui.add_space(48.0);
                ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(32.0).color(pal.secondary)));
                ui.add_space(48.0);
            }
            Some(None) => {
                centred(ui, "Invite Invalid", fh(24.0), pal.header);
                ui.add_space(8.0);
                centred(ui, "This invite may be expired, or you might not have permission to join.", f(16.0), pal.secondary);
                ui.add_space(24.0);
                close |= wide_button(ui, "Continue to Discord", pal.accent, width, true).clicked();
            }
            Some(Some(i)) => {
                let (row, _) = ui.allocate_exact_size(vec2(width, 72.0), Sense::hover());
                let initials: String = i.name.split_whitespace().filter_map(|w| w.chars().next()).collect();
                paint_image(ui, Rect::from_center_size(row.center(), Vec2::splat(72.0)), 20.0, i.icon.as_deref(), &initials, pal.accent);
                ui.add_space(16.0);
                centred(ui, "You've been invited to join", f(16.0), pal.secondary);
                ui.add_space(4.0);
                centred(ui, &i.name, fh(24.0), pal.header);
                ui.add_space(8.0);
                member_counts(ui, i.online, i.members, width);
                ui.add_space(24.0);
                let there = c.guild(&i.guild_id).is_some();
                let label = if there { "Go to Server".to_owned() } else { format!("Join {}", truncate(&i.name, 28)) };
                if wide_button(ui, &label, pal.accent, width, true).clicked() {
                    acts.push(Action::Do(Do::JoinInvite(code.to_owned())));
                }
                ui.add_space(8.0);
                close |= wide_button(ui, "No Thanks", Color32::TRANSPARENT, width, true).clicked();
            }
        }
    });
    close
}

/// "● 120 Online  ● 4,210 Members", centred.
fn member_counts(ui: &mut Ui, online: u64, members: u64, width: f32) {
    let pal = p();
    let parts = [(pal.green, format!("{} Online", commas(online))), (pal.grey, format!("{} Members", commas(members)))];
    let widths: Vec<f32> = parts.iter().map(|(_, t)| text_width(ui.ctx(), t, f(14.0)) + 12.0).collect();
    let (r, _) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
    let mut x = r.center().x - (widths[0] + widths[1] + 16.0) / 2.0;
    for ((col, text), w) in parts.iter().zip(&widths) {
        ui.painter().circle_filled(pos2(x + 4.0, r.center().y + 1.0), 4.0, *col);
        ui.painter().text(pos2(x + 12.0, r.center().y), Align2::LEFT_CENTER, text, f(14.0), pal.secondary);
        x += w + 16.0;
    }
}

// ---------------------------------------------------------------------------
// Channels, leaving, thread settings
// ---------------------------------------------------------------------------

/// Text channel names are lower case with dashes.
fn channel_slug(s: &str) -> String {
    s.to_lowercase().chars().map(|c| if c.is_whitespace() { '-' } else { c }).collect()
}

pub fn create_channel(ctx: &egui::Context, c: &Client, w: &mut CreateChannel, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(g) = c.guild(&w.guild_id) else { return true };
    let pal = p();
    let width = 412.0;
    let community = g.features.iter().any(|f| f == "COMMUNITY");
    dialog(ctx, "create-channel", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new("Create Channel").font(fh(20.0)).color(pal.header));
        if let Some(cat) = w.parent.as_deref().and_then(|id| g.channels.iter().find(|x| x.id == id)) {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("in {}", cat.name)).font(f(14.0)).color(pal.secondary));
        }
        ui.add_space(20.0);
        form_label(ui, "Channel Type", false);
        let kinds: [(u8, Icon, &str, &str, bool); 5] = [
            (CH_TEXT, Icon::Hash, "Text", "Send messages, images, GIFs, emoji, opinions, and puns", true),
            (CH_VOICE, Icon::Speaker, "Voice", "Hang out together with voice, video, and screen share", true),
            (CH_FORUM, Icon::Forum, "Forum", "Create a space for organized discussions", community),
            (CH_ANNOUNCEMENT, Icon::Megaphone, "Announcement", "Important updates for people in and out of the server", community),
            (CH_STAGE, Icon::Stage, "Stage", "Host events with moderators and speakers", community),
        ];
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for (kind, icon, name, about, shown) in kinds {
                if !shown {
                    continue;
                }
                let (r, resp) = ui.allocate_exact_size(vec2(width, 60.0), Sense::click());
                let on = w.kind == kind;
                if on || resp.hovered() {
                    ui.painter().rect_filled(r, 8.0, if on { pal.selected } else { pal.hover });
                }
                let dot = pos2(r.left() + 22.0, r.center().y);
                ui.painter().circle_stroke(dot, 9.5, Stroke::new(if on { 5.5 } else { 1.5 }, if on { pal.accent } else { pal.secondary }));
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 56.0, r.center().y), Vec2::splat(24.0)), icon, pal.secondary);
                ui.painter().text(pos2(r.left() + 80.0, r.center().y - 10.0), Align2::LEFT_CENTER, name, fm(16.0), pal.header);
                text_fit(ui.painter(), pos2(r.left() + 80.0, r.center().y + 10.0), Align2::LEFT_CENTER, about, f(14.0), pal.secondary, width - 92.0);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    w.kind = kind;
                }
                ui.add_space(4.0);
            }
        });
        ui.add_space(16.0);
        form_label(ui, "Channel Name", false);
        let fr = field(ui, &mut w.name, "new-channel", width);
        if fr.changed() && !matches!(w.kind, CH_VOICE | CH_STAGE) {
            w.name = channel_slug(&w.name);
        }
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            icons::paint(ui.painter(), r, Icon::Lock, pal.header);
            ui.label(RichText::new("Private Channel").font(fm(16.0)).color(pal.header));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| switch(ui, &mut w.private));
        });
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new("Only selected members and roles will be able to view this channel.").font(f(14.0)).color(pal.secondary)).wrap());
        ui.add_space(24.0);
        let ok = !w.name.trim().is_empty();
        let enter = fr.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let pick = button_row(ui, width, &[("Cancel", pal.input), ("Create Channel", if ok { pal.accent } else { pal.accent.gamma_multiply(0.5) })]);
        close |= pick == Some(0);
        if ok && (pick == Some(1) || enter) {
            let me = c.me_id();
            let overwrites = if w.private {
                json!([{ "id": g.id, "type": 0, "allow": "0", "deny": VIEW_CHANNEL.to_string() }, { "id": me, "type": 1, "allow": VIEW_CHANNEL.to_string(), "deny": "0" }])
            } else {
                json!([])
            };
            let body = json!({ "name": w.name.trim(), "type": w.kind, "parent_id": w.parent, "permission_overwrites": overwrites });
            let done = Done::ChannelMade { guild_id: g.id.clone() };
            acts.push(Action::Do(Do::Rest { method: Method::Post, path: format!("/guilds/{}/channels", g.id), body: Some(body), done }));
        }
    });
    close
}

pub fn confirm(ctx: &egui::Context, w: &mut Confirm, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let pal = p();
    let width = 392.0;
    dialog(ctx, "confirm", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(egui::Label::new(RichText::new(&w.title).font(fh(20.0)).color(pal.header)).wrap());
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(&w.body).font(f(16.0)).color(pal.text)).wrap());
        ui.add_space(24.0);
        match button_row(ui, width, &[("Cancel", pal.input), (w.yes, if w.danger { pal.red } else { pal.accent })]) {
            Some(0) => close = true,
            Some(_) => {
                acts.extend(w.act.take().map(Action::Do));
                close = true;
            }
            None => {}
        }
    });
    close
}

pub fn edit_thread(ctx: &egui::Context, c: &Client, w: &mut EditThread, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(t) = c.find_channel(&w.id) else { return true };
    let pal = p();
    let width = 412.0;
    let parent = t.guild_id.as_deref().and_then(|g| c.guild(g)).and_then(|g| g.parent_of(t));
    let post = parent.is_some_and(Channel::is_forum);
    dialog(ctx, "edit-thread", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new(if post { "Edit Post" } else { "Edit Thread" }).font(fh(20.0)).color(pal.header));
        ui.add_space(20.0);
        form_label(ui, if post { "Post Title" } else { "Thread Name" }, false);
        field(ui, &mut w.name, "", width);
        let tags = parent.map(|f| f.tags.as_slice()).unwrap_or_default();
        if !tags.is_empty() {
            ui.add_space(20.0);
            form_label(ui, "Tags", false);
            super::forum::tag_picker(ui, tags, &mut w.tags, width);
        }
        ui.add_space(20.0);
        form_label(ui, "Slowmode", false);
        choice(ui, "slow", &mut w.slowmode, SLOWMODES, width);
        ui.add_space(20.0);
        form_label(ui, "Hide After Inactivity", false);
        choice(ui, "archive", &mut w.auto_archive, ARCHIVE, width);
        ui.add_space(24.0);
        let ok = !w.name.trim().is_empty();
        match button_row(ui, width, &[("Cancel", pal.input), ("Save Changes", if ok { pal.accent } else { pal.accent.gamma_multiply(0.5) })]) {
            Some(0) => close = true,
            Some(_) if ok => {
                let mut body = json!({ "name": w.name.trim(), "rate_limit_per_user": w.slowmode, "auto_archive_duration": w.auto_archive });
                if post {
                    body["applied_tags"] = json!(w.tags);
                }
                acts.push(Action::Do(Do::Rest { method: Method::Patch, path: format!("/channels/{}", w.id), body: Some(body), done: Done::Nothing }));
                close = true;
            }
            _ => {}
        }
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_make_channels_in_categories() {
        let own = new_server("crabs", None, 0);
        assert_eq!(own["channels"], json!([]));
        assert_eq!(own["system_channel_id"], Value::Null);
        let study = new_server("crabs", None, 3);
        let list = study["channels"].as_array().unwrap();
        assert_eq!(list.len(), 2 + 4 + 3);
        let ids: HashSet<&str> = list.iter().map(|c| c["id"].as_str().unwrap()).collect();
        assert_eq!(ids.len(), list.len(), "every channel needs its own ID");
        assert!(ids.contains(study["system_channel_id"].as_str().unwrap()));
    }

    #[test]
    fn text_channel_names() {
        assert_eq!(channel_slug("Off Topic Chat"), "off-topic-chat");
    }
}

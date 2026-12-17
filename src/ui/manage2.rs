//! Changing a server: the role editor, emoji upload, a small "type a new
//! value" window, and the window for scheduling an event.

use super::client::{Action, Client, Modal};
use super::net::Do;
use super::popups::{backdrop, dialog};
use super::servers::{Confirm, choice, corner_close};
use super::widgets::*;
use crate::backend::{Done, Method};
use crate::model::*;
use crate::theme::p;
use chrono::TimeZone;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2, vec2};
use serde_json::json;

pub const MANAGE_EVENTS: u64 = 1 << 33;

/// Every permission a role can hold, in the order Discord lists them.
pub const ROLE_PERMS: &[(u64, &str)] = &[
    (VIEW_CHANNEL, "View Channels"),
    (MANAGE_CHANNELS, "Manage Channels"),
    (MANAGE_ROLES, "Manage Roles"),
    (MANAGE_EXPRESSIONS, "Manage Expressions"),
    (1 << 7, "View Audit Log"),
    (1 << 29, "Manage Webhooks"),
    (MANAGE_GUILD, "Manage Server"),
    (CREATE_INVITE, "Create Invite"),
    (1 << 26, "Change Nickname"),
    (1 << 27, "Manage Nicknames"),
    (KICK_MEMBERS, "Kick Members"),
    (BAN_MEMBERS, "Ban Members"),
    (1 << 40, "Timeout Members"),
    (SEND_MESSAGES, "Send Messages"),
    (SEND_IN_THREADS, "Send Messages in Threads"),
    (CREATE_PUBLIC_THREADS, "Create Public Threads"),
    (CREATE_PRIVATE_THREADS, "Create Private Threads"),
    (1 << 14, "Embed Links"),
    (1 << 15, "Attach Files"),
    (1 << 6, "Add Reactions"),
    (1 << 18, "Use External Emoji"),
    (1 << 37, "Use External Stickers"),
    (1 << 17, "Mention @everyone, @here and All Roles"),
    (MANAGE_MESSAGES, "Manage Messages"),
    (PIN_MESSAGES, "Pin Messages"),
    (MANAGE_THREADS, "Manage Threads"),
    (READ_HISTORY, "Read Message History"),
    (1 << 12, "Send Text-to-Speech Messages"),
    (1 << 31, "Use Application Commands"),
    (1 << 20, "Connect"),
    (1 << 21, "Speak"),
    (1 << 9, "Video"),
    (1 << 25, "Use Voice Activity"),
    (1 << 8, "Priority Speaker"),
    (1 << 22, "Mute Members"),
    (1 << 23, "Deafen Members"),
    (1 << 24, "Move Members"),
    (MANAGE_EVENTS, "Manage Events"),
    (1 << 3, "Administrator"),
];

/// Discord's role colour choices.
const COLOURS: &[u32] = &[
    0x1ABC9C, 0x2ECC71, 0x3498DB, 0x9B59B6, 0xE91E63, 0xF1C40F, 0xE67E22, 0xE74C3C, 0x95A5A6, 0x607D8B, 0x11806A, 0x1F8B4C, 0x206694, 0x71368A, 0xAD1457,
    0xC27C0E, 0xA84300, 0x992D22, 0x979C9F, 0x546E7A,
];

pub struct RoleEdit {
    guild_id: String,
    /// `None` while making a new role.
    role_id: Option<String>,
    name: String,
    color: u32,
    hoist: bool,
    mentionable: bool,
    perms: u64,
}

impl RoleEdit {
    pub fn new(guild_id: &str) -> Self {
        RoleEdit { guild_id: guild_id.to_owned(), role_id: None, name: "new role".into(), color: 0, hoist: false, mentionable: false, perms: 0 }
    }

    pub fn of(guild_id: &str, r: &Role) -> Self {
        RoleEdit { guild_id: guild_id.to_owned(), role_id: Some(r.id.clone()), name: r.name.clone(), color: r.color, hoist: r.hoist, mentionable: r.mentionable, perms: r.permissions }
    }
}

pub fn edit_role(ctx: &egui::Context, c: &Client, w: &mut RoleEdit, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(g) = c.guild(&w.guild_id) else { return true };
    let pal = p();
    let width = 480.0;
    let everyone = w.role_id.as_deref() == Some(g.id.as_str());
    dialog(ctx, "edit-role", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new(if w.role_id.is_some() { "Edit Role" } else { "Create Role" }).font(fh(20.0)).color(pal.header));
        ui.add_space(16.0);
        egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 300.0).max(200.0)).show(ui, |ui| {
            ui.set_width(width);
            if !everyone {
                form_label(ui, "Role Name", true);
                field(ui, &mut w.name, "", width);
                ui.add_space(20.0);
                form_label(ui, "Role Colour", false);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for col in std::iter::once(&0u32).chain(COLOURS) {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                        let fill = if *col == 0 { pal.secondary } else { Color32::from_rgb((col >> 16) as u8, (col >> 8) as u8, *col as u8) };
                        ui.painter().rect_filled(r, 4.0, fill);
                        if w.color == *col {
                            ui.painter().rect_stroke(r.expand(2.0), 6.0, Stroke::new(2.0, pal.header), StrokeKind::Outside);
                        }
                        if resp.on_hover_text(if *col == 0 { "Default".to_owned() } else { format!("#{col:06X}") }).clicked() {
                            w.color = *col;
                        }
                    }
                });
                ui.add_space(20.0);
                for (label, desc, value) in [
                    ("Display role members separately from online members", "", &mut w.hoist),
                    ("Allow anyone to @mention this role", "", &mut w.mentionable),
                ] {
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(label).font(fm(16.0)).color(pal.header)).wrap());
                        let _ = desc;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| switch(ui, value));
                    });
                    ui.add_space(12.0);
                }
            }
            ui.add_space(8.0);
            ui.label(RichText::new("PERMISSIONS").font(fh(12.0)).color(pal.secondary));
            ui.add_space(8.0);
            for (bit, name) in ROLE_PERMS {
                let mut on = w.perms & bit != 0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(*name).font(f(16.0)).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if switch(ui, &mut on).changed() {
                            w.perms = if on { w.perms | bit } else { w.perms & !bit };
                        }
                    });
                });
                ui.add_space(8.0);
            }
        });
        ui.add_space(20.0);
        let ok = !w.name.trim().is_empty();
        let mut buttons = vec![("Cancel", pal.input)];
        let deletable = w.role_id.is_some() && !everyone;
        if deletable {
            buttons.push(("Delete Role", pal.red));
        }
        buttons.push(("Save Changes", if ok { pal.accent } else { pal.accent.gamma_multiply(0.5) }));
        let last = buttons.len() - 1;
        match button_row(ui, width, &buttons) {
            Some(0) => close = true,
            Some(i) if i == last && ok => {
                // Permissions travel as text: they don't fit a JSON number.
                let mut body = json!({ "permissions": w.perms.to_string() });
                if !everyone {
                    body["name"] = json!(w.name.trim());
                    body["color"] = json!(w.color);
                    body["hoist"] = json!(w.hoist);
                    body["mentionable"] = json!(w.mentionable);
                }
                let (method, path, said) = match &w.role_id {
                    Some(id) => (Method::Patch, format!("/guilds/{}/roles/{id}", w.guild_id), "Role updated."),
                    None => (Method::Post, format!("/guilds/{}/roles", w.guild_id), "Role created."),
                };
                acts.push(Action::Do(Do::Rest { method, path, body: Some(body), done: Done::Say(said) }));
                close = true;
            }
            Some(i) if i != last => {
                if let Some(id) = &w.role_id {
                    acts.push(Action::OpenModal(Modal::Confirm(Confirm {
                        title: "Delete Role".into(),
                        body: format!("Are you sure you want to delete the {} role? This can't be undone.", w.name),
                        yes: "Delete",
                        danger: true,
                        act: Some(Do::Rest { method: Method::Delete, path: format!("/guilds/{}/roles/{id}", w.guild_id), body: None, done: Done::Say("Role deleted.") }),
                    })));
                }
            }
            _ => {}
        }
    });
    close
}

// ---------------------------------------------------------------------------
// One text box that changes one thing
// ---------------------------------------------------------------------------

pub struct Prompt {
    pub title: &'static str,
    pub label: &'static str,
    pub value: String,
    pub path: String,
    /// The JSON field the value is sent as.
    pub key: &'static str,
    pub said: &'static str,
}

pub fn prompt(ctx: &egui::Context, w: &mut Prompt, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let pal = p();
    let width = 400.0;
    dialog(ctx, "prompt", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new(w.title).font(fh(20.0)).color(pal.header));
        ui.add_space(16.0);
        form_label(ui, w.label, false);
        let enter = field(ui, &mut w.value, "", width).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(24.0);
        let ok = !w.value.trim().is_empty();
        let pick = button_row(ui, width, &[("Cancel", pal.input), ("Save", if ok { pal.accent } else { pal.accent.gamma_multiply(0.5) })]);
        if pick == Some(0) {
            close = true;
        } else if ok && (pick == Some(1) || enter) {
            let mut body = serde_json::Map::new();
            body.insert(w.key.to_owned(), json!(w.value.trim()));
            acts.push(Action::Do(Do::Rest { method: Method::Patch, path: w.path.clone(), body: Some(body.into()), done: Done::Say(w.said) }));
            close = true;
        }
    });
    close
}

// ---------------------------------------------------------------------------
// Pictures for upload
// ---------------------------------------------------------------------------

/// A name Discord accepts for an emoji, made from a file name.
pub fn emoji_name(file_stem: &str) -> String {
    let mut s: String = file_stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    s.truncate(32);
    while s.len() < 2 {
        s.push('_');
    }
    s
}

/// Read a picture file as the `data:` text Discord's API takes.
pub fn data_uri(path: &std::path::Path, max_bytes: usize) -> Result<String, String> {
    use base64::Engine;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return Err("That isn't a PNG, JPEG, GIF or WebP picture.".into()),
    };
    let bytes = std::fs::read(path).map_err(|e| format!("Couldn't read the file: {e}"))?;
    if bytes.len() > max_bytes {
        return Err(format!("That file is too big (the limit is {} KB).", max_bytes / 1024));
    }
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// Ask for a picture and upload it as a new emoji.
pub fn upload_emoji(guild_id: &str, acts: &mut Vec<Action>) {
    let Some(path) = rfd::FileDialog::new().set_title("Upload Emoji").add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file() else { return };
    match data_uri(&path, 256 * 1024) {
        Ok(image) => {
            let name = emoji_name(path.file_stem().and_then(|s| s.to_str()).unwrap_or("emoji"));
            acts.push(Action::Do(Do::Rest { method: Method::Post, path: format!("/guilds/{guild_id}/emojis"), body: Some(json!({ "name": name, "image": image })), done: Done::Say("Emoji uploaded.") }));
        }
        Err(e) => acts.push(Action::Toast(e)),
    }
}

/// Ask for a picture and upload it as a new sticker.
pub fn upload_sticker(guild_id: &str, acts: &mut Vec<Action>) {
    let Some(path) = rfd::FileDialog::new().set_title("Upload Sticker").add_filter("Stickers", &["png", "apng", "gif"]).pick_file() else { return };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mime = match ext.as_str() {
        "png" | "apng" => "image/png",
        "gif" => "image/gif",
        _ => return acts.push(Action::Toast("Stickers have to be PNG, APNG or GIF files.".into())),
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) if b.len() <= 512 * 1024 => b,
        Ok(_) => return acts.push(Action::Toast("That file is too big (the limit is 512 KB).".into())),
        Err(e) => return acts.push(Action::Toast(format!("Couldn't read the file: {e}"))),
    };
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("sticker");
    let name = sticker_name(stem);
    let file = crate::backend::Upload { name: path.file_name().and_then(|s| s.to_str()).unwrap_or("sticker.png").to_owned(), bytes };
    // "tags" is what the sticker is suggested for; its own name is the best guess we have.
    let fields = vec![("name", name.clone()), ("description", String::new()), ("tags", name)];
    acts.push(Action::Do(Do::Form { path: format!("/guilds/{guild_id}/stickers"), fields, file, mime, done: Done::Say("Sticker uploaded.") }));
}

/// A sticker name Discord accepts (2 to 30 characters), made from a file name.
pub fn sticker_name(file_stem: &str) -> String {
    let mut s: String = file_stem.trim().chars().take(30).collect();
    while s.chars().count() < 2 {
        s.push('_');
    }
    s
}

/// Where a role lands when moved one step: the pair of (role, new position) to send.
pub fn role_swap(sorted: &[(String, i64)], index: usize, up: bool) -> Option<[(String, i64); 2]> {
    let other = if up { index.checked_sub(1)? } else { index + 1 };
    let (a, b) = (sorted.get(index)?, sorted.get(other)?);
    Some([(a.0.clone(), b.1), (b.0.clone(), a.1)])
}

/// Ask for a picture and make it your profile banner (Nitro accounts only).
pub fn change_banner(acts: &mut Vec<Action>) {
    let Some(path) = rfd::FileDialog::new().set_title("Change Banner").add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file() else { return };
    match data_uri(&path, 8 * 1024 * 1024) {
        Ok(image) => acts.push(Action::Do(Do::Rest { method: Method::Patch, path: "/users/@me".into(), body: Some(json!({ "banner": image })), done: Done::Me("Banner changed.") })),
        Err(e) => acts.push(Action::Toast(e)),
    }
}

/// Ask for a picture and make it your avatar.
pub fn change_avatar(acts: &mut Vec<Action>) {
    let Some(path) = rfd::FileDialog::new().set_title("Change Avatar").add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file() else { return };
    match data_uri(&path, 8 * 1024 * 1024) {
        Ok(image) => acts.push(Action::Do(Do::Rest { method: Method::Patch, path: "/users/@me".into(), body: Some(json!({ "avatar": image })), done: Done::Me("Avatar changed.") })),
        Err(e) => acts.push(Action::Toast(e)),
    }
}

// ---------------------------------------------------------------------------
// Scheduling an event
// ---------------------------------------------------------------------------

pub struct NewEvent {
    guild_id: String,
    name: String,
    description: String,
    /// A voice or stage channel, or `None` for "somewhere else".
    channel: Option<usize>,
    location: String,
    date: String,
    time: String,
    /// The event being changed, when this isn't a new one.
    editing: Option<String>,
}

impl NewEvent {
    /// Start from an existing event, to change it.
    pub fn of(g: &Guild, e: &serde_json::Value) -> Self {
        let voice = g.channels.iter().filter(|ch| matches!(ch.kind, CH_VOICE | CH_STAGE));
        let channel = e["channel_id"].as_str().and_then(|id| voice.clone().position(|ch| ch.id == id));
        let start = e["scheduled_start_time"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&chrono::Local));
        NewEvent {
            guild_id: g.id.clone(),
            name: e["name"].as_str().unwrap_or("").to_owned(),
            description: e["description"].as_str().unwrap_or("").to_owned(),
            channel,
            location: e["entity_metadata"]["location"].as_str().unwrap_or("").to_owned(),
            date: start.map(|t| t.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            time: start.map(|t| t.format("%H:%M").to_string()).unwrap_or_default(),
            editing: e["id"].as_str().map(str::to_owned),
        }
    }

    pub fn new(guild_id: &str) -> Self {
        let soon = chrono::Local::now() + chrono::Duration::hours(1);
        NewEvent {
            guild_id: guild_id.to_owned(),
            name: String::new(),
            description: String::new(),
            channel: Some(0),
            location: String::new(),
            date: soon.format("%Y-%m-%d").to_string(),
            time: soon.format("%H:00").to_string(),
            editing: None,
        }
    }
}

/// "2027-01-03" and "19:30" in your own time zone, as a moment in time.
pub fn event_start(date: &str, time: &str) -> Option<chrono::DateTime<chrono::Local>> {
    let naive = chrono::NaiveDateTime::parse_from_str(&format!("{} {}", date.trim(), time.trim()), "%Y-%m-%d %H:%M").ok()?;
    chrono::Local.from_local_datetime(&naive).earliest()
}

pub fn new_event(ctx: &egui::Context, c: &Client, w: &mut NewEvent, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let Some(g) = c.guild(&w.guild_id) else { return true };
    let pal = p();
    let width = 440.0;
    let voice: Vec<&Channel> = g.channels.iter().filter(|ch| matches!(ch.kind, CH_VOICE | CH_STAGE)).collect();
    if voice.is_empty() {
        w.channel = None;
    }
    let editing = w.editing.is_some();
    dialog(ctx, "new-event", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new(if editing { "Edit Event" } else { "Create Event" }).font(fh(20.0)).color(pal.header));
        ui.add_space(16.0);
        form_label(ui, "Where is your event?", false);
        let mut options: Vec<(Option<usize>, &str)> = voice.iter().enumerate().map(|(i, ch)| (Some(i), ch.name.as_str())).collect();
        options.push((None, "Somewhere Else"));
        choice(ui, "where", &mut w.channel, &options, width);
        if w.channel.is_none() {
            ui.add_space(12.0);
            field(ui, &mut w.location, "Add a location, link, or something", width);
        }
        ui.add_space(20.0);
        form_label(ui, "Event Topic", true);
        field(ui, &mut w.name, "What's your event?", width);
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let half = (width - 12.0) / 2.0;
            ui.vertical(|ui| {
                form_label(ui, "Start Date", true);
                field(ui, &mut w.date, "YYYY-MM-DD", half);
            });
            ui.vertical(|ui| {
                form_label(ui, "Start Time", true);
                field(ui, &mut w.time, "HH:MM", half);
            });
        });
        ui.add_space(20.0);
        form_label(ui, "Description", false);
        field(ui, &mut w.description, "Tell people a little more about your event", width);
        let start = event_start(&w.date, &w.time);
        let future = start.is_some_and(|s| s > chrono::Local::now());
        if !future {
            ui.add_space(8.0);
            let why = if start.is_none() { "Write the date as 2027-01-31 and the time as 19:30." } else { "The start has to be in the future." };
            ui.label(RichText::new(why).font(f(12.0)).color(pal.red));
        }
        ui.add_space(24.0);
        let ok = future && !w.name.trim().is_empty() && (w.channel.is_some() || !w.location.trim().is_empty());
        match button_row(ui, width, &[("Cancel", pal.input), (if editing { "Save Changes" } else { "Create Event" }, if ok { pal.accent } else { pal.accent.gamma_multiply(0.5) })]) {
            Some(0) => close = true,
            Some(_) if ok => {
                let Some(start) = start else { return };
                let mut body = json!({ "name": w.name.trim(), "description": w.description.trim(), "privacy_level": 2, "scheduled_start_time": start.to_rfc3339() });
                match w.channel.and_then(|i| voice.get(i)) {
                    Some(ch) => {
                        body["entity_type"] = json!(if ch.kind == CH_STAGE { 1 } else { 2 });
                        body["channel_id"] = json!(ch.id);
                    }
                    None => {
                        // Events held elsewhere must say when they end; Discord's own default is an hour.
                        body["entity_type"] = json!(3);
                        body["entity_metadata"] = json!({ "location": w.location.trim() });
                        body["scheduled_end_time"] = json!((start + chrono::Duration::hours(1)).to_rfc3339());
                    }
                }
                let (method, path, said) = match &w.editing {
                    Some(id) => (Method::Patch, format!("/guilds/{}/scheduled-events/{id}", w.guild_id), "Event updated."),
                    None => (Method::Post, format!("/guilds/{}/scheduled-events", w.guild_id), "Event created."),
                };
                acts.push(Action::Do(Do::Rest { method, path, body: Some(body), done: Done::EventMade(w.guild_id.clone(), said) }));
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
    fn emoji_names_are_made_safe() {
        assert_eq!(emoji_name("party parrot!"), "party_parrot_");
        assert_eq!(emoji_name("x"), "x_");
        assert_eq!(emoji_name(&"a".repeat(40)).len(), 32);
    }

    #[test]
    fn event_times_are_read_strictly() {
        let t = event_start("2027-01-03", " 19:30 ").unwrap();
        assert_eq!(t.format("%Y-%m-%d %H:%M").to_string(), "2027-01-03 19:30");
        assert!(event_start("03/01/2027", "19:30").is_none());
        assert!(event_start("2027-01-03", "7pm").is_none());
    }

    #[test]
    fn roles_swap_places_with_their_neighbour() {
        let list = vec![("a".to_owned(), 3), ("b".to_owned(), 2), ("c".to_owned(), 1)];
        assert_eq!(role_swap(&list, 1, true), Some([("b".to_owned(), 3), ("a".to_owned(), 2)]));
        assert_eq!(role_swap(&list, 1, false), Some([("b".to_owned(), 1), ("c".to_owned(), 2)]));
        assert_eq!(role_swap(&list, 0, true), None);
        assert_eq!(role_swap(&list, 2, false), None);
    }

    #[test]
    fn sticker_names_fit_the_limits() {
        assert_eq!(sticker_name("x"), "x_");
        assert_eq!(sticker_name(&"é".repeat(40)).chars().count(), 30);
    }

    #[test]
    fn pictures_must_be_pictures() {
        assert!(data_uri(std::path::Path::new("notes.txt"), 1000).is_err());
    }

    #[test]
    fn each_permission_is_listed_once() {
        let mut seen = 0u64;
        for (bit, _) in ROLE_PERMS {
            assert_eq!(seen & bit, 0);
            seen |= bit;
        }
    }
}

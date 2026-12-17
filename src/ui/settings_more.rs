//! The rest of User Settings: profile, authorised apps, connections,
//! accessibility, keybinds, streamer mode, advanced and subscriptions.

use super::client::{Action, Client};
use super::net::Do;
use super::settings_ui::{divider, title, toggle_row};
use super::widgets::*;
use crate::backend::{Done, Method};
use crate::theme::p;
use eframe::egui::{self, Align2, Color32, RichText, Sense, Stroke, StrokeKind, Ui, vec2, pos2, Rect};
use serde_json::json;

fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(f(14.0)).color(p().secondary)).wrap());
}

fn small_head(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(fh(12.0)).color(p().secondary));
    ui.add_space(6.0);
}

/// Ask for a list once per visit to the settings window.
fn fetch_once(c: &mut Client, key: &'static str, path: &str, acts: &mut Vec<Action>) {
    if c.demo || !c.more.asked.insert(key) {
        return;
    }
    acts.push(Action::Do(Do::Rest { method: Method::Get, path: path.to_owned(), body: None, done: Done::Store(key) }));
}

/// The text boxes of the profile page.
#[derive(Clone, Default, PartialEq)]
pub struct ProfileEdit {
    pub name: String,
    pub pronouns: String,
    pub bio: String,
}

pub fn profiles(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Profiles");
    let Some(me) = c.me.clone() else {
        note(ui, "Still connecting…");
        return;
    };
    let saved = {
        let prof = c.profiles.get(&me.id);
        ProfileEdit {
            name: me.global_name.clone().unwrap_or_default(),
            pronouns: prof.and_then(|p| p.pronouns.clone()).unwrap_or_default(),
            bio: prof.and_then(|p| p.bio.clone()).unwrap_or_default(),
        }
    };
    if !c.demo && c.more.asked.insert("my-profile") {
        acts.push(Action::FetchOnce(format!("user:{}", me.id), crate::backend::Command::FetchUser { user_id: me.id.clone() }));
    }
    // Start editing from what's saved; pick up the profile when it arrives if nothing was typed yet.
    let untouched = c.more.profile_edit.as_ref().is_none_or(|(e, base)| e == base);
    if untouched {
        c.more.profile_edit = Some((saved.clone(), saved.clone()));
    }
    let Some((edit, _)) = &mut c.more.profile_edit else { return };
    let w = ((ui.available_width() - 24.0) * 0.55).max(260.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                if button(ui, "Change Avatar", pal.accent, 140.0).clicked() {
                    super::manage2::change_avatar(acts);
                }
                // Discord only takes a banner from Nitro accounts.
                if me.premium_type == 2 {
                    ui.add_space(8.0);
                    if button(ui, "Change Banner", pal.input, 140.0).clicked() {
                        super::manage2::change_banner(acts);
                    }
                }
            });
            ui.add_space(20.0);
            form_label(ui, "Display Name", false);
            field(ui, &mut edit.name, &me.username, w);
            ui.add_space(20.0);
            form_label(ui, "Pronouns", false);
            field(ui, &mut edit.pronouns, "Add your pronouns", w);
            ui.add_space(20.0);
            form_label(ui, "About Me", false);
            let frame = egui::Frame::new().fill(pal.input).corner_radius(8).stroke(Stroke::new(1.0, pal.border)).inner_margin(egui::Margin::symmetric(11, 9));
            ui.add(egui::TextEdit::multiline(&mut edit.bio).font(f(16.0)).desired_width(w - 24.0).desired_rows(5).char_limit(190).frame(frame));
            ui.add_space(4.0);
            ui.label(RichText::new(format!("{}", 190usize.saturating_sub(edit.bio.chars().count()))).font(f(12.0)).color(pal.muted));
        });
        ui.add_space(24.0);
        // Preview card
        ui.vertical(|ui| {
            small_head(ui, "PREVIEW");
            let cw = (ui.available_width() - 4.0).clamp(200.0, 300.0);
            let (card, _) = ui.allocate_exact_size(vec2(cw, 260.0), Sense::hover());
            ui.painter().rect(card, 8.0, pal.floating, Stroke::new(1.0, pal.border), StrokeKind::Inside);
            let banner = Rect::from_min_size(card.min, vec2(cw, 60.0));
            ui.painter().rect_filled(banner, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, pal.accent);
            let ar = Rect::from_min_size(pos2(card.left() + 16.0, banner.bottom() - 40.0), egui::Vec2::splat(80.0));
            ui.painter().circle_filled(ar.center(), 46.0, pal.floating);
            avatar(ui, ar, &me.avatar_url_sized(160, true), me.display_name(), None, pal.floating, false);
            let x = card.left() + 16.0;
            let shown = if edit.name.trim().is_empty() { me.username.as_str() } else { edit.name.trim() };
            text_fit(ui.painter(), pos2(x, ar.bottom() + 22.0), Align2::LEFT_CENTER, shown, fh(20.0), pal.header, cw - 32.0);
            let sub = if edit.pronouns.trim().is_empty() { me.username.clone() } else { format!("{} • {}", me.username, edit.pronouns.trim()) };
            text_fit(ui.painter(), pos2(x, ar.bottom() + 44.0), Align2::LEFT_CENTER, &sub, f(14.0), pal.text, cw - 32.0);
            let mut y = ar.bottom() + 70.0;
            for line in edit.bio.lines().take(4) {
                text_fit(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, line, f(14.0), pal.text, cw - 32.0);
                y += 18.0;
            }
        });
    });
    ui.add_space(20.0);
    let Some((edit, base)) = c.more.profile_edit.clone() else { return };
    let changed = edit != base;
    ui.horizontal(|ui| {
        if wide_button(ui, "Save Changes", if changed { pal.green } else { pal.green.gamma_multiply(0.4) }, 150.0, changed).clicked() && changed {
            if edit.name != base.name {
                let name = edit.name.trim();
                let body = json!({ "global_name": if name.is_empty() { serde_json::Value::Null } else { json!(name) } });
                acts.push(Action::Do(Do::Rest { method: Method::Patch, path: "/users/@me".into(), body: Some(body), done: Done::Nothing }));
            }
            if edit.pronouns != base.pronouns || edit.bio != base.bio {
                let body = json!({ "pronouns": edit.pronouns.trim(), "bio": edit.bio.trim() });
                acts.push(Action::Do(Do::Rest { method: Method::Patch, path: "/users/@me/profile".into(), body: Some(body), done: Done::Say("Profile saved.") }));
            } else {
                acts.push(Action::Toast("Profile saved.".into()));
            }
            // Show what was saved straight away.
            if let Some(m) = &mut c.me {
                m.global_name = Some(edit.name.trim().to_owned()).filter(|n| !n.is_empty());
            }
            if let Some(pr) = c.profiles.get_mut(&me.id) {
                pr.pronouns = Some(edit.pronouns.trim().to_owned());
                pr.bio = Some(edit.bio.trim().to_owned());
            }
            c.more.profile_edit = Some((edit.clone(), edit.clone()));
        }
        ui.add_space(8.0);
        if changed && wide_button(ui, "Reset", pal.input, 90.0, true).clicked() {
            c.more.profile_edit = None;
        }
    });
    ui.add_space(12.0);
    note(ui, "A banner needs Nitro. Profile colours and per-server profiles are changed on discord.com.");
}

pub fn authorized_apps(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Authorized Apps");
    note(ui, "Apps and bots you've let use your account. Deauthorize any you no longer use.");
    ui.add_space(16.0);
    fetch_once(c, "oauth-tokens", "/oauth2/tokens", acts);
    let Some(list) = c.more.fetched.get("oauth-tokens").and_then(|v| v.as_array()).cloned() else {
        note(ui, "Loading…");
        return;
    };
    if list.is_empty() {
        note(ui, "You haven't authorized any apps.");
        return;
    }
    for app in &list {
        let Some(id) = app["id"].as_str() else { continue };
        let name = app["application"]["name"].as_str().unwrap_or("Unknown app");
        let about = app["application"]["description"].as_str().unwrap_or("");
        let scopes: Vec<&str> = app["scopes"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
        egui::Frame::new().fill(pal.sidebar).corner_radius(8).stroke(Stroke::new(1.0, pal.border)).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 130.0);
                    ui.label(RichText::new(name).font(fh(16.0)).color(pal.header));
                    if !about.is_empty() {
                        ui.add(egui::Label::new(RichText::new(about.lines().next().unwrap_or("")).font(f(14.0)).color(pal.secondary)).truncate());
                    }
                    if !scopes.is_empty() {
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(RichText::new(format!("Can: {}", scopes.join(", "))).font(f(12.0)).color(pal.muted)).wrap());
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, "Deauthorize", pal.red, 110.0).clicked() {
                        acts.push(Action::Do(Do::Rest { method: Method::Delete, path: format!("/oauth2/tokens/{id}"), body: None, done: Done::Say("App deauthorized.") }));
                        if let Some(v) = c.more.fetched.get_mut("oauth-tokens").and_then(|v| v.as_array_mut()) {
                            v.retain(|a| a["id"].as_str() != Some(id));
                        }
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
}

fn service_name(kind: &str) -> String {
    match kind {
        "github" => "GitHub".into(),
        "youtube" => "YouTube".into(),
        "playstation" => "PlayStation Network".into(),
        "xbox" => "Xbox".into(),
        "battlenet" => "Battle.net".into(),
        "leagueoflegends" => "League of Legends".into(),
        "riotgames" => "Riot Games".into(),
        "epicgames" => "Epic Games".into(),
        "paypal" => "PayPal".into(),
        "tiktok" => "TikTok".into(),
        "twitter" => "X".into(),
        "ebay" => "eBay".into(),
        other => {
            let mut c = other.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

pub fn connections(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Connections");
    note(ui, "Accounts you've linked to Discord. New ones are added on discord.com, since linking signs you in to the other service.");
    ui.add_space(16.0);
    fetch_once(c, "connections", "/users/@me/connections", acts);
    let Some(list) = c.more.fetched.get("connections").and_then(|v| v.as_array()).cloned() else {
        note(ui, "Loading…");
        return;
    };
    if list.is_empty() {
        note(ui, "No accounts are connected.");
        return;
    }
    for conn in &list {
        let (Some(kind), Some(id)) = (conn["type"].as_str(), conn["id"].as_str()) else { continue };
        let name = conn["name"].as_str().unwrap_or("");
        let shown = conn["visibility"].as_u64().unwrap_or(0) != 0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
        ui.painter().rect(row, 8.0, pal.sidebar, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        ui.painter().text(pos2(row.left() + 16.0, row.center().y - 10.0), Align2::LEFT_CENTER, name, fm(16.0), pal.header);
        let mut sub = service_name(kind);
        if conn["verified"].as_bool() == Some(true) {
            sub.push_str(" · Verified");
        }
        sub.push_str(if shown { " · Shown on profile" } else { " · Hidden" });
        ui.painter().text(pos2(row.left() + 16.0, row.center().y + 11.0), Align2::LEFT_CENTER, sub, f(13.0), pal.secondary);
        let b = Rect::from_min_size(pos2(row.right() - 196.0, row.center().y - 16.0), vec2(90.0, 32.0));
        let vis = ui.interact(b, ui.id().with(("conn-vis", id)), Sense::click());
        ui.painter().rect_filled(b, 8.0, if vis.hovered() { pal.hover } else { pal.input });
        ui.painter().text(b.center(), Align2::CENTER_CENTER, if shown { "Hide" } else { "Show" }, fm(14.0), pal.header);
        let path = format!("/users/@me/connections/{kind}/{id}");
        if vis.clicked() {
            acts.push(Action::Do(Do::Rest { method: Method::Patch, path: path.clone(), body: Some(json!({ "visibility": if shown { 0 } else { 1 } })), done: Done::Nothing }));
            if let Some(v) = c.more.fetched.get_mut("connections").and_then(|v| v.as_array_mut()) {
                for x in v.iter_mut().filter(|x| x["id"].as_str() == Some(id) && x["type"].as_str() == Some(kind)) {
                    x["visibility"] = json!(if shown { 0 } else { 1 });
                }
            }
        }
        let d = Rect::from_min_size(pos2(row.right() - 98.0, row.center().y - 16.0), vec2(82.0, 32.0));
        let del = ui.interact(d, ui.id().with(("conn-del", id)), Sense::click());
        ui.painter().rect(d, 8.0, if del.hovered() { pal.red } else { Color32::TRANSPARENT }, Stroke::new(1.0, pal.red), StrokeKind::Inside);
        ui.painter().text(d.center(), Align2::CENTER_CENTER, "Remove", fm(14.0), pal.header);
        if del.clicked() {
            acts.push(Action::Do(Do::Rest { method: Method::Delete, path, body: None, done: Done::Say("Connection removed.") }));
            if let Some(v) = c.more.fetched.get_mut("connections").and_then(|v| v.as_array_mut()) {
                v.retain(|x| !(x["id"].as_str() == Some(id) && x["type"].as_str() == Some(kind)));
            }
        }
        ui.add_space(8.0);
    }
}

/// Change one of the account's own settings, here and on Discord.
fn set_account(c: &mut Client, acts: &mut Vec<Action>, key: &str, value: serde_json::Value) {
    if let Some(s) = c.more.fetched.get_mut("user-settings") {
        s[key] = value.clone();
    }
    let mut body = serde_json::Map::new();
    body.insert(key.to_owned(), value);
    acts.push(Action::Do(Do::Rest { method: Method::Patch, path: "/users/@me/settings".into(), body: Some(body.into()), done: Done::Nothing }));
}

/// Who may send a friend request: 0 everyone, else bit 1 friends of friends, bit 2 server members.
pub fn friend_sources(v: &serde_json::Value) -> (bool, bool, bool) {
    let all = v["all"].as_bool().unwrap_or(false);
    (all, all || v["mutual_friends"].as_bool().unwrap_or(false), all || v["mutual_guilds"].as_bool().unwrap_or(false))
}

pub fn privacy(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Privacy & Safety");
    fetch_once(c, "user-settings", "/users/@me/settings", acts);
    let Some(s) = c.more.fetched.get("user-settings").cloned() else {
        note(ui, "Loading…");
        return;
    };
    if let Some(e) = s["error"].as_str() {
        note(ui, &format!("Discord wouldn't hand over these settings ({e}). Change them on discord.com."));
        return;
    }
    small_head(ui, "DIRECT MESSAGE FILTER");
    note(ui, "Scan the pictures people send you in direct messages.");
    ui.add_space(8.0);
    let mut filter = s["explicit_content_filter"].as_u64().unwrap_or(1);
    let before = filter;
    for (value, label) in [(2u64, "Filter all direct messages"), (1, "Filter direct messages from non-friends"), (0, "Do not filter direct messages")] {
        ui.radio_value(&mut filter, value, RichText::new(label).font(f(16.0)).color(pal.text));
        ui.add_space(4.0);
    }
    if filter != before {
        set_account(c, acts, "explicit_content_filter", json!(filter));
    }
    divider(ui);
    let mut dms = !s["default_guilds_restricted"].as_bool().unwrap_or(false);
    if toggle_row(ui, "Allow direct messages from server members", "Applies to servers you join from now on.", &mut dms) {
        set_account(c, acts, "default_guilds_restricted", json!(!dms));
    }
    ui.add_space(16.0);
    small_head(ui, "WHO CAN SEND YOU A FRIEND REQUEST");
    let (mut all, mut fof, mut guilds) = friend_sources(&s["friend_source_flags"]);
    let was = (all, fof, guilds);
    toggle_row(ui, "Everyone", "", &mut all);
    if all != was.0 {
        (fof, guilds) = (all, all);
    }
    toggle_row(ui, "Friends of Friends", "", &mut fof);
    toggle_row(ui, "Server Members", "", &mut guilds);
    if (all, fof, guilds) != was {
        let everyone = fof && guilds && (all || !was.0);
        let flags = if everyone { json!({ "all": true }) } else { json!({ "all": false, "mutual_friends": fof, "mutual_guilds": guilds }) };
        set_account(c, acts, "friend_source_flags", flags);
    }
    ui.add_space(12.0);
    note(ui, "Requesting or deleting your data, blocked accounts and the family centre are on discord.com.");
}

pub fn activity_privacy(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    title(ui, "Activity Privacy");
    fetch_once(c, "user-settings", "/users/@me/settings", acts);
    let Some(s) = c.more.fetched.get("user-settings").cloned() else {
        note(ui, "Loading…");
        return;
    };
    if let Some(e) = s["error"].as_str() {
        note(ui, &format!("Discord wouldn't hand over these settings ({e}). Change them on discord.com."));
        return;
    }
    let mut show = s["show_current_game"].as_bool().unwrap_or(true);
    if toggle_row(ui, "Share your detected activities with others", "Shows what you're playing or listening to as your status.", &mut show) {
        set_account(c, acts, "show_current_game", json!(show));
    }
    note(ui, "This is the account-wide switch that Discord's other apps follow. What Ferrocord itself shares is under Registered Games.");
}

pub fn accessibility(ui: &mut Ui, c: &mut Client) {
    let pal = p();
    title(ui, "Accessibility");
    let mut x = c.settings.extra.clone();
    small_head(ui, "STICKERS");
    note(ui, "When animated stickers move.");
    ui.add_space(8.0);
    for (value, label) in [(0u8, "Always animate"), (1, "Animate on interaction"), (2, "Never animate")] {
        ui.radio_value(&mut x.sticker_animation, value, RichText::new(label).font(f(16.0)).color(pal.text));
        ui.add_space(4.0);
    }
    divider(ui);
    small_head(ui, "CHAT FONT SCALING");
    let mut scale = c.settings.font_scale;
    ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(200.0);
    if ui.add(egui::Slider::new(&mut scale, 0.8..=1.5).step_by(0.05).custom_formatter(|v, _| format!("{:.0}px", v * 16.0))).changed() {
        c.settings.font_scale = scale;
        c.settings_dirty = true;
    }
    divider(ui);
    toggle_row(ui, "Show Send Message button", "Adds a button to the message box, for sending without the Enter key.", &mut x.send_button);
    if x != c.settings.extra {
        c.settings.extra = x;
        c.settings_dirty = true;
    }
}

/// The shortcuts the app answers to.
pub const KEYBINDS: &[(&str, &str)] = &[
    ("Send message", "Enter"),
    ("New line in a message", "Shift + Enter"),
    ("Close a window, menu or settings", "Esc"),
    ("Go back / forward", "Mouse side buttons"),
    ("Move through autocomplete suggestions", "↑ / ↓"),
    ("Pick the highlighted suggestion", "Tab or Enter"),
    ("Open a menu for what's under the pointer", "Right-click"),
];

pub fn keybinds(ui: &mut Ui, c: &mut Client) {
    use super::keys;
    let pal = p();
    title(ui, "Keybinds");
    note(ui, "Click a shortcut, then press the new keys. Esc cancels. These work while Ferrocord is the window in front; Push to Talk is set in Voice & Video.");
    ui.add_space(16.0);
    let rec_id = egui::Id::new("kb-rec");
    let mut recording = ui.data(|d| d.get_temp::<String>(rec_id));
    if let (Some(action), Some((mods, key))) = (recording.clone(), keys::pressed_combo(ui.ctx())) {
        if key != egui::Key::Escape {
            let new = crate::settings::Keybind { action, ctrl: mods.ctrl || mods.command, shift: mods.shift, alt: mods.alt, key: key.name().to_owned() };
            keys::set(&mut c.settings.extra.keybinds, new);
            c.settings_dirty = true;
        }
        recording = None;
        ui.data_mut(|d| d.remove::<String>(rec_id));
        // The keys just pressed shouldn't also do anything.
        ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
    }
    for (action, name) in keys::ACTIONS {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width() - 14.0, 44.0), Sense::hover());
        ui.painter().text(pos2(row.left(), row.center().y), Align2::LEFT_CENTER, *name, f(16.0), pal.text);
        let on = recording.as_deref() == Some(*action);
        let text = if on { "Press keys…".to_owned() } else { keys::of(&c.settings.extra.keybinds, action).map_or("None".to_owned(), |b| keys::label(&b)) };
        let kw = (text_width(ui.ctx(), &text, fm(14.0)) + 20.0).max(120.0);
        let k = Rect::from_min_size(pos2(row.right() - kw, row.center().y - 14.0), vec2(kw, 28.0));
        let resp = ui.interact(k, ui.id().with(("kb", *action)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter().rect(k, 6.0, if resp.hovered() { pal.hover } else { pal.input }, Stroke::new(1.0, if on { pal.accent } else { pal.border }), StrokeKind::Inside);
        ui.painter().text(k.center(), Align2::CENTER_CENTER, &text, fm(14.0), pal.header);
        if resp.clicked() {
            ui.data_mut(|d| d.insert_temp(rec_id, (*action).to_owned()));
        }
        hline(ui.painter(), row.left(), row.right(), row.bottom());
    }
    ui.add_space(12.0);
    if !c.settings.extra.keybinds.is_empty() && button(ui, "Reset to Defaults", pal.input, 0.0).clicked() {
        c.settings.extra.keybinds.clear();
        c.settings_dirty = true;
    }
    ui.add_space(24.0);
    small_head(ui, "FIXED SHORTCUTS");
    for (what, keys) in KEYBINDS {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width() - 14.0, 44.0), Sense::hover());
        ui.painter().text(pos2(row.left(), row.center().y), Align2::LEFT_CENTER, *what, f(16.0), pal.text);
        let kw = text_width(ui.ctx(), keys, fm(14.0)) + 20.0;
        let k = Rect::from_min_size(pos2(row.right() - kw, row.center().y - 14.0), vec2(kw, 28.0));
        ui.painter().rect(k, 6.0, pal.input, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        ui.painter().text(k.center(), Align2::CENTER_CENTER, *keys, fm(14.0), pal.header);
        hline(ui.painter(), row.left(), row.right(), row.bottom());
    }
}

pub fn games(ui: &mut Ui, c: &mut Client) {
    let pal = p();
    title(ui, "Registered Games");
    let mut x = c.settings.extra.clone();
    toggle_row(ui, "Share what you're playing", "While a game you've added below is running, your status shows \"Playing\" with its name.", &mut x.share_games);
    match &c.more.playing {
        Some(name) => note(ui, &format!("Now playing: {name}")),
        None => note(ui, "No registered game is running."),
    }
    ui.add_space(16.0);
    if button(ui, "Add a Game", pal.accent, 0.0).clicked() {
        if let Some(g) = rfd::FileDialog::new().set_title("Pick the game's program").add_filter("Programs", &["exe"]).pick_file().and_then(|p| crate::games::from_path(&p)) {
            x.games.retain(|o| !o.exe.eq_ignore_ascii_case(&g.exe));
            x.games.push(g);
        }
    }
    ui.add_space(6.0);
    note(ui, "Ferrocord doesn't recognise games by itself. It only looks at the names of running programs, every 15 seconds, and only for the ones you add here.");
    ui.add_space(16.0);
    let mut remove = None;
    for (i, g) in x.games.iter().enumerate() {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
        ui.painter().rect(row.shrink2(vec2(0.0, 3.0)), 8.0, pal.sidebar, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        text_fit(ui.painter(), pos2(row.left() + 16.0, row.center().y - 9.0), Align2::LEFT_CENTER, &g.name, fm(16.0), pal.header, row.width() - 140.0);
        text_fit(ui.painter(), pos2(row.left() + 16.0, row.center().y + 10.0), Align2::LEFT_CENTER, &g.exe, f(12.0), pal.secondary, row.width() - 140.0);
        let d = Rect::from_min_size(pos2(row.right() - 98.0, row.center().y - 14.0), vec2(82.0, 28.0));
        let del = ui.interact(d, ui.id().with(("game-del", i)), Sense::click());
        ui.painter().rect(d, 8.0, if del.hovered() { pal.red } else { Color32::TRANSPARENT }, Stroke::new(1.0, pal.red), StrokeKind::Inside);
        ui.painter().text(d.center(), Align2::CENTER_CENTER, "Remove", fm(14.0), pal.header);
        if del.clicked() {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        x.games.remove(i);
    }
    if x != c.settings.extra {
        c.settings.extra = x;
        c.settings_dirty = true;
        // Look again straight away.
        c.more.games_checked = None;
    }
}

pub fn streamer_mode(ui: &mut Ui, c: &mut Client) {
    title(ui, "Streamer Mode");
    let mut x = c.settings.extra.clone();
    toggle_row(ui, "Enable Streamer Mode", "For when other people can see your screen.", &mut x.streamer_mode);
    ui.add_enabled_ui(x.streamer_mode, |ui| {
        toggle_row(ui, "Hide Personal Information", "Hides your username and user ID in My Account.", &mut x.streamer_hide_personal);
        toggle_row(ui, "Hide Invite Links", "Hides the invite codes in Server Settings and the invite window.", &mut x.streamer_hide_invites);
        toggle_row(ui, "Disable Notifications", "No desktop notifications while Streamer Mode is on.", &mut x.streamer_no_notifications);
    });
    note(ui, "Streamer Mode is switched on by hand; it doesn't turn itself on when a recording app starts.");
    if x != c.settings.extra {
        c.settings.extra = x;
        c.settings_dirty = true;
    }
}

pub fn advanced(ui: &mut Ui, c: &mut Client) {
    title(ui, "Advanced");
    let mut x = c.settings.extra.clone();
    toggle_row(ui, "Developer Mode", "Adds Copy ID to the right-click menus of servers, channels, people, roles and messages.", &mut x.developer_mode);
    if x != c.settings.extra {
        c.settings.extra = x;
        c.settings_dirty = true;
    }
}

pub fn nitro(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Nitro & Billing");
    let kind = c.me.as_ref().map_or(0, |m| m.premium_type);
    let (plan, stream) = match kind {
        1 => ("Nitro Classic", "1080p at 60 frames a second"),
        2 => ("Nitro", "1080p at 60 frames a second"),
        3 => ("Nitro Basic", "720p at 30 frames a second"),
        _ => ("No subscription", "720p at 30 frames a second"),
    };
    for (k, v) in [("YOUR PLAN", plan), ("SCREEN SHARE QUALITY", stream)] {
        small_head(ui, k);
        ui.label(RichText::new(v).font(f(16.0)).color(pal.header));
        ui.add_space(16.0);
    }
    note(ui, "Ferrocord uses the stream quality your plan includes. Buying or changing a subscription, gifts, server boosts and payment methods are handled on discord.com; Ferrocord never handles payment details.");
    ui.add_space(12.0);
    if button(ui, "Open billing on discord.com", pal.accent, 0.0).clicked() {
        acts.push(Action::OpenUrl("https://discord.com/settings/subscriptions".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_request_sources_are_read() {
        assert_eq!(friend_sources(&json!({ "all": true })), (true, true, true));
        assert_eq!(friend_sources(&json!({ "all": false, "mutual_friends": true })), (false, true, false));
        assert_eq!(friend_sources(&json!(null)), (false, false, false));
    }

    #[test]
    fn services_get_their_proper_names() {
        assert_eq!(service_name("github"), "GitHub");
        assert_eq!(service_name("spotify"), "Spotify");
        assert_eq!(service_name(""), "");
    }
}

//! Full-screen User Settings, laid out like Discord's: a navigation column on the
//! left, the page in the middle and a close button on the right.

use super::client::{Action, Client, SettingsPage};
use super::icons::{self, Icon};
use super::widgets::*;
use crate::backend::Command;
use crate::plugins::{self, Status};
use crate::settings::{ReplaceRule, ReverseSearchEngine};
use crate::theme::{self, Theme, p};
use eframe::egui::{self, Align2, Color32, Id, Key, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};

const NAV_W: f32 = 218.0;
const CONTENT_W: f32 = 740.0;

pub fn show(ui: &mut Ui, rect: Rect, c: &mut Client, acts: &mut Vec<Action>) {
    let Some(page) = c.settings_open else { return };
    let pal = p();
    // Left half in sidebar colour, right half in chat colour, like Discord.
    let total = NAV_W + CONTENT_W + 120.0;
    let pad = ((rect.width() - total) / 2.0).max(0.0);
    let nav_right = rect.left() + pad + NAV_W;
    ui.painter().rect_filled(Rect::from_min_max(rect.min, pos2(nav_right, rect.bottom())), 0.0, pal.sidebar);
    ui.painter().rect_filled(Rect::from_min_max(pos2(nav_right, rect.top()), rect.max), 0.0, pal.chat);

    // Navigation
    let nav_rect = Rect::from_min_max(pos2(nav_right - NAV_W + 12.0, rect.top()), pos2(nav_right - 6.0, rect.bottom()));
    let mut nav = ui.new_child(egui::UiBuilder::new().max_rect(nav_rect).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt("settings-nav").show(&mut nav, |ui| {
        ui.set_width(nav_rect.width());
        ui.add_space(60.0);
        let mut nav_item = |ui: &mut Ui, label: &str, target: SettingsPage| {
            let (r, resp) = ui.allocate_exact_size(vec2(nav_rect.width(), 32.0), Sense::click());
            let sel = page == target;
            if sel || resp.hovered() {
                ui.painter().rect_filled(r, 4.0, if sel { pal.selected } else { pal.hover });
            }
            ui.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, label, fm(16.0), if sel || resp.hovered() { pal.header } else { pal.secondary });
            if resp.clicked() {
                acts.push(Action::OpenSettings(target));
            }
            ui.add_space(2.0);
        };
        let head = |ui: &mut Ui, t: &str| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(t).font(fh(12.0)).color(pal.muted));
            });
            ui.add_space(4.0);
        };
        head(ui, "USER SETTINGS");
        nav_item(ui, "My Account", SettingsPage::Account);
        nav_item(ui, "Profiles", SettingsPage::Profiles);
        nav_item(ui, "Authorized Apps", SettingsPage::AuthorizedApps);
        nav_item(ui, "Privacy & Safety", SettingsPage::Privacy);
        nav_item(ui, "Devices", SettingsPage::Devices);
        nav_item(ui, "Connections", SettingsPage::Connections);
        nav_item(ui, "Friend Invites", SettingsPage::FriendInvites);
        sep(ui, nav_rect.width());
        head(ui, "BILLING SETTINGS");
        nav_item(ui, "Nitro & Billing", SettingsPage::Nitro);
        sep(ui, nav_rect.width());
        head(ui, "APP SETTINGS");
        nav_item(ui, "Appearance", SettingsPage::Appearance);
        nav_item(ui, "Accessibility", SettingsPage::Accessibility);
        nav_item(ui, "Voice & Video", SettingsPage::Voice);
        nav_item(ui, "Chat", SettingsPage::Chat);
        nav_item(ui, "Notifications", SettingsPage::Notifications);
        nav_item(ui, "Keybinds", SettingsPage::Keybinds);
        nav_item(ui, "Activity Privacy", SettingsPage::ActivityPrivacy);
        nav_item(ui, "Registered Games", SettingsPage::Games);
        nav_item(ui, "Streamer Mode", SettingsPage::StreamerMode);
        nav_item(ui, "Advanced", SettingsPage::Advanced);
        sep(ui, nav_rect.width());
        head(ui, "FERROCORD");
        nav_item(ui, "Plugins", SettingsPage::Plugins);
        nav_item(ui, "About", SettingsPage::About);
        sep(ui, nav_rect.width());
        let (r, resp) = ui.allocate_exact_size(vec2(nav_rect.width(), 32.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, pal.hover);
        }
        ui.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, "Log Out", fm(16.0), pal.red);
        if resp.clicked() {
            acts.push(Action::SignOut);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(format!("Ferrocord {}", env!("CARGO_PKG_VERSION"))).font(f(12.0)).color(pal.muted));
        });
        ui.add_space(40.0);
    });

    // Close button
    let close_c = pos2((nav_right + 40.0 + CONTENT_W + 40.0).min(rect.right() - 40.0), rect.top() + 78.0);
    let cr = Rect::from_center_size(close_c, Vec2::splat(36.0));
    let close = ui.interact(cr, Id::new("settings-close"), Sense::click());
    let col = if close.hovered() { pal.header } else { pal.secondary };
    ui.painter().circle_stroke(cr.center(), 17.0, Stroke::new(2.0, col));
    icons::paint(ui.painter(), cr.shrink(10.0), Icon::Close, col);
    ui.painter().text(pos2(cr.center().x, cr.bottom() + 12.0), Align2::CENTER_CENTER, "ESC", fh(13.0), pal.secondary);
    if close.clicked() || (ui.input(|i| i.key_pressed(Key::Escape)) && c.modal.is_none() && c.theme_editor.is_none()) {
        c.settings_open = None;
        return;
    }

    // Page
    let content = Rect::from_min_max(pos2(nav_right + 40.0, rect.top()), pos2((nav_right + 40.0 + CONTENT_W).min(cr.left() - 20.0), rect.bottom()));
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt(("settings-page", page as u8)).show(&mut cui, |ui| {
        ui.set_width(content.width());
        ui.add_space(60.0);
        match page {
            SettingsPage::Account => account(ui, c, acts),
            SettingsPage::Devices => devices(ui, c, acts),
            SettingsPage::FriendInvites => friend_invites(ui, c, acts),
            SettingsPage::Appearance => appearance(ui, c),
            SettingsPage::Chat => chat(ui, c),
            SettingsPage::Notifications => notifications(ui, c),
            SettingsPage::Voice => voice(ui, c),
            SettingsPage::Plugins => plugins_page(ui, c, acts),
            SettingsPage::About => about(ui, c),
            SettingsPage::Profiles => super::settings_more::profiles(ui, c, acts),
            SettingsPage::AuthorizedApps => super::settings_more::authorized_apps(ui, c, acts),
            SettingsPage::Connections => super::settings_more::connections(ui, c, acts),
            SettingsPage::Nitro => super::settings_more::nitro(ui, c, acts),
            SettingsPage::Accessibility => super::settings_more::accessibility(ui, c),
            SettingsPage::Keybinds => super::settings_more::keybinds(ui, c),
            SettingsPage::Games => super::settings_more::games(ui, c),
            SettingsPage::StreamerMode => super::settings_more::streamer_mode(ui, c),
            SettingsPage::Advanced => super::settings_more::advanced(ui, c),
            SettingsPage::Privacy => super::settings_more::privacy(ui, c, acts),
            SettingsPage::ActivityPrivacy => super::settings_more::activity_privacy(ui, c, acts),
        }
        ui.add_space(80.0);
    });
}

fn sep(ui: &mut Ui, w: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 17.0), Sense::hover());
    ui.painter().line_segment([pos2(r.left() + 10.0, r.center().y), pos2(r.right() - 10.0, r.center().y)], Stroke::new(1.0, p().divider));
}

pub(super) fn title(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(fh(20.0)).color(p().header));
    ui.add_space(20.0);
}

pub(super) fn divider(ui: &mut Ui) {
    ui.add_space(16.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, p().divider);
    ui.add_space(16.0);
}

/// A labelled switch row with a description, like Discord's settings rows.
pub(super) fn toggle_row(ui: &mut Ui, label: &str, desc: &str, value: &mut bool) -> bool {
    let pal = p();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 56.0);
            ui.label(RichText::new(label).font(fm(16.0)).color(pal.header));
            if !desc.is_empty() {
                ui.label(RichText::new(desc).font(f(14.0)).color(pal.secondary));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = switch(ui, value).changed();
        });
    });
    divider(ui);
    changed
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

fn account(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "My Account");
    let Some(me) = c.me.clone() else {
        ui.label(RichText::new("Still connecting…").color(pal.muted));
        return;
    };
    egui::Frame::new().fill(pal.rail).corner_radius(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (banner, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.0), Sense::hover());
        ui.painter().rect_filled(banner, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, pal.accent);
        let ar = Rect::from_min_size(pos2(banner.left() + 16.0, banner.bottom() - 28.0), Vec2::splat(80.0));
        ui.painter().circle_filled(ar.center(), 46.0, pal.rail);
        let st = c.presence(&me.id).status;
        avatar(ui, ar, &me.avatar_url_sized(160, true), me.display_name(), Some((&st, false)), pal.rail, c.on("ColorSighted"));
        ui.painter().text(pos2(ar.right() + 16.0, banner.bottom() + 24.0), Align2::LEFT_CENTER, me.display_name(), fh(20.0), pal.header);
        ui.add_space(64.0);
        egui::Frame::new().fill(pal.sidebar).corner_radius(8).inner_margin(egui::Margin::same(16)).outer_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let row = |ui: &mut Ui, k: &str, v: &str| {
                ui.label(RichText::new(k).font(fh(12.0)).color(pal.secondary));
                ui.label(RichText::new(v).font(f(16.0)).color(pal.header));
                ui.add_space(14.0);
            };
            row(ui, "DISPLAY NAME", me.global_name.as_deref().unwrap_or(&me.username));
            let hide = c.settings.extra.streamer_mode && c.settings.extra.streamer_hide_personal;
            row(ui, "USERNAME", if hide { "Hidden by Streamer Mode" } else { &me.username });
            row(ui, "USER ID", if hide { "Hidden by Streamer Mode" } else { &me.id });
            ui.label(RichText::new("Change these on discord.com — Ferrocord doesn't edit your account.").font(f(13.0)).color(pal.muted));
        });
    });
    divider(ui);
    ui.label(RichText::new("Vencord").font(fh(16.0)).color(pal.header));
    ui.add_space(4.0);
    ui.label(RichText::new("Copy which plugins are switched on from your Vencord install (only plugins Ferrocord has built).").color(pal.secondary));
    ui.add_space(8.0);
    if button(ui, "Import Vencord plugin settings", pal.accent, 0.0).clicked() {
        let n = c.settings.import_vencord();
        c.settings_dirty = true;
        acts.push(Action::Toast(if n == 0 { "No Vencord settings found (or nothing to import).".into() } else { format!("Turned on {n} plugin(s) from Vencord.") }));
    }
    divider(ui);
    if button(ui, "Log Out", pal.red, 100.0).clicked() {
        acts.push(Action::SignOut);
    }
}

fn devices(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Devices");
    ui.label(RichText::new("Here are all the devices currently signed in with your Discord account. Sign out any you don't recognise.").color(pal.secondary));
    ui.add_space(16.0);
    match &c.sessions {
        None => {
            ui.label(RichText::new("Loading…").color(pal.muted));
        }
        Some(list) if list.is_empty() => {
            ui.label(RichText::new("No other devices.").color(pal.muted));
        }
        Some(list) => {
            for (hash, what, where_) in list.clone() {
                egui::Frame::new().fill(pal.sidebar).corner_radius(8).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 18.0, pal.input);
                        let ic = if what.to_lowercase().contains("ios") || what.to_lowercase().contains("android") { Icon::Phone } else { Icon::Monitor };
                        icons::paint(ui.painter(), r.shrink(9.0), ic, pal.header);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(what.to_uppercase()).font(fh(13.0)).color(pal.header));
                            ui.label(RichText::new(&where_).font(f(13.0)).color(pal.secondary));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if c.on("BetterSessions") {
                                if icon_button(ui, Icon::Copy, 32.0, "Copy session ID", false).clicked() {
                                    acts.push(Action::Copy(hash.clone(), "session ID"));
                                }
                            }
                            if icon_button(ui, Icon::Close, 32.0, "Log out this device", false).clicked() {
                                acts.push(Action::Cmd(Command::LogoutSession(hash.clone())));
                                acts.push(Action::Cmd(Command::FetchSessions));
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
        }
    }
    ui.add_space(8.0);
    if button(ui, "Refresh", pal.input, 90.0).clicked() {
        c.send(Command::FetchSessions);
    }
}

fn friend_invites(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Friend Invites");
    ui.label(RichText::new("Anyone who opens one of these links becomes your friend. Delete links you no longer want to work on discord.com.").color(pal.secondary));
    ui.add_space(16.0);
    if button(ui, "Create Friend Invite", pal.accent, 0.0).clicked() {
        c.send(Command::CreateFriendInvite);
    }
    ui.add_space(16.0);
    match &c.friend_invites {
        None => {
            ui.label(RichText::new("Loading…").color(pal.muted));
        }
        Some(list) if list.is_empty() => {
            ui.label(RichText::new("You have no active friend invites.").color(pal.muted));
        }
        Some(list) => {
            for (code, expires, uses) in list.clone() {
                let link = format!("https://discord.gg/{code}");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&link).font(egui::FontId::monospace(14.0)).color(pal.header));
                    ui.label(RichText::new(format!("used {uses}× · expires {}", if expires.is_empty() { "never".to_owned() } else { long_date(&expires) })).color(pal.muted));
                    if ui.link("Copy").clicked() {
                        acts.push(Action::Copy(link.clone(), "invite link"));
                    }
                });
            }
        }
    }
}

macro_rules! theme_fields {
    ($t:expr) => {
        [
            ("Server list & title bar", &mut $t.rail),
            ("Channel & member list", &mut $t.sidebar),
            ("Account panel", &mut $t.account),
            ("Chat background", &mut $t.chat),
            ("Message box", &mut $t.input),
            ("Hovered item", &mut $t.hover),
            ("Selected item", &mut $t.selected),
            ("Hovered message", &mut $t.message_hover),
            ("Menus & popouts", &mut $t.floating),
            ("Text", &mut $t.text),
            ("Headings", &mut $t.header),
            ("Secondary text", &mut $t.secondary),
            ("Muted text", &mut $t.muted),
            ("Channel names", &mut $t.channel),
            ("Accent", &mut $t.accent),
            ("Links", &mut $t.link),
            ("Dividers", &mut $t.divider),
            ("Code background", &mut $t.code_bg),
            ("Mentioned message", &mut $t.mention_row),
            ("Mention bar", &mut $t.mention_bar),
            ("Mention pill", &mut $t.mention_pill),
            ("Mention text", &mut $t.mention_text),
            ("Online", &mut $t.green),
            ("Idle", &mut $t.yellow),
            ("Do not disturb / danger", &mut $t.red),
            ("Offline", &mut $t.grey),
            ("Window (floating panels)", &mut $t.window),
            ("Panel outline (floating panels)", &mut $t.border),
        ]
    };
}

fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A small picture of the layout in a theme's colours.
fn theme_card(ui: &mut Ui, t: &Theme, selected: bool) -> egui::Response {
    let pal = p();
    let (r, resp) = ui.allocate_exact_size(vec2(160.0, 118.0), Sense::click());
    let prev = Rect::from_min_size(r.min, vec2(160.0, 90.0));
    let panels = t.panels;
    ui.painter().rect_filled(prev, 8.0, if panels { c32(t.window) } else { c32(t.chat) });
    let rail = Rect::from_min_size(prev.min, vec2(22.0, 90.0));
    if !panels {
        ui.painter().rect_filled(rail, egui::CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, c32(t.rail));
    }
    for i in 0..3 {
        ui.painter().circle_filled(pos2(rail.center().x, rail.top() + 14.0 + i as f32 * 18.0), 7.0, if i == 0 { c32(t.accent) } else { c32(t.sidebar) });
    }
    let side = if panels { Rect::from_min_size(pos2(rail.right(), prev.top() + 4.0), vec2(38.0, 66.0)) } else { Rect::from_min_size(pos2(rail.right(), prev.top()), vec2(40.0, 90.0)) };
    if panels {
        let chat = Rect::from_min_max(pos2(side.right() + 4.0, prev.top() + 4.0), prev.max - vec2(4.0, 4.0));
        ui.painter().rect_filled(chat, 4.0, c32(t.chat));
        ui.painter().rect_stroke(chat, 4.0, Stroke::new(1.0, c32(t.border)), egui::StrokeKind::Inside);
    }
    ui.painter().rect_filled(side, if panels { 4.0 } else { 0.0 }, c32(t.sidebar));
    for i in 0..4 {
        let y = side.top() + 12.0 + i as f32 * 12.0;
        let col = if i == 1 { c32(t.selected) } else { Color32::TRANSPARENT };
        let row = Rect::from_min_size(pos2(side.left() + 3.0, y - 4.0), vec2(34.0, 8.0));
        ui.painter().rect_filled(row, 2.0, col);
        ui.painter().rect_filled(Rect::from_min_size(pos2(side.left() + 6.0, y - 1.5), vec2(20.0, 3.0)), 1.0, c32(t.channel));
    }
    if panels {
        ui.painter().rect_stroke(side, 4.0, Stroke::new(1.0, c32(t.border)), egui::StrokeKind::Inside);
        let acct = Rect::from_min_max(pos2(prev.left() + 4.0, side.bottom() + 4.0), pos2(side.right(), prev.bottom() - 4.0));
        ui.painter().rect_filled(acct, 4.0, c32(t.account));
        ui.painter().rect_stroke(acct, 4.0, Stroke::new(1.0, c32(t.border)), egui::StrokeKind::Inside);
    } else {
        ui.painter().rect_filled(Rect::from_min_size(pos2(side.left(), side.bottom() - 14.0), vec2(40.0, 14.0)), 0.0, c32(t.account));
    }
    for i in 0..3 {
        let y = prev.top() + 16.0 + i as f32 * 20.0;
        ui.painter().circle_filled(pos2(side.right() + 12.0, y + 3.0), 5.0, c32(t.accent).gamma_multiply(0.8));
        ui.painter().rect_filled(Rect::from_min_size(pos2(side.right() + 22.0, y - 2.0), vec2(30.0, 3.0)), 1.0, c32(t.header));
        ui.painter().rect_filled(Rect::from_min_size(pos2(side.right() + 22.0, y + 4.0), vec2(60.0 - i as f32 * 12.0, 3.0)), 1.0, c32(t.text).gamma_multiply(0.7));
    }
    ui.painter().rect_filled(Rect::from_min_max(pos2(side.right() + 6.0, prev.bottom() - 16.0), pos2(prev.right() - 6.0, prev.bottom() - 6.0)), 3.0, c32(t.input));
    let stroke = if selected { Stroke::new(2.0, pal.accent) } else if resp.hovered() { Stroke::new(1.0, pal.secondary) } else { Stroke::new(1.0, pal.divider) };
    ui.painter().rect_stroke(prev, 8.0, stroke, egui::StrokeKind::Outside);
    ui.painter().text(pos2(r.left() + 2.0, prev.bottom() + 14.0), Align2::LEFT_CENTER, &t.name, fm(14.0), if selected { pal.header } else { pal.text });
    resp
}

fn appearance(ui: &mut Ui, c: &mut Client) {
    let pal = p();
    let ctx = ui.ctx().clone();
    title(ui, "Appearance");

    // Theme editor takes over the page while open.
    if let Some(mut ed) = c.theme_editor.take() {
        let mut keep = true;
        ui.label(RichText::new("THEME EDITOR").font(fh(12.0)).color(pal.secondary));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Name").color(pal.header));
            ui.add(egui::TextEdit::singleline(&mut ed.name).desired_width(220.0).margin(egui::Margin::same(6)));
            check(ui, &mut ed.light, "Light theme (dark text on light background)");
        });
        ui.add_space(8.0);
        let mut changed = false;
        ui.horizontal(|ui| {
            changed |= check(ui, &mut ed.panels, "Floating panels").changed();
            ui.add_space(16.0);
            changed |= check(ui, &mut ed.window_dots, "Round coloured window buttons").changed();
        });
        ui.add_space(12.0);
        egui::Grid::new("theme-grid").num_columns(4).spacing(vec2(16.0, 10.0)).show(ui, |ui| {
            for (i, (label, col)) in theme_fields!(ed).into_iter().enumerate() {
                changed |= ui.color_edit_button_srgb(col).changed();
                ui.label(RichText::new(label).color(pal.text));
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if changed {
            theme::apply(&ctx, &ed);
        }
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            let name_taken = Theme::presets().iter().any(|t| t.name == ed.name.trim());
            if name_taken {
                ui.label(RichText::new("Pick a name that isn't a built-in theme's.").color(pal.red));
            }
            if button(ui, "Save Theme", pal.accent, 110.0).clicked() && !name_taken && !ed.name.trim().is_empty() {
                ed.name = ed.name.trim().to_owned();
                c.settings.custom_themes.retain(|t| t.name != ed.name);
                c.settings.custom_themes.push(ed.clone());
                c.settings.theme = ed.name.clone();
                c.settings_dirty = true;
                theme::apply(&ctx, &ed);
                keep = false;
            }
            if button(ui, "Cancel", pal.input, 90.0).clicked() {
                theme::apply(&ctx, &c.settings.active_theme());
                keep = false;
            }
        });
        if keep {
            c.theme_editor = Some(ed);
        }
        return;
    }

    ui.label(RichText::new("THEME").font(fh(12.0)).color(pal.secondary));
    ui.add_space(8.0);
    let mut all = Theme::presets();
    let customs = c.settings.custom_themes.clone();
    all.extend(customs.iter().cloned());
    let mut pick: Option<Theme> = None;
    let mut edit: Option<Theme> = None;
    let mut delete: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(16.0, 16.0);
        for t in &all {
            let sel = c.settings.theme == t.name;
            let resp = theme_card(ui, t, sel);
            if resp.clicked() {
                pick = Some(t.clone());
            }
            let custom = customs.iter().any(|x| x.name == t.name);
            resp.context_menu(|ui| {
                if super::popups::menu_item(ui, "Edit a copy", Some(Icon::Pencil), false) {
                    let mut copy = t.clone();
                    if !custom {
                        copy.name = format!("{} (custom)", t.name);
                    }
                    edit = Some(copy);
                    ui.close();
                }
                if custom && super::popups::menu_item(ui, "Delete theme", Some(Icon::Trash), true) {
                    delete = Some(t.name.clone());
                    ui.close();
                }
            });
        }
    });
    if let Some(t) = pick {
        c.settings.theme = t.name.clone();
        c.settings_dirty = true;
        theme::apply(&ctx, &t);
    }
    if let Some(name) = delete {
        c.settings.custom_themes.retain(|t| t.name != name);
        if c.settings.theme == name {
            c.settings.theme = "Dark".into();
            theme::apply(&ctx, &c.settings.active_theme());
        }
        c.settings_dirty = true;
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if button(ui, "Customise current theme", pal.accent, 0.0).clicked() {
            let mut t = c.settings.active_theme();
            if !c.settings.custom_themes.iter().any(|x| x.name == t.name) {
                t.name = format!("{} (custom)", t.name);
            }
            edit = Some(t);
        }
        ui.label(RichText::new("Right-click a theme to edit a copy of it.").color(pal.muted));
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if button(ui, "Import BetterDiscord theme", pal.input, 0.0).clicked() {
            if let Some(path) = rfd::FileDialog::new().set_title("Pick a BetterDiscord theme").add_filter("Theme", &["css"]).pick_file() {
                let made = std::fs::read_to_string(&path).ok().and_then(|css| crate::theme::from_betterdiscord(&css, &c.settings.active_theme()));
                match made {
                    Some((t, n)) => {
                        c.settings.custom_themes.retain(|x| x.name != t.name);
                        c.settings.theme = t.name.clone();
                        c.toast(format!("Imported \"{}\" ({n} colours).", t.name), false);
                        c.settings.custom_themes.push(t);
                        c.settings_dirty = true;
                    }
                    None => c.toast("That file sets no colours Ferrocord can use. Themes that restyle Discord's web page can't be imported.", true),
                }
            }
        }
        ui.label(RichText::new("Takes the theme's colours; layout and image changes don't carry over.").color(pal.muted));
    });
    if let Some(t) = edit {
        c.theme_editor = Some(t);
    }

    divider(ui);
    ui.label(RichText::new("ZOOM LEVEL").font(fh(12.0)).color(pal.secondary));
    ui.add_space(6.0);
    let mut scale = c.settings.font_scale;
    let r = ui.add(egui::Slider::new(&mut scale, 0.75..=1.5).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
    if r.changed() {
        c.settings.font_scale = scale;
        c.settings_dirty = true;
    }
    if r.drag_stopped() || (r.changed() && !r.dragged()) {
        ctx.set_zoom_factor(scale);
    }
    divider(ui);
    let mut compact = c.settings.compact;
    if toggle_row(ui, "Compact message display", "Fit more messages on screen, IRC style.", &mut compact) {
        c.settings.compact = compact;
        c.settings_dirty = true;
    }
    if c.settings.compact {
        let mut av = c.settings.show_avatars_in_compact;
        if toggle_row(ui, "Show avatars in compact mode", "", &mut av) {
            c.settings.show_avatars_in_compact = av;
            c.settings_dirty = true;
        }
    }
}

fn chat(ui: &mut Ui, c: &mut Client) {
    let pal = p();
    title(ui, "Chat");
    ui.label(RichText::new("Most chat behaviour lives in plugins. Quick switches for the common ones:").color(pal.secondary));
    ui.add_space(16.0);
    for (name, label) in [
        ("MessageLogger", "Keep deleted and edited messages"),
        ("ShikiCodeblocks", "Syntax-highlight code blocks"),
        ("ClearURLs", "Remove tracking from links you send"),
        ("SendTimestamps", "Turn [12:30] into a timestamp everyone sees in their timezone"),
        ("BlurNSFW", "Blur media in age-restricted channels"),
        ("NoBlockedMessages", "Hide messages from blocked users completely"),
        ("ImageZoom", "Scroll to zoom in the image viewer"),
        ("ReplyTimestamp", "Show the time on replied-to messages"),
        ("TypingTweaks", "Show who is typing with their colours"),
    ] {
        let desc = plugins::find(name).map(|p_| p_.desc).unwrap_or("");
        let mut on = c.on(name);
        if toggle_row(ui, label, desc, &mut on) {
            c.settings.plugins.insert(name.to_owned(), on);
            c.settings_dirty = true;
        }
    }
}

fn notifications(ui: &mut Ui, c: &mut Client) {
    title(ui, "Notifications");
    let mut n = c.settings.notifications;
    if toggle_row(ui, "Enable desktop notifications", "Show a Windows notification for mentions and DMs while Ferrocord isn't focused.", &mut n) {
        c.settings.notifications = n;
        c.settings_dirty = true;
    }
    let mut d = c.settings.notify_all_dms;
    if toggle_row(ui, "Notify for every direct message", "When off, only mentions notify you.", &mut d) {
        c.settings.notify_all_dms = d;
        c.settings_dirty = true;
    }
    let mut one = c.on("OnePingPerDM");
    if toggle_row(ui, "One ping per DM", "Only notify for the first unread message in each DM.", &mut one) {
        c.settings.plugins.insert("OnePingPerDM".into(), one);
        c.settings_dirty = true;
    }
}

fn voice(ui: &mut Ui, c: &mut Client) {
    let pal = p();
    title(ui, "Voice & Video");
    if c.audio_devices.is_none() {
        c.audio_devices = Some(if c.demo { (vec![], vec![]) } else { crate::voice::devices() });
    }
    let (ins, outs) = c.audio_devices.clone().unwrap_or_default();
    let mut v = c.settings.voice.clone();
    let label = |ui: &mut Ui, t: &str| {
        ui.label(RichText::new(t).font(fh(12.0)).color(pal.secondary));
        ui.add_space(6.0);
    };
    let w = ((ui.available_width() - 20.0) / 2.0).max(200.0);
    ui.horizontal_top(|ui| {
        for (i, (head, list, cur)) in
            [("INPUT DEVICE", &ins, &mut v.input_device), ("OUTPUT DEVICE", &outs, &mut v.output_device)].into_iter().enumerate()
        {
            ui.vertical(|ui| {
                ui.set_width(w);
                label(ui, head);
                let shown = if cur.is_empty() { "Default".to_owned() } else { cur.clone() };
                egui::ComboBox::from_id_salt(("vdev", i)).width(w - 8.0).selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(cur, String::new(), "Default");
                    for d in list {
                        ui.selectable_value(cur, d.clone(), d);
                    }
                });
            });
            ui.add_space(20.0);
        }
    });
    ui.add_space(20.0);
    ui.horizontal_top(|ui| {
        for (head, val) in [("INPUT VOLUME", &mut v.input_volume), ("OUTPUT VOLUME", &mut v.output_volume)] {
            ui.vertical(|ui| {
                ui.set_width(w);
                label(ui, head);
                let mut pct = *val * 100.0;
                ui.spacing_mut().slider_width = w - 70.0;
                if ui.add(egui::Slider::new(&mut pct, 0.0..=200.0).suffix("%").integer()).changed() {
                    *val = pct / 100.0;
                }
            });
            ui.add_space(20.0);
        }
    });
    divider(ui);
    label(ui, "INPUT SENSITIVITY");
    ui.label(
        RichText::new("Your mic only sends when it's louder than this. Lower it if your words get cut off; raise it if background noise gets through.")
            .font(f(14.0))
            .color(pal.secondary),
    );
    ui.add_space(8.0);
    ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(200.0);
    ui.add(egui::Slider::new(&mut v.sensitivity_db, -80.0..=-10.0).suffix(" dB").integer());
    divider(ui);
    let mut m = v.self_mute;
    if toggle_row(ui, "Join muted", "Start every voice call with your mic muted.", &mut m) {
        v.self_mute = m;
    }
    label(ui, "CAMERA");
    if c.more.cameras.is_none() {
        c.more.cameras = Some(if c.demo { vec![] } else { crate::camera::names() });
    }
    let cams = c.more.cameras.clone().unwrap_or_default();
    let shown = if v.camera.is_empty() { "Default".to_owned() } else { v.camera.clone() };
    egui::ComboBox::from_id_salt("vcam").width(w - 8.0).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(&mut v.camera, String::new(), "Default");
        for d in &cams {
            ui.selectable_value(&mut v.camera, d.clone(), d);
        }
    });
    ui.add_space(16.0);
    toggle_row(ui, "Noise Suppression", "Removes steady background noise like fans and keyboard hum from your mic. Your voice is sent in mono while it is on.", &mut v.noise_suppression);
    toggle_row(ui, "Push to Talk", "Your mic only sends while you hold the key below. It works while Ferrocord is in the background too.", &mut v.ptt);
    if v.ptt {
        label(ui, "PUSH TO TALK KEY");
        let shown = crate::settings::PTT_KEYS.iter().find(|k| k.0 == v.ptt_key).map_or("Pick a key", |k| k.1);
        egui::ComboBox::from_id_salt("vptt").width(w - 8.0).selected_text(shown).show_ui(ui, |ui| {
            for (code, name) in crate::settings::PTT_KEYS {
                ui.selectable_value(&mut v.ptt_key, *code, *name);
            }
        });
        ui.add_space(16.0);
    }
    toggle_row(ui, "Video in calls", "Send and receive camera video. Takes effect the next time you join voice; turn it off if voice stops connecting.", &mut v.video);
    ui.label(
        RichText::new("Voice is end-to-end encrypted (DAVE), like Discord's own app. Echo cancellation isn't built yet — headphones help.")
            .font(f(13.0))
            .color(pal.muted),
    );
    if v != c.settings.voice {
        c.settings.voice = v;
        c.settings_dirty = true;
        if !c.demo {
            c.send(crate::backend::Command::VoicePrefs(c.settings.voice.clone()));
        }
    }
}

fn about(ui: &mut Ui, c: &mut Client) {
    let pal = p();
    title(ui, "About");
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
        icons::logo_tile(ui.painter(), r, 18.0, pal.accent, Color32::WHITE);
        ui.vertical(|ui| {
            ui.label(RichText::new(format!("Ferrocord {}", env!("CARGO_PKG_VERSION"))).font(fh(20.0)).color(pal.header));
            ui.label(RichText::new("A lightweight native Discord client written in Rust.").color(pal.secondary));
        });
    });
    divider(ui);
    updates_section(ui, c);
    let ready = plugins::ALL.iter().filter(|p_| p_.status == Status::Ready).count();
    let on = plugins::ALL.iter().filter(|p_| p_.status == Status::Ready && c.on(p_.name)).count();
    ui.label(RichText::new(format!("{ready} plugins built natively · {on} switched on")).color(pal.text));
    if c.on("StartupTimings") {
        ui.add_space(8.0);
        let t = c.ready_after.map(|d| format!("{} ms", d.as_millis())).unwrap_or_else(|| "still connecting".into());
        ui.label(RichText::new(format!("Startup: connected and ready after {t}")).color(pal.text));
    }
    divider(ui);
    ui.label(RichText::new("Ferrocord uses your Discord account through Discord's own servers. Third-party clients break Discord's Terms of Service, so use it at your own risk.").color(pal.muted));
    ui.add_space(8.0);
    ui.label(RichText::new("Emoji images: Twemoji (CC-BY 4.0), loaded from the jsDelivr CDN.").color(pal.muted));
}

fn updates_section(ui: &mut Ui, c: &mut Client) {
    use crate::update::State;
    let pal = p();
    ui.label(RichText::new("UPDATES").font(fh(12.0)).color(pal.secondary));
    ui.add_space(8.0);
    if !crate::update::enabled() {
        ui.label(RichText::new("This is a development build, so it doesn't update itself.").color(pal.muted));
        return;
    }
    if !crate::update::installed() {
        ui.label(
            RichText::new("This copy wasn't installed with the installer, so it can't update itself. Install Ferrocord from GitHub to get automatic updates.")
                .color(pal.muted),
        );
        ui.add_space(8.0);
        if ui.button("Open GitHub Releases").clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://github.com/{}/releases/latest", crate::update::REPO)));
        }
        return;
    }
    let (text, col) = match crate::update::state() {
        State::Idle => ("Hasn't checked yet.".to_string(), pal.muted),
        State::Checking => ("Checking for updates…".to_string(), pal.secondary),
        State::UpToDate => ("You're on the latest version.".to_string(), pal.green),
        State::Downloading(v) => (format!("Downloading Ferrocord {v}…"), pal.secondary),
        State::Ready { version, .. } => {
            (format!("Ferrocord {version} is ready. It installs when you restart or close Ferrocord."), pal.green)
        }
        State::Failed(e) => (e, pal.red),
    };
    ui.label(RichText::new(text).color(col));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let busy = matches!(crate::update::state(), State::Checking | State::Downloading(_));
        if let State::Ready { .. } = crate::update::state() {
            if ui.button("Restart to Update").clicked() && crate::update::install(true) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else if ui.add_enabled(!busy, egui::Button::new("Check for Updates")).clicked() {
            crate::update::check_now(ui.ctx());
        }
    });
    ui.add_space(12.0);
    let mut auto = c.settings.auto_update;
    if toggle_row(ui, "Update automatically", "Look for new versions on GitHub every few hours and download them in the background.", &mut auto) {
        c.settings.auto_update = auto;
        c.settings_dirty = true;
        if auto && !c.demo {
            crate::update::start_background(ui.ctx());
        }
    }
}

// ---------------------------------------------------------------------------
// Plugins
// ---------------------------------------------------------------------------

fn has_options(name: &str) -> bool {
    matches!(
        name,
        "MessageLogger" | "CustomRPC" | "CustomIdle" | "TextReplace" | "Translate" | "ReverseImageSearch" | "ShowMeYourName" | "MoreQuickReactions" | "MessageLatency" | "NewGuildSettings"
    )
}

fn plugins_page(ui: &mut Ui, c: &mut Client, acts: &mut Vec<Action>) {
    let pal = p();
    title(ui, "Plugins");
    let ready = plugins::ALL.iter().filter(|p_| p_.status == Status::Ready).count();
    ui.label(
        RichText::new(format!(
            "Every Vencord plugin is listed. {ready} are rebuilt natively for Ferrocord and can be switched on; the rest say why they aren't available."
        ))
        .color(pal.secondary),
    );
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut c.settings_search)
                .hint_text("Search for a plugin...")
                .desired_width(ui.available_width() - 300.0)
                .margin(egui::Margin::same(8))
                .background_color(pal.rail),
        );
        for (i, label) in ["All", "Enabled", "Disabled", "Unavailable"].iter().enumerate() {
            let sel = c.plugin_filter == i as u8;
            let w = text_width(ui.ctx(), label, fm(13.0)) + 18.0;
            let (r, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
            ui.painter().rect_filled(r, 4.0, if sel { pal.accent } else if resp.hovered() { pal.hover } else { pal.input });
            ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, fm(13.0), if sel { Color32::WHITE } else { pal.text });
            if resp.clicked() {
                c.plugin_filter = i as u8;
            }
        }
    });
    ui.add_space(16.0);
    let q = c.settings_search.trim().to_lowercase();
    let list: Vec<&plugins::Plugin> = plugins::ALL
        .iter()
        .filter(|p_| q.is_empty() || p_.name.to_lowercase().contains(&q) || p_.desc.to_lowercase().contains(&q))
        .filter(|p_| match c.plugin_filter {
            1 => p_.status == Status::Ready && c.on(p_.name),
            2 => p_.status == Status::Ready && !c.on(p_.name),
            3 => p_.status != Status::Ready,
            _ => true,
        })
        .collect();
    if list.is_empty() {
        ui.label(RichText::new("No plugins match.").color(pal.muted));
    }
    let open_id = Id::new("plugin-options-open");
    let mut open: Option<String> = ui.data(|d| d.get_temp(open_id)).flatten();
    let col_w = (ui.available_width() - 12.0) / 2.0;
    for pair in list.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for pl in pair {
                plugin_card(ui, c, pl, col_w, &mut open, acts);
            }
        });
        ui.add_space(12.0);
    }
    if let Some(name) = open.clone() {
        let mut keep = true;
        plugin_options_window(ui.ctx(), c, &name, &mut keep);
        if !keep {
            open = None;
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
}

fn plugin_card(ui: &mut Ui, c: &mut Client, pl: &plugins::Plugin, w: f32, open: &mut Option<String>, acts: &mut Vec<Action>) {
    let pal = p();
    let ready = pl.status == Status::Ready;
    egui::Frame::new()
        .fill(pal.sidebar)
        .corner_radius(8)
        .stroke(Stroke::new(1.0, pal.divider))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.set_height(84.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(pl.name).font(fh(15.0)).color(pal.header));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ready {
                            let mut on = c.on(pl.name);
                            if switch(ui, &mut on).changed() {
                                acts.push(Action::SetPlugin(pl.name.to_owned(), on));
                            }
                            if has_options(pl.name) && icon_button(ui, Icon::Gear, 28.0, "Options", false).clicked() {
                                *open = Some(pl.name.to_owned());
                            }
                        } else {
                            let (label, reason, col) = match pl.status {
                                Status::BuiltIn(r) => ("Built in", r, pal.green),
                                Status::Planned(r) => ("Not yet", r, pal.yellow),
                                Status::NotApplicable(r) => ("Not needed", r, pal.grey),
                                Status::WontDo(r) => ("Not included", r, pal.red),
                                Status::Ready => ("", "", pal.grey),
                            };
                            let tw = text_width(ui.ctx(), label, fm(11.0)) + 14.0;
                            let (r, resp) = ui.allocate_exact_size(vec2(tw, 20.0), Sense::hover());
                            ui.painter().rect_filled(r, 10.0, col.gamma_multiply(0.25));
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, label, fm(11.0), col);
                            resp.on_hover_text(reason);
                        }
                    });
                });
                ui.add_space(4.0);
                let desc = if ready {
                    pl.desc.to_owned()
                } else {
                    match pl.status {
                        Status::BuiltIn(r) | Status::Planned(r) | Status::NotApplicable(r) | Status::WontDo(r) => format!("{} — {}", pl.desc, r),
                        Status::Ready => pl.desc.to_owned(),
                    }
                };
                let mut job = egui::text::LayoutJob::simple(desc, f(13.0), pal.secondary, ui.available_width());
                job.wrap.max_rows = 3;
                job.wrap.overflow_character = Some('\u{2026}');
                ui.label(job);
            });
        });
}

fn plugin_options_window(ctx: &egui::Context, c: &mut Client, name: &str, keep: &mut bool) {
    let pal = p();
    let o = &mut c.settings.options;
    let before = o.clone();
    egui::Area::new(Id::new("plugin-options-backdrop")).order(egui::Order::Middle).fixed_pos(ctx.content_rect().min).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(ctx.content_rect().size(), Sense::click());
        ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(170));
        if resp.clicked() {
            *keep = false;
        }
    });
    egui::Area::new(Id::new("plugin-options")).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        egui::Frame::new().fill(pal.chat).corner_radius(8).inner_margin(egui::Margin::same(20)).show(ui, |ui| {
            ui.set_width(480.0);
            ui.label(RichText::new(name).font(fh(20.0)).color(pal.header));
            if let Some(pl) = plugins::find(name) {
                ui.label(RichText::new(pl.desc).color(pal.secondary));
            }
            ui.add_space(16.0);
            match name {
                "MessageLogger" => {
                    check(ui, &mut o.message_logger_ignore_bots, "Ignore messages from bots");
                    check(ui, &mut o.message_logger_ignore_self, "Ignore your own messages");
                }
                "CustomRPC" => {
                    let a = &mut o.custom_activity;
                    egui::ComboBox::from_label("Activity type")
                        .selected_text(match a.kind {
                            2 => "Listening to",
                            3 => "Watching",
                            5 => "Competing in",
                            _ => "Playing",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut a.kind, 0, "Playing");
                            ui.selectable_value(&mut a.kind, 2, "Listening to");
                            ui.selectable_value(&mut a.kind, 3, "Watching");
                            ui.selectable_value(&mut a.kind, 5, "Competing in");
                        });
                    for (label, field) in [("Name", &mut a.name), ("Details", &mut a.details), ("State", &mut a.state)] {
                        ui.label(RichText::new(label).color(pal.header));
                        ui.add(egui::TextEdit::singleline(field).desired_width(f32::INFINITY).margin(egui::Margin::same(6)));
                    }
                }
                "CustomIdle" => {
                    ui.add(egui::Slider::new(&mut o.custom_idle_minutes, 1..=120).text("minutes before going idle"));
                }
                "TextReplace" => {
                    let mut remove = None;
                    for (i, rule) in o.text_replace.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut rule.find).hint_text("Find").desired_width(160.0));
                            ui.label("→");
                            ui.add(egui::TextEdit::singleline(&mut rule.replace).hint_text("Replace").desired_width(160.0));
                            check(ui, &mut rule.regex, "Regex");
                            if ui.small_button("✕").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        o.text_replace.remove(i);
                    }
                    if ui.button("Add rule").clicked() {
                        o.text_replace.push(ReplaceRule::default());
                    }
                }
                "Translate" => {
                    use super::translate::{LANGS, lang_name};
                    for (label, value, auto) in [
                        ("Received messages, from", &mut o.translate_source, true),
                        ("Received messages, to", &mut o.translate_target, false),
                        ("Sent messages, from", &mut o.translate_sent_source, true),
                        ("Sent messages, to", &mut o.translate_sent_target, false),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            egui::ComboBox::from_id_salt(("tr-opt", label)).selected_text(lang_name(value).to_owned()).show_ui(ui, |ui| {
                                if auto {
                                    ui.selectable_value(value, "auto".to_owned(), "Detect language");
                                }
                                for (code, name) in LANGS {
                                    ui.selectable_value(value, (*code).to_owned(), *name);
                                }
                            });
                        });
                    }
                    ui.checkbox(&mut o.translate_auto, "Auto Translate: translate my messages before they are sent");
                    ui.label(RichText::new("Text goes to Google Translate when you click Translate on a message and, with Auto Translate on, every time you send one. The button in the message box opens these settings too.").color(pal.muted));
                }
                "ReverseImageSearch" => {
                    for (e, l) in [
                        (ReverseSearchEngine::GoogleLens, "Google Lens"),
                        (ReverseSearchEngine::Bing, "Bing"),
                        (ReverseSearchEngine::Yandex, "Yandex"),
                        (ReverseSearchEngine::TinEye, "TinEye"),
                    ] {
                        ui.radio_value(&mut o.reverse_search, e, format!("Preferred engine: {l}"));
                    }
                }
                "ShowMeYourName" => {
                    check(ui, &mut o.show_me_your_name_username_first, "Show the username first, nickname second");
                }
                "MoreQuickReactions" => {
                    ui.label("Quick reactions (emoji separated by spaces):");
                    let mut s = o.quick_reactions.join(" ");
                    if ui.add(egui::TextEdit::singleline(&mut s).desired_width(f32::INFINITY)).changed() {
                        o.quick_reactions = s.split_whitespace().map(str::to_owned).collect();
                    }
                }
                "MessageLatency" => {
                    ui.add(egui::Slider::new(&mut o.message_latency_seconds, 1..=30).text("seconds before showing the delay"));
                }
                "NewGuildSettings" => {
                    check(ui, &mut o.new_guild_mute, "Mute new servers");
                    check(ui, &mut o.new_guild_suppress_everyone, "Suppress @everyone and @here in new servers");
                }
                _ => {
                    ui.label(RichText::new("This plugin has no options.").color(pal.muted));
                }
            }
            ui.add_space(16.0);
            if button(ui, "Done", pal.accent, 80.0).clicked() {
                *keep = false;
            }
        });
    });
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        *keep = false;
    }
    if c.settings.options != before {
        c.settings_dirty = true;
        if name == "CustomRPC" || name == "CustomIdle" {
            c.send_presence();
        }
    }
}

//! The window: custom title bar, then the sign-in screen or the client layout.

pub mod chat;
pub mod client;
pub mod components;
pub mod icons;
pub mod imgload;
pub mod interact;
pub mod layout;
pub mod login;
pub mod markup;
pub mod members;
pub mod popups;
pub mod suggest;
pub mod voice_ui;
pub mod settings_ui;
pub mod widgets;

use crate::backend;
use crate::model::*;
use crate::settings::Settings;
use crate::theme::{self, p};
use client::{Action, Client};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Order, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use icons::Icon;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use widgets::*;

pub const TITLE_H: f32 = 32.0;

#[derive(Default, Clone)]
pub struct Options {
    pub demo: bool,
    pub screenshot: Option<PathBuf>,
    /// Demo starting view: chat (default), friends, settings, plugins, appearance, profile, login.
    pub view: Option<String>,
    /// Show this theme for this run only (handy with --screenshot).
    pub theme: Option<String>,
}

enum Screen {
    Login(login::LoginForm),
    Main(Box<Client>),
}

pub struct FerroApp {
    screen: Screen,
    opts: Options,
    dm_filter: String,
    oneko: popups::Oneko,
    /// Settings kept while signed out.
    settings: Option<Settings>,
    started: Instant,
    shot_requested: bool,
    shot_done: Arc<AtomicBool>,
    crash_notice: Option<String>,
}

impl FerroApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: Options) -> Self {
        let ctx = &cc.egui_ctx;
        install_fonts(ctx);
        egui_extras::install_image_loaders(ctx);
        imgload::HttpLoader::install(ctx);
        ctx.global_style_mut(|s| {
            s.spacing.item_spacing = vec2(8.0, 4.0);
            s.spacing.button_padding = vec2(12.0, 6.0);
            s.text_styles.insert(egui::TextStyle::Body, f(15.0));
            s.text_styles.insert(egui::TextStyle::Button, fm(14.0));
            s.text_styles.insert(egui::TextStyle::Small, f(12.0));
            s.text_styles.insert(egui::TextStyle::Heading, fh(20.0));
            s.interaction.tooltip_delay = 0.25;
        });
        let mut settings = if opts.demo { crate::demo::settings() } else { Settings::load() };
        let saved_theme = settings.theme.clone();
        if let Some(t) = &opts.theme {
            settings.theme = t.clone();
        }
        theme::apply(ctx, &settings.active_theme());
        // The override is for this run only; don't save it.
        settings.theme = saved_theme;
        if (settings.font_scale - 1.0).abs() > 0.01 {
            ctx.set_zoom_factor(settings.font_scale);
        }
        let crash_notice = take_crash_notice();
        if crate::update::enabled() && crate::update::installed() && !opts.demo && settings.auto_update {
            crate::update::start_background(ctx);
        }

        let screen = if opts.demo {
            if opts.view.as_deref() == Some("login") {
                Screen::Login(login::LoginForm::with_error(None))
            } else if opts.view.as_deref() == Some("login-mfa") {
                Screen::Login(login::LoginForm::demo_mfa())
            } else {
                Screen::Main(Box::new(crate::demo::client(ctx, settings.clone(), opts.view.as_deref())))
            }
        } else {
            let token = std::env::var("DISCORD_TOKEN").ok().or_else(backend::saved_token);
            match token {
                Some(t) => Screen::Main(Box::new(Client::new(t.clone(), backend::start(t, ctx.clone()), settings.clone(), false))),
                None => Screen::Login(login::LoginForm::with_error(None)),
            }
        };
        let settings = match screen {
            Screen::Main(_) => None,
            Screen::Login(_) => Some(settings),
        };
        FerroApp {
            screen,
            opts,
            dm_filter: String::new(),
            oneko: popups::Oneko::default(),
            settings,
            started: Instant::now(),
            shot_requested: false,
            shot_done: Arc::new(AtomicBool::new(false)),
            crash_notice,
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.opts.screenshot.clone() else { return };
        if self.shot_done.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // Wait for the first images to finish downloading (at most 20 s).
        let t = self.started.elapsed();
        let connecting = matches!(&self.screen, Screen::Main(c) if !c.ready);
        if t < Duration::from_secs(3) || ((ctx.has_pending_images() || connecting) && t < Duration::from_secs(30)) {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        if !self.shot_requested {
            self.shot_requested = true;
            let done = self.shot_done.clone();
            ctx.request_screenshot(move |img: Arc<egui::ColorImage>| {
                let [w, h] = img.size();
                let mut buf = Vec::with_capacity(w * h * 4);
                for px in img.pixels() {
                    buf.extend_from_slice(&px.to_srgba_unmultiplied());
                }
                if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                    let _ = rgba.save(&path);
                }
                done.store(true, Ordering::Relaxed);
            });
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn take_crash_notice() -> Option<String> {
    let path = crate::settings::config_dir().join("crash.txt");
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::rename(&path, crate::settings::config_dir().join("crash-last.txt"));
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("unknown error").to_owned();
    Some(format!("Ferrocord crashed last time: {}", truncate(&first, 140)))
}

impl eframe::App for FerroApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let full = ctx.content_rect();
        let mut acts: Vec<Action> = Vec::new();
        let mut signed_in: Option<(String, bool)> = None;
        let mut sign_out = false;

        if let Screen::Main(c) = &mut self.screen {
            c.pump_events(&ctx);
            c.tick(&ctx);
            if let Some(n) = self.crash_notice.take() {
                c.toast(n, true);
            }
        }

        egui::CentralPanel::no_frame().show(ui, |ui| {
            let pal = p();
            ui.painter().rect_filled(full, 0.0, pal.window);
            let body = Rect::from_min_max(pos2(full.left(), full.top() + TITLE_H), full.max);
            let title = match &self.screen {
                Screen::Login(_) => "Ferrocord".to_owned(),
                Screen::Main(c) => {
                    if c.settings_open.is_some() {
                        "User Settings".to_owned()
                    } else if let Some(g) = c.current_guild() {
                        g.name.clone()
                    } else if c.selected_channel.is_some() {
                        "Direct Messages".to_owned()
                    } else {
                        "Friends".to_owned()
                    }
                }
            };
            let client = match &self.screen {
                Screen::Main(c) => Some(&**c),
                Screen::Login(_) => None,
            };
            title_bar(ui, Rect::from_min_size(full.min, vec2(full.width(), TITLE_H)), &title, client, &mut acts);

            match &mut self.screen {
                Screen::Login(form) => {
                    if let Some(done) = form.show(ui, body) {
                        signed_in = Some(done);
                    }
                }
                Screen::Main(c) => {
                    if let Some(err) = c.fatal.clone() {
                        sign_out = true;
                        self.settings = Some(c.settings.clone());
                        self.crash_notice = None;
                        let _ = err;
                    } else if !c.ready {
                        loading_screen(ui, body, c);
                    } else {
                        main_layout(ui, body, c, &mut acts, &mut self.dm_filter);
                    }
                }
            }
            resize_edges(ui, full);
        });

        // Overlays
        if let Screen::Main(c) = &mut self.screen {
            if c.ready {
                popups::profile_popout(&ctx, c, &mut acts);
                popups::modals(&ctx, c, &mut acts);
                popups::emoji_picker(&ctx, c, &mut acts);
                toasts(&ctx, c);
                if c.on("oneko") {
                    self.oneko.show(&ctx);
                }
                let dropped = chat::dropped_files(&ctx);
                if !dropped.is_empty() && c.selected_channel.is_some() {
                    acts.push(Action::AddFiles(dropped));
                }
            }
            for a in acts.drain(..) {
                if matches!(a, Action::SignOut) {
                    sign_out = true;
                } else {
                    c.apply_action(a, &ctx);
                }
            }
        }

        // Screen changes
        if let Some((token, remember)) = signed_in {
            if self.opts.demo {
                // Demo mode never signs in for real.
            } else {
                if remember {
                    backend::save_token(&token);
                }
                let settings = self.settings.take().unwrap_or_else(Settings::load);
                self.screen = Screen::Main(Box::new(Client::new(token.clone(), backend::start(token, ctx.clone()), settings, false)));
            }
        }
        if sign_out {
            if let Screen::Main(c) = &self.screen {
                let fatal = c.fatal.clone();
                if !c.demo {
                    backend::forget_token();
                    if fatal.is_none() {
                        let token = c.token.clone();
                        let _ = backend::run_blocking(ctx.clone(), async move {
                            let _ = backend::logout(token).await;
                        });
                    }
                    if c.settings_dirty {
                        c.settings.save();
                    }
                }
                self.settings = Some(c.settings.clone());
                self.screen = Screen::Login(login::LoginForm::with_error(fatal));
            }
        }
        self.screenshot(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // A downloaded update installs quietly once we've closed.
        if !self.opts.demo {
            crate::update::install(false);
        }
        if let Screen::Main(c) = &self.screen {
            if !c.demo {
                let mut s = c.settings.clone();
                s.open_folders = c.open_folders.iter().cloned().collect();
                s.collapsed_categories = c.collapsed.iter().cloned().collect();
                s.save();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Title bar and window edges
// ---------------------------------------------------------------------------

fn title_bar(ui: &mut Ui, rect: Rect, title: &str, c: Option<&Client>, acts: &mut Vec<Action>) {
    let pal = p();
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    // Drag area
    let drag = ui.interact(rect, Id::new("titlebar"), Sense::click_and_drag());
    if drag.double_clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    } else if drag.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    // Title in the middle with a small icon
    let tw = text_width(&ctx, title, fm(14.0));
    let cx = rect.center().x;
    let icon_r = Rect::from_center_size(pos2(cx - tw / 2.0 - 12.0, rect.center().y), Vec2::splat(16.0));
    icons::logo_tile(ui.painter(), icon_r, 5.0, pal.accent, Color32::WHITE);
    ui.painter().text(pos2(cx + 2.0, rect.center().y), Align2::CENTER_CENTER, title, fm(14.0), pal.header);

    // Window buttons
    let mut x = rect.right();
    if pal.window_dots {
        x -= 6.0;
    }
    let controls: [(Icon, u8); 3] = [(Icon::Close, 2), (if maximized { Icon::Restore } else { Icon::Maximize }, 1), (Icon::Minimize, 0)];
    for (icon, kind) in controls {
        let w = if pal.window_dots { 24.0 } else { 46.0 };
        let r = Rect::from_min_max(pos2(x - w, rect.top()), pos2(x, rect.bottom()));
        x -= w;
        let resp = ui.interact(r, Id::new(("winbtn", kind)), Sense::click());
        if pal.window_dots {
            // Round coloured buttons; the symbol shows on hover.
            let dot = [Color32::from_rgb(64, 200, 120), Color32::from_rgb(245, 190, 70), Color32::from_rgb(240, 90, 90)][kind as usize];
            let center = r.center();
            ui.painter().circle_filled(center, 6.5, if resp.hovered() { dot } else { dot.gamma_multiply(0.85) });
            if resp.hovered() {
                icons::paint(ui.painter(), Rect::from_center_size(center, Vec2::splat(8.0)), icon, Color32::from_black_alpha(170));
            }
        } else {
            if resp.hovered() {
                ui.painter().rect_filled(r, 0.0, if kind == 2 { Color32::from_rgb(232, 17, 35) } else { pal.hover });
            }
            let col = if resp.hovered() && kind == 2 { Color32::WHITE } else { pal.secondary };
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(if kind == 2 { 14.0 } else { 12.0 })), icon, col);
        }
        if resp.clicked() {
            match kind {
                0 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }
    // Update ready: green arrow, like Discord's. Click to restart into the new version.
    if let crate::update::State::Ready { version, .. } = crate::update::state() {
        x -= 8.0;
        let r = Rect::from_center_size(pos2(x - 14.0, rect.center().y), Vec2::splat(26.0));
        x -= 30.0;
        let resp = ui.interact(r, Id::new("tb-update"), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, pal.hover);
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(18.0)), Icon::Download, pal.green);
        let resp = resp.on_hover_text(format!("Ferrocord {version} is ready. Click to restart and update."));
        if resp.clicked() && crate::update::install(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    // Inbox / help / toolbox (signed in only)
    if let Some(c) = c {
        x -= 8.0;
        let mut small = |icon: Icon, tip: &str, id: &str| -> egui::Response {
            let r = Rect::from_center_size(pos2(x - 14.0, rect.center().y), Vec2::splat(26.0));
            x -= 30.0;
            let resp = ui.interact(r, Id::new(("tb", id)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, 4.0, pal.hover);
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(18.0)), icon, if resp.hovered() { pal.header } else { pal.secondary });
            resp.on_hover_text(tip)
        };
        if small(Icon::Help, "Help", "help").clicked() {
            acts.push(Action::OpenUrl("https://support.discord.com".into()));
        }
        let inbox = small(Icon::Inbox, "Inbox", "inbox");
        if inbox.clicked() {
            acts.push(Action::Toast("The mentions inbox isn't built yet.".into()));
        }
        if c.on("VencordToolbox") {
            let tb = small(Icon::Toolbox, "Toolbox", "toolbox");
            egui::Popup::menu(&tb).show(|ui| popups::toolbox_menu(ui, c, acts));
        }
    }
}

fn resize_edges(ui: &mut Ui, full: Rect) {
    use egui::viewport::ResizeDirection as D;
    let ctx = ui.ctx().clone();
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let e = 5.0;
    let edges = [
        (Rect::from_min_max(full.min, pos2(full.left() + e, full.bottom())), D::West, CursorIcon::ResizeHorizontal),
        (Rect::from_min_max(pos2(full.right() - e, full.top()), full.max), D::East, CursorIcon::ResizeHorizontal),
        (Rect::from_min_max(full.min, pos2(full.right(), full.top() + 3.0)), D::North, CursorIcon::ResizeVertical),
        (Rect::from_min_max(pos2(full.left(), full.bottom() - e), full.max), D::South, CursorIcon::ResizeVertical),
        (Rect::from_min_size(pos2(full.right() - 10.0, full.bottom() - 10.0), Vec2::splat(10.0)), D::SouthEast, CursorIcon::ResizeNwSe),
        (Rect::from_min_size(pos2(full.left(), full.bottom() - 10.0), Vec2::splat(10.0)), D::SouthWest, CursorIcon::ResizeNeSw),
    ];
    for (i, (r, dir, cursor)) in edges.into_iter().enumerate() {
        let resp = ui.interact(r, Id::new(("edge", i)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(cursor);
        }
        if resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }
}

// ---------------------------------------------------------------------------
// Signed-in layout
// ---------------------------------------------------------------------------

fn main_layout(ui: &mut Ui, body: Rect, c: &mut Client, acts: &mut Vec<Action>, dm_filter: &mut String) {
    let pal = p();
    if c.settings_open.is_some() {
        settings_ui::show(ui, body, c, acts);
        return;
    }
    let panel = Rect::from_min_max(pos2(body.left() + 8.0, body.bottom() - 8.0 - layout::panel_h(c)), pos2(body.left() + layout::RAIL_W + layout::SIDEBAR_W - 8.0, body.bottom() - 8.0));
    let channel = c.selected_channel.as_deref().and_then(|id| c.find_channel(id)).cloned();

    if pal.panels {
        // Floating cards: server list and channel list stop above the
        // account panel; chat is its own card with a gap all round.
        let top_of_panel = panel.top() - GAP;
        let rail_r = Rect::from_min_max(body.min, pos2(body.left() + layout::RAIL_W, top_of_panel));
        let side_r = Rect::from_min_max(pos2(rail_r.right(), body.top()), pos2(panel.right(), top_of_panel));
        let main_r = Rect::from_min_max(pos2(side_r.right() + GAP, body.top()), pos2(body.right() - GAP, body.bottom() - GAP));
        layout::rail(ui, rail_r, c, acts);
        layout::sidebar(ui, side_r, c, acts, dm_filter);
        card_finish(ui.painter(), side_r);
        match channel {
            Some(ch) => chat_area(ui, main_r, c, &ch, acts),
            None => {
                ui.painter().rect_filled(main_r, 0.0, pal.chat);
                if c.selected_guild.is_none() {
                    members::friends(ui, main_r, c, acts);
                } else {
                    empty_guild(ui, main_r);
                }
                card_finish(ui.painter(), main_r);
            }
        }
        layout::account_panel(ui, panel, c, acts);
        return;
    }

    let rail_r = Rect::from_min_max(body.min, pos2(body.left() + layout::RAIL_W, body.bottom()));
    let side_r = Rect::from_min_max(pos2(rail_r.right(), body.top()), pos2(rail_r.right() + layout::SIDEBAR_W, body.bottom()));
    let main_r = Rect::from_min_max(pos2(side_r.right(), body.top()), body.max);
    layout::rail(ui, rail_r, c, acts);
    layout::sidebar(ui, side_r, c, acts, dm_filter);
    ui.painter().rect_filled(main_r, 0.0, pal.chat);
    // Thin border between the sidebar and chat, like Discord's.
    ui.painter().line_segment([side_r.right_top(), side_r.right_bottom()], Stroke::new(1.0, pal.divider.gamma_multiply(0.5)));

    match channel {
        None if c.selected_guild.is_none() => members::friends(ui, main_r, c, acts),
        None => empty_guild(ui, main_r),
        Some(ch) => chat_area(ui, main_r, c, &ch, acts),
    }
    layout::account_panel(ui, panel, c, acts);
}

fn empty_guild(ui: &mut Ui, rect: Rect) {
    let pal = p();
    ui.painter().text(rect.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, "No text channels", fh(20.0), pal.header);
    ui.painter().text(
        rect.center() + vec2(0.0, 18.0),
        Align2::CENTER_CENTER,
        "You find yourself in a strange place. You don't have access to any text channels.",
        f(14.0),
        pal.secondary,
    );
}

fn chat_area(ui: &mut Ui, rect: Rect, c: &mut Client, ch: &Channel, acts: &mut Vec<Action>) {
    let pal = p();
    // Right-hand panel: member list, or the other person's profile in a DM.
    let dm_user = if ch.kind == CH_DM { ch.recipients.first().cloned() } else { None };
    let side_w = if !c.show_members || rect.width() <= 760.0 {
        0.0
    } else if dm_user.is_some() {
        members::PROFILE_W
    } else if ch.kind != CH_DM {
        members::MEMBERS_W
    } else {
        0.0
    };
    // With floating panels the side panel is its own full-height card;
    // otherwise it sits under a header that spans the whole width.
    let (card, side_r) = if pal.panels && side_w > 0.0 {
        let side = Rect::from_min_max(pos2(rect.right() - side_w, rect.top()), rect.max);
        (Rect::from_min_max(rect.min, pos2(side.left() - GAP, rect.bottom())), Some(side))
    } else {
        (rect, None)
    };
    if pal.panels {
        ui.painter().rect_filled(card, 0.0, pal.chat);
    }
    let header_r = Rect::from_min_size(card.min, vec2(card.width(), chat::HEADER_H));
    chat::header(ui, header_r, c, ch, acts);
    let below = Rect::from_min_max(pos2(card.left(), header_r.bottom()), card.max);
    let mut chat_r = below;
    let side_r = side_r.or_else(|| (side_w > 0.0).then(|| Rect::from_min_max(pos2(below.right() - side_w, below.top()), below.max)));
    if let Some(r) = side_r {
        if let Some(u) = &dm_user {
            members::dm_profile(ui, r, c, u, acts);
        } else {
            members::member_list(ui, r, c, ch, acts);
        }
        if pal.panels {
            card_finish(ui.painter(), r);
        } else {
            chat_r.max.x = r.left();
        }
    }

    // Composer first, anchored to the bottom using last frame's height.
    let h_id = Id::new(("composer-h", &ch.id));
    let prev_h: f32 = ui.data(|d| d.get_temp(h_id)).unwrap_or(76.0);
    let comp_r = Rect::from_min_max(pos2(chat_r.left(), chat_r.bottom() - prev_h), chat_r.max);
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(comp_r.min, pos2(comp_r.right(), comp_r.top() + 600.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    cui.set_clip_rect(chat_r);
    chat::composer(&mut cui, c, ch, acts);
    let used = cui.min_rect().height();
    if (used - prev_h).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(h_id, used));
        ui.ctx().request_discard("composer height changed");
    }
    let msg_r = Rect::from_min_max(chat_r.min, pos2(chat_r.right(), chat_r.bottom() - used));
    let mut mui = ui.new_child(egui::UiBuilder::new().max_rect(msg_r).layout(egui::Layout::top_down(egui::Align::Min)));
    mui.set_clip_rect(msg_r);
    chat::messages(&mut mui, c, ch, acts);
    if pal.panels {
        card_finish(ui.painter(), card);
    }
}

// ---------------------------------------------------------------------------
// Loading screen and toasts
// ---------------------------------------------------------------------------

const QUOTES: &[&str] = &[
    "Polishing the rust off your messages…",
    "Borrow-checking your friends list…",
    "Teaching the cat to fetch channels…",
    "Fewer megabytes, same memes.",
    "Compiling a warm welcome…",
    "Zero-cost abstractions, zero-cost hellos.",
    "Untangling the server list…",
    "Fetching iron-clad pings…",
];

fn loading_screen(ui: &mut Ui, rect: Rect, c: &Client) {
    let pal = p();
    ui.painter().rect_filled(rect, 0.0, pal.rail);
    let t = ui.input(|i| i.time) as f32;
    let s = 64.0 + (t * 3.0).sin() * 6.0;
    let r = Rect::from_center_size(rect.center() - vec2(0.0, 40.0), Vec2::splat(s));
    icons::logo_tile(ui.painter(), r, s * 0.3, pal.accent, Color32::WHITE);
    let quote = if c.on("LoadingQuotes") {
        QUOTES[(c.start_time.elapsed().as_secs() as usize / 4 + c.token.len()) % QUOTES.len()]
    } else {
        "Did you know"
    };
    ui.painter().text(rect.center() + vec2(0.0, 30.0), Align2::CENTER_CENTER, if c.on("LoadingQuotes") { "DID YOU KNOW" } else { "" }, fh(12.0), pal.secondary);
    ui.painter().text(rect.center() + vec2(0.0, 52.0), Align2::CENTER_CENTER, if c.on("LoadingQuotes") { quote } else { "" }, f(16.0), pal.header);
    ui.painter().text(rect.center() + vec2(0.0, 84.0), Align2::CENTER_CENTER, &c.status, f(13.0), pal.muted);
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

fn toasts(ctx: &egui::Context, c: &Client) {
    if c.toasts.is_empty() {
        return;
    }
    let pal = p();
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("toasts")));
    let mut y = screen.bottom() - 110.0;
    for t in c.toasts.iter().rev().take(4) {
        let w = (text_width(ctx, &t.text, fm(14.0)) + 32.0).min(screen.width() - 80.0);
        let r = Rect::from_center_size(pos2(screen.center().x + 156.0, y), vec2(w, 38.0));
        painter.rect_filled(r.translate(vec2(0.0, 2.0)), 6.0, Color32::from_black_alpha(70));
        painter.rect_filled(r, 6.0, if t.error { pal.red } else { pal.floating });
        text_fit(&painter, r.center(), Align2::CENTER_CENTER, &t.text, fm(14.0), if t.error { Color32::WHITE } else { pal.header }, w - 24.0);
        y -= 46.0;
    }
}

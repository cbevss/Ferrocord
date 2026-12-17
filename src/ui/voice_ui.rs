//! Voice: client-side state, the participant list under voice channels and
//! the "Voice Connected" panel above the account panel.

use super::client::{Action, Client};
use super::icons::{self, Icon};
use super::widgets::*;
use crate::backend::Command;
use crate::model::*;
use crate::theme::p;
use crate::voice::{VoiceEvent, VoiceStatus};
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use std::time::Instant;

/// Height of the voice section stacked on the account panel.
pub const VOICE_H: f32 = 64.0;

pub struct VoiceConn {
    pub guild_id: Option<String>,
    pub channel_id: String,
    pub status: VoiceStatus,
    pub since: Instant,
    pub stream: StreamUi,
}

/// Our Go Live stream, as the UI sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum StreamUi {
    #[default]
    Off,
    Starting,
    Live,
}

impl Client {
    pub fn join_voice(&mut self, channel_id: &str) {
        let Some(ch) = self.find_channel(channel_id).cloned() else { return };
        if self.voice.as_ref().is_some_and(|v| v.channel_id == ch.id) {
            return;
        }
        let v = &self.settings.voice;
        let (mute, deaf) = (v.self_mute, v.self_deaf);
        self.voice = Some(VoiceConn {
            guild_id: ch.guild_id.clone(),
            channel_id: ch.id.clone(),
            status: VoiceStatus::Connecting,
            since: Instant::now(),
            stream: StreamUi::Off,
        });
        if self.demo {
            // No network in the demo: pretend it connected and show ourselves.
            if let Some(v) = &mut self.voice {
                v.status = VoiceStatus::Connected;
            }
            let me = self.me.clone().unwrap_or_default();
            self.voice_states.insert(
                me.id.clone(),
                VoiceState {
                    guild_id: ch.guild_id.clone(),
                    channel_id: Some(ch.id.clone()),
                    user_id: me.id.clone(),
                    user: Some(me),
                    self_mute: mute,
                    self_deaf: deaf,
                    ..Default::default()
                },
            );
            return;
        }
        self.send(Command::JoinVoice {
            guild_id: ch.guild_id.clone(),
            channel_id: ch.id.clone(),
            mute,
            deaf,
            prefs: self.settings.voice.clone(),
        });
    }

    /// Start or stop sharing the screen into the current voice channel.
    pub fn toggle_stream(&mut self) {
        let me = self.me_id().to_owned();
        let demo = self.demo;
        let Some(v) = &mut self.voice else { return };
        if v.stream != StreamUi::Off {
            v.stream = StreamUi::Off;
            if demo {
                if let Some(vs) = self.voice_states.get_mut(&me) {
                    vs.self_stream = false;
                }
            } else {
                self.send(Command::StopStream);
            }
            return;
        }
        if !matches!(v.status, VoiceStatus::Connected) {
            self.toast("Wait until voice is connected to share your screen.", true);
            return;
        }
        if demo {
            v.stream = StreamUi::Live;
            if let Some(vs) = self.voice_states.get_mut(&me) {
                vs.self_stream = true;
            }
            return;
        }
        v.stream = StreamUi::Starting;
        let (guild_id, channel_id) = (v.guild_id.clone(), v.channel_id.clone());
        self.send(Command::StartStream { guild_id, channel_id });
        let q = crate::video::my_quality();
        self.toast(format!("Sharing your screen at {}p {}fps.", q.h, q.fps), false);
    }

    pub fn leave_voice(&mut self) {
        let Some(v) = self.voice.take() else { return };
        self.more.watching = None;
        self.more.camera = false;
        self.speaking.clear();
        if self.demo {
            let me = self.me_id().to_owned();
            self.voice_states.remove(&me);
            return;
        }
        self.send(Command::LeaveVoice { guild_id: v.guild_id });
    }

    pub fn set_voice_self(&mut self, mute: bool, deaf: bool) {
        self.settings.voice.self_mute = mute;
        self.settings.voice.self_deaf = deaf;
        self.settings_dirty = true;
        let me = self.me_id().to_owned();
        if let Some(vs) = self.voice_states.get_mut(&me) {
            vs.self_mute = mute;
            vs.self_deaf = deaf;
        }
        if let Some(v) = &self.voice {
            if !self.demo {
                self.send(Command::VoiceSelf { guild_id: v.guild_id.clone(), channel_id: v.channel_id.clone(), mute, deaf });
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        let v = &self.settings.voice;
        if v.self_deaf {
            // Unmuting while deafened undeafens too, like Discord.
            self.set_voice_self(false, false);
        } else {
            self.set_voice_self(!v.self_mute, false);
        }
    }

    /// Deafening also mutes; undeafening restores the mute you had before.
    pub fn toggle_deaf(&mut self) {
        let v = self.settings.voice.clone();
        if v.self_deaf {
            self.set_voice_self(self.mute_before_deaf, false);
        } else {
            self.mute_before_deaf = v.self_mute;
            self.set_voice_self(true, true);
        }
    }

    pub fn on_voice_state(&mut self, vs: VoiceState) {
        if let Some(u) = &vs.user {
            self.users.entry(u.id.clone()).or_insert_with(|| u.clone());
        }
        if vs.channel_id.is_none() {
            self.voice_states.remove(&vs.user_id);
            self.speaking.remove(&vs.user_id);
            return;
        }
        // Keep the member info we already had if this update lacks it.
        let mut vs = vs;
        if let Some(old) = self.voice_states.get(&vs.user_id) {
            if vs.user.is_none() {
                vs.user = old.user.clone();
            }
            if vs.nick.is_none() {
                vs.nick = old.nick.clone();
            }
        }
        if vs.user_id == self.me_id() {
            if let Some(v) = &mut self.voice {
                // Moved to another channel by a moderator.
                if let Some(ch) = &vs.channel_id {
                    v.channel_id = ch.clone();
                }
            }
        }
        self.voice_states.insert(vs.user_id.clone(), vs);
    }

    pub fn on_voice_event(&mut self, e: VoiceEvent) {
        match e {
            VoiceEvent::Status(s) => {
                match &s {
                    VoiceStatus::Failed(msg) => self.toast(msg.clone(), true),
                    VoiceStatus::Disconnected => {
                        self.more.watching = None;
                        self.more.camera = false;
                        self.voice = None;
                        self.speaking.clear();
                        return;
                    }
                    _ => {}
                }
                if let Some(v) = &mut self.voice {
                    v.status = s;
                }
            }
            VoiceEvent::Speaking { user_id, speaking } => {
                if speaking {
                    self.speaking.insert(user_id);
                } else {
                    self.speaking.remove(&user_id);
                }
            }
            VoiceEvent::Notice(msg) => self.toast(msg, true),
            VoiceEvent::Streaming(on) => {
                if let Some(v) = &mut self.voice {
                    v.stream = if on { StreamUi::Live } else { StreamUi::Off };
                }
            }
            VoiceEvent::Camera(on) => {
                self.more.camera = on;
                let me = self.me_id().to_owned();
                if let Some(vs) = self.voice_states.get_mut(&me) {
                    vs.self_video = on;
                }
            }
            VoiceEvent::Picture => {}
            VoiceEvent::WatchEnded => self.more.watching = None,
        }
    }

    /// People in a voice channel, sorted by name.
    pub fn voice_members(&self, channel_id: &str) -> Vec<&VoiceState> {
        let mut v: Vec<&VoiceState> =
            self.voice_states.values().filter(|s| s.channel_id.as_deref() == Some(channel_id)).collect();
        v.sort_by_key(|s| self.voice_name(s).to_lowercase());
        v
    }

    pub fn voice_name(&self, s: &VoiceState) -> String {
        if let Some(o) = self.settings.user_overrides.get(&s.user_id).filter(|o| !o.nickname.is_empty()) {
            return o.nickname.clone();
        }
        if let Some(n) = &s.nick {
            return n.clone();
        }
        s.user
            .as_ref()
            .or_else(|| self.users.get(&s.user_id))
            .map(|u| u.display_name().to_owned())
            .unwrap_or_else(|| "Unknown".into())
    }

    pub fn voice_user(&self, s: &VoiceState) -> User {
        s.user.clone().or_else(|| self.users.get(&s.user_id).cloned()).unwrap_or(User {
            id: s.user_id.clone(),
            username: "unknown".into(),
            ..Default::default()
        })
    }
}

/// Rows of people under a voice channel in the sidebar.
pub fn participants(ui: &mut Ui, c: &Client, channel_id: &str, width: f32, acts: &mut Vec<Action>) {
    let pal = p();
    for s in c.voice_members(channel_id) {
        let (row, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
        let r = Rect::from_min_max(pos2(row.left() + 36.0, row.top() + 1.0), pos2(row.right() - 8.0, row.bottom() - 1.0));
        let resp = ui.interact(r, Id::new(("vc-user", &s.user_id)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, pal.hover);
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let user = c.voice_user(s);
        let speaking = c.speaking.contains(&s.user_id);
        let ar = Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), Vec2::splat(24.0));
        paint_image(ui, ar, 12.0, Some(&user.avatar_url()), user.display_name(), pal.selected);
        if speaking {
            ui.painter().circle_stroke(ar.center(), 13.5, Stroke::new(2.0, pal.green));
        }
        let name = c.voice_name(s);
        let mut room = r.width() - 40.0;
        let mut x = r.right() - 6.0;
        let mut flag = |icon: Icon, crossed: bool, server: bool| {
            let ir = Rect::from_center_size(pos2(x - 8.0, r.center().y), Vec2::splat(16.0));
            let col = if server { pal.red } else { pal.muted };
            icons::paint(ui.painter(), ir, icon, col);
            if crossed {
                ui.painter().line_segment([ir.left_top() + vec2(2.0, 2.0), ir.right_bottom() - vec2(2.0, 2.0)], Stroke::new(1.6, col));
            }
            x -= 20.0;
            room -= 20.0;
        };
        if s.deaf || s.self_deaf {
            flag(Icon::Headphones, true, s.deaf);
        }
        if s.mute || s.self_mute || s.suppress {
            flag(Icon::Mic, true, s.mute);
        }
        if s.self_video {
            flag(Icon::Play, false, false);
        }
        if s.self_stream {
            let font = fh(10.0);
            let w = 34.0;
            let lr = Rect::from_center_size(pos2(x - w / 2.0, r.center().y), vec2(w, 16.0));
            // Click the badge to watch, once you're in the channel yourself.
            let here = c.voice.as_ref().is_some_and(|v| v.channel_id == channel_id);
            if here && s.user_id != c.me_id() {
                let live = ui.interact(lr, Id::new(("vc-live", &s.user_id)), Sense::click()).on_hover_text("Watch Stream");
                if live.clicked() {
                    acts.push(Action::Do(super::net::Do::Watch(Some(s.user_id.clone()))));
                    acts.push(Action::SelectChannel(channel_id.to_owned()));
                }
            }
            ui.painter().rect_filled(lr, 8.0, pal.red);
            ui.painter().text(lr.center(), Align2::CENTER_CENTER, "LIVE", font, Color32::WHITE);
            room -= w + 4.0;
        }
        let col = if speaking || resp.hovered() { pal.header } else { pal.channel };
        text_fit(ui.painter(), pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, &name, fm(14.0), col, room);
        if resp.clicked() {
            acts.push(Action::OpenProfile {
                user_id: s.user_id.clone(),
                guild_id: s.guild_id.clone(),
                anchor: pos2(r.right() + 8.0, r.top()),
            });
        }
        super::vc_more::user_menu(&resp, c, s, acts);
    }
}

/// Right-click a voice participant for a per-user volume slider.
fn user_volume_menu(resp: &egui::Response, c: &Client, user_id: &str, acts: &mut Vec<Action>) {
    if user_id == c.me_id() {
        return;
    }
    resp.context_menu(|ui| {
        ui.set_min_width(200.0);
        ui.label(egui::RichText::new("User Volume").font(fm(12.0)).color(p().secondary));
        let mut v = c.settings.voice.user_volumes.get(user_id).copied().unwrap_or(1.0) * 100.0;
        if ui.add(egui::Slider::new(&mut v, 0.0..=200.0).suffix("%").integer()).changed() {
            acts.push(Action::SetUserVolume(user_id.to_owned(), v / 100.0));
        }
    });
}

/// "Voice Connected" strip drawn at the top of the account panel.
pub fn panel(ui: &mut Ui, rect: Rect, c: &Client, acts: &mut Vec<Action>) {
    let pal = p();
    let Some(v) = &c.voice else { return };
    ui.painter().line_segment(
        [pos2(rect.left() + 8.0, rect.bottom()), pos2(rect.right() - 8.0, rect.bottom())],
        Stroke::new(1.0, pal.divider.gamma_multiply(0.6)),
    );
    let (label, col) = match &v.status {
        VoiceStatus::Connecting => ("Connecting…", pal.yellow),
        VoiceStatus::Connected => ("Voice Connected", pal.green),
        VoiceStatus::Failed(_) => ("Connection Failed", pal.red),
        VoiceStatus::Disconnected => ("Disconnected", pal.red),
    };
    // Signal bars
    let base = pos2(rect.left() + 14.0, rect.top() + 26.0);
    for i in 0..3 {
        let h = 5.0 + i as f32 * 4.0;
        let x = base.x + i as f32 * 5.0;
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, base.y - h), pos2(x + 3.0, base.y)), 1.0, col);
    }
    let tx = rect.left() + 34.0;
    let room = rect.width() - 34.0 - 156.0;
    text_fit(ui.painter(), pos2(tx, rect.top() + 20.0), Align2::LEFT_CENTER, label, fh(14.0), col, room);
    let ch = c.find_channel(&v.channel_id);
    let place = match (ch, v.guild_id.as_deref().and_then(|g| c.guild(g))) {
        (Some(ch), Some(g)) => format!("{} / {}", ch.name, g.name),
        (Some(ch), None) => ch.name.clone(),
        _ => "Voice".into(),
    };
    let pr = Rect::from_min_size(pos2(tx, rect.top() + 30.0), vec2(room, 18.0));
    let presp = ui.interact(pr, Id::new("vc-place"), Sense::click());
    let pcol = if presp.hovered() { pal.header } else { pal.secondary };
    text_fit(ui.painter(), pos2(tx, pr.center().y), Align2::LEFT_CENTER, &place, f(12.0), pcol, room);
    if presp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if presp.clicked() {
        if let Some(g) = &v.guild_id {
            acts.push(Action::SelectGuild(Some(g.clone())));
        }
    }
    if matches!(v.status, VoiceStatus::Connected) {
        let secs = v.since.elapsed().as_secs();
        let t = format!("{:02}:{:02}", secs / 60, secs % 60);
        ui.painter().text(pos2(tx, rect.top() + 52.0), Align2::LEFT_CENTER, t, f(11.0), pal.muted);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }

    // Soundboard
    let br = Rect::from_center_size(pos2(rect.right() - 132.0, rect.top() + 28.0), Vec2::splat(32.0));
    let bresp = ui.interact(br, Id::new("vc-sounds"), Sense::click()).on_hover_text("Open Soundboard");
    if bresp.hovered() {
        ui.painter().rect_filled(br, 6.0, pal.hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(br.center(), Vec2::splat(20.0)), Icon::Megaphone, if bresp.hovered() { pal.header } else { pal.secondary });
    if bresp.clicked() {
        acts.push(Action::Do(super::net::Do::Soundboard));
    }

    // Camera
    let cr = Rect::from_center_size(pos2(rect.right() - 96.0, rect.top() + 28.0), Vec2::splat(32.0));
    let cresp = ui.interact(cr, Id::new("vc-camera"), Sense::click()).on_hover_text(if c.more.camera { "Turn Off Camera" } else { "Turn On Camera" });
    if cresp.hovered() {
        ui.painter().rect_filled(cr, 6.0, pal.hover);
    }
    let ccol = if c.more.camera { pal.green } else if cresp.hovered() { pal.header } else { pal.secondary };
    icons::paint(ui.painter(), Rect::from_center_size(cr.center(), Vec2::splat(20.0)), Icon::Camera, ccol);
    if cresp.clicked() {
        acts.push(Action::Do(super::net::Do::ToggleCamera));
    }

    // Share screen
    let sr = Rect::from_center_size(pos2(rect.right() - 60.0, rect.top() + 28.0), Vec2::splat(32.0));
    let tip = match v.stream {
        StreamUi::Off => "Share Your Screen",
        StreamUi::Starting => "Starting stream…",
        StreamUi::Live => "Stop Streaming",
    };
    let sresp = ui.interact(sr, Id::new("vc-share"), Sense::click()).on_hover_text(tip);
    if sresp.hovered() {
        ui.painter().rect_filled(sr, 6.0, pal.hover);
    }
    let scol = match v.stream {
        StreamUi::Off if sresp.hovered() => pal.header,
        StreamUi::Off => pal.secondary,
        StreamUi::Starting => pal.yellow,
        StreamUi::Live => pal.green,
    };
    icons::paint(ui.painter(), Rect::from_center_size(sr.center(), Vec2::splat(20.0)), Icon::ScreenShare, scol);
    if sresp.clicked() {
        acts.push(Action::ToggleStream);
    }

    // Disconnect
    let br = Rect::from_center_size(pos2(rect.right() - 24.0, rect.top() + 28.0), Vec2::splat(32.0));
    let bresp = ui.interact(br, Id::new("vc-leave"), Sense::click()).on_hover_text("Disconnect");
    if bresp.hovered() {
        ui.painter().rect_filled(br, 6.0, pal.hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(br.center(), Vec2::splat(20.0)), Icon::Hangup, if bresp.hovered() { pal.red } else { pal.secondary });
    if bresp.clicked() {
        acts.push(Action::LeaveVoice);
    }
}

// ---------------------------------------------------------------------------
// Video stage: streams and cameras of the voice channel you're in
// ---------------------------------------------------------------------------

/// The newest picture of a video as a texture, uploaded again only when it changes.
fn video_texture(ctx: &egui::Context, key: &str) -> Option<(egui::TextureId, Vec2)> {
    let serial = crate::video::serial(key)?;
    let id = Id::new(("video-tex", key));
    let have: Option<(u64, egui::TextureHandle)> = ctx.data(|d| d.get_temp(id));
    if let Some((s, tex)) = &have {
        if *s == serial {
            return Some((tex.id(), tex.size_vec2()));
        }
    }
    let image = crate::video::with(key, |p| egui::ColorImage::from_rgba_unmultiplied([p.w, p.h], &p.rgba))?;
    let tex = match have {
        Some((_, mut tex)) => {
            tex.set(image, egui::TextureOptions::LINEAR);
            tex
        }
        None => ctx.load_texture(format!("video:{key}"), image, egui::TextureOptions::LINEAR),
    };
    let out = (tex.id(), tex.size_vec2());
    ctx.data_mut(|d| d.insert_temp(id, (serial, tex)));
    Some(out)
}

/// The largest rect of the picture's shape that fits inside `area`, centred.
pub fn fit_inside(area: Rect, size: Vec2) -> Rect {
    if size.x <= 0.0 || size.y <= 0.0 {
        return area;
    }
    let scale = (area.width() / size.x).min(area.height() / size.y);
    Rect::from_center_size(area.center(), size * scale)
}

enum Tile<'a> {
    /// A stream we're watching.
    Stream(&'a VoiceState),
    /// A stream we could watch.
    Offer(&'a VoiceState),
    Camera(&'a VoiceState),
}

/// Draws the video tiles above the chat of the voice channel (or DM call)
/// you're connected to. Returns the height it used; 0 when there's no video.
pub fn stage(ui: &mut Ui, area: Rect, c: &Client, ch: &Channel, acts: &mut Vec<Action>) -> f32 {
    let Some(v) = &c.voice else { return 0.0 };
    if v.channel_id != ch.id {
        return 0.0;
    }
    let me = c.me_id();
    let members = c.voice_members(&ch.id);
    let mut tiles = Vec::new();
    for s in &members {
        if s.self_stream && s.user_id != me {
            tiles.push(if c.more.watching.as_deref() == Some(s.user_id.as_str()) { Tile::Stream(s) } else { Tile::Offer(s) });
        }
        if s.self_video {
            tiles.push(Tile::Camera(s));
        }
    }
    if tiles.is_empty() {
        return 0.0;
    }
    let pal = p();
    let h = (area.height() * 0.55).clamp(160.0, 420.0).min(area.height() - 120.0).max(0.0);
    if h < 120.0 {
        return 0.0;
    }
    let rect = Rect::from_min_size(area.min, vec2(area.width(), h));
    ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
    // A watched stream takes the whole stage with the rest in a strip below it.
    let big = tiles.iter().position(|t| matches!(t, Tile::Stream(_)));
    let inner = rect.shrink(8.0);
    let mut slots: Vec<Rect> = Vec::with_capacity(tiles.len());
    match big {
        Some(_) if tiles.len() > 1 => {
            let strip = 96.0;
            let top = Rect::from_min_max(inner.min, pos2(inner.right(), inner.bottom() - strip - 8.0));
            let n = tiles.len() - 1;
            let w = ((inner.width() - 8.0 * (n as f32 - 1.0)) / n as f32).min(strip * 16.0 / 9.0);
            let total = w * n as f32 + 8.0 * (n as f32 - 1.0);
            let mut x = inner.center().x - total / 2.0;
            for (i, _) in tiles.iter().enumerate() {
                if Some(i) == big {
                    slots.push(top);
                } else {
                    slots.push(Rect::from_min_size(pos2(x, inner.bottom() - strip), vec2(w, strip)));
                    x += w + 8.0;
                }
            }
        }
        _ => {
            let n = tiles.len();
            let cols = (n as f32).sqrt().ceil().max(1.0) as usize;
            let rows = n.div_ceil(cols);
            let cw = (inner.width() - 8.0 * (cols as f32 - 1.0)) / cols as f32;
            let rh = (inner.height() - 8.0 * (rows as f32 - 1.0)) / rows as f32;
            for i in 0..n {
                let (col, row) = (i % cols, i / cols);
                let cell = Rect::from_min_size(pos2(inner.left() + col as f32 * (cw + 8.0), inner.top() + row as f32 * (rh + 8.0)), vec2(cw, rh));
                slots.push(fit_inside(cell, vec2(16.0, 9.0)));
            }
        }
    }
    for (tile, slot) in tiles.iter().zip(slots) {
        let (s, key, stream) = match tile {
            Tile::Stream(s) => (*s, Some(crate::video::stream_key(&s.user_id)), true),
            Tile::Offer(s) => (*s, None, true),
            Tile::Camera(s) if s.user_id == me => (*s, Some(crate::camera::PREVIEW.to_owned()), false),
            Tile::Camera(s) => (*s, Some(crate::video::camera_key(&s.user_id)), false),
        };
        let name = c.voice_name(s);
        let user = c.voice_user(s);
        ui.painter().rect_filled(slot, 8.0, pal.rail);
        let picture = key.as_deref().and_then(|k| video_texture(ui.ctx(), k));
        match picture {
            Some((tex, size)) => {
                let r = fit_inside(slot, size);
                ui.painter().image(tex, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                let a = slot.height().min(slot.width()) * 0.3;
                let ar = Rect::from_center_size(slot.center() - vec2(0.0, if matches!(tile, Tile::Offer(_)) { 18.0 } else { 0.0 }), Vec2::splat(a.clamp(24.0, 80.0)));
                paint_image(ui, ar, ar.width() / 2.0, Some(&user.avatar_url_sized(160, false)), user.display_name(), pal.selected);
                match tile {
                    Tile::Offer(_) => {
                        let b = Rect::from_center_size(pos2(slot.center().x, ar.bottom() + 26.0), vec2(124.0, 32.0));
                        let resp = ui.interact(b, Id::new(("watch", &s.user_id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().rect_filled(b, 16.0, if resp.hovered() { Color32::from_white_alpha(60) } else { Color32::from_white_alpha(36) });
                        ui.painter().text(b.center(), Align2::CENTER_CENTER, "Watch Stream", fm(14.0), Color32::WHITE);
                        if resp.clicked() {
                            acts.push(Action::Do(super::net::Do::Watch(Some(s.user_id.clone()))));
                        }
                    }
                    _ => {
                        ui.painter().text(pos2(slot.center().x, ar.bottom() + 16.0), Align2::CENTER_CENTER, "Waiting for video…", f(12.0), Color32::from_gray(170));
                    }
                }
            }
        }
        if c.speaking.contains(&s.user_id) && !stream {
            ui.painter().rect_stroke(slot, 8.0, Stroke::new(2.0, pal.green), egui::StrokeKind::Inside);
        }
        // Name plate, bottom left; LIVE badge for streams.
        let font = fm(13.0);
        let nw = text_width(ui.ctx(), &name, font.clone()).min(slot.width() - 24.0);
        let plate = Rect::from_min_size(pos2(slot.left() + 8.0, slot.bottom() - 30.0), vec2(nw + 16.0, 22.0));
        ui.painter().rect_filled(plate, 6.0, Color32::from_black_alpha(150));
        text_fit(ui.painter(), pos2(plate.left() + 8.0, plate.center().y), Align2::LEFT_CENTER, &name, font, Color32::WHITE, nw);
        if stream {
            let lr = Rect::from_min_size(pos2(slot.right() - 46.0, slot.top() + 8.0), vec2(38.0, 18.0));
            ui.painter().rect_filled(lr, 9.0, pal.red);
            ui.painter().text(lr.center(), Align2::CENTER_CENTER, "LIVE", fh(11.0), Color32::WHITE);
        }
        if matches!(tile, Tile::Stream(_)) {
            let hovered = ui.rect_contains_pointer(slot);
            let b = Rect::from_min_size(pos2(slot.right() - 142.0, slot.bottom() - 36.0), vec2(134.0, 28.0));
            if hovered {
                let resp = ui.interact(b, Id::new(("unwatch", &s.user_id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().rect_filled(b, 14.0, if resp.hovered() { pal.red } else { Color32::from_black_alpha(170) });
                ui.painter().text(b.center(), Align2::CENTER_CENTER, "Stop Watching", fm(13.0), Color32::WHITE);
                if resp.clicked() {
                    acts.push(Action::Do(super::net::Do::Watch(None)));
                }
            }
        }
    }
    hline(ui.painter(), rect.left(), rect.right(), rect.bottom());
    h
}

#[cfg(test)]
mod stage_tests {
    use super::*;

    #[test]
    fn pictures_keep_their_shape() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0));
        let r = fit_inside(area, vec2(16.0, 9.0));
        assert_eq!(r.width(), 400.0);
        assert_eq!(r.height(), 225.0);
        assert_eq!(r.center(), area.center());
    }
}

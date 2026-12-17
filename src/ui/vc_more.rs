//! More of voice: the right-click menu of someone in a voice channel
//! (moderation, stage speakers) and the soundboard.

use super::client::{Action, Client};
use super::net::Do;
use super::popups::{backdrop, dialog};
use super::servers::corner_close;
use super::widgets::*;
use crate::backend::{Done, Method};
use crate::model::*;
use crate::theme::p;
use eframe::egui::{self, Align2, CursorIcon, Id, RichText, Sense, Stroke, StrokeKind, vec2};
use serde_json::{Value, json};

pub const MUTE_MEMBERS: u64 = 1 << 22;
pub const DEAFEN_MEMBERS: u64 = 1 << 23;
pub const MOVE_MEMBERS: u64 = 1 << 24;
pub const REQUEST_TO_SPEAK: u64 = 1 << 32;

fn patch(path: String, body: Value, said: &'static str) -> Action {
    Action::Do(Do::Rest { method: Method::Patch, path, body: Some(body), done: Done::Say(said) })
}

/// What you may do to someone in a voice channel, from your permissions there.
#[derive(Debug, PartialEq, Default, Clone, Copy)]
pub struct May {
    pub mute: bool,
    pub deafen: bool,
    pub moves: bool,
}

pub fn may(perms: u64) -> May {
    May { mute: perms & MUTE_MEMBERS != 0, deafen: perms & DEAFEN_MEMBERS != 0, moves: perms & MOVE_MEMBERS != 0 }
}

/// The right-click menu of a voice participant.
pub fn user_menu(resp: &egui::Response, c: &Client, s: &VoiceState, acts: &mut Vec<Action>) {
    let me = s.user_id == c.me_id();
    let ch = s.channel_id.as_deref().and_then(|id| c.find_channel(id));
    let guild = s.guild_id.as_deref().and_then(|g| c.guild(g));
    let perms = ch.map_or(0, |ch| c.perms(ch));
    let can = may(perms);
    let stage = ch.is_some_and(|ch| ch.kind == CH_STAGE);
    // Nothing to offer on yourself outside a stage.
    if me && !stage {
        return;
    }
    resp.context_menu(|ui| {
        ui.set_min_width(210.0);
        if !me {
            ui.label(RichText::new("User Volume").font(fm(12.0)).color(p().secondary));
            let mut v = c.settings.voice.user_volumes.get(&s.user_id).copied().unwrap_or(1.0) * 100.0;
            if ui.add(egui::Slider::new(&mut v, 0.0..=200.0).suffix("%").integer()).changed() {
                acts.push(Action::SetUserVolume(s.user_id.clone(), v / 100.0));
            }
            let muted = v <= 0.0;
            if ui.button(if muted { "Unmute" } else { "Mute" }).on_hover_text("Only for you").clicked() {
                acts.push(Action::SetUserVolume(s.user_id.clone(), if muted { 1.0 } else { 0.0 }));
                ui.close();
            }
        }
        let (Some(g), Some(ch)) = (guild, ch) else { return };
        let member = format!("/guilds/{}/members/{}", g.id, s.user_id);
        if stage {
            ui.separator();
            let state = format!("/guilds/{}/voice-states/{}", g.id, if me { "@me" } else { s.user_id.as_str() });
            if s.suppress {
                if me && !can.mute {
                    if perms & REQUEST_TO_SPEAK != 0 && ui.button("Request to Speak").clicked() {
                        let now = chrono::Utc::now().to_rfc3339();
                        acts.push(patch(state.clone(), json!({ "channel_id": ch.id, "request_to_speak_timestamp": now }), "Asked to speak."));
                        ui.close();
                    }
                } else if (me || can.mute) && ui.button(if me { "Speak on Stage" } else { "Invite to Speak" }).clicked() {
                    acts.push(patch(state.clone(), json!({ "channel_id": ch.id, "suppress": false }), if me { "You're a speaker now." } else { "Invited to speak." }));
                    ui.close();
                }
            } else if (me || can.mute) && ui.button("Move to Audience").clicked() {
                acts.push(patch(state, json!({ "channel_id": ch.id, "suppress": true }), "Moved to the audience."));
                ui.close();
            }
        }
        if me || !(can.mute || can.deafen || can.moves) {
            return;
        }
        ui.separator();
        if can.mute && ui.button(if s.mute { "Remove Server Mute" } else { "Server Mute" }).clicked() {
            acts.push(patch(member.clone(), json!({ "mute": !s.mute }), if s.mute { "Server mute removed." } else { "Server muted." }));
            ui.close();
        }
        if can.deafen && ui.button(if s.deaf { "Remove Server Deafen" } else { "Server Deafen" }).clicked() {
            acts.push(patch(member.clone(), json!({ "deaf": !s.deaf }), if s.deaf { "Server deafen removed." } else { "Server deafened." }));
            ui.close();
        }
        if can.moves {
            ui.menu_button("Move To", |ui| {
                for other in g.channels.iter().filter(|o| matches!(o.kind, CH_VOICE | CH_STAGE) && o.id != ch.id) {
                    if ui.button(&other.name).clicked() {
                        acts.push(patch(member.clone(), json!({ "channel_id": other.id }), "Member moved."));
                        ui.close();
                    }
                }
            });
            if ui.button(RichText::new("Disconnect").color(p().red)).clicked() {
                acts.push(patch(member.clone(), json!({ "channel_id": null }), "Member disconnected."));
                ui.close();
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Soundboard
// ---------------------------------------------------------------------------

pub struct Soundboard {
    pub channel_id: String,
    pub guild_id: Option<String>,
}

/// A sound's ID, which Discord sends as text or as a number.
pub fn sound_id(v: &Value) -> Option<String> {
    match &v["sound_id"] {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn soundboard(ctx: &egui::Context, c: &Client, w: &mut Soundboard, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let pal = p();
    let width = 460.0;
    dialog(ctx, "soundboard", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new("Soundboard").font(fh(20.0)).color(pal.header));
        ui.add_space(4.0);
        ui.label(RichText::new("Everyone in the voice channel hears the sound you pick.").font(f(14.0)).color(pal.secondary));
        ui.add_space(16.0);
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            ui.set_width(width);
            for (key, head, from_guild) in [("sounds-guild", "THIS SERVER", true), ("sounds-default", "DISCORD SOUNDS", false)] {
                let Some(v) = c.more.fetched.get(key) else { continue };
                let list: Vec<&Value> = v["items"].as_array().or(v.as_array()).into_iter().flatten().filter(|s| s["available"].as_bool() != Some(false)).collect();
                if list.is_empty() {
                    continue;
                }
                ui.label(RichText::new(head).font(fh(12.0)).color(pal.secondary));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for s in list {
                        let Some(id) = sound_id(s) else { continue };
                        let name = s["name"].as_str().unwrap_or("Sound");
                        let label = match s["emoji_name"].as_str() {
                            Some(e) => format!("{e} {name}"),
                            None => name.to_owned(),
                        };
                        let bw = (text_width(ui.ctx(), &label, fm(14.0)) + 24.0).min(width);
                        let (r, resp) = ui.allocate_exact_size(vec2(bw, 36.0), Sense::click());
                        ui.painter().rect(r, 8.0, if resp.hovered() { pal.hover } else { pal.input }, Stroke::new(1.0, pal.border), StrokeKind::Inside);
                        text_fit(ui.painter(), r.center(), Align2::CENTER_CENTER, &label, fm(14.0), pal.header, bw - 16.0);
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            let mut body = json!({ "sound_id": id });
                            if let (true, Some(g)) = (from_guild, &w.guild_id) {
                                body["source_guild_id"] = json!(g);
                            }
                            acts.push(Action::Do(Do::Rest { method: Method::Post, path: format!("/channels/{}/send-soundboard-sound", w.channel_id), body: Some(body), done: Done::Nothing }));
                        }
                    }
                });
                ui.add_space(16.0);
            }
            if c.more.fetched.get("sounds-default").is_none() {
                ui.label(RichText::new("Loading…").font(f(14.0)).color(pal.muted));
            }
        });
        let _ = Id::new("soundboard");
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_decide_the_menu() {
        assert_eq!(may(0), May::default());
        assert_eq!(may(MUTE_MEMBERS | MOVE_MEMBERS), May { mute: true, deafen: false, moves: true });
    }

    #[test]
    fn sound_ids_come_as_text_or_numbers() {
        assert_eq!(sound_id(&json!({ "sound_id": "12" })), Some("12".to_owned()));
        assert_eq!(sound_id(&json!({ "sound_id": 3 })), Some("3".to_owned()));
        assert_eq!(sound_id(&json!({})), None);
    }
}

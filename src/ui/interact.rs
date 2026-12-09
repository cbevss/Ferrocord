//! Bot interactions: running slash commands, pressing buttons and select menus,
//! answering bot forms (modals) and option autocomplete.

use super::client::{Client, Modal};
use crate::backend::{self, Command, Upload};
use crate::commands::{self, CommandIndex, Lookup};
use crate::model::*;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// A command or button press waiting for the bot.
pub struct Pending {
    pub channel_id: String,
    pub label: String,
    pub at: Instant,
}

/// Option autocomplete: what we asked for and what the bot answered.
pub struct AutoState {
    pub key: String,
    pub nonce: String,
    pub choices: Vec<(String, Value)>,
    pub asked_at: Instant,
    pub sent: bool,
}

/// One field of a bot's form.
#[derive(Clone)]
pub struct ModalField {
    pub custom_id: String,
    pub label: String,
    pub description: Option<String>,
    pub paragraph: bool,
    pub placeholder: String,
    pub required: bool,
    pub min: Option<u32>,
    pub max: Option<u32>,
    pub value: String,
    /// Wrapped in a Label (newer forms) instead of an action row.
    pub in_label: bool,
    /// Display-only text (no input).
    pub text_only: bool,
}

#[derive(Clone)]
pub struct BotForm {
    pub id: String,
    pub application_id: String,
    pub app_name: String,
    pub custom_id: String,
    pub title: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    pub fields: Vec<ModalField>,
}

struct Look<'a> {
    c: &'a Client,
    guild: Option<&'a Guild>,
}

impl Lookup for Look<'_> {
    fn user_id(&self, name: &str) -> Option<String> {
        let n = name.to_lowercase();
        self.c
            .users
            .values()
            .find(|u| u.username.to_lowercase() == n || u.global_name.as_deref().is_some_and(|g| g.to_lowercase() == n))
            .map(|u| u.id.clone())
    }
    fn role_id(&self, name: &str) -> Option<String> {
        self.guild?.roles.iter().find(|r| r.name.eq_ignore_ascii_case(name)).map(|r| r.id.clone())
    }
    fn channel_id(&self, name: &str) -> Option<String> {
        self.guild?.channels.iter().find(|c| c.name.eq_ignore_ascii_case(name)).map(|c| c.id.clone())
    }
}

impl Client {
    fn command_key(ch: &Channel) -> String {
        ch.guild_id.clone().unwrap_or_else(|| ch.id.clone())
    }

    /// Ask for the commands usable here (once per server/DM per session).
    pub fn ensure_commands(&mut self, ch: &Channel) {
        if self.demo {
            return;
        }
        let key = Self::command_key(ch);
        if self.requested.insert(format!("cmdidx:{key}")) {
            let path = match &ch.guild_id {
                Some(g) => format!("/guilds/{g}/application-command-index"),
                None => format!("/channels/{}/application-command-index", ch.id),
            };
            self.send(Command::FetchCommandIndex { key, path });
        }
        if self.requested.insert("cmdidx:user".into()) {
            self.send(Command::FetchCommandIndex { key: "user".into(), path: "/users/@me/application-command-index".into() });
        }
    }

    /// Server/DM commands plus your own installed apps.
    pub fn commands_for(&self, ch: &Channel) -> Option<CommandIndex> {
        let here = self.command_index.get(&Self::command_key(ch));
        let mine = self.command_index.get("user");
        match (here, mine) {
            (None, None) => None,
            (Some(a), None) | (None, Some(a)) => Some(a.clone()),
            (Some(a), Some(b)) => {
                let mut m = a.clone();
                m.merge(b);
                Some(m)
            }
        }
    }

    fn track(&mut self, nonce: &str, channel_id: &str, label: String) {
        self.pending_cmds.insert(nonce.to_owned(), Pending { channel_id: channel_id.to_owned(), label, at: Instant::now() });
    }

    /// If `text` is a known slash command, run it. `None` means "not a command, send as text";
    /// `Some(Err)` means it is one but something's missing.
    pub fn run_slash(&mut self, channel_id: &str, text: &str, files: &[Upload]) -> Option<Result<(), String>> {
        let ch = self.find_channel(channel_id)?.clone();
        let index = self.commands_for(&ch)?;
        let r = commands::resolve(&index, text)?;
        let guild = ch.guild_id.as_deref().and_then(|g| self.guild(g));
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        let picked = |opt: &str, raw: &str| self.ac_values.get(&(opt.to_owned(), raw.to_owned())).cloned();
        let data = match commands::build_data(&r, &text[r.args_at..], &Look { c: self, guild }, &picked, &names, None) {
            Ok(d) => d,
            Err(e) => return Some(Err(e)),
        };
        let nonce = backend::nonce();
        let mut body = json!({
            "type": 2,
            "application_id": r.command.application_id,
            "channel_id": channel_id,
            "data": data,
            "nonce": nonce,
            "analytics_location": "slash_ui",
        });
        if let Some(g) = &ch.guild_id {
            body["guild_id"] = json!(g);
        }
        let app = index.app(&r.command.application_id).map(|a| a.name.clone()).unwrap_or_else(|| "The app".into());
        let label = format!("{app} is running /{}…", std::iter::once(r.command.name.clone()).chain(r.path.iter().cloned()).collect::<Vec<_>>().join(" "));
        self.track(&nonce, channel_id, label);
        self.send(Command::Interact { body, files: files.to_vec() });
        self.ac_values.clear();
        Some(Ok(()))
    }

    /// Ask the bot for suggestions for the option being typed.
    pub fn request_autocomplete(&mut self, channel_id: &str, text: &str, option: &str) {
        let key = format!("{channel_id}\u{0}{text}\u{0}{option}");
        if self.autocomplete.as_ref().is_some_and(|a| a.key == key) {
            return;
        }
        // Wait for a short pause in typing before asking.
        self.autocomplete = Some(AutoState { key, nonce: String::new(), choices: Vec::new(), asked_at: Instant::now(), sent: false });
    }

    /// Called every frame: send the autocomplete request once typing pauses.
    pub fn autocomplete_tick(&mut self, channel_id: &str, text: &str, option: &str) {
        let due = self.autocomplete.as_ref().is_some_and(|a| !a.sent && a.asked_at.elapsed() > Duration::from_millis(250));
        if !due || self.demo {
            return;
        }
        let Some(ch) = self.find_channel(channel_id).cloned() else { return };
        let Some(index) = self.commands_for(&ch) else { return };
        let Some(r) = commands::resolve(&index, text) else { return };
        let guild = ch.guild_id.as_deref().and_then(|g| self.guild(g));
        let picked = |_: &str, _: &str| None;
        let Ok(data) = commands::build_data(&r, &text[r.args_at..], &Look { c: self, guild }, &picked, &[], Some(option)) else { return };
        let nonce = backend::nonce();
        let mut body = json!({
            "type": 4,
            "application_id": r.command.application_id,
            "channel_id": channel_id,
            "data": data,
            "nonce": nonce,
        });
        if let Some(g) = &ch.guild_id {
            body["guild_id"] = json!(g);
        }
        if let Some(a) = &mut self.autocomplete {
            a.sent = true;
            a.nonce = nonce;
        }
        self.send(Command::Interact { body, files: Vec::new() });
    }

    /// Press a button or pick from a select menu on a bot message.
    pub fn press_component(&mut self, m: &Message, component_type: u8, custom_id: &str, values: Option<Vec<String>>) {
        if self.demo {
            self.toast("Buttons need a signed-in session.", false);
            return;
        }
        let nonce = backend::nonce();
        let mut data = json!({ "component_type": component_type, "custom_id": custom_id });
        if let Some(v) = values {
            data["values"] = json!(v);
        }
        let app = m.application_id.clone().unwrap_or_else(|| m.author.id.clone());
        let mut body = json!({
            "type": 3,
            "nonce": nonce,
            "channel_id": m.channel_id,
            "message_flags": m.flags,
            "message_id": m.id,
            "application_id": app,
            "data": data,
        });
        if let Some(g) = &m.guild_id {
            body["guild_id"] = json!(g);
        }
        self.track(&nonce, &m.channel_id, format!("Waiting for {}…", m.author.display_name()));
        self.send(Command::Interact { body, files: Vec::new() });
    }

    pub fn open_bot_form(&mut self, v: &Value) {
        let mut fields = Vec::new();
        for top in v["components"].as_array().into_iter().flatten() {
            let Some(c) = Component::from_json(top) else { continue };
            let in_label = c.kind == COMP_LABEL;
            if c.kind == COMP_TEXT {
                fields.push(ModalField {
                    custom_id: String::new(),
                    label: String::new(),
                    description: c.content.clone(),
                    paragraph: false,
                    placeholder: String::new(),
                    required: false,
                    min: None,
                    max: None,
                    value: String::new(),
                    in_label: false,
                    text_only: true,
                });
                continue;
            }
            for inner in c.children.iter().filter(|x| x.kind == COMP_TEXT_INPUT) {
                fields.push(ModalField {
                    custom_id: inner.custom_id.clone().unwrap_or_default(),
                    label: if in_label { c.label.clone() } else { inner.label.clone() }.unwrap_or_default(),
                    description: if in_label { c.description.clone() } else { None },
                    paragraph: inner.style == 2,
                    placeholder: inner.placeholder.clone().unwrap_or_default(),
                    required: inner.required,
                    min: inner.min_length,
                    max: inner.max_length,
                    value: inner.content.clone().unwrap_or_default(),
                    in_label,
                    text_only: false,
                });
            }
        }
        let form = BotForm {
            id: str_of(v, "id").unwrap_or_default(),
            application_id: str_of(&v["application"], "id").unwrap_or_default(),
            app_name: str_of(&v["application"], "name").unwrap_or_default(),
            custom_id: str_of(v, "custom_id").unwrap_or_default(),
            title: str_of(v, "title").unwrap_or_default(),
            channel_id: str_of(v, "channel_id").unwrap_or_default(),
            guild_id: self.find_channel(&str_of(v, "channel_id").unwrap_or_default()).and_then(|c| c.guild_id.clone()),
            fields,
        };
        if let Some(n) = str_of(v, "nonce") {
            self.pending_cmds.remove(&n);
        }
        self.modal = Some(Modal::BotForm(form));
    }

    /// Submit a bot form. Returns an error to show if a required field is empty.
    pub fn submit_bot_form(&mut self, form: &BotForm) -> Result<(), String> {
        let mut comps = Vec::new();
        for f in form.fields.iter().filter(|f| !f.text_only) {
            let n = f.value.chars().count() as u32;
            if f.required && f.value.trim().is_empty() {
                return Err(format!("“{}” is required.", f.label));
            }
            if f.min.is_some_and(|m| n > 0 && n < m) {
                return Err(format!("“{}” needs at least {} characters.", f.label, f.min.unwrap_or(0)));
            }
            let input = json!({ "type": COMP_TEXT_INPUT, "custom_id": f.custom_id, "value": f.value });
            comps.push(if f.in_label { json!({ "type": COMP_LABEL, "component": input }) } else { json!({ "type": COMP_ROW, "components": [input] }) });
        }
        let nonce = backend::nonce();
        let mut body = json!({
            "type": 5,
            "application_id": form.application_id,
            "channel_id": form.channel_id,
            "data": { "id": form.id, "custom_id": form.custom_id, "components": comps },
            "nonce": nonce,
        });
        if let Some(g) = &form.guild_id {
            body["guild_id"] = json!(g);
        }
        self.track(&nonce, &form.channel_id, format!("Sending to {}…", form.app_name));
        self.send(Command::Interact { body, files: Vec::new() });
        Ok(())
    }

    pub fn interaction_failed(&mut self, nonce: &str, reason: String) {
        let was = self.pending_cmds.remove(nonce);
        // Autocomplete failures are quiet.
        if self.autocomplete.as_ref().is_some_and(|a| a.nonce == nonce) {
            return;
        }
        if was.is_some() || nonce.is_empty() {
            self.toast(reason, true);
        }
    }

    /// Drop "waiting for the bot" lines that never got an answer.
    pub fn expire_pending(&mut self) {
        self.pending_cmds.retain(|_, p| p.at.elapsed() < Duration::from_secs(15));
    }

    /// The bot answered in this channel, so anything waiting there is done.
    pub fn bot_replied(&mut self, channel_id: &str) {
        self.pending_cmds.retain(|_, p| p.channel_id != channel_id);
    }
}

//! Application (bot) commands: the command index Discord serves for a server or DM,
//! and turning what you typed (`/name option:value …`) into an interaction payload.

use crate::model::{CDN, str_of};
use serde_json::{Value, json};

pub const OPT_SUB_COMMAND: u8 = 1;
pub const OPT_GROUP: u8 = 2;
pub const OPT_STRING: u8 = 3;
pub const OPT_INTEGER: u8 = 4;
pub const OPT_BOOLEAN: u8 = 5;
pub const OPT_USER: u8 = 6;
pub const OPT_CHANNEL: u8 = 7;
pub const OPT_ROLE: u8 = 8;
pub const OPT_MENTIONABLE: u8 = 9;
pub const OPT_NUMBER: u8 = 10;
pub const OPT_ATTACHMENT: u8 = 11;

#[derive(Clone, Debug)]
pub struct CmdOption {
    pub kind: u8,
    pub name: String,
    pub description: String,
    pub required: bool,
    pub autocomplete: bool,
    pub choices: Vec<(String, Value)>,
    pub options: Vec<CmdOption>,
}

impl CmdOption {
    fn from_json(v: &Value) -> Option<CmdOption> {
        Some(CmdOption {
            kind: v["type"].as_u64()? as u8,
            name: str_of(v, "name")?,
            description: str_of(v, "description").unwrap_or_default(),
            required: v["required"].as_bool().unwrap_or(false),
            autocomplete: v["autocomplete"].as_bool().unwrap_or(false),
            choices: v["choices"]
                .as_array()
                .map(|a| a.iter().filter_map(|c| Some((str_of(c, "name")?, c["value"].clone()))).collect())
                .unwrap_or_default(),
            options: parse_options(&v["options"]),
        })
    }

    pub fn type_name(&self) -> &'static str {
        match self.kind {
            OPT_STRING => "text",
            OPT_INTEGER => "whole number",
            OPT_BOOLEAN => "true/false",
            OPT_USER => "user",
            OPT_CHANNEL => "channel",
            OPT_ROLE => "role",
            OPT_MENTIONABLE => "user or role",
            OPT_NUMBER => "number",
            OPT_ATTACHMENT => "file",
            _ => "",
        }
    }
}

fn parse_options(v: &Value) -> Vec<CmdOption> {
    v.as_array().map(|a| a.iter().filter_map(CmdOption::from_json).collect()).unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct AppCommand {
    pub id: String,
    pub application_id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub options: Vec<CmdOption>,
    /// The command exactly as Discord sent it; interactions echo it back.
    pub raw: Value,
}

#[derive(Clone, Debug)]
pub struct CommandApp {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

impl CommandApp {
    pub fn icon_url(&self) -> Option<String> {
        self.icon.as_ref().map(|i| format!("{CDN}/app-icons/{}/{i}.png?size=64", self.id))
    }
}

#[derive(Clone, Debug, Default)]
pub struct CommandIndex {
    pub apps: Vec<CommandApp>,
    pub commands: Vec<AppCommand>,
}

impl CommandIndex {
    pub fn from_json(v: &Value) -> CommandIndex {
        let apps = v["applications"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| Some(CommandApp { id: str_of(x, "id")?, name: str_of(x, "name").unwrap_or_default(), icon: str_of(x, "icon") }))
                    .collect()
            })
            .unwrap_or_default();
        let commands = v["application_commands"]
            .as_array()
            .map(|a| {
                a.iter()
                    // Only slash commands (type 1); user/message context-menu commands are separate.
                    .filter(|x| x["type"].as_u64().unwrap_or(1) == 1)
                    .filter_map(|x| {
                        Some(AppCommand {
                            id: str_of(x, "id")?,
                            application_id: str_of(x, "application_id")?,
                            version: str_of(x, "version").unwrap_or_default(),
                            name: str_of(x, "name")?,
                            description: str_of(x, "description").unwrap_or_default(),
                            options: parse_options(&x["options"]),
                            raw: x.clone(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        CommandIndex { apps, commands }
    }

    pub fn merge(&mut self, other: &CommandIndex) {
        for a in &other.apps {
            if !self.apps.iter().any(|x| x.id == a.id) {
                self.apps.push(a.clone());
            }
        }
        for cmd in &other.commands {
            if !self.commands.iter().any(|x| x.id == cmd.id) {
                self.commands.push(cmd.clone());
            }
        }
    }

    pub fn app(&self, id: &str) -> Option<&CommandApp> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// Every runnable entry, with subcommands spelled out: ("ban user", leaf options, command).
    pub fn entries(&self) -> Vec<(String, String, &AppCommand)> {
        let mut out = Vec::new();
        for cmd in &self.commands {
            let subs: Vec<&CmdOption> = cmd.options.iter().filter(|o| o.kind == OPT_SUB_COMMAND || o.kind == OPT_GROUP).collect();
            if subs.is_empty() {
                out.push((cmd.name.clone(), cmd.description.clone(), cmd));
            }
            for s in subs {
                if s.kind == OPT_SUB_COMMAND {
                    out.push((format!("{} {}", cmd.name, s.name), s.description.clone(), cmd));
                } else {
                    for ss in s.options.iter().filter(|o| o.kind == OPT_SUB_COMMAND) {
                        out.push((format!("{} {} {}", cmd.name, s.name, ss.name), ss.description.clone(), cmd));
                    }
                }
            }
        }
        out
    }
}

/// What a typed `/…` line resolves to.
pub struct Resolved<'a> {
    pub command: &'a AppCommand,
    /// Subcommand group and/or subcommand names.
    pub path: Vec<String>,
    /// Options of the leaf (the command itself, or its subcommand).
    pub options: &'a [CmdOption],
    /// Byte offset in the typed text where the arguments start.
    pub args_at: usize,
}

/// Match `/name [group] [sub] …` against the index.
pub fn resolve<'a>(index: &'a CommandIndex, text: &str) -> Option<Resolved<'a>> {
    let body = text.strip_prefix('/')?;
    let mut words = word_spans(body);
    let (s, e) = words.next()?;
    let name = &body[s..e];
    let command = index.commands.iter().find(|c| c.name.eq_ignore_ascii_case(name))?;
    let mut options: &[CmdOption] = &command.options;
    let mut path = Vec::new();
    let mut at = e;
    for _ in 0..2 {
        if !options.iter().any(|o| o.kind == OPT_SUB_COMMAND || o.kind == OPT_GROUP) {
            break;
        }
        let Some((s, e)) = words.next() else { return None };
        let w = &body[s..e];
        let sub = options.iter().find(|o| (o.kind == OPT_SUB_COMMAND || o.kind == OPT_GROUP) && o.name.eq_ignore_ascii_case(w))?;
        path.push(sub.name.clone());
        options = &sub.options;
        at = e;
    }
    if options.iter().any(|o| o.kind == OPT_SUB_COMMAND || o.kind == OPT_GROUP) {
        return None;
    }
    Some(Resolved { command, path, options, args_at: at + 1 })
}

fn word_spans(s: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        let rest = &s[i..];
        let start = i + (rest.len() - rest.trim_start().len());
        if start >= s.len() {
            return None;
        }
        let end = s[start..].find(char::is_whitespace).map(|p| start + p).unwrap_or(s.len());
        i = end;
        Some((start, end))
    })
}

/// Split `a:1 b:two words` into (option, raw text) pairs. Text before the first
/// `name:` goes to the first required option you haven't given, so `/say hello` works.
pub fn split_args(options: &[CmdOption], args: &str) -> Vec<(String, String)> {
    let mut marks: Vec<(usize, usize, &str)> = Vec::new(); // (marker start, value start, name)
    let bytes = args.as_bytes();
    for (i, _) in args.char_indices() {
        if i > 0 && !(bytes[i - 1] as char).is_whitespace() {
            continue;
        }
        for o in options {
            let n = o.name.len();
            if args.len() >= i + n + 1 && args[i..].get(..n).is_some_and(|w| w.eq_ignore_ascii_case(&o.name)) && bytes[i + n] == b':' {
                marks.push((i, i + n + 1, &o.name));
                break;
            }
        }
    }
    let mut out = Vec::new();
    let lead_end = marks.first().map(|m| m.0).unwrap_or(args.len());
    let lead = args[..lead_end].trim();
    for (k, (_, vs, name)) in marks.iter().enumerate() {
        let end = marks.get(k + 1).map(|m| m.0).unwrap_or(args.len());
        out.push((name.to_string(), args[*vs..end].trim().to_owned()));
    }
    if !lead.is_empty() {
        let given = |n: &str| out.iter().any(|(x, _)| x == n);
        let target = options
            .iter()
            .find(|o| o.required && o.kind != OPT_ATTACHMENT && !given(&o.name))
            .or_else(|| options.iter().find(|o| o.kind != OPT_ATTACHMENT && !given(&o.name)));
        if let Some(o) = target {
            out.insert(0, (o.name.clone(), lead.to_owned()));
        }
    }
    out
}

/// Lookups the parser needs from the client (names → IDs).
pub trait Lookup {
    fn user_id(&self, name: &str) -> Option<String>;
    fn role_id(&self, name: &str) -> Option<String>;
    fn channel_id(&self, name: &str) -> Option<String>;
}

fn snowflake_in(s: &str) -> Option<String> {
    let d: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    (d.len() >= 15).then_some(d)
}

/// Convert one typed value into the JSON Discord expects for this option type.
pub fn convert(opt: &CmdOption, raw: &str, look: &dyn Lookup, picked: Option<&Value>) -> Result<Value, String> {
    if let Some(v) = picked {
        return Ok(v.clone());
    }
    if let Some((_, v)) = opt.choices.iter().find(|(n, v)| n.eq_ignore_ascii_case(raw) || value_text(v).eq_ignore_ascii_case(raw)) {
        return Ok(v.clone());
    }
    if !opt.choices.is_empty() {
        let names: Vec<&str> = opt.choices.iter().map(|(n, _)| n.as_str()).take(6).collect();
        return Err(format!("“{raw}” isn't a choice for {}. Try: {}", opt.name, names.join(", ")));
    }
    let bad = || format!("{} needs a {}.", opt.name, opt.type_name());
    match opt.kind {
        OPT_STRING => Ok(json!(raw)),
        OPT_INTEGER => raw.replace(',', "").parse::<i64>().map(|n| json!(n)).map_err(|_| bad()),
        OPT_NUMBER => raw.replace(',', "").parse::<f64>().map(|n| json!(n)).map_err(|_| bad()),
        OPT_BOOLEAN => match raw.to_ascii_lowercase().as_str() {
            "true" | "yes" | "y" | "on" | "1" => Ok(json!(true)),
            "false" | "no" | "n" | "off" | "0" => Ok(json!(false)),
            _ => Err(bad()),
        },
        OPT_USER => snowflake_in(raw).or_else(|| look.user_id(raw.trim_start_matches('@'))).map(|i| json!(i)).ok_or_else(bad),
        OPT_ROLE => snowflake_in(raw).or_else(|| look.role_id(raw.trim_start_matches('@'))).map(|i| json!(i)).ok_or_else(bad),
        OPT_CHANNEL => snowflake_in(raw).or_else(|| look.channel_id(raw.trim_start_matches('#'))).map(|i| json!(i)).ok_or_else(bad),
        OPT_MENTIONABLE => snowflake_in(raw)
            .or_else(|| look.user_id(raw.trim_start_matches('@')))
            .or_else(|| look.role_id(raw.trim_start_matches('@')))
            .map(|i| json!(i))
            .ok_or_else(bad),
        _ => Err(bad()),
    }
}

pub fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Build the `data` object of a slash-command interaction.
/// `files` are the names of attachments sent along (for attachment options).
/// `focused` marks the option being autocompleted (its value stays raw text).
pub fn build_data(
    r: &Resolved,
    args: &str,
    look: &dyn Lookup,
    picked: &dyn Fn(&str, &str) -> Option<Value>,
    files: &[String],
    focused: Option<&str>,
) -> Result<Value, String> {
    let pairs = split_args(r.options, args);
    let mut leaf = Vec::new();
    let mut file_i = 0usize;
    let mut attachments = Vec::new();
    for o in r.options {
        if o.kind == OPT_ATTACHMENT {
            if file_i < files.len() {
                leaf.push(json!({ "type": o.kind, "name": o.name, "value": file_i.to_string() }));
                attachments.push(json!({ "id": file_i.to_string(), "filename": files[file_i] }));
                file_i += 1;
            } else if o.required && focused.is_none() {
                return Err(format!("{} needs a file. Attach one with the + button first.", o.name));
            }
            continue;
        }
        match pairs.iter().find(|(n, _)| n == &o.name) {
            Some((_, raw)) if focused == Some(o.name.as_str()) => {
                leaf.push(json!({ "type": o.kind, "name": o.name, "value": raw, "focused": true }));
            }
            Some((_, raw)) if !raw.is_empty() => {
                let v = convert(o, raw, look, picked(&o.name, raw).as_ref())?;
                leaf.push(json!({ "type": o.kind, "name": o.name, "value": v }));
            }
            _ if focused == Some(o.name.as_str()) => {
                leaf.push(json!({ "type": o.kind, "name": o.name, "value": "", "focused": true }));
            }
            _ if o.required && focused.is_none() => return Err(format!("Missing {} ({}). Type {}:…", o.name, o.type_name(), o.name)),
            _ => {}
        }
    }
    let mut options = Value::Array(leaf);
    if let Some(sub) = r.path.last() {
        options = json!([{ "type": OPT_SUB_COMMAND, "name": sub, "options": options }]);
        if r.path.len() == 2 {
            options = json!([{ "type": OPT_GROUP, "name": r.path[0], "options": options }]);
        }
    }
    let c = r.command;
    Ok(json!({
        "version": c.version,
        "id": c.id,
        "name": c.name,
        "type": 1,
        "options": options,
        "application_command": c.raw,
        "attachments": attachments,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoLookup;
    impl Lookup for NoLookup {
        fn user_id(&self, name: &str) -> Option<String> {
            (name == "alice").then(|| "111111111111111111".into())
        }
        fn role_id(&self, _: &str) -> Option<String> {
            None
        }
        fn channel_id(&self, _: &str) -> Option<String> {
            None
        }
    }

    fn index() -> CommandIndex {
        CommandIndex::from_json(&json!({
            "applications": [{ "id": "9", "name": "Bot" }],
            "application_commands": [
                { "id": "1", "application_id": "9", "version": "5", "type": 1, "name": "say", "description": "Say",
                  "options": [{ "type": 3, "name": "text", "description": "t", "required": true },
                              { "type": 5, "name": "loud", "description": "l" }] },
                { "id": "2", "application_id": "9", "version": "6", "type": 1, "name": "mod", "description": "Mod",
                  "options": [{ "type": 1, "name": "ban", "description": "b",
                                "options": [{ "type": 6, "name": "user", "description": "u", "required": true },
                                            { "type": 4, "name": "days", "description": "d",
                                              "choices": [{ "name": "One", "value": 1 }, { "name": "Seven", "value": 7 }] }] }] }
            ]
        }))
    }

    #[test]
    fn parses_plain_and_named_args() {
        let idx = index();
        let text = "/say hello there loud:yes";
        let r = resolve(&idx, text).unwrap();
        let d = build_data(&r, &text[r.args_at..], &NoLookup, &|_, _| None, &[], None).unwrap();
        assert_eq!(d["options"], json!([{ "type": 3, "name": "text", "value": "hello there" }, { "type": 5, "name": "loud", "value": true }]));
        assert_eq!(d["version"], "5");
    }

    #[test]
    fn parses_subcommands_and_choices() {
        let idx = index();
        let text = "/mod ban user:@alice days:seven";
        let r = resolve(&idx, text).unwrap();
        assert_eq!(r.path, vec!["ban".to_string()]);
        let d = build_data(&r, &text[r.args_at..], &NoLookup, &|_, _| None, &[], None).unwrap();
        assert_eq!(d["options"][0]["name"], "ban");
        assert_eq!(d["options"][0]["options"][0]["value"], "111111111111111111");
        assert_eq!(d["options"][0]["options"][1]["value"], 7);
        assert!(build_data(&r, "", &NoLookup, &|_, _| None, &[], None).is_err());
        assert_eq!(idx.entries().iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), vec!["say", "mod ban"]);
    }
}

//! User settings, saved as JSON in %APPDATA%\Ferrocord\settings.json.

use crate::plugins::{self, Status};
use crate::theme::Theme;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct UserOverride {
    pub nickname: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ReplaceRule {
    pub find: String,
    pub replace: String,
    pub regex: bool,
}

impl Default for ReplaceRule {
    fn default() -> Self {
        ReplaceRule { find: String::new(), replace: String::new(), regex: false }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CustomActivity {
    /// 0 Playing, 2 Listening to, 3 Watching, 5 Competing in
    pub kind: u8,
    pub name: String,
    pub details: String,
    pub state: String,
}

impl Default for CustomActivity {
    fn default() -> Self {
        CustomActivity { kind: 0, name: "Ferrocord".into(), details: String::new(), state: String::new() }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub enum ReverseSearchEngine {
    GoogleLens,
    Bing,
    Yandex,
    TinEye,
}

/// Per-plugin options. Kept in one struct so the settings file stays readable.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PluginOptions {
    pub message_logger_ignore_bots: bool,
    pub message_logger_ignore_self: bool,
    pub custom_activity: CustomActivity,
    pub custom_idle_minutes: u32,
    pub text_replace: Vec<ReplaceRule>,
    pub translate_target: String,
    pub reverse_search: ReverseSearchEngine,
    pub show_me_your_name_username_first: bool,
    pub quick_reactions: Vec<String>,
    pub message_latency_seconds: u32,
    pub new_guild_mute: bool,
    pub new_guild_suppress_everyone: bool,
}

impl Default for PluginOptions {
    fn default() -> Self {
        PluginOptions {
            message_logger_ignore_bots: false,
            message_logger_ignore_self: false,
            custom_activity: CustomActivity::default(),
            custom_idle_minutes: 10,
            text_replace: Vec::new(),
            translate_target: "en".into(),
            reverse_search: ReverseSearchEngine::GoogleLens,
            show_me_your_name_username_first: false,
            quick_reactions: ["👍", "❤️", "😂", "😮", "😢", "🔥", "🎉", "👀"].iter().map(|s| s.to_string()).collect(),
            message_latency_seconds: 2,
            new_guild_mute: true,
            new_guild_suppress_everyone: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Name of the active theme (a preset or one of `custom_themes`).
    pub theme: String,
    pub custom_themes: Vec<Theme>,
    pub font_scale: f32,
    pub compact: bool,
    pub show_avatars_in_compact: bool,
    pub notifications: bool,
    pub notify_all_dms: bool,
    pub plugins: BTreeMap<String, bool>,
    pub options: PluginOptions,
    pub pinned_dms: Vec<String>,
    pub last_guild: Option<String>,
    pub last_channel: Option<String>,
    pub user_overrides: HashMap<String, UserOverride>,
    pub status: String,
    pub imported_vencord: bool,
    pub collapsed_categories: Vec<String>,
    pub open_folders: Vec<String>,
    pub voice: VoiceSettings,
    /// Download and install new versions from GitHub automatically.
    pub auto_update: bool,
}

/// Voice & audio options.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VoiceSettings {
    /// Device names; empty = system default.
    pub input_device: String,
    pub output_device: String,
    /// 0.0 – 2.0
    pub input_volume: f32,
    pub output_volume: f32,
    /// Mic level (dBFS) that opens the voice gate.
    pub sensitivity_db: f32,
    pub self_mute: bool,
    pub self_deaf: bool,
    /// Per-user playback volume, 0.0 – 2.0.
    pub user_volumes: HashMap<String, f32>,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        VoiceSettings {
            input_device: String::new(),
            output_device: String::new(),
            input_volume: 1.0,
            output_volume: 1.0,
            sensitivity_db: -50.0,
            self_mute: false,
            self_deaf: false,
            user_volumes: HashMap::new(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "Dark".into(),
            custom_themes: Vec::new(),
            font_scale: 1.0,
            compact: false,
            show_avatars_in_compact: false,
            notifications: true,
            notify_all_dms: true,
            plugins: BTreeMap::new(),
            options: PluginOptions::default(),
            pinned_dms: Vec::new(),
            last_guild: None,
            last_channel: None,
            user_overrides: HashMap::new(),
            status: "online".into(),
            imported_vencord: false,
            collapsed_categories: Vec::new(),
            open_folders: Vec::new(),
            voice: VoiceSettings::default(),
            auto_update: true,
        }
    }
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Ferrocord")
}

fn path() -> PathBuf {
    config_dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s: Settings = std::fs::read_to_string(path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if !s.imported_vencord {
            s.import_vencord();
            s.imported_vencord = true;
            s.save();
        }
        s
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(text) = serde_json::to_string_pretty(self) {
            // Write to a temp file first so a crash can't leave a half-written file.
            let tmp = dir.join("settings.json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, path());
            }
        }
    }

    /// Turn on the Ready plugins that are switched on in Vencord. Returns how many.
    pub fn import_vencord(&mut self) -> usize {
        let Some(appdata) = std::env::var_os("APPDATA") else { return 0 };
        let file = PathBuf::from(appdata).join("Vencord").join("settings").join("settings.json");
        let Ok(text) = std::fs::read_to_string(file) else { return 0 };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return 0 };
        let Some(map) = v["plugins"].as_object() else { return 0 };
        let mut n = 0;
        for (name, cfg) in map {
            let on = cfg["enabled"].as_bool().unwrap_or(false);
            if let Some(p) = plugins::find(name) {
                if p.status == Status::Ready {
                    self.plugins.insert(p.name.to_owned(), on);
                    n += on as usize;
                }
            }
        }
        n
    }

    pub fn on(&self, plugin: &str) -> bool {
        self.plugins.get(plugin).copied().unwrap_or(false)
    }

    pub fn active_theme(&self) -> Theme {
        self.custom_themes
            .iter()
            .find(|t| t.name == self.theme)
            .cloned()
            .or_else(|| Theme::presets().into_iter().find(|t| t.name == self.theme))
            .unwrap_or_default()
    }
}

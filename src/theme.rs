//! Colour themes. Light, Ash, Dark and Onyx use Discord's own colours; the rest
//! are Ferrocord originals. Users can also edit any theme and save their own.

use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, RwLock};

pub type Rgb = [u8; 3];

/// Every colour the UI uses, editable in Settings → Appearance.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub light: bool,
    /// Title bar and server list.
    pub rail: Rgb,
    /// Channel list and member list.
    pub sidebar: Rgb,
    /// Account panel under the channel list.
    pub account: Rgb,
    /// Chat area.
    pub chat: Rgb,
    /// Message box.
    pub input: Rgb,
    /// Hovered channel / button.
    pub hover: Rgb,
    /// Selected channel.
    pub selected: Rgb,
    /// Hovered message row.
    pub message_hover: Rgb,
    /// Popouts, menus and the settings window.
    pub floating: Rgb,
    pub text: Rgb,
    pub header: Rgb,
    pub secondary: Rgb,
    pub muted: Rgb,
    pub channel: Rgb,
    pub accent: Rgb,
    pub link: Rgb,
    pub divider: Rgb,
    pub code_bg: Rgb,
    pub mention_row: Rgb,
    pub mention_bar: Rgb,
    pub mention_pill: Rgb,
    pub mention_text: Rgb,
    pub green: Rgb,
    pub yellow: Rgb,
    pub red: Rgb,
    pub grey: Rgb,
    /// Draw the server list, channel list, chat and member list as separate
    /// rounded cards with gaps between them.
    pub panels: bool,
    /// Window background behind the cards (only used with `panels`).
    pub window: Rgb,
    /// Card outline (only used with `panels`).
    pub border: Rgb,
    /// Coloured round window buttons instead of plain Windows ones.
    pub window_dots: bool,
}

/// The colour tokens each Discord theme is made of.
struct DiscordColours {
    name: &'static str,
    light: bool,
    /// Server list, channel list, title bar.
    lowest: u32,
    /// Chat.
    lower: u32,
    /// Account panel.
    low: u32,
    /// Menus, popouts, cards.
    surface: u32,
    input: u32,
    text: u32,
    strong: u32,
    subtle: u32,
    muted: u32,
    channel: u32,
    link: u32,
    mention: u32,
    /// How strong borders and the selected row are drawn.
    border: f32,
    selected: f32,
}

const fn hex(c: u32) -> Rgb {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// `over` drawn on `base` at `alpha` (0-1).
fn blend(base: Rgb, over: Rgb, alpha: f32) -> Rgb {
    std::array::from_fn(|i| (base[i] as f32 + (over[i] as f32 - base[i] as f32) * alpha).round() as u8)
}

impl Default for Theme {
    fn default() -> Self {
        Theme::dark()
    }
}

impl Theme {
    /// Discord's "Dark" theme (the default).
    pub fn dark() -> Theme {
        Theme::discord(&DiscordColours {
            name: "Dark",
            light: false,
            lowest: 0x121214,
            lower: 0x1a1a1e,
            low: 0x202024,
            surface: 0x242429,
            input: 0x222327,
            text: 0xefeff1,
            strong: 0xfbfbfb,
            subtle: 0xabacb2,
            muted: 0x96979e,
            channel: 0x81828a,
            link: 0x4d96ee,
            mention: 0xa9bbff,
            border: 0.122,
            selected: 0.200,
        })
    }

    /// Discord's "Ash" theme (the older, greyer dark).
    pub fn ash() -> Theme {
        Theme::discord(&DiscordColours {
            name: "Ash",
            light: false,
            lowest: 0x2c2d32,
            lower: 0x323339,
            low: 0x36373e,
            surface: 0x393a41,
            input: 0x393a41,
            text: 0xf3f3f4,
            strong: 0xffffff,
            subtle: 0xc5c6ca,
            muted: 0xabacb2,
            channel: 0x999aa1,
            link: 0x76aff6,
            mention: 0xcdd7ff,
            border: 0.122,
            selected: 0.200,
        })
    }

    /// Discord's "Onyx" theme (black).
    pub fn onyx() -> Theme {
        Theme::discord(&DiscordColours {
            name: "Onyx",
            light: false,
            lowest: 0x000000,
            lower: 0x000000,
            low: 0x000000,
            surface: 0x0a0a0c,
            input: 0x101013,
            text: 0xd4d5d8,
            strong: 0xdcdcdf,
            subtle: 0x96979e,
            muted: 0x81828a,
            channel: 0x7a7b83,
            link: 0x2781e7,
            mention: 0x8ca0fd,
            border: 0.200,
            selected: 0.239,
        })
    }

    /// Discord's "Light" theme.
    pub fn light() -> Theme {
        Theme::discord(&DiscordColours {
            name: "Light",
            light: true,
            lowest: 0xf3f3f4,
            lower: 0xfbfbfb,
            low: 0xfbfbfb,
            surface: 0xffffff,
            input: 0xffffff,
            text: 0x2e2e34,
            strong: 0x28282d,
            subtle: 0x595a63,
            muted: 0x6c6d76,
            channel: 0x666770,
            link: 0x006dd4,
            mention: 0x2e3c88,
            border: 0.278,
            selected: 0.239,
        })
    }

    /// Build a theme from Discord's own colour tokens. Discord draws hover,
    /// selection and border colours as see-through greys; they're blended here
    /// onto the background they sit on.
    fn discord(d: &DiscordColours) -> Theme {
        const GREY: Rgb = [0x97, 0x97, 0x9f];
        const BLURPLE: Rgb = [0x58, 0x65, 0xf2];
        const AMBER: Rgb = [0xf8, 0xa3, 0x00];
        let (lowest, lower) = (hex(d.lowest), hex(d.lower));
        Theme {
            name: d.name.into(),
            light: d.light,
            rail: lowest,
            sidebar: lowest,
            account: hex(d.low),
            chat: lower,
            input: hex(d.input),
            hover: blend(lowest, GREY, 0.122),
            selected: blend(lowest, GREY, d.selected),
            message_hover: blend(lower, GREY, 0.122),
            floating: hex(d.surface),
            text: hex(d.text),
            header: hex(d.strong),
            secondary: hex(d.subtle),
            muted: hex(d.muted),
            channel: hex(d.channel),
            accent: BLURPLE,
            link: hex(d.link),
            divider: blend(lower, GREY, d.border),
            code_bg: blend(lower, BLURPLE, 0.078),
            mention_row: blend(lower, AMBER, 0.078),
            mention_bar: [0xf0, 0xb2, 0x32],
            mention_pill: blend(lower, BLURPLE, 0.239),
            mention_text: hex(d.mention),
            green: [0x23, 0xa5, 0x5a],
            yellow: [0xf0, 0xb2, 0x32],
            red: [0xd2, 0x2d, 0x39],
            grey: [0x81, 0x82, 0x8a],
            panels: false,
            window: lowest,
            border: blend(lowest, GREY, d.border),
            window_dots: false,
        }
    }

    /// Pure black for OLED screens, with a cool blue accent.
    pub fn midnight_ink() -> Theme {
        Theme {
            name: "Midnight Ink".into(),
            rail: [0, 0, 0],
            sidebar: [8, 9, 12],
            account: [4, 5, 7],
            chat: [12, 13, 17],
            input: [24, 26, 32],
            hover: [22, 24, 30],
            selected: [32, 36, 48],
            message_hover: [17, 19, 24],
            floating: [6, 7, 10],
            divider: [30, 33, 42],
            code_bg: [6, 7, 10],
            accent: [86, 140, 255],
            mention_row: [30, 32, 44],
            mention_bar: [86, 140, 255],
            mention_pill: [30, 44, 86],
            mention_text: [170, 200, 255],
            panels: true,
            window: [0, 0, 0],
            border: [28, 31, 40],
            ..Theme::dark()
        }
    }

    /// Warm charcoal with an orange glow.
    pub fn ember() -> Theme {
        Theme {
            name: "Ember".into(),
            rail: [22, 17, 15],
            sidebar: [33, 26, 23],
            account: [27, 21, 19],
            chat: [41, 33, 29],
            input: [53, 43, 38],
            hover: [50, 40, 35],
            selected: [66, 52, 45],
            message_hover: [46, 37, 33],
            floating: [18, 14, 12],
            text: [234, 222, 214],
            header: [250, 240, 232],
            secondary: [200, 182, 170],
            muted: [168, 148, 136],
            channel: [150, 128, 116],
            divider: [70, 56, 49],
            code_bg: [30, 24, 21],
            accent: [234, 110, 50],
            link: [255, 160, 90],
            mention_row: [70, 48, 32],
            mention_bar: [255, 140, 60],
            mention_pill: [96, 54, 34],
            mention_text: [255, 200, 160],
            ..Theme::dark()
        }
    }

    /// Icy blue-grey, inspired by arctic palettes.
    pub fn glacier() -> Theme {
        Theme {
            name: "Glacier".into(),
            rail: [36, 41, 51],
            sidebar: [46, 52, 64],
            account: [40, 46, 57],
            chat: [53, 60, 74],
            input: [64, 72, 88],
            hover: [60, 67, 82],
            selected: [72, 81, 99],
            message_hover: [57, 64, 79],
            floating: [31, 35, 44],
            text: [222, 228, 236],
            header: [236, 239, 244],
            secondary: [190, 200, 214],
            muted: [150, 162, 180],
            channel: [136, 148, 166],
            divider: [76, 86, 106],
            code_bg: [40, 45, 56],
            accent: [136, 192, 208],
            link: [129, 161, 193],
            mention_row: [62, 74, 86],
            mention_bar: [136, 192, 208],
            mention_pill: [70, 96, 112],
            mention_text: [200, 232, 240],
            green: [163, 190, 140],
            yellow: [235, 203, 139],
            red: [191, 97, 106],
            ..Theme::dark()
        }
    }

    /// Soft plum with pink highlights.
    pub fn sakura() -> Theme {
        Theme {
            name: "Sakura".into(),
            rail: [30, 22, 30],
            sidebar: [41, 31, 41],
            account: [35, 26, 35],
            chat: [49, 37, 49],
            input: [62, 48, 62],
            hover: [58, 44, 58],
            selected: [76, 56, 74],
            message_hover: [54, 41, 54],
            floating: [24, 18, 24],
            text: [240, 222, 232],
            header: [252, 238, 246],
            secondary: [214, 186, 204],
            muted: [180, 150, 170],
            channel: [160, 130, 150],
            divider: [80, 60, 78],
            code_bg: [36, 27, 36],
            accent: [240, 128, 176],
            link: [255, 160, 205],
            mention_row: [76, 48, 64],
            mention_bar: [240, 128, 176],
            mention_pill: [100, 52, 78],
            mention_text: [255, 205, 228],
            ..Theme::dark()
        }
    }

    /// Deep greens, easy on the eyes.
    pub fn forest() -> Theme {
        Theme {
            name: "Forest".into(),
            rail: [17, 24, 20],
            sidebar: [25, 34, 29],
            account: [21, 29, 25],
            chat: [31, 42, 36],
            input: [42, 55, 48],
            hover: [38, 51, 44],
            selected: [50, 67, 57],
            message_hover: [35, 47, 40],
            floating: [14, 20, 17],
            text: [218, 232, 222],
            header: [236, 246, 238],
            secondary: [180, 204, 188],
            muted: [140, 168, 150],
            channel: [122, 150, 132],
            divider: [52, 70, 60],
            code_bg: [22, 30, 26],
            accent: [76, 186, 120],
            link: [110, 210, 170],
            mention_row: [52, 62, 40],
            mention_bar: [200, 200, 90],
            mention_pill: [40, 86, 60],
            mention_text: [190, 240, 210],
            ..Theme::dark()
        }
    }

    /// Neon purple night, retro-wave style.
    pub fn synthwave() -> Theme {
        Theme {
            name: "Synthwave".into(),
            rail: [20, 12, 36],
            sidebar: [30, 18, 52],
            account: [25, 15, 44],
            chat: [38, 23, 64],
            input: [52, 33, 84],
            hover: [48, 30, 78],
            selected: [66, 40, 104],
            message_hover: [43, 27, 72],
            floating: [16, 9, 30],
            text: [236, 224, 255],
            header: [255, 246, 255],
            secondary: [206, 186, 240],
            muted: [168, 146, 210],
            channel: [150, 126, 196],
            divider: [72, 46, 112],
            code_bg: [24, 14, 42],
            accent: [255, 64, 182],
            link: [64, 224, 255],
            mention_row: [76, 34, 86],
            mention_bar: [255, 64, 182],
            mention_pill: [96, 36, 110],
            mention_text: [255, 196, 236],
            green: [64, 255, 170],
            yellow: [255, 220, 80],
            ..Theme::dark()
        }
    }

    /// Coffee browns and cream.
    pub fn mocha() -> Theme {
        Theme {
            name: "Mocha".into(),
            rail: [28, 23, 20],
            sidebar: [39, 33, 29],
            account: [33, 28, 24],
            chat: [47, 40, 35],
            input: [60, 51, 45],
            hover: [56, 48, 42],
            selected: [72, 61, 53],
            message_hover: [52, 44, 39],
            floating: [23, 19, 16],
            text: [236, 226, 214],
            header: [248, 240, 230],
            secondary: [206, 190, 172],
            muted: [170, 152, 134],
            channel: [152, 134, 118],
            divider: [74, 63, 55],
            code_bg: [34, 28, 24],
            accent: [196, 148, 102],
            link: [226, 186, 140],
            mention_row: [70, 56, 40],
            mention_bar: [226, 170, 90],
            mention_pill: [88, 66, 48],
            mention_text: [250, 222, 190],
            ..Theme::dark()
        }
    }

    /// Dark slate cards floating on a darker window, with a teal accent.
    pub fn nightfall() -> Theme {
        Theme {
            name: "Nightfall".into(),
            rail: [12, 14, 19],
            sidebar: [20, 23, 30],
            account: [20, 23, 30],
            chat: [23, 26, 34],
            input: [32, 36, 46],
            hover: [31, 35, 45],
            selected: [39, 45, 58],
            message_hover: [27, 31, 40],
            floating: [16, 18, 24],
            text: [221, 226, 234],
            header: [244, 246, 250],
            secondary: [174, 183, 198],
            muted: [136, 146, 162],
            channel: [126, 136, 152],
            accent: [38, 194, 184],
            link: [88, 196, 240],
            divider: [38, 43, 55],
            code_bg: [16, 18, 24],
            mention_row: [24, 50, 53],
            mention_bar: [38, 194, 184],
            mention_pill: [22, 72, 74],
            mention_text: [168, 238, 230],
            panels: true,
            window: [12, 14, 19],
            border: [36, 41, 53],
            window_dots: true,
            ..Theme::dark()
        }
    }

    pub fn presets() -> Vec<Theme> {
        vec![
            Theme::light(),
            Theme::ash(),
            Theme::dark(),
            Theme::onyx(),
            Theme::nightfall(),
            Theme::midnight_ink(),
            Theme::ember(),
            Theme::glacier(),
            Theme::sakura(),
            Theme::forest(),
            Theme::synthwave(),
            Theme::mocha(),
        ]
    }
}

/// Resolved `Color32`s for fast drawing.
#[derive(Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub rail: Color32,
    pub sidebar: Color32,
    pub account: Color32,
    pub chat: Color32,
    pub input: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub message_hover: Color32,
    pub floating: Color32,
    pub text: Color32,
    pub header: Color32,
    pub secondary: Color32,
    pub muted: Color32,
    pub channel: Color32,
    pub accent: Color32,
    pub link: Color32,
    pub divider: Color32,
    pub code_bg: Color32,
    pub mention_row: Color32,
    pub mention_bar: Color32,
    pub mention_pill: Color32,
    pub mention_text: Color32,
    pub green: Color32,
    pub yellow: Color32,
    pub red: Color32,
    pub grey: Color32,
    pub panels: bool,
    pub window: Color32,
    pub border: Color32,
    pub window_dots: bool,
}

const fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl Palette {
    /// Empty server tiles: a step lighter than the server list when the list
    /// and the sidebar share one colour, as in Discord's themes.
    pub fn tile(&self) -> Color32 {
        if self.rail == self.sidebar { self.hover } else { self.sidebar }
    }

    pub fn from_theme(t: &Theme) -> Palette {
        Palette {
            light: t.light,
            rail: rgb(t.rail),
            sidebar: rgb(t.sidebar),
            account: rgb(t.account),
            chat: rgb(t.chat),
            input: rgb(t.input),
            hover: rgb(t.hover),
            selected: rgb(t.selected),
            message_hover: rgb(t.message_hover),
            floating: rgb(t.floating),
            text: rgb(t.text),
            header: rgb(t.header),
            secondary: rgb(t.secondary),
            muted: rgb(t.muted),
            channel: rgb(t.channel),
            accent: rgb(t.accent),
            link: rgb(t.link),
            divider: rgb(t.divider),
            code_bg: rgb(t.code_bg),
            mention_row: rgb(t.mention_row),
            mention_bar: rgb(t.mention_bar),
            mention_pill: rgb(t.mention_pill),
            mention_text: rgb(t.mention_text),
            green: rgb(t.green),
            yellow: rgb(t.yellow),
            red: rgb(t.red),
            grey: rgb(t.grey),
            panels: t.panels,
            // Without cards the "window" is just the server list colour.
            window: if t.panels { rgb(t.window) } else { rgb(t.rail) },
            border: rgb(t.border),
            window_dots: t.window_dots,
        }
    }
}

static PALETTE: LazyLock<RwLock<Palette>> = LazyLock::new(|| RwLock::new(Palette::from_theme(&Theme::dark())));

/// The active colours.
pub fn p() -> Palette {
    *PALETTE.read().unwrap()
}

/// Switch the whole app to a theme.
pub fn apply(ctx: &egui::Context, t: &Theme) {
    let pal = Palette::from_theme(t);
    *PALETTE.write().unwrap() = pal;

    let mut v = if t.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = pal.chat;
    v.window_fill = pal.floating;
    v.window_stroke = Stroke::NONE;
    v.extreme_bg_color = pal.input;
    v.faint_bg_color = pal.hover;
    v.override_text_color = Some(pal.text);
    v.hyperlink_color = pal.link;
    v.selection.bg_fill = pal.accent.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0, pal.header);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.divider);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.bg_stroke = Stroke::NONE;
        w.corner_radius = 4.into();
    }
    v.widgets.inactive.weak_bg_fill = pal.input;
    v.widgets.inactive.bg_fill = pal.input;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.secondary);
    v.widgets.hovered.weak_bg_fill = pal.selected;
    v.widgets.hovered.bg_fill = pal.selected;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.header);
    v.widgets.active.weak_bg_fill = pal.selected;
    v.widgets.active.bg_fill = pal.accent;
    v.widgets.active.fg_stroke = Stroke::new(1.0, pal.header);
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 16, spread: 0, color: Color32::from_black_alpha(90) };
    v.window_shadow = v.popup_shadow;
    v.menu_corner_radius = 4.into();
    v.window_corner_radius = 8.into();
    ctx.set_visuals(v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_matches_discord() {
        let t = Theme::dark();
        assert_eq!(t.rail, [0x12, 0x12, 0x14]);
        assert_eq!(t.chat, [0x1a, 0x1a, 0x1e]);
        assert_eq!(t.account, [0x20, 0x20, 0x24]);
        // #97979f at 12.2% over #121214
        assert_eq!(t.hover, [34, 34, 37]);
    }

    #[test]
    fn preset_names_are_unique() {
        let names: Vec<String> = Theme::presets().into_iter().map(|t| t.name).collect();
        let set: std::collections::HashSet<&String> = names.iter().collect();
        assert_eq!(set.len(), names.len());
        assert!(names.contains(&"Dark".to_owned()));
    }
}

// ---------------------------------------------------------------------------
// BetterDiscord themes
// ---------------------------------------------------------------------------

/// Read one CSS colour: `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`/`rgba()`, or
/// bare `r, g, b`. Anything that depends on other variables is `None`.
pub fn css_colour(value: &str) -> Option<Rgb> {
    let v = value.trim().trim_end_matches("!important").trim();
    if let Some(hex) = v.strip_prefix('#') {
        let d: Option<Vec<u8>> = hex.chars().map(|c| c.to_digit(16).map(|n| n as u8)).collect();
        let d = d?;
        return match d.len() {
            3 | 4 => Some([d[0] * 17, d[1] * 17, d[2] * 17]),
            6 | 8 => Some([d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5]]),
            _ => None,
        };
    }
    let inner = match v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        Some(rest) => rest.strip_suffix(')')?,
        None => v,
    };
    let parts: Vec<&str> = inner.split([',', ' ', '/']).filter(|s| !s.is_empty()).collect();
    if parts.len() < 3 {
        return None;
    }
    let n = |s: &str| s.parse::<f32>().ok().filter(|x| (0.0..=255.0).contains(x)).map(|x| x.round() as u8);
    Some([n(parts[0])?, n(parts[1])?, n(parts[2])?])
}

/// Make a Ferrocord theme from a BetterDiscord `.theme.css` file by reading
/// the colour variables it sets. Colours it doesn't set stay as in `base`.
/// Returns the theme and how many colours were taken, or `None` if the file
/// sets none we understand (many themes only restyle Discord's own web page).
pub fn from_betterdiscord(css: &str, base: &Theme) -> Option<(Theme, usize)> {
    let mut t = base.clone();
    let name = css
        .lines()
        .find_map(|l| l.trim().trim_start_matches(['*', '/', ' ']).strip_prefix("@name"))
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Imported theme".to_owned());
    t.name = name;
    let mut taken = std::collections::HashSet::new();
    for decl in css.split([';', '{', '}']) {
        let Some((key, value)) = decl.split_once(':') else { continue };
        let key = key.trim();
        // Later mentions of a variable (light-mode blocks and so on) don't override the first.
        let Some(colour) = css_colour(value) else { continue };
        let slot: &mut Rgb = match key {
            "--background-primary" => &mut t.chat,
            "--background-secondary" => &mut t.sidebar,
            "--background-secondary-alt" => &mut t.account,
            "--background-tertiary" => &mut t.rail,
            "--background-floating" => &mut t.floating,
            "--channeltextarea-background" => &mut t.input,
            "--background-modifier-hover" => &mut t.hover,
            "--background-modifier-selected" => &mut t.selected,
            "--background-message-hover" => &mut t.message_hover,
            "--text-normal" => &mut t.text,
            "--header-primary" => &mut t.header,
            "--header-secondary" => &mut t.secondary,
            "--text-muted" => &mut t.muted,
            "--channels-default" => &mut t.channel,
            "--text-link" => &mut t.link,
            "--brand-experiment" | "--brand-500" | "--accentcolor" | "--accent-color" => &mut t.accent,
            _ => continue,
        };
        if taken.insert(key.to_owned()) {
            *slot = colour;
        }
    }
    if taken.is_empty() {
        return None;
    }
    let lum = |c: Rgb| 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
    t.light = lum(t.chat) > 140.0;
    Some((t, taken.len()))
}

#[cfg(test)]
mod betterdiscord_tests {
    use super::*;

    #[test]
    fn colours_in_every_spelling() {
        assert_eq!(css_colour("#fff"), Some([255, 255, 255]));
        assert_eq!(css_colour(" #1e1f22 "), Some([30, 31, 34]));
        assert_eq!(css_colour("#1e1f22cc"), Some([30, 31, 34]));
        assert_eq!(css_colour("rgb(10, 20, 30)"), Some([10, 20, 30]));
        assert_eq!(css_colour("rgba(10 20 30 / 0.5)"), Some([10, 20, 30]));
        assert_eq!(css_colour("88, 101, 242"), Some([88, 101, 242]));
        assert_eq!(css_colour("var(--other)"), None);
        assert_eq!(css_colour("hsl(calc(var(--h) * 1), 10%, 20%)"), None);
    }

    #[test]
    fn a_theme_file_becomes_a_theme() {
        let css = "/**\n * @name Midnight Test\n * @author someone\n */\n.theme-dark {\n  --background-primary: #101014;\n  --background-secondary: rgb(20, 20, 26);\n  --text-normal: #ddd;\n  --brand-experiment: #ff8800;\n  --background-primary: #ffffff;\n  --unknown-thing: #123456;\n}";
        let (t, n) = from_betterdiscord(css, &Theme::dark()).unwrap();
        assert_eq!(t.name, "Midnight Test");
        assert_eq!(n, 4);
        assert_eq!(t.chat, [16, 16, 20]);
        assert_eq!(t.sidebar, [20, 20, 26]);
        assert_eq!(t.accent, [255, 136, 0]);
        assert!(!t.light);
        assert_eq!(t.muted, Theme::dark().muted);
    }

    #[test]
    fn a_file_with_no_colours_is_refused() {
        assert!(from_betterdiscord(".chat { display: none; }", &Theme::dark()).is_none());
    }
}

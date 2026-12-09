//! Colour themes. "Dark" mirrors Discord's own dark layout colours; the rest are
//! Ferrocord originals. Users can also edit any theme and save their own.

use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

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

impl Default for Theme {
    fn default() -> Self {
        Theme::dark()
    }
}

impl Theme {
    /// Discord-style dark.
    pub fn dark() -> Theme {
        Theme {
            name: "Dark".into(),
            light: false,
            rail: [30, 31, 34],
            sidebar: [43, 45, 49],
            account: [35, 36, 40],
            chat: [49, 51, 56],
            input: [56, 58, 64],
            hover: [53, 55, 60],
            selected: [64, 66, 73],
            message_hover: [46, 48, 53],
            floating: [17, 18, 20],
            text: [219, 222, 225],
            header: [242, 243, 245],
            secondary: [181, 186, 193],
            muted: [148, 155, 164],
            channel: [128, 132, 142],
            accent: [88, 101, 242],
            link: [0, 168, 252],
            divider: [63, 65, 71],
            code_bg: [43, 45, 49],
            mention_row: [68, 62, 48],
            mention_bar: [240, 178, 50],
            mention_pill: [60, 66, 112],
            mention_text: [201, 205, 251],
            green: [35, 165, 90],
            yellow: [240, 178, 50],
            red: [242, 63, 67],
            grey: [128, 132, 142],
            panels: false,
            window: [30, 31, 34],
            border: [63, 65, 71],
            window_dots: false,
        }
    }

    /// Discord-style light.
    pub fn light() -> Theme {
        Theme {
            name: "Light".into(),
            light: true,
            rail: [227, 229, 232],
            sidebar: [242, 243, 245],
            account: [235, 237, 239],
            chat: [255, 255, 255],
            input: [235, 237, 239],
            hover: [230, 232, 235],
            selected: [212, 215, 220],
            message_hover: [246, 246, 247],
            floating: [255, 255, 255],
            text: [49, 51, 56],
            header: [6, 6, 7],
            secondary: [78, 80, 88],
            muted: [92, 94, 102],
            channel: [92, 94, 102],
            accent: [88, 101, 242],
            link: [0, 103, 224],
            divider: [225, 226, 228],
            code_bg: [242, 243, 245],
            mention_row: [252, 245, 230],
            mention_bar: [240, 178, 50],
            mention_pill: [222, 224, 252],
            mention_text: [80, 92, 220],
            green: [35, 165, 90],
            yellow: [240, 178, 50],
            red: [218, 55, 60],
            grey: [128, 132, 142],
            panels: false,
            window: [227, 229, 232],
            border: [216, 218, 222],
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
            Theme::dark(),
            Theme::light(),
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
    pub const fn from_theme_const(t: &ThemeConst) -> Palette {
        Palette {
            light: false,
            rail: rgb(t.0),
            sidebar: rgb(t.1),
            account: rgb(t.2),
            chat: rgb(t.3),
            input: rgb(t.4),
            hover: rgb(t.5),
            selected: rgb(t.6),
            message_hover: rgb(t.7),
            floating: rgb(t.8),
            text: rgb(t.9),
            header: rgb(t.10),
            secondary: rgb(t.11),
            muted: rgb(t.12),
            channel: rgb(t.13),
            accent: rgb(t.14),
            link: rgb(t.15),
            divider: rgb(t.16),
            code_bg: rgb(t.17),
            mention_row: rgb(t.18),
            mention_bar: rgb(t.19),
            mention_pill: rgb(t.20),
            mention_text: rgb(t.21),
            green: rgb(t.22),
            yellow: rgb(t.23),
            red: rgb(t.24),
            grey: rgb(t.25),
            panels: false,
            window: rgb(t.0),
            border: rgb(t.16),
            window_dots: false,
        }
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

/// Tuple form of the dark theme so the global palette can start const.
pub type ThemeConst = (
    Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb,
    Rgb, Rgb, Rgb, Rgb, Rgb, Rgb, Rgb,
);

const DARK_CONST: ThemeConst = (
    [30, 31, 34], [43, 45, 49], [35, 36, 40], [49, 51, 56], [56, 58, 64], [53, 55, 60], [64, 66, 73],
    [46, 48, 53], [17, 18, 20], [219, 222, 225], [242, 243, 245], [181, 186, 193], [148, 155, 164],
    [128, 132, 142], [88, 101, 242], [0, 168, 252], [63, 65, 71], [43, 45, 49], [68, 62, 48],
    [240, 178, 50], [60, 66, 112], [201, 205, 251], [35, 165, 90], [240, 178, 50], [242, 63, 67],
    [128, 132, 142],
);

static PALETTE: RwLock<Palette> = RwLock::new(Palette::from_theme_const(&DARK_CONST));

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

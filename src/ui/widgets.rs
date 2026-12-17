//! Shared drawing helpers: fonts, avatars, status dots, badges, switches, time formatting.

use super::icons::{self, Icon};
use crate::theme::p;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2,
    pos2, text::LayoutJob, vec2,
};

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

/// Semibold: names, channel names, buttons.
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

/// Bold: headings.
pub fn heavy() -> FontFamily {
    FontFamily::Name("heavy".into())
}

pub fn f(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn fm(size: f32) -> FontId {
    FontId::new(size, medium())
}
pub fn fh(size: f32) -> FontId {
    FontId::new(size, heavy())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // System fonts are memory-mapped rather than read in, so the big
    // Chinese / Japanese / Korean fonts (15-20 MB each) cost almost nothing
    // until a character from them is actually drawn.
    let mut load = |name: &str, file: &str| -> bool {
        let path = format!("C:/Windows/Fonts/{file}");
        let Ok(f) = std::fs::File::open(path) else { return false };
        // SAFETY: Windows' font files don't change while we run.
        let Ok(map) = (unsafe { memmap2::Mmap::map(&f) }) else { return false };
        fonts.font_data.insert(name.to_owned(), egui::FontData::from_blob(std::sync::Arc::new(map), 0).into());
        true
    };
    let reg = load("ui", "segoeui.ttf");
    let semi = load("ui-semibold", "seguisb.ttf");
    let bold = load("ui-bold", "segoeuib.ttf");
    let sym = load("ui-symbols", "seguisym.ttf");
    let emoji = load("ui-emoji", "seguiemj.ttf");
    // Chinese first (it also has kana), then Japanese, Korean and Indic scripts.
    let extra: Vec<&str> = [("ui-zh", "msyh.ttc"), ("ui-ja", "YuGothM.ttc"), ("ui-ko", "malgun.ttf"), ("ui-indic", "Nirmala.ttc")]
        .into_iter()
        .filter(|(name, file)| load(name, file))
        .map(|(name, _)| name)
        .collect();
    let mono = load("ui-mono", "consola.ttf");

    let base: Vec<String> = fonts.families[&FontFamily::Proportional].clone();
    let mut fallbacks = Vec::new();
    if sym {
        fallbacks.push("ui-symbols".to_owned());
    }
    if emoji {
        fallbacks.push("ui-emoji".to_owned());
    }
    fallbacks.extend(extra.iter().map(|s| s.to_string()));
    let family = |first: &[(&str, bool)]| -> Vec<String> {
        let mut v: Vec<String> = first.iter().filter(|(_, ok)| *ok).map(|(n, _)| n.to_string()).collect();
        v.extend(base.iter().cloned());
        v.extend(fallbacks.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, family(&[("ui", reg)]));
    fonts.families.insert(medium(), family(&[("ui-semibold", semi), ("ui", reg)]));
    fonts.families.insert(heavy(), family(&[("ui-bold", bold), ("ui", reg)]));
    if mono {
        let mut m = vec!["ui-mono".to_owned()];
        m.extend(fonts.families[&FontFamily::Monospace].iter().cloned());
        m.extend(fallbacks.iter().cloned());
        fonts.families.insert(FontFamily::Monospace, m);
    }
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------

pub fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Stable, readable colour from a user ID (IrcColors).
pub fn irc_color(id: &str) -> Color32 {
    let mut h: u32 = 2166136261;
    for b in id.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    let hue = (h % 360) as f32 / 360.0;
    let light = if p().light { 0.38 } else { 0.70 };
    egui::ecolor::Hsva::from(egui::ecolor::HsvaGamma { h: hue, s: 0.55, v: light + 0.15, a: 1.0 }).into()
}

/// Discord's see-through grey, used for hovers, pills and quiet buttons.
pub fn tint(alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(0x97, 0x97, 0x9f, (alpha * 255.0).round() as u8)
}

pub fn status_color(status: &str) -> Color32 {
    let pal = p();
    match status {
        "online" => pal.green,
        "idle" => pal.yellow,
        "dnd" => pal.red,
        "streaming" => Color32::from_rgb(89, 54, 149),
        _ => pal.grey,
    }
}

pub fn status_label(status: &str) -> &'static str {
    match status {
        "online" => "Online",
        "idle" => "Idle",
        "dnd" => "Do Not Disturb",
        "invisible" => "Invisible",
        _ => "Offline",
    }
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// Paint single-line text, cut with "…" to fit `max_w`. Returns the width used.
pub fn text_fit(painter: &Painter, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    if text.chars().any(|c| (c as u32) >= 0x203C && is_emoji_char(c)) {
        return text_fit_emoji(painter, pos, align, text, font, color, max_w);
    }
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.ctx().fonts_mut(|f| f.layout_job(job));
    let w = galley.size().x;
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    w
}

/// Em space: as wide as the font is tall, so it reserves a square for an emoji picture.
const EMOJI_SLOT: char = '\u{2003}';

/// `text_fit` for text with emoji in it: the emoji are drawn as colour
/// pictures (like Discord) instead of the font's flat outlines.
fn text_fit_emoji(painter: &Painter, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    let size = (font.size * 1.15).round();
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let mut urls = Vec::new();
    for (is_emoji, part) in split_emoji(text) {
        if is_emoji {
            urls.push(twemoji_url(part));
            let fmt = egui::TextFormat { font_id: FontId::new(size, font.family.clone()), color: Color32::TRANSPARENT, valign: egui::Align::Center, ..Default::default() };
            job.append(&EMOJI_SLOT.to_string(), 0.0, fmt);
        } else {
            let clean = part.replace(EMOJI_SLOT, " ");
            job.append(&clean, 0.0, egui::TextFormat { font_id: font.clone(), color, valign: egui::Align::Center, ..Default::default() });
        }
    }
    let galley = painter.ctx().fonts_mut(|f| f.layout_job(job));
    let w = galley.size().x;
    let rect = align.anchor_size(pos, galley.size());
    let mut k = 0;
    for row in &galley.rows {
        for g in &row.glyphs {
            if g.chr == EMOJI_SLOT {
                if let Some(url) = urls.get(k) {
                    let c = pos2(rect.min.x + row.pos.x + g.pos.x + g.advance_width / 2.0, rect.min.y + row.pos.y + row.size.y / 2.0);
                    paint_url(painter, url, Rect::from_center_size(c, Vec2::splat(size)));
                }
                k += 1;
            }
        }
    }
    painter.galley(rect.min, galley, color);
    w
}

pub fn text_width(ctx: &egui::Context, text: &str, font: FontId) -> f32 {
    ctx.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, Color32::WHITE).size().x)
}

// ---------------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------------

pub fn parse_time(ts: &str) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::parse_from_rfc3339(ts).ok().map(|t| t.with_timezone(&chrono::Local))
}

pub fn local_day(ts: &str) -> Option<chrono::NaiveDate> {
    parse_time(ts).map(|t| t.date_naive())
}

pub fn minutes_between(a: &str, b: &str) -> i64 {
    match (parse_time(a), parse_time(b)) {
        (Some(a), Some(b)) => (b - a).num_minutes().abs(),
        _ => i64::MAX,
    }
}

/// "Today at 4:20 PM", "Yesterday at …", or "12/08/2026 4:20 PM".
pub fn format_stamp(ts: &str) -> String {
    let Some(t) = parse_time(ts) else { return String::new() };
    let today = chrono::Local::now().date_naive();
    let time = t.format("%-I:%M %p");
    if t.date_naive() == today {
        time.to_string()
    } else if Some(t.date_naive()) == today.pred_opt() {
        format!("Yesterday at {time}")
    } else {
        format!("{}, {time}", t.format("%-m/%-d/%y"))
    }
}

pub fn short_time(ts: &str) -> String {
    parse_time(ts).map(|t| t.format("%-I:%M %p").to_string()).unwrap_or_default()
}

pub fn long_date(ts: &str) -> String {
    parse_time(ts).map(|t| t.format("%B %-d, %Y").to_string()).unwrap_or_default()
}

/// "in 3 days" / "2 hours ago". `floor` = DontRoundMyTimestamps.
pub fn relative(secs: i64, floor: bool) -> String {
    let now = chrono::Utc::now().timestamp();
    let diff = secs - now;
    let a = diff.unsigned_abs() as f64;
    let units: [(f64, &str); 6] =
        [(31_557_600.0, "year"), (2_629_800.0, "month"), (86_400.0, "day"), (3_600.0, "hour"), (60.0, "minute"), (1.0, "second")];
    let (size, name) = units.iter().copied().find(|(s, _)| a >= *s).unwrap_or((1.0, "second"));
    let v = a / size;
    let n = if floor { v.floor() } else { v.round() } as i64;
    let plural = if n == 1 { "" } else { "s" };
    if diff >= 0 { format!("in {n} {name}{plural}") } else { format!("{n} {name}{plural} ago") }
}

pub fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1_048_576.0 {
        format!("{:.2} MB", b / 1_048_576.0)
    } else if b >= 1024.0 {
        format!("{:.2} KB", b / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

// ---------------------------------------------------------------------------
// Avatars, icons, status
// ---------------------------------------------------------------------------

/// An image from a URL clipped to a rounded rect, or `fallback` initials on a tile.
pub fn paint_image(ui: &Ui, rect: Rect, radius: f32, url: Option<&str>, fallback: &str, tile: Color32) {
    match url {
        Some(url) => {
            ui.painter().rect_filled(rect, radius, tile);
            egui::Image::new(url).corner_radius(radius).paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, radius, tile);
            let initials: String = fallback.chars().filter(|ch| !ch.is_whitespace()).take(3).collect();
            let size = if initials.chars().count() > 2 { rect.height() * 0.27 } else { rect.height() * 0.36 };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, initials, fm(size), p().header);
        }
    }
}

/// Discord-style status marker. `ring` is the background it sits on.
/// `plain` (ColorSighted) draws plain dots instead of the moon / minus / ring shapes.
pub fn status_dot(painter: &Painter, center: Pos2, r: f32, status: &str, ring: Color32, plain: bool, mobile: bool) {
    let col = status_color(status);
    if mobile && status == "online" {
        // Little phone shape.
        let body = Rect::from_center_size(center, vec2(r * 1.3, r * 2.0));
        painter.rect_filled(body.expand(r * 0.45), r * 0.6, ring);
        painter.rect_filled(body, r * 0.3, col);
        painter.rect_filled(Rect::from_center_size(body.center() - vec2(0.0, r * 0.15), vec2(r * 0.85, r * 1.15)), 1.0, ring);
        return;
    }
    painter.circle_filled(center, r + r * 0.55, ring);
    painter.circle_filled(center, r, col);
    if plain {
        return;
    }
    match status {
        "idle" => {
            painter.circle_filled(center - vec2(r * 0.5, r * 0.5), r * 0.62, ring);
        }
        "dnd" => {
            painter.rect_filled(Rect::from_center_size(center, vec2(r * 1.25, r * 0.5)), r * 0.25, ring);
        }
        "online" | "streaming" => {}
        _ => {
            painter.circle_filled(center, r * 0.45, ring);
        }
    }
}

/// Avatar with an optional status dot (bottom-right), like everywhere in Discord.
pub fn avatar(ui: &Ui, rect: Rect, url: &str, name: &str, status: Option<(&str, bool)>, ring: Color32, plain: bool) {
    let d = rect.width();
    paint_image(ui, rect, d / 2.0, Some(url), name, p().selected);
    if let Some((s, mobile)) = status {
        let r = (d * 0.16).max(4.0);
        let c = rect.right_bottom() - vec2(r * 0.85, r * 0.85);
        status_dot(ui.painter(), c, r, s, ring, plain, mobile);
    }
}

/// Red pill with a number, centred on `center`.
pub fn badge(painter: &Painter, center: Pos2, count: u32, ring: Option<Color32>) {
    let text = if count > 99 { "99+".to_owned() } else { count.to_string() };
    let w = 16.0f32.max(9.0 + text.len() as f32 * 6.5);
    let r = Rect::from_center_size(center, vec2(w, 16.0));
    if let Some(ring) = ring {
        painter.rect_filled(r.expand(3.0), 11.0, ring);
    }
    painter.rect_filled(r, 8.0, p().red);
    painter.text(center + vec2(0.0, 0.5), Align2::CENTER_CENTER, text, fh(11.5), Color32::WHITE);
}

/// White unread / selected pill on the left edge of the server list.
pub fn rail_pill(painter: &Painter, left: f32, cy: f32, h: f32) {
    if h <= 0.5 {
        return;
    }
    painter.rect_filled(
        Rect::from_min_size(pos2(left, cy - h / 2.0), vec2(4.0, h)),
        CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 },
        p().header,
    );
}

/// Small coloured tag such as "BOT" or "APP".
pub fn tag(painter: &Painter, left_center: Pos2, text: &str) -> f32 {
    let w = text_width(painter.ctx(), text, fm(10.0)) + 8.0;
    let r = Rect::from_min_size(left_center - vec2(0.0, 8.0), vec2(w, 15.0));
    painter.rect_filled(r, 4.0, p().accent);
    painter.text(r.center() + vec2(0.0, 0.5), Align2::CENTER_CENTER, text, fm(10.0), Color32::WHITE);
    w
}

/// Square icon button with hover background and tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, tip: &str, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let pal = p();
    let col = if active {
        pal.header
    } else if resp.hovered() {
        pal.text
    } else {
        pal.muted
    };
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.75));
    icons::paint(ui.painter(), inner, icon, col);
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}

/// Icon button with a rounded hover background (message hover bar, account panel).
pub fn icon_button_bg(ui: &mut Ui, icon: Icon, size: f32, tip: &str, color: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let pal = p();
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, pal.hover);
    }
    let col = color.unwrap_or(if resp.hovered() { pal.header } else { pal.secondary });
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(size * 0.62)), icon, col);
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}

/// Discord-style checkbox: a rounded square that fills with the accent colour.
pub fn check(ui: &mut Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> Response {
    let pal = p();
    let wrap = (ui.available_width() - 30.0).max(40.0);
    let galley = text.into().into_galley(ui, Some(egui::TextWrapMode::Wrap), wrap, egui::TextStyle::Body);
    let size = vec2(30.0 + galley.size().x, galley.size().y.max(22.0));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let b = Rect::from_min_size(pos2(rect.left(), rect.center().y - 11.0), Vec2::splat(22.0));
    let hover = resp.hovered();
    if *on {
        ui.painter().rect_filled(b, 6.0, if hover { pal.accent.gamma_multiply(0.85) } else { pal.accent });
        let pts = vec![pos2(b.left() + 5.5, b.center().y + 0.5), pos2(b.left() + 9.5, b.bottom() - 6.0), pos2(b.right() - 5.0, b.top() + 6.5)];
        ui.painter().add(egui::Shape::line(pts, Stroke::new(2.2, Color32::WHITE)));
    } else {
        ui.painter().rect_stroke(b.shrink(0.75), 6.0, Stroke::new(1.5, if hover { pal.text } else { pal.muted }), egui::StrokeKind::Inside);
    }
    ui.painter().galley(pos2(rect.left() + 30.0, rect.center().y - galley.size().y / 2.0), galley, pal.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Discord-style on/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let pal = p();
    let bg = if *on { pal.green } else { pal.grey };
    ui.painter().rect_filled(rect, 12.0, bg);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    let ic = Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(11.0));
    icons::paint(ui.painter(), ic, if *on { Icon::Check } else { Icon::Close }, bg);
    resp
}

/// Filled Discord-style button.
pub fn button(ui: &mut Ui, text: &str, fill: Color32, min_w: f32) -> Response {
    let w = text_width(ui.ctx(), text, fm(14.0)) + 32.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(min_w), 32.0), Sense::click());
    let col = if resp.hovered() { fill.gamma_multiply(0.85) } else { fill };
    ui.painter().rect_filled(rect, 8.0, col);
    if fill == p().input {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, p().border), egui::StrokeKind::Inside);
    }
    let fg = if fill == Color32::TRANSPARENT || fill == p().input { p().header } else { Color32::WHITE };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, fm(14.0), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A button as wide as its window, 40 high.
pub fn wide_button(ui: &mut Ui, text: &str, fill: Color32, width: f32, on: bool) -> Response {
    let pal = p();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), if on { Sense::click() } else { Sense::hover() });
    let plain = fill == pal.input || fill == Color32::TRANSPARENT;
    let col = if !on { fill.gamma_multiply(0.5) } else if resp.hovered() && plain { pal.hover } else if resp.hovered() { fill.gamma_multiply(0.85) } else { fill };
    ui.painter().rect_filled(rect, 8.0, col);
    if fill == pal.input {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, fm(16.0), if plain { pal.header } else { Color32::WHITE });
    if on { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Equal buttons filling one row. Gives the index of the clicked one.
pub fn button_row(ui: &mut Ui, width: f32, buttons: &[(&str, Color32)]) -> Option<usize> {
    let mut out = None;
    let w = (width - 8.0 * (buttons.len() as f32 - 1.0)) / buttons.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (i, (label, fill)) in buttons.iter().enumerate() {
            if wide_button(ui, label, *fill, w, true).clicked() {
                out = Some(i);
            }
        }
    });
    out
}

/// Label above a form field, with a red star when it must be filled in.
pub fn form_label(ui: &mut Ui, text: &str, required: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(egui::RichText::new(text).font(fm(16.0)).color(p().header));
        if required {
            ui.label(egui::RichText::new("*").font(fm(16.0)).color(p().red));
        }
    });
    ui.add_space(8.0);
}

/// One-line text box with Discord's form look.
pub fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let pal = p();
    let frame = egui::Frame::new().fill(pal.input).corner_radius(8).stroke(Stroke::new(1.0, pal.border)).inner_margin(egui::Margin::symmetric(11, 9));
    let te = egui::TextEdit::singleline(text).font(f(16.0)).desired_width(width - 24.0).frame(frame);
    ui.add(te.hint_text(egui::RichText::new(hint).color(pal.muted).font(f(16.0))))
}

/// Text box with a magnifying glass, and a clear button once there's text.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let pal = p();
    let (r, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    ui.painter().rect_filled(r, 8.0, pal.input);
    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), Vec2::splat(18.0)), Icon::Search, pal.secondary);
    let inner = Rect::from_min_max(pos2(r.left() + 36.0, r.top()), pos2(r.right() - 34.0, r.bottom()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let te = egui::TextEdit::singleline(text).font(f(16.0)).desired_width(inner.width()).frame(egui::Frame::NONE).margin(egui::Margin::ZERO);
    let mut resp = child.add(te.hint_text(egui::RichText::new(hint).color(pal.muted).font(f(16.0))));
    if !text.is_empty() {
        let cr = Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), Vec2::splat(24.0));
        let clear = ui.interact(cr, resp.id.with("clear"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        icons::paint(ui.painter(), cr.shrink(4.0), Icon::Close, if clear.hovered() { pal.header } else { pal.secondary });
        if clear.clicked() {
            text.clear();
            resp.mark_changed();
        }
    }
    resp
}

/// 12345 as "12,345".
pub fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "3h ago", "2d ago": how forum posts and threads show their last activity.
pub fn ago(ms: i64) -> String {
    let s = (chrono::Utc::now().timestamp_millis() - ms).max(0) / 1000;
    let units = [(31_536_000, "y"), (2_592_000, "mo"), (86_400, "d"), (3_600, "h"), (60, "m")];
    match units.iter().find(|(size, _)| s >= *size) {
        Some((size, name)) => format!("{}{name} ago", s / size),
        None => "Just now".to_owned(),
    }
}

/// Uppercase section label ("TEXT CHANNELS", "ONLINE — 4").
pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text.to_uppercase()).font(fm(12.0)).color(p().muted));
}

/// Twemoji image for a unicode emoji (Discord draws emoji from the same set).
pub fn twemoji_url(emoji: &str) -> String {
    // Use the fully-qualified form so ZWJ sequences match Twemoji's file names.
    let emoji = emojis::get(emoji).map(|e| e.as_str()).unwrap_or(emoji);
    let has_zwj = emoji.contains('\u{200d}');
    let code: Vec<String> = emoji
        .chars()
        .filter(|c| has_zwj || *c != '\u{fe0f}')
        .map(|c| format!("{:x}", c as u32))
        .collect();
    format!("https://cdn.jsdelivr.net/gh/jdecked/twemoji@17.0.0/assets/72x72/{}.png", code.join("-"))
}

/// If `s` starts with an emoji Discord would draw as a picture, its length in bytes.
pub fn emoji_prefix(s: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    let (_, c) = chars.next()?;
    let u = c as u32;
    // Keycaps: 1️⃣ #️⃣ *️⃣
    if c.is_ascii_digit() || c == '#' || c == '*' {
        let rest = &s[c.len_utf8()..];
        let rest = rest.strip_prefix('\u{fe0f}').unwrap_or(rest);
        return rest.starts_with('\u{20e3}').then(|| s.len() - rest.len() + '\u{20e3}'.len_utf8());
    }
    if !is_emoji_char(c) || matches!(u, 0xFE0F | 0x200D | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F) {
        return None;
    }
    // Gather the longest cluster: ZWJ joins, skin tones, variation selector, flag pairs, tag sequences.
    let mut end = c.len_utf8();
    let mut join = false;
    let ri = (0x1F1E6..=0x1F1FF).contains(&u);
    for (i, n) in s[end..].char_indices() {
        let nu = n as u32;
        let modifier = matches!(nu, 0x1F3FB..=0x1F3FF | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F);
        let flag_pair = ri && (0x1F1E6..=0x1F1FF).contains(&nu) && i == 0;
        if n == '\u{200d}' {
            join = true;
        } else if join || modifier || flag_pair {
            join = false;
        } else {
            break;
        }
        end = c.len_utf8() + i + n.len_utf8();
    }
    let known = |t: &str| emojis::get(t).is_some() || emojis::get(t.trim_end_matches('\u{fe0f}')).is_some();
    // Shrink back until it's a real emoji (e.g. a stray skin tone after a letter-like symbol).
    let mut cut = end;
    loop {
        let t = &s[..cut];
        if known(t) {
            break;
        }
        match t.char_indices().last() {
            Some((i, _)) if i > 0 => cut = i,
            _ => return None,
        }
    }
    let t = &s[..cut];
    // ©, ® and ™ stay text unless explicitly asked to be emoji.
    if matches!(u, 0xA9 | 0xAE | 0x2122) && !t.contains('\u{fe0f}') {
        return None;
    }
    // Keep a trailing variation selector with the emoji.
    if s[cut..].starts_with('\u{fe0f}') {
        cut += 3;
    }
    Some(cut)
}

/// Split text into plain runs and emoji.
pub fn split_emoji(s: &str) -> Vec<(bool, &str)> {
    let mut out: Vec<(bool, &str)> = Vec::new();
    let mut plain_start = 0;
    let mut i = 0;
    while i < s.len() {
        if let Some(n) = emoji_prefix(&s[i..]) {
            if plain_start < i {
                out.push((false, &s[plain_start..i]));
            }
            out.push((true, &s[i..i + n]));
            i += n;
            plain_start = i;
        } else {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    if plain_start < s.len() {
        out.push((false, &s[plain_start..]));
    }
    out
}

/// Draw an image from a URL with only a painter (no `Ui`).
pub fn paint_url(painter: &Painter, url: &str, rect: Rect) {
    if let Ok(egui::load::TexturePoll::Ready { texture }) =
        painter.ctx().try_load_texture(url, egui::TextureOptions::LINEAR, egui::SizeHint::Scale(1.0.into()))
    {
        painter.image(texture.id, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

/// True for strings made only of emoji (and spaces) — those get drawn large.
pub fn is_emoji_char(c: char) -> bool {
    let u = c as u32;
    matches!(u,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF | 0xFE0F | 0x200D | 0x20E3 | 0x1F1E6..=0x1F1FF | 0xE0020..=0xE007F
        | 0x2190..=0x21FF | 0x25A0..=0x25FF | 0x203C | 0x2049 | 0x2139 | 0x2934 | 0x2935 | 0x3030 | 0x303D | 0x3297 | 0x3299)
        || u == 0x00A9
        || u == 0x00AE
        || u == 0x2122
}

/// Split a string into emoji clusters (best effort: joins ZWJ sequences, skin tones, flags, keycaps).
pub fn emoji_clusters(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut join_next = false;
    for c in s.chars() {
        let u = c as u32;
        let modifier = matches!(u, 0x1F3FB..=0x1F3FF | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F);
        let is_ri = (0x1F1E6..=0x1F1FF).contains(&u);
        let prev_single_ri = out.last().is_some_and(|l| {
            let cs: Vec<char> = l.chars().collect();
            cs.len() == 1 && (0x1F1E6..=0x1F1FF).contains(&(cs[0] as u32))
        });
        if c == '\u{200d}' {
            if let Some(l) = out.last_mut() {
                l.push(c);
            }
            join_next = true;
        } else if join_next || modifier || (is_ri && prev_single_ri) {
            match out.last_mut() {
                Some(l) => l.push(c),
                None => out.push(c.to_string()),
            }
            join_next = false;
        } else {
            out.push(c.to_string());
        }
    }
    out
}

/// Horizontal divider line.
pub fn hline(painter: &Painter, x0: f32, x1: f32, y: f32) {
    painter.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.0, p().divider));
}

/// Left-to-right row aligned to the top. Unlike `Ui::horizontal_top` this is safe
/// inside scroll areas, whose available height is infinite.
pub fn row_top<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width().max(0.0);
    ui.allocate_ui_with_layout(vec2(w, 0.0), egui::Layout::left_to_right(egui::Align::Min), add).inner
}

// ---------------------------------------------------------------------------
// Floating panels
// ---------------------------------------------------------------------------

/// Gap between floating panels.
pub const GAP: f32 = 8.0;
/// Corner radius of floating panels.
pub const CARD_R: f32 = 10.0;

/// Round off a panel after its contents are drawn: egui can't clip to a
/// rounded rectangle, so paint the four square corners over in the window
/// colour, then draw the outline.
pub fn card_finish(painter: &Painter, r: Rect) {
    let pal = p();
    let radius = CARD_R;
    let n = 10;
    for (corner, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
        let center = corner + Vec2::new(dx * radius, dy * radius);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(corner, pal.window);
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::FRAC_PI_2;
            mesh.colored_vertex(center - Vec2::new(dx * radius * a.sin(), dy * radius * a.cos()), pal.window);
        }
        for i in 0..n as u32 {
            mesh.add_triangle(0, i + 1, i + 2);
        }
        painter.add(mesh);
    }
    painter.rect_stroke(r, radius, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
}

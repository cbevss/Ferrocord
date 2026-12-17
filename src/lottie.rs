//! Animated (Lottie) stickers. velato reads the file and works out what each
//! frame looks like; this draws those shapes with tiny-skia on a worker thread
//! and keeps one texture per sticker for the UI.

use eframe::egui;
use kurbo::{Affine, PathEl, Shape};
use peniko::color::Srgb;
use peniko::{BlendMode, Compose, GradientKind, Mix};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia as ts;
use velato::model::{ImageAsset, fixed};
use velato::{Composition, RenderSink, Renderer};

pub struct Animation {
    comp: Composition,
}

impl Animation {
    pub fn parse(bytes: &[u8]) -> Option<Animation> {
        let comp = Composition::from_slice(bytes).ok()?;
        (comp.width > 0 && comp.height > 0).then_some(Animation { comp })
    }

    /// How many whole frames one loop has.
    pub fn frames(&self) -> u32 {
        ((self.comp.frames.end - self.comp.frames.start).floor() as u32).max(1)
    }

    pub fn fps(&self) -> f64 {
        if self.comp.frame_rate > 0.0 { self.comp.frame_rate } else { 30.0 }
    }

    /// The frame to show `seconds` into a loop that never ends.
    pub fn frame_at(&self, seconds: f64) -> u32 {
        ((seconds * self.fps()) as u64 % self.frames() as u64) as u32
    }

    /// Draw one frame, scaled to fit a `size` x `size` square. Premultiplied RGBA.
    pub fn render(&self, frame: u32, size: u32) -> Option<Vec<u8>> {
        let size = size.clamp(1, 1024);
        let base = ts::Pixmap::new(size, size)?;
        let (w, h) = (self.comp.width as f64, self.comp.height as f64);
        let scale = (size as f64 / w).min(size as f64 / h);
        let fit = Affine::translate(((size as f64 - w * scale) / 2.0, (size as f64 - h * scale) / 2.0)) * Affine::scale(scale);
        let mut sink = Sink { size, stack: vec![Layer { pix: base, alpha: 1.0, blend: ts::BlendMode::SourceOver, clip: None }] };
        let at = self.comp.frames.start + frame as f64;
        Renderer::new().append(&self.comp, at, fit, 1.0, &mut sink);
        while sink.stack.len() > 1 {
            sink.pop_layer();
        }
        Some(sink.stack.pop()?.pix.take())
    }
}

struct Layer {
    pix: ts::Pixmap,
    alpha: f32,
    blend: ts::BlendMode,
    clip: Option<ts::Mask>,
}

struct Sink {
    size: u32,
    stack: Vec<Layer>,
}

fn transform(a: Affine) -> ts::Transform {
    let c = a.as_coeffs();
    ts::Transform::from_row(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32, c[4] as f32, c[5] as f32)
}

fn path(shape: &impl Shape) -> Option<ts::Path> {
    let mut b = ts::PathBuilder::new();
    for el in shape.path_elements(0.1) {
        match el {
            PathEl::MoveTo(p) => b.move_to(p.x as f32, p.y as f32),
            PathEl::LineTo(p) => b.line_to(p.x as f32, p.y as f32),
            PathEl::QuadTo(a, p) => b.quad_to(a.x as f32, a.y as f32, p.x as f32, p.y as f32),
            PathEl::CurveTo(a, c, p) => b.cubic_to(a.x as f32, a.y as f32, c.x as f32, c.y as f32, p.x as f32, p.y as f32),
            PathEl::ClosePath => b.close(),
        }
    }
    b.finish()
}

fn blend_mode(mode: BlendMode) -> ts::BlendMode {
    match mode.mix {
        Mix::Multiply => return ts::BlendMode::Multiply,
        Mix::Screen => return ts::BlendMode::Screen,
        Mix::Overlay => return ts::BlendMode::Overlay,
        Mix::Darken => return ts::BlendMode::Darken,
        Mix::Lighten => return ts::BlendMode::Lighten,
        Mix::ColorDodge => return ts::BlendMode::ColorDodge,
        Mix::ColorBurn => return ts::BlendMode::ColorBurn,
        Mix::HardLight => return ts::BlendMode::HardLight,
        Mix::SoftLight => return ts::BlendMode::SoftLight,
        Mix::Difference => return ts::BlendMode::Difference,
        Mix::Exclusion => return ts::BlendMode::Exclusion,
        _ => {}
    }
    match mode.compose {
        Compose::Clear => ts::BlendMode::Clear,
        Compose::Copy => ts::BlendMode::Source,
        Compose::Dest => ts::BlendMode::Destination,
        Compose::DestOver => ts::BlendMode::DestinationOver,
        Compose::SrcIn => ts::BlendMode::SourceIn,
        Compose::DestIn => ts::BlendMode::DestinationIn,
        Compose::SrcOut => ts::BlendMode::SourceOut,
        Compose::DestOut => ts::BlendMode::DestinationOut,
        Compose::SrcAtop => ts::BlendMode::SourceAtop,
        Compose::DestAtop => ts::BlendMode::DestinationAtop,
        Compose::Xor => ts::BlendMode::Xor,
        Compose::Plus => ts::BlendMode::Plus,
        _ => ts::BlendMode::SourceOver,
    }
}

fn shader(brush: &fixed::Brush) -> Option<ts::Shader<'static>> {
    match brush {
        peniko::Brush::Solid(c) => {
            let c = c.to_rgba8();
            Some(ts::Shader::SolidColor(ts::Color::from_rgba8(c.r, c.g, c.b, c.a)))
        }
        peniko::Brush::Gradient(g) => {
            let stops: Vec<ts::GradientStop> = g
                .stops
                .iter()
                .map(|s| {
                    let c = s.color.to_alpha_color::<Srgb>().to_rgba8();
                    ts::GradientStop::new(s.offset, ts::Color::from_rgba8(c.r, c.g, c.b, c.a))
                })
                .collect();
            let pt = |p: kurbo::Point| ts::Point::from_xy(p.x as f32, p.y as f32);
            match &g.kind {
                GradientKind::Linear(l) => ts::LinearGradient::new(pt(l.start), pt(l.end), stops, ts::SpreadMode::Pad, ts::Transform::identity()),
                GradientKind::Radial(r) => ts::RadialGradient::new(pt(r.start_center), pt(r.end_center), r.end_radius.max(0.01), stops, ts::SpreadMode::Pad, ts::Transform::identity()),
                GradientKind::Sweep(_) => None,
            }
        }
        peniko::Brush::Image(_) => None,
    }
}

impl Sink {
    fn mask(&self, t: Affine, shape: &impl Shape) -> Option<ts::Mask> {
        let p = path(shape)?;
        let mut m = ts::Mask::new(self.size, self.size)?;
        m.fill_path(&p, ts::FillRule::Winding, true, transform(t));
        Some(m)
    }

    fn open(&mut self, alpha: f32, blend: ts::BlendMode, clip: Option<ts::Mask>) {
        // Running out of memory just draws into the layer below.
        if let Some(pix) = ts::Pixmap::new(self.size, self.size) {
            self.stack.push(Layer { pix, alpha, blend, clip });
        } else {
            self.stack.push(Layer { pix: ts::Pixmap::new(1, 1).expect("1x1 pixmap"), alpha: 0.0, blend, clip: None });
        }
    }
}

impl RenderSink for Sink {
    fn push_layer(&mut self, blend: impl Into<BlendMode>, alpha: f32, t: Affine, shape: &impl Shape) {
        let clip = self.mask(t, shape);
        self.open(alpha.clamp(0.0, 1.0), blend_mode(blend.into()), clip);
    }

    fn push_clip_layer(&mut self, t: Affine, shape: &impl Shape) {
        let clip = self.mask(t, shape);
        self.open(1.0, ts::BlendMode::SourceOver, clip);
    }

    fn pop_layer(&mut self) {
        if self.stack.len() < 2 {
            return;
        }
        let Some(top) = self.stack.pop() else { return };
        let Some(below) = self.stack.last_mut() else { return };
        if top.pix.width() != below.pix.width() {
            return;
        }
        let paint = ts::PixmapPaint { opacity: top.alpha, blend_mode: top.blend, quality: ts::FilterQuality::Nearest };
        below.pix.draw_pixmap(0, 0, top.pix.as_ref(), &paint, ts::Transform::identity(), top.clip.as_ref());
    }

    fn draw(&mut self, stroke: Option<&fixed::Stroke>, t: Affine, brush: &fixed::Brush, shape: &impl Shape) {
        let (Some(p), Some(shader)) = (path(shape), shader(brush)) else { return };
        let Some(layer) = self.stack.last_mut() else { return };
        let paint = ts::Paint { shader, anti_alias: true, ..Default::default() };
        match stroke {
            Some(s) => {
                let cap = |c: kurbo::Cap| match c {
                    kurbo::Cap::Butt => ts::LineCap::Butt,
                    kurbo::Cap::Round => ts::LineCap::Round,
                    kurbo::Cap::Square => ts::LineCap::Square,
                };
                let join = match s.join {
                    kurbo::Join::Bevel => ts::LineJoin::Bevel,
                    kurbo::Join::Round => ts::LineJoin::Round,
                    kurbo::Join::Miter => ts::LineJoin::Miter,
                };
                let dash = if s.dash_pattern.len() >= 2 && s.dash_pattern.len() % 2 == 0 {
                    ts::StrokeDash::new(s.dash_pattern.iter().map(|d| *d as f32).collect(), s.dash_offset as f32)
                } else {
                    None
                };
                let st = ts::Stroke { width: s.width as f32, miter_limit: s.miter_limit as f32, line_cap: cap(s.start_cap), line_join: join, dash };
                layer.pix.stroke_path(&p, &paint, &st, transform(t), None);
            }
            None => layer.pix.fill_path(&p, &paint, ts::FillRule::Winding, transform(t), None),
        }
    }

    fn draw_image(&mut self, _: &ImageAsset, _: Affine, _: f64) {}
}

// ---------------------------------------------------------------------------
// One texture per sticker, drawn off the UI thread
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Entry {
    anim: Option<Arc<Animation>>,
    failed: bool,
    /// (frame, size) being drawn right now.
    pending: Option<(u32, u32)>,
    /// (frame, size) the texture shows.
    shown: Option<(u32, u32)>,
    tex: Option<egui::TextureHandle>,
}

struct Job {
    id: String,
    anim: Arc<Animation>,
    frame: u32,
    size: u32,
    ctx: egui::Context,
}

static STICKERS: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);
static JOBS: OnceLock<Option<Sender<Job>>> = OnceLock::new();

fn jobs() -> Option<&'static Sender<Job>> {
    JOBS.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("ferrocord-lottie".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let image = job
                        .anim
                        .render(job.frame, job.size)
                        .map(|px| egui::ColorImage::from_rgba_premultiplied([job.size as usize, job.size as usize], &px));
                    if let Ok(mut g) = STICKERS.lock() {
                        if let Some(e) = g.as_mut().and_then(|m| m.get_mut(&job.id)) {
                            e.pending = None;
                            match image {
                                Some(image) => {
                                    match &mut e.tex {
                                        Some(t) => t.set(image, egui::TextureOptions::LINEAR),
                                        None => e.tex = Some(job.ctx.load_texture(format!("lottie:{}", job.id), image, egui::TextureOptions::LINEAR)),
                                    }
                                    e.shown = Some((job.frame, job.size));
                                }
                                None => e.failed = true,
                            }
                        }
                    }
                    job.ctx.request_repaint();
                }
            })
            .ok()
            .map(|_| tx)
    })
    .as_ref()
}

/// Draw sticker `id` into `rect`, moving when `animate` is set. `bytes` is asked
/// for the file only until it has been read once. Returns false while there is
/// nothing to show yet (or the file can't be drawn), so the caller can paint a
/// stand-in.
pub fn paint(ui: &egui::Ui, rect: egui::Rect, id: &str, animate: bool, bytes: impl FnOnce() -> Option<Result<Arc<[u8]>, ()>>) -> bool {
    let Ok(mut g) = STICKERS.lock() else { return false };
    let e = g.get_or_insert_with(HashMap::new).entry(id.to_owned()).or_default();
    if e.failed {
        return false;
    }
    if e.anim.is_none() {
        match bytes() {
            Some(Ok(b)) => match Animation::parse(&b) {
                Some(a) => e.anim = Some(Arc::new(a)),
                None => e.failed = true,
            },
            Some(Err(())) => e.failed = true,
            None => {}
        }
    }
    let Some(anim) = e.anim.clone() else { return false };
    let size = ((rect.width().max(rect.height()) * ui.ctx().pixels_per_point()).ceil() as u32).clamp(16, 512);
    let frame = if animate { anim.frame_at(ui.input(|i| i.time)) } else { 0 };
    if e.shown != Some((frame, size)) && e.pending.is_none() {
        if let Some(tx) = jobs() {
            e.pending = Some((frame, size));
            let _ = tx.send(Job { id: id.to_owned(), anim: anim.clone(), frame, size, ctx: ui.ctx().clone() });
        }
    }
    if animate {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(1.0 / anim.fps().clamp(10.0, 60.0)));
    }
    match &e.tex {
        Some(t) => {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(t.id(), rect, uv, egui::Color32::WHITE);
            true
        }
        None => false,
    }
}

/// A small made-up animation for the demo and the tests: a ball that grows.
pub const SAMPLE: &str = r#"{"v":"5.7.4","fr":30,"ip":0,"op":30,"w":100,"h":100,"nm":"s","ddd":0,"assets":[],"layers":[{"ddd":0,"ind":1,"ty":4,"nm":"ball","sr":1,"ks":{"o":{"a":0,"k":100},"r":{"a":0,"k":0},"p":{"a":0,"k":[50,50,0]},"a":{"a":0,"k":[0,0,0]},"s":{"a":1,"k":[{"t":0,"s":[40,40,100],"i":{"x":[0.5],"y":[1]},"o":{"x":[0.5],"y":[0]}},{"t":29,"s":[100,100,100]}]}},"ao":0,"shapes":[{"ty":"gr","nm":"g","it":[{"ty":"el","nm":"e","d":1,"p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[80,80]}},{"ty":"fl","nm":"f","c":{"a":0,"k":[0.345,0.396,0.949,1]},"o":{"a":0,"k":100},"r":1},{"ty":"tr","p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}]}],"ip":0,"op":30,"st":0,"bm":0}]}"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(px: &[u8], size: usize, x: usize, y: usize) -> u8 {
        px[(y * size + x) * 4 + 3]
    }

    #[test]
    fn the_sample_draws_and_grows() {
        let a = Animation::parse(SAMPLE.as_bytes()).expect("sample parses");
        assert_eq!(a.frames(), 30);
        assert_eq!(a.frame_at(1.5), 15);
        let first = a.render(0, 100).unwrap();
        let last = a.render(29, 100).unwrap();
        // The middle is filled in both; a point 30px out only once it has grown.
        assert_eq!(alpha(&first, 100, 50, 50), 255);
        assert_eq!(alpha(&first, 100, 80, 50), 0);
        assert_eq!(alpha(&last, 100, 80, 50), 255);
        // Corners stay clear.
        assert_eq!(alpha(&last, 100, 2, 2), 0);
    }

    #[test]
    fn rubbish_is_refused() {
        assert!(Animation::parse(b"not json").is_none());
    }
}

/// Draw a vector sticker by its ID, fetching the file through the image loader.
/// In the demo there is no network, so every sticker plays the sample.
pub fn sticker(ui: &egui::Ui, rect: egui::Rect, id: &str, animate: bool, demo: bool) -> bool {
    paint(ui, rect, id, animate, || {
        if demo {
            return Some(Ok(Arc::from(SAMPLE.as_bytes())));
        }
        match ui.ctx().try_load_bytes(&format!("{}/stickers/{id}.json", crate::model::CDN)) {
            Ok(egui::load::BytesPoll::Ready { bytes, .. }) => Some(Ok(Arc::from(&*bytes))),
            Ok(egui::load::BytesPoll::Pending { .. }) => None,
            Err(_) => Some(Err(())),
        }
    })
}

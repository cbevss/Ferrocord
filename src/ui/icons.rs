//! Small vector icons drawn with the painter, so the UI looks the same on every
//! machine without shipping an icon font. All shapes are designed on a 24×24 grid.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use eframe::epaint::{CubicBezierShape, PathShape, PathStroke};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Hash,
    HashLock,
    Speaker,
    Megaphone,
    Forum,
    At,
    People,
    Person,
    Bell,
    BellOff,
    Pin,
    Search,
    Inbox,
    Help,
    Gear,
    Mic,
    Headphones,
    Plus,
    PlusCircle,
    Smiley,
    AddReaction,
    Reply,
    Pencil,
    Trash,
    Dots,
    Close,
    Check,
    ChevronDown,
    ChevronRight,
    Lock,
    Crown,
    Folder,
    File,
    Download,
    Copy,
    Link,
    Eye,
    Keyboard,
    Toolbox,
    Globe,
    Phone,
    Hangup,
    ScreenShare,
    Monitor,
    Clock,
    Translate,
    ArrowUp,
    ArrowDown,
    Upload,
    Logo,
    Minimize,
    Maximize,
    Restore,
    Thread,
    Shield,
    Image,
    Play,
    ArrowLeft,
    ArrowRight,
    Gift,
    Gif,
    Sticker,
    Apps,
    PersonPlus,
    Compass,
    Sort,
    Star,
    Message,
    Calendar,
    Stage,
    Camera,
}

struct Pen<'a> {
    p: &'a Painter,
    o: Pos2,
    s: f32,
    c: Color32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.o + vec2(x, y) * self.s
    }
    fn w(&self, w: f32) -> Stroke {
        Stroke::new(w * self.s, self.c)
    }
    fn line(&self, pts: &[(f32, f32)], w: f32) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p.add(Shape::line(pts, PathStroke::new(w * self.s, self.c)));
    }
    fn closed(&self, pts: &[(f32, f32)], w: f32) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p.add(Shape::closed_line(pts, PathStroke::new(w * self.s, self.c)));
    }
    fn fill(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p.add(Shape::convex_polygon(pts, self.c, Stroke::NONE));
    }
    fn circle(&self, x: f32, y: f32, r: f32) {
        self.p.circle_filled(self.at(x, y), r * self.s, self.c);
    }
    fn ring(&self, x: f32, y: f32, r: f32, w: f32) {
        self.p.circle_stroke(self.at(x, y), r * self.s, self.w(w));
    }
    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) {
        self.p.rect_filled(Rect::from_min_max(self.at(x0, y0), self.at(x1, y1)), r * self.s, self.c);
    }
    fn rect_outline(&self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, w: f32) {
        self.p.rect_stroke(
            Rect::from_min_max(self.at(x0, y0), self.at(x1, y1)),
            r * self.s,
            self.w(w),
            eframe::egui::StrokeKind::Middle,
        );
    }
    /// Arc around (x, y) from angle a0 to a1 (radians, 0 = right, clockwise on screen).
    fn arc(&self, x: f32, y: f32, r: f32, a0: f32, a1: f32, w: f32) {
        let n = 20;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                self.at(x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        self.p.add(Shape::line(pts, PathStroke::new(w * self.s, self.c)));
    }
    fn curve(&self, a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32), w: f32) {
        self.p.add(CubicBezierShape::from_points_stroke(
            [self.at(a.0, a.1), self.at(b.0, b.1), self.at(c.0, c.1), self.at(d.0, d.1)],
            false,
            Color32::TRANSPARENT,
            PathStroke::new(w * self.s, self.c),
        ));
    }
}

/// Draw `icon` filling `rect` (square works best).
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let o = rect.center() - vec2(side, side) / 2.0;
    let pen = Pen { p, o, s: side / 24.0, c: color };
    draw(&pen, icon);
}

fn draw(g: &Pen, icon: Icon) {
    use Icon::*;
    match icon {
        Hash => {
            g.line(&[(9.6, 3.5), (7.6, 20.5)], 2.2);
            g.line(&[(16.4, 3.5), (14.4, 20.5)], 2.2);
            g.line(&[(4.0, 8.8), (20.5, 8.8)], 2.2);
            g.line(&[(3.2, 15.2), (19.7, 15.2)], 2.2);
        }
        HashLock => {
            g.line(&[(9.6, 3.5), (7.6, 20.5)], 2.2);
            g.line(&[(15.4, 3.5), (14.6, 10.5)], 2.2);
            g.line(&[(4.0, 8.8), (13.0, 8.8)], 2.2);
            g.line(&[(3.2, 15.2), (11.0, 15.2)], 2.2);
            g.rect(14.0, 15.0, 22.0, 21.5, 1.0);
            g.arc(18.0, 14.5, 2.4, PI, TAU, 1.6);
        }
        Speaker => {
            g.fill(&[(3.0, 9.0), (7.0, 9.0), (12.0, 4.5), (12.0, 19.5), (7.0, 15.0), (3.0, 15.0)]);
            g.arc(12.5, 12.0, 4.0, -0.9, 0.9, 1.9);
            g.arc(12.5, 12.0, 7.5, -0.9, 0.9, 1.9);
        }
        Megaphone => {
            g.fill(&[(3.0, 9.5), (9.0, 9.5), (19.0, 4.5), (19.0, 19.5), (9.0, 14.5), (3.0, 14.5)]);
            g.rect(5.5, 14.0, 9.0, 20.0, 1.2);
            g.rect(19.5, 9.5, 21.5, 14.5, 1.0);
        }
        Forum => {
            g.rect_outline(3.0, 4.0, 16.0, 14.0, 3.0, 2.0);
            g.fill(&[(5.5, 13.5), (9.0, 13.5), (5.5, 17.0)]);
            g.rect_outline(9.5, 10.0, 21.0, 19.0, 3.0, 2.0);
        }
        Thread => {
            g.line(&[(8.6, 3.5), (6.6, 20.5)], 2.0);
            g.line(&[(15.4, 3.5), (14.8, 9.0)], 2.0);
            g.line(&[(3.5, 8.8), (12.0, 8.8)], 2.0);
            g.line(&[(3.0, 15.2), (9.5, 15.2)], 2.0);
            g.rect_outline(12.0, 12.0, 22.0, 19.5, 2.5, 1.8);
        }
        At => {
            g.ring(12.0, 12.0, 3.6, 2.0);
            g.arc(12.0, 12.0, 8.5, 0.0, TAU * 0.86, 2.0);
            g.line(&[(15.6, 8.5), (15.6, 13.6)], 2.0);
            g.curve((15.6, 13.6), (15.6, 16.0), (20.5, 16.0), (20.5, 12.0), 2.0);
        }
        People => {
            g.circle(15.5, 7.5, 3.0);
            g.fill(&[(11.5, 19.0), (12.0, 14.5), (15.5, 12.2), (19.0, 14.5), (21.0, 19.0)]);
            g.circle(9.0, 8.0, 3.6);
            g.fill(&[(2.0, 20.5), (2.8, 15.5), (9.0, 12.8), (15.2, 15.5), (16.0, 20.5)]);
        }
        Person => {
            g.circle(12.0, 7.5, 4.2);
            g.fill(&[(3.5, 21.0), (4.5, 15.5), (12.0, 12.8), (19.5, 15.5), (20.5, 21.0)]);
        }
        Bell | BellOff => {
            g.fill(&[(6.0, 16.5), (6.5, 10.0), (8.5, 6.0), (12.0, 4.5), (15.5, 6.0), (17.5, 10.0), (18.0, 16.5)]);
            g.rect(4.0, 15.5, 20.0, 18.0, 1.2);
            g.circle(12.0, 3.6, 1.4);
            g.circle(12.0, 19.8, 2.2);
            if icon == BellOff {
                g.line(&[(3.0, 3.0), (21.0, 21.0)], 2.2);
            }
        }
        Pin => {
            g.fill(&[(9.0, 3.0), (15.0, 3.0), (14.0, 9.5), (17.5, 13.5), (6.5, 13.5), (10.0, 9.5)]);
            g.line(&[(12.0, 13.5), (12.0, 21.5)], 2.0);
        }
        Search => {
            g.ring(10.2, 10.2, 6.2, 2.3);
            g.line(&[(14.8, 14.8), (20.5, 20.5)], 2.6);
        }
        Inbox => {
            g.rect_outline(3.5, 4.5, 20.5, 19.5, 3.0, 2.0);
            g.line(&[(3.5, 13.0), (8.0, 13.0), (9.5, 16.0), (14.5, 16.0), (16.0, 13.0), (20.5, 13.0)], 2.0);
        }
        Help => {
            g.ring(12.0, 12.0, 9.0, 2.0);
            g.arc(12.0, 9.6, 2.9, PI * 1.05, TAU + 0.55, 2.2);
            g.line(&[(13.8, 11.6), (12.0, 13.0), (12.0, 14.6)], 2.2);
            g.circle(12.0, 17.6, 1.3);
        }
        Gear => {
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let (c, s) = (a.cos(), a.sin());
                g.line(&[(12.0 + c * 6.0, 12.0 + s * 6.0), (12.0 + c * 9.6, 12.0 + s * 9.6)], 3.4);
            }
            g.ring(12.0, 12.0, 5.4, 3.2);
        }
        Mic => {
            g.rect(8.8, 2.5, 15.2, 14.5, 3.2);
            g.arc(12.0, 11.0, 6.2, 0.0, PI, 2.0);
            g.line(&[(12.0, 17.2), (12.0, 21.0)], 2.0);
            g.line(&[(8.5, 21.0), (15.5, 21.0)], 2.0);
        }
        Hangup => {
            g.arc(12.0, 17.0, 9.0, PI * 1.12, PI * 1.88, 3.2);
            g.rect(2.5, 13.5, 8.0, 18.0, 1.6);
            g.rect(16.0, 13.5, 21.5, 18.0, 1.6);
        }
        ScreenShare => {
            g.rect_outline(2.5, 4.0, 21.5, 17.0, 2.0, 2.0);
            g.line(&[(12.0, 14.0), (12.0, 7.5)], 2.0);
            g.line(&[(8.8, 10.5), (12.0, 7.3), (15.2, 10.5)], 2.0);
            g.line(&[(8.0, 20.5), (16.0, 20.5)], 2.0);
        }
        Headphones => {
            g.arc(12.0, 13.0, 8.0, PI, TAU, 2.2);
            g.rect(3.0, 13.0, 8.0, 21.0, 2.0);
            g.rect(16.0, 13.0, 21.0, 21.0, 2.0);
        }
        Plus => {
            g.line(&[(12.0, 4.5), (12.0, 19.5)], 2.4);
            g.line(&[(4.5, 12.0), (19.5, 12.0)], 2.4);
        }
        PlusCircle => {
            g.circle(12.0, 12.0, 10.0);
        }
        Smiley | AddReaction => {
            let (cx, r) = if icon == AddReaction { (10.5, 8.0) } else { (12.0, 9.0) };
            g.ring(cx, 12.5, r, 2.0);
            g.circle(cx - 3.0, 10.3, 1.3);
            g.circle(cx + 3.0, 10.3, 1.3);
            g.arc(cx, 12.5, r * 0.55, 0.35, PI - 0.35, 1.9);
            if icon == AddReaction {
                let p = g.at(19.0, 5.0);
                g.p.circle_filled(p, 5.0 * g.s, Color32::TRANSPARENT);
                g.line(&[(19.5, 1.5), (19.5, 8.5)], 2.0);
                g.line(&[(16.0, 5.0), (23.0, 5.0)], 2.0);
            }
        }
        Reply => {
            g.line(&[(10.0, 5.0), (3.5, 11.0), (10.0, 17.0)], 2.3);
            g.line(&[(3.5, 11.0), (13.0, 11.0)], 2.3);
            g.curve((13.0, 11.0), (17.5, 11.0), (20.5, 13.5), (20.5, 19.0), 2.3);
        }
        Pencil => {
            g.line(&[(5.0, 19.0), (17.0, 7.0)], 3.4);
            g.line(&[(18.2, 5.8), (19.2, 4.8)], 3.4);
            g.fill(&[(3.2, 20.8), (4.0, 17.0), (7.0, 20.0)]);
        }
        Trash => {
            g.line(&[(4.0, 6.5), (20.0, 6.5)], 2.0);
            g.line(&[(9.0, 6.5), (9.0, 3.8), (15.0, 3.8), (15.0, 6.5)], 2.0);
            g.closed(&[(6.2, 6.5), (7.2, 20.5), (16.8, 20.5), (17.8, 6.5)], 2.0);
            g.line(&[(10.2, 10.0), (10.2, 17.0)], 1.6);
            g.line(&[(13.8, 10.0), (13.8, 17.0)], 1.6);
        }
        Dots => {
            g.circle(5.0, 12.0, 2.2);
            g.circle(12.0, 12.0, 2.2);
            g.circle(19.0, 12.0, 2.2);
        }
        Close => {
            g.line(&[(5.5, 5.5), (18.5, 18.5)], 2.2);
            g.line(&[(18.5, 5.5), (5.5, 18.5)], 2.2);
        }
        Check => g.line(&[(4.5, 12.5), (9.5, 17.5), (19.5, 6.5)], 2.6),
        ChevronDown => g.line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)], 2.2),
        ChevronRight => g.line(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)], 2.2),
        Lock => {
            g.rect(5.0, 10.5, 19.0, 21.0, 2.0);
            g.arc(12.0, 9.5, 4.3, PI, TAU, 2.2);
            g.line(&[(7.7, 9.5), (7.7, 11.0)], 2.2);
            g.line(&[(16.3, 9.5), (16.3, 11.0)], 2.2);
        }
        Crown => {
            g.fill(&[(4.0, 18.0), (3.0, 8.0), (8.5, 12.5), (12.0, 5.5), (15.5, 12.5), (21.0, 8.0), (20.0, 18.0)]);
            g.rect(4.0, 19.0, 20.0, 21.0, 0.8);
        }
        Folder => {
            g.fill(&[(2.5, 6.0), (2.5, 19.5), (21.5, 19.5), (21.5, 8.0), (11.5, 8.0), (9.5, 5.0), (3.5, 5.0)]);
        }
        File => {
            g.closed(&[(5.0, 2.5), (14.0, 2.5), (19.5, 8.0), (19.5, 21.5), (5.0, 21.5)], 1.8);
            g.line(&[(14.0, 2.5), (14.0, 8.0), (19.5, 8.0)], 1.8);
            g.line(&[(8.5, 13.0), (16.0, 13.0)], 1.6);
            g.line(&[(8.5, 17.0), (16.0, 17.0)], 1.6);
        }
        Download => {
            g.line(&[(12.0, 3.0), (12.0, 15.0)], 2.2);
            g.line(&[(6.5, 10.0), (12.0, 15.5), (17.5, 10.0)], 2.2);
            g.line(&[(4.0, 16.0), (4.0, 20.5), (20.0, 20.5), (20.0, 16.0)], 2.2);
        }
        Upload => {
            g.line(&[(12.0, 16.0), (12.0, 4.0)], 2.2);
            g.line(&[(6.5, 9.0), (12.0, 3.5), (17.5, 9.0)], 2.2);
            g.line(&[(4.0, 16.0), (4.0, 20.5), (20.0, 20.5), (20.0, 16.0)], 2.2);
        }
        Copy => {
            g.rect_outline(8.5, 8.5, 20.5, 20.5, 2.0, 2.0);
            g.line(&[(5.5, 15.5), (3.5, 15.5), (3.5, 3.5), (15.5, 3.5), (15.5, 5.5)], 2.0);
        }
        Link => {
            g.arc(8.2, 15.8, 4.2, FRAC_PI_2 * 0.5, FRAC_PI_2 * 0.5 + PI * 1.3, 2.2);
            g.arc(15.8, 8.2, 4.2, FRAC_PI_2 * 0.5 + PI, FRAC_PI_2 * 0.5 + PI * 2.3, 2.2);
            g.line(&[(9.0, 15.0), (15.0, 9.0)], 2.2);
        }
        Eye => {
            g.curve((2.5, 12.0), (6.0, 5.5), (18.0, 5.5), (21.5, 12.0), 2.0);
            g.curve((2.5, 12.0), (6.0, 18.5), (18.0, 18.5), (21.5, 12.0), 2.0);
            g.circle(12.0, 12.0, 3.2);
        }
        Keyboard => {
            g.rect_outline(2.5, 6.0, 21.5, 18.0, 2.0, 1.8);
            for (x, y) in [(6.0, 9.5), (9.3, 9.5), (12.6, 9.5), (15.9, 9.5), (6.0, 12.5), (17.9, 12.5)] {
                g.rect(x, y, x + 1.8, y + 1.6, 0.3);
            }
            g.line(&[(8.0, 15.0), (16.0, 15.0)], 1.6);
        }
        Toolbox => {
            g.rect(2.5, 8.0, 21.5, 20.0, 2.0);
            g.rect_outline(8.0, 4.0, 16.0, 8.5, 1.5, 1.8);
        }
        Globe => {
            g.ring(12.0, 12.0, 9.0, 1.8);
            g.line(&[(3.0, 12.0), (21.0, 12.0)], 1.6);
            g.curve((12.0, 3.0), (7.0, 7.0), (7.0, 17.0), (12.0, 21.0), 1.6);
            g.curve((12.0, 3.0), (17.0, 7.0), (17.0, 17.0), (12.0, 21.0), 1.6);
        }
        Phone => {
            g.rect_outline(6.5, 2.5, 17.5, 21.5, 2.2, 2.0);
            g.circle(12.0, 18.5, 1.2);
        }
        Monitor => {
            g.rect_outline(2.5, 4.0, 21.5, 16.5, 1.5, 2.0);
            g.line(&[(12.0, 16.5), (12.0, 20.0)], 2.0);
            g.line(&[(7.5, 20.5), (16.5, 20.5)], 2.0);
        }
        Clock => {
            g.ring(12.0, 12.0, 9.0, 2.0);
            g.line(&[(12.0, 6.5), (12.0, 12.0), (15.5, 14.5)], 2.0);
        }
        Translate => {
            g.line(&[(3.0, 6.0), (13.0, 6.0)], 1.8);
            g.line(&[(8.0, 3.5), (8.0, 6.0)], 1.8);
            g.curve((11.0, 6.0), (10.0, 10.5), (7.0, 13.5), (3.5, 15.0), 1.8);
            g.curve((5.5, 8.5), (7.0, 11.5), (9.0, 13.0), (11.5, 14.0), 1.8);
            g.line(&[(12.0, 21.0), (16.5, 10.0), (21.0, 21.0)], 1.8);
            g.line(&[(13.6, 17.5), (19.4, 17.5)], 1.8);
        }
        ArrowUp => {
            g.line(&[(12.0, 20.0), (12.0, 4.5)], 2.2);
            g.line(&[(5.5, 11.0), (12.0, 4.5), (18.5, 11.0)], 2.2);
        }
        ArrowDown => {
            g.line(&[(12.0, 4.0), (12.0, 19.5)], 2.2);
            g.line(&[(5.5, 13.0), (12.0, 19.5), (18.5, 13.0)], 2.2);
        }
        Logo => {
            // Ferrocord's own mark: a chat bubble with an iron-ingot cut-out bar.
            g.fill(&[(4.0, 6.0), (7.0, 3.5), (17.0, 3.5), (20.0, 6.0), (20.0, 15.5), (17.0, 18.0), (9.5, 18.0), (5.5, 21.5), (6.2, 17.6), (4.0, 15.5)]);
            let bg = Color32::from_black_alpha(0);
            let _ = bg;
        }
        Minimize => g.line(&[(6.0, 12.0), (18.0, 12.0)], 1.2),
        Maximize => g.rect_outline(6.5, 6.5, 17.5, 17.5, 0.5, 1.2),
        Restore => {
            g.rect_outline(6.0, 8.5, 15.5, 18.0, 0.5, 1.2);
            g.line(&[(8.5, 8.5), (8.5, 6.0), (18.0, 6.0), (18.0, 15.5), (15.5, 15.5)], 1.2);
        }
        Shield => {
            g.fill(&[(12.0, 2.5), (20.0, 5.5), (19.0, 13.0), (12.0, 21.5), (5.0, 13.0), (4.0, 5.5)]);
        }
        Image => {
            g.rect_outline(3.0, 4.5, 21.0, 19.5, 2.0, 1.8);
            g.circle(8.5, 9.5, 1.8);
            g.line(&[(3.5, 17.5), (9.0, 12.5), (12.5, 15.5), (15.5, 12.0), (20.5, 17.0)], 1.8);
        }
        Play => g.fill(&[(7.0, 4.0), (19.5, 12.0), (7.0, 20.0)]),
        ArrowLeft => {
            g.line(&[(20.5, 12.0), (4.0, 12.0)], 2.2);
            g.line(&[(11.0, 5.0), (4.0, 12.0), (11.0, 19.0)], 2.2);
        }
        ArrowRight => {
            g.line(&[(3.5, 12.0), (20.0, 12.0)], 2.2);
            g.line(&[(13.0, 5.0), (20.0, 12.0), (13.0, 19.0)], 2.2);
        }
        Gift => {
            g.rect(2.5, 7.5, 11.0, 11.8, 1.2);
            g.rect(13.0, 7.5, 21.5, 11.8, 1.2);
            g.rect(4.0, 13.5, 11.0, 21.5, 1.4);
            g.rect(13.0, 13.5, 20.0, 21.5, 1.4);
            g.ring(8.8, 5.0, 2.4, 1.9);
            g.ring(15.2, 5.0, 2.4, 1.9);
        }
        Gif => {
            g.rect_outline(2.5, 4.0, 21.5, 20.0, 3.2, 2.0);
            g.arc(8.0, 12.0, 2.5, -0.9, -TAU + 0.1, 1.7);
            g.line(&[(8.4, 12.2), (10.5, 12.2)], 1.6);
            g.line(&[(13.0, 9.2), (13.0, 14.8)], 1.8);
            g.line(&[(18.6, 9.9), (15.8, 9.9), (15.8, 14.8)], 1.7);
            g.line(&[(15.8, 12.4), (18.2, 12.4)], 1.6);
        }
        Sticker => {
            g.line(&[(21.5, 12.5), (21.5, 5.5), (18.5, 2.5), (5.5, 2.5), (2.5, 5.5), (2.5, 18.5), (5.5, 21.5), (12.5, 21.5)], 2.0);
            g.line(&[(12.5, 21.5), (12.8, 16.0), (16.0, 12.8), (21.5, 12.5)], 2.0);
            g.line(&[(21.5, 12.5), (12.5, 21.5)], 2.0);
            g.circle(8.0, 8.8, 1.4);
            g.circle(15.5, 8.2, 1.4);
            g.arc(11.0, 11.0, 4.2, 0.9, 2.6, 1.8);
        }
        Apps => {
            g.circle(7.0, 7.0, 3.9);
            g.rect(13.4, 3.2, 20.8, 10.6, 1.8);
            g.rect(3.2, 13.4, 10.6, 20.8, 1.8);
            g.fill(&[(17.1, 12.7), (21.6, 17.1), (17.1, 21.6), (12.7, 17.1)]);
        }
        PersonPlus => {
            g.circle(9.5, 7.5, 4.2);
            g.fill(&[(2.0, 20.5), (2.6, 16.8), (5.4, 14.0), (13.6, 14.0), (15.2, 15.2), (13.5, 20.5)]);
            g.line(&[(19.0, 12.8), (19.0, 21.2)], 2.2);
            g.line(&[(14.8, 17.0), (23.2, 17.0)], 2.2);
        }
        Compass => {
            g.ring(12.0, 12.0, 9.4, 2.1);
            g.fill(&[(16.6, 7.4), (13.6, 13.6), (10.4, 10.4)]);
            g.fill(&[(7.4, 16.6), (10.4, 10.4), (13.6, 13.6)]);
        }
        Sort => {
            g.line(&[(7.0, 4.0), (7.0, 20.0)], 2.1);
            g.line(&[(3.0, 16.0), (7.0, 20.0), (11.0, 16.0)], 2.1);
            g.line(&[(17.0, 20.0), (17.0, 4.0)], 2.1);
            g.line(&[(13.0, 8.0), (17.0, 4.0), (21.0, 8.0)], 2.1);
        }
        Star => {
            for k in 0..5 {
                let a = -FRAC_PI_2 + TAU * k as f32 / 5.0;
                let at = |r: f32, a: f32| (12.0 + r * a.cos(), 12.6 + r * a.sin());
                g.fill(&[(12.0, 12.6), at(4.4, a - PI / 5.0), at(10.6, a), at(4.4, a + PI / 5.0)]);
            }
        }
        Message => {
            g.rect(2.0, 3.0, 22.0, 18.0, 4.5);
            g.fill(&[(5.0, 15.0), (13.0, 15.0), (5.0, 22.0)]);
        }
        Calendar => {
            g.rect_outline(3.0, 5.0, 21.0, 21.0, 2.5, 2.0);
            g.line(&[(3.0, 10.0), (21.0, 10.0)], 2.4);
            g.line(&[(8.0, 2.5), (8.0, 6.5)], 2.2);
            g.line(&[(16.0, 2.5), (16.0, 6.5)], 2.2);
        }
        Camera => {
            g.rect(2.5, 6.5, 15.5, 17.5, 2.5);
            g.fill(&[(16.5, 11.0), (21.5, 7.5), (21.5, 16.5), (16.5, 13.0)]);
        }
        Stage => {
            g.circle(12.0, 9.5, 2.9);
            g.fill(&[(6.8, 20.5), (7.4, 16.0), (10.0, 14.0), (14.0, 14.0), (16.6, 16.0), (17.2, 20.5)]);
            g.arc(12.0, 10.5, 8.8, 2.5, 6.9, 2.0);
        }
    }
    let _ = pos2;
}

/// Ferrocord logo on a coloured rounded tile (used in the home button and sign-in screen).
pub fn logo_tile(p: &Painter, rect: Rect, radius: f32, bg: Color32, fg: Color32) {
    p.rect_filled(rect, radius, bg);
    let inner = Rect::from_center_size(rect.center(), rect.size() * 0.6);
    paint(p, inner, Icon::Logo, fg);
    // "Fe" cut into the bubble in the background colour.
    let side = inner.width();
    p.text(
        inner.center() - vec2(0.0, side * 0.08),
        eframe::egui::Align2::CENTER_CENTER,
        "Fe",
        eframe::egui::FontId::new(side * 0.42, crate::ui::widgets::heavy()),
        bg,
    );
}

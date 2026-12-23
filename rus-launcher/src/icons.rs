//! Line icons drawn as vectors on a 20×20 grid (the prototype's icon set is
//! Lucide-like strokes), so they stay sharp at any scale.

use egui::epaint::{CubicBezierShape, PathShape, PathStroke};
use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

/// The full icon set; a few are drawn by no screen yet.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Library,
    Compass,
    Search,
    Bell,
    Gear,
    ChevronDown,
    ChevronUp,
    ChevronRight,
    ChevronLeft,
    Play,
    Stop,
    Folder,
    Sliders,
    Plus,
    Close,
    Check,
    Pin,
    More,
    Pencil,
    Trash,
    Refresh,
    Download,
    Upload,
    User,
    Globe,
    Shield,
    Cup,
    Gauge,
    Clock,
    List,
    Grid,
    Bolt,
    Cube,
    Star,
    External,
    Copy,
    Warning,
    Info,
    Server,
    World,
    Image,
    Filter,
    Minimize,
    Maximize,
    Restore,
    Sort,
    Heart,
    Layers,
    Sun,
    Puzzle,
    Wrench,
    Key,
    Sparkle,
}

/// Maps a point on the 20-unit grid into `rect`.
struct Grid {
    origin: Pos2,
    scale: f32,
}

impl Grid {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.origin.x + x * self.scale, self.origin.y + y * self.scale)
    }
    fn s(&self, v: f32) -> f32 {
        v * self.scale
    }
}

fn polyline(painter: &Painter, g: &Grid, points: &[(f32, f32)], stroke: Stroke) {
    let pts: Vec<Pos2> = points.iter().map(|(x, y)| g.p(*x, *y)).collect();
    painter.add(PathShape::line(pts, PathStroke::from(stroke)));
}

fn closed(painter: &Painter, g: &Grid, points: &[(f32, f32)], stroke: Stroke) {
    let pts: Vec<Pos2> = points.iter().map(|(x, y)| g.p(*x, *y)).collect();
    painter.add(PathShape::closed_line(pts, PathStroke::from(stroke)));
}

fn filled(painter: &Painter, g: &Grid, points: &[(f32, f32)], color: Color32) {
    let pts: Vec<Pos2> = points.iter().map(|(x, y)| g.p(*x, *y)).collect();
    painter.add(PathShape::convex_polygon(pts, color, Stroke::NONE));
}

/// Fills a shape that is star-shaped around `center` (concave is fine).
fn fan(painter: &Painter, g: &Grid, center: (f32, f32), points: &[(f32, f32)], color: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(g.p(center.0, center.1), color);
    for (x, y) in points {
        mesh.colored_vertex(g.p(*x, *y), color);
    }
    let n = points.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn rrect(painter: &Painter, g: &Grid, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, stroke: Stroke) {
    let rect = Rect::from_min_max(g.p(x0, y0), g.p(x1, y1));
    painter.rect_stroke(rect, g.s(r), stroke, egui::StrokeKind::Middle);
}

fn circle(painter: &Painter, g: &Grid, x: f32, y: f32, r: f32, stroke: Stroke) {
    painter.circle_stroke(g.p(x, y), g.s(r), stroke);
}

fn dot(painter: &Painter, g: &Grid, x: f32, y: f32, r: f32, color: Color32) {
    painter.circle_filled(g.p(x, y), g.s(r), color);
}

fn curve(painter: &Painter, g: &Grid, pts: [(f32, f32); 4], stroke: Stroke) {
    painter.add(CubicBezierShape::from_points_stroke(
        [g.p(pts[0].0, pts[0].1), g.p(pts[1].0, pts[1].1), g.p(pts[2].0, pts[2].1), g.p(pts[3].0, pts[3].1)],
        false,
        Color32::TRANSPARENT,
        PathStroke::from(stroke),
    ));
}

/// Draws `icon` centred in `rect` (square of its smaller side).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let origin = rect.center() - Vec2::splat(size / 2.0);
    let g = Grid { origin, scale: size / 20.0 };
    let w = (size / 20.0 * 1.6).max(1.0);
    let st = Stroke::new(w, color);
    match icon {
        Icon::Home => closed(
            painter,
            &g,
            &[
                (3.0, 9.0),
                (10.0, 3.2),
                (17.0, 9.0),
                (17.0, 17.0),
                (12.2, 17.0),
                (12.2, 12.0),
                (7.8, 12.0),
                (7.8, 17.0),
                (3.0, 17.0),
            ],
            st,
        ),
        Icon::Library | Icon::Grid => {
            rrect(painter, &g, 3.0, 3.0, 8.8, 8.8, 1.2, st);
            rrect(painter, &g, 11.2, 3.0, 17.0, 8.8, 1.2, st);
            rrect(painter, &g, 3.0, 11.2, 8.8, 17.0, 1.2, st);
            rrect(painter, &g, 11.2, 11.2, 17.0, 17.0, 1.2, st);
        }
        Icon::Compass => {
            circle(painter, &g, 10.0, 10.0, 7.2, st);
            closed(painter, &g, &[(13.2, 6.8), (11.3, 11.3), (6.8, 13.2), (8.7, 8.7)], st);
        }
        Icon::Search => {
            circle(painter, &g, 8.8, 8.8, 5.3, st);
            polyline(painter, &g, &[(12.8, 12.8), (17.0, 17.0)], st);
        }
        Icon::Bell => {
            curve(painter, &g, [(5.0, 14.0), (5.0, 7.0), (5.5, 3.6), (10.0, 3.6)], st);
            curve(painter, &g, [(15.0, 14.0), (15.0, 7.0), (14.5, 3.6), (10.0, 3.6)], st);
            polyline(painter, &g, &[(3.6, 14.2), (16.4, 14.2)], st);
            curve(painter, &g, [(8.4, 16.4), (8.8, 17.8), (11.2, 17.8), (11.6, 16.4)], st);
        }
        Icon::Gear => {
            circle(painter, &g, 10.0, 10.0, 2.6, st);
            let center = g.p(10.0, 10.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (s, c) = a.sin_cos();
                let inner = center + Vec2::new(c, s) * g.s(5.2);
                let outer = center + Vec2::new(c, s) * g.s(7.4);
                painter.line_segment([inner, outer], Stroke::new(w * 1.5, color));
            }
            circle(painter, &g, 10.0, 10.0, 5.4, st);
        }
        Icon::ChevronDown => polyline(painter, &g, &[(5.5, 8.0), (10.0, 12.5), (14.5, 8.0)], st),
        Icon::ChevronUp => polyline(painter, &g, &[(5.5, 12.0), (10.0, 7.5), (14.5, 12.0)], st),
        Icon::ChevronRight => polyline(painter, &g, &[(8.0, 5.5), (12.5, 10.0), (8.0, 14.5)], st),
        Icon::ChevronLeft => polyline(painter, &g, &[(12.0, 5.5), (7.5, 10.0), (12.0, 14.5)], st),
        Icon::Play => filled(painter, &g, &[(6.0, 3.8), (16.4, 10.0), (6.0, 16.2)], color),
        Icon::Stop => {
            let rect = Rect::from_min_max(g.p(5.0, 5.0), g.p(15.0, 15.0));
            painter.rect_filled(rect, g.s(1.6), color);
        }
        Icon::Folder => {
            closed(painter, &g, &[(2.6, 5.0), (8.0, 5.0), (9.8, 7.0), (17.4, 7.0), (17.4, 16.0), (2.6, 16.0)], st)
        }
        Icon::Sliders => {
            polyline(painter, &g, &[(3.0, 6.0), (17.0, 6.0)], st);
            polyline(painter, &g, &[(3.0, 14.0), (17.0, 14.0)], st);
            dot(painter, &g, 7.0, 6.0, 2.1, color);
            dot(painter, &g, 13.0, 14.0, 2.1, color);
        }
        Icon::Plus => {
            polyline(painter, &g, &[(10.0, 4.0), (10.0, 16.0)], st);
            polyline(painter, &g, &[(4.0, 10.0), (16.0, 10.0)], st);
        }
        Icon::Close => {
            polyline(painter, &g, &[(5.0, 5.0), (15.0, 15.0)], st);
            polyline(painter, &g, &[(15.0, 5.0), (5.0, 15.0)], st);
        }
        Icon::Check => polyline(painter, &g, &[(4.2, 10.4), (8.2, 14.2), (15.8, 5.8)], st),
        Icon::Pin => {
            closed(painter, &g, &[(7.0, 3.0), (13.0, 3.0), (12.0, 8.0), (15.0, 11.0), (5.0, 11.0), (8.0, 8.0)], st);
            polyline(painter, &g, &[(10.0, 11.0), (10.0, 17.0)], st);
        }
        Icon::More => {
            for x in [5.0, 10.0, 15.0] {
                dot(painter, &g, x, 10.0, 1.4, color);
            }
        }
        Icon::Pencil => {
            closed(painter, &g, &[(13.5, 3.5), (16.5, 6.5), (7.0, 16.0), (3.6, 16.4), (4.0, 13.0)], st);
            polyline(painter, &g, &[(11.5, 5.5), (14.5, 8.5)], st);
        }
        Icon::Trash => {
            polyline(painter, &g, &[(3.5, 5.5), (16.5, 5.5)], st);
            closed(painter, &g, &[(5.0, 5.5), (6.0, 17.0), (14.0, 17.0), (15.0, 5.5)], st);
            polyline(painter, &g, &[(8.0, 5.5), (8.0, 3.2), (12.0, 3.2), (12.0, 5.5)], st);
        }
        Icon::Refresh => {
            let c = g.p(10.0, 10.0);
            let r = g.s(6.2);
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = -0.6 + i as f32 / 24.0 * 5.0;
                    c + Vec2::new(a.cos(), a.sin()) * r
                })
                .collect();
            painter.add(PathShape::line(pts, PathStroke::from(st)));
            polyline(painter, &g, &[(15.6, 2.8), (15.4, 6.8), (11.6, 6.4)], st);
        }
        Icon::Download => {
            polyline(painter, &g, &[(10.0, 3.0), (10.0, 13.0)], st);
            polyline(painter, &g, &[(5.8, 9.0), (10.0, 13.2), (14.2, 9.0)], st);
            polyline(painter, &g, &[(3.5, 16.8), (16.5, 16.8)], st);
        }
        Icon::Upload => {
            polyline(painter, &g, &[(10.0, 14.0), (10.0, 3.6)], st);
            polyline(painter, &g, &[(5.8, 7.6), (10.0, 3.4), (14.2, 7.6)], st);
            polyline(painter, &g, &[(3.5, 16.8), (16.5, 16.8)], st);
        }
        Icon::User => {
            circle(painter, &g, 10.0, 7.0, 3.4, st);
            curve(painter, &g, [(3.6, 17.2), (4.4, 12.0), (15.6, 12.0), (16.4, 17.2)], st);
        }
        Icon::Globe => {
            circle(painter, &g, 10.0, 10.0, 7.2, st);
            polyline(painter, &g, &[(2.8, 10.0), (17.2, 10.0)], st);
            curve(painter, &g, [(10.0, 2.8), (6.0, 6.0), (6.0, 14.0), (10.0, 17.2)], st);
            curve(painter, &g, [(10.0, 2.8), (14.0, 6.0), (14.0, 14.0), (10.0, 17.2)], st);
        }
        Icon::Shield => {
            closed(painter, &g, &[(10.0, 2.8), (16.0, 5.0), (15.4, 11.0), (10.0, 17.2), (4.6, 11.0), (4.0, 5.0)], st)
        }
        Icon::Cup => {
            closed(painter, &g, &[(4.0, 8.0), (14.0, 8.0), (13.0, 16.0), (5.0, 16.0)], st);
            curve(painter, &g, [(14.0, 9.0), (17.5, 9.0), (17.5, 13.0), (13.6, 13.0)], st);
            curve(painter, &g, [(7.0, 6.0), (6.0, 4.6), (8.0, 4.0), (7.4, 2.6)], st);
            curve(painter, &g, [(10.4, 6.0), (9.4, 4.6), (11.4, 4.0), (10.8, 2.6)], st);
        }
        Icon::Gauge => {
            curve(painter, &g, [(3.2, 15.0), (1.4, 6.0), (18.6, 6.0), (16.8, 15.0)], st);
            polyline(painter, &g, &[(10.0, 13.0), (13.4, 8.4)], st);
            dot(painter, &g, 10.0, 13.0, 1.3, color);
        }
        Icon::Clock => {
            circle(painter, &g, 10.0, 10.0, 7.2, st);
            polyline(painter, &g, &[(10.0, 5.6), (10.0, 10.0), (13.2, 12.0)], st);
        }
        Icon::List => {
            for y in [5.0, 10.0, 15.0] {
                dot(painter, &g, 4.0, y, 1.1, color);
                polyline(painter, &g, &[(7.0, y), (17.0, y)], st);
            }
        }
        Icon::Bolt => {
            closed(painter, &g, &[(11.5, 2.5), (4.5, 11.5), (9.5, 11.5), (8.5, 17.5), (15.5, 8.5), (10.5, 8.5)], st)
        }
        Icon::Cube => {
            closed(painter, &g, &[(10.0, 2.8), (16.4, 6.4), (16.4, 13.6), (10.0, 17.2), (3.6, 13.6), (3.6, 6.4)], st);
            polyline(painter, &g, &[(3.6, 6.4), (10.0, 10.0), (16.4, 6.4)], st);
            polyline(painter, &g, &[(10.0, 10.0), (10.0, 17.2)], st);
        }
        Icon::Star => {
            let c = g.p(10.0, 10.4);
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let r = if i % 2 == 0 { g.s(7.4) } else { g.s(3.2) };
                    c + Vec2::new(a.cos(), a.sin()) * r
                })
                .collect();
            painter.add(PathShape::closed_line(pts, PathStroke::from(st)));
        }
        Icon::External => {
            polyline(painter, &g, &[(11.0, 3.6), (16.4, 3.6), (16.4, 9.0)], st);
            polyline(painter, &g, &[(16.2, 3.8), (9.0, 11.0)], st);
            polyline(painter, &g, &[(14.0, 12.0), (14.0, 16.4), (3.6, 16.4), (3.6, 6.0), (8.0, 6.0)], st);
        }
        Icon::Copy => {
            rrect(painter, &g, 7.0, 7.0, 16.6, 16.6, 1.6, st);
            polyline(painter, &g, &[(4.0, 12.6), (3.4, 12.6), (3.4, 3.4), (12.6, 3.4), (12.6, 4.0)], st);
        }
        Icon::Warning => {
            closed(painter, &g, &[(10.0, 3.0), (17.6, 16.4), (2.4, 16.4)], st);
            polyline(painter, &g, &[(10.0, 8.0), (10.0, 11.6)], st);
            dot(painter, &g, 10.0, 14.0, 1.0, color);
        }
        Icon::Info => {
            circle(painter, &g, 10.0, 10.0, 7.2, st);
            polyline(painter, &g, &[(10.0, 9.0), (10.0, 13.8)], st);
            dot(painter, &g, 10.0, 6.4, 1.0, color);
        }
        Icon::Server => {
            rrect(painter, &g, 3.4, 3.4, 16.6, 9.0, 1.4, st);
            rrect(painter, &g, 3.4, 11.0, 16.6, 16.6, 1.4, st);
            dot(painter, &g, 6.4, 6.2, 0.9, color);
            dot(painter, &g, 6.4, 13.8, 0.9, color);
        }
        Icon::World => {
            circle(painter, &g, 10.0, 10.0, 7.2, st);
            curve(painter, &g, [(4.0, 6.0), (8.0, 7.0), (7.0, 11.0), (4.2, 13.0)], st);
            curve(painter, &g, [(12.0, 3.4), (11.0, 7.0), (16.0, 8.0), (16.8, 10.6)], st);
        }
        Icon::Image => {
            rrect(painter, &g, 3.0, 4.0, 17.0, 16.0, 1.8, st);
            dot(painter, &g, 7.4, 8.2, 1.4, color);
            polyline(painter, &g, &[(3.4, 14.6), (8.6, 10.6), (12.0, 13.4), (14.2, 11.6), (16.6, 13.6)], st);
        }
        Icon::Filter => {
            closed(painter, &g, &[(3.2, 4.0), (16.8, 4.0), (11.6, 10.4), (11.6, 16.0), (8.4, 14.4), (8.4, 10.4)], st)
        }
        Icon::Minimize => polyline(painter, &g, &[(5.0, 10.0), (15.0, 10.0)], st),
        Icon::Maximize => rrect(painter, &g, 5.0, 5.0, 15.0, 15.0, 1.2, st),
        Icon::Restore => {
            rrect(painter, &g, 4.5, 7.5, 12.5, 15.5, 1.2, st);
            polyline(painter, &g, &[(7.5, 7.5), (7.5, 4.5), (15.5, 4.5), (15.5, 12.5), (12.5, 12.5)], st);
        }
        Icon::Sort => {
            polyline(painter, &g, &[(6.0, 15.5), (6.0, 4.5)], st);
            polyline(painter, &g, &[(3.4, 7.2), (6.0, 4.4), (8.6, 7.2)], st);
            polyline(painter, &g, &[(14.0, 4.5), (14.0, 15.5)], st);
            polyline(painter, &g, &[(11.4, 12.8), (14.0, 15.6), (16.6, 12.8)], st);
        }
        Icon::Heart => {
            curve(painter, &g, [(10.0, 16.6), (2.0, 11.0), (2.8, 3.6), (10.0, 6.4)], st);
            curve(painter, &g, [(10.0, 16.6), (18.0, 11.0), (17.2, 3.6), (10.0, 6.4)], st);
        }
        Icon::Layers => {
            closed(painter, &g, &[(10.0, 3.0), (17.0, 7.0), (10.0, 11.0), (3.0, 7.0)], st);
            polyline(painter, &g, &[(3.0, 10.4), (10.0, 14.4), (17.0, 10.4)], st);
            polyline(painter, &g, &[(3.0, 13.6), (10.0, 17.4), (17.0, 13.6)], st);
        }
        Icon::Sun => {
            circle(painter, &g, 10.0, 10.0, 3.4, st);
            let c = g.p(10.0, 10.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::new(a.cos(), a.sin());
                painter.line_segment([c + d * g.s(5.6), c + d * g.s(7.6)], st);
            }
        }
        Icon::Puzzle => {
            closed(
                painter,
                &g,
                &[
                    (4.0, 6.0),
                    (8.0, 6.0),
                    (8.0, 4.0),
                    (11.0, 4.0),
                    (11.0, 6.0),
                    (15.0, 6.0),
                    (15.0, 10.0),
                    (17.0, 10.0),
                    (17.0, 13.0),
                    (15.0, 13.0),
                    (15.0, 16.4),
                    (4.0, 16.4),
                ],
                st,
            );
        }
        Icon::Wrench => {
            polyline(painter, &g, &[(4.0, 16.0), (10.6, 9.4)], Stroke::new(w * 1.4, color));
            circle(painter, &g, 13.0, 7.0, 3.6, st);
        }
        Icon::Key => {
            circle(painter, &g, 6.6, 13.4, 3.2, st);
            polyline(painter, &g, &[(9.0, 11.0), (16.4, 3.6)], st);
            polyline(painter, &g, &[(13.6, 6.4), (15.6, 8.4)], st);
        }
        Icon::Sparkle => fan(
            painter,
            &g,
            (10.0, 10.0),
            &[(10.0, 2.6), (11.6, 8.4), (17.4, 10.0), (11.6, 11.6), (10.0, 17.4), (8.4, 11.6), (2.6, 10.0), (8.4, 8.4)],
            color,
        ),
    }
}

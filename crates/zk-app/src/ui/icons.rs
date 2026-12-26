//! Crisp vector icon set rendered directly via `egui::Painter`.
//!
//! Zero external crates and zero icon-font memory overhead: every icon is
//! authored on a normalized 24×24 viewBox and scales sharply at any DPI.

use std::f32::consts::TAU;

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke};

/// Vector icons used across the desktop shell, cards, tabs and buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Clock,
    Dashboard,
    Desktop,
    Bolt,
    Calendar,
    Users,
    Settings,
    MenuFold,
    MenuUnfold,
    Refresh,
    Search,
    Download,
    Sync,
    Radar,
    Plug,
    Info,
    Play,
    Stop,
    Trash,
    Plus,
    Copy,
    Key,
    Database,
    Audit,
    Sun,
    Moon,
    Globe,
    Logout,
    Close,
    ChevronLeft,
    ChevronRight,
    Check,
    Warning,
    Inbox,
}

/// Allocate an exact `size × size` square and paint `icon` in `color`.
pub fn draw(ui: &mut egui::Ui, size: f32, icon: Icon, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, icon, color);
    }
    response
}

/// Paint `icon` fitted into `rect` using a normalized 24×24 coordinate space.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - egui::vec2(side * 0.5, side * 0.5);
    let scale = side / 24.0;
    let stroke_w = (side * 0.095).clamp(1.25, 2.2);
    let stroke = Stroke::new(stroke_w, color);

    let pt = |x: f32, y: f32| Pos2::new(origin.x + x * scale, origin.y + y * scale);
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
        painter.line_segment([pt(x1, y1), pt(x2, y2)], stroke);
    };
    let poly = |pts: &[(f32, f32)]| {
        let mapped: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(x, y)).collect();
        painter.add(Shape::line(mapped, stroke));
    };
    let closed = |pts: &[(f32, f32)]| {
        let mapped: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(x, y)).collect();
        painter.add(Shape::closed_line(mapped, stroke));
    };
    let box_stroke = |x1: f32, y1: f32, x2: f32, y2: f32, r: f32| {
        painter.rect_stroke(
            Rect::from_min_max(pt(x1, y1), pt(x2, y2)),
            CornerRadius::same((r * scale).round().max(0.0) as u8),
            stroke,
            egui::StrokeKind::Middle,
        );
    };
    let arc = |cx: f32, cy: f32, radius: f32, start_deg: f32, end_deg: f32, steps: usize| {
        let start = start_deg.to_radians();
        let end = end_deg.to_radians();
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let a = start + (end - start) * t;
                pt(cx + a.cos() * radius, cy + a.sin() * radius)
            })
            .collect();
        painter.add(Shape::line(pts, stroke));
    };

    match icon {
        Icon::Clock => {
            painter.circle_stroke(pt(12.0, 12.0), 8.5 * scale, stroke);
            poly(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.0)]);
        }
        Icon::Dashboard => {
            box_stroke(3.5, 3.5, 10.5, 11.0, 2.0);
            box_stroke(13.5, 3.5, 20.5, 8.0, 2.0);
            box_stroke(13.5, 11.0, 20.5, 20.5, 2.0);
            box_stroke(3.5, 14.0, 10.5, 20.5, 2.0);
        }
        Icon::Desktop => {
            box_stroke(3.0, 4.0, 21.0, 16.5, 2.0);
            line(12.0, 16.5, 12.0, 20.0);
            line(8.0, 20.0, 16.0, 20.0);
        }
        Icon::Bolt => {
            closed(&[
                (13.5, 2.8),
                (5.0, 13.5),
                (11.6, 13.5),
                (10.5, 21.2),
                (19.0, 10.5),
                (12.4, 10.5),
            ]);
        }
        Icon::Calendar => {
            box_stroke(3.5, 5.0, 20.5, 20.5, 2.0);
            line(3.5, 10.0, 20.5, 10.0);
            line(8.0, 3.0, 8.0, 6.5);
            line(16.0, 3.0, 16.0, 6.5);
            painter.circle_filled(pt(8.5, 14.5), 1.1 * scale, color);
            painter.circle_filled(pt(12.0, 14.5), 1.1 * scale, color);
            painter.circle_filled(pt(15.5, 14.5), 1.1 * scale, color);
            painter.circle_filled(pt(8.5, 17.5), 1.1 * scale, color);
            painter.circle_filled(pt(12.0, 17.5), 1.1 * scale, color);
        }
        Icon::Users => {
            painter.circle_stroke(pt(9.5, 8.0), 3.3 * scale, stroke);
            arc(9.5, 20.2, 6.0, 205.0, 335.0, 16);
            arc(16.2, 8.4, 2.6, 250.0, 440.0, 12);
            arc(16.5, 19.8, 4.8, 255.0, 335.0, 10);
        }
        Icon::Settings => {
            painter.circle_stroke(pt(12.0, 12.0), 3.1 * scale, stroke);
            painter.circle_stroke(pt(12.0, 12.0), 6.6 * scale, stroke);
            for i in 0..8 {
                let angle = (i as f32 / 8.0) * TAU;
                let (c, s) = (angle.cos(), angle.sin());
                line(
                    12.0 + c * 6.8,
                    12.0 + s * 6.8,
                    12.0 + c * 9.3,
                    12.0 + s * 9.3,
                );
            }
        }
        Icon::MenuFold => {
            line(4.0, 6.0, 20.0, 6.0);
            line(10.5, 12.0, 20.0, 12.0);
            line(4.0, 18.0, 20.0, 18.0);
            poly(&[(7.5, 9.2), (4.2, 12.0), (7.5, 14.8)]);
        }
        Icon::MenuUnfold => {
            line(4.0, 6.0, 20.0, 6.0);
            line(10.5, 12.0, 20.0, 12.0);
            line(4.0, 18.0, 20.0, 18.0);
            poly(&[(4.2, 9.2), (7.5, 12.0), (4.2, 14.8)]);
        }
        Icon::Refresh => {
            arc(12.0, 12.0, 7.6, 25.0, 315.0, 24);
            poly(&[(16.2, 3.8), (18.4, 7.2), (14.4, 7.6)]);
        }
        Icon::Search => {
            painter.circle_stroke(pt(10.8, 10.8), 6.3 * scale, stroke);
            line(15.5, 15.5, 20.2, 20.2);
        }
        Icon::Download => {
            line(12.0, 4.0, 12.0, 15.0);
            poly(&[(7.5, 10.8), (12.0, 15.4), (16.5, 10.8)]);
            poly(&[(4.0, 16.5), (4.0, 19.8), (20.0, 19.8), (20.0, 16.5)]);
        }
        Icon::Sync => {
            arc(12.0, 12.0, 7.4, 200.0, 330.0, 14);
            poly(&[(17.0, 4.8), (18.6, 8.6), (14.6, 8.2)]);
            arc(12.0, 12.0, 7.4, 20.0, 150.0, 14);
            poly(&[(7.0, 19.2), (5.4, 15.4), (9.4, 15.8)]);
        }
        Icon::Radar => {
            painter.circle_stroke(pt(12.0, 12.0), 8.2 * scale, stroke);
            painter.circle_stroke(pt(12.0, 12.0), 4.6 * scale, stroke);
            line(12.0, 12.0, 17.8, 6.2);
            painter.circle_filled(pt(12.0, 12.0), 1.4 * scale, color);
        }
        Icon::Plug => {
            line(9.0, 3.8, 9.0, 8.2);
            line(15.0, 3.8, 15.0, 8.2);
            box_stroke(6.5, 8.2, 17.5, 13.8, 3.0);
            line(12.0, 13.8, 12.0, 20.2);
        }
        Icon::Info => {
            painter.circle_stroke(pt(12.0, 12.0), 8.5 * scale, stroke);
            line(12.0, 11.2, 12.0, 16.5);
            painter.circle_filled(pt(12.0, 7.8), 1.2 * scale, color);
        }
        Icon::Play => {
            closed(&[(7.0, 5.2), (19.0, 12.0), (7.0, 18.8)]);
        }
        Icon::Stop => {
            box_stroke(6.0, 6.0, 18.0, 18.0, 2.0);
        }
        Icon::Trash => {
            line(4.5, 6.5, 19.5, 6.5);
            poly(&[(9.0, 6.5), (9.0, 4.0), (15.0, 4.0), (15.0, 6.5)]);
            poly(&[(6.5, 6.5), (7.5, 20.0), (16.5, 20.0), (17.5, 6.5)]);
            line(10.3, 10.5, 10.5, 16.2);
            line(13.7, 10.5, 13.5, 16.2);
        }
        Icon::Plus => {
            line(12.0, 5.0, 12.0, 19.0);
            line(5.0, 12.0, 19.0, 12.0);
        }
        Icon::Copy => {
            box_stroke(8.5, 8.5, 19.5, 19.5, 2.0);
            poly(&[
                (15.5, 8.5),
                (15.5, 4.8),
                (4.8, 4.8),
                (4.8, 15.5),
                (8.5, 15.5),
            ]);
        }
        Icon::Key => {
            painter.circle_stroke(pt(8.0, 12.0), 4.0 * scale, stroke);
            line(12.0, 12.0, 20.5, 12.0);
            line(17.5, 12.0, 17.5, 15.5);
            line(20.0, 12.0, 20.0, 14.8);
        }
        Icon::Database => {
            // Top ellipse + cylinder sides + bottom arc.
            painter.add(Shape::closed_line(
                ellipse_pts(pt, 12.0, 6.5, 7.2, 2.6, 20),
                stroke,
            ));
            line(4.8, 6.5, 4.8, 17.5);
            line(19.2, 6.5, 19.2, 17.5);
            painter.add(Shape::line(
                ellipse_arc(pt, (12.0, 12.0), (7.2, 2.5), 0.0, 180.0, 14),
                stroke,
            ));
            painter.add(Shape::line(
                ellipse_arc(pt, (12.0, 17.5), (7.2, 2.6), 0.0, 180.0, 14),
                stroke,
            ));
        }
        Icon::Audit => {
            box_stroke(5.0, 3.5, 19.0, 20.5, 2.0);
            line(8.5, 8.5, 15.5, 8.5);
            line(8.5, 12.2, 15.5, 12.2);
            line(8.5, 15.9, 12.8, 15.9);
        }
        Icon::Sun => {
            painter.circle_stroke(pt(12.0, 12.0), 4.2 * scale, stroke);
            for i in 0..8 {
                let angle = (i as f32 / 8.0) * TAU;
                let (c, s) = (angle.cos(), angle.sin());
                line(
                    12.0 + c * 6.8,
                    12.0 + s * 6.8,
                    12.0 + c * 9.5,
                    12.0 + s * 9.5,
                );
            }
        }
        Icon::Moon => {
            arc(13.0, 12.0, 7.8, 65.0, 300.0, 20);
            arc(16.6, 9.2, 5.8, 125.0, 240.0, 14);
        }
        Icon::Globe => {
            painter.circle_stroke(pt(12.0, 12.0), 8.2 * scale, stroke);
            painter.add(Shape::closed_line(
                ellipse_pts(pt, 12.0, 12.0, 3.6, 8.2, 20),
                stroke,
            ));
            line(4.2, 9.2, 19.8, 9.2);
            line(4.2, 14.8, 19.8, 14.8);
        }
        Icon::Logout => {
            poly(&[(10.0, 4.2), (4.5, 4.2), (4.5, 19.8), (10.0, 19.8)]);
            line(9.5, 12.0, 19.5, 12.0);
            poly(&[(15.8, 8.2), (19.6, 12.0), (15.8, 15.8)]);
        }
        Icon::Close => {
            line(6.2, 6.2, 17.8, 17.8);
            line(17.8, 6.2, 6.2, 17.8);
        }
        Icon::ChevronLeft => {
            poly(&[(14.8, 6.2), (9.0, 12.0), (14.8, 17.8)]);
        }
        Icon::ChevronRight => {
            poly(&[(9.2, 6.2), (15.0, 12.0), (9.2, 17.8)]);
        }
        Icon::Check => {
            poly(&[(4.8, 12.6), (9.6, 17.4), (19.4, 6.8)]);
        }
        Icon::Warning => {
            closed(&[(12.0, 4.0), (20.5, 19.2), (3.5, 19.2)]);
            line(12.0, 9.6, 12.0, 14.0);
            painter.circle_filled(pt(12.0, 16.8), 1.1 * scale, color);
        }
        Icon::Inbox => {
            closed(&[
                (4.5, 12.5),
                (7.5, 5.5),
                (16.5, 5.5),
                (19.5, 12.5),
                (19.5, 19.0),
                (4.5, 19.0),
            ]);
            poly(&[
                (4.5, 12.5),
                (9.0, 12.5),
                (10.3, 15.0),
                (13.7, 15.0),
                (15.0, 12.5),
                (19.5, 12.5),
            ]);
        }
    }
}

fn ellipse_pts(
    pt: impl Fn(f32, f32) -> Pos2,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    steps: usize,
) -> Vec<Pos2> {
    (0..steps)
        .map(|i| {
            let a = (i as f32 / steps as f32) * TAU;
            pt(cx + a.cos() * rx, cy + a.sin() * ry)
        })
        .collect()
}

fn ellipse_arc(
    pt: impl Fn(f32, f32) -> Pos2,
    (cx, cy): (f32, f32),
    (rx, ry): (f32, f32),
    start_deg: f32,
    end_deg: f32,
    steps: usize,
) -> Vec<Pos2> {
    let start = start_deg.to_radians();
    let end = end_deg.to_radians();
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start + (end - start) * t;
            pt(cx + a.cos() * rx, cy + a.sin() * ry)
        })
        .collect()
}

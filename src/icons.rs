//! Small line icons drawn with the painter (no icon font needed).

use std::f32::consts::TAU;

use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Refresh,
    Folder,
    Search,
    ChevronUp,
    ChevronDown,
    ChevronRight,
    /// Up and down chevrons: "expand all".
    Expand,
    Copy,
    Comment,
    Check,
    Gear,
    Close,
    /// A window with a side panel.
    Sidebar,
}

pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = Stroke::new((s / 9.0).max(1.4), color);
    // Map a point given in a 24x24 design grid to screen space.
    let p = |x: f32, y: f32| pos2(c.x + (x - 12.0) * s / 24.0, c.y + (y - 12.0) * s / 24.0);

    match icon {
        Icon::ChevronUp => {
            painter.line(vec![p(6.0, 15.0), p(12.0, 9.0), p(18.0, 15.0)], stroke);
        }
        Icon::ChevronDown => {
            painter.line(vec![p(6.0, 9.0), p(12.0, 15.0), p(18.0, 9.0)], stroke);
        }
        Icon::Expand => {
            painter.line(vec![p(7.0, 9.5), p(12.0, 4.5), p(17.0, 9.5)], stroke);
            painter.line(vec![p(7.0, 14.5), p(12.0, 19.5), p(17.0, 14.5)], stroke);
        }
        Icon::ChevronRight => {
            painter.line(vec![p(9.0, 6.0), p(15.0, 12.0), p(9.0, 18.0)], stroke);
        }
        Icon::Check => {
            painter.line(vec![p(5.0, 12.5), p(10.0, 17.5), p(19.0, 7.0)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(p(11.0, 11.0), 7.0 * s / 24.0, stroke);
            painter.line_segment([p(16.0, 16.0), p(20.0, 20.0)], stroke);
        }
        Icon::Refresh => {
            // 300° arc with an arrow head at its end.
            let r = 8.0 * s / 24.0;
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = -TAU * 0.20 + TAU * 0.83 * (i as f32 / 24.0);
                    c + vec2(a.cos(), a.sin()) * r
                })
                .collect();
            let end = *pts.last().unwrap();
            painter.line(pts, stroke);
            let a = -TAU * 0.20 + TAU * 0.83;
            let tangent = vec2(-a.sin(), a.cos());
            let normal = vec2(a.cos(), a.sin());
            let head = s * 0.17;
            painter.line(
                vec![end - tangent * head + normal * head * 0.6, end, end - tangent * head - normal * head * 0.9],
                stroke,
            );
        }
        Icon::Folder => {
            painter.line(
                vec![
                    p(3.0, 18.0),
                    p(3.0, 6.0),
                    p(9.0, 6.0),
                    p(11.0, 8.0),
                    p(21.0, 8.0),
                    p(21.0, 18.0),
                    p(3.0, 18.0),
                ],
                stroke,
            );
        }
        Icon::Gear => {
            // Eight teeth around a ring, and the hole in the middle.
            let ring = 6.5 * s / 24.0;
            painter.circle_stroke(c, ring, stroke);
            painter.circle_stroke(c, 2.6 * s / 24.0, stroke);
            for i in 0..8 {
                let a = TAU * i as f32 / 8.0;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * ring, c + dir * (9.5 * s / 24.0)], Stroke::new(stroke.width * 1.6, color));
            }
        }
        Icon::Close => {
            painter.line_segment([p(6.0, 6.0), p(18.0, 18.0)], stroke);
            painter.line_segment([p(18.0, 6.0), p(6.0, 18.0)], stroke);
        }
        Icon::Sidebar => {
            let r = CornerRadius::same((s / 7.0) as u8);
            painter.rect_stroke(Rect::from_min_max(p(3.0, 4.5), p(21.0, 19.5)), r, stroke, StrokeKind::Middle);
            painter.line_segment([p(9.5, 4.5), p(9.5, 19.5)], stroke);
        }
        Icon::Comment => {
            // A speech bubble with its tail at the bottom left.
            painter.add(eframe::egui::Shape::closed_line(
                vec![p(4.0, 5.0), p(20.0, 5.0), p(20.0, 16.0), p(11.0, 16.0), p(7.0, 20.0), p(7.0, 16.0), p(4.0, 16.0)],
                stroke,
            ));
        }
        Icon::Copy => {
            let r = CornerRadius::same((s / 8.0) as u8);
            painter.rect_stroke(Rect::from_min_max(p(9.0, 9.0), p(20.0, 20.0)), r, stroke, StrokeKind::Middle);
            painter.line(vec![p(5.0, 15.0), p(5.0, 4.0), p(15.0, 4.0)], stroke);
        }
    }
}

use super::{Color32, Pos2, Rect, Stroke, Vec2, egui};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Clock,
    Sound,
    Lock,
    Pause,
    Motion,
    Shield,
    Dashboard,
    SidebarCollapse,
    Cpu,
    Memory,
    Network,
    Processes,
    Battery,
    Download,
    Upload,
    Chart,
    Gpu,
    Temperature,
    Disk,
}

pub(super) fn icon(ui: &mut egui::Ui, kind: Icon, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui, kind, color, rect);
}

pub(super) fn paint_icon(ui: &egui::Ui, kind: Icon, color: Color32, rect: Rect) {
    let p = ui.painter();
    let size = rect.width();
    let stroke = Stroke::new((size / 11.).max(1.25), color);
    let c = rect.center();
    let l = rect.left() + size * 0.16;
    let r = rect.right() - size * 0.16;
    let t = rect.top() + size * 0.16;
    let b = rect.bottom() - size * 0.16;
    match kind {
        Icon::Clock => {
            p.circle_stroke(c, size * 0.36, stroke);
            p.line_segment([c, Pos2::new(c.x, t + size * 0.09)], stroke);
            p.line_segment([c, c + Vec2::new(size * 0.17, size * 0.08)], stroke);
        }
        Icon::Sound => {
            let v = |x, y| c + Vec2::new(x, y) * size;
            p.add(egui::Shape::convex_polygon(
                vec![
                    v(-0.38, -0.13),
                    v(-0.22, -0.13),
                    v(-0.03, -0.32),
                    v(-0.03, 0.32),
                    v(-0.22, 0.13),
                    v(-0.38, 0.13),
                ],
                color,
                Stroke::NONE,
            ));
            for radius in [0.21, 0.38] {
                p.add(egui::Shape::line(
                    (-6..=6)
                        .map(|i| c + Vec2::angled(i as f32 * 0.14) * size * radius)
                        .collect(),
                    stroke,
                ));
            }
        }
        Icon::Pause => {
            for x in [-0.17, 0.17] {
                p.rect_filled(
                    Rect::from_center_size(
                        c + Vec2::new(size * x, 0.),
                        Vec2::new(size * 0.18, size * 0.65),
                    ),
                    2.,
                    color,
                );
            }
        }
        Icon::Motion => {
            for i in -1..=1 {
                let v = c + Vec2::new(0., i as f32 * size * 0.23);
                p.line_segment(
                    [
                        v - Vec2::new(size * 0.36, 0.),
                        v + Vec2::new(size * if i == 0 { 0.12 } else { 0.35 }, 0.),
                    ],
                    stroke,
                );
            }
        }
        Icon::Lock => {
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(l, c.y - size * 0.08), Pos2::new(r, b)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.add(egui::Shape::line(
                (0..=12)
                    .map(|i| {
                        c + Vec2::new(0., -size * 0.08)
                            + Vec2::angled(-i as f32 * std::f32::consts::PI / 12.) * size * 0.21
                    })
                    .collect(),
                stroke,
            ));
        }
        Icon::Shield => {
            let v = |x, y| c + Vec2::new(x, y) * size;
            p.add(egui::Shape::closed_line(
                vec![
                    v(0., -0.38),
                    v(0.32, -0.25),
                    v(0.28, 0.16),
                    v(0., 0.38),
                    v(-0.28, 0.16),
                    v(-0.32, -0.25),
                ],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![v(-0.15, 0.), v(-0.04, 0.11), v(0.15, -0.1)],
                stroke,
            ));
        }
        Icon::Dashboard => {
            for (x, y) in [
                (l, t),
                (c.x + size * 0.06, t),
                (l, c.y + size * 0.06),
                (c.x + size * 0.06, c.y + size * 0.06),
            ] {
                p.rect_stroke(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::splat(size * 0.28)),
                    2.,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        Icon::SidebarCollapse => {
            let left = l + size * 0.08;
            let right = r - size * 0.08;
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(left, t), Pos2::new(right, b)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            let divider = left + size * 0.32;
            p.line_segment([Pos2::new(divider, t), Pos2::new(divider, b)], stroke);
            let (tip, direction) = (left + size * 0.19, 1.);
            p.line_segment(
                [
                    Pos2::new(tip - direction * size * 0.06, c.y - size * 0.12),
                    Pos2::new(tip, c.y),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(tip, c.y),
                    Pos2::new(tip - direction * size * 0.06, c.y + size * 0.12),
                ],
                stroke,
            );
        }
        Icon::Cpu => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(size * 0.58)),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(size * 0.23)),
                1.,
                stroke,
                egui::StrokeKind::Inside,
            );
            for x in [c.x - size * 0.2, c.x + size * 0.2] {
                p.line_segment([Pos2::new(x, t), Pos2::new(x, t - size * 0.10)], stroke);
                p.line_segment([Pos2::new(x, b), Pos2::new(x, b + size * 0.10)], stroke);
            }
        }
        Icon::Memory => {
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(l, t + size * 0.20), Pos2::new(r, b - size * 0.05)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment([Pos2::new(l, c.y), Pos2::new(r, c.y)], stroke);
            for x in [l + size * 0.18, c.x, r - size * 0.18] {
                p.line_segment(
                    [Pos2::new(x, b - size * 0.05), Pos2::new(x, b + size * 0.10)],
                    stroke,
                );
            }
        }
        Icon::Network => {
            p.circle_stroke(c, size * 0.34, stroke);
            p.line_segment([Pos2::new(l, c.y), Pos2::new(r, c.y)], stroke);
            p.line_segment([Pos2::new(c.x, t), Pos2::new(c.x, b)], stroke);
        }
        Icon::Processes => {
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [t + size * 0.25, c.y, b - size * 0.25] {
                p.line_segment(
                    [Pos2::new(l + size * 0.22, y), Pos2::new(r - size * 0.14, y)],
                    stroke,
                );
            }
        }
        Icon::Battery => {
            p.rect_stroke(
                Rect::from_min_max(
                    Pos2::new(l, t + size * 0.24),
                    Pos2::new(r - size * 0.13, b - size * 0.24),
                ),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    Pos2::new(r - size * 0.13, c.y - size * 0.10),
                    Pos2::new(r, c.y - size * 0.10),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(r - size * 0.13, c.y + size * 0.10),
                    Pos2::new(r, c.y + size * 0.10),
                ],
                stroke,
            );
        }
        Icon::Download | Icon::Upload => {
            let up = matches!(kind, Icon::Upload);
            let (from, to) = if up {
                (b - size * 0.18, t + size * 0.18)
            } else {
                (t + size * 0.18, b - size * 0.18)
            };
            p.line_segment([Pos2::new(c.x, from), Pos2::new(c.x, to)], stroke);
            let d = if up { 1. } else { -1. };
            p.line_segment(
                [
                    Pos2::new(c.x, to),
                    Pos2::new(c.x - size * 0.16, to + d * size * 0.16),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, to),
                    Pos2::new(c.x + size * 0.16, to + d * size * 0.16),
                ],
                stroke,
            );
        }
        Icon::Chart => {
            p.line_segment([Pos2::new(l, b), Pos2::new(l, t)], stroke);
            p.line_segment([Pos2::new(l, b), Pos2::new(r, b)], stroke);
            p.line_segment(
                [
                    Pos2::new(l + size * 0.14, b - size * 0.18),
                    Pos2::new(c.x, c.y + size * 0.04),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, c.y + size * 0.04),
                    Pos2::new(r - size * 0.10, t + size * 0.14),
                ],
                stroke,
            );
        }
        Icon::Gpu => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(size * 0.70, size * 0.46)),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.circle_stroke(c, size * 0.13, stroke);
            for y in [c.y - size * 0.14, c.y + size * 0.14] {
                p.line_segment([Pos2::new(l, y), Pos2::new(l - size * 0.10, y)], stroke);
            }
        }
        Icon::Temperature => {
            p.line_segment([Pos2::new(c.x, t), Pos2::new(c.x, b - size * 0.20)], stroke);
            p.circle_stroke(Pos2::new(c.x, b - size * 0.10), size * 0.16, stroke);
            p.line_segment(
                [
                    Pos2::new(c.x - size * 0.12, t),
                    Pos2::new(c.x + size * 0.12, t),
                ],
                stroke,
            );
        }
        Icon::Disk => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(size * 0.72, size * 0.58)),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    Pos2::new(l + size * 0.12, c.y),
                    Pos2::new(r - size * 0.12, c.y),
                ],
                stroke,
            );
            p.circle_filled(
                Pos2::new(r - size * 0.16, b - size * 0.16),
                size * 0.05,
                color,
            );
        }
    }
}

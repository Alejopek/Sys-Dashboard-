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
    System,
    Display,
    Terminal,
    Package,
    Bolt,
    Eye,
    EyeOff,
    Layers,
    Heart,
    Info,
    Apps,
    Search,
    Code,
    Document,
    Music,
    Picture,
    Gamepad,
    Graduation,
    Gear,
    Toolbox,
    Hammer,
    More,
    Globe,
}

pub(super) fn icon(ui: &mut egui::Ui, kind: Icon, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui, kind, color, rect);
}

pub(super) fn paint_icon(ui: &egui::Ui, kind: Icon, color: Color32, rect: Rect) {
    paint_icon_on(ui.painter(), kind, color, rect);
}

pub(super) fn paint_icon_on(p: &egui::Painter, kind: Icon, color: Color32, rect: Rect) {
    let size = rect.width();
    let stroke = Stroke::new((size / 11.).max(1.25), color);
    let c = rect.center();
    let l = rect.left() + size * 0.16;
    let r = rect.right() - size * 0.16;
    let t = rect.top() + size * 0.16;
    let b = rect.bottom() - size * 0.16;
    let v = |x: f32, y: f32| c + Vec2::new(x, y) * size;
    match kind {
        Icon::Search => {
            p.circle_stroke(v(-0.06, -0.06), size * 0.25, stroke);
            p.line_segment([v(0.13, 0.13), v(0.35, 0.35)], stroke);
        }
        Icon::Code => {
            for side in [-1., 1.] {
                p.add(egui::Shape::line(
                    vec![
                        v(0.18 * side, -0.22),
                        v(0.4 * side, 0.),
                        v(0.18 * side, 0.22),
                    ],
                    stroke,
                ));
            }
            p.line_segment([v(0.07, -0.29), v(-0.07, 0.29)], stroke);
        }
        Icon::Document => {
            p.add(egui::Shape::closed_line(
                vec![
                    v(-0.26, -0.36),
                    v(0.08, -0.36),
                    v(0.26, -0.18),
                    v(0.26, 0.36),
                    v(-0.26, 0.36),
                ],
                stroke,
            ));
            for y in [0., 0.17] {
                p.line_segment([v(-0.11, y), v(0.11, y)], stroke);
            }
        }
        Icon::Music => {
            p.add(egui::Shape::line(
                vec![v(-0.12, 0.24), v(-0.12, -0.26), v(0.3, -0.35), v(0.3, 0.16)],
                stroke,
            ));
            p.circle_filled(v(-0.22, 0.24), size * 0.12, color);
            p.circle_filled(v(0.2, 0.16), size * 0.12, color);
        }
        Icon::Picture => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(0.76, 0.62) * size),
                size * 0.11,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.circle_filled(v(-0.16, -0.1), size * 0.065, color);
            p.add(egui::Shape::line(
                vec![
                    v(-0.3, 0.2),
                    v(-0.1, 0.03),
                    v(0.02, 0.13),
                    v(0.15, -0.03),
                    v(0.3, 0.14),
                ],
                stroke,
            ));
        }
        Icon::Gamepad => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(0.86, 0.54) * size),
                size * 0.25,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment([v(-0.28, 0.), v(-0.08, 0.)], stroke);
            p.line_segment([v(-0.18, -0.1), v(-0.18, 0.1)], stroke);
            p.circle_filled(v(0.12, 0.06), size * 0.055, color);
            p.circle_filled(v(0.25, -0.06), size * 0.055, color);
        }
        Icon::Graduation => {
            p.add(egui::Shape::closed_line(
                vec![v(0., -0.29), v(0.42, -0.09), v(0., 0.11), v(-0.42, -0.09)],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![
                    v(-0.24, 0.02),
                    v(-0.24, 0.2),
                    v(0., 0.31),
                    v(0.24, 0.2),
                    v(0.24, 0.02),
                ],
                stroke,
            ));
        }
        Icon::Gear => {
            p.circle_stroke(c, size * 0.24, stroke);
            for i in 0..8 {
                let dir = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * size;
                p.line_segment([c + dir * 0.27, c + dir * 0.4], stroke);
            }
            p.circle_filled(c, size * 0.07, color);
        }
        Icon::Toolbox => {
            p.rect_stroke(
                Rect::from_min_max(v(-0.38, -0.14), v(0.38, 0.32)),
                size * 0.09,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.add(egui::Shape::line(
                vec![
                    v(-0.15, -0.14),
                    v(-0.15, -0.31),
                    v(0.15, -0.31),
                    v(0.15, -0.14),
                ],
                stroke,
            ));
            p.line_segment([v(-0.36, 0.06), v(0.36, 0.06)], stroke);
            p.line_segment([v(0., -0.02), v(0., 0.14)], stroke);
        }
        Icon::Hammer => {
            p.line_segment([v(-0.32, 0.34), v(0.06, -0.06)], stroke);
            p.line_segment(
                [v(-0.12, -0.26), v(0.26, 0.1)],
                Stroke::new(size * 0.22, color),
            );
        }
        Icon::More => {
            for x in [-0.27, 0., 0.27] {
                p.circle_filled(v(x, 0.), size * 0.085, color);
            }
        }
        Icon::System => {
            let screen = Rect::from_min_max(
                Pos2::new(l + size * 0.06, t + size * 0.08),
                Pos2::new(r - size * 0.06, b - size * 0.2),
            );
            p.rect_stroke(screen, 2., stroke, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(l - size * 0.06, b - size * 0.06),
                    Pos2::new(r + size * 0.06, b - size * 0.06),
                ],
                stroke,
            );
        }
        Icon::Display => {
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b - size * 0.2)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment([Pos2::new(c.x, b - size * 0.2), Pos2::new(c.x, b)], stroke);
            p.line_segment(
                [
                    Pos2::new(c.x - size * 0.16, b),
                    Pos2::new(c.x + size * 0.16, b),
                ],
                stroke,
            );
        }
        Icon::Apps => {
            // The nine dots of an app drawer, unlike the four tiles of the overview.
            for i in 0..9 {
                let cell = Vec2::new((i % 3) as f32 - 1., (i / 3) as f32 - 1.);
                p.circle_filled(c + cell * size * 0.27, size * 0.085, color);
            }
        }
        Icon::Terminal => {
            p.add(egui::Shape::line(
                vec![v(-0.3, -0.24), v(-0.06, 0.), v(-0.3, 0.24)],
                stroke,
            ));
            p.line_segment([v(0.04, 0.26), v(0.32, 0.26)], stroke);
        }
        Icon::Package => {
            p.add(egui::Shape::closed_line(
                vec![
                    v(0., -0.36),
                    v(0.32, -0.18),
                    v(0.32, 0.18),
                    v(0., 0.36),
                    v(-0.32, 0.18),
                    v(-0.32, -0.18),
                ],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![v(-0.32, -0.18), v(0., 0.), v(0.32, -0.18)],
                stroke,
            ));
            p.line_segment([v(0., 0.), v(0., 0.36)], stroke);
        }
        Icon::Bolt => {
            // Two triangles, since the bolt is concave.
            for points in [
                [v(0.1, -0.4), v(-0.26, 0.07), v(0.06, 0.07)],
                [v(-0.1, 0.4), v(0.26, -0.07), v(-0.06, -0.07)],
            ] {
                p.add(egui::Shape::convex_polygon(
                    points.to_vec(),
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Icon::Eye | Icon::EyeOff => {
            for side in [-1., 1.] {
                p.add(egui::Shape::line(
                    (0..=12)
                        .map(|i| {
                            let u = i as f32 / 12.;
                            let y = (u * std::f32::consts::PI).sin() * 0.25 * side;
                            c + Vec2::new((u - 0.5) * 0.82, y) * size
                        })
                        .collect(),
                    stroke,
                ));
            }
            p.circle_filled(c, size * 0.11, color);
            if matches!(kind, Icon::EyeOff) {
                let v = Vec2::splat(size * 0.32);
                p.line_segment([c - v, c + v], stroke);
            }
        }
        Icon::Layers => {
            for (i, y) in [-0.14_f32, 0.04, 0.22].into_iter().enumerate() {
                let v = |x: f32, dy: f32| c + Vec2::new(x, y + dy) * size;
                let mut points = vec![v(-0.34, 0.), v(0., 0.17), v(0.34, 0.)];
                if i == 0 {
                    points.extend([v(0., -0.17), v(-0.34, 0.)]);
                }
                p.add(egui::Shape::line(points, stroke));
            }
        }
        Icon::Info => {
            p.circle_stroke(c, size * 0.36, stroke);
            p.circle_filled(c - Vec2::new(0., size * 0.16), size * 0.055, color);
            p.line_segment(
                [
                    c - Vec2::new(0., size * 0.02),
                    c + Vec2::new(0., size * 0.18),
                ],
                stroke,
            );
        }
        Icon::Heart => {
            p.add(egui::Shape::closed_line(
                (0..28)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::TAU / 28.;
                        let x = 16. * a.sin().powi(3);
                        let y = 13. * a.cos()
                            - 5. * (2. * a).cos()
                            - 2. * (3. * a).cos()
                            - (4. * a).cos();
                        c + Vec2::new(x, -y - 1.5) * size * 0.0215
                    })
                    .collect(),
                stroke,
            ));
        }
        Icon::Clock => {
            p.circle_stroke(c, size * 0.36, stroke);
            p.line_segment([c, Pos2::new(c.x, t + size * 0.09)], stroke);
            p.line_segment([c, c + Vec2::new(size * 0.17, size * 0.08)], stroke);
        }
        Icon::Sound => {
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
        Icon::Globe => {
            let radius = size * 0.4;
            p.circle_stroke(c, radius, stroke);
            p.add(egui::Shape::ellipse_stroke(
                c,
                Vec2::new(radius * 0.42, radius),
                stroke,
            ));
            for side in [-1., 1.] {
                let y = c.y + side * radius * 0.36;
                let half = radius * 0.93;
                p.line_segment([Pos2::new(c.x - half, y), Pos2::new(c.x + half, y)], stroke);
            }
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
                    Pos2::new(l, t + size * 0.12),
                    Pos2::new(r - size * 0.13, b - size * 0.12),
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

//! Icons that act out what they do. `t` runs from 0 at rest to 1 and always ends in the same drawing.
use crate::app::with_alpha;
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Branch,
    Bug,
    Spark,
    Package,
    Copy,
    Refresh,
    Check,
    Cloud,
    Keyboard,
    Picture,
    Drop,
    Undo,
    Contrast,
}

/// Out and back, for gestures that return to rest.
fn swing(t: f32) -> f32 {
    (t * PI).sin()
}

pub(super) fn paint(p: &Painter, kind: Glyph, c: Color32, at: Pos2, size: f32, t: f32) {
    let v = |x: f32, y: f32| at + vec2(x, y) * size;
    let pen = Stroke::new((size / 11.).max(1.5), c);
    match kind {
        Glyph::Branch => {
            // A commit leaves the trunk and reaches the new branch.
            p.line_segment([v(-0.22, -0.2), v(-0.22, 0.2)], pen);
            let curve = |u: f32| {
                let angle = u * PI / 2.;
                v(-0.22 + 0.44 * angle.sin(), 0.16 - 0.3 * (1. - angle.cos()))
            };
            p.add(Shape::line(
                (0..=12).map(|i| curve(i as f32 / 12.)).collect(),
                pen,
            ));
            for point in [v(-0.22, -0.3), v(-0.22, 0.3), v(0.22, -0.24)] {
                p.circle_stroke(point, size * 0.1, pen);
            }
            if t > 0. && t < 1. {
                p.circle_filled(curve(t), size * 0.09, c);
            }
        }
        Glyph::Bug => {
            let shake = (t * TAU * 2.).sin() * (1. - t) * 0.1;
            for (i, y) in [-0.1_f32, 0.08, 0.26].into_iter().enumerate() {
                for side in [-1., 1.] {
                    let step = shake * if i % 2 == 0 { side } else { -side };
                    p.line_segment(
                        [
                            v(side * 0.17, y),
                            v(side * 0.38, y - 0.06 + i as f32 * 0.06 + step),
                        ],
                        pen,
                    );
                }
            }
            for side in [-1., 1.] {
                p.line_segment([v(side * 0.08, -0.22), v(side * 0.2, -0.38 + shake)], pen);
            }
            let body = Rect::from_center_size(v(0., 0.07), vec2(0.36, 0.56) * size);
            p.rect_stroke(body, size * 0.18, pen, StrokeKind::Middle);
            p.line_segment([v(0., -0.08), v(0., 0.34)], pen);
        }
        Glyph::Spark => {
            for (x, y, r, delay) in [(-0.08, 0.06, 0.34, 0.), (0.27, -0.25, 0.15, 0.35)] {
                let pulse = swing(((t - delay) / 0.65).clamp(0., 1.));
                star(
                    p,
                    v(x, y),
                    size * r * (1. + 0.25 * pulse),
                    pulse * PI / 4.,
                    c,
                );
            }
        }
        Glyph::Package => {
            let lid = 0.13 * swing(t);
            p.add(Shape::line(
                vec![
                    v(-0.32, -0.14),
                    v(-0.32, 0.2),
                    v(0., 0.38),
                    v(0.32, 0.2),
                    v(0.32, -0.14),
                ],
                pen,
            ));
            p.line_segment([v(0., 0.04), v(0., 0.38)], pen);
            p.add(Shape::closed_line(
                vec![
                    v(0., -0.34 - lid),
                    v(0.32, -0.16 - lid),
                    v(0., 0.02 - lid),
                    v(-0.32, -0.16 - lid),
                ],
                pen,
            ));
        }
        Glyph::Copy => {
            let slide = 0.07 * swing(t);
            let page = |d: f32| Rect::from_center_size(v(d, d), Vec2::splat(size * 0.46));
            p.rect_stroke(page(0.12 + slide), size * 0.1, pen, StrokeKind::Middle);
            let back = page(-0.12 - slide);
            p.add(Shape::line(
                vec![
                    back.right_top() + vec2(0., size * 0.02),
                    back.left_top(),
                    back.left_bottom() + vec2(size * 0.02, 0.),
                ],
                pen,
            ));
        }
        Glyph::Refresh => {
            for half in [0., PI] {
                let start = half + t * TAU;
                let arc = |u: f32| at + Vec2::angled(start + 0.35 + u * (PI - 0.75)) * size * 0.32;
                p.add(Shape::line(
                    (0..=14).map(|i| arc(i as f32 / 14.)).collect(),
                    pen,
                ));
                let tip = arc(1.);
                let forward = Vec2::angled(start + PI - 0.4 + PI / 2.);
                let side = forward.rot90();
                p.add(Shape::convex_polygon(
                    vec![
                        tip + forward * size * 0.17,
                        tip + side * size * 0.13,
                        tip - side * size * 0.13,
                    ],
                    c,
                    Stroke::NONE,
                ));
            }
        }
        Glyph::Check => {
            // Drawn stroke by stroke.
            let (a, b, d) = (v(-0.26, 0.02), v(-0.07, 0.21), v(0.28, -0.19));
            let first = (t / 0.4).min(1.);
            p.line_segment([a, a.lerp(b, first)], pen);
            if t > 0.4 {
                p.line_segment([b, b.lerp(d, (t - 0.4) / 0.6)], pen);
            }
        }
        Glyph::Cloud => {
            let y = 0.12 * swing(t);
            p.line_segment([v(0., -0.36 + y), v(0., 0.12 + y)], pen);
            p.add(Shape::line(
                vec![v(-0.17, -0.04 + y), v(0., 0.13 + y), v(0.17, -0.04 + y)],
                pen,
            ));
            p.add(Shape::line(
                vec![v(-0.32, 0.14), v(-0.32, 0.34), v(0.32, 0.34), v(0.32, 0.14)],
                pen,
            ));
        }
        Glyph::Keyboard => {
            let body = Rect::from_center_size(at, vec2(0.86, 0.54) * size);
            p.rect_stroke(body, size * 0.1, pen, StrokeKind::Middle);
            for i in 0..4 {
                // A wave of presses crosses the keys.
                let press = swing((t * 1.9 - i as f32 * 0.3).clamp(0., 1.));
                let key = v(-0.27 + 0.18 * i as f32, -0.1 + 0.05 * press);
                p.circle_filled(key, size * (0.045 + 0.03 * press), c);
            }
            let press = swing(((t - 0.45) / 0.55).clamp(0., 1.));
            p.line_segment(
                [v(-0.18, 0.12 + 0.04 * press), v(0.18, 0.12 + 0.04 * press)],
                pen,
            );
        }
        Glyph::Picture => {
            let frame = Rect::from_center_size(at, vec2(0.78, 0.64) * size);
            p.rect_stroke(frame, size * 0.12, pen, StrokeKind::Middle);
            p.add(Shape::line(
                vec![
                    v(-0.3, 0.2),
                    v(-0.08, -0.04),
                    v(0.06, 0.1),
                    v(0.16, 0.01),
                    v(0.31, 0.18),
                ],
                pen,
            ));
            // The sun rises over the hills.
            p.circle_filled(v(0.16, -0.14 + 0.1 * swing(t)), size * 0.07, c);
        }
        Glyph::Drop => {
            let wobble = (t * TAU * 1.5).sin() * (1. - t) * 0.12;
            drop(p, at, size * 0.4, wobble, c);
        }
        Glyph::Contrast => {
            // Day turns into night and comes back.
            p.circle_stroke(at, size * 0.34, pen);
            let half = (0..=16)
                .map(|i| at + Vec2::angled(t * TAU + PI / 2. + i as f32 * PI / 16.) * size * 0.34)
                .collect();
            p.add(Shape::convex_polygon(half, c, Stroke::NONE));
        }
        Glyph::Undo => {
            let turn = -0.9 * swing(t);
            let arc = |u: f32| v(0., 0.04) + Vec2::angled(turn - 2.5 + u * 4.5) * size * 0.28;
            p.add(Shape::line(
                (0..=18).map(|i| arc(i as f32 / 18.)).collect(),
                pen,
            ));
            let (tip, back) = (arc(0.), Vec2::angled(turn - 2.5 - PI / 2.));
            let side = back.rot90();
            p.add(Shape::convex_polygon(
                vec![
                    tip + back * size * 0.2,
                    tip + side * size * 0.15,
                    tip - side * size * 0.15,
                ],
                c,
                Stroke::NONE,
            ));
        }
    }
}

/// A fan mesh, since stars and drops are not convex.
fn fan(p: &Painter, center: Pos2, points: &[Pos2], c: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, c);
    let n = points.len() as u32;
    for (i, point) in points.iter().enumerate() {
        mesh.colored_vertex(*point, c);
        mesh.add_triangle(0, i as u32 + 1, (i as u32 + 1) % n + 1);
    }
    p.add(mesh);
    // Soften the edge that a raw mesh leaves aliased.
    p.add(Shape::closed_line(
        points.to_vec(),
        Stroke::new(0.8, with_alpha(c, 150)),
    ));
}

fn star(p: &Painter, center: Pos2, radius: f32, turn: f32, c: Color32) {
    let points: Vec<_> = (0..48)
        .map(|i| {
            let angle = i as f32 * TAU / 48.;
            let r = radius * (0.24 + 0.76 * (2. * angle).cos().abs().powi(5));
            center + Vec2::angled(angle + turn) * r
        })
        .collect();
    fan(p, center, &points, c);
}

pub(super) fn drop(p: &Painter, center: Pos2, radius: f32, wobble: f32, c: Color32) {
    let points: Vec<_> = (0..40)
        .map(|i| {
            let angle = i as f32 * TAU / 40.;
            let (x, y) = angle.sin_cos();
            // The tip stretches as the drop squeezes.
            let tip = ((y - 0.2) / 0.8).max(0.).powi(2);
            center
                + vec2(
                    x * (1. - 0.75 * tip) * (0.78 - wobble),
                    -y * (0.78 + 0.34 * tip + wobble) + 0.12,
                ) * radius
        })
        .collect();
    fan(p, center, &points, c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    #[test]
    fn glyphs_stay_near_their_box_for_the_whole_gesture() {
        let ctx = egui::Context::default();
        let kinds = [
            Glyph::Branch,
            Glyph::Bug,
            Glyph::Spark,
            Glyph::Package,
            Glyph::Copy,
            Glyph::Refresh,
            Glyph::Check,
            Glyph::Cloud,
            Glyph::Keyboard,
            Glyph::Picture,
            Glyph::Drop,
            Glyph::Undo,
            Glyph::Contrast,
        ];
        let at = Pos2::new(100., 100.);
        let allowed = Rect::from_center_size(at, Vec2::splat(26.));
        for kind in kinds {
            for step in 0..=10 {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    paint(
                        ui.painter(),
                        kind,
                        Color32::WHITE,
                        at,
                        20.,
                        step as f32 / 10.,
                    );
                });
                out.textures_delta.clear();
                for shape in &out.shapes {
                    let bounds = shape.shape.visual_bounding_rect();
                    if bounds.is_positive() {
                        assert!(allowed.contains_rect(bounds), "{bounds:?}");
                    }
                }
            }
        }
    }
}

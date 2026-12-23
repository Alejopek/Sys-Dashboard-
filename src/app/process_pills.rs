use super::{
    Color32, Pos2, Stroke, Vec2, egui, primary, secondary, settings, tertiary, with_alpha,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const PILL_HEIGHT: f32 = 32.;
const PAD_X: f32 = 2.8;
const BASE_RADIUS: f32 = 12.4;
const VARIANT_COUNT: usize = 12;
const MIN_SEGMENTS: usize = 56;
const MAX_SEGMENTS: usize = 96;

/// Draws a Material You liquid pill button with a distinctive wave/peak contour per `variant`.
///
/// When `active`, the interior uses a flat theme accent fill (`tertiary()`) with high-contrast
/// ink rather than a translucent tint.
pub(super) fn pill(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    color: Color32,
    variant: usize,
) -> egui::Response {
    let font = egui::FontId::proportional(13.);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), secondary());
    let (r, response) = ui.allocate_exact_size(
        Vec2::new((text.size().x + 28.).max(PILL_HEIGHT), PILL_HEIGHT),
        egui::Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, label)
    });
    if !ui.is_sizing_pass() && ui.is_rect_visible(r) {
        let reduce = settings::current().reduce;
        let animate = |key: &str, value: bool, duration: f32| {
            if reduce {
                u8::from(value) as f32
            } else {
                ui.ctx().animate_bool_with_time(
                    response.id.with(egui::IdSalt::new(key)),
                    value,
                    duration,
                )
            }
        };
        let hot = response.hovered() || response.has_focus();
        let pressed = response.is_pointer_button_down_on();
        let hover = animate("hover", hot, 0.16);
        let on = animate("selected", active, 0.24);
        let press = animate("press", pressed, 0.10);
        let morph = if reduce { 0. } else { 4. * on * (1. - on) };
        // Drive the wave by the finite hover and press transitions only.
        let phase = (hover * PI * 0.75).sin() * 0.8 + morph * 0.5 - press * 0.3;
        let lift = if reduce { 0. } else { -0.6 * hover };
        let center = r.center() + Vec2::new(0., lift);
        let radius = BASE_RADIUS + hover * 0.35 + on * 0.40 - press * 0.30 + morph * 0.35;
        let half_straight = ((r.width() - 2. * PAD_X) * 0.5 - radius).max(0.);
        let wave_amp = hover * 0.85 + on * 1.95 + morph * 0.25;

        // `super::accent` takes `(light, dark)` hex pairs; `tertiary()` is the theme accent.
        let selected_fill = tertiary();
        let inactive_fill = with_alpha(color, (14. + hover * 28. + press * 18.) as u8);
        let fill = mix_color(inactive_fill, selected_fill, on);

        let focus_boost = if response.has_focus() { 48. } else { 0. };
        let inactive_stroke = with_alpha(color, (56. + hover * 116. + focus_boost).min(255.) as u8);
        let active_stroke = mix_color(selected_fill, secondary(), hover * 0.14);
        let stroke_color = mix_color(inactive_stroke, active_stroke, on);
        let stroke_w =
            1.05 + hover * 0.25 + on * 0.2 + if response.has_focus() { 0.35 } else { 0. };

        let p = ui.painter();
        if wave_amp == 0. {
            let base = egui::Rect::from_center_size(
                center,
                Vec2::new(r.width() - 2. * PAD_X, 2. * radius),
            );
            p.rect_filled(base, 13., fill);
            p.rect_stroke(
                base,
                13.,
                Stroke::new(stroke_w, stroke_color),
                egui::StrokeKind::Middle,
            );
        } else {
            let points = sample_contour(center, half_straight, radius, wave_amp, phase, variant);
            p.add(fan_mesh(center, &points, fill));
            p.add(egui::Shape::closed_line(
                points,
                Stroke::new(stroke_w, stroke_color),
            ));
        }
        let active_text = contrast_text(selected_fill);
        let text_color = mix_color(secondary(), active_text, on);
        let galley = if text_color == secondary() {
            text
        } else {
            p.layout_no_wrap(label.to_owned(), font, text_color)
        };
        p.galley(center - galley.size() * 0.5, galley, text_color);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn fan_mesh(center: Pos2, points: &[Pos2], fill: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    let count = points.len();
    mesh.vertices.reserve(count + 1);
    mesh.indices.reserve(count * 3);
    mesh.colored_vertex(center, fill);
    for &pt in points {
        mesh.colored_vertex(pt, fill);
    }
    let n = count as u32;
    for i in 1..=n {
        let next = if i == n { 1 } else { i + 1 };
        mesh.add_triangle(0, i, next);
    }
    mesh
}

fn sample_contour(
    center: Pos2,
    half_straight: f32,
    radius: f32,
    requested_amp: f32,
    phase: f32,
    variant: usize,
) -> Vec<Pos2> {
    let perimeter = 4. * half_straight + TAU * radius;
    let segments = ((perimeter * 0.6) as usize).clamp(MIN_SEGMENTS, MAX_SEGMENTS);
    let slope_freq = variant_slope_freq(variant);
    let safe_amp = requested_amp
        .min(radius * 0.18)
        .min(perimeter / (slope_freq * TAU * 1.35))
        .max(0.);
    let mut points = Vec::with_capacity(segments);
    for i in 0..segments {
        let t = i as f32 / segments as f32;
        let (base, normal) = stadium_point(center, half_straight, radius, t * perimeter);
        let offset = wave_offset(variant, t * TAU, phase) * safe_amp;
        points.push(base + normal * offset);
    }
    points
}

fn stadium_point(center: Pos2, half_straight: f32, radius: f32, s: f32) -> (Pos2, Vec2) {
    let straight = 2. * half_straight;
    let arc = PI * radius;
    if s < straight {
        let x = -half_straight + s;
        let normal = Vec2::new(0., -1.);
        (center + Vec2::new(x, -radius), normal)
    } else if s < straight + arc {
        let angle = -FRAC_PI_2 + (s - straight) / radius;
        let normal = Vec2::angled(angle);
        (
            center + Vec2::new(half_straight, 0.) + normal * radius,
            normal,
        )
    } else if s < 2. * straight + arc {
        let x = half_straight - (s - straight - arc);
        let normal = Vec2::new(0., 1.);
        (center + Vec2::new(x, radius), normal)
    } else {
        let angle = FRAC_PI_2 + (s - 2. * straight - arc) / radius;
        let normal = Vec2::angled(angle);
        (
            center + Vec2::new(-half_straight, 0.) + normal * radius,
            normal,
        )
    }
}

fn variant_slope_freq(variant: usize) -> f32 {
    match variant % VARIANT_COUNT {
        0 => 7.0,
        1 => 8.0,
        2 => 5.0,
        3 => 9.0,
        4 => 4.0,
        _ => 10.5,
    }
}

fn wave_offset(variant: usize, theta: f32, phase: f32) -> f32 {
    match variant % VARIANT_COUNT {
        // Soft 6-lobe Material You scalloped wave.
        0 => 0.86 * (6. * theta + phase).sin() + 0.14 * (12. * theta + 2. * phase).cos(),
        // 5 outward crown peaks separated by broad concave valleys.
        1 => {
            let s = (2.5 * theta + 0.5 * phase).sin().abs();
            2. * (1. - s).powf(1.55) - 1.
        }
        // Asymmetric organic pebble harmonic.
        2 => 0.58 * (3. * theta + phase).sin() + 0.42 * (5. * theta - phase * 1.4 + 0.9).cos(),
        // 8 crisp fluted starburst peaks.
        3 => {
            let u = 0.5 + 0.5 * (8. * theta + phase).cos();
            2. * u.powf(1.85) - 1.
        }
        // 4-crest architectural cushion arch with pinched waists.
        4 => 0.62 * (4. * theta + phase).cos() - 0.38 * (2. * theta + phase * 0.5).cos(),
        // 10-crest modulated micro-ripple.
        6 => (7. * theta + phase).cos(),
        7 => 0.72 * (3. * theta + phase).cos() + 0.28 * (6. * theta - phase).cos(),
        8 => (5. * theta + phase).sin(),
        9 => 1. - 2. * (3. * theta + phase).cos().abs(),
        10 => (9. * theta + phase).cos(),
        11 => (4. * theta + phase).sin(),
        _ => (10. * theta + phase).sin() * (0.72 + 0.28 * (2. * theta - phase * 0.5).cos()),
    }
}

fn luma(c: Color32) -> i32 {
    3 * c.r() as i32 + 6 * c.g() as i32 + c.b() as i32
}

fn contrast_text(bg: Color32) -> Color32 {
    let bg_l = luma(bg);
    let p = primary();
    let s = secondary();
    let best = if (luma(p) - bg_l).abs() >= (luma(s) - bg_l).abs() {
        p
    } else {
        s
    };
    if (luma(best) - bg_l).abs() >= 900 {
        best
    } else if bg_l > 1280 {
        Color32::from_rgb(18, 20, 22)
    } else {
        Color32::from_rgb(245, 246, 248)
    }
}

fn mix_channel(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t)
        .round()
        .clamp(0., 255.) as u8
}

// Interpolate premultiplied channels directly so alpha transitions stay fringe-free
// and endpoints return `a` / `b` verbatim.
fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0., 1.);
    if t <= 0. {
        return a;
    }
    if t >= 1. {
        return b;
    }
    let alpha = mix_channel(a.a(), b.a(), t);
    Color32::from_rgba_premultiplied(
        mix_channel(a.r(), b.r(), t).min(alpha),
        mix_channel(a.g(), b.g(), t).min(alpha),
        mix_channel(a.b(), b.b(), t).min(alpha),
        alpha,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_variants_are_bounded_periodic_and_distinct() {
        let samples = 64;
        let profiles: Vec<Vec<f32>> = (0..VARIANT_COUNT)
            .map(|variant| {
                let start = wave_offset(variant, 0., 0.);
                let end = wave_offset(variant, TAU, 0.);
                assert!((start - end).abs() < 1e-4, "seam mismatch for {variant}");
                (0..samples)
                    .map(|i| {
                        let v = wave_offset(variant, TAU * i as f32 / samples as f32, 0.);
                        assert!(v.is_finite() && (-1.01..=1.01).contains(&v));
                        v
                    })
                    .collect()
            })
            .collect();
        for i in 0..VARIANT_COUNT {
            for j in (i + 1)..VARIANT_COUNT {
                let diff: f32 = profiles[i]
                    .iter()
                    .zip(&profiles[j])
                    .map(|(a, b)| (a - b).abs())
                    .sum();
                assert!(diff > 10., "variants {i} and {j} are too similar");
            }
        }
    }

    #[test]
    fn contour_and_fan_mesh_are_consistent() {
        let center = Pos2::new(60., 20.);
        for variant in 0..VARIANT_COUNT {
            let points = sample_contour(center, 18., 13., 2.1, 0., variant);
            assert!((MIN_SEGMENTS..=MAX_SEGMENTS).contains(&points.len()));
            assert!(points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
            let mesh = fan_mesh(center, &points, Color32::WHITE);
            assert_eq!(mesh.vertices.len(), points.len() + 1);
            assert_eq!(mesh.indices.len(), points.len() * 3);
        }
    }

    #[test]
    fn contrast_text_separates_from_fill() {
        for bg in [
            Color32::BLACK,
            Color32::WHITE,
            Color32::from_rgb(130, 128, 126),
        ] {
            let fg = contrast_text(bg);
            assert!((luma(fg) - luma(bg)).abs() >= 900);
        }
    }

    #[test]
    fn mix_color_preserves_exact_endpoints() {
        let a = with_alpha(Color32::from_rgb(40, 120, 200), 32);
        let b = Color32::from_rgb(220, 180, 90);
        assert_eq!(mix_color(a, b, 0.), a);
        assert_eq!(mix_color(a, b, 1.), b);
    }
}

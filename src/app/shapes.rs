//! Material You silhouettes and liquid gauges shared by the hardware pages.
//! Motion is finite: it follows the page entrance, hover or a changed value, then stops.
use super::{
    Color32, Icon, Pos2, Rect, Stroke, Vec2, egui, heat, icons::paint_icon_on, muted, secondary,
    settings, with_alpha,
};
use std::f32::consts::{PI, TAU};

/// Hover progress that respects reduced motion.
pub(super) fn hover(ui: &egui::Ui, resp: &egui::Response) -> f32 {
    hover_on(ui.ctx(), resp)
}

/// The same for grid cells, whose callback cannot borrow the `Ui`.
pub(super) fn hover_on(ctx: &egui::Context, resp: &egui::Response) -> f32 {
    let hot = resp.hovered() || resp.has_focus();
    if settings::current().reduce {
        hot as u8 as f32
    } else {
        ctx.animate_bool_with_time(resp.id.with(egui::IdSalt::new("hover")), hot, 0.2)
    }
}

#[derive(Clone, Copy)]
struct Settle {
    from: f32,
    to: f32,
    start: f64,
}

impl Settle {
    const DURATION: f64 = 0.3;

    /// Returns the eased value and whether it is still moving.
    fn advance(&mut self, target: f32, now: f64) -> (f32, bool) {
        let t = ((now - self.start) / Self::DURATION).clamp(0., 1.) as f32;
        let value = self.from + (self.to - self.from) * (1. - (1. - t).powi(3));
        if (target - self.to).abs() > 0.03 {
            (self.from, self.to, self.start) = (value, target, now);
            return (value, true);
        }
        if t < 1. {
            (value, true)
        } else {
            // Small changes land directly, so an idle page stops repainting.
            (self.from, self.to) = (target, target);
            (target, false)
        }
    }
}

/// Ease a live gauge at 30 fps. Drawing also loads the GPU, so an uncapped transition
/// would move the very gauge it animates and never rest.
pub(super) fn settle(ui: &egui::Ui, id: egui::Id, value: f32) -> f32 {
    let value = if value.is_finite() {
        value.clamp(0., 1.)
    } else {
        0.
    };
    if settings::current().reduce {
        return value;
    }
    let now = ui.input(|i| i.time);
    let (value, moving) = ui.data_mut(|d| {
        d.get_temp_mut_or_insert_with(id, || Settle {
            from: value,
            to: value,
            start: now - Settle::DURATION,
        })
        .advance(value, now)
    });
    if moving {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    value
}

fn cookie_points(center: Pos2, radius: f32, lobes: usize, depth: f32, turn: f32) -> Vec<Pos2> {
    let n = (lobes * 12).clamp(48, 120);
    (0..n)
        .map(|i| {
            let angle = TAU * i as f32 / n as f32;
            let r = radius * (1. - depth + depth * (lobes as f32 * angle).cos());
            center + Vec2::angled(angle + turn) * r
        })
        .collect()
}

/// A scalloped disc. Hovering usually drives `turn` so the shape rolls instead of blinking.
pub(super) fn cookie(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    lobes: usize,
    turn: f32,
    fill: Color32,
    line: Color32,
) {
    let points = cookie_points(center, radius, lobes, 0.07, turn);
    paint_cookie(p, center, points, [fill, line]);
}

/// A cookie on its way from one number of lobes to another.
pub(super) fn morph(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    lobes: [usize; 2],
    t: f32,
    turn: f32,
    colors: [Color32; 2],
) {
    let points = (0..120)
        .map(|i| {
            let angle = TAU * i as f32 / 120.;
            let [from, to] = lobes.map(|n| (n as f32 * angle).cos());
            let r = radius * (0.93 + 0.07 * (from + (to - from) * t));
            center + Vec2::angled(angle + turn) * r
        })
        .collect();
    paint_cookie(p, center, points, colors);
}

fn paint_cookie(p: &egui::Painter, center: Pos2, points: Vec<Pos2>, [fill, line]: [Color32; 2]) {
    // While it still has no size its outline has no direction, only NaN.
    if points.iter().all(|point| *point == center) {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, fill);
    let n = points.len() as u32;
    for (i, point) in points.iter().enumerate() {
        mesh.colored_vertex(*point, fill);
        mesh.add_triangle(0, i as u32 + 1, (i as u32 + 1) % n + 1);
    }
    p.add(mesh);
    p.add(egui::Shape::closed_line(points, Stroke::new(1.2, line)));
}

/// An icon on a scalloped badge, used to tell tiles apart at a glance.
pub(super) fn badge(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    lobes: usize,
    icon: Icon,
    color: Color32,
    hover: f32,
) {
    cookie(
        p,
        center,
        radius + 1.5 * hover,
        lobes,
        hover * PI / lobes as f32 * 2.,
        with_alpha(color, (34. + 26. * hover) as u8),
        with_alpha(color, (60. + 90. * hover) as u8),
    );
    paint_icon_on(
        p,
        icon,
        color,
        Rect::from_center_size(center, Vec2::splat(radius * (0.98 + 0.08 * hover))),
    );
}

/// Half the width lost to the rounded corners at `offset` along the side.
fn corner(radius: f32, length: f32, offset: f32) -> f32 {
    let inside = offset.min(length - offset);
    if inside >= radius {
        0.
    } else {
        let d = radius - inside.max(0.);
        radius - (radius * radius - d * d).max(0.).sqrt()
    }
}

/// Liquid inside a rounded vessel. The surface keeps a wave that `phase` displaces.
pub(super) fn liquid_fill(
    r: Rect,
    radius: f32,
    level: f32,
    phase: f32,
    up: bool,
    color: Color32,
) -> egui::Mesh {
    let (across, along) = if up {
        (r.width(), r.height())
    } else {
        (r.height(), r.width())
    };
    let radius = radius.min(across / 2.).min(along / 2.);
    let level = level.clamp(0., 1.);
    // The wave flattens near both ends so 0 % and 100 % read exactly.
    let wave = (across * 0.07).min(5.) * (level * (1. - level) * 4.).sqrt();
    let steps = ((across / 2.) as usize).clamp(8, 160);
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let side = across * i as f32 / steps as f32;
        let inset = corner(radius, across, side);
        let surface = along * level + wave * (side / across * TAU * 1.25 + phase).sin();
        let top = surface.min(along - inset).max(inset);
        for (distance, alpha) in [(inset, 0.72), (top, 1.)] {
            let point = if up {
                Pos2::new(r.left() + side, r.bottom() - distance)
            } else {
                Pos2::new(r.left() + distance, r.top() + side)
            };
            mesh.colored_vertex(point, color.gamma_multiply(alpha));
        }
        if i > 0 {
            let k = i as u32 * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k, k - 1, k + 1);
        }
    }
    mesh
}

/// Heat position of a temperature, from comfortable to throttling.
pub(super) fn warmth(celsius: f32) -> f32 {
    ((celsius - 35.) / 60.).clamp(0., 1.)
}

/// A capillary with its bulb. It reads as a temperature without any label.
pub(super) fn thermometer(p: &egui::Painter, r: Rect, celsius: f32, rise: f32) {
    let color = heat(warmth(celsius));
    let bulb = r.width() * 0.62;
    let center = Pos2::new(r.center().x, r.bottom() - bulb);
    let tube = Rect::from_min_max(
        Pos2::new(center.x - r.width() * 0.3, r.top()),
        Pos2::new(center.x + r.width() * 0.3, center.y),
    );
    let track = with_alpha(secondary(), 34);
    p.rect_filled(tube, tube.width() / 2., track);
    p.circle_filled(center, bulb, color);
    let height = tube.height() * (0.08 + 0.92 * warmth(celsius)) * rise;
    p.rect_filled(
        tube.with_min_y(tube.bottom() - height),
        tube.width() / 2.,
        color,
    );
}

/// A dial of ticks around `center`, the same mark used by the disk tiles.
pub(super) fn ticks(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    count: usize,
    fraction: f32,
    color: Color32,
    hover: f32,
) {
    for i in 0..count {
        let dir = Vec2::angled(TAU * i as f32 / count as f32 - PI / 2.);
        // The tick under the value fills partially instead of jumping.
        let lit = (fraction * count as f32 - i as f32).clamp(0., 1.);
        let reach = radius + 3. * hover * lit;
        p.line_segment(
            [center + dir * radius * 0.81, center + dir * reach],
            Stroke::new(
                (TAU * radius / count as f32 * 0.55).min(5.),
                with_alpha(secondary(), 32).lerp_to_gamma(color, lit),
            ),
        );
    }
}

/// A small outlined pill with an icon. Returns its width.
pub(super) fn chip(p: &egui::Painter, at: Pos2, icon: Icon, text: &str, color: Color32) -> f32 {
    let galley = p.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(12.),
        secondary(),
    );
    let r = Rect::from_min_size(at, Vec2::new(galley.size().x + 36., 26.));
    p.rect_filled(r, 13., with_alpha(color, 24));
    p.rect_stroke(
        r,
        13.,
        Stroke::new(1., with_alpha(color, 62)),
        egui::StrokeKind::Inside,
    );
    paint_icon_on(
        p,
        icon,
        color,
        Rect::from_center_size(r.left_center() + Vec2::new(15., 0.), Vec2::splat(15.)),
    );
    p.galley(
        Pos2::new(r.left() + 26., r.center().y - galley.size().y / 2.),
        galley,
        secondary(),
    );
    r.width()
}

/// Single-line text that ends in an ellipsis instead of leaving its tile.
pub(super) fn fit(
    p: &egui::Painter,
    at: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.));
    let galley = p.layout_job(job);
    p.galley(
        at - Vec2::new(0., galley.size().y / 2.),
        galley.clone(),
        color,
    );
    galley
}

/// Chevrons that point where the energy goes. They travel only during a transition.
pub(super) fn flow(p: &egui::Painter, center: Pos2, inwards: bool, color: Color32, travel: f32) {
    let dir = if inwards { -1. } else { 1. };
    for i in 0..3 {
        let t = (i as f32 + travel).rem_euclid(3.) / 2.;
        let x = center.x + dir * (t - 0.7) * 22.;
        let alpha = 0.35 + 0.65 * (t.min(1.) * PI).sin().max(0.);
        p.add(egui::Shape::line(
            vec![
                Pos2::new(x - dir * 4., center.y - 6.),
                Pos2::new(x + dir * 2., center.y),
                Pos2::new(x - dir * 4., center.y + 6.),
            ],
            Stroke::new(2.4, color.gamma_multiply(alpha)),
        ));
    }
}

/// Centered hint for an area without data.
pub(super) fn placeholder(ui: &mut egui::Ui, height: f32, icon: Icon, text: &str) {
    let (r, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::hover(),
    );
    ui.painter()
        .rect_filled(r, 12., with_alpha(secondary(), 10));
    let center = r.center() - Vec2::new(0., 14.);
    badge(ui.painter(), center, 22., 8, icon, muted(), 0.);
    ui.painter().text(
        center + Vec2::new(0., 38.),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(13.),
        muted(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauges_rest_after_a_change_and_ignore_noise() {
        let mut gauge = Settle {
            from: 0.2,
            to: 0.2,
            start: -1.,
        };
        assert_eq!(gauge.advance(0.21, 0.), (0.21, false));
        assert_eq!(gauge.advance(0.8, 1.), (0.21, true));
        let (middle, moving) = gauge.advance(0.8, 1.1);
        assert!(moving && middle > 0.21 && middle < 0.8);
        // Reversing midway starts from the visible position.
        assert_eq!(gauge.advance(0.1, 1.1), (middle, true));
        assert_eq!(gauge.advance(0.1, 1.5), (0.1, false));
        assert_eq!(gauge.advance(0.1, 9.), (0.1, false));
    }

    #[test]
    fn liquid_stays_inside_the_vessel_at_every_level() {
        for size in [Vec2::new(190., 84.), Vec2::new(9., 60.)] {
            let r = Rect::from_min_size(Pos2::new(10., 20.), size);
            for up in [true, false] {
                for level in [-1., 0., 0.03, 0.5, 0.98, 1., 3.] {
                    for phase in [0., 1.7, 4.] {
                        let mesh = liquid_fill(r, 26., level, phase, up, Color32::WHITE);
                        assert!(mesh.is_valid());
                        assert!(mesh.vertices.iter().all(|v| r.expand(0.01).contains(v.pos)));
                    }
                }
            }
        }
    }

    #[test]
    fn full_and_empty_levels_have_no_wave() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(100., 40.));
        let area = |level| {
            let mesh = liquid_fill(r, 0., level, 0.4, false, Color32::WHITE);
            mesh.vertices
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[a, b]| b.pos.x - a.pos.x)
                .fold((f32::MAX, 0_f32), |(lo, hi), w| (lo.min(w), hi.max(w)))
        };
        assert_eq!(area(0.), (0., 0.));
        assert_eq!(area(1.), (100., 100.));
        let (low, high) = area(0.5);
        assert!(low < 50. && high > 50.);
    }

    #[test]
    fn cookies_respect_their_radius() {
        for lobes in 4..13 {
            let points = cookie_points(Pos2::ZERO, 20., lobes, 0.07, 0.3);
            assert!(points.iter().all(|p| {
                let radius = p.to_vec2().length();
                (17.1..=20.01).contains(&radius)
            }));
        }
    }
}

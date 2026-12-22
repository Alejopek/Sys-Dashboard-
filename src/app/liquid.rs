use super::{
    Color32, Icon, Pos2, Rect, Stroke, Vec2, egui, paint_icon, primary, secondary, settings,
    tertiary, tr, with_alpha,
};
use std::f32::consts::FRAC_PI_2;

// A damped spring preserves velocity when the user reverses midway.
#[derive(Default)]
pub struct SidebarMotion {
    last: Option<f64>,
    position: f32,
    velocity: f32,
}

impl SidebarMotion {
    // A click can follow a long idle frame. Measure the spring from the click.
    pub fn start_opening(&mut self, now: f64) {
        self.last = Some(now);
        self.position = 0.;
        self.velocity = 0.;
    }

    pub fn advance(&mut self, now: f64, collapsed: bool) -> (f32, f32) {
        let target = if collapsed { 0. } else { 1. };
        if settings::current().reduce {
            *self = Self::default();
        }
        let Some(last) = self.last.replace(now) else {
            self.position = target;
            return (target, 0.);
        };
        let dt = (now - last).clamp(0., 1.) as f32;
        let offset = self.position - target;
        let (sin, cos) = (16. * dt).sin_cos();
        let decay = (-10. * dt).exp();
        let b = (self.velocity + 10. * offset) / 16.;
        let delta = decay * (offset * cos + b * sin);
        self.position = target + delta;
        self.velocity = 16. * decay * (b * cos - offset * sin) - 10. * delta;
        if delta.abs() < 0.001 && self.velocity.abs() < 0.035 {
            self.position = target;
            self.velocity = 0.;
        }
        (self.position, self.velocity)
    }
}

pub fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/logo.png"))
        .expect("logo PNG");
    ctx.load_texture(
        "SysDash",
        egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        ),
        egui::TextureOptions::LINEAR,
    )
}

pub fn compact_window(size: Vec2) -> bool {
    size.x < 960. || size.y < 570.
}
pub fn sidebar_header(
    ui: &mut egui::Ui,
    texture: egui::TextureId,
    open: f32,
    collapsed: bool,
) -> Option<bool> {
    let mut requested = None;
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 76.), egui::Sense::hover());
    let p = ui.painter();
    let center = r.left_center() + Vec2::new(30. - open * 2., 0.);
    let logo = Rect::from_center_size(center, Vec2::splat(46.));
    let expandable = collapsed && open < 0.5 && !compact_window(ui.ctx().content_rect().size());
    let hover = if expandable {
        let resp = ui
            .interact(
                logo,
                ui.scope_id().with(egui::IdSalt::new("expand")),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr("Expandir barra lateral", "Expand sidebar"));
        if resp.clicked() {
            requested = Some(false);
        }
        resp.hovered()
    } else {
        false
    };
    let lift = ui
        .ctx()
        .animate_bool_with_time(egui::Id::unique("logo-hover"), hover, 0.16);
    if primary().g() > 128 {
        p.rect_filled(logo.expand(1.), 14., Color32::from_rgb(30, 30, 46));
    }
    p.image(
        texture,
        logo.expand(lift * 2.),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
    if open > 0.78 {
        let mut ink = p.clone();
        ink.multiply_opacity(((open - 0.78) / 0.22).min(1.));
        ink.text(
            r.left_center() + Vec2::new(57., 0.),
            egui::Align2::LEFT_CENTER,
            "SysDash",
            egui::FontId::proportional(if r.width() < 180. { 17. } else { 20. }),
            secondary(),
        );
        let button =
            Rect::from_center_size(r.right_center() - Vec2::new(18., 0.), Vec2::splat(34.));
        let resp = ui
            .interact(
                button,
                ui.scope_id().with(egui::IdSalt::new("collapse")),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr("Contraer barra lateral", "Collapse sidebar"));
        ink.circle_filled(
            button.center(),
            17.,
            with_alpha(tertiary(), if resp.hovered() { 54 } else { 19 }),
        );
        paint_icon(ui, Icon::SidebarCollapse, tertiary(), button.shrink(6.));
        if resp.clicked() {
            requested = Some(true);
        }
    }
    ui.add_space(if ui.ctx().content_rect().height() < 555. {
        2.
    } else {
        20.
    });
    requested
}

#[derive(Clone, Copy)]
pub struct Tab {
    pub center: f32,
    pub stretch: f32,
}

// The inner and outer contours form a single strip. The two reverse arcs
// join the selected row tangentially to the content well.
const SEGMENTS: usize = 14;
const ARC: usize = SEGMENTS + 1;
fn contours(r: Rect, width: f32, tab: Tab) -> Vec<(Pos2, Pos2)> {
    let x = r.left() + width;
    let right = r.right() - 10.;
    let top = r.top() + 10.;
    let bottom = r.bottom() - 10.;
    let radius = 28.;
    let mut edges = Vec::with_capacity(8 * ARC);
    let mut arc = |cx: f32, cy: f32, rad: f32, start: f32, end: f32, corner: Option<Pos2>| {
        for i in 0..=SEGMENTS {
            let angle = FRAC_PI_2 * (start + (end - start) * i as f32 / SEGMENTS as f32);
            let pt = Pos2::new(cx, cy) + Vec2::angled(angle) * rad;
            edges.push((pt, corner.unwrap_or(Pos2::new(r.left(), pt.y))));
        }
    };
    arc(x + radius, top + radius, radius, 3., 2., Some(r.left_top()));
    let bend = 17.;
    let h = 24. + tab.stretch;
    let left = r.left() + 10. + (tab.stretch * 0.7).min(12.);
    // During a compositor resize the viewport can temporarily be smaller
    // than the minimum requested by the app.
    let travel = ((bottom - top) * 0.5 - radius - h - bend).max(0.);
    let y = tab
        .center
        .clamp(r.center().y - travel, r.center().y + travel);
    arc(x - bend, y - h - bend, bend, 0., 1., None);
    arc(left + 24., y - h + 24., 24., 3., 2., None);
    arc(left + 24., y + h - 24., 24., 2., 1., None);
    arc(x - bend, y + h + bend, bend, 3., 4., None);
    arc(
        x + radius,
        bottom - radius,
        radius,
        2.,
        1.,
        Some(r.left_bottom()),
    );
    arc(
        right - radius,
        bottom - radius,
        radius,
        1.,
        0.,
        Some(r.right_bottom()),
    );
    arc(
        right - radius,
        top + radius,
        radius,
        0.,
        -1.,
        Some(r.right_top()),
    );
    edges
}

pub fn frame(r: Rect, width: f32, tab: Tab) -> egui::Shape {
    let edges = contours(r, width, tab);
    let mut mesh = egui::Mesh::default();
    let tint = primary().lerp_to_gamma(tertiary(), 0.105);
    for &(inside, outside) in &edges {
        mesh.colored_vertex(inside, with_alpha(tint, 240));
        mesh.colored_vertex(
            outside,
            with_alpha(primary().lerp_to_gamma(tertiary(), 0.055), 236),
        );
    }
    for i in 0..edges.len() {
        let a = (2 * i) as u32;
        let b = (2 * ((i + 1) % edges.len())) as u32;
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    // Only shade the rounded cap. Fade to zero before the reverse arcs
    // so no rectangular patch extends over the main content.
    let glow = cap_gradient(&edges, r.left() + width - 17.);
    egui::Shape::Vec(vec![
        mesh.into(),
        glow.into(),
        egui::Shape::closed_line(
            edges.into_iter().map(|e| e.0).collect(),
            Stroke::new(1., with_alpha(tertiary(), 68)),
        ),
    ])
}

fn cap_gradient(edges: &[(Pos2, Pos2)], end: f32) -> egui::Mesh {
    let mut glow = egui::Mesh::default();
    for (i, (pt, _)) in edges[2 * ARC..4 * ARC].iter().enumerate() {
        glow.colored_vertex(*pt, with_alpha(tertiary(), 49));
        glow.colored_vertex(Pos2::new(end, pt.y), Color32::TRANSPARENT);
        if i > 0 {
            let k = i as u32 * 2;
            glow.add_triangle(k - 2, k - 1, k);
            glow.add_triangle(k, k - 1, k + 1);
        }
    }
    glow
}

pub fn resource_selector(ui: &mut egui::Ui, memory: &mut bool) {
    let (r, response) = ui.allocate_exact_size(Vec2::new(116., 32.), egui::Sense::hover());
    if ui.is_sizing_pass() {
        return;
    }
    let p = ui.painter();
    p.rect_filled(r, 16., with_alpha(secondary(), 18));
    let t = if settings::current().reduce {
        *memory as u8 as f32
    } else {
        ui.ctx().animate_bool_with_time_and_easing(
            response.id,
            *memory,
            0.32,
            egui::emath::easing::cubic_in_out,
        )
    };
    let stretch = 4. * t * (1. - t);
    let center = r.left_center() + Vec2::new(29. + 58. * t, 0.);
    p.rect_filled(
        Rect::from_center_size(center, Vec2::new(54. + 23. * stretch, 26. - 4. * stretch)),
        13.,
        tertiary(),
    );
    for (i, label) in ["CPU", "RAM"].iter().enumerate() {
        let pos = r.left_center() + Vec2::new(29. + 58. * i as f32, 0.);
        let hit = ui
            .interact(
                Rect::from_center_size(pos, Vec2::new(58., 32.)),
                response.id.with(egui::IdSalt::new(i)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if hit.clicked() {
            *memory = i == 1;
        }
        p.text(
            pos,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.),
            if (pos.x - center.x).abs() < 27. + 11.5 * stretch {
                primary()
            } else {
                secondary()
            },
        );
    }
}

// A solid right rail with concave corners and a flexible lip along its seam.
pub fn drawer(ui: &egui::Ui, rect: Rect, velocity: f32) {
    let x = rect.left();
    let bend = 28.;
    let mut edge = Vec::new();
    let lip = rect.center().y;
    let stretch = (velocity.abs() * 1.6).min(20.);
    for i in 0..=SEGMENTS {
        let a = i as f32 / SEGMENTS as f32 * FRAC_PI_2;
        edge.push(Pos2::new(
            x - bend + bend * a.sin(),
            rect.top() + 10. + bend * (1. - a.cos()),
        ));
    }
    for i in 0..=32 {
        let u = i as f32 / 32.;
        let bulge = (u * std::f32::consts::PI).sin().powi(2);
        edge.push(Pos2::new(
            x - (14. + stretch) * bulge,
            lip + (u - 0.5) * (104. + stretch),
        ));
    }
    for i in 0..=SEGMENTS {
        let a = i as f32 / SEGMENTS as f32 * FRAC_PI_2;
        edge.push(Pos2::new(
            x - bend + bend * a.cos(),
            rect.bottom() - 10. - bend * (1. - a.sin()),
        ));
    }
    let fill = primary().lerp_to_gamma(tertiary(), 0.105);
    let p = ui.painter();
    let mut mesh = egui::Mesh::default();
    for (i, pt) in edge.iter().enumerate() {
        mesh.colored_vertex(*pt, fill);
        mesh.colored_vertex(Pos2::new(rect.right(), pt.y), fill);
        let k = i as u32 * 2;
        if k > 0 {
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k, k - 1, k + 1);
        }
    }
    p.add(mesh);
    for y in [rect.top(), rect.bottom() - 10.] {
        p.rect_filled(
            Rect::from_min_size(Pos2::new(x - bend, y), Vec2::new(rect.width() + bend, 10.)),
            0.,
            fill,
        );
    }
    p.add(egui::Shape::line(
        edge,
        Stroke::new(1., with_alpha(tertiary(), 70)),
    ));
    p.rect_filled(
        Rect::from_center_size(
            Pos2::new(x - 4. - stretch * 0.6, lip),
            Vec2::new(4., 32. + stretch),
        ),
        2.,
        tertiary(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_layout_checks_both_axes() {
        assert!(compact_window(Vec2::new(662., 496.)));
        assert!(compact_window(Vec2::new(900., 800.)));
        assert!(compact_window(Vec2::new(1300., 520.)));
        assert!(!compact_window(Vec2::new(960., 570.)));
    }

    #[test]
    fn frame_preserves_inverted_corners() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(760., 600.));
        for width in [68., 80., 140., 220., 240.] {
            for center in [90., 134., 355., 405.] {
                for stretch in [0., 7., 13.3, 21.] {
                    let tab = Tab { center, stretch };
                    let path = contours(r, width, tab);
                    assert!(
                        path.iter()
                            .all(|(pt, outer)| r.contains(*pt) && r.contains(*outer))
                    );
                    assert!(
                        path[..6 * ARC]
                            .windows(2)
                            .all(|pair| pair[0].0.y <= pair[1].0.y + 0.001)
                    );
                    let glow = cap_gradient(&path, width - 17.);
                    assert!(glow.is_valid());
                    assert!(glow.vertices.iter().all(|v| v.pos.x <= width - 17.));
                    assert!((path[ARC].0.x - width).abs() < 0.001);
                    assert!((path[5 * ARC - 1].0.x - width).abs() < 0.001);
                    assert!(path[3 * ARC].0.x < width - 40.);
                }
            }
        }
    }

    #[test]
    fn spring_overshoots_and_settles_in_both_directions() {
        let mut motion = SidebarMotion::default();
        assert_eq!(motion.advance(0., true), (0., 0.));
        assert!(motion.advance(0.20, false).0 > 1.08);
        assert_eq!(motion.advance(1., false), (1., 0.));
        assert!(motion.advance(1.2, true).0 < -0.08);
        assert_eq!(motion.advance(2., true), (0., 0.));
        for i in 1..200 {
            let (x, v) = motion.advance(2. + i as f64 / 60., (i / 8) % 2 == 0);
            assert!(x.is_finite() && v.is_finite());
        }
    }

    #[test]
    fn logo_expands_and_only_the_extended_button_collapses() {
        let ctx = egui::Context::default();
        let logo = load_logo(&ctx);
        let click = |collapsed: bool, x: f32| {
            let mut action = None;
            for pressed in [None, Some(true), Some(false)] {
                let pos = Pos2::new(x, 38.);
                let mut events = vec![egui::Event::PointerMoved(pos)];
                if let Some(pressed) = pressed {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.set_width(if collapsed { 60. } else { 200. });
                        action = sidebar_header(
                            ui,
                            logo.id(),
                            if collapsed { 0. } else { 1. },
                            collapsed,
                        )
                        .or(action);
                    },
                );
                output.textures_delta.clear();
            }
            action
        };
        assert_eq!(click(true, 30.), Some(false));
        assert_eq!(click(false, 30.), None);
        assert_eq!(click(false, 182.), Some(true));
    }
}

use super::{
    App, Color32, Palette, Pos2, Rect, Stroke, Vec2, database, egui, palette, secondary, tertiary,
    tr, with_alpha,
};
use egui::epaint::ClippedShape;

impl Palette {
    fn is_light(self) -> bool {
        let c = self.primary;
        3 * c.r() as u16 + 6 * c.g() as u16 + c.b() as u16 > 1280
    }

    pub fn for_mode(self, light: bool) -> Self {
        if self.is_light() == light {
            return self;
        }
        let (surface, ink) = if light {
            (Color32::WHITE, Color32::from_gray(25))
        } else {
            (Color32::from_gray(11), Color32::from_gray(245))
        };
        Self {
            primary: surface.lerp_to_gamma(self.tertiary, 0.12),
            secondary: ink.lerp_to_gamma(self.tertiary, 0.10),
            tertiary: ink.lerp_to_gamma(self.tertiary, 0.40),
        }
    }
}

pub fn light() -> bool {
    palette().is_light()
}

impl App {
    pub fn theme_control(&mut self, ui: &mut egui::Ui, open: f32) {
        let (r, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.), egui::Sense::click());
        let p = ui.painter();
        let compact = open < 0.48;
        let center = r.right_center() - Vec2::new(30. - 6. * open, 0.);
        let label = if self.light {
            tr("Modo claro", "Light mode")
        } else {
            tr("Modo oscuro", "Dark mode")
        };
        let hint = if self.light {
            tr("Cambiar a modo oscuro", "Switch to dark mode")
        } else {
            tr("Cambiar a modo claro", "Switch to light mode")
        };
        if !compact {
            p.text(
                r.left_center() + Vec2::new(9., 0.),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(14.),
                secondary(),
            );
        }
        let resp = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hint);
        let c = tertiary();
        p.circle_filled(
            center,
            17.,
            with_alpha(c, if resp.hovered() { 50 } else { 24 }),
        );
        if self.light {
            p.circle_filled(center, 4.5, c);
            for i in 0..8 {
                let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([center + v * 6.8, center + v * 10.], Stroke::new(1.6, c));
            }
        } else {
            // A crescent between two arcs with shared tips.
            let mut mesh = egui::Mesh::default();
            for n in 0..=24 {
                let a = std::f32::consts::PI * (n as f32 / 24. - 0.5);
                let axis = Vec2::new(0.65, 0.76);
                let y = center + axis * a.sin() * 8.;
                let normal = Vec2::new(-axis.y, axis.x);
                mesh.colored_vertex(y + normal * (a.cos() * 9. - 1.), c);
                mesh.colored_vertex(y + normal * (a.cos() * 3. - 1.), c);
                let i = 2 * n;
                if i > 0 {
                    mesh.add_triangle(i - 2, i - 1, i);
                    mesh.add_triangle(i, i - 1, i + 1);
                }
            }
            p.add(mesh);
        }
        if resp.clicked() {
            self.set_light(ui.ctx(), !self.light, center);
        }
    }
    pub fn set_light(&mut self, ctx: &egui::Context, light: bool, center: Pos2) {
        if self.light == light {
            return;
        }
        self.light = light;
        if let Err(err) = database::save_flag(&self.db, "light", self.light) {
            self.error = Some(err.to_string());
        }
        if !self.prefs.reduce {
            ctx.with_plugin::<Ink, _>(|ink| {
                *ink = Ink {
                    origin: Some(center),
                    ..Default::default()
                };
            });
        }
        self.theme_pending = true;
        ctx.request_repaint();
    }
}

// Keep a draw list only during the reveal. The two lists are clipped to
// complementary regions so glass never gets composited over the old theme.
#[derive(Default)]
pub struct Ink {
    origin: Option<Pos2>,
    previous: Vec<ClippedShape>,
    start: f64,
    bounds: Option<Rect>,
}

impl egui::Plugin for Ink {
    fn debug_name(&self) -> &'static str {
        "SysDash theme reveal"
    }
    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        if self.previous.is_empty() {
            return;
        }
        // The font atlas can be repacked after a palette switch. Reuse the
        // original layout jobs, never last frame's texture coordinates.
        ui.ctx().fonts_mut(|fonts| {
            for item in &mut self.previous {
                if let egui::Shape::Text(text) = &mut item.shape {
                    text.galley = fonts.layout_job((*text.galley.job).clone());
                }
            }
        });
    }

    fn output_hook(&mut self, ctx: &egui::Context, out: &mut egui::FullOutput) {
        let Some(origin) = self.origin else { return };
        let now = ctx.input(|i| i.time);
        let bounds = ctx.content_rect();
        if self.previous.is_empty() {
            self.previous = out.shapes.clone();
            self.start = now;
            self.bounds = Some(bounds);
            ctx.request_repaint();
            return;
        }
        let t = ((now - self.start) / 0.57).clamp(0., 1.) as f32;
        if t >= 1. || Some(bounds) != self.bounds {
            *self = Self::default();
            return;
        }
        let far = [
            bounds.left_top(),
            bounds.left_bottom(),
            bounds.right_top(),
            bounds.right_bottom(),
        ]
        .into_iter()
        .map(|p| p.distance(origin))
        .fold(0., f32::max);
        let radius = far * t * t * (3. - 2. * t);
        let current = std::mem::take(&mut out.shapes);
        split(
            &self.previous,
            &mut out.shapes,
            bounds,
            origin,
            radius,
            false,
        );
        split(&current, &mut out.shapes, bounds, origin, radius, true);
        out.shapes.push(ClippedShape {
            clip_rect: bounds,
            transform_after_tessellation: egui::emath::TSTransform::IDENTITY,
            shape: egui::Shape::circle_stroke(
                origin,
                radius,
                Stroke::new(4., with_alpha(tertiary(), 100)),
            ),
        });
        ctx.request_repaint();
    }
}

fn split(
    list: &[ClippedShape],
    out: &mut Vec<ClippedShape>,
    bounds: Rect,
    center: Pos2,
    radius: f32,
    inside: bool,
) {
    let radius_sq = radius * radius;
    for item in list {
        let clip = item.clip_rect.intersect(bounds).intersect(
            item.transform_after_tessellation
                .mul_rect(item.shape.visual_bounding_rect())
                .expand(2.),
        );
        if !clip.is_positive() {
            continue;
        }
        let nearest = clip.clamp(center).distance_sq(center);
        let farthest = (clip.center() - center).abs() + clip.size() * 0.5;
        if nearest >= radius_sq || farthest.length_sq() <= radius_sq {
            if (nearest < radius_sq) == inside {
                out.push(item.clone());
            }
            continue;
        }
        let mut emit = |left: f32, top: f32, right: f32, bottom: f32| {
            let rect =
                Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom)).intersect(clip);
            if rect.is_positive() {
                out.push(ClippedShape {
                    clip_rect: rect,
                    ..item.clone()
                });
            }
        };
        // All shapes share the same sampling grid, including clipped text.
        let step = 3.;
        let mut y = (clip.top() / step).floor() * step;
        while y < clip.bottom() {
            let dy = y + step * 0.5 - center.y;
            let dx = (radius_sq - dy * dy).max(0.).sqrt();
            if inside {
                emit(center.x - dx, y, center.x + dx, y + step);
            } else {
                emit(clip.left(), y, center.x - dx, y + step);
                emit(center.x + dx, y, clip.right(), y + step);
            }
            y += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_uses_the_requested_mode() {
        let dark = Palette::FALLBACK;
        let light = dark.for_mode(true);
        assert!(light.is_light());
        assert_eq!(dark.for_mode(false).primary, dark.primary);
        assert!(!light.for_mode(false).is_light());
        assert!(light.secondary.g() < light.primary.g());
    }

    #[test]
    fn radial_reveal_partitions_the_viewport_without_overlap() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(230., 165.));
        let center = Pos2::new(36., 141.);
        let shape = ClippedShape::new(rect, egui::Shape::rect_filled(rect, 0., Color32::WHITE));
        for radius in [0., 10., 90., 400.] {
            let mut inside = vec![];
            let mut outside = vec![];
            split(
                std::slice::from_ref(&shape),
                &mut inside,
                rect,
                center,
                radius,
                true,
            );
            split(
                std::slice::from_ref(&shape),
                &mut outside,
                rect,
                center,
                radius,
                false,
            );
            let total: f32 = inside
                .iter()
                .chain(&outside)
                .map(|s| s.clip_rect.area())
                .sum();
            assert!((total - rect.area()).abs() < 0.1);
            assert!(inside.iter().all(|i| {
                outside
                    .iter()
                    .all(|o| !i.clip_rect.intersect(o.clip_rect).is_positive())
            }));
            assert_eq!(
                inside.iter().any(|s| s.clip_rect.contains(center)),
                radius > 0.
            );
        }
    }
}

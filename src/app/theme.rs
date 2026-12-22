use super::{
    App, Color32, Palette, Pos2, Rect, Stroke, Vec2, database, egui, palette, secondary, tertiary,
    tr, with_alpha,
};
use egui::epaint::{ClippedShape, Primitive, Vertex};

impl Palette {
    pub(super) fn is_light(self) -> bool {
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
        self.reveal_theme(ctx, center);
    }

    pub(super) fn reveal_theme(&mut self, ctx: &egui::Context, center: Pos2) {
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
        let mut mask = RadialMask::new(origin, radius);
        mask.paint(ctx, out, self.previous.iter().cloned(), false);
        mask.paint(ctx, out, current.into_iter(), true);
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

// Clip indexed geometry once per batch. The same convex boundary is used for
// both themes, including glass, textured glyphs and anti-aliased edges.
const SIDES: usize = 96;

struct RadialMask {
    center: Pos2,
    radius_sq: f32,
    apothem: f32,
    normals: [Vec2; SIDES],
    polygon: Vec<u32>,
    next: Vec<u32>,
    outside: Vec<u32>,
}

impl RadialMask {
    fn new(center: Pos2, radius: f32) -> Self {
        let angle = std::f32::consts::TAU / SIDES as f32;
        Self {
            center,
            radius_sq: radius * radius,
            apothem: radius * (angle * 0.5).cos(),
            // Visit widely spaced edges first to reject distant triangles early.
            // 37 and 96 are coprime, so every edge is visited once.
            normals: std::array::from_fn(|i| Vec2::angled(angle * ((i * 37) % SIDES) as f32)),
            polygon: Vec::with_capacity(SIDES + 3),
            next: Vec::with_capacity(SIDES + 3),
            outside: Vec::with_capacity(SIDES + 3),
        }
    }

    // A circle circumscribes the polygon, a second one fits entirely inside.
    fn classify(&self, rect: Rect) -> Option<bool> {
        if rect.clamp(self.center).distance_sq(self.center) >= self.radius_sq {
            return Some(false);
        }
        let farthest = (rect.center() - self.center).abs() + rect.size() * 0.5;
        (farthest.length_sq() <= self.apothem * self.apothem).then_some(true)
    }

    fn paint(
        &mut self,
        ctx: &egui::Context,
        out: &mut egui::FullOutput,
        shapes: impl Iterator<Item = ClippedShape>,
        inside: bool,
    ) {
        let visible = shapes
            .filter(|item| {
                let rect = item.clip_rect.intersect(
                    item.transform_after_tessellation
                        .mul_rect(item.shape.visual_bounding_rect())
                        .expand(2.),
                );
                rect.is_positive() && self.classify(rect) != Some(!inside)
            })
            .collect();
        for batch in ctx.tessellate(visible, out.pixels_per_point) {
            let Primitive::Mesh(mut mesh) = batch.primitive else {
                continue;
            };
            if self.classify(batch.clip_rect).is_none() {
                self.clip(&mut mesh, inside);
            }
            if !mesh.indices.is_empty() {
                out.shapes
                    .push(ClippedShape::new(batch.clip_rect, egui::Shape::mesh(mesh)));
            }
        }
    }

    fn clip(&mut self, mesh: &mut egui::Mesh, inside: bool) {
        let indices = std::mem::take(&mut mesh.indices);
        mesh.indices.reserve(indices.len());
        for triangle in indices.as_chunks::<3>().0 {
            let position = |i: usize| mesh.vertices[triangle[i] as usize].pos;
            let mut bounds = Rect::from_two_pos(position(0), position(1));
            bounds.extend_with(position(2));
            if let Some(covered) = self.classify(bounds) {
                if covered == inside {
                    mesh.indices.extend_from_slice(triangle);
                }
                continue;
            }

            // Sutherland-Hodgman clipping. Emit each discarded piece immediately
            // for the old theme so no part is drawn twice.
            self.polygon.clear();
            self.polygon.extend_from_slice(triangle);
            let offset = bounds.center() - self.center;
            let extent = bounds.size() * 0.5;
            for &normal in &self.normals {
                // Skip planes that cannot cut even the original bounding box.
                if offset.dot(normal) + extent.dot(normal.abs()) < self.apothem {
                    continue;
                }
                let distance = |id: u32| {
                    (mesh.vertices[id as usize].pos - self.center).dot(normal) - self.apothem
                };
                if self.polygon.iter().all(|&i| distance(i) <= 0.) {
                    continue;
                }
                self.next.clear();
                self.outside.clear();
                let mut a = *self.polygon.last().unwrap();
                let mut da =
                    (mesh.vertices[a as usize].pos - self.center).dot(normal) - self.apothem;
                for &b in &self.polygon {
                    let db =
                        (mesh.vertices[b as usize].pos - self.center).dot(normal) - self.apothem;
                    if (da > 0.) != (db > 0.) {
                        let t = da / (da - db);
                        let (v, w) = (mesh.vertices[a as usize], mesh.vertices[b as usize]);
                        let id = mesh.vertices.len() as u32;
                        mesh.vertices.push(Vertex {
                            pos: v.pos.lerp(w.pos, t),
                            uv: v.uv.lerp(w.uv, t),
                            color: v.color.lerp_to_gamma(w.color, t),
                        });
                        self.next.push(id);
                        self.outside.push(id);
                    }
                    if db <= 0. {
                        self.next.push(b);
                    } else {
                        self.outside.push(b);
                    }
                    a = b;
                    da = db;
                }
                if !inside {
                    fan(mesh, &self.outside);
                }
                std::mem::swap(&mut self.next, &mut self.polygon);
                if self.polygon.len() < 3 {
                    break;
                }
            }
            if inside {
                fan(mesh, &self.polygon);
            }
        }
    }
}

fn fan(mesh: &mut egui::Mesh, polygon: &[u32]) {
    for i in 2..polygon.len() {
        mesh.add_triangle(polygon[0], polygon[i - 1], polygon[i]);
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
        for radius in [0., 10., 90., 400.] {
            let mut mask = RadialMask::new(center, radius);
            let mut total = 0.;
            for inside in [true, false] {
                let mut mesh = egui::Mesh::default();
                mesh.add_colored_rect(rect, Color32::WHITE);
                mask.clip(&mut mesh, inside);
                assert!(mesh.is_valid());
                for tri in mesh.indices.as_chunks::<3>().0 {
                    let pos = |i: usize| mesh.vertices[tri[i] as usize].pos;
                    let (a, b, c) = (pos(0), pos(1), pos(2));
                    let area = (b - a).rot90().dot(c - a).abs() * 0.5;
                    total += area;
                    if area > 0.01 {
                        let centroid = a + ((b - a) + (c - a)) / 3.;
                        let signed = mask
                            .normals
                            .iter()
                            .map(|&n| (centroid - center).dot(n) - mask.apothem)
                            .fold(f32::NEG_INFINITY, f32::max);
                        assert_eq!(signed <= 0., inside);
                    }
                }
            }
            assert!((total - rect.area()).abs() < 0.1);
        }
    }
}

#[cfg(test)]
mod benchmark;

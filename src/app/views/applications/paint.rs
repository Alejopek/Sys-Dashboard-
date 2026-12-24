//! How folders, tiles and icons look.
use super::{
    Ground, Place, ROUND, Stage, edge, layout, look,
    motion::{OPEN, Spring, Sprite},
    order,
    order::Order,
};
use crate::app::{
    Color32, Icon, bytes, glass_border, glass_strong, muted, primary, secondary, settings, shapes,
    teal, tertiary, tr, with_alpha,
};
use eframe::egui::{self, Painter, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};

impl Stage<'_> {
    /// The fullest folder is the one that takes the most space.
    fn tide(&self, i: usize) -> f32 {
        let weights = self.library.weights();
        let largest = weights.iter().copied().fold(1., f32::max);
        0.05 + 0.8 * weights[i] / largest
    }

    /// How much of the liquid has risen since the page appeared.
    fn rise(&self) -> f32 {
        1. - (1. - (self.elapsed / 0.8).min(1.)).powi(3)
    }

    pub(super) fn card(&self, p: &Painter, i: usize, r: Rect, hover: f32) {
        let (icon, lobes, color) = look(self.library.folders[i].kind);
        let r = r.translate(vec2(0., self.entrance(i) - 3. * hover));
        let rise = self.rise();
        let phase = i as f32 + 3. * rise + 2.5 * hover;
        vessel(p, r, color, [self.tide(i) * rise, phase], 0., hover);
        self.label(p, i, r);
        shapes::badge(p, badge_seat(r), 17., lobes, icon, color, hover);
    }

    /// Name, totals and how many of its applications are running.
    fn label(&self, p: &Painter, i: usize, r: Rect) {
        let folder = &self.library.folders[i];
        if let Some(tray) = layout::cluster(r, folder.apps.len()).1 {
            p.rect_filled(tray, 13., with_alpha(secondary(), 16));
        }
        let text = r.left_bottom() + vec2(56., 0.);
        let width = r.width() - 68.;
        let name = folder.kind.label();
        shapes::fit(p, text - vec2(0., 39.), name, 15., secondary(), width);
        let about = match folder.size {
            0 => folder.apps.len().to_string(),
            size => format!("{}  ·  {}", folder.apps.len(), bytes(size)),
        };
        let at = text - vec2(0., 21.);
        let about = shapes::fit(p, at, &about, 12., muted(), width);
        let running = folder
            .apps
            .iter()
            .filter(|i| self.shelf.usage(**i).is_some());
        let running = running.count();
        if running > 0 {
            let at = at + vec2(about.size().x + 14., 0.);
            p.circle_filled(at, 5., with_alpha(teal(), 60));
            p.circle_filled(at, 2.5, teal());
            let at = at + vec2(8., 0.);
            shapes::fit(p, at, &running.to_string(), 12., teal(), 24.);
        }
    }

    /// The glass that grows from a folder, or from the search, until it fills the page.
    pub(super) fn surface(&mut self, p: &Painter, i: usize, home: Rect, area: Rect, open: f32) {
        let r = home.lerp_towards(&area, open.min(1.));
        let folder = self.library.folders.get(i);
        let color = folder.map_or(Color32::TRANSPARENT, |f| look(f.kind).2);
        let [red, green, blue, alpha] = color.to_array().map(|c| f32::from(c) / 255.);
        let tide = folder.map_or(0., |_| self.tide(i));
        let state = |tide| [red, green, blue, alpha, tide, i as f32];
        let glass = &mut self.view.motion.glass;
        // From one section to another the color and the liquid flow instead of switching.
        let glass = glass.get_or_insert(Spring::rest(state(tide)));
        // Sorted by size every tile has a tide of its own.
        let sized = self.view.motion.place != Place::Shelf && self.view.order == Order::Size;
        let target = state(if sized { 0. } else { tide });
        self.moving |= glass.advance(target, self.dt, OPEN);
        let [red, green, blue, alpha, tide, phase] = glass.at;
        let [red, green, blue, alpha] =
            [red, green, blue, alpha].map(|c| (c.clamp(0., 1.) * 255.).round() as u8);
        let color = Color32::from_rgba_premultiplied(red, green, blue, alpha);
        let rise = self.rise();
        let mut p = p.clone();
        if folder.is_none() {
            p.multiply_opacity(open.min(1.));
        }
        vessel(&p, r, color, [tide * rise, phase + 3. * rise], open, 0.);
        p.multiply_opacity(1. - 2.4 * open);
        if folder.is_some() && p.opacity() > 0. {
            self.label(&p, i, r);
        }
    }

    /// Folders dissolve under the search instead of ending at a hard line.
    pub(super) fn veil(&self, p: &Painter, area: Rect, amount: f32) {
        let r = area.with_max_y(area.top() + 26.);
        let mut mesh = egui::Mesh::default();
        for (at, ink) in [
            (r.left_top(), amount),
            (r.right_top(), amount),
            (r.left_bottom(), 0.),
            (r.right_bottom(), 0.),
        ] {
            mesh.colored_vertex(at, primary().gamma_multiply(ink));
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(mesh);
    }

    /// The badge of a folder travels to the hero and melts into its cookie.
    pub(super) fn flying_badge(
        &self,
        p: &Painter,
        i: usize,
        home: Rect,
        seat: (Pos2, f32),
        open: f32,
    ) {
        let (icon, lobes, color) = look(self.library.folders[i].kind);
        let t = open.min(1.);
        let mut p = p.clone();
        p.multiply_opacity(1. - t.powi(5));
        if p.opacity() > 0. {
            let arc = 26. * (t * std::f32::consts::PI).sin();
            let at = badge_seat(home).lerp(seat.0, t) - vec2(0., arc);
            let radius = egui::lerp(17.0..=seat.1 * 0.69, t);
            shapes::cookie(
                &p,
                at,
                radius,
                lobes,
                3. * t,
                glass_strong(),
                glass_border(),
            );
            shapes::badge(&p, at, radius, lobes, icon, color, 0.);
        }
    }

    pub(super) fn ground(&self, p: &Painter, tile: &Ground, area: Rect, icon: f32) {
        let color = look(self.library.apps[tile.app].kind).2;
        let mut p = p.clone();
        p.multiply_opacity(edge(tile.cell, area, 0.45));
        let vessel = tile.cell.shrink(4.);
        if tile.level > 0. {
            p.add(shapes::liquid_fill(
                vessel,
                16.,
                tile.level,
                tile.cell.left() * 0.02 + 4. * tile.level + 2. * tile.hover,
                true,
                with_alpha(color, 46),
            ));
        }
        if tile.focus {
            let line = Stroke::new(1.5, color);
            p.rect_stroke(vessel, 16., line, egui::StrokeKind::Inside);
        }
        if self.view.selected == Some(tile.app) {
            // Its icon is in the hero, so the place that it left stays open.
            shapes::cookie(
                &p,
                tile.cell.center_top() + vec2(0., 13. + icon / 2.),
                icon * 0.5,
                8,
                0.3 * tile.hover,
                with_alpha(color, 26),
                with_alpha(color, 170),
            );
            self.caption(&p, tile.app, tile.cell, icon, color, 1.);
        }
    }

    /// Name and, when the grid is sorted by something else, the value that sorts it.
    fn caption(&self, p: &Painter, app: usize, cell: Rect, icon: f32, color: Color32, ink: f32) {
        let app = &self.library.apps[app];
        let detail = match self.view.order {
            Order::Name => None,
            Order::Size => Some(if app.size == 0 {
                "—".into()
            } else {
                bytes(app.size)
            }),
            Order::Recent => Some(if app.installed == 0 {
                "—".into()
            } else {
                order::ago(app.installed, chrono::Utc::now().timestamp())
            }),
        };
        // One long word shrinks a little before it is cut, so it never breaks in the middle.
        let room = cell.width() - 8.;
        let words = app.title().split(|c: char| !c.is_alphanumeric());
        let widths = words.map(|word| {
            let font = egui::FontId::proportional(12.5);
            p.layout_no_wrap(word.to_owned(), font, color).size().x
        });
        let scale = room / widths.fold(room, f32::max);
        let line = |text: String, size, color: Color32, rows, y| {
            let mut job = egui::text::LayoutJob::simple(
                text,
                egui::FontId::proportional(size),
                color.gamma_multiply(ink),
                room,
            );
            job.wrap.max_rows = rows;
            job.wrap.break_anywhere = rows == 1;
            job.halign = egui::Align::Center;
            p.galley(cell.center_top() + vec2(0., y), p.layout_job(job), color);
        };
        let rows = if detail.is_some() || scale < 0.86 {
            1
        } else {
            2
        };
        let size = 12.5 * if scale < 0.86 { 1. } else { scale };
        line(app.title().to_owned(), size, color, rows, icon + 24.);
        if let Some(detail) = detail {
            line(detail, 11.5, muted(), 1, icon + 41.);
        }
    }

    /// Paint one icon wherever its flight has it.
    pub(super) fn icon(&mut self, ui: &Ui, p: &Painter, app: usize, sprite: &mut Sprite) {
        let info = &self.library.apps[app];
        let [ink, label] = sprite.ink();
        // Names only show up on arrival, since a cloud of moving text is just noise.
        let label = label * (1. - sprite.away() / 40.).max(0.);
        let (hover, press) = sprite
            .spot
            .map_or((0., 1.), |s| (s.hover, if s.pressed { 0.95 } else { 1. }));
        let (center, ink) = (sprite.center(), ink * sprite.fade);
        let size = sprite.size() * press * (1. + 0.07 * hover);
        if ink <= 0. || !p.clip_rect().expand(size).contains(center) {
            return;
        }
        let color = look(info.kind).2;
        if hover > 0. {
            shapes::cookie(
                p,
                center,
                size * 0.52 + 12. * hover,
                8,
                0.7 * hover,
                with_alpha(color, (34. * hover * ink) as u8),
                with_alpha(color, (80. * hover * ink) as u8),
            );
        }
        let wanted = sprite.spot.map_or(size, |spot| spot.size) * ui.pixels_per_point();
        if let Some(key) = &info.icon {
            // Few sizes, so icons are shared with the process list and decoded once.
            let px = if wanted <= 48. {
                48
            } else if wanted <= 110. {
                96
            } else {
                192
            };
            if let Some(texture) = self.icons.artwork(ui.ctx(), key, px)
                && sprite.texture.is_none_or(|(old, _)| old != texture)
            {
                let since = match sprite.texture {
                    None if sprite.born < self.now => self.now,
                    Some((_, since)) => since,
                    None => f64::MIN,
                };
                sprite.texture = Some((texture, since));
            }
        }
        let mut shown = 0.;
        if let Some((texture, since)) = sprite.texture {
            shown = ((self.now - since) / 0.18).clamp(0., 1.) as f32;
            if settings::current().reduce {
                shown = 1.;
            }
            self.moving |= shown < 1.;
            let pixels = ui.ctx().tex_manager().read().meta(texture).map(|m| m.size);
            let shape = pixels.map_or(Vec2::splat(1.), |[w, h]| vec2(w as f32, h as f32));
            p.image(
                texture,
                Rect::from_center_size(center, shape * size / shape.max_elem()),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE.gamma_multiply(ink * shown),
            );
        }
        if shown < 1. {
            // The letters wait a moment, since most icons only take a few frames to load.
            let age = (self.now - sprite.born) as f32;
            let letters = if info.icon.is_some() {
                (age - 0.7) / 0.2
            } else {
                1.
            };
            if letters < 1. && sprite.texture.is_none() {
                let rest = std::time::Duration::from_secs_f32((0.72 - age).max(0.));
                ui.ctx().request_repaint_after(rest);
            }
            let ink = ink * (1. - shown);
            let (lobes, tone, symbol) = order::monogram(info);
            shapes::cookie(
                p,
                center,
                size * 0.5,
                lobes,
                0.5 * hover,
                with_alpha(tone, (44. * ink) as u8),
                with_alpha(tone, (130. * ink) as u8),
            );
            if size > 26. && letters > 0. {
                p.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    symbol,
                    egui::FontId::proportional(size * 0.36),
                    tone.gamma_multiply(ink * letters.min(1.)),
                );
            }
        }
        if self.shelf.usage(app).is_some() && size > 26. {
            let at = center + vec2(0., size / 2. + 5.5);
            p.circle_filled(at, 2.5, teal().gamma_multiply(ink));
        }
        if let Some(cell) = sprite.spot.and_then(|spot| spot.cell)
            && label > 0.
        {
            // The label travels with its icon.
            let from = cell.center_top() + vec2(0., 13. + sprite.size() / 2.);
            let cell = cell.translate(center - from);
            self.caption(p, app, cell, sprite.size(), secondary(), label * ink);
            if self.view.motion.place == Place::Results {
                let (icon, lobes, color) = look(info.kind);
                let at = center + Vec2::splat(size * 0.42);
                p.circle_filled(at, 11., glass_strong().gamma_multiply(label * ink));
                shapes::badge(
                    p,
                    at,
                    9.5,
                    lobes,
                    icon,
                    color.gamma_multiply(label * ink),
                    0.,
                );
            }
        }
    }

    pub(super) fn nothing(&self, p: &Painter, area: Rect, ink: f32) {
        let mut p = p.clone();
        p.multiply_opacity(ink.min(1.));
        let at = area.center() - vec2(0., 22.);
        let mut query: String = self.view.query.trim().chars().take(28).collect();
        if query.len() < self.view.query.trim().len() {
            query.push('…');
        }
        shapes::badge(&p, at, 30., 9, Icon::Search, tertiary(), 0.);
        for (y, size, color, text) in [
            (
                52.,
                16.,
                secondary(),
                trf!("Nada con “{query}”", "Nothing with “{query}”"),
            ),
            (
                74.,
                12.5,
                muted(),
                tr(
                    "Probá con otra palabra o con lo que hace",
                    "Try another word, or what it does",
                )
                .to_owned(),
            ),
        ] {
            p.text(
                at + vec2(0., y),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(size),
                color,
            );
        }
    }
}

/// The glass of a folder with its tide of `[level, phase]`. It thickens as it opens, so it hides
/// what it covers.
fn vessel(p: &Painter, r: Rect, color: Color32, tide: [f32; 2], open: f32, hover: f32) {
    let ink = |alpha: f32| color.gamma_multiply(alpha / 255.);
    let depth = 174. + 72. * (4. * open).min(1.);
    p.rect_filled(r, ROUND, with_alpha(primary(), depth as u8));
    p.rect_filled(r, ROUND, ink(12. + 12. * hover));
    let open = open.min(1.);
    p.add(shapes::liquid_fill(
        r.shrink(1.),
        ROUND,
        tide[0] * (1. - 0.72 * open),
        tide[1],
        true,
        ink(52. - 22. * open),
    ));
    let line = Stroke::new(1.2, glass_border().lerp_to_gamma(ink(150.), hover));
    p.rect_stroke(r, ROUND, line, egui::StrokeKind::Inside);
}

fn badge_seat(card: Rect) -> Pos2 {
    card.left_bottom() + vec2(16. + 17., -30.)
}

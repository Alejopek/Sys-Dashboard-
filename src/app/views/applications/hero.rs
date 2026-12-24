//! The header: the whole library, one section or one application, always around one cookie.
use super::{
    Place, Stage, id, layout, look,
    motion::{Feel, Spring},
    order, touch,
};
use crate::app::{
    Color32, Icon, apps::Usage, bytes, glass_strong, icons::paint_icon_on, muted,
    paint_glass_surface, primary, secondary, settings, shapes, spring, teal, tertiary, theme, tr,
    with_alpha,
};
use eframe::egui::{self, Align2, FontId, Painter, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};
use std::f32::consts::PI;

const TURN: Feel = Feel(0.5, 0.95, 0.002);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Subject {
    #[default]
    Library,
    Section(usize),
    App(usize),
}

/// The change between two subjects. It can be reversed halfway.
pub(super) struct Turn {
    subject: Subject,
    before: Subject,
    /// 1 when the current subject has fully arrived.
    t: Spring<1>,
}

/// Color of a capsule. It moves away from the color of its glyph, never towards it.
fn tone(color: Color32, depth: f32) -> Color32 {
    // The accents of light themes are closer to it.
    let base = if theme::light() { 0.15 } else { 0.08 };
    color.lerp_to_gamma(secondary(), base + 0.3 * depth)
}

impl Turn {
    fn rest(subject: Subject) -> Self {
        Self {
            subject,
            before: subject,
            t: Spring::rest([1.]),
        }
    }

    fn show(&mut self, subject: Subject) {
        if subject != self.subject {
            let t = if subject == self.before {
                1. - self.t.at[0]
            } else {
                0.
            };
            self.t = Spring::rest([t]);
            self.before = std::mem::replace(&mut self.subject, subject);
        }
    }
}

/// Center and size of the icon that sits in the cookie.
pub(super) fn seat(r: Rect) -> (Pos2, f32) {
    let radius = r.height() / 2. - 10.;
    (r.left_center() + vec2(radius + 18., 0.), radius * 1.24)
}

/// A capsule of the vessel.
struct Pour {
    r: Rect,
    color: Color32,
    /// Position in the library when it stands for an application.
    app: Option<usize>,
    icon: Icon,
    name: String,
    size: u64,
    id: egui::Id,
    hot: bool,
    dim: bool,
}

impl Stage<'_> {
    fn subject(&self) -> Subject {
        match (self.view.selected, self.view.motion.place) {
            (Some(i), _) => Subject::App(i),
            (_, Place::Folder(i)) => Subject::Section(i),
            _ => Subject::Library,
        }
    }

    /// How far the current subject has arrived.
    fn arrived(&self) -> f32 {
        let turn = self.view.motion.hero.as_ref();
        turn.map_or(1., |turn| turn.t.at[0].clamp(0., 1.))
    }

    /// Lobes and color of the cookie.
    fn cookie(&self, subject: Subject) -> (usize, Color32) {
        match subject {
            Subject::Library => (12, tertiary()),
            Subject::Section(i) => {
                let (_, lobes, color) = look(self.library.folders[i].kind);
                (lobes, color)
            }
            Subject::App(i) => {
                let app = &self.library.apps[i];
                (order::monogram(app).0.max(8), look(app.kind).2)
            }
        }
    }

    /// Returns the application whose processes the user wants to see.
    pub(super) fn hero(&mut self, ui: &Ui, r: Rect) -> Option<usize> {
        let subject = self.subject();
        let turn = &mut self.view.motion.hero;
        let turn = turn.get_or_insert_with(|| Turn::rest(subject));
        turn.show(subject);
        self.moving |= turn.t.advance([1.], self.dt, TURN);
        let (before, t) = (turn.before, turn.t.at[0].clamp(0., 1.));
        let (from, to) = (self.cookie(before), self.cookie(subject));
        let color = from.1.lerp_to_gamma(to.1, t);

        paint_glass_surface(ui, r, 28.);
        let p = ui.painter().clone();
        p.rect_filled(r, 28., with_alpha(color, 14));
        let (center, _) = seat(r);
        let radius = r.height() / 2. - 10.;
        let grow = spring(self.elapsed / 0.6);
        // One roll per change, in the direction of the change.
        let roll = (1. - grow) * 1.2 + t * PI * 0.5 + (t * PI).sin() * 0.25;
        for (size, turn, fill, line) in [
            (radius, -roll, with_alpha(color, 26), with_alpha(color, 44)),
            (radius * 0.86, roll, glass_strong(), with_alpha(color, 125)),
        ] {
            let lobes = [from.0, to.0];
            shapes::morph(&p, center, size * grow, lobes, t, turn, [fill, line]);
        }

        let mut result = None;
        // The old subject leaves during the first half and the new one arrives in the second.
        for (subject, ink, shift) in [
            (before, 1. - t * 2.5, -30. * t),
            (subject, (t - 0.4) / 0.6, 30. * (1. - t)),
        ] {
            if ink <= 0. {
                continue;
            }
            let mut p = p.clone();
            p.multiply_opacity(ink);
            let live = subject == self.subject();
            let glyph = match subject {
                Subject::Library => Some(Icon::Apps),
                Subject::Section(i) => Some(look(self.library.folders[i].kind).0),
                Subject::App(_) => None,
            };
            if let Some(glyph) = glyph.filter(|_| grow > 0.) {
                let mut p = p.clone();
                if let Subject::Section(i) = subject
                    && [before, self.subject()].contains(&Subject::Library)
                {
                    // The badge that flies from the folder brings its own glyph.
                    let open = self.view.motion.surfaces[i].at[0];
                    p.multiply_opacity((open - 0.8) / 0.2);
                }
                let size = Vec2::splat(radius * 0.84 * grow);
                paint_icon_on(&p, glyph, color, Rect::from_center_size(center, size));
            }
            let body = Rect::from_min_max(
                pos2(center.x + radius + 20., r.top()),
                r.right_bottom() - vec2(22., 0.),
            )
            .translate(vec2(shift, 0.));
            match subject {
                Subject::App(i) => result = self.details(ui, &p, body, i, live).or(result),
                _ => self.overview(ui, &p, body, subject, live),
            }
        }
        result
    }

    /// Totals, and the vessel that shows where the space goes.
    fn overview(&mut self, ui: &Ui, p: &Painter, r: Rect, subject: Subject, live: bool) {
        let library = self.library;
        let programs = library.folders.iter();
        let programs = programs
            .filter(|f| f.kind == crate::app::apps::Kind::Terminal)
            .map(|f| f.apps.len())
            .sum::<usize>();
        let windows = library.apps.len() - programs;
        let (title, about) = match subject {
            Subject::Section(i) => {
                let folder = &library.folders[i];
                let share = 100. * folder.size as f64 / library.size.max(1) as f64;
                let count = folder.apps.len();
                (
                    folder.kind.label().to_owned(),
                    if folder.size == 0 {
                        trf!("{count} en total", "{count} in total")
                    } else {
                        trf!(
                            "{count} instalada{}  ·  {}  ·  {share:.0}% del total",
                            "{count} installed{}  ·  {}  ·  {share:.0}% of the total",
                            if count == 1 || settings::current().english {
                                ""
                            } else {
                                "s"
                            },
                            bytes(folder.size)
                        )
                    },
                )
            }
            _ if self.view.motion.place == Place::Results => {
                let found = self.view.cache.shown.len();
                (
                    if found == 1 {
                        tr("1 resultado", "1 result").to_owned()
                    } else {
                        trf!("{found} resultados", "{found} results")
                    },
                    trf!("De {} en total", "Out of {} in total", library.apps.len()),
                )
            }
            _ => (
                match library.size {
                    0 => tr("Tamaño desconocido", "Unknown size").to_owned(),
                    size => bytes(size),
                },
                format!(
                    "{windows} {}  ·  {programs} {}",
                    if windows == 1 {
                        tr("aplicación", "application")
                    } else {
                        tr("aplicaciones", "applications")
                    },
                    if programs == 1 {
                        tr("programa de terminal", "terminal program")
                    } else {
                        tr("programas de terminal", "terminal programs")
                    }
                ),
            ),
        };
        let tall = r.height() > 140.;
        let y = if tall { 34. } else { 28. };
        shapes::fit(p, r.min + vec2(0., y), &title, 27., secondary(), r.width());
        shapes::fit(
            p,
            r.min + vec2(1., y + 23.),
            &about,
            13.,
            muted(),
            r.width(),
        );
        let vessel = Rect::from_min_max(
            pos2(r.left(), r.top() + if tall { 76. } else { 66. }),
            pos2(r.right(), r.bottom() - if tall { 20. } else { 16. }),
        );
        let pours = match subject {
            Subject::Section(i) => self.section_pours(vessel, i),
            _ => self.library_pours(vessel),
        };
        for (i, pour) in pours.iter().enumerate() {
            if pour.r.width() > 1. {
                self.pour(ui, p, pour, i, live);
            }
        }
    }

    /// One capsule per section. The one that opens pushes the others out.
    fn library_pours(&mut self, r: Rect) -> Vec<Pour> {
        let library = self.library;
        let weights = library.weights();
        let widths = layout::spans(&weights, r.width(), 27.);
        let surfaces = &self.view.motion.surfaces[..weights.len()];
        let front = (0..weights.len())
            .max_by(|a, b| surfaces[*a].at[0].total_cmp(&surfaces[*b].at[0]))
            .unwrap_or(0);
        let open = surfaces[front].at[0].clamp(0., 1.);
        let results = self.view.motion.place == Place::Results;
        let hot = self.view.motion.hot[usize::from(self.view.motion.place == Place::Shelf)];
        self.view.motion.hot[0] = None;
        let mut x = 0.;
        (0..weights.len())
            .map(|i| {
                let folder = &library.folders[i];
                let (icon, _, color) = look(folder.kind);
                let edge = |x: f32, open_edge: f32| egui::lerp(x..=open_edge, open);
                let left = edge(x, if i <= front { 0. } else { r.width() });
                x += widths[i];
                let right = edge(x, if i < front { 0. } else { r.width() });
                Pour {
                    r: Rect::from_x_y_ranges(r.left() + left..=r.left() + right - 3., r.y_range()),
                    color: tone(color, 0.),
                    app: None,
                    icon,
                    name: folder.kind.label().to_owned(),
                    size: folder.size,
                    id: id("pour", i),
                    hot: hot == Some(i),
                    dim: results && self.view.cache.hits.get(i) == Some(&0),
                }
            })
            .collect()
    }

    /// The heaviest applications of a section, and the rest together.
    fn section_pours(&mut self, r: Rect, section: usize) -> Vec<Pour> {
        let library = self.library;
        let folder = &library.folders[section];
        let (_, _, color) = look(folder.kind);
        let mut heavy = self.view.cache.heavy[section].clone();
        heavy.truncate((r.width() / 46.) as usize);
        let size = |i: &usize| library.apps[*i].size;
        let rest = folder.size.saturating_sub(heavy.iter().map(size).sum());
        let mut weights: Vec<_> = heavy.iter().map(|i| size(i) as f32).collect();
        if rest > 0 && heavy.len() < folder.apps.len() {
            weights.push(rest as f32);
        }
        let hot = self.view.motion.hot[1];
        self.view.motion.hot[0] = None;
        let mut x = r.left();
        let widths = layout::spans(&weights, r.width(), 32.);
        let pours = widths.iter().enumerate().map(|(i, width)| {
            let app = heavy.get(i).copied();
            let left = x;
            x += width;
            Pour {
                r: Rect::from_x_y_ranges(left..=x - 3., r.y_range()),
                color: tone(color, i as f32 / widths.len() as f32),
                app,
                icon: Icon::More,
                name: app.map_or(tr("El resto", "The rest").into(), |i| {
                    library.apps[i].title().to_owned()
                }),
                size: app.map_or(rest, |i| library.apps[i].size),
                id: id("app-pour", app.unwrap_or(usize::MAX)),
                hot: app.is_some() && hot == app,
                dim: false,
            }
        });
        pours.collect()
    }

    fn pour(&mut self, ui: &Ui, p: &Painter, pour: &Pour, i: usize, live: bool) {
        let resting = !live || self.arrived() < 0.6;
        let mut hover = 0.;
        if !resting {
            // The keyboard already reaches the folders and the icons that they stand for.
            let resp = ui.interact(pour.r, pour.id, egui::Sense::CLICK);
            // Everything that has no capsule of its own. There is nothing to open.
            let rest = pour.app.is_none() && matches!(self.subject(), Subject::Section(_));
            if !rest {
                hover = touch(ui, &resp, &pour.name, pour.hot);
                if resp.hovered() {
                    let shelf = self.view.motion.place == Place::Shelf;
                    self.view.motion.hot[0] = pour.app.or(shelf.then_some(i));
                }
            }
            if self.chosen(&resp) && !rest {
                match pour.app {
                    Some(app) => self.view.selected = Some(app),
                    None => {
                        self.view.query.clear();
                        self.view.open = Some(self.library.folders[i].kind);
                    }
                }
            }
            let share = 100. * pour.size as f64 / self.library.size.max(1) as f64;
            let resp = if rest {
                resp
            } else {
                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            };
            resp.on_hover_text(match pour.size {
                0 => pour.name.clone(),
                size => format!("{}\n{}  ·  {share:.1}%", pour.name, bytes(size)),
            });
        }
        let r = pour.r.expand2(vec2(0., 3. * hover));
        let mut p = p.clone();
        p.multiply_opacity(if pour.dim { 0.28 } else { 1. });
        let round = 14_f32.min(r.width() / 2.);
        p.rect_filled(r, round, with_alpha(pour.color, 34));
        let rise = 1. - (1. - ((self.elapsed - 0.03 * i as f32) / 0.7).clamp(0., 1.)).powi(3);
        let mut liquid = shapes::liquid_fill(
            r,
            round,
            (0.8 + 0.12 * hover) * rise,
            i as f32 * 1.3 + 4. * rise + 3. * hover,
            true,
            pour.color,
        );
        // Denser than a gauge, since a glyph has to be read on it.
        for vertex in liquid.vertices.iter_mut().step_by(2) {
            vertex.color = pour.color.gamma_multiply(0.9);
        }
        // A mesh has hard steps, which show in a color this strong.
        let filled = liquid.vertices.as_chunks::<2>().0.iter();
        let filled = filled.filter(|[floor, wave]| floor.pos.distance(wave.pos) > 0.5);
        let wave = filled.clone().map(|[_, wave]| wave.pos);
        let outline = wave
            .chain(filled.rev().map(|[floor, _]| floor.pos))
            .collect::<Vec<_>>();
        let line = Stroke::new(1., pour.color.gamma_multiply(0.9));
        p.add(liquid);
        if outline.len() > 2 {
            p.add(egui::Shape::closed_line(outline, line));
        }
        if r.width() < 22. {
            return;
        }
        let at = r.center() + vec2(0., r.height() * 0.08);
        let size = (r.width() - 8.).min(20. + 3. * hover);
        let mark = Rect::from_center_size(at, Vec2::splat(size));
        match pour.app {
            Some(app) => self.stamp(ui, &p, app, mark),
            None => paint_icon_on(&p, pour.icon, primary(), mark),
        }
    }

    /// A small still copy of an icon.
    fn stamp(&mut self, ui: &Ui, p: &Painter, app: usize, r: Rect) {
        let app = &self.library.apps[app];
        let texture = app.icon.as_ref();
        match texture.and_then(|key| self.icons.artwork(ui.ctx(), key, 48)) {
            Some(texture) => {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                p.image(texture, r.expand(1.), uv, Color32::WHITE);
            }
            // The letters wait a moment for an icon that is still loading.
            None if app.icon.is_none() || self.now - self.view.motion.since > 0.7 => {
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    order::monogram(app).2,
                    FontId::proportional(13.),
                    primary(),
                );
            }
            None => {}
        }
    }

    /// What is known about one application.
    fn details(&mut self, ui: &Ui, p: &Painter, r: Rect, i: usize, live: bool) -> Option<usize> {
        let library = self.library;
        let app = &library.apps[i];
        let color = look(app.kind).2;
        let usage = self.shelf.usage(i);
        let block = if usage.is_some() { 128. } else { 96. };
        let y = r.top() + (r.height() - block) / 2.;
        let gauge = pos2(r.right() - 54., r.center().y);
        let right = if app.size > 0 {
            gauge.x - 62.
        } else {
            r.right() - 24.
        };
        let left = r.left();
        let width = right - left;
        let title = shapes::fit(p, pos2(left, y + 25.), app.title(), 24., secondary(), width);
        let about = shapes::fit(p, pos2(left, y + 47.), app.summary(), 13., muted(), width);

        let hint = |r: Rect, name: &str, text: String| {
            if live {
                ui.interact(r, id(name, i), egui::Sense::hover())
                    .on_hover_text(text);
            }
        };
        if title.elided || about.elided {
            let r = Rect::from_min_size(pos2(left, y + 10.), vec2(width, 46.));
            hint(r, "title", app.full());
        }
        let (glyph, origin, meaning) = order::origin(app.origin);
        let mut chips = vec![(glyph, origin.to_owned(), color, meaning.to_owned())];
        if !app.version.is_empty() {
            // Epoch and build number only matter to the package manager.
            let short = app.version.split_once(':').map_or(&*app.version, |v| v.1);
            let short = short.rsplit_once('-').map_or(short, |v| v.0);
            chips.push((
                Icon::Layers,
                short.chars().take(16).collect(),
                tertiary(),
                trf!("Versión {}", "Version {}", app.version),
            ));
        }
        if app.installed > 0 {
            chips.push((
                Icon::Clock,
                order::ago(app.installed, chrono::Utc::now().timestamp()),
                secondary(),
                trf!(
                    "Instalada el {}",
                    "Installed on {}",
                    order::exact(app.installed)
                ),
            ));
        }
        let mut at = pos2(left, y + 62.);
        for (n, (glyph, text, tone, about)) in chips.into_iter().enumerate() {
            let galley = p.layout_no_wrap(text.clone(), FontId::proportional(12.), muted());
            if at.x > left && at.x + galley.size().x + 36. > right {
                break;
            }
            let width = shapes::chip(p, at, glyph, &text, tone);
            let name = ["origin", "version", "date"][n.min(2)];
            hint(Rect::from_min_size(at, vec2(width, 26.)), name, about);
            at.x += width + 7.;
        }
        let mut processes = None;
        if let Some(usage) = usage
            && self.live(ui, p, pos2(left, y + 94.), usage, live.then_some(i))
        {
            processes = Some(i);
        }
        if app.size > 0 {
            let largest = &library.apps[self.view.cache.largest];
            let share = app.size as f32 / largest.size.max(1) as f32;
            let grow = self.arrived();
            shapes::ticks(p, gauge, 46., 30, share * grow, color, 0.);
            let icon = Rect::from_center_size(gauge - vec2(0., 15.), Vec2::splat(16.));
            paint_icon_on(p, Icon::Disk, color, icon);
            let text = bytes(app.size);
            let (value, unit) = text.split_once(' ').unwrap_or((&text, ""));
            for (y, text, size, color) in [(6., value, 20., secondary()), (22., unit, 11., muted())]
            {
                p.text(
                    gauge + vec2(0., y),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(size),
                    color,
                );
            }
            hint(
                Rect::from_center_size(gauge, Vec2::splat(92.)),
                "size",
                trf!(
                    "{:.0}% de lo que ocupa {}, la más pesada",
                    "{:.0}% of what {}, the largest one, takes",
                    share * 100.,
                    largest.title()
                ),
            );
        }
        if live {
            self.dismiss(ui, p, pos2(r.right() + 4., r.top() + 20.));
        }
        processes
    }

    /// What it uses right now. The whole pill opens its processes.
    fn live(&self, ui: &Ui, p: &Painter, at: Pos2, usage: Usage, app: Option<usize>) -> bool {
        let load = [
            (Icon::Cpu, format!("{:.1}%", usage.cpu)),
            (Icon::Memory, bytes(usage.memory)),
        ]
        .map(|(icon, text)| {
            let font = FontId::proportional(13.);
            (icon, p.layout_no_wrap(text, font, secondary()))
        });
        let width: f32 = load.iter().map(|(_, text)| text.size().x + 32.).sum();
        let r = Rect::from_min_size(at, vec2(width + 54., 28.));
        let c = teal();
        let (mut hover, mut clicked) = (0., false);
        if let Some(app) = app {
            let title = tr("Ver sus procesos", "See its processes");
            let resp = ui
                .interact(r, id("live", app), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            hover = touch(ui, &resp, title, false);
            clicked = self.chosen(&resp.on_hover_text(title));
        }
        p.rect_filled(r, 14., with_alpha(c, (30. + 26. * hover) as u8));
        p.rect_stroke(
            r,
            14.,
            Stroke::new(1., with_alpha(c, (80. + 120. * hover) as u8)),
            egui::StrokeKind::Inside,
        );
        let dot = r.left_center() + vec2(16., 0.);
        p.circle_filled(dot, 6. + 2. * hover, with_alpha(c, 60));
        p.circle_filled(dot, 3., c);
        let mut at = r.left_center() + vec2(29., 0.);
        for (icon, text) in load {
            let seat = Rect::from_center_size(at + vec2(7., 0.), Vec2::splat(14.));
            paint_icon_on(p, icon, muted(), seat);
            let size = text.size();
            p.galley(at + vec2(19., -size.y / 2.), text, secondary());
            at.x += size.x + 32.;
        }
        // The arrow has its own disc, which moves first.
        let arrow = r.right_center() - vec2(15. - 2. * hover, 0.);
        p.circle_filled(arrow, 10., c);
        p.add(egui::Shape::line(
            vec![
                arrow + vec2(-1.8, -4.),
                arrow + vec2(2.2, 0.),
                arrow + vec2(-1.8, 4.),
            ],
            Stroke::new(1.8, primary()),
        ));
        clicked
    }

    fn dismiss(&mut self, ui: &Ui, p: &Painter, at: Pos2) {
        let title = tr("Cerrar", "Close");
        let resp = ui
            .interact(
                Rect::from_center_size(at, Vec2::splat(30.)),
                id("dismiss", 0),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hover = touch(ui, &resp, title, false);
        let turn = if settings::current().reduce {
            0.
        } else {
            hover * PI / 2.
        };
        p.circle_filled(
            at,
            11. + 2. * hover,
            with_alpha(secondary(), (22. + 30. * hover) as u8),
        );
        for angle in [PI / 4., -PI / 4.] {
            let arm = Vec2::angled(angle + turn) * 4.5;
            p.line_segment([at - arm, at + arm], Stroke::new(1.7, secondary()));
        }
        if resp.on_hover_text(title).clicked() {
            self.view.selected = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_mind_returns_the_same_way() {
        let mut turn = Turn::rest(Subject::Library);
        turn.show(Subject::Section(2));
        for _ in 0..6 {
            turn.t.advance([1.], 1. / 60., TURN);
        }
        let t = turn.t.at[0];
        turn.show(Subject::Library);
        assert_eq!(turn.before, Subject::Section(2));
        assert!((turn.t.at[0] - (1. - t)).abs() < 1e-6);
        // Somewhere new starts from the beginning.
        turn.show(Subject::App(1));
        assert_eq!((turn.before, turn.t.at[0]), (Subject::Library, 0.));
    }

    #[test]
    fn glyphs_can_be_read_on_every_capsule() {
        use crate::app::{apps::Kind, catalog, palette};
        let initial = (palette::palette(), 0);
        for (i, theme) in catalog::THEMES.iter().enumerate() {
            for light in [false, true] {
                palette::install_palette(theme.palette(light), i + 2);
                for kind in Kind::ALL {
                    for depth in [0., 0.5, 1.] {
                        let liquid = primary().lerp_to_gamma(tone(look(kind).2, depth), 0.94);
                        let contrast = catalog::contrast(liquid, primary());
                        let case = format!("{} {light} {kind:?} {depth}", theme.name);
                        assert!(contrast >= 3., "{case}: {contrast}");
                    }
                }
            }
        }
        palette::install_palette(initial.0, initial.1);
    }
}

//! Full-panel palette picker. The ink covers the old controls before swapping pages.
use super::{
    App, Cue, Pos2, Rect, Stroke, Ui, Vec2, center, control, egui, feedback, label, outline,
    primary, secondary, slot, tertiary, tr, vec2, with_alpha,
};
use crate::app::{catalog::THEMES, palette::accents_for};

#[derive(Default)]
pub(super) struct Gallery {
    pub(super) open: bool,
    started: Option<f64>,
}

pub(super) fn name(index: usize) -> &'static str {
    match index {
        0 => "Caelestia",
        1 => "SysDash",
        _ => THEMES[index - 2].name,
    }
}

impl App {
    pub(super) fn toggle_gallery(&mut self, ctx: &egui::Context) {
        let gallery = &mut self.panel.gallery;
        if gallery.started.is_some() {
            return;
        }
        gallery.open = !gallery.open;
        gallery.started = (!self.prefs.reduce).then(|| ctx.input(|i| i.time));
        self.panel.reset = false;
        if self.sound {
            feedback::play(Cue::Navigate);
        }
        ctx.request_repaint();
    }

    pub(super) fn panel_contents(&mut self, ui: &mut Ui, r: Rect) {
        if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
            return;
        }
        let gallery = &mut self.panel.gallery;
        let t = gallery.started.map_or(1., |start| {
            ((ui.input(|i| i.time) - start) / 0.56).clamp(0., 1.) as f32
        });
        let entering = gallery.open;
        if t < 1. {
            ui.ctx().request_repaint();
        } else {
            gallery.started = None;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        if t < 1. {
            child.disable();
            child.set_opacity(ui.opacity());
        }
        if entering == (t >= 0.5) {
            self.palette_gallery(&child, r.shrink2(vec2(26., 0.)));
        } else {
            self.settings_home(&mut child, r);
        }
        if t < 1. {
            curtain(ui, r, t, entering);
        }
    }

    fn palette_gallery(&mut self, ui: &Ui, body: Rect) {
        let p = ui.painter();
        let at = body.min + vec2(21., 43.);
        let back = tr("Volver a Apariencia", "Back to Appearance");
        let (resp, h) = control(
            ui,
            Rect::from_center_size(at, Vec2::splat(42.)),
            back,
            None,
            tertiary(),
        );
        p.circle_filled(at, 21., with_alpha(tertiary(), (28. + 26. * h) as u8));
        let tip = at - vec2(8. + 2. * h, 0.);
        let pen = Stroke::new(2., tertiary());
        p.line_segment([tip, at + vec2(8., 0.)], pen);
        for y in [-7., 7.] {
            p.line_segment([tip, tip + vec2(7., y)], pen);
        }
        if resp.on_hover_text(back).clicked() {
            self.toggle_gallery(ui.ctx());
        }
        label(
            p,
            body.min + vec2(58., 32.),
            tr("Paletas", "Palettes"),
            24.,
            secondary(),
        );
        label(
            p,
            body.min + vec2(58., 56.),
            name(self.prefs.palette),
            14.,
            tertiary(),
        );

        let mode = Rect::from_min_size(body.right_top() + vec2(-186., 22.), vec2(186., 42.));
        p.rect_filled(mode, 22., with_alpha(secondary(), 15));
        let mut switch = None;
        for (i, title) in [tr("Oscuro", "Dark"), tr("Claro", "Light")]
            .into_iter()
            .enumerate()
        {
            let r = slot(mode.shrink(4.), i, 2);
            let selected = self.light == (i == 1);
            let (resp, h) = control(ui, r, title, Some(selected), tertiary());
            let fill = if selected {
                tertiary().lerp_to_gamma(secondary(), h * 0.15)
            } else {
                with_alpha(tertiary(), (h * 30.) as u8)
            };
            p.rect_filled(r, 18., fill);
            center(
                p,
                r.center(),
                title,
                14.,
                if selected { primary() } else { secondary() },
            );
            if resp.clicked() {
                switch = Some((i == 1, r.center()));
            }
        }
        // Keep the captured frame consistent when starting a radial reveal.
        let mut choice = None;
        for index in 0..THEMES.len() + 2 {
            let (col, columns, y, height) = if index < 2 {
                (index, 2, 84., 72.)
            } else {
                let n = index - 2;
                (n % 4, 4, 170. + (n / 4) as f32 * 73., 63.)
            };
            let row = Rect::from_min_size(body.min + vec2(0., y), vec2(body.width(), height));
            let r = slot(row, col, columns);
            if ui.is_rect_visible(r) && self.palette_tile(ui, r, index) {
                choice = Some((index, r.center()));
            }
        }
        if let Some((index, origin)) = choice {
            if index != self.prefs.palette {
                self.prefs.palette = index;
                self.reveal_theme(ui.ctx(), origin);
            }
        } else if let Some((light, origin)) = switch {
            self.set_light(ui.ctx(), light, origin);
        }
    }

    fn palette_tile(&self, ui: &Ui, r: Rect, index: usize) -> bool {
        let selected = index == self.prefs.palette;
        let pal = self.scheme_for(index, self.light);
        let title = name(index);
        let (resp, hover) = control(ui, r, title, Some(selected), tertiary());
        let p = ui.painter();
        let motion = if self.prefs.reduce { 0. } else { hover };
        let card = r.translate(vec2(0., -2. * motion));
        p.rect_filled(
            card,
            17.,
            pal.primary.lerp_to_gamma(pal.tertiary, 0.07 * hover),
        );
        outline(
            p,
            card,
            17.,
            with_alpha(pal.secondary, (42. + hover * 90.) as u8),
        );
        if selected {
            outline(p, card.expand(2.), 19., tertiary());
            let at = card.right_top() + vec2(-17., 17.);
            p.circle_filled(at, 9., pal.tertiary);
            let pen = Stroke::new(1.8, pal.primary);
            let joint = at + vec2(-1., 3.);
            p.line_segment([at - vec2(4., 0.), joint], pen);
            p.line_segment([joint, at + vec2(4., -3.)], pen);
        }
        label(p, card.min + vec2(13., 17.), title, 14., pal.secondary);
        if index < 2 {
            let detail = match index {
                0 if self.scheme.is_some() => {
                    tr("Dinámica · Sigue al sistema", "Dynamic · Follows system")
                }
                0 => tr(
                    "Dinámica · Sin esquema, usa SysDash",
                    "Dynamic · No scheme, using SysDash",
                ),
                _ => tr("Predeterminada", "Default"),
            };
            label(p, card.min + vec2(13., 35.), detail, 12., pal.secondary);
        }
        let mut accents = accents_for(index, self.light);
        // Some themes use a chart color as their main accent.
        for color in &mut accents {
            if *color == pal.tertiary {
                *color = pal.secondary;
            }
        }
        let [green, blue, violet, gold] = accents;
        let strip = card.shrink2(vec2(12., 10.)).with_min_y(card.bottom() - 26.);
        // Let the accent stretch into the neighboring swatches on hover.
        let unit = (strip.width() - 12.) / 5.;
        let mut x = strip.left();
        for (i, color) in [pal.tertiary, green, blue, violet, gold]
            .into_iter()
            .enumerate()
        {
            let w = unit
                * if i == 0 {
                    1.4 + motion * 0.6
                } else {
                    0.9 - motion * 0.15
                };
            p.rect_filled(
                Rect::from_min_size(Pos2::new(x, strip.top()), vec2(w, strip.height())),
                8.,
                color,
            );
            x += w + 3.;
        }
        resp.clicked()
    }
}

// A single strip mesh follows the rounded panel edges in either direction.
fn curtain(ui: &Ui, r: Rect, t: f32, entering: bool) {
    ui.painter().add(ink_mesh(r, t, entering));
}

fn ink_mesh(r: Rect, t: f32, entering: bool) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(322);
    mesh.indices.reserve(960);
    let c = tertiary();
    let u = (2. * t - 1.).abs();
    let height = r.height() + 100.;
    let progress = 1. - u * u * (3. - 2. * u);
    let from_top = entering == (t < 0.5);
    for i in 0..=160 {
        let x = r.width() * i as f32 / 160.;
        let dx = (32. - x.min(r.width() - x)).max(0.);
        let inset = 32. - (1024. - dx * dx).sqrt();
        let wave = (x * 0.021 + t * 4.).sin() * 22. + (x * 0.046 - t * 6.).cos() * 14.;
        let edge = (progress * height - 50. + wave).clamp(inset, r.height() - inset);
        let (a, b) = if from_top {
            (inset, edge)
        } else {
            (r.height() - edge, r.height() - inset)
        };
        mesh.colored_vertex(r.min + vec2(x, a), c);
        mesh.colored_vertex(r.min + vec2(x, b), c);
        let n = i * 2;
        if n > 0 {
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_covers_the_panel_at_the_swap_and_reverses_on_exit() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(728., 550.));
        for entering in [true, false] {
            for t in [0., 0.25, 0.5, 0.75, 1.] {
                let mesh = ink_mesh(rect, t, entering);
                assert!(mesh.is_valid());
                assert!(mesh.vertices.iter().all(|v| rect.contains(v.pos)));
                let mid = &mesh.vertices[160..162];
                if t == 0. || t == 1. {
                    assert_eq!(mid[0].pos, mid[1].pos);
                } else if t == 0.5 {
                    assert_eq!(mid[0].pos.y, rect.top());
                    assert_eq!(mid[1].pos.y, rect.bottom());
                } else {
                    assert_eq!(mid[0].pos.y == rect.top(), entering == (t < 0.5));
                    assert_eq!(mid[1].pos.y == rect.bottom(), entering != (t < 0.5));
                }
            }
        }
    }
}

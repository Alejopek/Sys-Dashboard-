//! Shortcut editor: press a row, then press the keys.
use super::{
    controls::{control, label, outline, slot},
    current,
    gallery::Sheet,
    glyphs::{self, Glyph},
    pages,
};
use crate::app::{
    App, Cue, Icon, Page, amber, blue,
    icons::paint_icon_on,
    muted, primary, purple, secondary, shapes,
    shortcuts::{
        ACTIONS, Action, COUNT, Capture, Refusal, Shortcuts, caps, capture, modifier_caps,
    },
    teal, tertiary, tr, with_alpha,
};
use eframe::egui::{self, Color32, FontId, Painter, Rect, Ui, Vec2, pos2, vec2};
use std::f32::consts::PI;

#[derive(Default)]
pub(super) struct Recorder {
    pub(super) row: Option<usize>,
    /// Row, time and reason of the last refused combination.
    refused: Option<(usize, f64, Refusal)>,
    /// Rows that changed together and when.
    changed: Option<([usize; 2], f64)>,
}

fn describe(action: Action) -> (&'static str, Result<Icon, Glyph>, Color32) {
    let entry = |name, icon, c| (name, Ok(icon), c);
    match action {
        Action::Settings => (
            tr("Configuración", "Settings"),
            Err(Glyph::Keyboard),
            tertiary(),
        ),
        Action::Pause => entry(tr("Pausar monitor", "Pause monitor"), Icon::Pause, amber()),
        Action::Search => entry(tr("Buscar", "Search"), Icon::Processes, blue()),
        Action::Theme => (
            tr("Claro u oscuro", "Light or dark"),
            Err(Glyph::Contrast),
            purple(),
        ),
        Action::Sidebar => entry(
            tr("Barra lateral", "Sidebar"),
            Icon::SidebarCollapse,
            teal(),
        ),
        Action::Previous => entry(
            tr("Sección anterior", "Previous page"),
            Icon::Upload,
            blue(),
        ),
        Action::Next => entry(tr("Sección siguiente", "Next page"), Icon::Download, blue()),
        Action::Close => entry(tr("Cerrar ventana", "Close window"), Icon::Display, amber()),
        Action::Open(page) => {
            let (_, icon, name) = pages()
                .into_iter()
                .find(|(p, ..)| *p == page)
                .unwrap_or(pages()[0]);
            entry(name, icon, tertiary())
        }
    }
}

impl App {
    /// Returns whether a row is waiting for keys, which silences every other shortcut.
    pub(crate) fn record_shortcut(&mut self, ctx: &egui::Context) -> bool {
        let Some(row) = self.panel.recorder.row else {
            return false;
        };
        if !self.panel.visible() || self.panel.gallery.sheet != Sheet::Shortcuts {
            self.panel.recorder.row = None;
            return false;
        }
        let now = ctx.input(|i| i.time);
        let Some(event) = capture(ctx) else {
            return true;
        };
        let mut other = row;
        match event {
            Capture::Cancel => {
                self.panel.recorder.row = None;
                return true;
            }
            Capture::Refused(reason) => {
                self.cue = Some(Cue::Refuse);
                self.panel.recorder.refused = Some((row, now, reason));
                return true;
            }
            Capture::Clear => self.prefs.shortcuts.0[row] = None,
            Capture::Combo(combo) => {
                other = self.prefs.shortcuts.assign(row, combo).unwrap_or(row);
            }
        }
        self.panel.recorder = Recorder {
            changed: Some(([row, other], now)),
            ..Default::default()
        };
        self.cue = Some(Cue::Key);
        self.save_prefs();
        ctx.request_repaint();
        true
    }

    pub(super) fn shortcut_sheet(&mut self, ui: &Ui, body: Rect) {
        let now = ui.input(|i| i.time);
        let refusal = self
            .panel
            .recorder
            .refused
            .filter(|(_, at, _)| now - at < 2.6);
        let subtitle = match (self.panel.recorder.row, refusal) {
            (Some(_), Some((_, _, Refusal::NeedsModifier))) => tr(
                "Sumale Ctrl o Alt, o usá una tecla F",
                "Add Ctrl or Alt, or use an F key",
            ),
            (Some(_), Some((_, _, Refusal::Reserved))) => tr(
                "Esa combinación ya la usa el sistema",
                "That one is reserved by the system",
            ),
            (Some(_), None) => tr(
                "Presioná las teclas  ·  Supr quita  ·  Esc cancela",
                "Press the keys  ·  Del removes  ·  Esc cancels",
            ),
            (None, _) => tr(
                "Tocá una acción para cambiarla",
                "Pick an action to change it",
            ),
        };
        let color = match (self.panel.recorder.row, refusal) {
            (Some(_), Some(_)) => amber(),
            (Some(_), None) => tertiary(),
            _ => muted(),
        };
        self.sheet_header(ui, body, tr("Atajos", "Shortcuts"), subtitle, color);
        // The keys of a hidden page would do nothing.
        let gpu = self.gpu_visible();
        let rows = (0..COUNT)
            .filter(|&i| gpu || ACTIONS[i].0 != Action::Open(Page::Gpu))
            .map(Some)
            .chain([None]);
        let cells = rows.clone().count();
        // Two even columns. An odd cell, always the restore button, gets a line of its own.
        let column = cells / 2;
        let step = ((body.height() - 100.) / cells.div_ceil(2) as f32).min(55.);
        for (i, action) in rows.enumerate() {
            let (line, x) = if i < column * 2 {
                (i % column, i / column)
            } else {
                (column, 0)
            };
            let row = Rect::from_min_size(
                body.min + vec2(0., 88. + line as f32 * step),
                vec2(body.width(), step - 7.),
            );
            let r = if i < column * 2 { slot(row, x, 2) } else { row };
            match action {
                Some(action) => self.shortcut_row(ui, r, action, now),
                None => self.restore_shortcuts(ui, r),
            }
        }
    }

    fn restore_shortcuts(&mut self, ui: &Ui, r: Rect) {
        let title = tr("Volver a los iniciales", "Restore defaults");
        let mut initial = Shortcuts::default();
        initial.arrange(self.gpu_visible());
        let changed = self.prefs.shortcuts != initial;
        let c = if changed { amber() } else { muted() };
        let (resp, h) = control(ui, r, title, None, c);
        if resp.clicked() && changed {
            self.cue = Some(Cue::Clear);
            self.prefs.shortcuts = initial;
            self.panel.recorder = Recorder::default();
        }
        let h = if changed { h } else { 0. };
        let p = ui.painter();
        p.rect_filled(r, 17., with_alpha(c, (12. + 22. * h) as u8));
        let at = r.left_center() + vec2(26., 0.);
        glyphs::paint(
            p,
            Glyph::Undo,
            c,
            at,
            22.,
            if current().reduce { 0. } else { h },
        );
        label(p, r.left_center() + vec2(50., 0.), title, 14., c);
    }

    fn shortcut_row(&mut self, ui: &Ui, r: Rect, i: usize, now: f64) {
        let (action, _) = ACTIONS[i];
        let (name, icon, c) = describe(action);
        let recording = self.panel.recorder.row == Some(i);
        let reduce = current().reduce;
        let (resp, h) = control(ui, r, name, Some(recording), c);
        if resp.clicked() {
            self.panel.recorder.row = (!recording).then_some(i);
            self.panel.recorder.refused = None;
            // Enter and Space belong to the recording, not to the focused row.
            resp.surrender_focus();
        }
        let age = |at: f64, length: f64| {
            let t = ((now - at) / length) as f32;
            (t < 1. && !reduce).then(|| {
                ui.ctx().request_repaint();
                t
            })
        };
        let shake = self
            .panel
            .recorder
            .refused
            .filter(|(row, ..)| *row == i && recording)
            .and_then(|(_, at, _)| age(at, 0.4))
            .map_or(0., |t| (t * PI * 6.).sin() * 7. * (1. - t));
        let flash = self
            .panel
            .recorder
            .changed
            .filter(|(rows, _)| rows.contains(&i))
            .and_then(|(_, at)| age(at, 0.7));
        let active = if reduce {
            u8::from(recording) as f32
        } else {
            ui.ctx().animate_bool_with_time(
                resp.id.with(egui::IdSalt::new("recording")),
                recording,
                0.2,
            )
        };
        let r = r.translate(vec2(shake, 0.));
        let p = ui.painter();
        p.rect_filled(
            r,
            17.,
            with_alpha(secondary(), 11).lerp_to_gamma(with_alpha(c, 40), h.max(active)),
        );
        if active > 0. {
            outline(p, r, 17., with_alpha(c, (200. * active) as u8));
        }
        if let Some(t) = flash {
            // The new keys arrive with a wave that crosses the row.
            p.add(shapes::liquid_fill(
                r,
                17.,
                (t * 1.7).min(1.),
                t * 9.,
                false,
                with_alpha(c, (90. * (1. - t)) as u8),
            ));
        }
        let at = r.left_center() + vec2(26., 0.);
        let turn = if reduce { 0. } else { h };
        shapes::cookie(
            p,
            at,
            15. + 1.5 * h,
            8,
            turn * PI / 4.,
            with_alpha(c, (32. + 26. * h) as u8),
            with_alpha(c, 70),
        );
        match icon {
            Ok(icon) => paint_icon_on(
                p,
                icon,
                c,
                Rect::from_center_size(at, Vec2::splat(17. + 1.5 * h)),
            ),
            Err(glyph) => glyphs::paint(p, glyph, c, at, 17. + 1.5 * h, turn),
        }

        let edge = r.right() - 12.;
        let left = if recording {
            // Modifiers light up while they are held. The dots wait for the last key.
            let held = modifier_caps(ui.input(|input| input.modifiers));
            let dots = edge - 34.;
            let beat = if reduce {
                0.
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
                now as f32 * 5.
            };
            for k in 0..3 {
                let lift = (beat - k as f32 * 0.8).sin().max(0.);
                p.circle_filled(
                    pos2(dots + 6. + k as f32 * 11., r.center().y - 3.5 * lift),
                    3. + lift,
                    c,
                );
            }
            keycaps(p, dots - 6., r.center().y, &held, c, 0., true)
        } else if let Some(combo) = self.prefs.shortcuts.0[i] {
            keycaps(p, edge, r.center().y, &caps(combo), c, turn, false)
        } else {
            let slot = Rect::from_min_max(
                pos2(edge - 34., r.top() + 12.),
                pos2(edge, r.bottom() - 12.),
            );
            p.rect_stroke(
                slot,
                8.,
                egui::Stroke::new(1.2, with_alpha(secondary(), 70)),
                egui::StrokeKind::Inside,
            );
            slot.left()
        };
        shapes::fit(
            p,
            r.left_center() + vec2(50., 0.),
            name,
            14.,
            secondary(),
            left - r.left() - 58.,
        );
    }
}

/// Right-aligned keycaps. Hovering presses them in order. Returns the left edge.
fn keycaps(
    p: &Painter,
    right: f32,
    y: f32,
    names: &[&str],
    c: Color32,
    hover: f32,
    lit: bool,
) -> f32 {
    let mut x = right;
    for (i, name) in names.iter().enumerate().rev() {
        let (face, ink) = if lit {
            (c, primary())
        } else {
            (primary().lerp_to_gamma(secondary(), 0.17), secondary())
        };
        let galley = p.layout_no_wrap((*name).to_owned(), FontId::proportional(12.5), ink);
        let width = (galley.size().x + 15.).max(27.);
        let press = if lit {
            1.
        } else {
            ((hover * 1.7 - i as f32 * 0.35).clamp(0., 1.) * PI).sin()
        };
        let base = Rect::from_min_max(pos2(x - width, y - 12.), pos2(x, y + 14.));
        p.rect_filled(base, 8., primary().lerp_to_gamma(c, 0.42));
        let top = base
            .with_max_y(base.bottom() - 3.)
            .translate(vec2(0., 2.6 * press));
        p.rect_filled(top, 8., face.lerp_to_gamma(c, 0.3 * press));
        p.galley(top.center() - galley.size() / 2., galley, ink);
        x -= width + 5.;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_is_not_named_after_one_page() {
        assert_eq!(describe(Action::Search).0, "Search");
    }
}

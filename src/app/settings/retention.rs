//! How long measurements are kept, as a timeline that crumbles where data would be deleted.
use super::{
    controls::{animate, center, control, label, outline},
    current,
};
use crate::app::{
    App, Cue,
    activity::{keep_arrows, span_glyph},
    amber, database,
    history::{DAY, RETENTION},
    muted, primary, secondary, teal, tr, with_alpha,
};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, Ui, Vec2, pos2, vec2};

const BARS: usize = 54;

/// A shorter period waits here until the deletion is confirmed.
#[derive(Default)]
pub(super) struct Retention {
    pending: Option<(usize, usize)>,
    /// Stored measurements and bytes, read when the card appears.
    storage: Option<(usize, u64)>,
}

fn name(i: usize) -> &'static str {
    match i {
        0 => tr("Siempre", "Forever"),
        1 => tr("1 año", "1 year"),
        2 => tr("3 meses", "3 months"),
        3 => tr("1 mes", "1 month"),
        4 => tr("1 semana", "1 week"),
        _ => tr("1 día", "1 day"),
    }
}

impl App {
    /// Keeping more is immediate. Keeping less waits for a confirmation if it deletes something.
    fn choose_retention(&mut self, i: usize) {
        let doomed = database::older(&self.db, RETENTION[i]);
        if i <= self.prefs.retention || doomed == 0 {
            self.prefs.retention = i;
            self.panel.retention.pending = None;
        } else {
            if self.panel.retention.pending.is_none() {
                self.cue = Some(Cue::Arm);
            }
            self.panel.retention.pending = Some((i, doomed));
        }
    }

    fn confirm_retention(&mut self) {
        let Some((i, _)) = self.panel.retention.pending.take() else {
            return;
        };
        match database::prune(&self.db, RETENTION[i]) {
            Ok(_) => self.prefs.retention = i,
            Err(e) => self.error = Some(e.to_string()),
        }
        self.activity.history.invalidate();
        self.panel.retention.storage = None;
        self.cue = Some(Cue::Clear);
    }

    pub(super) fn retention_card(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 18., with_alpha(teal(), 14));
        let (count, bytes) = *self
            .panel
            .retention
            .storage
            .get_or_insert_with(|| database::storage(&self.db));
        label(
            &p,
            r.min + vec2(18., 22.),
            tr("Historial guardado", "Saved history"),
            15.,
            secondary(),
        );
        label(
            &p,
            r.min + vec2(18., 41.),
            trf!(
                "{count} mediciones  ·  {}",
                "{count} measurements  ·  {}",
                crate::app::bytes(bytes)
            ),
            12.,
            muted(),
        );

        let stops = RETENTION.len();
        let field = Rect::from_min_max(
            pos2(r.left() + 18., r.top() + 56.),
            pos2(r.right() - 18., r.bottom() - 50.),
        );
        let track = field.with_max_y(r.bottom() - 8.);
        let title = tr("Tiempo que se guarda", "Time to keep");
        let resp = ui
            .interact(
                track.expand2(vec2(8., 0.)),
                ui.scope_id().with(egui::IdSalt::new("retention")),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        let shown = self
            .panel
            .retention
            .pending
            .map_or(self.prefs.retention, |(i, _)| i);
        let width = field.width() / stops as f32;
        let mut choice = None;
        let mut held = None;
        if let Some(at) = resp.interact_pointer_pos() {
            let at = ((at.x - field.left()) / width).clamp(0., stops as f32 - 0.01);
            if resp.dragged() {
                // The handle stays under the pointer. Nothing is decided until it is released.
                held = Some(at.min(stops as f32 - 1.));
            }
            if resp.drag_stopped() {
                choice = Some((at.round() as usize).min(stops - 1));
            } else if resp.clicked() {
                choice = Some(at as usize);
            }
            resp.request_focus();
        }
        if resp.has_focus() {
            outline(&p, r, 18., teal());
            keep_arrows(ui, &resp);
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                    choice = Some(shown.saturating_sub(1));
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                    choice = Some((shown + 1).min(stops - 1));
                }
            });
        }
        if let Some(i) = choice.filter(|i| *i != shown || held.is_some()) {
            self.choose_retention(i);
        }
        let shown = self
            .panel
            .retention
            .pending
            .map_or(self.prefs.retention, |(i, _)| i);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Slider,
                true,
                format!("{title}: {}", name(shown)),
            )
        });
        let still = held.is_some() || current().reduce;
        let edge = ui.ctx().animate_value_with_time(
            resp.id,
            held.unwrap_or(shown as f32),
            if still { 0. } else { 0.3 },
        );
        let pending = self.panel.retention.pending;
        let doomed = if pending.is_some() { amber() } else { muted() };
        for j in 0..BARS {
            let u = (j as f32 + 0.5) / BARS as f32;
            // 1 is kept, 0 is dust. The crumbling front spans a few bars.
            let kept = ((u * stops as f32 - edge) * 2.6 + 0.5).clamp(0., 1.);
            let kept = kept * kept * (3. - 2. * kept);
            let seed = (j as f32 * 1.7).sin() * 0.5 + (j as f32 * 0.61).sin() * 0.5;
            let tall = field.height() * (0.42 + 0.4 * seed.abs());
            let fall = (1. - kept) * (field.height() * 0.5 - 3. - (seed * 5.).abs());
            let size = vec2(4., 3. + (tall - 3.) * kept);
            let at = pos2(
                field.left() + field.width() * u - (1. - kept) * seed * 3.,
                field.bottom() - size.y / 2. - if kept > 0. { 0. } else { fall * 0.12 },
            );
            p.rect_filled(
                Rect::from_center_size(at, size),
                2.,
                with_alpha(doomed, if pending.is_some() { 210 } else { 90 })
                    .lerp_to_gamma(teal(), kept),
            );
        }
        // Where the saved choice still is, while the new one waits.
        if pending.is_some() {
            let x = field.left() + width * self.prefs.retention as f32;
            p.extend(egui::Shape::dashed_line(
                &[pos2(x, field.top()), pos2(x, field.bottom())],
                Stroke::new(1.5, with_alpha(teal(), 150)),
                4.,
                4.,
            ));
        }
        let x = field.left() + width * edge;
        let hover = animate(ui, &resp, resp.hovered() || resp.dragged());
        p.vline(
            x,
            field.top()..=field.bottom(),
            Stroke::new(2., secondary()),
        );
        p.rect_filled(
            Rect::from_center_size(
                pos2(x, field.center().y),
                vec2(8. + 3. * hover, 24. + 6. * hover),
            ),
            6.,
            secondary(),
        );
        for (i, days) in RETENTION.into_iter().enumerate() {
            let at = pos2(field.left() + width * (i as f32 + 0.5), r.bottom() - 32.);
            let kept = ((i as f32 + 1. - edge) * 2.).clamp(0., 1.);
            let color = with_alpha(muted(), 150).lerp_to_gamma(teal(), kept);
            span_glyph(&p, at, 9., color, days.map_or(0, |days| days * DAY));
            center(
                &p,
                at + vec2(0., 19.),
                name(i),
                10.5,
                if i == shown { secondary() } else { muted() },
            );
        }

        if let Some((_, count)) = pending {
            let text = trf!("Borrar {count}", "Delete {count}");
            let galley = p.layout_no_wrap(text.clone(), FontId::proportional(13.), primary());
            let button = Rect::from_min_size(
                r.right_top() + vec2(-galley.size().x - 56., 10.),
                vec2(galley.size().x + 44., 32.),
            );
            let (resp, h) = control(ui, button, &text, None, amber());
            p.rect_filled(button, 16., amber().lerp_to_gamma(secondary(), h * 0.16));
            bin(&p, button.left_center() + vec2(18., 0.), h, primary());
            p.galley(
                pos2(
                    button.left() + 32.,
                    button.center().y - galley.size().y / 2.,
                ),
                galley,
                primary(),
            );
            if resp
                .on_hover_text(tr(
                    "Se borran las mediciones más antiguas. No se puede deshacer.",
                    "Deletes the oldest measurements. This cannot be undone.",
                ))
                .clicked()
            {
                self.confirm_retention();
                ui.ctx().request_repaint();
            }
        } else {
            p.text(
                r.right_top() + vec2(-18., 27.),
                Align2::RIGHT_CENTER,
                name(held.map_or(shown, |at| at.round() as usize)),
                FontId::proportional(20.),
                teal(),
            );
        }
    }
}

/// A bin that lifts its lid.
fn bin(p: &egui::Painter, at: egui::Pos2, open: f32, c: Color32) {
    let pen = Stroke::new(1.6, c);
    p.add(egui::Shape::closed_line(
        vec![
            at + vec2(-4.5, -2.5),
            at + vec2(4.5, -2.5),
            at + vec2(3.5, 6.),
            at + vec2(-3.5, 6.),
        ],
        pen,
    ));
    let hinge = at + vec2(6., -4.5);
    let lid = Vec2::angled(std::f32::consts::PI + 0.6 * open);
    p.line_segment([hinge, hinge + lid * 12.], pen);
    let knob = hinge + lid * 6.;
    p.line_segment([knob, knob + lid.rot90() * 2.], pen);
}

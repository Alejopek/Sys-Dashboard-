//! CPU and RAM on one chart, from the last minute to the last month.
use super::{
    Color32, Cue, Icon, Pos2, Rect, Stroke, Vec2,
    charts::percent_tick,
    curve, database, egui, feedback,
    history::{self, DAY, History, Point, RANGES, gap, range_name},
    muted, panel_icon, primary, purple, reveal, secondary, settings, teal, tertiary, tip, tr,
    with_alpha,
};
use chrono::{Datelike, TimeZone, Timelike};
use rusqlite::Connection;
use std::f32::consts::{FRAC_PI_2, TAU};

const WEEK: u32 = 7 * DAY;
const MONTH: u32 = 30 * DAY;
const SEASON: u32 = 90 * DAY;
const HEIGHT: f32 = 206.;
/// Seconds of the camera move between two ranges.
const ZOOM: f64 = 0.46;
const STOP: Vec2 = Vec2::new(44., 46.);

pub(super) struct Activity {
    pub history: History,
    /// What the chart showed before the current range, and when it changed.
    before: Option<(u32, Vec<Point>, f64)>,
}

impl Activity {
    pub fn load(db: &Connection) -> Self {
        Self {
            history: History::load(db),
            before: None,
        }
    }

    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        db: &Connection,
        prefs: &mut settings::Preferences,
        sound: bool,
    ) -> rusqlite::Result<()> {
        let mut result = Ok(0);
        panel_icon(
            ui,
            tr("Actividad", "Activity"),
            Icon::Chart,
            purple(),
            |ui| {
                ui.horizontal(|ui| {
                    totals(ui, self.history.points(db, RANGES[prefs.range]));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let old = prefs.range;
                        if ribbon(ui, &mut prefs.range) {
                            let points = self.history.points(db, RANGES[old]).to_vec();
                            self.before = (!prefs.reduce)
                                .then(|| (RANGES[old], points, ui.input(|i| i.time)));
                            if sound {
                                feedback::play(Cue::Navigate);
                            }
                            result = database::save_value(db, "history_range", prefs.range as i64);
                            ui.ctx().request_repaint();
                        }
                    });
                });
                ui.add_space(8.);
                self.chart(ui, db, RANGES[prefs.range]);
            },
        );
        result.map(|_| ())
    }

    fn chart(&mut self, ui: &mut egui::Ui, db: &Connection, range: u32) {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), HEIGHT),
            egui::Sense::hover(),
        );
        if ui.is_sizing_pass() || !ui.is_rect_visible(rect) {
            return;
        }
        let now = ui.input(|i| i.time);
        let progress = self
            .before
            .as_ref()
            .map_or(1., |(.., start)| ((now - start) / ZOOM).min(1.));
        if progress < 1. {
            ui.ctx().request_repaint();
        } else {
            self.before = None;
        }
        let t = 1. - (1. - progress).powi(3);
        // The camera pulls back or moves in: equal steps feel equal on a logarithmic span.
        let from = self.before.as_ref().map_or(range, |(from, ..)| *from);
        let span = f64::from(from).powf(1. - t) * f64::from(range).powf(t);
        let end = self.history.end().unwrap_or_else(history::now);

        let p = ui.painter_at(rect);
        p.rect_filled(rect, 12., with_alpha(primary(), 108));
        let plot = Rect::from_min_max(
            rect.min + Vec2::new(47., 16.),
            rect.max - Vec2::new(18., 29.),
        );
        let x = |at: f64| plot.right() - ((end - at) / span) as f32 * plot.width();
        nights(&p, plot, end, span, &x);
        for tick in 0..=4 {
            let ratio = tick as f32 / 4.;
            let y = plot.bottom() - plot.height() * ratio;
            p.hline(
                plot.x_range(),
                y,
                Stroke::new(
                    0.8,
                    with_alpha(secondary(), if tick == 0 { 62 } else { 34 }),
                ),
            );
            p.text(
                Pos2::new(plot.left() - 8., y),
                egui::Align2::RIGHT_CENTER,
                percent_tick(100. * ratio, 100.),
                egui::FontId::proportional(10.),
                muted(),
            );
        }
        // The new labels start piled up on one side, so they only appear near the end.
        let mut labels = p.clone();
        labels.multiply_opacity(t.powi(4) as f32);
        for (at, text) in ticks(end, range) {
            let x = x(at);
            if x < plot.left() - 1. {
                continue;
            }
            labels.vline(
                x,
                plot.y_range(),
                Stroke::new(0.7, with_alpha(secondary(), 22)),
            );
            labels.text(
                Pos2::new(x, plot.bottom() + 15.),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(10.),
                muted(),
            );
        }

        let rise = reveal(ui, 0.12, 0.62);
        let points = self.history.points(db, range);
        let y = |v: f32| plot.bottom() - plot.height() * (v / 100.).clamp(0., 1.) * rise;
        let clip = p.with_clip_rect(rect.with_min_x(plot.left()).with_max_x(rect.right()));
        let layers = [
            self.before
                .as_ref()
                .map(|(range, points, _)| (*range, points.as_slice(), 1. - t as f32)),
            Some((range, points, if progress < 1. { t as f32 } else { 1. })),
        ];
        for (range, points, opacity) in layers.into_iter().flatten() {
            let mut p = clip.clone();
            p.multiply_opacity(opacity);
            for (i, color) in series().into_iter().enumerate().rev() {
                for run in points.chunk_by(|a, b| b.at - a.at <= gap(range)) {
                    let line: Vec<_> = run
                        .iter()
                        .map(|point| Pos2::new(x(point.at), y(point.mean[i])))
                        .collect();
                    if let [alone] = line[..] {
                        p.circle_filled(alone, 2., color);
                        continue;
                    }
                    // Averages hide short bursts, so a veil reaches up to each peak.
                    let mut veil = egui::Mesh::default();
                    for (k, (point, at)) in run.iter().zip(&line).enumerate() {
                        let k = k as u32 * 2;
                        veil.colored_vertex(
                            Pos2::new(at.x, y(point.peak[i])),
                            with_alpha(color, 34),
                        );
                        veil.colored_vertex(*at, with_alpha(color, 34));
                        if k > 0 {
                            veil.add_triangle(k - 2, k - 1, k);
                            veil.add_triangle(k, k - 1, k + 1);
                        }
                    }
                    p.add(veil);
                    curve(&p, &line, plot.bottom(), color);
                }
                if let Some(last) = points.last() {
                    tip(&p, Pos2::new(x(last.at), y(last.mean[i])), color);
                }
            }
        }

        let Some(pointer) = response.hover_pos().filter(|at| plot.contains(*at)) else {
            return;
        };
        let distance = |point: &Point| (x(point.at) - pointer.x).abs();
        let Some(point) = points
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            // Nothing was measured here.
            .filter(|point| distance(point) < 12.)
        else {
            return;
        };
        let at = x(point.at);
        p.vline(
            at,
            plot.y_range(),
            Stroke::new(1., with_alpha(secondary(), 145)),
        );
        for (i, color) in series().into_iter().enumerate() {
            let at = Pos2::new(at, y(point.mean[i]));
            p.circle_filled(at, 5., color);
            p.circle_stroke(at, 7., Stroke::new(1., secondary()));
        }
        response.on_hover_ui_at_pointer(|ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.strong(moment(point.at, end, range));
                for (i, color) in series().into_iter().enumerate() {
                    let mut text = format!("{}: {:.1}%", NAMES[i], point.mean[i]);
                    if point.peak[i] - point.mean[i] >= 1. {
                        text += &trf!("  ·  pico {:.0}%", "  ·  peak {:.0}%", point.peak[i]);
                    }
                    ui.colored_label(color, text);
                }
            });
        });
    }
}

const NAMES: [&str; 2] = ["CPU", "RAM"];
fn series() -> [Color32; 2] {
    [teal(), super::blue()]
}

/// The average and the peak of what is on screen. The dots double as the legend.
fn totals(ui: &mut egui::Ui, points: &[Point]) {
    for (i, color) in series().into_iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(116., STOP.y), egui::Sense::hover());
        let count = points.len().max(1) as f32;
        let mean = points.iter().map(|p| p.mean[i]).sum::<f32>() / count;
        let peak = points.iter().map(|p| p.peak[i]).fold(0., f32::max);
        let p = ui.painter();
        p.circle_filled(rect.left_top() + Vec2::new(5., 14.), 4., color);
        p.text(
            rect.left_top() + Vec2::new(17., 14.),
            egui::Align2::LEFT_CENTER,
            format!("{mean:.1}%"),
            egui::FontId::proportional(20.),
            secondary(),
        );
        p.text(
            rect.left_top() + Vec2::new(17., 34.),
            egui::Align2::LEFT_CENTER,
            trf!("{}  ·  pico {peak:.0}%", "{}  ·  peak {peak:.0}%", NAMES[i]),
            egui::FontId::proportional(11.),
            muted(),
        );
    }
}

/// Darker bands from dusk to dawn, so days can be read without the labels.
fn nights(p: &egui::Painter, plot: Rect, end: f64, span: f64, x: &impl Fn(f64) -> f32) {
    // Hidden while the span is only hours long and faint once there are too many.
    let strength = ((span / f64::from(DAY) - 0.1) / 0.6).clamp(0., 1.)
        * ((14. - span / f64::from(DAY)) / 5.).clamp(0., 1.);
    if strength <= 0. {
        return;
    }
    let color = with_alpha(tertiary(), (20. * strength) as u8);
    let mut midnight = midnight(end) + f64::from(DAY);
    while midnight + 7. * 3600. > end - span {
        let band = Rect::from_x_y_ranges(
            x(midnight - 4. * 3600.)..=x(midnight + 7. * 3600.),
            plot.y_range(),
        )
        .intersect(plot);
        if band.width() > 0. {
            p.rect_filled(band, 6., color);
        }
        midnight -= f64::from(DAY);
    }
}

fn local(at: f64) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::Local.timestamp_opt(at as i64, 0).single()
}

fn midnight(at: f64) -> f64 {
    local(at).map_or(at, |time| {
        at.floor() - f64::from(time.num_seconds_from_midnight())
    })
}

fn hour(time: &chrono::DateTime<chrono::Local>) -> String {
    let format = if settings::current().twelve {
        "%I:%M %p"
    } else {
        "%H:%M"
    };
    time.format(format).to_string()
}

fn weekday(time: &chrono::DateTime<chrono::Local>) -> &'static str {
    match time.weekday().num_days_from_monday() {
        0 => tr("Lun", "Mon"),
        1 => tr("Mar", "Tue"),
        2 => tr("Mié", "Wed"),
        3 => tr("Jue", "Thu"),
        4 => tr("Vie", "Fri"),
        5 => tr("Sáb", "Sat"),
        _ => tr("Dom", "Sun"),
    }
}

fn day(time: &chrono::DateTime<chrono::Local>) -> String {
    if settings::current().english {
        format!("{}/{}", time.month(), time.day())
    } else {
        format!("{}/{}", time.day(), time.month())
    }
}

/// Distances from now for short ranges, clock and calendar positions for long ones.
fn ticks(end: f64, range: u32) -> Vec<(f64, String)> {
    if range < DAY {
        return (0..=4)
            .map(|i| {
                let ago = range / 4 * i;
                let text = match ago {
                    0 if settings::paused() => tr("Pausa", "Paused").into(),
                    0 => tr("Ahora", "Now").into(),
                    _ if range < 120 => format!("−{ago} s"),
                    _ if ago.is_multiple_of(60) => format!("−{} min", ago / 60),
                    _ => format!("−{}:{:02} min", ago / 60, ago % 60),
                };
                (end - f64::from(ago), text)
            })
            .collect();
    }
    let step = match range {
        DAY => 4 * 3600,
        WEEK => DAY,
        _ => 5 * DAY,
    };
    let first = midnight(end) + f64::from(DAY);
    (0..)
        .map(|i| first - f64::from(step) * f64::from(i))
        .take_while(|at| *at > end - f64::from(range))
        .filter(|at| *at <= end)
        .filter_map(|at| {
            // Noon belongs to the same day even when the clocks change.
            let time = local(if range > DAY { at + 43_200. } else { at })?;
            let text = match range {
                DAY => hour(&time),
                WEEK => weekday(&time).into(),
                _ => day(&time),
            };
            Some((at, text))
        })
        .collect()
}

fn moment(at: f64, end: f64, range: u32) -> String {
    let ago = (end - at).round() as u64;
    match local(at) {
        Some(time) if range > DAY => {
            format!("{} {}  ·  {}", weekday(&time), day(&time), hour(&time))
        }
        Some(time) if range >= 3600 => hour(&time),
        _ if ago == 0 => tr("Ahora", "Now").into(),
        _ if ago < 60 => trf!("Hace {ago} s", "{ago} s ago"),
        _ => trf!("Hace {}:{:02} min", "{}:{:02} min ago", ago / 60, ago % 60),
    }
}

/// Arrows change the focused slider instead of moving the focus away.
pub(super) fn keep_arrows(ui: &egui::Ui, resp: &egui::Response) {
    let filter = egui::EventFilter {
        horizontal_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, filter));
}

/// Seven spans of time as a track. The pill can be clicked, dragged or moved with the arrows.
fn ribbon(ui: &mut egui::Ui, range: &mut usize) -> bool {
    let count = RANGES.len();
    let size = Vec2::new(STOP.x * count as f32, STOP.y);
    let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
        return false;
    }
    let old = *range;
    let place = |at: Pos2| ((at.x - r.left()) / STOP.x).clamp(0., count as f32 - 0.01);
    let reduce = settings::current().reduce;
    // The pill stays under the pointer and settles on the nearest stop when released.
    let held = resp
        .interact_pointer_pos()
        .map(place)
        .inspect(|at| *range = *at as usize)
        .filter(|_| resp.dragged() && !reduce);
    if resp.has_focus() {
        keep_arrows(ui, &resp);
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                *range = range.saturating_sub(1);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                *range = (*range + 1).min(count - 1);
            }
        });
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, range_name(*range)));
    let target = held.map_or(*range as f32, |at| (at - 0.5).clamp(0., count as f32 - 1.));
    let at = ui.ctx().animate_value_with_time(
        resp.id,
        target,
        if held.is_some() || reduce { 0. } else { 0.24 },
    );
    let p = ui.painter();
    p.rect_filled(r, 16., with_alpha(secondary(), 14));
    if resp.has_focus() {
        p.rect_stroke(
            r.expand(2.),
            18.,
            Stroke::new(1.5, purple()),
            egui::StrokeKind::Outside,
        );
    }
    let stretch = (target - at).abs().min(1.);
    let pill = Rect::from_center_size(
        r.left_center() + Vec2::new(STOP.x * (at + 0.5), 0.),
        STOP - Vec2::new(4. - 14. * stretch, 6. + 5. * stretch),
    );
    let pill = pill.intersect(r.shrink(2.));
    p.rect_filled(pill, 14., purple());
    let hovered = resp.hover_pos().map(|at| place(at) as usize);
    for (i, seconds) in RANGES.into_iter().enumerate() {
        let near = (1. - (at - i as f32).abs()).clamp(0., 1.);
        let lift = ui.ctx().animate_value_with_time(
            resp.id.with(egui::IdSalt::new(i)),
            if hovered == Some(i) { 1. } else { 0. },
            if reduce { 0. } else { 0.14 },
        );
        let center = r.left_center() + Vec2::new(STOP.x * (i as f32 + 0.5), 0.);
        let color = if pill.shrink(12.).x_range().contains(center.x) {
            primary()
        } else {
            secondary()
        };
        let radius = 8. + lift.max(near);
        span_glyph(
            p,
            center - Vec2::new(0., 7.5 + lift),
            radius,
            color,
            seconds,
        );
        p.text(
            center + Vec2::new(0., 12.5),
            egui::Align2::CENTER_CENTER,
            ["1 m", "3 m", "15 m", "1 h", "24 h", "7 d", "30 d"][i],
            egui::FontId::proportional(10.5),
            color,
        );
    }
    if let Some(i) = hovered.filter(|_| held.is_none()) {
        resp.on_hover_text(range_name(i));
    }
    *range != old
}

/// A span of time as a drawing: a slice of the hour, day and night, seven days, a month,
/// a season, twelve months or, for zero, forever.
pub(super) fn span_glyph(p: &egui::Painter, at: Pos2, r: f32, c: Color32, seconds: u32) {
    let pen = Stroke::new(1.4, c);
    let ring = |radius: f32, n: usize, dot: f32| {
        for i in 0..n {
            let dir = Vec2::angled(i as f32 / n as f32 * TAU - FRAC_PI_2);
            p.circle_filled(at + dir * radius, dot, c);
        }
    };
    // A slice from twelve o'clock, up to a full turn.
    let slice = |from: f32, turn: f32, radius: f32| {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(at, c);
        for i in 0..=32 {
            let dir = Vec2::angled(from + turn * TAU * i as f32 / 32. - FRAC_PI_2);
            mesh.colored_vertex(at + dir * radius, c);
            if i > 0 {
                mesh.add_triangle(0, i, i + 1);
            }
        }
        p.add(mesh);
    };
    match seconds {
        0 => {
            let loops = (0..=48)
                .map(|i| {
                    let a = i as f32 / 48. * TAU;
                    at + Vec2::new(a.sin(), a.sin() * a.cos()) * r * 1.25
                })
                .collect();
            p.add(egui::Shape::line(loops, Stroke::new(2., c)));
        }
        1..=3600 => {
            p.circle_stroke(at, r - 0.7, pen);
            // Short slices are widened to tell one minute from three.
            let turn = match seconds {
                0..=60 => 0.04,
                61..=180 => 0.13,
                _ => seconds as f32 / 3600.,
            };
            slice(0., turn, if turn < 1. { r - 0.7 } else { r - 3. });
        }
        DAY => {
            p.circle_stroke(at, r - 0.7, pen);
            slice(std::f32::consts::PI, 0.5, r - 0.7);
        }
        WEEK => {
            p.circle_filled(at, 1.9, c);
            ring(r - 1.9, 6, 1.9);
        }
        MONTH | SEASON => {
            let stacked = seconds == SEASON;
            let sheet =
                Rect::from_center_size(at, Vec2::splat(r * if stacked { 1.4 } else { 1.8 }));
            if stacked {
                for i in 1..=2 {
                    let shift = Vec2::new(2.5, -2.5) * i as f32;
                    let corner = sheet.translate(shift - Vec2::new(2.5, -2.5));
                    p.add(egui::Shape::line(
                        vec![
                            corner.left_top() + shift / i as f32,
                            corner.right_top() + shift / i as f32,
                            corner.right_bottom() + shift / i as f32,
                        ],
                        pen,
                    ));
                }
            }
            p.rect_stroke(sheet, 3., pen, egui::StrokeKind::Inside);
            for row in 0..2 {
                for col in 0..3 {
                    let cell = Vec2::new((col as f32 - 1.) * 0.27, (row as f32 - 0.3) * 0.3);
                    p.circle_filled(at + cell * sheet.width(), 1.1, c);
                }
            }
        }
        _ => ring(r - 1.4, 12, 1.4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_stay_inside_every_range() {
        let end = history::now();
        for range in RANGES {
            let ticks = ticks(end, range);
            assert!((4..=8).contains(&ticks.len()), "{range}: {}", ticks.len());
            for (at, text) in ticks {
                assert!(at <= end && at >= end - f64::from(range));
                assert!(!text.is_empty());
            }
        }
    }

    #[test]
    fn changing_the_range_zooms_and_settles() {
        let ctx = egui::Context::default();
        let db = database::open();
        let mut activity = Activity::load(&db);
        let end = history::now();
        for i in 0..900 {
            activity.history.push(end - 900. + f64::from(i), 20., 50.);
        }
        let mut prefs = settings::Preferences::default();
        let mut time = 0.;
        let mut frame =
            |activity: &mut Activity, prefs: &mut settings::Preferences, x: f32, down| {
                time += 0.1;
                let at = Pos2::new(x, 85.);
                let mut events = vec![egui::Event::PointerMoved(at)];
                if let Some(pressed) = down {
                    events.push(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        time: Some(time),
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640., 400.))),
                        events,
                        ..Default::default()
                    },
                    |ui| activity.panel(ui, &db, prefs, false).unwrap(),
                );
                out.textures_delta.clear();
                for primitive in ctx.tessellate(out.shapes, out.pixels_per_point) {
                    if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                        assert!(mesh.is_valid());
                        assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                    }
                }
            };
        // Press on the last stop, drag back to the third and release there.
        let stop = |i: f32| 640. - 17. - STOP.x * (7. - i - 0.5);
        for (x, down) in [(stop(6.), None), (stop(6.), None), (stop(6.), Some(true))] {
            frame(&mut activity, &mut prefs, x, down);
        }
        assert_eq!(prefs.range, 6);
        assert!(activity.before.is_some());
        for (x, down) in [(stop(4.), None), (stop(2.), None), (stop(2.), Some(false))] {
            frame(&mut activity, &mut prefs, x, down);
        }
        assert_eq!(prefs.range, 2);
        for _ in 0..8 {
            frame(&mut activity, &mut prefs, 20., None);
        }
        assert!(activity.before.is_none());
        assert_eq!(settings::Preferences::load(&db).range, 2);
    }
}

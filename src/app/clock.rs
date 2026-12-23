use super::{
    Duration, Pos2, Rect, Vec2, egui, muted, paint_glass_surface, secondary, settings, tertiary, tr,
};
use chrono::{Datelike, Timelike};

fn rolling_time(
    ui: &egui::Ui,
    rect: Rect,
    previous: chrono::NaiveTime,
    current: chrono::NaiveTime,
    phase: f32,
) {
    let settings::Preferences {
        twelve, seconds, ..
    } = settings::current();
    let fmt = match (twelve, seconds) {
        (true, true) => "%I:%M:%S",
        (true, false) => "%I:%M",
        (false, true) => "%H:%M:%S",
        (false, false) => "%H:%M",
    };
    if twelve {
        ui.painter().text(
            rect.right_center(),
            egui::Align2::RIGHT_CENTER,
            current.format("%p"),
            egui::FontId::proportional(12.),
            tertiary(),
        );
    }
    let rect = if twelve {
        rect.shrink2(Vec2::new(12., 0.))
            .translate(Vec2::new(-12., 0.))
    } else {
        rect
    };
    let old = previous.format(fmt).to_string();
    let new = current.format(fmt).to_string();
    if !ui.is_rect_visible(rect) {
        return;
    }
    let t = if old == new
        || settings::current().reduce
        || settings::paused()
        || !ui.input(|i| i.focused)
        || ui.ctx().memory(|m| m.top_modal_layer().is_some())
    {
        1.
    } else {
        (phase / 0.24).min(1.)
    };
    let drop = 1. - (1. - t).powi(3);
    if t < 1. {
        ui.ctx().request_repaint_after(Duration::from_millis(32));
    } else {
        // Sleep until the next visible change.
        let whole = if seconds { 0 } else { 59 - current.second() };
        ui.ctx().request_repaint_after(Duration::from_secs_f32(
            whole as f32 + (1. - phase).max(0.001),
        ));
    }
    let p = ui.painter_at(rect);
    for (i, (a, b)) in old.chars().zip(new.chars()).enumerate() {
        let x = rect.left() + (i as f32 + 0.5) * rect.width() / new.len() as f32;
        let draw = |digit: char, offset: f32| {
            p.text(
                Pos2::new(x, rect.center().y + offset * rect.height()),
                egui::Align2::CENTER_CENTER,
                digit,
                egui::FontId::monospace(if twelve { 25. } else { 30. }),
                secondary(),
            )
        };
        if a != b && t < 1. {
            draw(a, drop);
            draw(b, drop - 1.);
        } else {
            draw(b, 0.);
        }
    }
}

pub(super) fn clock_widget(ui: &mut egui::Ui) {
    let now = chrono::Local::now();
    let digits = if settings::current().seconds {
        153.
    } else {
        104.
    };
    if ui.available_width() < 320. {
        if ui.available_width() >= 158. {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(digits + 3., 42.), egui::Sense::hover());
            rolling_time(
                ui,
                rect,
                (now - chrono::TimeDelta::seconds(1)).time(),
                now.time(),
                now.nanosecond() as f32 / 1e9,
            );
        }
        return;
    }
    let month = [
        tr("ENERO", "JANUARY"),
        tr("FEBRERO", "FEBRUARY"),
        tr("MARZO", "MARCH"),
        tr("ABRIL", "APRIL"),
        tr("MAYO", "MAY"),
        tr("JUNIO", "JUNE"),
        tr("JULIO", "JULY"),
        tr("AGOSTO", "AUGUST"),
        tr("SEPTIEMBRE", "SEPTEMBER"),
        tr("OCTUBRE", "OCTOBER"),
        tr("NOVIEMBRE", "NOVEMBER"),
        tr("DICIEMBRE", "DECEMBER"),
    ][now.month0() as usize];
    let weekday = match now.weekday() {
        chrono::Weekday::Mon => tr("Lunes", "Monday"),
        chrono::Weekday::Tue => tr("Martes", "Tuesday"),
        chrono::Weekday::Wed => tr("Miércoles", "Wednesday"),
        chrono::Weekday::Thu => tr("Jueves", "Thursday"),
        chrono::Weekday::Fri => tr("Viernes", "Friday"),
        chrono::Weekday::Sat => tr("Sábado", "Saturday"),
        chrono::Weekday::Sun => tr("Domingo", "Sunday"),
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(digits + 163., 66.), egui::Sense::hover());
    paint_glass_surface(ui, rect, 18.);
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(14.))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    content.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let (clock, _) = ui.allocate_exact_size(Vec2::new(digits, 38.), egui::Sense::hover());
        let previous = now - chrono::TimeDelta::seconds(1);
        let phase = now.nanosecond() as f32 / 1e9;
        rolling_time(ui, clock, previous.time(), now.time(), phase);
        ui.add_space(8.);
        ui.separator();
        ui.add_space(12.);
        ui.allocate_ui_with_layout(
            Vec2::new(101., 38.),
            egui::Layout::top_down(egui::Align::Min).with_main_align(egui::Align::Center),
            |ui| {
                ui.add_space(2.);
                ui.label(
                    egui::RichText::new(format!("{} {month}", now.format("%d")))
                        .size(12.)
                        .strong()
                        .color(secondary()),
                );
                ui.label(egui::RichText::new(weekday).size(14.).color(muted()));
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_rolls_changed_digits_at_midnight() {
        let saved = (settings::current(), settings::paused());
        let mut prefs = saved.0;
        prefs.seconds = true;
        settings::activate(prefs, false);
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(10., 40.), Vec2::new(153., 38.));
        let prev = chrono::NaiveTime::from_hms_opt(23, 59, 59).unwrap();
        let next = chrono::NaiveTime::from_hms_opt(0, 0, 0).unwrap();
        for (phase, count) in [(0.07, 14), (0.5, 8)] {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                rolling_time(ui, rect, prev, next, phase)
            });
            output.textures_delta.clear();
            let digits: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        Some(t)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(digits.len(), count);
            if phase < 0.24 {
                assert!(digits[1].pos.y < digits[0].pos.y);
            }
        }
        // Without seconds nothing moves, or asks for a frame, until the minute changes.
        prefs.seconds = false;
        settings::activate(prefs, false);
        let ctx = egui::Context::default();
        let at = |second| chrono::NaiveTime::from_hms_opt(10, 20, second).unwrap();
        let draw = || {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                rolling_time(ui, rect, at(9), at(10), 0.07)
            });
            output.textures_delta.clear();
            output
        };
        draw();
        draw();
        let output = draw();
        assert_eq!(output.shapes.len(), 5);
        let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(delay > Duration::from_secs(45), "{delay:?}");
        settings::activate(saved.0, saved.1);
    }
}

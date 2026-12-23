use super::{
    Color32, Pos2, Rect, Stroke, Vec2, VecDeque, area, blue, egui, muted, primary, reveal,
    secondary, settings, speed, teal, tr, with_alpha,
};

pub(super) fn chart_scaled(ui: &mut egui::Ui, data: &VecDeque<f32>, color: Color32) {
    let values: Vec<_> = data.iter().copied().collect();
    let max = values.iter().copied().fold(1., f32::max) * 1.08;
    draw_chart(
        ui,
        &[(tr("Tráfico", "Traffic"), &values, color)],
        max,
        1,
        ChartUnits::Bytes,
    );
}
#[derive(Clone, Copy)]
pub(super) enum ChartUnits {
    Percent,
    Bytes,
    Memory { floor: f32 },
    Frequency,
    Temperature,
    Watts,
}

pub(super) fn chart(ui: &mut egui::Ui, data: &VecDeque<f32>, label: &str, color: Color32) {
    let values: Vec<_> = data.iter().copied().collect();

    draw_chart(ui, &[(label, &values, color)], 100., 1, ChartUnits::Percent);
}

pub(super) fn history_chart(ui: &mut egui::Ui, data: &[(f32, f32)]) {
    let cpu: Vec<_> = data.iter().map(|sample| sample.0).collect();
    let ram: Vec<_> = data.iter().map(|sample| sample.1).collect();
    draw_chart(
        ui,
        &[("CPU", &cpu, teal()), ("RAM", &ram, blue())],
        100.,
        60,
        ChartUnits::Percent,
    );
}

const PROCESS_SCALE_STEPS: &[f32] = &[
    0.2, 0.4, 0.8, 1., 2., 4., 5., 8., 10., 20., 40., 50., 60., 80., 100.,
];

fn process_history_max(cpu: &[f32], ram: &[f32]) -> f32 {
    let peak = cpu
        .iter()
        .chain(ram.iter())
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0_f32, f32::max);
    if peak > 100. {
        let padded = peak * 1.1;
        return if padded.is_finite() {
            let rounded = (padded / 20.).ceil() * 20.;
            if rounded.is_finite() { rounded } else { peak }
        } else {
            peak
        };
    }
    let target = peak * 1.15;
    PROCESS_SCALE_STEPS
        .iter()
        .copied()
        .find(|&step| step >= target)
        .unwrap_or(100.)
}

fn percent_decimals(y_max: f32) -> usize {
    let step = (y_max / 4.).abs();
    if !step.is_finite() || step == 0. || (step >= 1. && (step - step.round()).abs() < 1e-4) {
        0
    } else if step >= 0.1 - 1e-5 && (step * 10. - (step * 10.).round()).abs() < 1e-4 {
        1
    } else if step >= 0.01 - 1e-5 {
        2
    } else {
        3
    }
}

fn percent_tick(value: f32, y_max: f32) -> String {
    let value = if value.abs() < 1e-6 { 0. } else { value };
    let precision = percent_decimals(y_max);
    format!("{value:.precision$}%")
}

pub(super) fn process_history_chart(ui: &mut egui::Ui, data: &VecDeque<(f32, f32)>, height: f32) {
    let cpu: Vec<_> = data.iter().map(|sample| sample.0).collect();
    let ram: Vec<_> = data.iter().map(|sample| sample.1).collect();
    let y_max = process_history_max(&cpu, &ram);
    draw_chart_with_height(
        ui,
        &[("CPU", &cpu, teal()), ("RAM", &ram, blue())],
        y_max,
        1,
        ChartUnits::Percent,
        height,
    );
}

/// A round ceiling with headroom, so the scale changes in steps and not on every sample.
pub(super) fn ceiling(values: &[f32], step: f32) -> f32 {
    let peak = values.iter().copied().fold(0., f32::max);
    (peak * 1.1 / step).ceil().max(1.) * step
}

fn watts_tick(value: f32, y_max: f32) -> String {
    if y_max < 20. {
        format!("{value:.1} W")
    } else {
        format!("{value:.0} W")
    }
}

fn memory_tick(v: f32) -> String {
    if v < 1. {
        format!("{:.1} MB", v * 1024.)
    } else {
        format!("{v:.2} GB")
    }
}
pub(super) fn chart_height(ui: &egui::Ui) -> f32 {
    (ui.ctx().content_rect().height() - 772.).clamp(180., 340.)
}
pub(super) fn draw_chart(
    ui: &mut egui::Ui,
    series: &[(&str, &[f32], Color32)],
    y_max: f32,
    sample_interval_seconds: u64,
    units: ChartUnits,
) {
    let height = chart_height(ui);
    draw_chart_with_height(ui, series, y_max, sample_interval_seconds, units, height);
}

pub(super) fn draw_chart_with_height(
    ui: &mut egui::Ui,
    series: &[(&str, &[f32], Color32)],
    y_max: f32,
    sample_interval_seconds: u64,
    units: ChartUnits,
    height: f32,
) {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::hover(),
    );
    if ui.is_sizing_pass() || !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 12., with_alpha(primary(), 108));

    let gutter = if matches!(units, ChartUnits::Bytes) {
        82.
    } else {
        59.
    };
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + gutter, rect.top() + 24.),
        Pos2::new(rect.right() - 18., rect.bottom() - 31.),
    );
    for tick in 0..=4 {
        let ratio = tick as f32 / 4.;
        let y = plot.bottom() - plot.height() * ratio;
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(
                if tick == 0 { 1.2 } else { 0.8 },
                with_alpha(secondary(), if tick == 0 { 62 } else { 34 }),
            ),
        );
        let label = match units {
            ChartUnits::Percent => percent_tick(y_max * ratio, y_max),
            ChartUnits::Bytes => speed((y_max * ratio).max(0.) as u64),
            ChartUnits::Memory { floor } => memory_tick(floor + (y_max - floor) * ratio),
            ChartUnits::Frequency => format!("{:.0} MHz", y_max * ratio),
            ChartUnits::Temperature => settings::temperature(y_max * ratio),
            ChartUnits::Watts => watts_tick(y_max * ratio, y_max),
        };
        painter.text(
            Pos2::new(plot.left() - 8., y),
            egui::Align2::RIGHT_CENTER,
            label,
            egui::FontId::proportional(10.),
            muted(),
        );
    }
    for tick in 0..=4 {
        let ratio = tick as f32 / 4.;
        let x = plot.left() + plot.width() * ratio;
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(0.7, with_alpha(secondary(), 22)),
        );
    }

    let floor = if let ChartUnits::Memory { floor } = units {
        floor
    } else {
        0.
    };
    let sample_count = series
        .iter()
        .map(|(_, values, _)| values.len())
        .max()
        .unwrap_or(0);
    let mut plotted = Vec::new();
    let rise = reveal(ui, 0.12, 0.62);
    for (name, values, color) in series {
        if values.is_empty() {
            continue;
        }
        let points: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let t = if values.len() == 1 {
                    1.
                } else {
                    settings::time_fraction(i, values.len(), sample_interval_seconds)
                };
                Pos2::new(
                    plot.left() + plot.width() * t,
                    plot.bottom()
                        - plot.height()
                            * ((v - floor) / (y_max - floor).max(f32::EPSILON)).clamp(0., 1.)
                            * rise,
                )
            })
            .collect();
        area(&painter, &points, plot.bottom(), *color);
        plotted.push((*name, *values, *color, points));
    }

    let total_seconds = settings::span(sample_count, sample_interval_seconds);
    for (ratio, elapsed) in [(0., total_seconds), (0.5, total_seconds / 2), (1., 0)] {
        if elapsed == 0 && ratio < 1. {
            continue;
        }
        let x = plot.left() + plot.width() * ratio;
        let label = if elapsed == 0 {
            if settings::paused() {
                tr("Pausa", "Paused")
            } else {
                tr("Ahora", "Now")
            }
            .to_owned()
        } else if elapsed >= 60 {
            format!("−{} min", elapsed / 60)
        } else {
            format!("−{} s", elapsed)
        };
        painter.text(
            Pos2::new(x, plot.bottom() + 16.),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(10.),
            muted(),
        );
    }
    if plotted.len() > 1 {
        let legend_y = rect.top() + 3.;
        let mut legend_x = plot.left();
        for (name, _, color, _) in &plotted {
            painter.circle_filled(Pos2::new(legend_x + 4., legend_y + 7.), 3.5, *color);
            painter.text(
                Pos2::new(legend_x + 12., legend_y + 7.),
                egui::Align2::LEFT_CENTER,
                *name,
                egui::FontId::proportional(10.),
                muted(),
            );
            legend_x += 58.;
        }
    }

    if let Some(pointer) = response
        .hover_pos()
        .filter(|pointer| plot.contains(*pointer))
    {
        let x_ratio = ((pointer.x - plot.left()) / plot.width()).clamp(0., 1.);
        let x = plot.left() + plot.width() * x_ratio;
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1., Color32::from_white_alpha(145)),
        );
        let mut selected = Vec::new();
        for (name, values, color, points) in &plotted {
            if values.is_empty() {
                continue;
            }
            let right = points.partition_point(|p| p.x < x);
            let index = if right == points.len()
                || (right > 0 && x - points[right - 1].x < points[right].x - x)
            {
                right - 1
            } else {
                right
            };
            if let (Some(value), Some(point)) = (values.get(index), points.get(index)) {
                painter.circle_filled(*point, 5., *color);
                painter.circle_stroke(*point, 7., Stroke::new(1., secondary()));
                selected.push((*name, *value, *color));
            }
        }
        let elapsed = total_seconds.saturating_sub((x_ratio * total_seconds as f32).round() as u64);
        response.on_hover_ui_at_pointer(|ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(
                    egui::RichText::new(if elapsed == 0 {
                        if settings::paused() {
                            tr("Pausa", "Paused")
                        } else {
                            tr("Ahora", "Now")
                        }
                        .to_owned()
                    } else if elapsed >= 60 {
                        trf!("Hace {} min", "{} min ago", elapsed / 60)
                    } else {
                        trf!("Hace {elapsed} s", "{elapsed} s ago")
                    })
                    .strong(),
                );
                for (name, value, color) in selected {
                    let label = match units {
                        ChartUnits::Percent => format!("{value:.2}%"),
                        ChartUnits::Bytes => speed(value.max(0.) as u64),
                        ChartUnits::Memory { .. } => memory_tick(value),
                        ChartUnits::Frequency => format!("{value:.0} MHz"),
                        ChartUnits::Temperature => settings::temperature(value),
                        ChartUnits::Watts => format!("{value:.1} W"),
                    };
                    ui.colored_label(color, format!("{name}: {label}"));
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chart_handles_startup_and_full_history() {
        let ctx = egui::Context::default();
        for n in [0, 1, 60, 120] {
            let samples = vec![42.; n];
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(315.);
                draw_chart_with_height(
                    ui,
                    &[("CPU", &samples, teal()), ("RAM", &samples, blue())],
                    100.,
                    1,
                    ChartUnits::Percent,
                    180.,
                );
            });
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
            for primitive in ctx.tessellate(out.shapes, out.pixels_per_point) {
                if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                    assert!(mesh.is_valid());
                    assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                }
            }
        }
    }

    #[test]
    fn process_history_max_adapts_to_usage_and_ignores_invalid_values() {
        assert_eq!(process_history_max(&[], &[]), 0.2);
        assert_eq!(process_history_max(&[0.], &[0.]), 0.2);
        assert_eq!(
            process_history_max(&[-5., f32::NAN, f32::INFINITY, f32::NEG_INFINITY], &[0.]),
            0.2
        );
        for (cpu, ram, expected) in [
            (0.05, 0.12, 0.2),
            (0.3, 0.1, 0.4),
            (0.6, 0.1, 0.8),
            (0.8, 0.2, 1.),
            (1.5, 0.5, 2.),
            (2.5, 1., 4.),
            (2.5, 4.1, 5.),
            (6., 1., 8.),
            (8., 1., 10.),
            (12., 5., 20.),
            (30., 10., 40.),
            (40., 5., 50.),
            (50., 10., 60.),
            (65., 20., 80.),
            (92., 40., 100.),
            (100., 10., 100.),
            (105., 10., 120.),
            (118., 12., 140.),
            (150., 20., 180.),
        ] {
            let max = process_history_max(&[cpu], &[ram]);
            assert_eq!(max, expected);
            assert!(max.is_finite() && max >= cpu && max >= ram);
        }

        let huge = process_history_max(&[f32::MAX], &[0.]);
        assert!(huge.is_finite() && huge >= f32::MAX);

        let mut previous = 0.;
        for peak in [
            0., 0.1, 0.3, 0.6, 0.8, 1.5, 3.5, 8., 18., 42., 70., 99., 125.,
        ] {
            let max = process_history_max(&[peak], &[0.]);
            assert!(max >= previous);
            previous = max;
        }
    }

    #[test]
    fn percent_tick_formats_with_adaptive_precision() {
        for (y_max, expected) in [
            (100., ["0%", "25%", "50%", "75%", "100%"]),
            (50., ["0.0%", "12.5%", "25.0%", "37.5%", "50.0%"]),
            (10., ["0.0%", "2.5%", "5.0%", "7.5%", "10.0%"]),
            (5., ["0.00%", "1.25%", "2.50%", "3.75%", "5.00%"]),
            (2., ["0.0%", "0.5%", "1.0%", "1.5%", "2.0%"]),
            (1., ["0.00%", "0.25%", "0.50%", "0.75%", "1.00%"]),
            (0.4, ["0.0%", "0.1%", "0.2%", "0.3%", "0.4%"]),
            (0.2, ["0.00%", "0.05%", "0.10%", "0.15%", "0.20%"]),
            (120., ["0%", "30%", "60%", "90%", "120%"]),
        ] {
            let labels: Vec<_> = (0..=4)
                .map(|tick| percent_tick(y_max * tick as f32 / 4., y_max))
                .collect();
            assert_eq!(labels, expected);
        }

        assert_eq!(percent_tick(-0., 100.), "0%");
        assert_eq!(percent_tick(-0., 0.2), "0.00%");
        for y_max in PROCESS_SCALE_STEPS.iter().copied().chain([0.02, 120.]) {
            let mut labels: Vec<_> = (0..=4)
                .map(|tick| percent_tick(y_max * tick as f32 / 4., y_max))
                .collect();
            labels.sort();
            labels.dedup();
            assert_eq!(labels.len(), 5, "duplicate tick labels for y_max={y_max}");
        }
    }

    #[test]
    fn process_history_chart_renders_with_adaptive_scales() {
        let ctx = egui::Context::default();
        for (data, expected_top) in [
            (VecDeque::new(), "0.20%"),
            (VecDeque::from([(0., 0.), (0., 0.)]), "0.20%"),
            (VecDeque::from([(0.04, 0.12), (0.08, 0.10)]), "0.20%"),
            (VecDeque::from([(2.5, 4.1), (1.8, 3.9)]), "5.00%"),
            (VecDeque::from([(92., 40.), (88., 38.)]), "100%"),
            (VecDeque::from([(118., 12.), (102., 11.)]), "140%"),
        ] {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(360.);
                process_history_chart(ui, &data, 180.);
            });
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
            assert!(out.shapes.iter().any(|item| {
                matches!(
                    &item.shape,
                    egui::Shape::Text(text) if text.galley.job.text == expected_top
                )
            }));
            for primitive in ctx.tessellate(out.shapes, out.pixels_per_point) {
                if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                    assert!(mesh.is_valid());
                    assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                }
            }
        }
    }
}

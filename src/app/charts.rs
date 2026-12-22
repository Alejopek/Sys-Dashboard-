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

pub(super) fn process_history_chart(ui: &mut egui::Ui, data: &VecDeque<(f32, f32)>, height: f32) {
    let cpu: Vec<_> = data.iter().map(|sample| sample.0).collect();
    let ram: Vec<_> = data.iter().map(|sample| sample.1).collect();
    draw_chart_with_height(
        ui,
        &[("CPU", &cpu, teal()), ("RAM", &ram, blue())],
        100.,
        1,
        ChartUnits::Percent,
        height,
    );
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

fn draw_chart_with_height(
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
            ChartUnits::Percent => format!("{:.0}%", y_max * ratio),
            ChartUnits::Bytes => speed((y_max * ratio).max(0.) as u64),
            ChartUnits::Memory { floor } => memory_tick(floor + (y_max - floor) * ratio),
            ChartUnits::Frequency => format!("{:.0} MHz", y_max * ratio),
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
}

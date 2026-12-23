use super::{grid, stat, tile};
use crate::app::{
    App, ChartUnits, Icon, age, blue, bytes, chart_height, draw_chart, heat, muted, panel_icon,
    purple, secondary, teal, tr, with_alpha,
};
use eframe::egui::{self, Stroke, Vec2};

fn memory_bounds(values: &[f32], capacity: f32) -> (f32, f32) {
    let peak = values.iter().copied().fold(0., f32::max);
    let low = values.iter().copied().fold(peak, f32::min);
    let pad = ((peak - low) * 0.15).max(0.0625);
    let floor = ((low - pad) * 16.).floor().max(0.) / 16.;
    let ceiling = (((peak + pad) * 16.).ceil() / 16.).min(capacity).max(peak);
    (floor, ceiling.max(floor + 0.0001))
}

impl App {
    pub(crate) fn memory_page(&mut self, ui: &mut egui::Ui) {
        let total = self.system.total_memory();
        let used = self.system.used_memory();
        let free = self.system.free_memory();
        let cache = self.sample.composition.cache;
        let swap = self.system.used_swap();
        let capacity = self.system.total_swap();
        Self::page_title(
            ui,
            tr("Memoria y discos", "Memory and disks"),
            &trf!(
                "{} de RAM  ·  {} disponibles",
                "{} RAM  ·  {} available",
                bytes(total),
                bytes(self.system.available_memory())
            ),
        );
        let card = |name, color, v: u64, cap: u64| {
            let pct = v as f32 / cap.max(1) as f32;
            stat(
                name,
                Icon::Memory,
                color,
                bytes(v),
                if cap > 0 {
                    trf!("{:.1}% de {}", "{:.1}% of {}", pct * 100., bytes(cap))
                } else {
                    tr("Desactivado", "Disabled").into()
                },
                pct,
            )
        };
        self.summary_cards(
            ui,
            [
                card(tr("RAM usada", "Used RAM"), blue(), used, total),
                card(tr("RAM libre", "Free RAM"), secondary(), free, total),
                card(tr("Caché", "Cache"), teal(), cache, total),
                card("Swap", purple(), swap, capacity),
            ],
        );
        ui.add_space(16.);
        super::composition::panel(ui, &self.sample.composition);
        ui.add_space(16.);
        ui.columns(2, |cols| {
            for (i, name, cap, color) in [
                (0, tr("Uso de RAM", "RAM usage"), total, blue()),
                (1, tr("Uso de swap", "Swap usage"), capacity, purple()),
            ] {
                panel_icon(&mut cols[i], name, Icon::Chart, color, |ui| {
                    let values: Vec<_> = self
                        .memory_history
                        .iter()
                        .map(|s| if i == 0 { s.0 } else { s.1 })
                        .collect();
                    let max = values.iter().copied().fold(0., f32::max);
                    ui.label(
                        egui::RichText::new(trf!(
                            "Pico  {}    ·    Capacidad  {}",
                            "Peak  {}    ·    Capacity  {}",
                            bytes((max * 1073741824.) as u64),
                            bytes(cap)
                        ))
                        .size(13.)
                        .color(color),
                    );
                    if max > 0. {
                        let (floor, scale) = memory_bounds(&values, cap as f32 / 1073741824.);
                        draw_chart(
                            ui,
                            &[(name, &values, color)],
                            scale,
                            1,
                            ChartUnits::Memory { floor },
                        );
                    } else {
                        let (r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), chart_height(ui)),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(r, 12., with_alpha(color, 10));
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            if cap == 0 {
                                tr("Sin espacio asignado", "No space allocated")
                            } else {
                                tr(
                                    "Sin actividad en este intervalo",
                                    "No activity in this interval",
                                )
                            },
                            egui::FontId::proportional(15.),
                            muted(),
                        );
                    }
                });
            }
        });
        ui.add_space(16.);
        let (readonly, storage): (Vec<_>, Vec<_>) =
            self.disks.iter().partition(|d| d.is_read_only());
        panel_icon(
            ui,
            tr("Discos montados", "Mounted disks"),
            Icon::Disk,
            blue(),
            |ui| {
                if storage.is_empty() {
                    ui.label(tr(
                        "No hay discos con acceso de escritura.",
                        "No writable disks found.",
                    ));
                }
                let p = ui.painter().clone();
                let elapsed = age(ui);

                grid(ui, storage.len(), 320., 158., |i, r, resp| {
                    let d = storage[i];
                    let total = d.total_space();
                    let free = d.available_space();
                    let used = total.saturating_sub(free);
                    let fraction = used as f32 / total.max(1) as f32;
                    let c = heat(fraction);
                    tile(&p, r, c, resp.hovered());
                    let center = r.left_center() + Vec2::new(65., 0.);
                    let t = ((elapsed - i.min(5) as f32 * 0.05) / 0.55).clamp(0., 1.);
                    let progress = fraction * (1. - (1. - t).powi(3));
                    for j in 0..64 {
                        let angle =
                            j as f32 * std::f32::consts::TAU / 64. - std::f32::consts::FRAC_PI_2;
                        let dir = Vec2::angled(angle);
                        p.line_segment(
                            [center + dir * 39., center + dir * 48.],
                            Stroke::new(
                                2.8,
                                if (j as f32) < progress * 64. {
                                    c
                                } else {
                                    with_alpha(secondary(), 32)
                                },
                            ),
                        );
                    }
                    p.text(
                        center - Vec2::new(0., 7.),
                        egui::Align2::CENTER_CENTER,
                        format!("{:.0}%", fraction * 100.),
                        egui::FontId::proportional(21.),
                        c,
                    );
                    p.text(
                        center + Vec2::new(0., 13.),
                        egui::Align2::CENTER_CENTER,
                        tr("usado", "used"),
                        egui::FontId::proportional(11.),
                        muted(),
                    );
                    let info = p.with_clip_rect(r.shrink(10.));
                    let label = |y, text: String, size, color| {
                        info.text(
                            r.min + Vec2::new(132., y),
                            egui::Align2::LEFT_CENTER,
                            text,
                            egui::FontId::proportional(size),
                            color,
                        )
                    };
                    label(25., d.mount_point().display().to_string(), 19., secondary());
                    label(
                        49.,
                        format!(
                            "{}  ·  {}",
                            d.name().to_string_lossy(),
                            d.file_system().to_string_lossy()
                        ),
                        12.,
                        muted(),
                    );
                    label(90., trf!("{} libres", "{} free", bytes(free)), 20., c);
                    label(
                        122.,
                        trf!(
                            "{} de {} en uso",
                            "{} of {} used",
                            bytes(used),
                            bytes(total)
                        ),
                        12.,
                        muted(),
                    );
                    resp.clone().on_hover_text(format!(
                        "{}  ·  {}  ·  {:?}",
                        d.mount_point().display(),
                        d.name().to_string_lossy(),
                        d.kind()
                    ));
                });
            },
        );
        if !readonly.is_empty() {
            ui.add_space(8.);
            ui.push_id("readonly", |ui| {
                ui.collapsing(
                    trf!(
                        "Solo lectura  ·  {} montajes",
                        "Read-only  ·  {} mounts",
                        readonly.len()
                    ),
                    |ui| {
                        for disk in &readonly {
                            ui.label(format!(
                                "{}   ·   {}   ·   {}",
                                disk.mount_point().display(),
                                disk.name().to_string_lossy(),
                                bytes(disk.total_space())
                            ));
                        }
                    },
                )
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_include_data_without_flat_scale() {
        for (values, cap) in [
            (vec![0.], 1.),
            (vec![1.2; 64], 8.),
            (vec![6.15, 6.24], 16.),
            (vec![0.2, 2.], 2.),
        ] {
            let (min, max) = memory_bounds(&values, cap);
            assert!(min >= 0. && min < max && max <= cap);
            assert!(values.iter().all(|v| (min..=max).contains(v)));
        }
    }
}

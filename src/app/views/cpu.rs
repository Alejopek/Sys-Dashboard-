use super::{grid, stat, tile};
use crate::app::{
    App, ChartUnits, Icon, age, amber, average, blue, bytes, chart, draw_chart, heat, muted,
    panel_icon, purple, secondary, settings, spring, teal, tr, with_alpha,
};
use eframe::egui::{self, Rect, Vec2};

impl App {
    pub(crate) fn cpu_page(&mut self, ui: &mut egui::Ui) {
        let cpus = self.system.cpus();
        let brand = cpus
            .first()
            .map(|c| c.brand())
            .unwrap_or(tr("Procesador", "Processor"));
        Self::page_title(
            ui,
            tr("CPU y GPU", "CPU and GPU"),
            &trf!(
                "{brand}  ·  {} lógicos  ·  {} físicos",
                "{brand}  ·  {} logical  ·  {} physical",
                cpus.len(),
                self.physical_cores
            ),
        );
        let temp = |keys: &[&str]| {
            self.components
                .iter()
                .filter(|s| keys.iter().any(|k| s.label().to_lowercase().contains(k)))
                .filter_map(|s| s.temperature())
                .reduce(f32::max)
        };
        let cpu_temp = temp(&["cpu", "package id", "tctl", "tdie", "coretemp"]);
        let gpu_temp = temp(&["gpu", "amdgpu"]);
        let gpu = self.gpu_samples.iter().find_map(|g| g.usage);
        let load = &self.load;
        let cpu = self.sample.cpu;
        let mut total = stat(
            tr("CPU total", "Total CPU"),
            Icon::Cpu,
            teal(),
            format!("{cpu:.1}%"),
            trf!(
                "Media  {:.1}%",
                "Avg  {:.1}%",
                average(&self.cpu_history_detail)
            ),
            cpu / 100.,
        );
        total.samples = self.cpu_history_detail.iter().copied().collect();
        let mut graphics = stat(
            "GPU",
            Icon::Gpu,
            purple(),
            gpu.map_or(tr("N/D", "N/A").into(), |v| format!("{v:.1}%")),
            gpu_temp.map_or(
                tr("Temperatura N/D", "Temperature N/A").into(),
                settings::temperature,
            ),
            gpu.map_or(-1., |g| g / 100.),
        );
        if gpu.is_some() {
            graphics.samples = self.gpu_history.iter().copied().collect();
        } else if let Some(mhz) = self.gpu_frequency.back() {
            graphics.value = format!("{mhz:.0} MHz");
            graphics.caption = tr("Frecuencia gráfica", "Graphics clock").into();
            graphics.samples = self.gpu_frequency.iter().copied().collect();
        }
        self.summary_cards(
            ui,
            [
                total,
                stat(
                    tr("Carga · 1 min", "Load · 1 min"),
                    Icon::Chart,
                    blue(),
                    load.as_ref()
                        .map_or(tr("N/D", "N/A").into(), |l| format!("{:.2}", l.one)),
                    load.as_ref()
                        .map_or(tr("Sin datos", "No data").into(), |l| {
                            format!("5m {:.1}  ·  15m {:.1}", l.five, l.fifteen)
                        }),
                    -1.,
                ),
                stat(
                    tr("Temperatura", "Temperature"),
                    Icon::Temperature,
                    amber(),
                    cpu_temp.map_or(tr("N/D", "N/A").into(), settings::temperature),
                    tr("Sensor de CPU", "CPU sensor").into(),
                    -1.,
                ),
                graphics,
            ],
        );
        ui.add_space(16.);
        panel_icon(
            ui,
            tr("Núcleos de CPU", "CPU cores"),
            Icon::Cpu,
            teal(),
            |ui| {
                let cpus = self.system.cpus();
                let p = ui.painter().clone();
                let elapsed = age(ui);
                let peak = cpus
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.usage().total_cmp(&b.1.usage()))
                    .map(|(i, _)| i);
                grid(ui, cpus.len(), 174., 114., |i, r, resp| {
                    let cpu = &cpus[i];
                    let usage = cpu.usage();
                    let c = heat(usage / 100.);
                    let history = &self.core_history[i];
                    let t = spring((elapsed - 0.045 * (i % 7) as f32) / 0.49);
                    let r = r.translate(Vec2::new(0., (1. - t) * 10.));
                    tile(&p, r, c, resp.hovered());
                    let pos = |x, y| r.min + Vec2::new(x, y);
                    p.text(
                        pos(13., 18.),
                        egui::Align2::LEFT_CENTER,
                        format!("CPU {i:02}"),
                        egui::FontId::proportional(13.),
                        muted(),
                    );
                    if peak == Some(i) && usage > 0. {
                        p.text(
                            pos(r.width() - 13., 18.),
                            egui::Align2::RIGHT_CENTER,
                            tr("Pico", "Peak"),
                            egui::FontId::proportional(12.),
                            c,
                        );
                    }
                    p.text(
                        pos(12., 47.),
                        egui::Align2::LEFT_CENTER,
                        format!("{usage:.0}%"),
                        egui::FontId::proportional(26.),
                        c,
                    );
                    p.text(
                        pos(r.width() - 12., 49.),
                        egui::Align2::RIGHT_CENTER,
                        if cpu.frequency() > 0 {
                            format!("{:.2} GHz", cpu.frequency() as f32 / 1000.)
                        } else {
                            tr("N/D", "N/A").into()
                        },
                        egui::FontId::proportional(12.),
                        muted(),
                    );
                    let step = (r.width() - 24.) / 32.;
                    for j in 0..32 {
                        let v = history.iter().rev().nth(j).copied().unwrap_or(0.) / 100.;
                        let h = 3. + 30. * t * v;
                        p.rect_filled(
                            Rect::from_min_size(
                                pos(12. + (31 - j) as f32 * step, 101. - h),
                                Vec2::new(step - 1.5, h),
                            ),
                            2.,
                            if j < history.len() {
                                with_alpha(heat(v), 170)
                            } else {
                                with_alpha(secondary(), 27)
                            },
                        );
                    }
                    resp.clone().on_hover_text(trf!(
                        "Últimas {} muestras  ·  Media {:.1}%  ·  Pico {:.1}%",
                        "Last {} samples  ·  Avg {:.1}%  ·  Peak {:.1}%",
                        history.len().min(32),
                        history.iter().rev().take(32).sum::<f32>()
                            / history.len().clamp(1, 32) as f32,
                        history.iter().rev().take(32).copied().fold(0., f32::max)
                    ));
                });
            },
        );
        ui.add_space(16.);
        ui.columns(2, |cols| {
            panel_icon(
                &mut cols[0],
                tr("Actividad de CPU", "CPU activity"),
                Icon::Chart,
                teal(),
                |ui| chart(ui, &self.cpu_history_detail, "CPU", teal()),
            );
            panel_icon(
                &mut cols[1],
                if gpu.is_none() && !self.gpu_frequency.is_empty() {
                    tr("Frecuencia de GPU", "GPU frequency")
                } else {
                    tr("Actividad de GPU", "GPU activity")
                },
                Icon::Gpu,
                purple(),
                |ui| {
                    if gpu.is_some() {
                        chart(ui, &self.gpu_history, "GPU", purple());
                    } else if !self.gpu_frequency.is_empty() {
                        let mhz: Vec<_> = self.gpu_frequency.iter().copied().collect();
                        let peak = mhz.iter().copied().fold(0., f32::max);
                        draw_chart(
                            ui,
                            &[("GPU", &mhz, purple())],
                            (peak / 200.).ceil().max(1.) * 200.,
                            1,
                            ChartUnits::Frequency,
                        );
                    } else {
                        ui.label(tr(
                            "El controlador no informa el uso de GPU.",
                            "GPU usage is unavailable from this driver.",
                        ));
                    }
                    for g in &self.gpu_samples {
                        let mut description = g.name.clone();
                        if let Some(usage) = g.usage {
                            description.push_str(&format!("  ·  {usage:.1}%"));
                        }
                        if let (Some(used), Some(total)) = (g.used_memory, g.total_memory) {
                            description.push_str(&format!(
                                "  ·  VRAM {} / {}",
                                bytes(used),
                                bytes(total)
                            ));
                        }
                        ui.label(egui::RichText::new(description).size(12.).color(muted()));
                    }
                },
            );
        });
    }
}

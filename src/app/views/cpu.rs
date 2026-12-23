use super::{grid, stat, system::short_cpu, tile};
use crate::app::{
    App, ChartUnits, Color32, Icon, Summary, age, amber, average, blue, ceiling, chart,
    chart_height, draw_chart,
    hardware::cpu::{Access, CpuSensors},
    heat, muted, panel_icon, secondary, settings, shapes, spring, teal, tr, with_alpha,
};
use eframe::egui::{self, Rect, Vec2};
use std::collections::VecDeque;

impl App {
    pub(crate) fn cpu_page(&mut self, ui: &mut egui::Ui) {
        let cpus = self.system.cpus();
        let brand = cpus
            .first()
            .map(|c| short_cpu(c.brand()))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| tr("Procesador", "Processor").into());
        Self::page_title(
            ui,
            "CPU",
            &trf!(
                "{brand}  ·  {} lógicos  ·  {} físicos",
                "{brand}  ·  {} logical  ·  {} physical",
                cpus.len(),
                self.physical_cores
            ),
        );
        let missing = || tr("N/D", "N/A").to_owned();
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
        let sensors = &self.cpu_sensors;
        let mut temperature = stat(
            tr("Temperatura", "Temperature"),
            Icon::Temperature,
            sensors
                .temperature
                .map_or(amber(), |t| heat(shapes::warmth(t))),
            sensors
                .temperature
                .map_or_else(missing, settings::temperature),
            match self.temperature_history.iter().copied().reduce(f32::max) {
                Some(peak) => trf!("Pico  {}", "Peak  {}", settings::temperature(peak)),
                None => tr("Sin sensor", "No sensor").into(),
            },
            sensors.temperature.map_or(-1., shapes::warmth),
        );
        temperature.samples = self.temperature_history.iter().copied().collect();
        let power = power_card(sensors, sensors.watts, &self.watts_history);
        let cores = self.system.cpus().len().max(1) as f32;
        let clicked = self.summary_cards(
            ui,
            [
                total,
                temperature,
                power,
                stat(
                    tr("Carga · 1 min", "Load · 1 min"),
                    Icon::Chart,
                    blue(),
                    load.as_ref()
                        .map_or_else(missing, |l| format!("{:.2}", l.one)),
                    load.as_ref()
                        .map_or(tr("Sin datos", "No data").into(), |l| {
                            format!("5m {:.1}  ·  15m {:.1}", l.five, l.fifteen)
                        }),
                    load.as_ref()
                        .map_or(-1., |l| (l.one as f32 / cores).min(1.)),
                ),
            ],
        );
        if clicked.is_some() {
            self.cpu_sensors.unlock(ui.ctx().clone());
        }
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
                let ctx = ui.ctx().clone();
                grid(ui, cpus.len(), 174., 114., |i, r, resp| {
                    let cpu = &cpus[i];
                    let usage = cpu.usage();
                    let c = heat(usage / 100.);
                    let history = &self.core_history[i];
                    let t = spring((elapsed - 0.045 * (i % 7) as f32) / 0.49);
                    let r = r.translate(Vec2::new(0., (1. - t) * 10.));
                    let hover = shapes::hover_on(&ctx, resp);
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
                        // The busiest core wears a small sun next to its name.
                        shapes::cookie(
                            &p,
                            pos(66., 18.),
                            5.5 + hover,
                            8,
                            elapsed.min(1.) * 2.,
                            c,
                            c,
                        );
                    }
                    let temperature = self.cpu_sensors.core_temperatures.get(i).copied().flatten();
                    // Leave a column for the thermometer when the core has a sensor.
                    let edge = r.width() - if temperature.is_some() { 32. } else { 12. };
                    if let Some(celsius) = temperature {
                        shapes::thermometer(
                            &p,
                            Rect::from_min_max(
                                pos(r.width() - 23., 12. - hover * 2.),
                                pos(r.width() - 12., 60.),
                            ),
                            celsius,
                            t.min(1.),
                        );
                        p.text(
                            pos(edge, 18.),
                            egui::Align2::RIGHT_CENTER,
                            settings::degrees(celsius),
                            egui::FontId::proportional(14.),
                            secondary(),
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
                        pos(edge, 49.),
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
            let ui = &mut cols[1];
            if self.watts_history.is_empty() {
                panel_icon(
                    ui,
                    tr("Temperatura de CPU", "CPU temperature"),
                    Icon::Temperature,
                    amber(),
                    |ui| {
                        series(
                            ui,
                            &self.temperature_history,
                            tr("Temperatura", "Temperature"),
                            amber(),
                            100.,
                            ChartUnits::Temperature,
                        )
                    },
                );
            } else {
                panel_icon(
                    ui,
                    tr("Consumo de CPU", "CPU power"),
                    Icon::Bolt,
                    amber(),
                    |ui| {
                        series(
                            ui,
                            &self.watts_history,
                            tr("Consumo", "Power"),
                            amber(),
                            5.,
                            ChartUnits::Watts,
                        )
                    },
                );
            }
        });
        if !self.gpu_visible() && !self.gpus.cards.is_empty() {
            ui.add_space(16.);
            self.reveal_gpu(ui);
        }
    }
}

/// Watts from RAPL, or the way to unlock them.
pub(super) fn power_card(
    sensors: &CpuSensors,
    watts: Option<f32>,
    history: &VecDeque<f32>,
) -> Summary {
    let (value, caption) = match (sensors.access, watts) {
        (Access::Waiting, _) => (
            tr("Autorizando…", "Authorizing…").to_owned(),
            tr("Confirmá en el diálogo", "Confirm in the dialog").to_owned(),
        ),
        (Access::Locked, None) if sensors.denied => (
            tr("Sin permiso", "Denied").to_owned(),
            tr("Tocá para reintentar", "Click to retry").to_owned(),
        ),
        (Access::Locked, None) => (
            tr("Activar", "Enable").to_owned(),
            tr("Pide tu contraseña", "Asks for your password").to_owned(),
        ),
        (_, Some(watts)) => (
            format!("{watts:.1} W"),
            trf!("Media  {:.1} W", "Avg  {:.1} W", average(history)),
        ),
        (Access::Ready, None) => ("…".to_owned(), tr("Midiendo", "Measuring").to_owned()),
        (Access::Missing, None) => (
            tr("N/D", "N/A").to_owned(),
            tr("Sin sensor", "No sensor").to_owned(),
        ),
    };
    let mut card = stat(
        tr("Consumo", "Power"),
        Icon::Bolt,
        amber(),
        value,
        caption,
        -1.,
    );
    card.samples = history.iter().copied().collect();
    card.locked = sensors.access == Access::Locked && watts.is_none();
    card
}

pub(super) fn series(
    ui: &mut egui::Ui,
    history: &VecDeque<f32>,
    name: &str,
    color: Color32,
    step: f32,
    units: ChartUnits,
) {
    if history.is_empty() {
        shapes::placeholder(
            ui,
            chart_height(ui),
            Icon::Chart,
            tr(
                "Este equipo no informa el dato",
                "Not reported by this device",
            ),
        );
        return;
    }
    let values: Vec<_> = history.iter().copied().collect();
    draw_chart(
        ui,
        &[(name, &values, color)],
        ceiling(&values, step),
        1,
        units,
    );
}

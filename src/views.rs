use super::*;

pub fn gpu_clock() -> Option<f32> {
    std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .find_map(|e| {
            let name = e.file_name();
            let card = name.to_str()?.strip_prefix("card")?;
            card.parse::<u32>().ok()?;
            ["gt/gt0/rps_cur_freq_mhz", "gt_cur_freq_mhz"]
                .iter()
                .find_map(|file| {
                    std::fs::read_to_string(e.path().join(file))
                        .ok()?
                        .trim()
                        .parse()
                        .ok()
                })
        })
}

fn memory_bounds(values: &[f32], capacity: f32) -> (f32, f32) {
    let peak = values.iter().copied().fold(0., f32::max);
    let low = values.iter().copied().fold(peak, f32::min);
    let pad = ((peak - low) * 0.15).max(0.0625);
    let floor = ((low - pad) * 16.).floor().max(0.) / 16.;
    let ceiling = (((peak + pad) * 16.).ceil() / 16.).min(capacity).max(peak);
    (floor, ceiling.max(floor + 0.0001))
}

fn stat(
    title: &'static str,
    icon: Icon,
    color: Color32,
    value: String,
    caption: String,
    level: f32,
) -> Summary {
    Summary {
        title,
        icon,
        color,
        value,
        caption,
        level,
        samples: vec![],
        page: None,
    }
}

fn grid(
    ui: &mut egui::Ui,
    n: usize,
    min_width: f32,
    height: f32,
    mut paint: impl FnMut(usize, Rect, &egui::Response),
) {
    if n == 0 {
        return;
    }
    let w = ui.available_width();
    let max = ((w + 10.) / (min_width + 10.)).floor().max(1.) as usize;
    let columns = n.div_ceil(n.div_ceil(max));
    let width = (w + 10.) / columns as f32 - 10.;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(w, n.div_ceil(columns) as f32 * (height + 10.) - 10.),
        egui::Sense::hover(),
    );
    if ui.is_sizing_pass() {
        return;
    }
    for i in 0..n {
        let pos = rect.min
            + Vec2::new(
                (i % columns) as f32 * (width + 10.),
                (i / columns) as f32 * (height + 10.),
            );
        let r = Rect::from_min_size(pos, Vec2::new(width, height));
        let resp = ui.interact(
            r,
            ui.scope_id().with(egui::IdSalt::new(i)),
            egui::Sense::hover(),
        );
        paint(i, r, &resp);
    }
}

fn tile(p: &egui::Painter, r: Rect, c: Color32, hover: bool) {
    p.rect_filled(r, 15., with_alpha(c, if hover { 31 } else { 12 }));
    p.rect_stroke(
        r,
        15.,
        Stroke::new(1., with_alpha(c, if hover { 115 } else { 42 })),
        egui::StrokeKind::Inside,
    );
}

impl App {
    pub fn cpu_page(&mut self, ui: &mut egui::Ui) {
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

    pub fn memory_page(&mut self, ui: &mut egui::Ui) {
        let total = self.system.total_memory();
        let used = self.system.used_memory();
        let free = self.system.free_memory();
        let cache = meminfo_value("Cached").unwrap_or(0);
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
                card(tr("RAM libre", "Free RAM"), teal(), free, total),
                card(tr("Caché", "Cache"), amber(), cache, total),
                card("Swap", purple(), swap, capacity),
            ],
        );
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

    pub fn network_page(&mut self, ui: &mut egui::Ui) {
        Self::page_title(
            ui,
            tr("Red", "Network"),
            tr(
                "Tráfico en tiempo real y calidad de conexión",
                "Live traffic and connection quality",
            ),
        );
        let rate = |title, icon, color, value, h: &VecDeque<f32>| {
            let mut s = stat(
                title,
                icon,
                color,
                speed(value),
                trf!("Media  {}", "Avg  {}", speed(average(h) as u64)),
                -1.,
            );
            s.samples = h.iter().copied().collect();
            s
        };
        let delay = |title, color, v: Option<f32>, caption: &str, h: &VecDeque<f32>| {
            let mut s = stat(
                title,
                Icon::Network,
                color,
                v.map_or(tr("N/D", "N/A").into(), |v| format!("{v:.1} ms")),
                caption.into(),
                -1.,
            );
            s.samples = h.iter().copied().collect();
            s
        };
        self.summary_cards(
            ui,
            [
                rate(
                    tr("Descarga", "Download"),
                    Icon::Download,
                    teal(),
                    self.sample.down,
                    &self.download_history,
                ),
                rate(
                    tr("Subida", "Upload"),
                    Icon::Upload,
                    blue(),
                    self.sample.up,
                    &self.upload_history,
                ),
                delay(
                    "Ping",
                    purple(),
                    self.ping_ms,
                    tr("Hacia 1.1.1.1", "To 1.1.1.1"),
                    &self.latency_history,
                ),
                delay(
                    "Jitter",
                    amber(),
                    self.jitter_ms,
                    tr("Variación del ping", "Ping variation"),
                    &self.jitter_history,
                ),
            ],
        );
        ui.add_space(16.);
        let (down, up) = self.networks.iter().fold((0, 0), |(d, u), (_, n)| {
            (d + n.total_received(), u + n.total_transmitted())
        });
        ui.columns(2, |cols| {
            for (i, title, icon, c, h, total) in [
                (
                    0,
                    tr("Descarga", "Download"),
                    Icon::Download,
                    teal(),
                    &self.download_history,
                    down,
                ),
                (
                    1,
                    tr("Subida", "Upload"),
                    Icon::Upload,
                    blue(),
                    &self.upload_history,
                    up,
                ),
            ] {
                panel_icon(&mut cols[i], title, icon, c, |ui| {
                    let peak = h.iter().copied().fold(0., f32::max);
                    ui.label(
                        egui::RichText::new(trf!(
                            "Pico  {}    ·    Total  {}",
                            "Peak  {}    ·    Total  {}",
                            speed(peak as u64),
                            bytes(total)
                        ))
                        .size(13.)
                        .color(c),
                    );
                    chart_scaled(ui, h, c);
                });
            }
        });
        ui.add_space(16.);
        panel_icon(
            ui,
            tr("Interfaces e IP", "Interfaces and IPs"),
            Icon::Network,
            purple(),
            |ui| {
                if self.interfaces.is_empty() {
                    ui.label(tr(
                        "Sin direcciones IPv4 detectadas",
                        "No IPv4 addresses found",
                    ));
                }
                for address in &self.interfaces {
                    let mut parts = address.split(" · ");
                    let (kind, name, ip) = (
                        parts.next().unwrap_or(""),
                        parts.next().unwrap_or(""),
                        parts.next().unwrap_or(""),
                    );
                    let data = self
                        .networks
                        .iter()
                        .find(|(key, _)| key.as_os_str() == name)
                        .map(|(_, n)| n);
                    let (r, response) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 64.),
                        egui::Sense::click(),
                    );
                    let p = ui.painter_at(r);
                    tile(&p, r, purple(), response.hovered());
                    for (x, label, value, c) in [
                        (0.025, kind, name.to_string(), purple()),
                        (0.21, "IPv4", ip.into(), secondary()),
                        (
                            0.54,
                            tr("Recibido", "Received"),
                            data.map_or("—".into(), |n| bytes(n.total_received())),
                            teal(),
                        ),
                        (
                            0.78,
                            tr("Enviado", "Sent"),
                            data.map_or("—".into(), |n| bytes(n.total_transmitted())),
                            blue(),
                        ),
                    ] {
                        let pos = r.left_center() + Vec2::new(x * r.width(), 0.);
                        p.text(
                            pos - Vec2::new(0., 11.),
                            egui::Align2::LEFT_CENTER,
                            label,
                            egui::FontId::proportional(12.),
                            muted(),
                        );
                        p.text(
                            pos + Vec2::new(0., 10.),
                            egui::Align2::LEFT_CENTER,
                            value,
                            egui::FontId::monospace(if r.width() > 800. { 16. } else { 13. }),
                            c,
                        );
                    }
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr("Copiar dirección IP", "Copy IP address"))
                        .clicked()
                    {
                        ui.ctx()
                            .copy_text(ip.split('/').next().unwrap_or(ip).into());
                        if self.sound {
                            feedback::play(Cue::Enable);
                        }
                    }
                }
            },
        );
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

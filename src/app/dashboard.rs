use super::{
    App, Color32, Flow, Icon, Instant, Page, ProcessRow, ProcessScale, Summary, Vec2, amber,
    average, blue, clock_widget, egui, format_duration, liquid, muted, panel_icon, process_header,
    process_row, purple, secondary, speed, teal, tertiary, tr, with_alpha,
};

impl App {
    pub(super) fn overview_page(&mut self, ui: &mut egui::Ui) {
        let uptime = trf!(
            "En tiempo real  ·  Encendido hace {}",
            "Live  ·  Up for {}",
            format_duration(self.uptime())
        );
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.heading(
                    egui::RichText::new(tr("Panel general", "Overview"))
                        .color(secondary())
                        .size(22.)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(if self.suspended {
                        super::shell::paused_label()
                    } else {
                        uptime
                    })
                    .color(muted())
                    .size(11.),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clock_widget(ui);
            });
        });
        ui.add_space(16.);
        self.overview_cards(ui);
        ui.add_space(16.);
        if let Err(e) = self
            .activity
            .panel(ui, &self.db, &mut self.prefs, self.sound)
        {
            self.error = Some(e.to_string());
        }
        ui.add_space(16.);
        panel_icon(
            ui,
            tr("Procesos", "Processes"),
            Icon::Processes,
            blue(),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(trf!(
                            "Top 5 de {}  ·  Rojo desde 3% de CPU",
                            "Top 5 of {}  ·  Red at 3% CPU",
                            self.process_rows.len()
                        ))
                        .color(muted())
                        .size(12.),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(tr("Ver todos", "View all"))
                                    .corner_radius(12.)
                                    .fill(with_alpha(tertiary(), 35))
                                    .min_size(Vec2::new(86., 26.)),
                            )
                            .clicked()
                        {
                            self.page = Page::Processes;
                        }
                        liquid::resource_selector(ui, &mut self.memory_view);
                    });
                });
                ui.add_space(8.);
                let mut list: Vec<_> = self.process_rows.iter().collect();
                let rank = |a: &&ProcessRow, b: &&ProcessRow| {
                    let cpu = b.cpu.total_cmp(&a.cpu);
                    let ram = b.memory.cmp(&a.memory);
                    (if self.memory_view {
                        ram.then(cpu)
                    } else {
                        cpu.then(ram)
                    })
                    .then(a.pid.cmp(&b.pid))
                };
                if list.len() > 5 {
                    list.select_nth_unstable_by(5, rank);
                    list.truncate(5);
                }
                list.sort_unstable_by(rank);
                process_header(ui, ui.available_width(), false);
                let scale = ProcessScale::new(&list, self.system.total_memory());
                for row in list {
                    if process_row(
                        ui,
                        row,
                        None,
                        self.selected_process == Some(row.identity()),
                        scale,
                        self.process_history.get(&row.identity()),
                        &mut self.process_icons,
                    ) {
                        self.selected_process = Some(row.identity());
                        self.confirm = None;
                        self.process_drawer_open = true;
                        self.drawer_opened_at = Some(Instant::now());
                    }
                }
            },
        );
        if let Some(err) = &self.error {
            ui.colored_label(Color32::LIGHT_RED, format!("SQLite: {err}"));
        }
    }
}
impl App {
    fn overview_cards(&mut self, ui: &mut egui::Ui) {
        let ram = (self.sample.ram_used / self.sample.ram_total.max(0.001)) as f32;
        let cpu = self.sample.cpu;
        let cards = [
            Summary {
                title: "CPU",
                icon: Icon::Cpu,
                color: teal(),
                value: format!("{cpu:.1}%"),
                caption: trf!("Media  {:.1}%", "Avg  {:.1}%", average(&self.cpu_history)),
                samples: self.cpu_history.iter().copied().collect(),
                level: cpu / 100.,
                page: Some(Page::Cpu),
                locked: false,
            },
            Summary {
                title: tr("Memoria", "Memory"),
                icon: Icon::Memory,
                color: blue(),
                value: format!("{:.1} GB", self.sample.ram_used),
                caption: trf!(
                    "{:.0}% de {:.1} GB",
                    "{:.0}% of {:.1} GB",
                    100. * ram,
                    self.sample.ram_total
                ),
                samples: self.memory_history.iter().map(|v| v.0).collect(),
                level: ram,
                page: Some(Page::Memory),
                locked: false,
            },
            Summary {
                title: tr("Descarga", "Download"),
                icon: Icon::Network,
                color: purple(),
                value: speed(self.sample.down),
                caption: trf!("Subida  {}", "Upload  {}", speed(self.sample.up)),
                samples: self.download_history.iter().copied().collect(),
                level: 0.,
                page: Some(Page::Network),
                locked: false,
            },
            if let Some(battery) = &self.battery {
                let state = match battery.flow {
                    Flow::Charging => tr("Cargando", "Charging"),
                    Flow::Discharging => tr("En uso", "In use"),
                    Flow::Idle if battery.percent > 99. => tr("Completa", "Full"),
                    Flow::Idle => tr("Conectada", "Plugged in"),
                };
                Summary {
                    title: tr("Batería", "Battery"),
                    icon: Icon::Battery,
                    color: amber(),
                    value: format!("{:.0}%", battery.percent),
                    caption: match battery.watts.filter(|_| battery.flow != Flow::Idle) {
                        Some(watts) => format!("{state}  ·  {watts:.1} W"),
                        None => state.into(),
                    },
                    samples: self.battery_history.iter().copied().collect(),
                    level: battery.percent / 100.,
                    page: Some(Page::System),
                    locked: false,
                }
            } else {
                Summary {
                    title: tr("Procesos", "Processes"),
                    icon: Icon::Processes,
                    color: amber(),
                    value: self.process_rows.len().to_string(),
                    caption: tr("Ver actividad", "View activity").into(),
                    samples: vec![],
                    level: 0.,
                    page: Some(Page::Processes),
                    locked: false,
                }
            },
        ];
        self.summary_cards(ui, cards);
    }
}

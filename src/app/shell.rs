use super::{
    App, Color32, Cue, Duration, Instant, Page, Stroke, amber, apply_egui_palette, clock_widget,
    egui, feedback, install_palette, liquid, muted, parse_system_palette, primary, reveal,
    secondary, settings, spring, theme, tr, with_alpha,
};

impl App {
    fn render_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt(self.page as u8)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .inner_margin(24.)
                    .show(ui, |ui| match self.page {
                        Page::Cpu => self.cpu_page(ui),
                        Page::Memory => self.memory_page(ui),
                        Page::Network => self.network_page(ui),
                        Page::Processes => self.processes_page(ui),
                        Page::General => self.overview_page(ui),
                    });
            });
    }

    pub(super) fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.heading(
                    egui::RichText::new(title)
                        .color(secondary())
                        .size(24.)
                        .strong(),
                );
                if settings::paused() {
                    ui.colored_label(amber(), tr("En pausa  ·  Ctrl + P", "Paused  ·  Ctrl + P"));
                } else {
                    ui.label(egui::RichText::new(subtitle).color(muted()).size(12.));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clock_widget(ui);
            });
        });
        ui.add_space(16.);
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        input.max_texture_side = Some(input.max_texture_side.unwrap_or(2048).min(2048));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0., 0., 0., 0.]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.theme_pending {
            install_palette(self.active_scheme().for_mode(self.light));
            apply_egui_palette(&ctx);
            self.theme_pending = false;
        }
        let drawer_before = self.process_drawer_open;
        if self.last_palette_check.elapsed() >= Duration::from_millis(500) {
            self.last_palette_check = Instant::now();
            if let Some(path) = self.palette_path.as_deref() {
                let modified = std::fs::metadata(path)
                    .ok()
                    .and_then(|metadata| metadata.modified().ok());
                if modified != self.palette_modified {
                    self.scheme = modified.and_then(|_| parse_system_palette(path));
                    self.palette_modified = modified;
                    if !self.prefs.builtin {
                        install_palette(self.active_scheme().for_mode(self.light));
                        apply_egui_palette(&ctx);
                        ctx.request_repaint();
                    }
                }
            }
        }

        self.settings_shortcuts(&ctx);
        self.suspended = self.paused
            || (self.prefs.auto_pause
                && ctx.input(|i| !i.focused || i.viewport().minimized.unwrap_or(false)));
        settings::activate(self.prefs, self.suspended);
        self.probe.set_enabled(!self.suspended);
        let interval = Duration::from_millis(self.prefs.interval());
        let due = self.sample_times.is_empty()
            || (!self.suspended && self.last_tick.elapsed() >= interval);
        if due {
            self.refresh();
            self.last_tick = Instant::now();
            self.sample_times.push_back(self.last_tick);
            if self.sample_times.len() > 120 {
                self.sample_times.pop_front();
            }
            settings::record_times(&self.sample_times);
        }

        ctx.request_repaint_after(if self.suspended {
            Duration::from_secs(1)
        } else {
            interval.saturating_sub(self.last_tick.elapsed())
        });
        let viewport = ui.max_rect();
        ui.painter().rect_filled(
            viewport,
            0.,
            with_alpha(
                primary(),
                if self.prefs.opaque {
                    255
                } else if theme::light() {
                    208
                } else {
                    130
                },
            ),
        );
        let collapsed =
            liquid::compact_window(viewport.size()) || self.sidebar_collapsed.unwrap_or(false);
        let (position, velocity) = self
            .sidebar_motion
            .advance(ctx.input(|i| i.time), collapsed);
        if velocity != 0. || position != if collapsed { 0. } else { 1. } {
            ctx.request_repaint();
        }
        let openness = position.clamp(0., 1.);
        let travel = (viewport.width() - 680.).clamp(100., 140.);
        let sidebar_width = 80. + (travel * position).clamp(-12., travel + 20.);
        let background = ui.painter().clone();
        let frame = background.add(egui::Shape::Noop);
        egui::Panel::left("sidebar")
            .size_range(sidebar_width..=sidebar_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.inner_margin(10.))
            .show(ui, |ui| {
                if let Some(next) = liquid::sidebar_header(ui, self.logo.id(), openness, collapsed)
                {
                    self.sidebar_collapsed = Some(next);
                    ui.ctx().request_repaint();
                }
                let mut tab = self.navigation(ui, openness);
                // The neck of the active tab widens while the rail is moving.
                tab.stretch += (velocity.abs() * 1.45).min(14.);
                background.set(frame, liquid::frame(viewport, sidebar_width, tab));
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .inner_margin(egui::Margin {
                        left: 0,
                        top: 10,
                        bottom: 10,
                        right: 10,
                    }),
            )
            .show(ui, |ui| {
                let entering = self.entered.is_none_or(|(p, _)| p != self.page);
                if !self.suspended && (entering || due) {
                    match self.page {
                        Page::Cpu => {
                            if entering {
                                self.gpu_history.clear();
                                self.gpu_frequency.clear();
                            }
                            self.components.refresh(true);
                            self.refresh_gpu();
                        }
                        Page::Memory => self.disks.refresh(true),
                        _ => {}
                    }
                }
                if entering {
                    if self.entered.is_some() && self.sound {
                        feedback::play(Cue::Navigate);
                    }
                    self.entered = Some((self.page, Instant::now()));
                }
                let age = if self.prefs.reduce {
                    1.
                } else {
                    self.entered.unwrap().1.elapsed().as_secs_f32()
                };
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("page-age"), age));
                if age < 0.85 {
                    ctx.request_repaint();
                }
                let fade = reveal(ui, 0., 0.32);
                ui.set_opacity(fade);
                ui.add_space(22. * (1. - spring(age / 0.48)));
                self.render_page(ui);
            });
        if self.process_drawer_open && !drawer_before {
            self.drawer_motion.start_opening(ctx.input(|i| i.time));
        }
        self.draw_process_drawer(ui.ctx(), viewport);
        self.show_settings(&ctx);
        if drawer_before != self.process_drawer_open && self.sound {
            feedback::play(if self.process_drawer_open {
                Cue::Open
            } else {
                Cue::Close
            });
        }
    }
}

use super::{
    Action, App, Color32, Duration, Instant, Page, Stroke, amber, apply_egui_palette, clock_widget,
    egui, install_palette, liquid, muted, parse_system_palette, primary, reveal, secondary,
    settings, sound, spring, theme, tray, with_alpha,
};

/// The pause state with its current shortcut.
pub(super) fn paused_label() -> String {
    let hint = settings::current().shortcuts.hint(Action::Pause);
    trf!("En pausa{hint}", "Paused{hint}")
}

/// How long a frame waits before it is drawn. Full speed is for what follows a click, a key or a
/// scroll. Everything else, mostly the pointer passing by, draws at half the rate.
fn pacing(since_frame: Duration, since_action: Duration) -> Duration {
    if since_action < Duration::from_millis(1500) {
        Duration::ZERO
    } else {
        Duration::from_millis(33).saturating_sub(since_frame)
    }
}

impl App {
    fn render_page(&mut self, ui: &mut egui::Ui) {
        let page = self.page;
        let mut render = |ui: &mut egui::Ui| {
            egui::Frame::new()
                .inner_margin(24.)
                .show(ui, |ui| match page {
                    Page::Cpu => self.cpu_page(ui),
                    Page::Memory => self.memory_page(ui),
                    Page::Network => self.network_page(ui),
                    Page::Processes => self.processes_page(ui),
                    Page::Gpu => self.gpu_page(ui),
                    Page::System => self.system_page(ui),
                    Page::Apps => self.apps_page(ui),
                    Page::General => self.overview_page(ui),
                });
        };
        if matches!(page, Page::Processes | Page::Apps) {
            // These pages scroll their own content, keeping the search in view.
            render(ui);
        } else {
            egui::ScrollArea::vertical()
                .id_salt(page as u8)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, render);
        }
    }

    /// Keep the notification icon in step with the preferences and run what it asks for.
    fn sync_tray(&mut self, ctx: &egui::Context) {
        if cfg!(test) {
            return;
        }
        if self.prefs.tray == 0 {
            self.tray = None;
            return;
        }
        let mut prefs = self.prefs;
        prefs.gpu = self.gpu_visible();
        let tray = self
            .tray
            .get_or_insert_with(|| tray::Tray::start(prefs, self.paused, Some(ctx.clone())));
        tray.sync(prefs, self.paused);
        while let Some(action) = self.tray.as_ref().and_then(tray::Tray::try_action) {
            match action {
                tray::Action::Open(page) => self.page = page,
                tray::Action::TogglePause => self.paused = !self.paused,
                tray::Action::Show | tray::Action::Quit => {}
            }
        }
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
                    ui.colored_label(amber(), paused_label());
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
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        input.max_texture_side = Some(input.max_texture_side.unwrap_or(2048).min(2048));
        let passive = |event: &egui::Event| {
            matches!(
                event,
                egui::Event::PointerMoved(_)
                    | egui::Event::MouseMoved(_)
                    | egui::Event::PointerGone
            )
        };
        if !input.events.iter().all(passive) || ctx.input(|i| i.pointer.any_down()) {
            self.last_action = Instant::now();
        }
        std::thread::sleep(pacing(
            self.last_frame.elapsed(),
            self.last_action.elapsed(),
        ));
        self.last_frame = Instant::now();
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0., 0., 0., 0.]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        tray::window_closed(self.prefs, self.tray.as_ref());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let drawer_before = self.process_drawer_open;
        let before = self.entered.is_some().then(|| self.scene());
        if self.last_palette_check.elapsed() >= Duration::from_millis(500) {
            self.last_palette_check = Instant::now();
            if let Some(path) = self.palette_path.as_deref() {
                let modified = std::fs::metadata(path)
                    .ok()
                    .and_then(|metadata| metadata.modified().ok());
                if modified != self.palette_modified {
                    self.scheme = modified.and_then(|_| parse_system_palette(path));
                    self.palette_modified = modified;
                    if self.prefs.palette == 0 {
                        self.theme_pending = true;
                        ctx.request_repaint();
                    }
                }
            }
        }

        self.sync_material(&ctx);
        self.updates.poll(&ctx);
        if self.theme_pending {
            install_palette(
                self.scheme_for(self.prefs.palette, self.light),
                self.prefs.palette,
            );
            apply_egui_palette(&ctx);
            self.theme_pending = false;
        }
        // After the palette swap, so a theme shortcut can capture the outgoing colors.
        self.run_shortcuts(&ctx);
        self.sync_tray(&ctx);
        // The answer may arrive while paused or from any page.
        self.cpu_sensors.poll();
        if self.page == Page::Gpu && !self.gpu_visible() {
            self.page = Page::Cpu;
        }
        self.suspended = self.paused
            || (self.prefs.auto_pause
                && ctx.input(|i| !i.focused || i.viewport().minimized.unwrap_or(false)));
        settings::activate(self.prefs, self.suspended);
        if let Some((recorder, _)) = &mut self.recorder {
            // Pausing in the background only rests the window.
            recorder.set_paused(self.paused);
        }
        if !self.suspended {
            self.collect_saved();
        }
        self.probe
            .set_enabled(!self.suspended && self.page == Page::Network);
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
                self.gpus
                    .set_active(self.page == Page::Gpu && !self.suspended);
                let entering = self.entered.is_none_or(|(p, _)| p != self.page);
                if !self.suspended && (entering || due) {
                    match self.page {
                        Page::Cpu => {
                            if entering {
                                self.temperature_history.clear();
                                self.watts_history.clear();
                                self.cpu_sensors.clear();
                            }
                            self.refresh_cpu_sensors();
                        }
                        Page::Gpu => {
                            if entering {
                                self.gpus.clear();
                            }
                            // An integrated GPU shares the die sensors with the CPU.
                            self.cpu_sensors.refresh();
                            self.refresh_gpus();
                        }
                        Page::Memory => self.disks.refresh(true),
                        _ => {}
                    }
                }
                if entering {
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
        // The first frame settles the starting page, which is not a visit.
        if let Some(cue) = before.and_then(|before| self.take_cue(&before)) {
            sound::play(cue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_passive_frames_wait() {
        let ms = Duration::from_millis;
        assert_eq!(pacing(ms(2), ms(100)), Duration::ZERO);
        assert_eq!(pacing(ms(8), ms(5000)), ms(25));
        // After resting, the first frame is immediate.
        assert_eq!(pacing(ms(900), ms(5000)), Duration::ZERO);
    }
}

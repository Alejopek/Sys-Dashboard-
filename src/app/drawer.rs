use super::{
    App, Color32, Duration, Instant, Pos2, ProcessScale, Rect, Stroke, Vec2, accent, bytes,
    compact_bytes, egui, format_duration, heat, liquid, muted, primary, process_history_chart,
    purple, secondary, tertiary, tr, with_alpha,
};

impl App {
    pub(super) fn draw_process_drawer(&mut self, ctx: &egui::Context, viewport: Rect) {
        let backdrop_id = egui::Id::NULL.with(egui::IdSalt::new("process-drawer-backdrop"));
        let drawer_area_id = egui::Id::NULL.with(egui::IdSalt::new("process-drawer-area"));
        let drawer_animation_id = egui::Id::NULL.with(egui::IdSalt::new("process-drawer-slide"));
        let drawer_age = if self.prefs.reduce {
            1.
        } else {
            self.drawer_opened_at
                .map(|opened| opened.elapsed().as_secs_f32())
                .unwrap_or(1.)
        };
        if !self.panel.visible() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.process_drawer_open = false;
        }
        let (progress, velocity) = self
            .drawer_motion
            .advance(ctx.input(|i| i.time), !self.process_drawer_open);
        if velocity != 0.
            || (self.process_drawer_open && (drawer_age < 0.8 || progress != 1.))
            || (!self.process_drawer_open && progress != 0.)
        {
            ctx.request_repaint();
        }
        let stage = |name: &'static str, delay: f32| {
            if self.prefs.reduce {
                return 1.;
            }
            let animated = ctx.animate_bool_with_time(
                drawer_animation_id.with(egui::IdSalt::new(name)),
                self.process_drawer_open && drawer_age >= delay * 0.27,
                0.18,
            );
            if !self.process_drawer_open && progress > 0.001 {
                1.
            } else {
                animated
            }
        };
        let title_alpha = stage("process-drawer-title", 0.54);
        let metrics_alpha = [
            stage("process-drawer-metrics-1", 0.56),
            stage("process-drawer-metrics-2", 0.66),
            stage("process-drawer-metrics-3", 0.76),
        ];
        let details_alpha = stage("process-drawer-details", 0.85);
        let io_alpha = stage("process-drawer-io", 0.95);
        let chart_alpha = stage("process-drawer-chart", 1.04);
        let action_alpha = stage("process-drawer-action", 1.14);
        if !self.process_drawer_open && progress <= 0.001 {
            self.selected_process = None;
            return;
        }
        let Some(row) = self
            .selected_process
            .and_then(|key| self.process_rows.iter().find(|row| row.identity() == key))
            .cloned()
        else {
            self.process_drawer_open = false;
            self.selected_process = None;
            return;
        };

        egui::Area::new(backdrop_id)
            .order(egui::Order::Foreground)
            .fixed_pos(viewport.min)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_min_size(viewport.size());
                let (rect, response) =
                    ui.allocate_exact_size(viewport.size(), egui::Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(
                    rect,
                    0.,
                    with_alpha(primary(), (progress.clamp(0., 1.) * 134.) as u8),
                );
                // Continue the drawer caps across the entire frame, including its margins.
                let cap = primary().lerp_to_gamma(tertiary(), 0.105);
                for y in [viewport.top(), viewport.bottom() - 10.] {
                    painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(viewport.left(), y),
                            Vec2::new(viewport.width(), 10.),
                        ),
                        0.,
                        with_alpha(cap, (255. * progress.clamp(0., 1.)) as u8),
                    );
                }
                if response.clicked() {
                    self.process_drawer_open = false;
                }
            });

        let drawer_width = (viewport.width() * 0.36)
            .clamp(410., 520.)
            .min(viewport.width() - 36.);
        let drawer_height = viewport.height();
        let reveal = progress.clamp(0., 1.) * drawer_width + (progress - 1.).max(0.) * 130.;
        let drawer_position = Pos2::new(
            viewport.right() + 36. - reveal - 36. * progress.clamp(0., 1.),
            viewport.top(),
        );
        egui::Area::new(drawer_area_id)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(drawer_position)
            .constrain(false)
            .movable(false)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(drawer_width, drawer_height),
                    egui::Sense::hover(),
                );
                let rail = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right().max(viewport.right()), rect.bottom()),
                );
                liquid::drawer(ui, rail, velocity);
                let inner = rect.shrink(24.);
                let action_size = Vec2::new(inner.width(), 42.);
                let action_rect = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - action_size.y),
                    action_size,
                );
                let content_rect = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.right(), action_rect.top() - 12.),
                );
                let mut panel = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min))
                        .id_salt(("process-drawer-content", row.pid)),
                );
                panel.set_clip_rect(content_rect);
                egui::ScrollArea::vertical()
                    .id_salt(("process-body", row.pid))
                    .auto_shrink([false, false])
                    .show(&mut panel, |panel| {
                        panel.scope(|ui| {
                            ui.set_opacity(title_alpha);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(&row.name)
                                            .size(22.)
                                            .strong()
                                            .color(secondary()),
                                    );
                                    ui.label(
                                        egui::RichText::new(trf!(
                                            "Proceso {} · {}",
                                            "Process {} · {}",
                                            row.pid,
                                            row.status
                                        ))
                                        .size(13.)
                                        .color(muted()),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Min),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×").size(22.),
                                                )
                                                .corner_radius(18.)
                                                .min_size(Vec2::splat(38.)),
                                            )
                                            .clicked()
                                        {
                                            self.process_drawer_open = false;
                                        }
                                    },
                                );
                            });
                        });
                        panel.add_space(14.);
                        let col_width = (inner.width() - 20.) / 2.;
                        let scale = ProcessScale::from_iter(
                            self.process_rows.iter(),
                            self.system.total_memory(),
                        );
                        let metrics = [
                            ("CPU", format!("{:.1}%", row.cpu), heat(row.cpu / scale.cpu)),
                            (
                                tr("Memoria", "Memory"),
                                compact_bytes(row.memory),
                                heat(row.memory as f32 / scale.memory as f32),
                            ),
                            (tr("Hilos", "Threads"), row.threads().to_string(), purple()),
                            (tr("Usuario", "User"), row.owner.clone(), muted()),
                            (
                                tr("Padre", "Parent"),
                                row.parent
                                    .map(|pid| pid.to_string())
                                    .unwrap_or_else(|| "—".into()),
                                muted(),
                            ),
                            (
                                tr("Activo", "Uptime"),
                                format_duration(row.runtime),
                                muted(),
                            ),
                        ];
                        for row_index in 0..3 {
                            panel.scope(|ui| {
                                ui.set_opacity(metrics_alpha[row_index]);
                                ui.horizontal(|ui| {
                                    let (left, right) =
                                        (&metrics[row_index * 2], &metrics[row_index * 2 + 1]);
                                    process_detail_chip(
                                        ui,
                                        col_width,
                                        left.0,
                                        left.1.clone(),
                                        left.2,
                                    );
                                    ui.add_space(12.);
                                    process_detail_chip(
                                        ui,
                                        col_width,
                                        right.0,
                                        right.1.clone(),
                                        right.2,
                                    );
                                });
                            });
                            panel.add_space(8.);
                        }
                        panel.scope(|ui| {
                            ui.set_opacity(details_alpha);
                            ui.separator();
                            detail_section(
                                ui,
                                tr("Ejecutable", "Executable"),
                                if row.executable.is_empty() {
                                    tr("No disponible", "Unavailable")
                                } else {
                                    &row.executable
                                },
                            );
                            detail_section(
                                ui,
                                tr("Comando", "Command"),
                                if self.prefs.private {
                                    tr("Oculto por privacidad", "Hidden for privacy")
                                } else if row.command.is_empty() {
                                    tr("No disponible", "Unavailable")
                                } else {
                                    &row.command
                                },
                            );
                        });
                        panel.scope(|ui| {
                            ui.set_opacity(io_alpha);
                            ui.add_space(12.);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(tr("Lectura", "Read"))
                                            .color(muted())
                                            .size(12.),
                                    );
                                    ui.label(
                                        egui::RichText::new(bytes(row.read))
                                            .color(secondary())
                                            .strong(),
                                    );
                                });
                                ui.add_space(28.);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(tr("Escritura", "Written"))
                                            .color(muted())
                                            .size(12.),
                                    );
                                    ui.label(
                                        egui::RichText::new(bytes(row.written))
                                            .color(secondary())
                                            .strong(),
                                    );
                                });
                            });
                        });
                        panel.scope(|ui| {
                            ui.set_opacity(chart_alpha);
                            ui.add_space(12.);
                            ui.label(
                                egui::RichText::new(tr(
                                    "Historial de CPU y memoria",
                                    "CPU and memory history",
                                ))
                                .color(secondary())
                                .size(14.)
                                .strong(),
                            );
                            let history = self.process_history.get(&row.identity());
                            if let Some(history) = history {
                                let graph_height = (content_rect.height() - 475.).clamp(156., 280.);
                                process_history_chart(ui, history, graph_height);
                            } else {
                                ui.label(
                                    egui::RichText::new(tr(
                                        "Recopilando datos…",
                                        "Collecting data…",
                                    ))
                                    .color(muted()),
                                );
                            }
                        });
                    });
                let mut footer = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(action_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min))
                        .id_salt(("process-drawer-action", row.pid)),
                );
                footer.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.scope(|ui| {
                        ui.set_opacity(action_alpha);
                        let blocked = self.prefs.readonly || self.suspended;
                        let confirmed = self.confirm.is_some_and(|(pid, start, t)| {
                            pid == row.pid
                                && start == row.started
                                && t.elapsed() < Duration::from_secs(4)
                        });
                        if blocked || !self.process_drawer_open || action_alpha < 0.95 {
                            ui.disable();
                        }
                        if ui
                            .add_sized(
                                [action_size.x, action_size.y],
                                egui::Button::new(
                                    egui::RichText::new(if self.prefs.readonly {
                                        tr("Solo lectura", "Read-only")
                                    } else if self.suspended {
                                        tr("Monitor en pausa", "Monitoring paused")
                                    } else if confirmed {
                                        tr("Confirmar finalización", "Confirm termination")
                                    } else {
                                        tr("Terminar proceso", "End process")
                                    })
                                    .color(accent(0xff9e9e, 0x9c1632))
                                    .strong(),
                                )
                                .fill(Color32::from_rgba_unmultiplied(173, 54, 66, 58))
                                .stroke(Stroke::new(
                                    1.,
                                    Color32::from_rgba_unmultiplied(255, 130, 140, 85),
                                ))
                                .corner_radius(14.),
                            )
                            .clicked()
                        {
                            if self.prefs.confirm && !confirmed {
                                self.confirm = Some((row.pid, row.started, Instant::now()));
                                return;
                            }
                            self.confirm = None;
                            let pid = sysinfo::Pid::from(row.pid as usize);
                            self.system
                                .refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
                            if let Some(process) = self
                                .system
                                .process(pid)
                                .filter(|p| p.start_time() == row.started)
                            {
                                if !process.kill() {
                                    self.error = Some(trf!(
                                        "No se pudo finalizar el proceso {}",
                                        "Could not end process {}",
                                        row.pid
                                    ));
                                } else {
                                    self.process_drawer_open = false;
                                }
                            }
                        }
                    });
                });
            });
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, drawer_area_id));
    }
}

fn process_detail_chip(ui: &mut egui::Ui, width: f32, label: &str, value: String, color: Color32) {
    let size = Vec2::new(width.max(72.), 68.);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let fill = if response.hovered() {
        with_alpha(tertiary(), 44)
    } else {
        with_alpha(secondary(), 28)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 16., fill);
    painter.rect_stroke(
        rect,
        16.,
        Stroke::new(1., with_alpha(secondary(), 48)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.center().y - 10.),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.),
        muted(),
    );
    painter.text(
        Pos2::new(rect.center().x, rect.center().y + 12.),
        egui::Align2::CENTER_CENTER,
        value,
        egui::FontId::proportional(17.),
        color,
    );
}

fn detail_section(ui: &mut egui::Ui, title: &str, value: &str) {
    ui.add_space(6.);
    ui.label(egui::RichText::new(title).color(muted()).size(12.));
    ui.label(
        egui::RichText::new(value)
            .monospace()
            .color(secondary())
            .size(12.),
    );
}

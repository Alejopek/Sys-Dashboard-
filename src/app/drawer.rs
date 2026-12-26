use super::{
    App, Color32, Cue, Duration, Instant, Pos2, ProcessScale, Rect, Stroke, Vec2, accent, area,
    bytes, compact_bytes, egui, format_duration, heat, liquid, muted, primary,
    process_history_chart, purple, secondary, tertiary, tr, with_alpha,
};

impl App {
    /// Kept outside the virtual list so filtering or collapsing a parent never hides the target.
    pub(super) fn followed_bar(&mut self, ui: &mut egui::Ui) {
        let Some(key) = self.followed_process else {
            return;
        };
        let Some(row) = self.process_rows.iter().find(|r| r.identity() == key) else {
            return;
        };
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.), egui::Sense::hover());
        ui.add_space(6.);
        if ui.is_sizing_pass() || !ui.is_rect_visible(rect) {
            return;
        }

        let id = ui.scope_id().with(egui::IdSalt::new(("followed", key)));
        let stop =
            Rect::from_center_size(rect.right_center() - Vec2::new(27., 0.), Vec2::splat(38.));
        let open = rect.with_max_x(stop.left() - 4.);
        let details = ui
            .interact(open, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let close = ui
            .interact(
                stop,
                id.with(egui::IdSalt::new("stop")),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let open_label = tr("Abrir detalles del proceso", "Open process details");
        let close_label = tr("Dejar de seguir", "Unfollow");
        details.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), open_label)
        });
        close.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), close_label)
        });
        let hover = follow_hover(ui, &details, self.prefs.reduce);
        let dismiss = follow_hover(ui, &close, self.prefs.reduce);
        let p = ui.painter_at(rect);
        let tint = tertiary();
        p.rect_filled(
            rect,
            18.,
            primary().lerp_to_gamma(tint, 0.12 + 0.06 * hover),
        );
        p.rect_stroke(
            rect,
            18.,
            Stroke::new(1., with_alpha(tint, (78. + 120. * hover) as u8)),
            egui::StrokeKind::Inside,
        );
        let eye = rect.left_center() + Vec2::new(27., 0.);
        follow_mark(&p, eye, tint, hover);
        let start = eye.x + 24.;
        let mid = eye.y;
        let cpu_x = stop.left() - 183.;
        let plot_width = ((cpu_x - start - 196.) * 0.65).clamp(0., 160.);
        let show_plot = plot_width >= 64.;
        let name_end = cpu_x - 12. - if show_plot { plot_width + 28. } else { 0. };
        let mut name = egui::text::LayoutJob::simple_singleline(
            row.name.clone(),
            egui::FontId::proportional(15.),
            secondary(),
        );
        name.wrap = egui::text::TextWrapping::truncate_at_width((name_end - start).max(1.));
        p.galley(Pos2::new(start, mid - 18.), p.layout_job(name), secondary());
        p.text(
            Pos2::new(start, mid + 10.),
            egui::Align2::LEFT_CENTER,
            trf!("Siguiendo · PID {}", "Following · PID {}", row.pid),
            egui::FontId::proportional(12.),
            tint,
        );
        if show_plot && let Some(history) = self.process_history.get(&key) {
            let count = history.len().min(40);
            let samples = history.iter().skip(history.len() - count);
            let peak = samples.clone().map(|v| v.0).fold(3., f32::max);
            let mut points = [Pos2::ZERO; 40];
            for (i, sample) in samples.enumerate() {
                let x = cpu_x - 22. - plot_width * (count - 1 - i) as f32 / 39.;
                points[i] = Pos2::new(x, mid + 13. - 27. * sample.0 / peak);
            }
            area(&p, &points[..count], mid + 15., tint);
        }
        for (x, label, value) in [
            (cpu_x, "CPU", format!("{:.1}%", row.cpu)),
            (cpu_x + 77., "RAM", bytes(row.memory)),
        ] {
            p.text(
                Pos2::new(x, mid - 10.),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(11.),
                muted(),
            );
            p.text(
                Pos2::new(x, mid + 9.),
                egui::Align2::LEFT_CENTER,
                value,
                egui::FontId::monospace(14.),
                secondary(),
            );
        }
        p.circle_filled(
            stop.center(),
            17. + 2. * dismiss,
            with_alpha(tint, (23. + 55. * dismiss) as u8),
        );
        for y in [-5., 5.] {
            let delta = Vec2::new(5., y);
            p.line_segment(
                [stop.center() - delta, stop.center() + delta],
                Stroke::new(1.7, secondary()),
            );
        }
        if close.on_hover_text(close_label).clicked() {
            self.followed_process = None;
            ui.ctx().request_repaint();
        } else if details.on_hover_text(open_label).clicked() {
            self.selected_process = Some(key);
            self.confirm = None;
            self.process_drawer_open = true;
            self.drawer_opened_at = Some(Instant::now());
        }
    }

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
                        .id_salt(("process-drawer-content", row.identity())),
                );
                panel.set_clip_rect(content_rect);
                egui::ScrollArea::vertical()
                    .id_salt(("process-body", row.identity()))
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
                let follow_rect = action_rect.with_max_x(action_rect.left() + 142.);
                let action_rect = action_rect.with_min_x(follow_rect.right() + 10.);
                if !ui.is_sizing_pass() && ui.is_rect_visible(follow_rect) {
                    let active = self.followed_process == Some(row.identity());
                    let title = if active {
                        tr("Dejar de seguir", "Unfollow")
                    } else {
                        tr("Seguir", "Follow")
                    };
                    let enabled = self.process_drawer_open && action_alpha >= 0.95;
                    let id = ui
                        .scope_id()
                        .with(egui::IdSalt::new(("follow", row.identity())));
                    let response = ui.interact(
                        follow_rect,
                        id,
                        if enabled {
                            egui::Sense::click()
                        } else {
                            egui::Sense::hover()
                        },
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, enabled, active, title)
                    });
                    let hover = follow_hover(ui, &response, self.prefs.reduce);
                    let progress = if self.prefs.reduce {
                        active as u8 as f32
                    } else {
                        ui.ctx().animate_bool_with_time(
                            id.with(egui::IdSalt::new("active")),
                            active,
                            0.18,
                        )
                    };
                    let mut p = ui.painter_at(follow_rect);
                    p.set_opacity(action_alpha);
                    let tint = tertiary();
                    let fg = if active { primary() } else { tint };
                    p.rect_filled(
                        follow_rect,
                        14. + 6. * hover,
                        with_alpha(tint, (35. + hover * 24.) as u8).lerp_to_gamma(tint, progress),
                    );
                    p.rect_stroke(
                        follow_rect,
                        14. + 6. * hover,
                        Stroke::new(1., with_alpha(tint, (95. + hover * 140.) as u8)),
                        egui::StrokeKind::Inside,
                    );
                    follow_mark(
                        &p,
                        follow_rect.left_center() + Vec2::new(21., 0.),
                        fg,
                        hover,
                    );
                    p.text(
                        follow_rect.center() + Vec2::new(13., 0.),
                        egui::Align2::CENTER_CENTER,
                        title,
                        egui::FontId::proportional(14.),
                        fg,
                    );
                    if enabled
                        && response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(if active {
                                title
                            } else {
                                tr("Fijar en la vista de procesos", "Pin in the Processes view")
                            })
                            .clicked()
                    {
                        self.cue = Some(Cue::Switch(!active));
                        self.followed_process = (!active).then_some(row.identity());
                        self.confirm = None;
                        ui.ctx().request_repaint();
                    }
                }
                let mut footer = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(action_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min))
                        .id_salt(("process-drawer-action", row.identity())),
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
                                [action_rect.width(), action_rect.height()],
                                egui::Button::new(
                                    egui::RichText::new(if self.prefs.readonly {
                                        tr("Solo lectura", "Read-only")
                                    } else if self.suspended {
                                        tr("Monitor en pausa", "Monitoring paused")
                                    } else if self.kill_failed == Some(row.identity()) {
                                        tr("No se pudo finalizar", "Could not end it")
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
                            // A held key repeats "clicks"; it must never confirm a kill.
                            && !ui.input(|i| key_repeated(&i.events))
                        {
                            self.kill_failed = None;
                            if self.prefs.confirm && !confirmed {
                                self.cue = Some(Cue::Arm);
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
                                    self.cue = Some(Cue::Refuse);
                                    self.kill_failed = Some(row.identity());
                                } else {
                                    self.cue = Some(Cue::Kill);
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

fn follow_hover(ui: &egui::Ui, response: &egui::Response, reduce: bool) -> f32 {
    let highlight = response.hovered() || response.has_focus();
    if reduce {
        highlight as u8 as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(response.id, highlight, 0.15)
    }
}

fn follow_mark(p: &egui::Painter, at: Pos2, color: Color32, hover: f32) {
    p.circle_stroke(at, 7. + hover, Stroke::new(1.6, color));
    p.circle_filled(at, 2.5 + hover, color);
    for offset in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
        p.line_segment(
            [at + offset * 6., at + offset * (10. + hover)],
            Stroke::new(1.5, color),
        );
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

fn key_repeated(events: &[egui::Event]) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            egui::Event::Key {
                key: egui::Key::Enter | egui::Key::Space,
                pressed: true,
                repeat: true,
                ..
            }
        )
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ProcessRow, install_palette, palette, settings};

    #[test]
    fn only_a_fresh_key_press_can_end_a_process() {
        let key = |key, repeat| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Default::default(),
        };
        assert!(!key_repeated(&[key(egui::Key::Enter, false)]));
        assert!(key_repeated(&[key(egui::Key::Enter, true)]));
        assert!(key_repeated(&[key(egui::Key::Space, true)]));
    }

    #[test]
    fn follow_in_readonly_mode_reopens_only_the_same_process() {
        let ctx = egui::Context::default();
        let previous = (settings::current(), settings::paused(), palette());
        let mut app = App::new(&ctx);
        app.prefs.reduce = true;
        app.prefs.readonly = true;
        settings::activate(app.prefs, false);
        app.process_rows.push(ProcessRow {
            pid: 123,
            started: 42,
            name: "Example".into(),
            parent: None,
            command: String::new(),
            executable: String::new(),
            owner: String::new(),
            status: String::new(),
            threads: std::cell::OnceCell::from(1),
            cpu: 8.,
            memory: 1024,
            read: 0,
            written: 0,
            runtime: 1,
        });
        let key = app.process_rows[0].identity();
        app.selected_process = Some(key);
        app.process_drawer_open = true;
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(760., 600.));
        let click = |app: &mut App, pos| {
            for down in [None, None, Some(true), Some(false)] {
                let mut events = vec![egui::Event::PointerMoved(pos)];
                if let Some(pressed) = down {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.set_width(580.);
                        app.followed_bar(ui);
                        app.draw_process_drawer(&ctx, screen);
                    },
                );
                output.textures_delta.clear();
            }
        };
        click(&mut app, Pos2::new(443., 552.));
        assert_eq!(app.followed_process, Some(key));
        click(&mut app, Pos2::new(90., 225.));
        assert!(!app.process_drawer_open);
        click(&mut app, Pos2::new(90., 28.));
        assert_eq!(app.selected_process, Some(key));
        assert!(app.process_drawer_open);
        click(&mut app, Pos2::new(90., 225.));
        app.process_rows[0].started += 1;
        click(&mut app, Pos2::new(90., 28.));
        assert!(!app.process_drawer_open);
        app.process_rows[0].started -= 1;
        click(&mut app, Pos2::new(553., 28.));
        assert_eq!(app.followed_process, None);
        settings::activate(previous.0, previous.1);
        install_palette(previous.2, previous.0.palette);
    }
}

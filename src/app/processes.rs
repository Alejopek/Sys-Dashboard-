use super::{
    App, Icon, Instant, Pos2, ProcessRow, ProcessSort, Rect, Stroke, Vec2, VecDeque, amber, blue,
    bytes, egui, glass_border, glass_strong, heat, muted, panel_icon, purple, reveal, secondary,
    settings, teal, tertiary, tr, with_alpha,
};

impl App {
    pub(super) fn processes_page(&mut self, ui: &mut egui::Ui) {
        Self::page_title(
            ui,
            tr("Procesos", "Processes"),
            tr(
                "Filtrá, ordená y seleccioná un proceso para abrir sus detalles",
                "Filter, sort or select a process to see details",
            ),
        );
        let narrow = ui.available_width() < 720.;
        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                [
                    if narrow {
                        ui.available_width()
                    } else {
                        (ui.available_width() - 480.).clamp(180., 300.)
                    },
                    40.,
                ],
                egui::TextEdit::singleline(&mut self.process_filter)
                    .hint_text(if !narrow && ui.available_width() < 790. {
                        tr("Buscar procesos", "Search processes")
                    } else if self.prefs.private {
                        tr("Buscar PID, programa o usuario", "Search PID, app or user")
                    } else {
                        tr(
                            "Buscar PID, programa, comando o usuario",
                            "Search PID, app, command or user",
                        )
                    })
                    .align(egui::Align2::LEFT_CENTER)
                    .frame(
                        egui::Frame::new()
                            .fill(glass_strong())
                            .stroke(Stroke::new(1., glass_border()))
                            .corner_radius(14.)
                            .inner_margin(egui::Margin::symmetric(12, 7)),
                    ),
            );
            ui.add_space(4.);
            for (sort, label) in [
                (ProcessSort::Cpu, "CPU"),
                (ProcessSort::Memory, "RAM"),
                (ProcessSort::Pid, "PID"),
                (ProcessSort::Name, tr("Programa", "App")),
                (ProcessSort::Arguments, tr("Comando", "Command")),
                (ProcessSort::Threads, tr("Hilos", "Threads")),
                (ProcessSort::Owner, tr("Usuario", "User")),
            ] {
                if self.prefs.private && sort == ProcessSort::Arguments {
                    continue;
                }
                let selected = self.process_sort == sort;
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(label).size(13.))
                            .selected(selected)
                            .fill(if selected {
                                with_alpha(tertiary(), 78)
                            } else {
                                with_alpha(secondary(), 20)
                            })
                            .stroke(Stroke::new(
                                1.,
                                if selected {
                                    with_alpha(tertiary(), 110)
                                } else {
                                    with_alpha(secondary(), 38)
                                },
                            ))
                            .corner_radius(14.)
                            .min_size(Vec2::new(50., 38.)),
                    )
                    .clicked()
                {
                    if self.process_sort == sort {
                        self.process_descending = !self.process_descending;
                    } else {
                        self.process_sort = sort;
                        self.process_descending = matches!(
                            sort,
                            ProcessSort::Cpu | ProcessSort::Memory | ProcessSort::Threads
                        );
                    }
                }
            }
        });
        let filter = self.process_filter.to_lowercase();
        let mut rows: Vec<_> = self
            .process_rows
            .iter()
            .filter(|p| {
                filter.is_empty()
                    || p.pid.to_string().contains(&filter)
                    || p.name.to_lowercase().contains(&filter)
                    || p.command.to_lowercase().contains(&filter)
                    || p.executable.to_lowercase().contains(&filter)
                    || p.owner.to_lowercase().contains(&filter)
            })
            .collect();
        rows.sort_by(|a, b| {
            let sort = match self.process_sort {
                ProcessSort::Cpu => a
                    .cpu
                    .total_cmp(&b.cpu)
                    .then_with(|| a.memory.cmp(&b.memory))
                    .then_with(|| b.pid.cmp(&a.pid)),
                ProcessSort::Memory => a
                    .memory
                    .cmp(&b.memory)
                    .then_with(|| a.cpu.total_cmp(&b.cpu))
                    .then_with(|| b.pid.cmp(&a.pid)),
                ProcessSort::Pid => a.pid.cmp(&b.pid),
                ProcessSort::Name => a.name.cmp(&b.name),
                ProcessSort::Arguments => a.command.cmp(&b.command),
                ProcessSort::Threads => a.threads().cmp(&b.threads()),
                ProcessSort::Owner => a.owner.cmp(&b.owner),
            };
            if self.process_descending {
                sort.reverse()
            } else {
                sort
            }
        });
        ui.add_space(12.);
        panel_icon(
            ui,
            tr("Procesos activos", "Active processes"),
            Icon::Processes,
            blue(),
            |ui| {
                let table_width = ui.available_width();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(trf!(
                            "{} procesos  ·  Rojo desde 3% de CPU",
                            "{} processes  ·  Red at 3% CPU",
                            rows.len()
                        ))
                        .color(muted())
                        .size(12.),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(if self.process_descending {
                                "↓"
                            } else {
                                "↑"
                            })
                            .color(teal())
                            .size(13.),
                        );
                        ui.label(
                            egui::RichText::new(sort_label(self.process_sort))
                                .color(muted())
                                .size(12.),
                        );
                    });
                });
                if rows.is_empty() {
                    ui.label(tr(
                        "No hay procesos que coincidan con el filtro.",
                        "No matching processes.",
                    ));
                }
                process_header(ui, table_width, true);
                let scale = ProcessScale::new(&rows, self.system.total_memory());
                // Preserve the scroll extent without constructing widgets for offscreen rows.
                let stride = process_height(true) + ui.spacing().item_spacing.y;
                let top = ui.cursor().top();
                let start =
                    (((ui.clip_rect().top() - top) / stride).floor() as usize).min(rows.len());
                let end = (((ui.clip_rect().bottom() - top) / stride).ceil() as usize)
                    .clamp(start, rows.len());
                ui.add_space(start as f32 * stride);
                for row in &rows[start..end] {
                    ui.push_id(row.pid, |ui| {
                        if process_row(
                            ui,
                            row,
                            true,
                            self.selected_process == Some(row.identity()),
                            scale,
                            self.process_history.get(&row.identity()),
                        ) {
                            self.selected_process = Some(row.identity());
                            self.confirm = None;
                            self.process_drawer_open = true;
                            self.drawer_opened_at = Some(Instant::now());
                        }
                    });
                }
                ui.add_space((rows.len() - end) as f32 * stride);
            },
        );
    }
}

#[derive(Clone, Copy)]
pub(super) struct ProcessScale {
    pub(super) cpu: f32,
    pub(super) memory: u64,
    total: u64,
}
impl ProcessScale {
    pub(super) fn new(rows: &[&ProcessRow], total: u64) -> Self {
        Self::from_iter(rows.iter().copied(), total)
    }
    pub(super) fn from_iter<'a>(rows: impl Iterator<Item = &'a ProcessRow>, total: u64) -> Self {
        let limit = settings::current().ram_limit;
        let memory = if limit == 0 {
            rows.map(|p| p.memory).max().unwrap_or(1)
        } else {
            total / 100 * limit as u64
        };
        Self {
            cpu: 3.,
            memory: memory.max(1),
            total: total.max(1),
        }
    }
}

pub(super) fn process_header(ui: &mut egui::Ui, width: f32, full: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 24.), egui::Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let header = |x: f32, label: &str, color| {
        ui.painter().text(
            r.left_center() + Vec2::new(x * width, 0.),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(12.),
            color,
        )
    };
    header(0.01, tr("Programa  /  PID", "App  /  PID"), muted());
    if full {
        header(0.31, tr("Usuario", "User"), muted());
        header(0.45, tr("Hilos", "Threads"), purple());
    } else {
        header(0.31, tr("Actividad de CPU", "CPU activity"), muted());
    }
    header(0.56, "CPU", secondary());
    header(0.79, tr("Memoria", "Memory"), secondary());
}

fn process_height(full: bool) -> f32 {
    if settings::current().compact {
        40.
    } else if full {
        55.
    } else {
        46.
    }
}
pub(super) fn process_row(
    ui: &mut egui::Ui,
    row: &ProcessRow,
    full: bool,
    selected: bool,
    scale: ProcessScale,
    history: Option<&VecDeque<(f32, f32)>>,
) -> bool {
    let w = ui.available_width();
    let (r, resp) =
        ui.allocate_exact_size(Vec2::new(w, process_height(full)), egui::Sense::click());
    if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
        return false;
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.14);
    let p = ui.painter_at(r);
    p.rect_filled(
        r,
        11.,
        if selected {
            with_alpha(tertiary(), 45)
        } else {
            with_alpha(secondary(), (8. + hover * 16.) as u8)
        },
    );
    let center = |x: f32| r.left_center() + Vec2::new(w * x, 0.);
    let colors = [teal(), blue(), purple(), amber(), tertiary()];
    let tint = colors[row.name.bytes().fold(0usize, |n, b| n + b as usize) % colors.len()];
    let badge = Rect::from_center_size(center(0.01) + Vec2::new(16., 0.), Vec2::splat(32.));
    p.rect_filled(badge, 10., with_alpha(tint, 36));
    p.text(
        badge.center(),
        egui::Align2::CENTER_CENTER,
        row.name.chars().next().unwrap_or('?').to_ascii_uppercase(),
        egui::FontId::proportional(17.),
        tint,
    );
    let left = badge.right() + 10.;
    let line = |y, text, size, color| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
        job.wrap =
            egui::text::TextWrapping::truncate_at_width((center(0.30).x - left - 4.).max(1.));
        let galley = p.layout_job(job);
        p.galley(
            Pos2::new(left, r.center().y + y - galley.size().y * 0.5),
            galley,
            color,
        );
    };
    line(-8., row.name.clone(), 14., secondary());
    let detail = if full && !row.command.is_empty() {
        row.command.chars().take(90).collect::<String>()
    } else {
        row.owner.clone()
    };
    line(9., format!("PID {}  ·  {}", row.pid, detail), 11., muted());
    if full {
        p.with_clip_rect(Rect::from_min_max(
            r.min,
            Pos2::new(center(0.44).x, r.bottom()),
        ))
        .text(
            center(0.31),
            egui::Align2::LEFT_CENTER,
            &row.owner,
            egui::FontId::proportional(13.),
            secondary(),
        );
        p.text(
            center(0.45),
            egui::Align2::LEFT_CENTER,
            row.threads(),
            egui::FontId::monospace(13.),
            purple(),
        );
    }
    let delay = ((r.top() - ui.clip_rect().top()) / ui.clip_rect().height().max(1.)).clamp(0., 1.);
    let rise = reveal(ui, 0.06 + 0.24 * delay, 0.48);
    if !full && let Some(samples) = history {
        let count = (w * 0.19 / 6.).floor() as usize;
        let max = samples
            .iter()
            .rev()
            .take(count)
            .map(|s| s.0)
            .fold(5., f32::max);
        for (i, s) in samples.iter().rev().take(count).enumerate() {
            let h = 3. + rise * 25. * s.0 / max;
            let x = center(0.31).x + 6. * (count - 1 - i) as f32;
            p.rect_filled(
                Rect::from_min_size(Pos2::new(x, r.center().y + 13. - h), Vec2::new(4., h)),
                2.,
                with_alpha(heat(s.0 / scale.cpu), (85. + 165. * s.0 / max) as u8),
            );
        }
    }
    for (x, v, text) in [
        (0.56, row.cpu / scale.cpu, format!("{:.1}%", row.cpu)),
        (
            0.79,
            row.memory as f32 / scale.memory as f32,
            bytes(row.memory),
        ),
    ] {
        let color = heat(v);
        let pos = center(x);
        let width = w * 0.19;
        let bar = Rect::from_min_size(pos + Vec2::new(0., 7.), Vec2::new(width, 5.));
        p.rect_filled(bar, 3., with_alpha(color, 30));
        let progress = v.clamp(0., 1.);
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(width * progress * rise, 5.)),
            3.,
            color,
        );
        p.text(
            pos - Vec2::new(0., 6.),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::monospace(14.),
            color,
        );
        if x > 0.7 && width > 140. {
            p.text(
                pos + Vec2::new(width, -6.),
                egui::Align2::RIGHT_CENTER,
                format!("{:.1}%", 100. * row.memory as f32 / scale.total as f32),
                egui::FontId::monospace(12.),
                muted(),
            );
        }
    }
    resp.clicked()
}

fn sort_label(sort: ProcessSort) -> &'static str {
    match sort {
        ProcessSort::Cpu => tr("CPU total", "Total CPU"),
        ProcessSort::Memory => tr("Memoria", "Memory"),
        ProcessSort::Pid => "PID",
        ProcessSort::Name => tr("Programa", "App"),
        ProcessSort::Arguments => tr("Comando", "Command"),
        ProcessSort::Threads => tr("Hilos", "Threads"),
        ProcessSort::Owner => tr("Usuario", "User"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_process_list_has_safe_scales() {
        let scale = ProcessScale::new(&[], 0);
        assert!(scale.cpu > 0. && scale.memory > 0 && scale.total > 0);
    }
}

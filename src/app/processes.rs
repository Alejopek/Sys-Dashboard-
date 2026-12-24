use super::{
    Action, App, Instant, Pos2, ProcessRow, ProcessSort, Rect, Stroke, Vec2, VecDeque, amber, blue,
    bytes, egui, glass_border, glass_strong, heat, muted, process_icons::ProcessIcons,
    process_tree::Category, purple, reveal, secondary, settings, teal, tertiary, tr, with_alpha,
};

const SORTS: [ProcessSort; 7] = [
    ProcessSort::Cpu,
    ProcessSort::Memory,
    ProcessSort::Pid,
    ProcessSort::Name,
    ProcessSort::Arguments,
    ProcessSort::Threads,
    ProcessSort::Owner,
];

use super::{process_columns::Columns, process_groups::Group, process_pills::pill};

fn view_switch(ui: &mut egui::Ui, prefs: &mut settings::Preferences) {
    let (track, _) = ui.allocate_exact_size(Vec2::new(190., 36.), egui::Sense::hover());
    if ui.is_sizing_pass() || !ui.is_rect_visible(track) {
        return;
    }
    let selected = if prefs.grouped {
        2
    } else {
        usize::from(!prefs.tree)
    };
    let id = ui.scope_id().with(egui::IdSalt::new("process-view"));
    let x = if prefs.reduce {
        selected as f32
    } else {
        ui.ctx().animate_value_with_time(id, selected as f32, 0.26)
    };
    let p = ui.painter_at(track);
    p.rect_filled(track, 18., glass_strong());
    let stretch = (x * std::f32::consts::PI).sin().abs() * 8.;
    let knob = Rect::from_center_size(
        track.left_center() + Vec2::new(33. + 62. * x, 0.),
        Vec2::new(60. + stretch, 32.),
    );
    p.rect_filled(knob, 16., tertiary());
    for (i, label) in [
        tr("Árbol", "Tree"),
        tr("Lista", "List"),
        tr("Por app", "By app"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::from_center_size(
            track.left_center() + Vec2::new(33. + 62. * i as f32, 0.),
            Vec2::new(62., 34.),
        );
        let resp = ui
            .interact(r, id.with(egui::IdSalt::new(i)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::RadioButton,
                ui.is_enabled(),
                i == selected,
                label,
            )
        });
        if resp.clicked() {
            prefs.tree = i == 0;
            prefs.grouped = i == 2;
        }
        let hot = resp.hovered() || resp.has_focus();
        let hover = if prefs.reduce {
            u8::from(hot) as f32
        } else {
            ui.ctx().animate_bool_with_time(resp.id, hot, 0.15)
        };
        p.rect_filled(
            r.shrink(2.),
            15.,
            with_alpha(tertiary(), (hover * 38.) as u8),
        );
        p.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.),
            if (i as f32 - x).abs() < 0.48 {
                super::primary()
            } else {
                secondary()
            },
        );
        if i == 2 {
            resp.on_hover_text(tr(
                "Sumar CPU y memoria por aplicación",
                "Combine CPU and memory by application",
            ));
        }
    }
}

/// `hint` receives the width of the field. `rise` is how much the box grows upwards with the focus.
pub(super) fn search_box(
    ui: &mut egui::Ui,
    query: &mut String,
    width: f32,
    rise: f32,
    hint: impl Fn(f32) -> &'static str,
    focus_now: bool,
) -> bool {
    let id = ui.scope_id().with(egui::IdSalt::new("search"));
    let (slot, _) = ui.allocate_exact_size(Vec2::new(width, 36.), egui::Sense::hover());
    if focus_now {
        ui.memory_mut(|m| m.request_focus(id));
    }
    let focus = ui.memory(|m| m.has_focus(id));
    let t = if settings::current().reduce {
        u8::from(focus) as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(id.with(egui::IdSalt::new("focus")), focus, 0.24)
    };
    let t = t * t * (3. - 2. * t);
    let r = slot.with_min_y(slot.top() - rise * t);
    if !ui.is_sizing_pass() && ui.is_rect_visible(r) {
        let p = ui.painter();
        if t > 0. {
            p.rect_filled(
                r.expand(3. * t),
                23.,
                with_alpha(tertiary(), (25. * t) as u8),
            );
        }
        p.rect_filled(r, 20., glass_strong());
        p.rect_stroke(
            r,
            20.,
            Stroke::new(1. + t, glass_border().lerp_to_gamma(tertiary(), t)),
            egui::StrokeKind::Inside,
        );
        let c = r.left_center() + Vec2::new(17., -1.);
        let stroke = Stroke::new(1.6, muted().lerp_to_gamma(tertiary(), t));
        p.circle_stroke(c, 5., stroke);
        p.line_segment([c + Vec2::splat(3.7), c + Vec2::splat(8.)], stroke);
    }
    let field = r.with_min_x(r.left() + 32.).with_max_x(r.right() - 32.);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(field)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let search = child.add_sized(
        field.size().max(Vec2::ZERO),
        egui::TextEdit::singleline(query)
            .id(id)
            .frame(egui::Frame::NONE)
            .hint_text(hint(field.width()))
            .align(egui::Align2::LEFT_CENTER),
    );
    if !query.is_empty() {
        let clear = r.with_min_x(field.right());
        let resp = ui
            .interact(
                clear,
                id.with(egui::IdSalt::new("clear")),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr("Limpiar búsqueda", "Clear search"));
        ui.painter().text(
            clear.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            egui::FontId::proportional(20.),
            if resp.hovered() {
                tertiary()
            } else {
                secondary()
            },
        );
        if resp.clicked() {
            query.clear();
            search.request_focus();
            return true;
        }
    }
    if ui.input(|i| {
        i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|p| r.contains(p))
    }) && ui.rect_contains_pointer(r)
    {
        search.request_focus();
    }
    search.changed()
}

fn toggle_filter(ui: &mut egui::Ui, hidden: &mut usize, bit: usize, label: &str) {
    let mut shown = *hidden & (1 << bit) == 0;
    if ui.checkbox(&mut shown, label).changed() {
        *hidden ^= 1 << bit;
    }
}

impl App {
    fn process_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.prefs;
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            let private = self.prefs.private;
            changed = search_box(
                ui,
                &mut self.process_filter,
                (ui.available_width() - 278.).max(110.),
                13.,
                |width| {
                    if width < 280. {
                        tr("Buscar procesos", "Search processes")
                    } else if private {
                        tr("PID, programa o usuario", "PID, app or user")
                    } else {
                        tr(
                            "PID, programa, comando o usuario",
                            "PID, app, command or user",
                        )
                    }
                },
                std::mem::take(&mut self.search_requested),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = pill(
                    ui,
                    tr("Filtros", "Filters"),
                    self.prefs.process_filters != 0 || self.prefs.process_columns != 0,
                    tertiary(),
                    11,
                );
                egui::Popup::from_toggle_button_response(&button)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .frame(
                        egui::Frame::popup(ui.style())
                            .fill(super::primary())
                            .corner_radius(16.)
                            .inner_margin(12.),
                    )
                    .width(380.)
                    .show(|ui| {
                        ui.set_width(365.);
                        ui.columns(2, |columns| {
                            let ui = &mut columns[0];
                            ui.spacing_mut().item_spacing.y = 6.;
                            ui.strong(tr("Categorías visibles", "Visible categories"));
                            for kind in Category::ALL.into_iter().skip(1) {
                                toggle_filter(
                                    ui,
                                    &mut self.prefs.process_filters,
                                    6 + kind as usize,
                                    kind.label(),
                                );
                            }
                            ui.separator();
                            ui.strong(tr("Ordenar por", "Sort by"));
                            for sort in SORTS {
                                if !self.prefs.private || sort != ProcessSort::Arguments {
                                    toggle_filter(
                                        ui,
                                        &mut self.prefs.process_filters,
                                        sort as usize,
                                        sort_label(sort),
                                    );
                                }
                            }
                            let ui = &mut columns[1];
                            ui.spacing_mut().item_spacing.y = 6.;
                            ui.strong(tr("Datos visibles", "Visible data"));
                            Columns::options(
                                ui,
                                &mut self.prefs.process_columns,
                                self.prefs.private,
                            );
                            if ui.button(tr("Restaurar datos", "Reset data")).clicked() {
                                self.prefs.process_columns = 0;
                            }
                        });
                        ui.separator();
                        if ui
                            .button(tr("Mostrar todos los filtros", "Show all filters"))
                            .clicked()
                        {
                            self.prefs.process_filters = 0;
                        }
                    });
                view_switch(ui, &mut self.prefs);
            });
        });
        if self.prefs.grouped {
            self.prefs.tree = false;
        }
        if self.prefs != before {
            if let Err(e) = self.prefs.save(&mut self.db, self.sound) {
                self.error = Some(e.to_string());
            }
            changed = true;
        }
        let hidden = self.prefs.process_filters;
        if self.process_category != Category::All
            && hidden & (1 << (6 + self.process_category as usize)) != 0
        {
            self.process_category = Category::All;
        }
        let visible = |sort| {
            hidden & (1 << sort as usize) == 0
                && (!self.prefs.private || sort != ProcessSort::Arguments)
        };
        if !visible(self.process_sort) {
            self.process_sort = SORTS
                .into_iter()
                .find(|&s| visible(s))
                .unwrap_or(ProcessSort::Cpu);
            self.process_descending = descending(self.process_sort);
        }
        self.update_process_tree();
        let following = self.followed_process.is_some();
        let open = if self.prefs.reduce {
            u8::from(following) as f32
        } else {
            ui.ctx()
                .animate_bool_with_time(egui::Id::unique("follow-slot"), following, 0.24)
        };
        if open > 0. {
            let t = open * open * (3. - 2. * open);
            let (slot, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 71. * t),
                egui::Sense::hover(),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new().max_rect(slot.translate(Vec2::new(0., 9. - 16. * (1. - t)))),
            );
            child.shrink_clip_rect(slot);
            child.multiply_opacity(t);
            self.followed_bar(&mut child);
        }
        ui.add_space(7.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            for (kind, color) in
                Category::ALL
                    .into_iter()
                    .zip([tertiary(), teal(), blue(), purple()])
            {
                if kind != Category::All && hidden & (1 << (6 + kind as usize)) != 0 {
                    continue;
                }
                let label = format!(
                    "{}  {}",
                    kind.label(),
                    self.process_tree.counts[kind as usize]
                );
                if pill(
                    ui,
                    &label,
                    self.process_category == kind,
                    color,
                    kind as usize,
                )
                .clicked()
                {
                    self.process_category = kind;
                    changed = true;
                }
            }
            if self.prefs.tree && self.process_filter.trim().is_empty() {
                let expand = self.process_tree.has_collapsed_branch();
                if pill(
                    ui,
                    if expand {
                        tr("Expandir", "Expand")
                    } else {
                        tr("Plegar", "Collapse")
                    },
                    false,
                    secondary(),
                    12,
                )
                .clicked()
                {
                    if expand {
                        self.process_tree.expand_all();
                    } else {
                        self.process_tree.collapse_all();
                    }
                    changed = true;
                }
            }
        });
        changed
    }

    fn update_process_tree(&mut self) {
        if self.prefs.grouped {
            self.process_groups.update(&self.process_rows);
            self.process_tree.grouped(
                &self.process_rows,
                &self.process_groups.groups,
                &self.process_filter,
                self.process_category,
                self.process_sort,
                self.process_descending,
            );
            return;
        }
        self.process_tree.update(
            &self.process_rows,
            &self.process_filter,
            self.process_category,
            self.process_sort,
            self.process_descending,
            self.prefs.tree,
        );
    }

    pub(super) fn processes_page(&mut self, ui: &mut egui::Ui) {
        Self::page_title(
            ui,
            tr("Procesos", "Processes"),
            &match self.prefs.shortcuts.get(Action::Search) {
                Some(combo) => {
                    let keys = super::shortcuts::caps(combo).join(" + ");
                    trf!(
                        "{keys} para buscar  ·  Seleccioná un proceso para ver detalles o seguirlo",
                        "{keys} to search  ·  Select a process for details or to follow it"
                    )
                }
                None => tr(
                    "Seleccioná un proceso para ver detalles o seguirlo",
                    "Select a process for details or to follow it",
                )
                .to_owned(),
            },
        );
        let mut changed = self.process_controls(ui);
        ui.add_space(6.);
        egui::Frame::new()
            .fill(glass_strong())
            .stroke(Stroke::new(1., glass_border()))
            .corner_radius(20.)
            .inner_margin(12.)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    for sort in SORTS {
                        if self.prefs.process_filters & (1 << sort as usize) != 0
                            || self.prefs.private && sort == ProcessSort::Arguments
                        {
                            continue;
                        }
                        let active = self.process_sort == sort;
                        let label = match sort {
                            ProcessSort::Cpu => "CPU",
                            ProcessSort::Memory => "RAM",
                            _ => sort_label(sort),
                        };
                        let label = if active {
                            format!(
                                "{} {}",
                                label,
                                if self.process_descending {
                                    "↓"
                                } else {
                                    "↑"
                                }
                            )
                        } else {
                            label.to_owned()
                        };
                        if pill(ui, &label, active, tertiary(), 4 + sort as usize).clicked() {
                            self.process_descending = if active {
                                !self.process_descending
                            } else {
                                descending(sort)
                            };
                            self.process_sort = sort;
                            changed = true;
                        }
                    }
                });
                if changed {
                    self.update_process_tree();
                }
                let columns = Columns::new(
                    self.prefs.process_columns,
                    self.prefs.grouped,
                    self.prefs.private,
                );
                columns.header(ui);
                if changed {
                    self.process_motion = Some(Instant::now());
                }
                let motion = if self.prefs.reduce {
                    1.
                } else {
                    self.process_motion
                        .map_or(1., |at| (at.elapsed().as_secs_f32() / 0.32).min(1.))
                };
                if motion < 1. {
                    ui.ctx().request_repaint();
                }
                if self.process_tree.visible.is_empty() {
                    ui.label(tr(
                        "No hay procesos que coincidan.",
                        "No matching processes.",
                    ));
                    if ui.button(tr("Limpiar filtros", "Clear filters")).clicked() {
                        self.process_motion = Some(Instant::now());
                        self.process_filter.clear();
                        self.process_category = Category::All;
                    }
                    return;
                }
                let scale = ProcessScale::from_peak(
                    self.process_tree.peak_memory,
                    self.system.total_memory(),
                );
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("process-list")
                    .auto_shrink([false, false]);
                if changed {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                let mut toggle = None;
                scroll.show_rows(
                    ui,
                    process_height(true),
                    self.process_tree.visible.len(),
                    |ui, range| {
                        for (rank, i) in range.enumerate() {
                            let entry = self.process_tree.visible[i];
                            let group = (self.prefs.grouped && entry.depth == 0)
                                .then(|| &self.process_groups.groups[entry.index]);
                            let row = &self.process_rows[group.map_or(entry.index, |g| g.root)];
                            let key = row.identity();
                            let summary = group.is_some_and(|g| g.members.len() > 1);
                            ui.push_id((key, summary), |ui| {
                                let t =
                                    ((motion - 0.013 * rank.min(10) as f32) / 0.87).clamp(0., 1.);
                                let ease = 1. - (1. - t).powi(3);
                                if t < 1. {
                                    ui.multiply_opacity(0.45 + 0.55 * ease);
                                }
                                let indent = if self.prefs.tree || self.prefs.grouped {
                                    24. + entry.depth.min(6) as f32 * 9.
                                } else {
                                    0.
                                };
                                let closed = if summary {
                                    !self.process_tree.expanded.contains(&key)
                                } else {
                                    self.process_tree.collapsed.contains(&key)
                                };
                                if (self.prefs.tree || self.prefs.grouped)
                                    && branch(
                                        ui,
                                        indent,
                                        entry.children,
                                        closed,
                                        self.prefs.grouped || self.process_filter.trim().is_empty(),
                                    )
                                {
                                    toggle = Some(key);
                                }
                                let layout = RowLayout {
                                    indent: indent + 15. * (1. - ease),
                                    progress: ease,
                                    columns: if self.prefs.grouped && entry.depth > 0 {
                                        Columns::new(
                                            self.prefs.process_columns,
                                            false,
                                            self.prefs.private,
                                        )
                                    } else {
                                        columns
                                    },
                                    group,
                                    rows: &self.process_rows,
                                };
                                if process_row(
                                    ui,
                                    row,
                                    Some(layout),
                                    self.selected_process == Some(key)
                                        || self.followed_process == Some(key),
                                    scale,
                                    None,
                                    &mut self.process_icons,
                                ) {
                                    if summary {
                                        toggle = Some(key);
                                        return;
                                    }
                                    self.selected_process = Some(key);
                                    self.confirm = None;
                                    self.process_drawer_open = true;
                                    self.drawer_opened_at = Some(Instant::now());
                                }
                            });
                        }
                    },
                );
                if let Some(key) = toggle {
                    let set = if self.prefs.grouped {
                        &mut self.process_tree.expanded
                    } else {
                        &mut self.process_tree.collapsed
                    };
                    if !set.remove(&key) {
                        set.insert(key);
                    }
                    self.process_motion = Some(Instant::now());
                    self.process_tree.invalidate();
                    ui.ctx().request_repaint();
                }
            });
    }
}

fn descending(sort: ProcessSort) -> bool {
    matches!(
        sort,
        ProcessSort::Cpu | ProcessSort::Memory | ProcessSort::Threads
    )
}

fn branch(ui: &mut egui::Ui, indent: f32, children: usize, closed: bool, enabled: bool) -> bool {
    let center = ui.cursor().min + Vec2::new(indent - 10., process_height(true) * 0.5);
    let r = Rect::from_center_size(center, Vec2::new(24., process_height(true)));
    if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
        return false;
    }
    let p = ui.painter();
    if indent > 24. {
        p.line_segment(
            [r.left_top(), r.left_center()],
            Stroke::new(1., glass_border()),
        );
        p.line_segment(
            [r.left_center(), center - Vec2::new(6., 0.)],
            Stroke::new(1., glass_border()),
        );
    }
    if children == 0 {
        return false;
    }
    let resp = ui.interact(
        r,
        ui.scope_id().with(egui::IdSalt::new("branch")),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let open = !closed || !enabled;
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            enabled,
            if open {
                tr("Plegar rama", "Collapse branch")
            } else {
                tr("Expandir rama", "Expand branch")
            },
        )
    });

    let t = if settings::current().reduce {
        u8::from(open) as f32
    } else {
        ui.ctx().animate_bool_with_time(resp.id, open, 0.17)
    };
    let rot = egui::emath::Rot2::from_angle(t * std::f32::consts::FRAC_PI_2);
    p.circle_filled(
        center,
        10.,
        with_alpha(
            teal(),
            if enabled && (resp.hovered() || resp.has_focus()) {
                68
            } else {
                20
            },
        ),
    );
    let points =
        [Vec2::new(-2., -4.), Vec2::new(2., 0.), Vec2::new(-2., 4.)].map(|v| center + rot * v);
    p.line(points.to_vec(), Stroke::new(1.7, teal()));
    enabled
        && resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(trf!(
                "Subprocesos directos · {}",
                "Child processes · {}",
                children
            ))
            .clicked()
}

#[derive(Clone, Copy)]
pub(super) struct ProcessScale {
    pub(super) cpu: f32,
    pub(super) memory: u64,
    pub(super) total: u64,
}
impl ProcessScale {
    pub(super) fn new(rows: &[&ProcessRow], total: u64) -> Self {
        Self::from_iter(rows.iter().copied(), total)
    }
    pub(super) fn from_iter<'a>(rows: impl Iterator<Item = &'a ProcessRow>, total: u64) -> Self {
        Self::from_peak(
            if settings::current().ram_limit == 0 {
                rows.map(|p| p.memory).max().unwrap_or(1)
            } else {
                1
            },
            total,
        )
    }
    fn from_peak(peak: u64, total: u64) -> Self {
        let limit = settings::current().ram_limit;
        let memory = if limit == 0 {
            peak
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
    if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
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
        header(0.38, tr("Usuario", "User"), muted());
        header(0.48, tr("Hilos", "Threads"), purple());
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
pub(super) struct RowLayout<'a> {
    indent: f32,
    columns: Columns,
    group: Option<&'a Group>,
    progress: f32,
    rows: &'a [ProcessRow],
}

pub(super) fn process_row(
    ui: &mut egui::Ui,
    row: &ProcessRow,
    layout: Option<RowLayout<'_>>,
    selected: bool,
    scale: ProcessScale,
    history: Option<&VecDeque<(f32, f32)>>,
    icons: &mut ProcessIcons,
) -> bool {
    let full = layout.is_some();
    let offset = layout.as_ref().map_or(0., |l| l.indent);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, process_height(full)), egui::Sense::hover());
    let resp = ui.interact(
        r.with_min_x(r.left() + offset + 2.),
        ui.scope_id().with(egui::IdSalt::new(row.identity())),
        egui::Sense::click(),
    );
    if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
        return false;
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            ui.is_enabled(),
            selected,
            format!("{} · PID {}", row.name, row.pid),
        )
    });
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = if settings::current().reduce {
        u8::from(resp.hovered() || resp.has_focus()) as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(resp.id, resp.hovered() || resp.has_focus(), 0.14)
    };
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
    let badge = Rect::from_center_size(
        center(0.01) + Vec2::new(16. + offset + 2. * hover, 0.),
        Vec2::splat(32.),
    );
    p.rect_filled(badge, 10., with_alpha(tint, 36));
    if let Some(id) = icons.get(ui.ctx(), row) {
        p.image(
            id,
            badge.shrink(2.),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            egui::Color32::WHITE,
        );
    } else {
        p.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            row.name.chars().next().unwrap_or('?').to_ascii_uppercase(),
            egui::FontId::proportional(17.),
            tint,
        );
    }
    if full {
        let kind = Category::of(row);
        p.circle_filled(
            badge.right_bottom() - Vec2::splat(2.),
            3.5,
            match kind {
                Category::Apps => teal(),
                Category::Services => blue(),
                _ => purple(),
            },
        );
    }
    let resp = resp.on_hover_ui_at_pointer(|ui| {
        ui.label(format!(
            "{} · {} · PID {}",
            row.name,
            Category::of(row).label(),
            row.pid
        ));
    });
    let left = badge.right() + 10.;
    let line = |y, text, size, color| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (r.left()
                + layout
                    .as_ref()
                    .map_or(0.30 * w, |l| l.columns.name_width(w))
                - left
                - 4.)
                .max(1.),
        );
        let galley = p.layout_job(job);
        p.galley(
            Pos2::new(left, r.center().y + y - galley.size().y * 0.5),
            galley,
            color,
        );
    };
    let delay = ((r.top() - ui.clip_rect().top()) / ui.clip_rect().height().max(1.)).clamp(0., 1.);
    let rise = reveal(ui, 0.06 + 0.24 * delay, 0.48);
    if let Some(layout) = &layout {
        let detail = if let Some(g) = layout.group {
            if g.members.len() == 1 {
                tr("1 proceso", "1 process").into()
            } else {
                trf!(
                    "{} procesos · Total",
                    "{} processes · Total",
                    g.members.len()
                )
            }
        } else {
            layout.columns.detail(row)
        };
        line(
            if detail.is_empty() { 0. } else { -8. },
            row.name.clone(),
            14.,
            secondary(),
        );
        if !detail.is_empty() {
            line(9., detail, 11., muted());
        }
        let rise = rise * (0.4 + 0.6 * layout.progress);
        if let Some(g) = layout.group {
            layout
                .columns
                .metrics(ui, r, (row, Some(g)), scale, rise, || {
                    g.threads(layout.rows)
                });
        } else {
            layout
                .columns
                .metrics(ui, r, (row, None), scale, rise, || row.threads());
        }
        return resp.clicked();
    }
    line(-8., row.name.clone(), 14., secondary());
    line(
        9.,
        format!("PID {}  ·  {}", row.pid, row.owner),
        11.,
        muted(),
    );
    if let Some(samples) = history {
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

    #[test]
    #[ignore = "manual process view performance check"]
    fn benchmark_processes() {
        use crate::app::{Page, install_palette, palette};
        let previous = (settings::current(), settings::paused(), palette());
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx);
        app.sound = false;
        app.paused = true;
        app.sample_times.push_back(Instant::now());
        app.page = Page::Processes;
        app.prefs.reduce = true;
        let mut frame = eframe::Frame::_new_kittest();
        let template = ProcessRow {
            pid: 1,
            parent: None,
            started: 1,
            name: "Test app".into(),
            executable: String::new(),
            command: String::new(),
            owner: "user".into(),
            threads: std::cell::OnceCell::from(4),
            cpu: 0.,
            memory: 1024,
            status: String::new(),
            read: 0,
            written: 0,
            runtime: 0,
        };
        for (count, grouped) in [(200, false), (10_000, false), (10_000, true)] {
            app.prefs.grouped = grouped;
            app.prefs.tree = !grouped;
            app.process_rows = (1..=count)
                .map(|pid| ProcessRow {
                    pid,
                    executable: format!("/usr/bin/app-{}", (pid - 1) / 10),
                    parent: (pid > 1).then_some(pid / 2),
                    cpu: ((pid * 17) % 73) as f32,
                    ..template.clone()
                })
                .collect();
            for rebuild in [true, false] {
                let mut times = vec![];
                for i in 0..110 {
                    if rebuild {
                        app.process_tree.invalidate();
                        app.process_groups.invalidate();
                    }
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100., 820.))),
                        ..Default::default()
                    };
                    let start = Instant::now();
                    let mut out = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
                    out.textures_delta.clear();
                    std::hint::black_box(ctx.tessellate(out.shapes, out.pixels_per_point));
                    if i >= 10 {
                        times.push(start.elapsed().as_micros());
                    }
                }
                assert_eq!(
                    app.process_tree.visible.len(),
                    if grouped {
                        count as usize / 10
                    } else {
                        count as usize
                    }
                );
                times.sort_unstable();
                println!(
                    "{count} processes, grouped={grouped}, rebuild={rebuild}, median={} µs, p95={} µs",
                    times[50], times[94]
                );
            }
        }
        settings::activate(previous.0, previous.1);
        settings::record_times(&Default::default());
        install_palette(previous.2, previous.0.palette);
    }
}

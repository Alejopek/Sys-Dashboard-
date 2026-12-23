//! Visible process data is independent of the shortcuts used to sort it.
use super::{
    Color32, Pos2, ProcessRow, ProcessScale, Rect, Vec2, bytes, compact_bytes, egui,
    format_duration, heat, muted, purple, secondary, tr, with_alpha,
};

// Bit positions are part of the persisted settings format. A set preference
// bit toggles the default, so an existing installation can load a zero mask.
const PID: usize = 1;
const COMMAND: usize = 1 << 1;
const OWNER: usize = 1 << 2;
const THREADS: usize = 1 << 3;
const CPU: usize = 1 << 4;
const MEMORY: usize = 1 << 5;
const PERCENT: usize = 1 << 6;
const READ: usize = 1 << 7;
const WRITE: usize = 1 << 8;
const RUNTIME: usize = 1 << 9;
const DEFAULT: usize = PID | COMMAND | OWNER | THREADS | CPU | MEMORY | PERCENT;

// Both representations of memory share one column.
const FIELDS: [(usize, f32); 7] = [
    (OWNER, 64.),
    (THREADS, 53.),
    (CPU, 78.),
    (MEMORY | PERCENT, 92.),
    (READ, 74.),
    (WRITE, 74.),
    (RUNTIME, 71.),
];

#[derive(Clone, Copy)]
pub(super) struct Columns {
    visible: usize,
    grouped: bool,
    weight: f32,
}

impl Columns {
    pub(super) fn new(mask: usize, grouped: bool, private: bool) -> Self {
        let mut visible = DEFAULT ^ mask;
        if private || grouped {
            visible &= !COMMAND;
        }
        if grouped {
            visible &= !PID;
        }
        let weight = FIELDS
            .iter()
            .filter(|(bit, _)| visible & bit != 0)
            .map(|(_, w)| *w)
            .sum();
        Self {
            visible,
            grouped,
            weight,
        }
    }

    pub(super) fn options(ui: &mut egui::Ui, mask: &mut usize, private: bool) {
        for (bit, label) in [
            (PID, tr("PID · número", "PID · number")),
            (COMMAND, tr("Comando · texto", "Command · text")),
            (OWNER, tr("Usuario · texto", "User · text")),
            (THREADS, tr("Hilos · cantidad", "Threads · count")),
            (CPU, "CPU · %"),
            (MEMORY, "RAM · MB / GB"),
            (PERCENT, "RAM · %"),
            (READ, tr("Lectura · bytes", "Read · bytes")),
            (WRITE, tr("Escritura · bytes", "Write · bytes")),
            (RUNTIME, tr("Tiempo activo · h / min", "Uptime · h / min")),
        ] {
            if private && bit == COMMAND {
                continue;
            }
            let mut shown = (DEFAULT ^ *mask) & bit != 0;
            if ui.checkbox(&mut shown, label).changed() {
                *mask ^= bit;
            }
        }
    }

    pub(super) fn detail(self, row: &ProcessRow) -> String {
        let mut detail = if self.visible & PID != 0 {
            format!("PID {}", row.pid)
        } else {
            String::new()
        };
        if self.visible & COMMAND != 0 && !row.command.is_empty() {
            if !detail.is_empty() {
                detail.push_str("  ·  ");
            }
            detail.extend(row.command.chars().take(120));
        }
        detail
    }

    pub(super) fn name_width(self, w: f32) -> f32 {
        if self.weight == 0. {
            return w;
        }
        // Keep the app label readable even on deeply nested rows at minimum size.
        let preferred = (w * 0.39).min(w - self.weight).max(190.);
        preferred.max(w - self.weight * 2.4).min(w * 0.73)
    }

    fn cells(self, r: Rect) -> impl Iterator<Item = (usize, Rect)> {
        let mut x = r.left() + self.name_width(r.width());
        let factor = (r.right() - x - 4.).max(0.) / self.weight.max(1.);
        FIELDS.into_iter().filter_map(move |(bit, weight)| {
            if self.visible & bit == 0 {
                return None;
            }
            let left = x;
            x += factor * weight;
            let cell = Rect::from_min_max(
                Pos2::new(left, r.top()),
                Pos2::new((x - 6.).max(left), r.bottom()),
            );
            Some((bit, cell))
        })
    }

    pub(super) fn header(self, ui: &mut egui::Ui) {
        let (r, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.), egui::Sense::hover());
        if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
            return;
        }
        let name = if self.grouped {
            tr("Aplicación", "Application")
        } else if self.visible & PID != 0 {
            tr("Programa  /  PID", "App  /  PID")
        } else {
            tr("Programa", "App")
        };
        ui.painter().text(
            r.left_center() + Vec2::new(r.width() * 0.01, 0.),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(12.),
            muted(),
        );
        for (bit, cell) in self.cells(r) {
            let label = match bit {
                OWNER => tr("Usuario", "User"),
                THREADS => tr("Hilos", "Threads"),
                CPU => "CPU",
                READ => tr("Lectura", "Read"),
                WRITE => tr("Escritura", "Write"),
                RUNTIME => tr("Activo", "Uptime"),
                _ if self.visible & MEMORY == 0 => "RAM %",
                _ => "RAM",
            };
            let color = match bit {
                THREADS => purple(),
                CPU => secondary(),
                _ => muted(),
            };
            fit(
                ui.painter(),
                cell,
                label,
                egui::FontId::proportional(12.),
                color,
            );
        }
    }

    pub(super) fn metrics(
        self,
        ui: &egui::Ui,
        r: Rect,
        source: (&ProcessRow, Option<&super::process_groups::Group>),
        scale: ProcessScale,
        rise: f32,
        threads: impl FnOnce() -> usize,
    ) {
        if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
            return;
        }
        let p = ui.painter_at(r);
        let (row, group) = source;
        let (cpu_usage, memory, read, written) = group
            .map_or((row.cpu, row.memory, row.read, row.written), |g| {
                (g.cpu, g.memory, g.read, g.written)
            });
        let thread_count = (self.visible & THREADS != 0).then(threads);
        for (bit, cell) in self.cells(r) {
            let w = cell.width();
            if w <= 0. {
                continue;
            }
            if bit == OWNER {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    row.owner.clone(),
                    egui::FontId::proportional(13.),
                    secondary(),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(w);
                let text = p.layout_job(job);
                p.galley(
                    cell.left_center() - Vec2::new(0., text.size().y * 0.5),
                    text,
                    secondary(),
                );
                continue;
            }
            let size = if w < 74. { 12. } else { 14. };
            let mut font = egui::FontId::monospace(size);
            let storage = |value| {
                if w >= 78. {
                    bytes(value)
                } else {
                    compact_bytes(value)
                }
            };
            let mut line = cell;
            let mut color = secondary();
            let text = match bit {
                THREADS => {
                    color = purple();
                    thread_count.unwrap_or_default().to_string()
                }
                READ => storage(read),
                WRITE => storage(written),
                RUNTIME => {
                    if w >= 104. {
                        format_duration(row.runtime)
                    } else if row.runtime >= 86_400 {
                        format!("{}d {:02}h", row.runtime / 86_400, row.runtime / 3600 % 24)
                    } else {
                        format!("{:02}:{:02}", row.runtime / 3600, row.runtime / 60 % 60)
                    }
                }
                _ => {
                    let cpu = bit == CPU;
                    let fraction = if cpu {
                        cpu_usage / scale.cpu
                    } else {
                        memory as f32 / scale.memory as f32
                    };
                    color = heat(fraction);
                    let paired = !cpu && self.visible & MEMORY != 0 && self.visible & PERCENT != 0;
                    let stacked = paired && w < 132.;
                    let bar_y = if stacked {
                        cell.bottom() - 6.
                    } else {
                        cell.center().y + 6.
                    };
                    let bar = Rect::from_min_size(Pos2::new(cell.left(), bar_y), Vec2::new(w, 4.));
                    p.rect_filled(bar, 2., with_alpha(color, 32));
                    p.rect_filled(
                        bar.with_max_x(bar.left() + w * (fraction * rise).clamp(0., 1.)),
                        2.,
                        color,
                    );
                    line = line.translate(Vec2::new(0., -6.));
                    if cpu {
                        format!("{:.1}%", cpu_usage)
                    } else {
                        let pct = || format!("{:.1}%", 100. * memory as f32 / scale.total as f32);
                        if paired {
                            let percent = pct();
                            if stacked {
                                font.size = 12.;
                                line = line.translate(Vec2::new(0., -4.));
                                fit(
                                    &p,
                                    line.translate(Vec2::new(0., 13.)),
                                    &percent,
                                    egui::FontId::monospace(11.),
                                    muted(),
                                );
                            } else {
                                line.max.x -= 49.;
                                p.text(
                                    cell.right_center() - Vec2::new(0., 6.),
                                    egui::Align2::RIGHT_CENTER,
                                    percent,
                                    egui::FontId::monospace(12.),
                                    muted(),
                                );
                            }
                        }
                        if self.visible & MEMORY != 0 {
                            storage(memory)
                        } else {
                            pct()
                        }
                    }
                }
            };
            fit(&p, line, &text, font, color);
        }
    }
}

// Keep numeric units attached to the value when optional columns compete for space.
fn fit(p: &egui::Painter, cell: Rect, text: &str, mut font: egui::FontId, color: Color32) {
    let mut galley = p.layout_no_wrap(text.to_owned(), font.clone(), color);
    if galley.size().x > cell.width() {
        font.size *= (cell.width() - 1.).max(1.) / galley.size().x;
        galley = p.layout_no_wrap(text.to_owned(), font, color);
    }
    p.galley(
        cell.left_center() - Vec2::new(0., galley.size().y * 0.5),
        galley,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fit_at_minimum_window_for_every_combination() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(570., 40.));
        for mask in 0..1024 {
            let columns = Columns::new(mask, false, false);
            let mut edge = columns.name_width(r.width());
            assert!(edge >= 190.);
            for (_, cell) in columns.cells(r) {
                assert!(cell.left() >= edge && cell.right() <= r.right() && cell.width() > 30.);
                edge = cell.right();
            }
        }
    }

    #[test]
    fn hidden_data_is_removed_even_with_saved_preferences() {
        for mask in 0..1024 {
            assert_eq!(Columns::new(mask, false, true).visible & COMMAND, 0);
            assert_eq!(Columns::new(mask, true, false).visible & (PID | COMMAND), 0);
        }
        let selected: Vec<_> = Columns::new(THREADS | READ, false, false)
            .cells(Rect::from_min_size(Pos2::ZERO, Vec2::new(570., 40.)))
            .map(|(bit, _)| bit)
            .collect();
        assert!(!selected.contains(&THREADS) && selected.contains(&READ));
    }
}

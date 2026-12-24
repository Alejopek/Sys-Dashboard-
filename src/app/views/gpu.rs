//! Graphics cards, hidden until requested when there is only integrated graphics.
use super::{
    cpu::{power_card, series},
    stat,
};
use crate::app::{
    App, ChartUnits, Icon, Page, amber, average, blue, bytes, chart, glass_border,
    hardware::gpu::Gpu, heat, muted, paint_glass_surface, panel_icon, primary, purple, reveal,
    secondary, settings, shapes, tertiary, tr, with_alpha,
};
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};

const COLUMNS: usize = 8;
const CELLS: usize = COLUMNS * 5;
/// Shuffled turn-on order, so a light load scatters over the die instead of drawing a line.
const CELL_ORDER: [u8; CELLS] = [
    21, 6, 33, 12, 27, 2, 38, 17, 9, 30, 0, 24, 15, 35, 8, 29, 36, 14, 26, 4, 39, 11, 22, 3, 5, 19,
    37, 28, 1, 31, 16, 34, 25, 10, 32, 7, 20, 13, 23, 18,
];

fn kind(gpu: &Gpu) -> &'static str {
    if gpu.dedicated {
        tr("Dedicada", "Dedicated")
    } else {
        tr("Integrada", "Integrated")
    }
}

impl App {
    /// Offered at the end of the CPU page while the GPU page is hidden.
    pub(super) fn reveal_gpu(&mut self, ui: &mut egui::Ui) {
        let gpu = &self.gpus.cards[0];
        let title = tr("Mostrar la GPU", "Show the GPU");
        let (r, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 68.), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
        if !ui.is_rect_visible(r) {
            return;
        }
        let h = shapes::hover(ui, &resp);
        let c = purple();
        let p = ui.painter();
        p.rect_filled(r, 22., with_alpha(c, (10. + 22. * h) as u8));
        // A dashed outline says there is something here that is not shown yet.
        let mut outline = Vec::new();
        let border = r.shrink(1.);
        for (corner, start) in [
            (border.right_top() + Vec2::new(-21., 21.), 3.),
            (border.right_bottom() + Vec2::new(-21., -21.), 0.),
            (border.left_bottom() + Vec2::new(21., -21.), 1.),
            (border.left_top() + Vec2::new(21., 21.), 2.),
        ] {
            for i in 0..=8 {
                let angle = (start + i as f32 / 8.) * std::f32::consts::FRAC_PI_2;
                outline.push(corner + Vec2::angled(angle) * 21.);
            }
        }
        outline.push(outline[0]);
        p.extend(egui::Shape::dashed_line(
            &outline,
            Stroke::new(1.4, with_alpha(c, (90. + 120. * h) as u8)),
            7.,
            5. * (1. - h) + 0.5,
        ));
        shapes::badge(
            p,
            r.left_center() + Vec2::new(38., 0.),
            20.,
            8,
            Icon::Gpu,
            c,
            h,
        );
        let width = r.width() - 150.;
        shapes::fit(
            p,
            r.left_center() + Vec2::new(72., -10.),
            &gpu.name,
            16.,
            secondary(),
            width,
        );
        shapes::fit(
            p,
            r.left_center() + Vec2::new(72., 12.),
            &format!("{}  ·  {title}", kind(gpu)),
            12.,
            muted(),
            width,
        );
        let eye = Rect::from_center_size(
            r.right_center() - Vec2::new(42., 0.),
            Vec2::new(48. + 8. * h, 34.),
        );
        p.rect_filled(eye, 17., with_alpha(c, 30).lerp_to_gamma(c, h));
        crate::app::paint_icon(
            ui,
            Icon::Eye,
            c.lerp_to_gamma(primary(), h),
            Rect::from_center_size(eye.center(), Vec2::splat(22.)),
        );
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.prefs.gpu = true;
            self.save_prefs();
            self.page = Page::Gpu;
        }
    }

    pub(crate) fn gpu_page(&mut self, ui: &mut egui::Ui) {
        let subtitle = match self.gpus.cards.len() {
            0 => tr("Ninguna tarjeta detectada", "No card detected").to_owned(),
            1 => kind(&self.gpus.cards[0]).to_owned(),
            n => trf!("{n} tarjetas", "{n} cards"),
        };
        Self::page_title(ui, "GPU", &subtitle);
        if self.gpus.cards.is_empty() {
            shapes::placeholder(
                ui,
                220.,
                Icon::Gpu,
                tr("Linux no informa ninguna GPU", "Linux reports no GPU"),
            );
            return;
        }
        for i in 0..self.gpus.cards.len() {
            if i > 0 {
                ui.add_space(24.);
            }
            ui.push_id(i, |ui| self.gpu_card(ui, i));
        }
    }

    fn gpu_card(&mut self, ui: &mut egui::Ui, index: usize) {
        self.gpu_hero(ui, index);
        ui.add_space(12.);
        let gpu = &self.gpus.cards[index];
        let live = &gpu.live;
        let missing = || {
            if gpu.asleep {
                tr("Dormida", "Asleep")
            } else {
                tr("N/D", "N/A")
            }
            .to_owned()
        };
        let no_sensor = || {
            if gpu.asleep {
                tr("Para ahorrar energía", "To save power")
            } else {
                tr("Sin sensor", "No sensor")
            }
            .to_owned()
        };
        let mut clock = stat(
            tr("Frecuencia", "Clock"),
            Icon::Chart,
            blue(),
            live.clock.map_or_else(missing, |mhz| {
                if mhz > 0. {
                    format!("{mhz:.0} MHz")
                } else {
                    tr("En reposo", "Idle").to_owned()
                }
            }),
            live.max_clock.map_or_else(
                || tr("Reloj gráfico", "Graphics clock").into(),
                |max| trf!("Hasta  {max:.0} MHz", "Up to  {max:.0} MHz"),
            ),
            live.clock
                .zip(live.max_clock)
                .map_or(-1., |(now, max)| (now / max.max(1.)).min(1.)),
        );
        clock.samples = gpu.clock.iter().copied().collect();
        let mut temperature = stat(
            tr("Temperatura", "Temperature"),
            Icon::Temperature,
            live.temperature
                .map_or(amber(), |t| heat(shapes::warmth(t))),
            live.temperature.map_or_else(missing, settings::temperature),
            match live.temperature {
                None => no_sensor(),
                Some(_) if !gpu.dedicated => {
                    tr("Mismo chip que la CPU", "Same chip as the CPU").into()
                }
                Some(_) => trf!(
                    "Pico  {}",
                    "Peak  {}",
                    settings::temperature(gpu.temperature.iter().copied().fold(0., f32::max))
                ),
            },
            live.temperature.map_or(-1., shapes::warmth),
        );
        temperature.samples = gpu.temperature.iter().copied().collect();
        let shared_counter = !gpu.dedicated && self.cpu_sensors.has_graphics_power();
        let power = if live.watts.is_some() || !shared_counter {
            let mut card = stat(
                tr("Consumo", "Power"),
                Icon::Bolt,
                amber(),
                live.watts
                    .map_or_else(missing, |watts| format!("{watts:.1} W")),
                if live.watts.is_some() {
                    trf!("Media  {:.1} W", "Avg  {:.1} W", average(&gpu.watts))
                } else {
                    no_sensor()
                },
                -1.,
            );
            card.samples = gpu.watts.iter().copied().collect();
            card
        } else {
            power_card(&self.cpu_sensors, None, &gpu.watts)
        };
        let memory = match (live.used_memory, live.total_memory) {
            (Some(used), Some(total)) if total > 0 => stat(
                "VRAM",
                Icon::Memory,
                purple(),
                bytes(used),
                trf!("de {}", "of {}", bytes(total)),
                used as f32 / total as f32,
            ),
            _ if gpu.dedicated => stat("VRAM", Icon::Memory, purple(), missing(), no_sensor(), -1.),
            _ => stat(
                tr("Memoria", "Memory"),
                Icon::Memory,
                purple(),
                tr("Compartida", "Shared").into(),
                tr("Usa la RAM del equipo", "Uses system RAM").into(),
                -1.,
            ),
        };
        if self
            .summary_cards(ui, [clock, temperature, power, memory])
            .is_some()
        {
            self.cpu_sensors.unlock(ui.ctx().clone());
        }
        ui.add_space(16.);
        let gpu = &self.gpus.cards[index];
        ui.columns(2, |cols| {
            panel_icon(
                &mut cols[0],
                tr("Actividad de GPU", "GPU activity"),
                Icon::Gpu,
                purple(),
                |ui| chart(ui, &gpu.usage, "GPU", purple()),
            );
            let ui = &mut cols[1];
            if gpu.watts.is_empty() {
                panel_icon(ui, tr("Frecuencia", "Clock"), Icon::Chart, blue(), |ui| {
                    series(
                        ui,
                        &gpu.clock,
                        tr("Frecuencia", "Clock"),
                        blue(),
                        200.,
                        ChartUnits::Frequency,
                    )
                });
            } else {
                panel_icon(
                    ui,
                    tr("Consumo de GPU", "GPU power"),
                    Icon::Bolt,
                    amber(),
                    |ui| {
                        series(
                            ui,
                            &gpu.watts,
                            tr("Consumo", "Power"),
                            amber(),
                            5.,
                            ChartUnits::Watts,
                        )
                    },
                );
            }
        });
    }

    /// The die lights up with the activity, so the load reads before any number.
    fn gpu_hero(&mut self, ui: &mut egui::Ui, index: usize) {
        let gpu = &self.gpus.cards[index];
        let (r, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 176.), egui::Sense::hover());
        if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
            return;
        }
        let h = shapes::hover(ui, &resp);
        let c = purple();
        paint_glass_surface(ui, r, 26.);
        let p = ui.painter();
        p.rect_filled(r, 26., with_alpha(c, 13));
        let rise = reveal(ui, 0.05, 0.5);
        let usage = gpu.live.usage.unwrap_or(0.) / 100.;
        let level = shapes::settle(ui, resp.id.with(egui::IdSalt::new("load")), usage) * rise;

        let die = Rect::from_center_size(
            Pos2::new(r.left() + 118., r.center().y),
            Vec2::new(176., 124.) + Vec2::splat(4. * h),
        );
        // Pins around the package.
        for i in 0..9 {
            let u = (i as f32 + 0.5) / 9.;
            for (from, dir) in [
                (die.left_top().lerp(die.right_top(), u), Vec2::UP),
                (die.left_bottom().lerp(die.right_bottom(), u), Vec2::DOWN),
            ] {
                p.line_segment(
                    [from, from + dir * (6. + 2. * h)],
                    Stroke::new(4., with_alpha(c, 70)),
                );
            }
        }
        p.rect_filled(die, 20., primary().lerp_to_gamma(c, 0.14));
        p.rect_stroke(
            die,
            20.,
            Stroke::new(1.4, with_alpha(c, 120)),
            egui::StrokeKind::Inside,
        );
        let area = die.shrink(13.);
        let pitch = Vec2::new(area.width() / COLUMNS as f32, area.height() / 5.);
        for (i, order) in CELL_ORDER.into_iter().enumerate() {
            let lit = (level * CELLS as f32 - order as f32).clamp(0., 1.);
            let (x, y) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
            let ripple = if resp.hovered() {
                resp.hover_pos().map_or(0., |at| {
                    let cell = area.min + Vec2::new(x + 0.5, y + 0.5) * pitch;
                    (1. - cell.distance(at) / 60.).max(0.)
                })
            } else {
                0.
            };
            let cell = Rect::from_min_size(area.min + Vec2::new(x, y) * pitch, pitch)
                .shrink(2.2 - 1.6 * ripple);
            p.rect_filled(
                cell,
                5. + 4. * ripple,
                with_alpha(c, (24. + 60. * ripple) as u8).lerp_to_gamma(c, lit),
            );
        }

        let left = die.right() + 28.;
        let dial = r.width() > 560.;
        let right = r.right() - if dial { 156. } else { 20. };
        let p = p.clone();
        shapes::fit(
            &p,
            Pos2::new(left, r.top() + 44.),
            &gpu.name,
            24.,
            secondary(),
            right - left,
        );
        let state = if gpu.asleep {
            tr("Dormida para ahorrar energía", "Asleep to save power").to_owned()
        } else if gpu.estimated {
            tr("Actividad estimada", "Estimated activity").to_owned()
        } else {
            tr("Uso en vivo", "Live usage").to_owned()
        };
        shapes::fit(
            &p,
            Pos2::new(left, r.top() + 72.),
            &state,
            13.,
            muted(),
            right - left,
        );
        let clip = p.with_clip_rect(Rect::from_min_max(
            Pos2::new(left, r.top()),
            Pos2::new(right, r.bottom()),
        ));
        let mut x = left;
        for (icon, text) in [
            (
                if gpu.dedicated { Icon::Gpu } else { Icon::Cpu },
                kind(gpu).to_owned(),
            ),
            (Icon::Terminal, gpu.driver.clone()),
        ] {
            if !text.is_empty() {
                x += shapes::chip(&clip, Pos2::new(x, r.top() + 98.), icon, &text, c) + 7.;
            }
        }
        if dial {
            let center = Pos2::new(r.right() - 88., r.center().y);
            shapes::ticks(&p, center, 58., 48, level, c, h);
            p.text(
                center,
                egui::Align2::CENTER_CENTER,
                gpu.live
                    .usage
                    .map_or("–".into(), |usage| format!("{usage:.0}%")),
                egui::FontId::proportional(28.),
                secondary(),
            );
        }
        if gpu.estimated && !gpu.asleep {
            resp.on_hover_text(tr(
                "Este controlador no informa el uso exacto. SysDash mide cuánto tiempo la GPU no estuvo en reposo (RC6).",
                "This driver does not report exact usage. SysDash measures how long the GPU was out of its idle state (RC6).",
            ));
        }
        // Integrated graphics can go back to being hidden from here.
        if !self.gpus.has_dedicated() && index == 0 {
            let at =
                Rect::from_center_size(Pos2::new(left + 20., r.top() + 148.), Vec2::new(40., 28.));
            let title = tr("Ocultar la GPU", "Hide the GPU");
            let resp = ui
                .interact(
                    at,
                    ui.scope_id().with(egui::IdSalt::new("hide")),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(title);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
            let h = shapes::hover(ui, &resp);
            p.rect_filled(at, 14., with_alpha(secondary(), (18. + 34. * h) as u8));
            p.rect_stroke(
                at,
                14.,
                Stroke::new(1., glass_border()),
                egui::StrokeKind::Inside,
            );
            crate::app::paint_icon(
                ui,
                Icon::EyeOff,
                muted().lerp_to_gamma(tertiary(), h),
                Rect::from_center_size(at.center(), Vec2::splat(19. + 2. * h)),
            );
            if resp.clicked() {
                self.prefs.gpu = false;
                self.save_prefs();
                self.page = Page::Cpu;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cell_lights_up_once() {
        let mut order = CELL_ORDER;
        order.sort_unstable();
        assert!(
            order
                .iter()
                .enumerate()
                .all(|(i, cell)| i == *cell as usize)
        );
    }
}

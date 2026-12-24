//! The machine itself: distribution, uptime, battery and hardware sheet.
use super::{grid_with, tile};
use crate::app::{
    App, Battery, ChartUnits, Color32, Flow, Icon, Page, accent, age, amber, blue, bytes, ceiling,
    draw_chart_with_height, format_duration, glass_strong, hardware::system::SystemInfo, heat,
    muted, paint_glass_surface, panel_icon, purple, reveal, secondary, settings, shapes, spring,
    teal, tertiary, tr, with_alpha,
};
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};
use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, TryRecvError},
    time::Instant,
};

/// Details that are read once, the first time the page opens.
#[derive(Default)]
pub(crate) struct MachineInfo {
    pending: Option<Receiver<SystemInfo>>,
    info: Option<SystemInfo>,
    logo: Option<egui::TextureHandle>,
    ready: Option<Instant>,
}

impl MachineInfo {
    pub(crate) fn info(&self) -> Option<&SystemInfo> {
        self.info.as_ref()
    }

    pub(crate) fn load(&mut self, ctx: &egui::Context) {
        if self.info.is_some() {
            return;
        }
        let pending = self
            .pending
            .get_or_insert_with(|| SystemInfo::collect(ctx.clone()));
        let mut info = match pending.try_recv() {
            Ok(info) => info,
            Err(TryRecvError::Empty) => return,
            // The worker failed. Show the page without its details instead of waiting forever.
            Err(TryRecvError::Disconnected) => SystemInfo::default(),
        };
        self.logo = info
            .logo
            .take()
            .map(|image| ctx.load_texture("distro", image, egui::TextureOptions::LINEAR));
        self.info = Some(info);
        self.pending = None;
        self.ready = Some(Instant::now());
    }

    /// How much of the sheet has faded in since the worker answered.
    fn presence(&self, ctx: &egui::Context) -> f32 {
        let Some(ready) = self.ready else { return 0. };
        if settings::current().reduce {
            return 1.;
        }
        let t = (ready.elapsed().as_secs_f32() / 0.4).min(1.);
        if t < 1. {
            ctx.request_repaint();
        }
        t
    }
}

struct Spec {
    icon: Icon,
    color: Color32,
    title: &'static str,
    value: String,
    detail: String,
    page: Option<Page>,
}

impl App {
    pub(crate) fn system_page(&mut self, ui: &mut egui::Ui) {
        self.system_info.load(ui.ctx());
        let empty = SystemInfo::default();
        let info = self.system_info.info.as_ref().unwrap_or(&empty);
        Self::page_title(
            ui,
            tr("Sistema", "System"),
            if info.host.is_empty() {
                tr("Tu equipo", "Your computer")
            } else {
                &info.host
            },
        );
        let presence = self.system_info.presence(ui.ctx());
        hero(
            ui,
            info,
            self.system_info.logo.as_ref(),
            self.uptime(),
            presence,
        );
        if let Some(battery) = &self.battery {
            ui.add_space(16.);
            battery_panel(ui, battery, &self.battery_history);
        }
        ui.add_space(16.);
        let specs = self.specs(info);
        let mut target = None;
        panel_icon(
            ui,
            tr("Componentes", "Components"),
            Icon::Cpu,
            teal(),
            |ui| {
                let p = ui.painter().clone();
                let ctx = ui.ctx().clone();
                let elapsed = age(ui);
                grid_with(
                    ui,
                    specs.len(),
                    250.,
                    78.,
                    egui::Sense::click(),
                    |i, r, resp| {
                        let spec = &specs[i];
                        let h = shapes::hover_on(&ctx, resp);
                        let t = spring((elapsed - 0.04 * i as f32) / 0.5);
                        let r = r.translate(Vec2::new(0., (1. - t) * 14. - 2. * h));
                        tile(&p, r, spec.color, resp.hovered());
                        shapes::badge(
                            &p,
                            r.left_center() + Vec2::new(36., 0.),
                            20.,
                            [8, 6, 5, 10, 7, 12, 4, 9, 6][i % 9],
                            spec.icon,
                            spec.color,
                            h,
                        );
                        let width = r.width() - 82. - if spec.page.is_some() { 18. } else { 0. };
                        let line = |y, text: &str, size, color| {
                            shapes::fit(&p, r.min + Vec2::new(68., y), text, size, color, width)
                        };
                        line(19., spec.title, 11., spec.color);
                        line(38., &spec.value, 15., secondary());
                        line(58., &spec.detail, 12., muted());
                        if let Some(page) = spec.page {
                            let at = r.right_center() - Vec2::new(20. - 4. * h, 0.);
                            p.add(egui::Shape::line(
                                vec![
                                    at + Vec2::new(-3., -6.),
                                    at + Vec2::new(3., 0.),
                                    at + Vec2::new(-3., 6.),
                                ],
                                Stroke::new(2., with_alpha(spec.color, (110. + 145. * h) as u8)),
                            ));
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, true, spec.title)
                            });
                            if resp
                                .clone()
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                target = Some(page);
                            }
                        }
                        resp.clone()
                            .on_hover_text(format!("{}\n{}", spec.value, spec.detail));
                    },
                );
            },
        );
        if let Some(page) = target {
            self.page = page;
        }
    }

    fn specs(&self, info: &SystemInfo) -> Vec<Spec> {
        let cpus = self.system.cpus();
        let mut specs = vec![
            Spec {
                icon: Icon::Cpu,
                color: teal(),
                title: tr("Procesador", "Processor"),
                value: short_cpu(cpus.first().map_or("", |c| c.brand())),
                detail: trf!(
                    "{} núcleos  ·  {} hilos",
                    "{} cores  ·  {} threads",
                    self.physical_cores,
                    cpus.len()
                ),
                page: Some(Page::Cpu),
            },
            Spec {
                icon: Icon::Memory,
                color: blue(),
                title: tr("Memoria", "Memory"),
                value: bytes(self.system.total_memory()),
                detail: format!("Swap  {}", bytes(self.system.total_swap())),
                page: Some(Page::Memory),
            },
        ];
        for gpu in &self.gpus.cards {
            specs.push(Spec {
                icon: Icon::Gpu,
                color: purple(),
                title: "GPU",
                value: gpu.name.clone(),
                detail: format!(
                    "{}  ·  {}",
                    if gpu.dedicated {
                        tr("Dedicada", "Dedicated")
                    } else {
                        tr("Integrada", "Integrated")
                    },
                    gpu.driver
                ),
                page: self.gpu_visible().then_some(Page::Gpu),
            });
        }
        let mut add = |icon, color, title, value: String, detail: String| {
            if !value.is_empty() {
                specs.push(Spec {
                    icon,
                    color,
                    title,
                    value,
                    detail,
                    page: matches!(icon, Icon::Package).then_some(Page::Apps),
                });
            }
        };
        let (first, rest) = info
            .displays
            .split_first()
            .map_or((String::new(), &[][..]), |(a, b)| (a.clone(), b));
        add(
            Icon::Display,
            amber(),
            tr("Pantalla", "Display"),
            first,
            if rest.is_empty() {
                tr("Conectada", "Connected").into()
            } else {
                rest.join("  ·  ")
            },
        );
        add(
            Icon::Dashboard,
            tertiary(),
            tr("Escritorio", "Desktop"),
            info.desktop.clone(),
            info.session.clone(),
        );
        add(
            Icon::Terminal,
            teal(),
            "Shell",
            info.shell.clone(),
            tr("De inicio de sesión", "Login shell").into(),
        );
        let (manager, others) = info
            .packages
            .split_first()
            .map_or((String::new(), &[][..]), |((name, n), rest)| {
                (format!("{n}  {name}"), rest)
            });
        add(
            Icon::Package,
            blue(),
            tr("Paquetes", "Packages"),
            manager,
            others
                .iter()
                .map(|(name, n)| format!("{n}  {name}"))
                .collect::<Vec<_>>()
                .join("  ·  "),
        );
        add(
            Icon::Layers,
            purple(),
            tr("Placa", "Board"),
            info.board.clone(),
            if info.firmware.is_empty() {
                String::new()
            } else {
                format!("Firmware  {}", info.firmware)
            },
        );
        specs
    }
}

/// Drop the generation and trademark noise that hides the model.
pub(super) fn short_cpu(brand: &str) -> String {
    let brand = brand.split(" @ ").next().unwrap_or_default();
    let brand = brand.split_once("Gen ").map_or(brand, |(_, name)| name);
    let name = brand
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace(" CPU", "")
        .replace(" Processor", "");
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hero(
    ui: &mut egui::Ui,
    info: &SystemInfo,
    logo: Option<&egui::TextureHandle>,
    uptime: u64,
    presence: f32,
) {
    let (r, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 196.), egui::Sense::hover());
    if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
        return;
    }
    let brand = info.brand.unwrap_or(tertiary());
    let tint = tertiary().lerp_to_gamma(brand, presence);
    paint_glass_surface(ui, r, 28.);
    let h = shapes::hover(ui, &resp);
    let grow = spring(age(ui) / 0.6);
    let p = ui.painter().clone();
    p.rect_filled(r, 28., with_alpha(tint, 14));

    // Two counter-rotating cookies hold the distribution logo.
    let center = Pos2::new(r.left() + 104., r.center().y);
    let turn = (1. - grow) * 1.2 + h * 0.4;
    shapes::cookie(
        &p,
        center,
        78. * grow + 3. * h,
        12,
        -turn,
        with_alpha(tint, 22),
        with_alpha(tint, 40),
    );
    shapes::cookie(
        &p,
        center,
        64. * grow + 2. * h,
        8,
        turn,
        glass_strong(),
        with_alpha(tint, 120),
    );
    let mut ink = p.clone();
    ink.multiply_opacity(presence);
    if let Some(logo) = logo {
        let size = logo.size_vec2();
        let fit = (72. + 6. * h) * grow / size.max_elem().max(1.);
        ink.image(
            logo.id(),
            Rect::from_center_size(center, size * fit),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            Color32::WHITE,
        );
    } else {
        // Without artwork, the initial still identifies the system.
        ink.text(
            center,
            egui::Align2::CENTER_CENTER,
            info.distro.chars().next().unwrap_or('L'),
            egui::FontId::proportional(54.),
            tint,
        );
    }

    let left = r.left() + 206.;
    let right = r.right() - 178.;
    let width = right - left;
    shapes::fit(
        &ink,
        Pos2::new(left, r.top() + 52.),
        &info.distro,
        30.,
        secondary(),
        width,
    );
    shapes::fit(
        &ink,
        Pos2::new(left, r.top() + 84.),
        &info.machine,
        14.,
        muted(),
        width,
    );
    // Chips wrap to a second line in the smallest window.
    let mut at = Pos2::new(left, r.top() + 106.);
    for (icon, text) in [
        (Icon::Layers, &info.kernel),
        (Icon::Cpu, &info.arch),
        (
            if info.laptop {
                Icon::System
            } else {
                Icon::Display
            },
            &info.session,
        ),
    ] {
        if text.is_empty() {
            continue;
        }
        let needed = ink
            .layout_no_wrap(text.clone(), egui::FontId::proportional(12.), muted())
            .size()
            .x
            + 36.;
        if at.x > left && at.x + needed > right {
            at = Pos2::new(left, at.y + 32.);
        }
        let clip = ink.with_clip_rect(r.with_max_x(right));
        at.x += shapes::chip(&clip, at, icon, text, tint) + 7.;
    }

    // One lap is a day. Completed days count in the middle.
    let dial = Pos2::new(r.right() - 94., r.center().y);
    let c = teal();
    let lap = (uptime % 86_400) as f32 / 86_400.;
    shapes::ticks(&p, dial, 68., 24, lap * reveal(ui, 0.1, 0.7), c, h);
    let (days, hours, minutes) = (uptime / 86_400, uptime / 3600 % 24, uptime / 60 % 60);
    let (main, minor) = if days > 0 {
        (format!("{days}d"), format!("{hours}h {minutes:02}m"))
    } else {
        (format!("{hours}h"), format!("{minutes:02}m"))
    };
    crate::app::paint_icon(
        ui,
        Icon::Clock,
        c,
        Rect::from_center_size(dial - Vec2::new(0., 29.), Vec2::splat(17.)),
    );
    for (y, text, size, color) in [(0., main, 27., secondary()), (24., minor, 13., muted())] {
        p.text(
            dial + Vec2::new(0., y),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size),
            color,
        );
    }
    ui.interact(
        Rect::from_center_size(dial, Vec2::splat(140.)),
        resp.id.with(egui::IdSalt::new("uptime")),
        egui::Sense::hover(),
    )
    .on_hover_text(trf!(
        "Encendido hace {}\nCada vuelta es un día",
        "Up for {}\nEach lap is one day",
        format_duration(uptime)
    ));
}

/// A charge reads backwards from a load: green when full, red when empty.
fn charge_color(percent: f32) -> Color32 {
    heat(1. - (percent / 60.).min(1.))
}

fn battery_panel(ui: &mut egui::Ui, battery: &Battery, history: &VecDeque<f32>) {
    panel_icon(ui, tr("Batería", "Battery"), Icon::Battery, amber(), |ui| {
        let (r, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 154.), egui::Sense::hover());
        if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
            return;
        }
        let h = shapes::hover(ui, &resp);
        let p = ui.painter().clone();
        let c = charge_color(battery.percent);
        let rise = reveal(ui, 0.08, 0.6);
        let entrance = age(ui).min(1.2);

        let shell = Rect::from_min_size(r.min + Vec2::new(2., 4.), Vec2::new(184., 88.));
        let nub =
            Rect::from_center_size(shell.right_center() + Vec2::new(6., 0.), Vec2::new(7., 30.));
        p.rect_filled(nub, 3.5, with_alpha(c, 130));
        p.rect_filled(shell, 26., with_alpha(c, 18));
        p.rect_stroke(
            shell,
            26.,
            Stroke::new(2., with_alpha(c, 130)),
            egui::StrokeKind::Inside,
        );
        let level = shapes::settle(
            ui,
            resp.id.with(egui::IdSalt::new("charge")),
            battery.percent / 100.,
        );
        // The surface sloshes on entrance and hover, then rests.
        let phase = entrance * 5. + h * 3.;
        p.add(shapes::liquid_fill(
            shell.shrink(6.),
            20.,
            level * rise,
            phase,
            false,
            with_alpha(c, 200),
        ));
        let ink = |x: f32| {
            // Dark or light text, depending on whether the liquid is behind it.
            if x < shell.left() + 6. + (shell.width() - 12.) * level * rise {
                accent(0x12181a, 0xffffff)
            } else {
                secondary()
            }
        };
        let charging = battery.flow == Flow::Charging;
        let text_x = shell.center().x + if charging { 12. } else { 0. };
        p.text(
            Pos2::new(text_x, shell.center().y),
            egui::Align2::CENTER_CENTER,
            format!("{:.0}%", battery.percent),
            egui::FontId::proportional(32.),
            ink(text_x),
        );
        if charging {
            let at = Pos2::new(shell.left() + 36., shell.center().y);
            crate::app::paint_icon(
                ui,
                Icon::Bolt,
                ink(at.x),
                Rect::from_center_size(at, Vec2::splat(30. + 4. * h)),
            );
        }

        let x = shell.right() + 34.;
        let column = 148.;
        let (watts, state, tone) = match battery.flow {
            Flow::Charging => (battery.watts, tr("Entrando", "Charging"), teal()),
            Flow::Discharging => (battery.watts, tr("Saliendo", "Draining"), amber()),
            Flow::Idle => (Some(0.), tr("En reposo", "Resting"), muted()),
        };
        if battery.flow != Flow::Idle {
            shapes::flow(
                &p,
                Pos2::new(x + 24., r.top() + 18.),
                charging,
                tone,
                if settings::current().reduce {
                    1.
                } else {
                    1. + entrance * 2.5 + h * 3.
                },
            );
        }
        p.text(
            Pos2::new(
                x + if battery.flow == Flow::Idle { 0. } else { 62. },
                r.top() + 18.,
            ),
            egui::Align2::LEFT_CENTER,
            state,
            egui::FontId::proportional(13.),
            tone,
        );
        p.text(
            Pos2::new(x, r.top() + 52.),
            egui::Align2::LEFT_CENTER,
            watts.map_or(tr("N/D", "N/A").into(), |w| format!("{w:.1} W")),
            egui::FontId::proportional(32.),
            secondary(),
        );
        if let Some(minutes) = battery.minutes {
            crate::app::paint_icon(
                ui,
                Icon::Clock,
                muted(),
                Rect::from_center_size(Pos2::new(x + 8., r.top() + 82.), Vec2::splat(15.)),
            );
            let time = if minutes < 60 {
                format!("{minutes} min")
            } else {
                format!("{}h {:02}m", minutes / 60, minutes % 60)
            };
            shapes::fit(
                &p,
                Pos2::new(x + 22., r.top() + 82.),
                &if charging {
                    trf!("{time} para llenar", "{time} to full")
                } else {
                    trf!("{time} restantes", "{time} left")
                },
                12.,
                muted(),
                column - 22.,
            );
        }

        // Health, capacity and cycles share the bottom line.
        let mut at = Pos2::new(r.left() + 2., r.top() + 110.);
        if let Some(health) = battery.health {
            let bar = Rect::from_min_size(at + Vec2::new(30., 19.), Vec2::new(152., 8.));
            let tone = heat(((1. - health) * 2.).min(1.));
            shapes::badge(&p, at + Vec2::new(13., 14.), 13., 6, Icon::Heart, tone, h);
            p.text(
                at + Vec2::new(31., 7.),
                egui::Align2::LEFT_CENTER,
                trf!("Salud  {:.0}%", "Health  {:.0}%", health * 100.),
                egui::FontId::proportional(12.),
                secondary(),
            );
            p.rect_filled(bar, 4., with_alpha(tone, 40));
            p.rect_filled(
                bar.with_max_x(bar.left() + bar.width() * health * rise),
                4.,
                tone,
            );
            at.x = x;
        }
        if let Some(capacity) = battery.capacity {
            at.x += shapes::chip(
                &p,
                at + Vec2::new(0., 3.),
                Icon::Bolt,
                &format!("{capacity:.1} Wh"),
                amber(),
            ) + 7.;
        }
        if let Some(cycles) = battery.cycles {
            at.x += shapes::chip(
                &p,
                at + Vec2::new(0., 3.),
                Icon::Motion,
                &trf!("{cycles} ciclos", "{cycles} cycles"),
                blue(),
            ) + 7.;
        }

        // The remaining width shows the draw over time.
        let plot = Rect::from_min_max(Pos2::new(x + column + 8., r.top()), r.right_bottom());
        if plot.width() > 190. && history.len() > 1 {
            let plot = plot.with_min_x(plot.left().max(at.x + 6.));
            let values: Vec<_> = history.iter().copied().collect();
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(plot));
            draw_chart_with_height(
                &mut child,
                &[(tr("Potencia", "Power"), &values, tone)],
                ceiling(&values, 5.),
                1,
                ChartUnits::Watts,
                plot.height(),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_names_drop_the_noise() {
        assert_eq!(
            short_cpu("12th Gen Intel(R) Core(TM) i7-1255U"),
            "Intel Core i7-1255U"
        );
        assert_eq!(
            short_cpu("Intel(R) Xeon(R) CPU E5-2680 v4 @ 2.40GHz"),
            "Intel Xeon E5-2680 v4"
        );
        assert_eq!(short_cpu(""), "");
    }

    #[test]
    fn charge_and_load_use_opposite_colors() {
        assert_eq!(charge_color(100.), heat(0.));
        assert_eq!(charge_color(0.), heat(1.));
    }
}

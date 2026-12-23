//! Notification icon, integrated graphics and sensor permissions.
use super::controls::{center, control, label, slot, switch, tile};
use crate::app::{
    App, Icon, amber, blue, hardware::cpu::Access, muted, paint_icon, primary, purple, secondary,
    teal, tertiary, tr, with_alpha,
};
use eframe::egui::{Rect, Stroke, StrokeKind, Ui, Vec2, vec2};

impl App {
    pub(super) fn hardware_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        let p = ui.painter();
        for (i, name) in [
            tr("Sin icono", "No icon"),
            tr("Icono en notificaciones", "Notification icon"),
            tr("Seguir al cerrar", "Stay after closing"),
        ]
        .into_iter()
        .enumerate()
        {
            let a = slot(top, i, 3);
            let c = tertiary();
            let (click, h) = tile(ui, a, name, self.prefs.tray == i, c);
            if click {
                self.prefs.tray = i;
            }
            // A miniature desktop: panel, notification icon and window.
            let screen = a.shrink2(vec2(18., 13.)).with_max_y(a.bottom() - 38.);
            p.rect_filled(screen, 11., with_alpha(secondary(), 17));
            let bar = screen.shrink(5.).with_max_y(screen.top() + 21.);
            p.rect_filled(bar, 8., with_alpha(secondary(), 32));
            p.circle_filled(
                bar.left_center() + vec2(11., 0.),
                3.,
                with_alpha(secondary(), 110),
            );
            for n in 0..2 {
                p.circle_filled(
                    bar.right_center() - vec2(11. + n as f32 * 13., 0.),
                    3.5,
                    with_alpha(secondary(), 90),
                );
            }
            if i > 0 {
                let at = bar.right_center() - vec2(40., 0.);
                p.circle_filled(at, 8. + 2.5 * h, with_alpha(c, 60));
                p.circle_stroke(at, 5.5 + h, Stroke::new(2.4, c));
            }
            let window = Rect::from_center_size(
                screen.center() + vec2(0., 13.),
                vec2(screen.width() * 0.5, screen.height() - 44.) * (1. + 0.05 * h),
            );
            if i == 2 {
                // The window is gone while the icon stays.
                let corners = [
                    window.left_top(),
                    window.right_top(),
                    window.right_bottom(),
                    window.left_bottom(),
                    window.left_top(),
                ];
                p.extend(eframe::egui::Shape::dashed_line(
                    &corners,
                    Stroke::new(1.5, with_alpha(secondary(), 130)),
                    5.,
                    4.,
                ));
            } else {
                p.rect_filled(window, 6., with_alpha(c, 46));
                p.rect_stroke(
                    window,
                    6.,
                    Stroke::new(1.2, with_alpha(c, 130)),
                    StrokeKind::Inside,
                );
                p.rect_filled(
                    Rect::from_center_size(window.center(), vec2(window.width() * 0.6, 3.)),
                    1.5,
                    with_alpha(c, 170),
                );
            }
            center(p, a.center_bottom() - vec2(0., 20.), name, 14., secondary());
        }

        let left = slot(mid, 0, 2);
        if self.gpus.has_dedicated() {
            p.rect_filled(left, 18., with_alpha(purple(), 18));
            paint_icon(
                ui,
                Icon::Gpu,
                purple(),
                Rect::from_center_size(left.left_center() + vec2(32., 0.), Vec2::splat(22.)),
            );
            label(
                p,
                left.left_center() + vec2(60., -10.),
                tr("GPU dedicada", "Dedicated GPU"),
                15.,
                secondary(),
            );
            label(
                p,
                left.left_center() + vec2(60., 11.),
                tr("Siempre visible", "Always visible"),
                12.,
                muted(),
            );
        } else {
            switch(
                ui,
                left,
                Icon::Gpu,
                tr("Mostrar GPU integrada", "Show integrated GPU"),
                tr("Suma su propia sección", "Adds its own section"),
                &mut self.prefs.gpu,
                purple(),
            );
        }

        let right = slot(mid, 1, 2);
        let access = self.cpu_sensors.access;
        let title = tr("Consumo en watts", "Power in watts");
        let detail = match access {
            Access::Ready => tr("Activo hasta reiniciar", "Enabled until reboot"),
            Access::Locked if self.cpu_sensors.denied => {
                tr("Sin permiso  ·  Reintentar", "Denied  ·  Retry")
            }
            Access::Locked => tr("Pide tu contraseña", "Asks for your password"),
            Access::Waiting => tr("Autorizando…", "Authorizing…"),
            Access::Missing => tr("Esta CPU no lo informa", "Not reported by this CPU"),
        };
        let locked = access == Access::Locked;
        let c = amber();
        let h = if locked {
            let (resp, h) = control(ui, right, title, None, c);
            if resp
                .on_hover_text(tr(
                    "Linux reserva este contador al administrador. SysDash le da acceso solo a tu usuario, hasta el próximo reinicio.",
                    "Linux keeps this counter for the administrator. SysDash grants access to your user only, until the next reboot.",
                ))
                .clicked()
            {
                self.cpu_sensors.unlock(ui.ctx().clone());
            }
            h
        } else {
            0.
        };
        p.rect_filled(right, 18., with_alpha(c, (16. + h * 14.) as u8));
        let at = right.left_center() + vec2(32., 0.);
        p.circle_filled(at, 18. + 2. * h, with_alpha(c, 28));
        paint_icon(
            ui,
            Icon::Bolt,
            c,
            Rect::from_center_size(at, Vec2::splat(20. + 3. * h)),
        );
        label(
            p,
            right.left_center() + vec2(60., -10.),
            title,
            15.,
            secondary(),
        );
        label(
            p,
            right.left_center() + vec2(60., 11.),
            detail,
            12.,
            muted(),
        );
        let mark = right.right_center() - vec2(36., 0.);
        if locked {
            p.circle_filled(mark, 17. + 2. * h, with_alpha(c, (34. + 60. * h) as u8));
            paint_icon(
                ui,
                Icon::Lock,
                c,
                Rect::from_center_size(mark, Vec2::splat(19.)),
            );
        } else if access == Access::Ready {
            check(ui, mark, c);
        }

        // What this machine reports, without opening each page.
        p.rect_filled(low, 18., with_alpha(blue(), 13));
        let card = self.gpus.cards.first();
        let watts = |value: bool| if value { 2 } else { u8::from(locked) };
        let sensors = [
            (
                Icon::Temperature,
                "CPU",
                2 * u8::from(self.cpu_sensors.has_temperature()),
                teal(),
            ),
            (Icon::Bolt, "CPU", watts(access == Access::Ready), amber()),
            (
                Icon::Temperature,
                "GPU",
                2 * u8::from(card.is_some_and(|g| {
                    g.has_temperature() || (!g.dedicated && self.cpu_sensors.has_temperature())
                })),
                purple(),
            ),
            (
                Icon::Bolt,
                "GPU",
                match card {
                    Some(g) if g.has_power() => 2,
                    Some(g) if !g.dedicated && self.cpu_sensors.has_graphics_power() => {
                        watts(access == Access::Ready)
                    }
                    _ => 0,
                },
                amber(),
            ),
            (
                Icon::Battery,
                tr("Batería", "Battery"),
                2 * u8::from(self.battery.is_some()),
                blue(),
            ),
        ];
        for (i, (icon, name, state, c)) in sensors.into_iter().enumerate() {
            let a = slot(low.shrink2(vec2(10., 0.)), i, 5);
            let c = if state == 0 { muted() } else { c };
            let at = a.center() - vec2(24., 0.);
            p.circle_filled(at, 18., with_alpha(c, if state == 2 { 44 } else { 18 }));
            paint_icon(ui, icon, c, Rect::from_center_size(at, Vec2::splat(20.)));
            label(p, at + vec2(26., -9.), name, 13., secondary());
            let mark = at + vec2(34., 11.);
            match state {
                2 => check(ui, mark, c),
                1 => paint_icon(
                    ui,
                    Icon::Lock,
                    c,
                    Rect::from_center_size(mark, Vec2::splat(15.)),
                ),
                _ => {
                    p.line_segment(
                        [mark - vec2(5., 0.), mark + vec2(5., 0.)],
                        Stroke::new(2., c),
                    );
                }
            }
            ui.interact(
                a,
                ui.scope_id().with(eframe::egui::IdSalt::new(("sensor", i))),
                eframe::egui::Sense::hover(),
            )
            .on_hover_text(format!(
                "{}  ·  {}",
                match icon {
                    Icon::Bolt => trf!("Consumo de {name}", "{name} power"),
                    Icon::Temperature => trf!("Temperatura de {name}", "{name} temperature"),
                    _ => name.to_owned(),
                },
                match state {
                    2 => tr("Disponible", "Available"),
                    1 => tr("Requiere permiso", "Needs permission"),
                    _ => tr("No disponible", "Unavailable"),
                }
            ));
        }
    }
}

fn check(ui: &Ui, at: eframe::egui::Pos2, c: eframe::egui::Color32) {
    let p = ui.painter();
    p.circle_filled(at, 8., c);
    p.add(eframe::egui::Shape::line(
        vec![at + vec2(-3.5, 0.), at + vec2(-1., 3.), at + vec2(4., -3.)],
        Stroke::new(1.8, primary()),
    ));
}

//! Notification icon, integrated graphics and sensor permissions.
use super::controls::{animate, control, knob, label, slot, switch, tile};
use crate::app::{
    App, Cue, Icon, amber, autostart, blue, hardware::cpu::Access, muted, paint_icon, primary,
    purple, secondary, teal, tertiary, tr, with_alpha,
};
use eframe::egui::{Rect, Stroke, StrokeKind, Ui, Vec2, vec2};

impl App {
    pub(super) fn hardware_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        let p = ui.painter();
        label(
            p,
            top.min + vec2(0., 16.),
            tr("En segundo plano", "In the background"),
            17.,
            secondary(),
        );
        let tiles = top.with_min_y(top.top() + 44.);
        // Above the choice it depends on.
        self.autostart_pill(ui, slot(top.with_max_y(top.top() + 34.), 2, 3));
        let quits = tr("Cierra del todo", "Closing quits");
        for (i, (name, detail)) in [
            (tr("Sin icono", "No icon"), quits),
            (tr("Con la ventana", "With window"), quits),
            (
                tr("Seguir al cerrar", "Stay on close"),
                tr("Sigue registrando", "Keeps recording"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let a = slot(tiles, i, 3);
            let c = tertiary();
            let selected = self.prefs.tray == i;
            let title = trf!("{name}: {detail}", "{name}: {detail}");
            let (click, h) = tile(ui, a, &title, selected, c);
            if click {
                self.prefs.tray = i;
                if i < 2 {
                    self.set_autostart(false);
                }
            }
            label(
                p,
                a.left_center() + vec2(18., -10.),
                name,
                14.,
                if selected { c } else { secondary() },
            );
            label(p, a.left_center() + vec2(18., 11.), detail, 12., muted());
            // A miniature desktop: panel, notification icon and window.
            let screen = Rect::from_center_size(a.right_center() - vec2(47., 0.), vec2(62., 64.));
            p.rect_filled(screen, 10., with_alpha(secondary(), 17));
            let bar = screen.shrink(4.).with_max_y(screen.top() + 18.);
            p.rect_filled(bar, 7., with_alpha(secondary(), 32));
            p.circle_filled(
                bar.left_center() + vec2(9., 0.),
                2.5,
                with_alpha(secondary(), 110),
            );
            if i > 0 {
                let at = bar.right_center() - vec2(10., 0.);
                p.circle_filled(at, 6.5 + 2. * h, with_alpha(c, 60));
                p.circle_stroke(at, 4. + h, Stroke::new(2., c));
            }
            let window = Rect::from_center_size(
                screen.center() + vec2(0., 9.),
                vec2(38., 28.) * (1. + 0.06 * h),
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

    /// Starting with the session leaves only the icon, so it needs the option that stays.
    fn autostart_pill(&mut self, ui: &Ui, r: Rect) {
        let c = teal();
        let title = tr("Iniciar con la sesión", "Start at login");
        let (resp, h) = control(ui, r, title, Some(self.autostart), c);
        let t = animate(ui, &resp, self.autostart);
        if resp
            .on_hover_text(tr(
                "Arranca sin ventana y registra CPU y RAM desde el primer minuto.",
                "Starts without a window and records CPU and RAM from the first minute.",
            ))
            .clicked()
        {
            self.set_autostart(!self.autostart);
            if self.autostart {
                self.prefs.tray = 2;
            }
        }
        let p = ui.painter();
        p.rect_filled(r, 17., with_alpha(c, (16. + t * 8. + h * 12.) as u8));
        label(p, r.left_center() + vec2(16., 0.), title, 13.5, secondary());
        knob(p, r.right_center() - vec2(28., 0.), t, c);
    }

    pub(super) fn set_autostart(&mut self, on: bool) {
        if self.autostart == on {
            return;
        }
        match autostart::set(on) {
            Ok(()) => {
                self.autostart = on;
                self.cue = Some(Cue::Switch(on));
            }
            Err(e) => self.error = Some(e.to_string()),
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

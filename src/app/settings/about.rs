//! Version, updates, links and diagnostics.
use super::{
    controls::{center, control, label, outline, slot, switch},
    current,
    glyphs::{self, Glyph},
};
use crate::app::{
    App, Cue, Icon, amber, blue, feedback, muted, primary, purple, secondary, shapes, spring, teal,
    tertiary, theme, tr,
    updates::{self, PACKAGE, REPOSITORY, Status, VERSION},
    with_alpha,
};
use eframe::egui::{self, Color32, FontId, IdSalt, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

impl App {
    pub(super) fn about_options(&mut self, ui: &Ui, area: Rect, low: Rect) {
        self.system_info.load(ui.ctx());
        let hero = area.with_max_x(area.left() + (area.width() * 0.42).round());
        self.about_hero(ui, hero);
        let links = area.with_min_x(hero.right() + 10.);
        let height = (links.height() - 10.) / 2.;
        for (i, (glyph, title, detail, c)) in [
            (
                Glyph::Branch,
                tr("Código fuente", "Source code"),
                tr("Abierto en GitHub", "Open on GitHub"),
                tertiary(),
            ),
            (
                Glyph::Bug,
                tr("Reportar un error", "Report a bug"),
                tr("Con tu entorno cargado", "Your setup is filled in"),
                amber(),
            ),
            (
                Glyph::Spark,
                tr("Novedades", "What's new"),
                tr("Últimos cambios", "Latest changes"),
                purple(),
            ),
            (
                Glyph::Package,
                tr("Paquete AUR", "AUR package"),
                tr("Instalación y votos", "Install and vote"),
                blue(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row = Rect::from_min_size(
                links.min + vec2(0., (i / 2) as f32 * (height + 10.)),
                vec2(links.width(), height),
            );
            if link(ui, slot(row, i % 2, 2), glyph, title, detail, c, i == 1) {
                if self.sound {
                    feedback::play(Cue::Open);
                }
                updates::open(match i {
                    0 => REPOSITORY.to_owned(),
                    1 => updates::issue(&self.diagnostics()),
                    2 => format!("{REPOSITORY}/commits/main"),
                    _ => PACKAGE.to_owned(),
                });
            }
        }
        switch(
            ui,
            slot(low, 0, 2),
            Icon::Download,
            tr("Buscar al iniciar", "Check on startup"),
            tr(
                "Consulta la versión en el AUR",
                "Asks the AUR for the version",
            ),
            &mut self.prefs.check_updates,
            teal(),
        );
        self.copy_diagnostics(ui, slot(low, 1, 2));
    }

    fn about_hero(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter();
        let c = tertiary();
        let age = ui.input(|i| i.time) - self.panel.shown_at;
        let enter = if current().reduce {
            1.
        } else {
            spring((age / 0.6) as f32)
        };
        if enter != 1. {
            ui.ctx().request_repaint();
        }
        p.rect_filled(r, 22., with_alpha(c, 15));
        let at = pos2(r.center().x, r.top() + 62.);
        let logo = Rect::from_center_size(at, Vec2::splat(104.));
        let resp = ui.interact(
            logo,
            ui.scope_id().with(IdSalt::new("about-logo")),
            egui::Sense::hover(),
        );
        let h = shapes::hover(ui, &resp);
        // Two scalloped discs roll against each other, like gears.
        let grow = 0.72 + 0.28 * enter;
        shapes::cookie(
            p,
            at,
            (51. + 3. * h) * grow,
            12,
            enter * 0.5 - h * PI / 6.,
            with_alpha(c, 24),
            with_alpha(c, 50),
        );
        shapes::cookie(
            p,
            at,
            42. * grow,
            8,
            -enter * 0.4 + h * PI / 4.,
            if theme::light() {
                Color32::from_rgb(30, 30, 46)
            } else {
                primary()
            },
            with_alpha(c, 120),
        );
        p.image(
            self.logo.id(),
            Rect::from_center_size(at, Vec2::splat(48. * (grow + 0.06 * h))),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        center(p, pos2(at.x, r.top() + 130.), "SysDash", 21., secondary());
        center(
            p,
            pos2(at.x, r.top() + 153.),
            trf!("Versión {VERSION}  ·  ISC", "Version {VERSION}  ·  ISC"),
            13.,
            muted(),
        );
        self.update_button(
            ui,
            Rect::from_min_max(
                pos2(r.left() + 16., r.bottom() - 58.),
                pos2(r.right() - 16., r.bottom() - 14.),
            ),
        );
    }

    /// A vessel that fills while the AUR answers and keeps the color of the answer.
    fn update_button(&mut self, ui: &Ui, r: Rect) {
        let status = self.updates.status.clone();
        let since = self
            .updates
            .changed
            .map_or(9., |at| at.elapsed().as_secs_f32());
        let (text, glyph, c, level) = match &status {
            Status::Idle => (
                tr("Buscar actualizaciones", "Check for updates").to_owned(),
                Glyph::Refresh,
                tertiary(),
                0.,
            ),
            Status::Checking => (
                tr("Consultando el AUR…", "Asking the AUR…").to_owned(),
                Glyph::Refresh,
                tertiary(),
                0.9 * (1. - (-since * 1.6).exp()),
            ),
            Status::Current => (
                tr("Estás al día", "You're up to date").to_owned(),
                Glyph::Check,
                teal(),
                1.,
            ),
            Status::Available(version) => (
                trf!("Ver la versión {version}", "Get version {version}"),
                Glyph::Cloud,
                amber(),
                1.,
            ),
            Status::Failed => (
                tr("Sin respuesta  ·  Reintentar", "No answer  ·  Retry").to_owned(),
                Glyph::Refresh,
                amber(),
                0.,
            ),
        };
        let (resp, h) = control(ui, r, &text, None, c);
        if resp.clicked() {
            match status {
                Status::Available(_) => updates::open(PACKAGE.to_owned()),
                Status::Checking => {}
                _ => {
                    self.updates.check(ui.ctx());
                    ui.ctx().request_repaint();
                }
            }
        }
        let reduce = current().reduce;
        let checking = status == Status::Checking;
        let settling = since < 0.7 && !reduce;
        if (checking && !reduce) || settling {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        // Continue from where the wait left the level.
        let level = if reduce {
            if checking { 0.5 } else { level }
        } else if level == 1. {
            0.6 + 0.4 * (since / 0.35).min(1.)
        } else {
            level
        };
        let p = ui.painter();
        let press = if resp.is_pointer_button_down_on() {
            1.5
        } else {
            0.
        };
        let r = r.shrink(press);
        p.rect_filled(r, 22., with_alpha(c, (26. + 22. * h) as u8));
        if level >= 1. {
            p.rect_filled(r, 22., c.lerp_to_gamma(secondary(), 0.14 * h));
        } else if level > 0.01 {
            p.add(shapes::liquid_fill(
                r,
                22.,
                level,
                if reduce { 0. } else { since * 5. },
                false,
                c.lerp_to_gamma(secondary(), 0.14 * h),
            ));
        }
        let galley = p.layout_no_wrap(text, FontId::proportional(14.), Color32::PLACEHOLDER);
        let width = galley.size().x + 26.;
        let icon_at = pos2(r.center().x - width / 2. + 8., r.center().y);
        // Once full, the text flips to the surface color for contrast.
        let ink = |x: f32| {
            if level > (x - r.left()) / r.width() {
                primary()
            } else {
                c
            }
        };
        let turn = if checking && !reduce {
            since * 0.9
        } else if matches!(status, Status::Current | Status::Available(_)) && !reduce {
            if since < 0.7 {
                ((since - 0.2) / 0.45).clamp(0., 1.)
            } else if glyph_rests_full(glyph) {
                1.
            } else {
                h
            }
        } else if glyph_rests_full(glyph) {
            1.
        } else {
            h
        };
        glyphs::paint(p, glyph, ink(icon_at.x), icon_at, 19., turn);
        let text_at = pos2(icon_at.x + 18., r.center().y - galley.size().y / 2.);
        if checking {
            // Split the label at the surface of the liquid.
            let edge = r.left() + r.width() * level;
            for (clip, color) in [
                (r.with_max_x(edge), primary()),
                (r.with_min_x(edge), secondary()),
            ] {
                p.with_clip_rect(clip.intersect(p.clip_rect())).galley(
                    text_at,
                    galley.clone(),
                    color,
                );
            }
        } else {
            let color = if level > 0.5 { primary() } else { secondary() };
            p.galley(text_at, galley, color);
        }
        // One ripple announces the answer.
        if !checking && settling && self.updates.changed.is_some() {
            let u = since / 0.7;
            outline(
                p,
                r.expand(7. * u),
                22. + 7. * u,
                with_alpha(c, (150. * (1. - u)) as u8),
            );
        }
    }

    fn copy_diagnostics(&mut self, ui: &Ui, r: Rect) {
        let title = tr("Copiar diagnóstico", "Copy diagnostics");
        let c = blue();
        let (resp, h) = control(ui, r, title, None, c);
        let resp = resp.on_hover_ui(|ui| {
            ui.set_max_width(330.);
            ui.label(self.diagnostics());
        });
        let now = ui.input(|i| i.time);
        if resp.clicked() {
            ui.ctx().copy_text(self.diagnostics());
            self.panel.copied = Some(now);
            if self.sound {
                feedback::play(Cue::Enable);
            }
        }
        let done = self
            .panel
            .copied
            .map(|at| (now - at) as f32)
            .filter(|age| *age < 2.);
        if done.is_some() {
            ui.ctx().request_repaint();
        }
        let c = if done.is_some() { teal() } else { c };
        let p = ui.painter();
        p.rect_filled(r, 18., with_alpha(c, (16. + h * 14.) as u8));
        let at = r.left_center() + vec2(32., 0.);
        p.circle_filled(at, 18. + 2. * h, with_alpha(c, 28));
        match done {
            Some(age) if !current().reduce => {
                glyphs::paint(p, Glyph::Check, c, at, 24., (age / 0.3).min(1.));
            }
            Some(_) => glyphs::paint(p, Glyph::Check, c, at, 24., 1.),
            None => glyphs::paint(p, Glyph::Copy, c, at, 22. + 2. * h, h),
        }
        label(
            p,
            r.left_center() + vec2(60., -10.),
            title,
            15.,
            secondary(),
        );
        label(
            p,
            r.left_center() + vec2(60., 11.),
            if done.is_some() {
                tr("Copiado al portapapeles", "Copied to the clipboard")
            } else {
                tr(
                    "Versión, sistema y gráficos",
                    "Version, system and graphics",
                )
            },
            12.,
            muted(),
        );
    }

    /// Only what helps to reproduce a bug. The host name stays out on purpose.
    fn diagnostics(&self) -> String {
        let renderer = if std::env::var_os("SYSDASH_OPENGL").is_some() {
            "OpenGL"
        } else {
            "Vulkan"
        };
        let mut lines = vec![format!("- SysDash {VERSION} ({renderer})")];
        if let Some(info) = self.system_info.info() {
            for (name, value) in [
                ("Distro", info.distro.clone()),
                ("Kernel", format!("{} {}", info.kernel, info.arch)),
                ("Desktop", format!("{} {}", info.desktop, info.session)),
            ] {
                if !value.trim().is_empty() {
                    lines.push(format!("- {name}: {}", value.trim()));
                }
            }
        }
        if let Some(cpu) = self.system.cpus().first() {
            lines.push(format!("- CPU: {}", cpu.brand().trim()));
        }
        for card in &self.gpus.cards {
            lines.push(format!("- GPU: {}", card.name));
        }
        lines.join("\n")
    }
}

/// The check is a finished stroke. The others rest at the start of their gesture.
fn glyph_rests_full(glyph: Glyph) -> bool {
    matches!(glyph, Glyph::Check)
}

fn link(
    ui: &Ui,
    r: Rect,
    glyph: Glyph,
    title: &str,
    detail: &str,
    c: Color32,
    explain: bool,
) -> bool {
    let (resp, h) = control(ui, r, title, None, c);
    let motion = if current().reduce { 0. } else { h };
    let press = if resp.is_pointer_button_down_on() {
        2.
    } else {
        0.
    };
    let p = ui.painter();
    let card = r.shrink(press).translate(vec2(0., -2. * motion));
    p.rect_filled(card, 20., with_alpha(c, (15. + 17. * h) as u8));
    outline(p, card, 20., with_alpha(c, (110. * h) as u8));
    let at = card.min + vec2(34., 34.);
    shapes::cookie(
        p,
        at,
        20. + 2. * motion,
        8,
        motion * TAU / 8.,
        with_alpha(c, (34. + 26. * h) as u8),
        with_alpha(c, (60. + 90. * h) as u8),
    );
    glyphs::paint(p, glyph, c, at, 22., motion);
    // The arrow leaves through the corner, since the link leaves the application.
    let tip = card.right_top() + vec2(-20. + 3. * motion, 20. - 3. * motion);
    let pen = Stroke::new(1.8, with_alpha(c, (110. + 145. * h) as u8));
    p.line_segment([tip - vec2(10., -10.), tip], pen);
    p.line_segment([tip - vec2(8., 0.), tip], pen);
    p.line_segment([tip + vec2(0., 8.), tip], pen);
    let width = card.width() - 28.;
    shapes::fit(
        p,
        card.left_bottom() + vec2(16., -36.),
        title,
        15.,
        secondary(),
        width,
    );
    shapes::fit(
        p,
        card.left_bottom() + vec2(16., -17.),
        detail,
        12.,
        muted(),
        width,
    );
    if explain {
        resp.on_hover_text(tr(
            "Abre un reporte en GitHub con la versión, distro, kernel y gráficos. Podés editarlo antes de publicarlo.",
            "Opens a GitHub issue with the version, distro, kernel and graphics. You can edit it before posting.",
        ))
        .clicked()
    } else {
        resp.clicked()
    }
}

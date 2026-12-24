//! Content for the monitor, appearance, processes and general tabs.
use super::{
    controls::{animate, button, center, control, knob, label, ram_slider, slot, switch, tile},
    gallery::Sheet,
    glyphs::{self, Glyph},
    pages,
};
use crate::app::{
    App, Icon, Page, amber, blue, muted, paint_icon, primary, purple, secondary, teal, tertiary,
    theme, tr, with_alpha,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Ui, Vec2, pos2, vec2};

impl App {
    pub(super) fn monitor_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        let p = ui.painter();
        label(
            p,
            top.min + vec2(0., 16.),
            tr("Frecuencia de actualización", "Refresh rate"),
            17.,
            secondary(),
        );
        let pause = Rect::from_min_size(top.right_top() - vec2(148., 0.), vec2(148., 34.));
        if button(
            ui,
            pause,
            if self.suspended && !self.paused {
                tr("Pausa automática", "Auto-paused")
            } else if self.paused {
                tr("Reanudar", "Resume")
            } else {
                tr("Pausar monitor", "Pause monitoring")
            },
            if self.paused { amber() } else { teal() },
            false,
        ) {
            self.paused = !self.paused;
            ui.ctx().request_repaint();
        }
        // What the chosen rate costs, next to the choice.
        if let Some(own) = self
            .process_rows
            .iter()
            .find(|p| p.pid == std::process::id())
        {
            let galley = p.layout_no_wrap(
                format!("{:.1}%  ·  {} MB", own.cpu, own.memory >> 20),
                FontId::proportional(13.),
                muted(),
            );
            let at = pause.left_center() - vec2(galley.size().x + 16., 0.);
            let logo = Rect::from_center_size(at - vec2(15., 0.), Vec2::splat(20.));
            if theme::light() {
                p.rect_filled(logo.expand(2.), 7., Color32::from_rgb(30, 30, 46));
            }
            p.image(
                self.logo.id(),
                logo,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            let area = Rect::from_min_max(logo.min, pos2(pause.left() - 16., logo.bottom()));
            p.galley(at - vec2(0., galley.size().y / 2.), galley, muted());
            ui.interact(
                area,
                ui.scope_id().with(egui::IdSalt::new("own-usage")),
                egui::Sense::hover(),
            )
            .on_hover_text(tr("Consumo de SysDash", "SysDash usage"));
        }
        for (i, (name, time)) in [
            (tr("Ahorro", "Power saver"), "3 s"),
            ("Normal", "1 s"),
            (tr("Rápida", "Fast"), tr("0,5 s", "0.5 s")),
        ]
        .into_iter()
        .enumerate()
        {
            let a = slot(top.with_min_y(top.top() + 44.), i, 3);
            let c = [blue(), teal(), amber()][i];
            let (click, h) = tile(ui, a, name, self.prefs.rate == i, c);
            if click {
                self.prefs.rate = i;
            }
            label(
                p,
                a.min + vec2(18., 25.),
                name,
                14.,
                if self.prefs.rate == i { c } else { secondary() },
            );
            label(p, a.min + vec2(18., 61.), time, 27., secondary());
            let n = 5 + i * 3;
            for j in 0..n {
                let y = 12. + (j as f32 * 1.83 + h * 2.).sin().abs() * (18. + i as f32 * 8.);
                let at = a.right_center() - vec2(20. + (n - 1 - j) as f32 * 7., 0.);
                p.rect_filled(
                    Rect::from_center_size(at, vec2(4., y)),
                    2.,
                    with_alpha(c, if i == self.prefs.rate { 240 } else { 145 }),
                );
            }
        }
        let tall = mid.union(low);
        let split = tall.left() + tall.width() * 0.33;
        self.pause_tile(ui, tall.with_max_x(split - 5.));
        self.retention_card(ui, tall.with_min_x(split + 5.));
    }

    /// Another window slides over SysDash, whose bars fall asleep when the option is on.
    fn pause_tile(&mut self, ui: &Ui, r: Rect) {
        let c = blue();
        let title = tr("Pausar sin foco", "Pause in background");
        let (resp, h) = control(ui, r, title, Some(self.prefs.auto_pause), c);
        if resp.clicked() {
            self.prefs.auto_pause = !self.prefs.auto_pause;
        }
        let t = animate(ui, &resp, self.prefs.auto_pause);
        let p = ui.painter();
        p.rect_filled(r, 18., with_alpha(c, (14. + 8. * t + 10. * h) as u8));
        let scene = Rect::from_min_max(
            r.min + vec2(18., 16.),
            pos2(r.right() - 18., r.bottom() - 62.),
        );
        let back = Rect::from_min_size(scene.min, scene.size() * vec2(0.74, 0.86));
        p.rect_filled(back, 9., with_alpha(teal(), (46. - 26. * t) as u8));
        for i in 0..6 {
            let tall = [0.4, 0.7, 0.5, 0.85, 0.6, 0.45][i] * back.height() * 0.62;
            let size = vec2(5., tall + (4. - tall) * t);
            let base = pos2(back.left() + 14. + i as f32 * 11., back.bottom() - 10.);
            p.rect_filled(
                Rect::from_min_size(base - vec2(2.5, size.y), size),
                2.,
                teal().lerp_to_gamma(muted(), t),
            );
        }
        let front = Rect::from_min_size(
            scene.max - scene.size() * vec2(0.56, 0.66) - vec2(h * 5., h * 3.),
            scene.size() * vec2(0.56, 0.66),
        );
        p.rect_filled(front, 9., primary().lerp_to_gamma(c, 0.3));
        for i in 0..3 {
            p.circle_filled(
                front.min + vec2(11. + i as f32 * 8., 10.),
                2.,
                with_alpha(secondary(), 170),
            );
        }
        for (i, w) in [0.6, 0.4].into_iter().enumerate() {
            p.rect_filled(
                Rect::from_min_size(
                    front.min + vec2(9., 20. + i as f32 * 9.),
                    vec2(front.width() * w, 4.),
                ),
                2.,
                with_alpha(secondary(), 90),
            );
        }
        if t > 0. {
            let at = back.min + vec2(17., 16.);
            for side in [-1., 1.] {
                p.rect_filled(
                    Rect::from_center_size(at + vec2(side * 3.5, 0.), vec2(3.5, 12.) * t),
                    1.5,
                    secondary(),
                );
            }
        }
        label(
            p,
            pos2(r.left() + 18., r.bottom() - 40.),
            title,
            14.,
            secondary(),
        );
        label(
            p,
            pos2(r.left() + 18., r.bottom() - 21.),
            if self.prefs.auto_pause {
                tr("Activado", "On")
            } else {
                tr("Desactivado", "Off")
            },
            12.,
            muted(),
        );
        knob(p, pos2(r.right() - 40., r.bottom() - 21.), t, c);
    }
    pub(super) fn appearance_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        let p = ui.painter();
        for (i, name) in [tr("Oscuro", "Dark"), tr("Claro", "Light")]
            .into_iter()
            .enumerate()
        {
            let a = slot(top, i, 2);
            let pal = self.scheme_for(self.prefs.palette, i == 1);
            let [green, _, violet, _] =
                crate::app::palette::accents_for(self.prefs.palette, i == 1);
            let (click, h) = tile(ui, a, name, self.light == (i == 1), purple());
            if click {
                self.set_light(ui.ctx(), i == 1, a.center());
            }
            let screen = a
                .shrink2(vec2(15., 12.))
                .with_max_y(a.bottom() - 38.)
                .translate(vec2(0., -h * 3.));
            p.rect_filled(screen, 12., pal.primary);
            let bar = screen.shrink(7.).with_max_x(screen.left() + 44.);
            p.rect_filled(bar, 9., with_alpha(pal.tertiary, 35));
            for n in 0..3 {
                p.circle_filled(
                    bar.center() + vec2(0., (n - 1) as f32 * 18.),
                    4.,
                    pal.tertiary,
                );
            }
            for n in 0..3 {
                let card = slot(screen.shrink(9.).with_min_x(bar.right() + 9.), n, 3);
                p.rect_filled(card, 9., with_alpha(pal.secondary, 23));
                let color = [pal.tertiary, green, violet][n];
                p.circle_filled(card.min + vec2(12., 13.), 4., color);
                p.rect_filled(
                    Rect::from_min_size(card.min + vec2(21., 11.), vec2(card.width() * 0.44, 4.)),
                    2.,
                    with_alpha(pal.secondary, 126),
                );
                for j in 0..7 {
                    let b = slot(card.shrink2(vec2(6., 7.)).expand2(vec2(3., 0.)), j, 7);
                    let y = 9. + ((j + n * 3) as f32 * 1.7 + h).sin().abs() * 19.;
                    p.rect_filled(
                        Rect::from_center_size(b.center_bottom() - vec2(0., y / 2.), vec2(4., y)),
                        2.,
                        color,
                    );
                }
            }
            center(p, a.center_bottom() - vec2(0., 21.), name, 15., secondary());
        }
        switch(
            ui,
            slot(mid, 0, 2),
            Icon::Motion,
            tr("Reducir movimiento", "Reduce motion"),
            tr(
                "Evita rebotes y transiciones",
                "Skip bounce and transitions",
            ),
            &mut self.prefs.reduce,
            purple(),
        );
        switch(
            ui,
            slot(mid, 1, 2),
            Icon::Dashboard,
            tr("Fondo sólido", "Solid background"),
            tr(
                "Oculta el fondo del escritorio",
                "Hide the desktop wallpaper",
            ),
            &mut self.prefs.opaque,
            blue(),
        );
        switch(
            ui,
            slot(low, 0, 2),
            Icon::Sound,
            tr("Sonidos", "Sounds"),
            tr(
                "Al navegar y abrir paneles",
                "When navigating or opening panels",
            ),
            &mut self.sound,
            teal(),
        );
        let r = slot(low, 1, 2);
        let title = tr("Paleta activa", "Active palette");
        let (resp, h) = control(ui, r, title, None, tertiary());
        if resp.clicked() {
            self.show_sheet(ui.ctx(), Sheet::Palettes);
        }
        p.rect_filled(r, 18., with_alpha(tertiary(), (16. + h * 22.) as u8));
        let a = r.left_center();
        label(p, a + vec2(18., -10.), title, 15., secondary());
        label(
            p,
            a + vec2(18., 11.),
            super::gallery::name(self.prefs.palette),
            12.,
            muted(),
        );
        center(
            p,
            r.right_center() - vec2(18. - h * 3., 0.),
            "›",
            23.,
            tertiary(),
        );
        for (i, c) in [tertiary(), teal(), blue(), purple(), amber()]
            .into_iter()
            .enumerate()
        {
            let at = low.right_center() - vec2(48. + i as f32 * 20., 0.);
            p.circle_filled(at, 14., primary());
            p.circle_filled(at, 12., c);
        }
    }
    pub(super) fn process_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        let p = ui.painter();
        for (i, name) in [
            tr("Filas cómodas", "Comfortable rows"),
            tr("Filas compactas", "Compact rows"),
        ]
        .into_iter()
        .enumerate()
        {
            let a = slot(top, i, 2);
            let (click, h) = tile(ui, a, name, self.prefs.compact == (i == 1), amber());
            if click {
                self.prefs.compact = i == 1;
            }
            let n = 3 + i * 2;
            for j in 0..n {
                let y = 80. / n as f32;
                let row = Rect::from_min_size(
                    a.min + vec2(18., 12. + j as f32 * y),
                    vec2(a.width() - 36., y - 3.),
                );
                p.rect_filled(row, 6., with_alpha(secondary(), 14));
                let c = [teal(), amber(), purple(), blue(), tertiary()][j];
                p.circle_filled(row.left_center() + vec2(12., 0.), 4., c);
                p.rect_filled(
                    Rect::from_center_size(row.left_center() + vec2(60., 0.), vec2(64., 4.)),
                    2.,
                    with_alpha(secondary(), 136),
                );
                let width = (row.width() * 0.42) * (1. - j as f32 * 0.15) * (0.8 + h * 0.2);
                p.rect_filled(
                    Rect::from_center_size(
                        row.right_center() - vec2(10. + width / 2., 0.),
                        vec2(width, 5.),
                    ),
                    3.,
                    c,
                );
            }
            center(p, a.center_bottom() - vec2(0., 22.), name, 15., secondary());
        }
        switch(
            ui,
            slot(mid, 0, 2),
            Icon::Lock,
            tr("Ocultar argumentos", "Hide arguments"),
            tr(
                "En búsquedas, filas y detalles",
                "In search, rows and details",
            ),
            &mut self.prefs.private,
            blue(),
        );
        switch(
            ui,
            slot(mid, 1, 2),
            Icon::Shield,
            tr("Solo lectura", "Read-only"),
            tr("Impide terminar procesos", "Prevent ending processes"),
            &mut self.prefs.readonly,
            teal(),
        );
        let left = slot(low, 0, 2);
        if self.prefs.readonly {
            p.rect_filled(left, 18., with_alpha(teal(), 18));
            label(
                p,
                left.left_center() + vec2(18., 0.),
                tr("Acciones bloqueadas", "Actions disabled"),
                15.,
                teal(),
            );
        } else {
            switch(
                ui,
                left,
                Icon::Shield,
                tr("Confirmar al terminar", "Confirm before ending"),
                tr("Segundo clic en 4 segundos", "Click again within 4 seconds"),
                &mut self.prefs.confirm,
                amber(),
            );
        }
        ram_slider(ui, slot(low, 1, 2), &mut self.prefs.ram_limit);
    }
    pub(super) fn general_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        label(
            ui.painter(),
            top.min + vec2(0., 15.),
            tr("Al abrir SysDash", "Startup view"),
            17.,
            secondary(),
        );
        let gpu = self.gpu_visible();
        let pages = pages()
            .into_iter()
            .filter(|(page, ..)| *page != Page::Gpu || gpu);
        let count = pages.clone().count();
        // One size for every name, small enough for the longest one to fit its tile.
        let width = slot(top, 0, count).width() - 8.;
        let size = pages.clone().fold(14_f32, |size, (.., name)| {
            let font = FontId::proportional(14.);
            let text = ui
                .painter()
                .layout_no_wrap(name.to_owned(), font, secondary());
            size.min(14. * width / text.size().x)
        });
        for (i, (page, icon, name)) in pages.enumerate() {
            let a = slot(top.with_min_y(top.top() + 40.), i, count);
            let c = [tertiary(), teal(), purple(), blue(), amber()][i % 5];
            let (click, h) = tile(ui, a, name, self.prefs.start == page.id(), c);
            if click {
                self.prefs.start = page.id();
            }
            paint_icon(
                ui,
                icon,
                c,
                Rect::from_center_size(
                    a.center() - vec2(0., 13. + 3. * h),
                    Vec2::splat(30. + h * 3.),
                ),
            );
            center(
                ui.painter(),
                a.center() + vec2(0., 21.),
                name,
                size,
                secondary(),
            );
        }
        let units = [("°F", self.prefs.fahrenheit), ("Mb/s", self.prefs.bits)];
        match chips(ui, slot(mid, 0, 2), tr("Unidades", "Units"), units, amber()) {
            Some(0) => self.prefs.fahrenheit = !self.prefs.fahrenheit,
            Some(_) => self.prefs.bits = !self.prefs.bits,
            None => {}
        }
        self.shortcut_entry(ui, slot(mid, 1, 2));
        let clock = [
            ("AM/PM", self.prefs.twelve),
            (tr("Segundos", "Seconds"), self.prefs.seconds),
        ];
        match chips(ui, slot(low, 0, 2), tr("Reloj", "Clock"), clock, purple()) {
            Some(0) => self.prefs.twelve = !self.prefs.twelve,
            Some(_) => self.prefs.seconds = !self.prefs.seconds,
            None => {}
        }
        let languages = [
            ("Español", !self.prefs.english),
            ("English", self.prefs.english),
        ];
        if let Some(i) = chips(
            ui,
            slot(low, 1, 2),
            tr("Idioma", "Language"),
            languages,
            blue(),
        ) {
            self.prefs.english = i == 1;
        }
    }

    fn shortcut_entry(&mut self, ui: &Ui, r: Rect) {
        let c = teal();
        let title = tr("Atajos de teclado", "Keyboard shortcuts");
        let (resp, h) = control(ui, r, title, None, c);
        if resp.clicked() {
            self.show_sheet(ui.ctx(), Sheet::Shortcuts);
        }
        let motion = if self.prefs.reduce { 0. } else { h };
        let p = ui.painter();
        p.rect_filled(r, 18., with_alpha(c, (16. + h * 14.) as u8));
        let at = r.left_center() + vec2(32., 0.);
        p.circle_filled(at, 18. + 2. * h, with_alpha(c, 28));
        glyphs::paint(p, Glyph::Keyboard, c, at, 22. + 2. * h, motion);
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
            tr("Elegí tus combinaciones", "Choose your own keys"),
            12.,
            muted(),
        );
        center(p, r.right_center() - vec2(22. - h * 3., 0.), "›", 23., c);
    }
}

/// A titled card with two pills. Returns the clicked one.
fn chips(ui: &Ui, a: Rect, title: &str, choices: [(&str, bool); 2], c: Color32) -> Option<usize> {
    ui.painter().rect_filled(a, 18., with_alpha(c, 14));
    label(
        ui.painter(),
        a.left_center() + vec2(16., 0.),
        title,
        15.,
        secondary(),
    );
    let area = a.shrink2(vec2(10., 17.)).with_min_x(a.left() + 102.);
    let mut clicked = None;
    for (i, (name, selected)) in choices.into_iter().enumerate() {
        let r = slot(area, i, 2);
        let (resp, h) = control(ui, r, name, Some(selected), c);
        if resp.clicked() {
            clicked = Some(i);
        }
        ui.painter().rect_filled(
            r,
            22.,
            if selected {
                c
            } else {
                with_alpha(c, (16. + 24. * h) as u8)
            },
        );
        center(
            ui.painter(),
            r.center(),
            name,
            14.,
            if selected { primary() } else { secondary() },
        );
    }
    clicked
}

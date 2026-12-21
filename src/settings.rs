use super::*;
use egui::{Align2, FontId, Painter, Response, Ui, pos2, vec2};
use std::cell::{Cell, RefCell};

pub fn pages() -> [(Page, Icon, &'static str); 5] {
    [
        (Page::General, Icon::Dashboard, tr("General", "Overview")),
        (Page::Cpu, Icon::Cpu, "CPU"),
        (Page::Memory, Icon::Memory, tr("Memoria", "Memory")),
        (Page::Network, Icon::Network, tr("Red", "Network")),
        (
            Page::Processes,
            Icon::Processes,
            tr("Procesos", "Processes"),
        ),
    ]
}
const RATES: [u64; 3] = [3000, 1000, 500];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub english: bool,
    pub builtin: bool,
    pub ram_limit: usize,
    pub start: usize,
    rate: usize,
    pub auto_pause: bool,
    pub reduce: bool,
    pub compact: bool,
    pub private: bool,
    pub confirm: bool,
    pub readonly: bool,
    pub twelve: bool,
    pub bits: bool,
    fahrenheit: bool,
    pub opaque: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            english: false,
            builtin: false,
            ram_limit: 0,
            start: 0,
            rate: 1,
            auto_pause: false,
            reduce: false,
            compact: false,
            private: false,
            confirm: true,
            readonly: false,
            twelve: false,
            bits: false,
            fahrenheit: false,
            opaque: false,
        }
    }
}
impl Preferences {
    pub fn interval(self) -> u64 {
        RATES[self.rate]
    }
    fn flags(&mut self) -> [(&'static str, &mut bool); 12] {
        [
            ("english", &mut self.english),
            ("builtin", &mut self.builtin),
            ("opaque", &mut self.opaque),
            ("auto_pause", &mut self.auto_pause),
            ("reduce_motion", &mut self.reduce),
            ("compact", &mut self.compact),
            ("private", &mut self.private),
            ("confirm", &mut self.confirm),
            ("readonly", &mut self.readonly),
            ("twelve", &mut self.twelve),
            ("bits", &mut self.bits),
            ("fahrenheit", &mut self.fahrenheit),
        ]
    }
    pub fn load(db: &Connection) -> Self {
        let read = |key: &str| {
            db.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get::<_, u32>(0).map(|n| n as usize)
            })
            .ok()
        };
        let mut p = Self::default();
        if let Some(v) = read("start").filter(|&v| v < pages().len()) {
            p.start = v;
        }
        if let Some(v) = read("rate").filter(|&v| v < RATES.len()) {
            p.rate = v;
        }
        p.ram_limit = read("ram_limit").filter(|&v| v <= 50).unwrap_or(0);
        for (k, v) in p.flags() {
            if let Some(n @ 0..=1) = read(k) {
                *v = n == 1;
            }
        }
        p
    }
    fn save(mut self, db: &mut Connection, sound: bool) -> rusqlite::Result<()> {
        let tx = db.transaction()?;
        let write = |k: &str, n: usize| {
            tx.execute(
                "INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)",
                params![k, n as i64],
            )
        };
        write("ram_limit", self.ram_limit)?;
        write("start", self.start)?;
        write("rate", self.rate)?;
        write("sound", sound as usize)?;
        for (k, v) in self.flags() {
            write(k, *v as usize)?;
        }
        tx.commit()
    }
}
// The same per-UI-thread model as the active Caelestia palette.
thread_local! {
    static PREFS:Cell<Preferences>=Cell::default();
    static PAUSED:Cell<bool>=const{Cell::new(false)};
    static TIMES:RefCell<VecDeque<Instant>>=RefCell::default();
}
pub fn activate(p: Preferences, suspended: bool) {
    PREFS.set(p);
    PAUSED.set(suspended);
}
pub fn current() -> Preferences {
    PREFS.get()
}
pub fn paused() -> bool {
    PAUSED.get()
}
pub fn record_times(times: &VecDeque<Instant>) {
    TIMES.with_borrow_mut(|t| t.clone_from(times));
}
pub fn time_fraction(i: usize, n: usize, interval: u64) -> f32 {
    TIMES.with_borrow(|t| {
        if interval == 1 && n <= t.len() && n > 1 {
            let first = t[t.len() - n];
            let duration = (*t.back().unwrap() - first).as_secs_f32();
            if duration > 0. {
                return (t[t.len() - n + i] - first).as_secs_f32() / duration;
            }
        }
        i as f32 / (n - 1).max(1) as f32
    })
}
pub fn span(n: usize, interval: u64) -> u64 {
    let fallback = n.saturating_sub(1) as u64 * interval;
    if interval != 1 || n < 2 {
        return fallback;
    }
    TIMES.with_borrow(|t| {
        if n <= t.len() {
            t.back()
                .unwrap()
                .duration_since(t[t.len() - n])
                .as_secs_f32()
                .round() as u64
        } else {
            fallback
        }
    })
}
pub fn temperature(t: f32) -> String {
    if current().fahrenheit {
        format!("{:.0} °F", t * 1.8 + 32.)
    } else {
        format!("{t:.0} °C")
    }
}

#[derive(Default)]
pub struct Panel {
    opened: Option<(Pos2, Instant)>,
    closing: Option<Instant>,
    section: usize,
    reset: bool,
    anchor: Option<Pos2>,
}
impl Panel {
    pub fn visible(&self) -> bool {
        self.opened.is_some()
    }
}
fn label(p: &Painter, at: Pos2, text: impl ToString, size: f32, c: Color32) {
    p.text(at, Align2::LEFT_CENTER, text, FontId::proportional(size), c);
}
fn center(p: &Painter, at: Pos2, text: impl ToString, size: f32, c: Color32) {
    p.text(
        at,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(size),
        c,
    );
}
fn outline(p: &Painter, r: Rect, radius: f32, c: Color32) {
    p.rect_stroke(r, radius, Stroke::new(1.5, c), egui::StrokeKind::Inside);
}
fn gear(p: &Painter, at: Pos2, c: Color32, angle: f32) {
    p.circle_stroke(at, 6.3, Stroke::new(3.8, c));
    for i in 0..8 {
        let dir = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4 + angle);
        p.line_segment([at + dir * 6., at + dir * 11.], Stroke::new(3.6, c));
    }
}
fn animate(ui: &Ui, resp: &Response, value: bool) -> f32 {
    if current().reduce {
        value as u8 as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(resp.id.with(egui::IdSalt::new("on")), value, 0.24)
    }
}
fn control(ui: &Ui, r: Rect, title: &str, selected: Option<bool>, c: Color32) -> (Response, f32) {
    let resp = ui
        .interact(
            r,
            ui.scope_id().with(egui::IdSalt::new(title)),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| match selected {
        Some(on) => egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, title),
        None => egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title),
    });
    if resp.has_focus() {
        outline(ui.painter(), r.expand(2.), 16., c);
    }
    let hover = if current().reduce {
        resp.hovered() as u8 as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(resp.id, resp.hovered(), 0.16)
    };
    (resp, hover)
}
fn button(ui: &Ui, r: Rect, title: &str, c: Color32, filled: bool) -> bool {
    let (resp, h) = control(ui, r, title, None, c);
    ui.painter().rect_filled(
        r,
        20.,
        if filled {
            c.lerp_to_gamma(secondary(), h * 0.16)
        } else {
            with_alpha(c, (22. + h * 22.) as u8)
        },
    );
    center(
        ui.painter(),
        r.center(),
        title,
        14.,
        if filled { primary() } else { c },
    );
    resp.clicked()
}
fn slot(r: Rect, i: usize, count: usize) -> Rect {
    let w = (r.width() + 10.) / count as f32;
    Rect::from_min_size(r.min + vec2(w * i as f32, 0.), vec2(w - 10., r.height()))
}
fn tile(ui: &Ui, r: Rect, title: &str, selected: bool, c: Color32) -> (bool, f32) {
    let (resp, h) = control(ui, r, title, Some(selected), c);
    let p = ui.painter();
    p.rect_filled(
        r,
        18.,
        if selected {
            with_alpha(c, 38)
        } else {
            with_alpha(secondary(), (12. + h * 15.) as u8)
        },
    );
    if selected {
        outline(p, r, 18., with_alpha(c, 185));
    }
    (resp.clicked(), h)
}
fn switch(ui: &Ui, r: Rect, icon: Icon, title: &str, desc: &str, value: &mut bool, c: Color32) {
    let (resp, h) = control(ui, r, title, Some(*value), c);
    if resp.clicked() {
        *value = !*value;
    }
    let t = animate(ui, &resp, *value);
    let p = ui.painter();
    p.rect_filled(r, 18., with_alpha(c, (16. + t * 8. + h * 12.) as u8));
    let at = r.left_center() + vec2(32., 0.);
    p.circle_filled(at, 18. + 2. * h, with_alpha(c, 28));
    paint_icon(
        ui,
        icon,
        c,
        Rect::from_center_size(at, Vec2::splat(20. + h * 3.)),
    );
    label(
        p,
        r.left_center() + vec2(60., -10.),
        title,
        15.,
        secondary(),
    );
    label(p, r.left_center() + vec2(60., 11.), desc, 12., muted());
    let at = r.right_center() - vec2(38., 0.);
    let (shift, size) = feedback::squash(t);
    p.rect_filled(
        Rect::from_center_size(at, vec2(44., 24.)),
        12.,
        with_alpha(secondary(), 52).lerp_to_gamma(c, t),
    );
    p.rect_filled(
        Rect::from_center_size(at + vec2(shift, 0.), size),
        12.,
        secondary().lerp_to_gamma(primary(), t),
    );
}
fn ram_slider(ui: &Ui, r: Rect, value: &mut usize) {
    let p = ui.painter();
    p.rect_filled(r, 18., with_alpha(purple(), 16));
    let title = tr("RAM en rojo", "Red RAM threshold");
    label(p, r.min + vec2(18., 21.), title, 15., secondary());
    let track = r
        .shrink2(vec2(23., 0.))
        .with_min_y(r.top() + 34.)
        .with_max_y(r.bottom() - 6.);
    let resp = ui
        .interact(
            track.expand2(vec2(12., 0.)),
            ui.scope_id().with(egui::IdSalt::new("ram_limit")),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if let Some(pos) = resp.interact_pointer_pos() {
        *value = (((pos.x - track.left()) / track.width()).clamp(0., 1.) * 50.).round() as usize;
        resp.request_focus();
    }
    if resp.has_focus() {
        outline(p, r, 18., purple());
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                *value = value.saturating_sub(1);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                *value = (*value + 1).min(50);
            }
        });
    }
    resp.widget_info(|| egui::WidgetInfo::slider(true, *value as f64, title));
    let text = if *value == 0 {
        "Auto".to_owned()
    } else {
        format!("{} %", value)
    };
    p.text(
        r.right_top() + vec2(-18., 21.),
        Align2::RIGHT_CENTER,
        text,
        FontId::proportional(15.),
        purple(),
    );
    for i in 0..100 {
        let pos = |i: usize| track.left_center() + vec2(track.width() * i as f32 / 100., 0.);
        p.line_segment(
            [pos(i), pos(i + 1) + vec2(0.6, 0.)],
            Stroke::new(6., heat(i as f32 / 99.)),
        );
    }
    let knob = track.left_center() + vec2(track.width() * *value as f32 / 50., 0.);
    p.circle_filled(knob, if resp.hovered() { 11. } else { 9. }, secondary());
    p.circle_filled(knob, 5., primary());
    resp.on_hover_text(tr(
        "Porcentaje de RAM total para llegar al rojo. Auto usa el máximo visible.",
        "Share of total RAM that turns red. Auto uses the highest visible usage.",
    ));
}
fn ink(ui: &Ui, r: Rect, origin: Pos2, t: f32, c: Color32) {
    let p = ui.painter().with_clip_rect(ui.ctx().content_rect());
    let travel = (t / 0.58).min(1.);
    let arc = (travel * std::f32::consts::PI).sin();
    let at = origin.lerp(r.center(), travel * travel * (3. - 2. * travel)) - vec2(0., arc * 62.);
    let grow = ((t - 0.52) / 0.48).clamp(0., 1.);
    let s = spring(grow);
    // Droplets pull short necks out of the ink and merge again before it expands.
    if t < 0.58 {
        for i in 0..10 {
            let dir = Vec2::angled(i as f32 * 2.4 + travel);
            let radius = 6. + (i % 4) as f32 * 3.;
            let offset = dir * (arc * (50. + radius * 3.)) - vec2(arc * radius * 4., 0.);
            let neck = (1. - (offset.length() / (40. + arc * 44.)).powi(4)).max(0.);
            if neck > 0. {
                for j in 0..10 {
                    let f = j as f32 / 10.;
                    p.circle_filled(at + offset * f, neck * (radius + 15. * (1. - f).powi(2)), c);
                }
            }
            p.circle_filled(at + offset, radius, c);
        }
    }
    let size = vec2(40. + arc * 76., 40. + arc * 50.) * (1. - s) + r.size() * s;
    let surface = primary().lerp_to_gamma(secondary(), 0.038);
    let shape = Rect::from_center_size(at, size);
    p.rect_filled(shape, 32. + arc * 34., c.lerp_to_gamma(surface, s.min(1.)));
    outline(&p, shape, 32. + arc * 34., with_alpha(c, 48));
}
// The shards start inside the panel and accelerate past its silhouette.
fn burst(ui: &Ui, r: Rect, t: f32) {
    let p = ui.painter().with_clip_rect(ui.ctx().content_rect());
    let c = tertiary();
    let surface = primary().lerp_to_gamma(secondary(), 0.038);
    let collapse = (t / 0.51).min(1.);
    let size =
        r.size() * (1. - collapse.powi(2)) * (1. + 0.06 * (collapse * std::f32::consts::PI).sin());
    let color = surface.lerp_to_gamma(c, collapse * 0.85);
    if collapse < 1. {
        p.rect_filled(
            Rect::from_center_size(r.center(), size),
            32. + collapse * 95.,
            color,
        );
    }
    for i in 0..74 {
        let seed = i as f32 * 2.399963;
        let dir = Vec2::angled(seed);
        let jitter = (seed * 13.7).sin() * 0.5 + 0.5;
        let u = ((t - jitter * 0.16) / 0.84).clamp(0., 1.);
        let travel = 1. - (1. - u).powi(2);
        let edge = (r.width() / dir.x.abs()).min(r.height() / dir.y.abs()) * 0.5;
        let start = edge * (0.18 + 0.6 * (seed * 3.1).cos().abs());
        let at = r.center() + dir * (start + travel * (edge * 0.6 + 130. + jitter * 180.));
        let radius = (6. + jitter * 24.) * (1. - u).powi(2);
        if radius < 0.4 {
            continue;
        }
        let ink = with_alpha(color.lerp_to_gamma(c, travel), (255. * (1. - u)) as u8);
        let tail = dir * radius * (u * std::f32::consts::PI).sin() * 2.3;
        let points = (0..20)
            .map(|j| {
                let angle = j as f32 * std::f32::consts::TAU / 20.;
                let (y, x) = angle.sin_cos();
                at + dir * (radius * x) - tail * (0.5 - 0.5 * x)
                    + dir.rot90() * (radius * y * (0.82 + 0.18 * x))
            })
            .collect();
        p.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
    }
}
impl App {
    fn close_settings(&mut self, ctx: &egui::Context) {
        if self.panel.closing.is_some() {
            return;
        }
        if self.sound {
            feedback::play(Cue::Close);
        }
        if self.prefs.reduce
            || self
                .panel
                .opened
                .is_some_and(|(_, s)| s.elapsed().as_secs_f32() < 0.43)
        {
            self.panel.opened = None;
        } else {
            self.panel.closing = Some(Instant::now());
        }
        ctx.request_repaint();
    }
    fn open_settings(&mut self, at: Pos2) {
        self.panel.opened = Some((
            at,
            Instant::now() - Duration::from_secs(self.prefs.reduce as u64),
        ));
        self.panel.reset = false;
        self.confirm = None;
        if self.sound {
            feedback::play(Cue::Open);
        }
    }
    pub fn settings_button(&mut self, ui: &mut Ui, open: f32) {
        ui.add_space(4.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), egui::Sense::hover());
        let c = if self.suspended { amber() } else { tertiary() };
        let (resp, h) = control(ui, r, tr("Configuración", "Settings"), None, c);
        let p = ui.painter();
        p.rect_filled(r, 18., with_alpha(c, (15. + h * 26.) as u8));
        let at = r.right_center() - vec2(30. - 6. * open, 0.);
        self.panel.anchor = Some(at);
        gear(p, at, c, h * 1.1);
        if self.suspended {
            p.circle_filled(at + vec2(11., -10.), 4., c);
        }
        if open > 0.55 {
            label(
                p,
                r.left_center() + vec2(9., 0.),
                if self.suspended {
                    tr("En pausa", "Paused")
                } else {
                    tr("Configuración", "Settings")
                },
                14.,
                secondary(),
            );
        }
        if resp
            .on_hover_text(tr("Configuración  ·  Ctrl + ,", "Settings  ·  Ctrl + ,"))
            .clicked()
        {
            self.open_settings(at);
        }
    }
    pub fn settings_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Comma)) {
            if self.panel.visible() {
                self.close_settings(ctx);
            } else {
                self.open_settings(self.panel.anchor.unwrap_or(ctx.content_rect().center()));
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::P)) {
            self.paused = !self.paused;
        }
    }
    pub fn show_settings(&mut self, ctx: &egui::Context) {
        let Some((origin, start)) = self.panel.opened else {
            return;
        };
        let t = if self.prefs.reduce {
            1.
        } else {
            (start.elapsed().as_secs_f32() / 0.67).min(1.)
        };
        if t < 1. {
            ctx.request_repaint();
        }
        let exit = self.panel.closing.map(|s| s.elapsed().as_secs_f32() / 0.52);
        if let Some(u) = exit {
            ctx.request_repaint();
            if u >= 1. {
                self.panel.opened = None;
                self.panel.closing = None;
                return;
            }
        }
        let before = (self.prefs, self.sound);
        let id = egui::Id::unique("settings");
        let result = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(
                (145. * (t * 1.8).min(1.) * (1. - exit.unwrap_or(0.))) as u8,
            ))
            .show(ctx, |ui| {
                let size = vec2((ctx.content_rect().width() - 32.).clamp(700., 824.), 550.);
                let visible = size.min(ctx.content_rect().size() - Vec2::splat(16.));
                let (r, _) = ui.allocate_exact_size(visible, egui::Sense::hover());
                if ui.is_sizing_pass() {
                    return;
                }
                if let Some(u) = exit {
                    burst(ui, r, u);
                    if u < 0.2 && visible == size {
                        ui.disable();
                        ui.set_opacity(1. - u * 5.);
                        self.panel_contents(ui, r);
                    }
                    return;
                }
                ink(ui, r, origin, t, tertiary());
                if t < 0.66 {
                    return;
                }
                ui.set_opacity(((t - 0.66) / 0.24).min(1.));
                if visible == size {
                    self.panel_contents(ui, r);
                } else {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(&mut child, |ui| {
                            let (full, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            self.panel_contents(ui, full);
                        });
                }
            });
        if result.should_close() {
            self.close_settings(ctx);
        }
        if before != (self.prefs, self.sound) {
            if before.0.builtin != self.prefs.builtin {
                self.theme_pending = true;
            }
            if self.prefs.private && !before.0.private {
                self.process_filter.clear();
                if self.process_sort == ProcessSort::Arguments {
                    self.process_sort = ProcessSort::Cpu;
                }
                for row in &mut self.process_rows {
                    row.command.clear();
                }
            }
            if self.sound && !before.1 {
                feedback::play(Cue::Enable);
            }
            if let Err(e) = self.prefs.save(&mut self.db, self.sound) {
                self.error = Some(e.to_string());
            }
            ctx.request_repaint();
        }
    }
    fn panel_contents(&mut self, ui: &mut Ui, r: Rect) {
        let body = r.shrink2(vec2(26., 0.));
        let row = |y, h| Rect::from_min_size(body.min + vec2(0., y), vec2(body.width(), h));
        let p = ui.painter().clone();
        let c = tertiary();
        let badge = body.min + vec2(23., 43.);
        for i in 0..10 {
            p.circle_filled(
                badge + Vec2::angled(i as f32 * std::f32::consts::TAU / 10.) * 15.,
                9.,
                primary().lerp_to_gamma(c, 0.23),
            );
        }
        p.circle_filled(badge, 17., primary().lerp_to_gamma(c, 0.23));
        gear(&p, badge, c, 0.);
        label(
            &p,
            body.min + vec2(60., 32.),
            tr("Configuración", "Settings"),
            24.,
            secondary(),
        );
        label(
            &p,
            body.min + vec2(60., 56.),
            tr(
                "Los cambios se guardan en este equipo",
                "Changes are saved on this device",
            ),
            13.,
            muted(),
        );
        let x = body.right_top() + vec2(-20., 42.);
        let close = Rect::from_center_size(x, Vec2::splat(38.));
        let (resp, h) = control(
            ui,
            close,
            tr("Cerrar configuración", "Close settings"),
            None,
            c,
        );
        p.circle_filled(x, 19., with_alpha(secondary(), (16. + h * 24.) as u8));
        for a in [-1., 1.] {
            let v = vec2(5., 5. * a);
            p.line_segment([x - v, x + v], Stroke::new(1.8, secondary()));
        }
        if resp.clicked() {
            ui.close();
        }
        let tabs = row(86., 52.);
        p.rect_filled(tabs, 26., with_alpha(secondary(), 12));
        let colors = [teal(), purple(), amber(), blue()];
        let active = self.panel.section;
        let at = if self.prefs.reduce {
            active as f32
        } else {
            ui.ctx()
                .animate_value_with_time(egui::Id::unique("settings-tab"), active as f32, 0.28)
        };
        let pill = slot(tabs.shrink(5.), 0, 4);
        let pos = pill.translate(vec2((pill.width() + 10.) * at, 0.));
        p.rect_filled(
            pos.expand2(vec2(10. * (at.fract() * std::f32::consts::PI).sin(), 0.)),
            22.,
            colors[active],
        );
        for (i, (name, icon)) in [
            ("Monitor", Icon::Chart),
            (tr("Apariencia", "Appearance"), Icon::Dashboard),
            (tr("Procesos", "Processes"), Icon::Processes),
            ("General", Icon::SidebarCollapse),
        ]
        .into_iter()
        .enumerate()
        {
            let a = slot(tabs.shrink(5.), i, 4);
            let (resp, h) = control(
                ui,
                a,
                &trf!("Sección {name}", "{name} section"),
                Some(i == active),
                colors[i],
            );
            let selected = (at - i as f32).abs() < 0.5;
            let fg = if selected { primary() } else { secondary() };
            if !selected {
                p.rect_filled(a, 22., with_alpha(colors[i], (h * 27.) as u8));
            }
            let icon_at = a.center() - vec2(42., 0.);
            paint_icon(
                ui,
                icon,
                if selected { fg } else { colors[i] },
                Rect::from_center_size(icon_at, Vec2::splat(20. + h * 4.)),
            );
            center(&p, a.center() + vec2(13., 0.), name, 15., fg);
            if resp.clicked() && active != i {
                self.panel.section = i;
                self.panel.reset = false;
                if self.sound {
                    feedback::play(Cue::Navigate);
                }
                ui.ctx().request_repaint();
            }
        }
        let top = row(154., 138.);
        let mid = row(304., 78.);
        let low = row(394., 78.);
        match active {
            0 => self.monitor_options(ui, top, mid, low),
            1 => self.appearance_options(ui, top, mid, low),
            2 => self.process_options(ui, top, mid, low),
            _ => self.general_options(ui, top, mid, low),
        }
        p.hline(
            body.x_range(),
            body.top() + 488.,
            Stroke::new(1., with_alpha(secondary(), 26)),
        );
        let footer = row(500., 38.);
        let action = |x, w| Rect::from_min_size(footer.min + vec2(x, 0.), vec2(w, 38.));
        if self.panel.reset {
            label(
                &p,
                footer.left_center(),
                tr(
                    "¿Volver a los ajustes iniciales?",
                    "Restore default settings?",
                ),
                14.,
                secondary(),
            );
            if button(
                ui,
                action(body.width() - 252., 110.),
                tr("Cancelar", "Cancel"),
                secondary(),
                false,
            ) {
                self.panel.reset = false;
            }
            if button(
                ui,
                action(body.width() - 132., 132.),
                tr("Restablecer", "Reset"),
                amber(),
                true,
            ) {
                self.prefs = Preferences::default();
                self.sound = true;
                self.paused = false;
                self.set_light(ui.ctx(), false, footer.right_center());
                self.panel.reset = false;
            }
        } else {
            if button(
                ui,
                action(0., 146.),
                tr("Restablecer", "Reset"),
                secondary(),
                false,
            ) {
                self.panel.reset = true;
            }
            if button(
                ui,
                action(body.width() - 102., 102.),
                tr("Listo", "Done"),
                c,
                true,
            ) {
                ui.close();
            }
        }
    }
    fn monitor_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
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
        switch(
            ui,
            slot(mid, 0, 2),
            Icon::Pause,
            tr("Pausar sin foco", "Pause in background"),
            tr("Al cambiar de ventana", "When switching windows"),
            &mut self.prefs.auto_pause,
            teal(),
        );
        switch(
            ui,
            slot(mid, 1, 2),
            Icon::Motion,
            tr("Reducir movimiento", "Reduce motion"),
            tr(
                "Evita rebotes y transiciones",
                "Skip bounce and transitions",
            ),
            &mut self.prefs.reduce,
            purple(),
        );
        p.rect_filled(low, 18., with_alpha(blue(), 17));
        let logo = Rect::from_center_size(low.left_center() + vec2(36., 0.), Vec2::splat(40.));
        if theme::light() {
            p.rect_filled(logo.expand(2.), 14., Color32::from_rgb(30, 30, 46));
        }
        p.image(
            self.logo.id(),
            logo,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        label(
            p,
            low.left_center() + vec2(68., -10.),
            tr("Consumo de SysDash", "SysDash usage"),
            15.,
            secondary(),
        );
        label(
            p,
            low.left_center() + vec2(68., 11.),
            tr(
                "Ctrl + P   ·   Pausar o reanudar",
                "Ctrl + P   ·   Pause or resume",
            ),
            12.,
            muted(),
        );
        if let Some(proc) = self
            .process_rows
            .iter()
            .find(|p| p.pid == std::process::id())
        {
            for (x, title, val) in [
                (0.56, "CPU", format!("{:.1} %", proc.cpu)),
                (
                    0.76,
                    tr("Memoria", "Memory"),
                    format!("{:.1} MiB", proc.memory as f64 / 1048576.),
                ),
            ] {
                let at = low.left_center() + vec2(low.width() * x, 0.);
                label(p, at - vec2(0., 13.), title, 12., blue());
                label(p, at + vec2(0., 10.), val, 20., secondary());
            }
        }
    }
    fn appearance_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        let p = ui.painter();
        for (i, name) in [tr("Oscuro", "Dark"), tr("Claro", "Light")]
            .into_iter()
            .enumerate()
        {
            let a = slot(top, i, 2);
            let pal = self.active_scheme().for_mode(i == 1);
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
                let color = [pal.tertiary, teal(), purple()][n];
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
        let (resp, h) = control(ui, r, title, Some(self.prefs.builtin), tertiary());
        if resp
            .on_hover_text(if self.prefs.builtin {
                tr("Seguir Caelestia", "Follow Caelestia")
            } else {
                tr("Usar paleta predeterminada", "Use default palette")
            })
            .clicked()
        {
            self.prefs.builtin = !self.prefs.builtin;
        }
        p.rect_filled(r, 18., with_alpha(tertiary(), (16. + h * 22.) as u8));
        let a = r.left_center();
        label(p, a + vec2(18., -10.), title, 15., secondary());
        label(
            p,
            a + vec2(18., 11.),
            if self.prefs.builtin {
                tr("SysDash · Predeterminada", "SysDash · Default")
            } else if self.scheme.is_some() {
                "Caelestia"
            } else {
                tr("Auto · SysDash", "Auto · SysDash")
            },
            12.,
            muted(),
        );
        center(p, r.right_center() - vec2(18., 0.), "›", 23., tertiary());
        for (i, c) in [tertiary(), teal(), blue(), purple(), amber()]
            .into_iter()
            .enumerate()
        {
            let at = low.right_center() - vec2(48. + i as f32 * 20., 0.);
            p.circle_filled(at, 14., primary());
            p.circle_filled(at, 12., c);
        }
    }
    fn process_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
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
    fn general_options(&mut self, ui: &Ui, top: Rect, mid: Rect, low: Rect) {
        label(
            ui.painter(),
            top.min + vec2(0., 15.),
            tr("Al abrir SysDash", "Startup view"),
            17.,
            secondary(),
        );
        for (i, (_, icon, name)) in pages().into_iter().enumerate() {
            let a = slot(top.with_min_y(top.top() + 40.), i, 5);
            let c = [tertiary(), teal(), purple(), blue(), amber()][i];
            let (click, h) = tile(ui, a, name, self.prefs.start == i, c);
            if click {
                self.prefs.start = i;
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
                14.,
                secondary(),
            );
        }
        switch(
            ui,
            slot(mid, 0, 2),
            Icon::Temperature,
            tr("Temperatura en °F", "Temperature in °F"),
            tr(
                "Usar Fahrenheit en vez de Celsius",
                "Use Fahrenheit instead of Celsius",
            ),
            &mut self.prefs.fahrenheit,
            amber(),
        );
        switch(
            ui,
            slot(mid, 1, 2),
            Icon::Network,
            tr("Red en bits", "Network in bits"),
            tr("Usar Mb/s en vez de MB/s", "Use Mb/s instead of MB/s"),
            &mut self.prefs.bits,
            blue(),
        );
        switch(
            ui,
            slot(low, 0, 2),
            Icon::Clock,
            tr("Reloj de 12 horas", "12-hour clock"),
            tr("Mostrar AM y PM", "Show AM and PM"),
            &mut self.prefs.twelve,
            purple(),
        );
        let a = slot(low, 1, 2);
        ui.painter().rect_filled(a, 18., with_alpha(blue(), 14));
        label(
            ui.painter(),
            a.left_center() + vec2(16., 0.),
            tr("Idioma", "Language"),
            15.,
            secondary(),
        );
        let choices = a.shrink2(vec2(10., 17.)).with_min_x(a.left() + 102.);
        for (i, name) in ["Español", "English"].into_iter().enumerate() {
            let r = slot(choices, i, 2);
            let selected = self.prefs.english == (i == 1);
            let (resp, h) = control(ui, r, name, Some(selected), blue());
            if resp.clicked() {
                self.prefs.english = i == 1;
            }
            ui.painter().rect_filled(
                r,
                22.,
                if selected {
                    blue()
                } else {
                    with_alpha(blue(), (16. + 24. * h) as u8)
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_round_trip_and_ignore_invalid_values() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY,value INTEGER NOT NULL)")
            .unwrap();
        assert_eq!(Preferences::load(&db), Preferences::default());
        let mut p = Preferences {
            start: 4,
            ram_limit: 12,
            rate: 2,
            ..Default::default()
        };
        for (_, flag) in p.flags() {
            *flag = !*flag;
        }
        p.save(&mut db, false).unwrap();
        assert_eq!(Preferences::load(&db), p);
        db.execute_batch("UPDATE settings SET value=99").unwrap();
        assert_eq!(Preferences::load(&db), Preferences::default());
    }

    #[test]
    fn live_graph_span_includes_changes_of_rate() {
        let now = Instant::now();
        record_times(
            &[
                now,
                now + Duration::from_secs(3),
                now + Duration::from_millis(3500),
                now + Duration::from_secs(4),
            ]
            .into(),
        );
        assert_eq!(span(4, 1), 4);
        assert_eq!(time_fraction(1, 4, 1), 0.75);
        assert_eq!(span(3, 1), 1);
        assert_eq!(span(4, 60), 180);
    }

    #[test]
    fn minimum_window_supports_clicks_on_all_sections() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx);
        app.sound = false;
        app.prefs.reduce = true;

        let click = |app: &mut App, x, y| {
            let pos = pos2(x, y);
            for down in [None, None, Some(true), Some(false), None] {
                let mut events = vec![egui::Event::PointerMoved(pos)];
                if let Some(pressed) = down {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let _ = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 600.))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        activate(app.prefs, false);
                        ui.set_width(60.);
                        app.settings_button(ui, 0.);
                        app.show_settings(&ctx);
                    },
                );
            }
        };
        click(&mut app, 30., 28.);
        assert!(app.panel.visible());
        click(&mut app, 600., 270.);
        assert_eq!(app.prefs.interval(), 500);
        click(&mut app, 180., 360.);
        assert!(app.prefs.auto_pause);
        click(&mut app, 300., 137.);
        assert_eq!(app.panel.section, 1);
        click(&mut app, 565., 360.);
        assert!(app.prefs.opaque);
        click(&mut app, 520., 450.);
        assert!(app.prefs.builtin);
        assert_eq!(app.active_scheme().primary, Palette::FALLBACK.primary);
        click(&mut app, 460., 137.);
        click(&mut app, 150., 360.);
        assert!(app.prefs.private);
        click(&mut app, 465., 472.);
        assert_eq!(app.prefs.ram_limit, 10);
        let scale = ProcessScale::new(&[], 10000);
        assert_eq!(scale.memory, 1000);
        assert_eq!(scale.cpu, 3.);
        click(&mut app, 630., 137.);
        click(&mut app, 655., 245.);
        assert_eq!(app.panel.section, 3);
        assert_eq!(app.prefs.start, 4);
        click(&mut app, 660., 455.);
        assert!(app.prefs.english);
        assert_eq!(pages()[4].2, "Processes");
        assert_eq!(Preferences::load(&app.db), app.prefs);
        click(&mut app, 660., 545.);
        assert!(!app.panel.visible());
    }
}

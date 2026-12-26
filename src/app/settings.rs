//! Settings panel lifecycle, navigation and transitions.
mod about;
mod controls;
mod gallery;
mod glyphs;
mod hardware;
mod keyboard;
mod material;
mod preferences;
mod retention;
mod sections;
mod timeline;

pub(crate) use preferences::{Preferences, activate, current, degrees, paused, temperature};
pub(crate) use timeline::{record_times, span, time_fraction};

use super::{
    Action, App, Color32, Cue, Duration, Icon, Instant, Page, Pos2, ProcessSort, Rect, Stroke,
    Vec2, amber, blue, egui, muted, paint_icon, primary, purple, secondary, spring, teal, tertiary,
    tr, with_alpha,
};
use controls::{button, control, gear, label, outline, slot};
use eframe::egui::{Ui, vec2};
use gallery::Sheet;

pub fn pages() -> [(Page, Icon, &'static str); 8] {
    [
        (Page::General, Icon::Dashboard, tr("General", "Overview")),
        (Page::Cpu, Icon::Cpu, "CPU"),
        (Page::Gpu, Icon::Gpu, "GPU"),
        (Page::Memory, Icon::Memory, tr("Memoria", "Memory")),
        (Page::Network, Icon::Network, tr("Red", "Network")),
        (Page::System, Icon::System, tr("Sistema", "System")),
        (
            Page::Processes,
            Icon::Processes,
            tr("Procesos", "Processes"),
        ),
        (Page::Apps, Icon::Apps, tr("Aplicaciones", "Applications")),
    ]
}

#[derive(Default)]
pub struct Panel {
    opened: Option<(Pos2, Instant)>,
    closing: Option<Instant>,
    section: usize,
    gallery: gallery::Gallery,
    recorder: keyboard::Recorder,
    retention: retention::Retention,
    /// When the visible tab appeared, and from which side.
    shown_at: f64,
    side: f32,
    copied: Option<f64>,
    reset: bool,
    anchor: Option<Pos2>,
}
#[cfg(test)]
impl Panel {
    pub(super) fn show_palettes(&mut self) {
        self.section = 1;
        self.gallery.sheet = Sheet::Palettes;
    }
}

impl Panel {
    pub fn visible(&self) -> bool {
        self.opened.is_some()
    }
    pub fn shows_material(&self) -> bool {
        self.visible() && self.gallery.sheet == Sheet::Material
    }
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
        self.cue = Some(Cue::Settings(false));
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
        self.panel.gallery = Default::default();
        self.panel.recorder = Default::default();
        self.panel.retention = Default::default();
        self.panel.copied = None;
        self.panel.opened = Some((
            at,
            Instant::now() - Duration::from_secs(self.prefs.reduce as u64),
        ));
        self.panel.reset = false;
        self.confirm = None;
        self.cue = Some(Cue::Settings(true));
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
        if self.updates.available() {
            p.circle_filled(at + vec2(12., 10.), 6., primary());
            p.circle_filled(at + vec2(12., 10.), 4., amber());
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
            .on_hover_text(format!(
                "{}{}",
                tr("Configuración", "Settings"),
                self.prefs.shortcuts.hint(Action::Settings)
            ))
            .clicked()
        {
            self.open_settings(at);
        }
    }
    pub fn toggle_settings(&mut self, ctx: &egui::Context) {
        if self.panel.visible() {
            self.close_settings(ctx);
        } else {
            self.open_settings(self.panel.anchor.unwrap_or(ctx.content_rect().center()));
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
        if result.should_close() && self.panel.closing.is_none() {
            match self.panel.gallery.sheet.parent() {
                Some(parent) => self.show_sheet(ctx, parent),
                None => self.close_settings(ctx),
            }
        }
        if before != (self.prefs, self.sound) {
            if before.0.palette != self.prefs.palette {
                self.theme_pending = true;
            }
            if self.prefs.private && !before.0.private {
                self.process_filter.clear();
                self.process_tree.invalidate();
                self.process_groups.invalidate();
                if self.process_sort == ProcessSort::Arguments {
                    self.process_sort = ProcessSort::Cpu;
                }
                for row in &mut self.process_rows {
                    row.command.clear();
                }
            }
            self.save_prefs();
            if self.prefs.retention != before.0.retention
                && let Err(e) = crate::app::database::save_value(
                    &self.db,
                    "retention",
                    self.prefs.retention as i64,
                )
            {
                self.error = Some(e.to_string());
            }
            ctx.request_repaint();
        }
    }
    fn settings_home(&mut self, ui: &mut Ui, r: Rect) {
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
        let colors = [teal(), purple(), amber(), tertiary(), blue(), teal()];
        let active = self.panel.section;
        let at = if self.prefs.reduce {
            active as f32
        } else {
            ui.ctx()
                .animate_value_with_time(egui::Id::unique("settings-tab"), active as f32, 0.28)
        };
        let pill = slot(tabs.shrink(5.), 0, colors.len());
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
            (tr("Equipo", "Hardware"), Icon::System),
            ("General", Icon::SidebarCollapse),
            (tr("Acerca de", "About"), Icon::Info),
        ]
        .into_iter()
        .enumerate()
        {
            let a = slot(tabs.shrink(5.), i, colors.len());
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
            // Center the icon and its name together, whatever the language.
            let text = p.layout_no_wrap(name.to_owned(), egui::FontId::proportional(13.5), fg);
            let left = a.center().x - (text.size().x + 25.) / 2.;
            let icon_at = Pos2::new(left + 9.5, a.center().y);
            paint_icon(
                ui,
                icon,
                if selected { fg } else { colors[i] },
                Rect::from_center_size(icon_at, Vec2::splat(19. + h * 3.)),
            );
            p.galley(
                Pos2::new(left + 25., a.center().y - text.size().y / 2.),
                text,
                fg,
            );
            if i == 5 && self.updates.available() {
                p.circle_filled(a.right_top() + vec2(-10., 10.), 4., amber());
            }
            if resp.clicked() && active != i {
                self.panel.side = if i > active { 1. } else { -1. };
                self.panel.shown_at = ui.input(|input| input.time);
                self.panel.section = i;
                self.panel.retention = Default::default();
                self.panel.reset = false;
                self.cue = Some(Cue::Step(i));
                ui.ctx().request_repaint();
            }
        }
        // New content follows the pill from the side it moved to.
        let age = (ui.input(|i| i.time) - self.panel.shown_at) as f32;
        let arrived = if self.prefs.reduce {
            1.
        } else {
            1. - (1. - (age / 0.26).clamp(0., 1.)).powi(3)
        };
        if arrived < 1. {
            ui.ctx().request_repaint();
        }
        let shift = vec2(26. * self.panel.side * (1. - arrived), 0.);
        let top = row(154., 138.).translate(shift);
        let mid = row(304., 78.).translate(shift);
        let low = row(394., 78.).translate(shift);
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(body));
        content.set_opacity(ui.opacity() * arrived);
        let content = &content;
        match active {
            0 => self.monitor_options(content, top, mid, low),
            1 => self.appearance_options(content, top, mid, low),
            2 => self.process_options(content, top, mid, low),
            3 => self.hardware_options(content, top, mid, low),
            4 => self.general_options(content, top, mid, low),
            _ => self.about_options(content, top.union(mid), low),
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
                self.cue = Some(Cue::Clear);
                self.prefs = Preferences::default();
                self.set_autostart(false);
                self.panel.retention = Default::default();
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Palette, ProcessScale, palette::MATERIAL};
    use eframe::egui::pos2;
    #[test]
    fn minimum_window_supports_clicks_on_all_sections() {
        let ctx = egui::Context::default();
        let previous = (current(), paused(), crate::app::palette());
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
                let mut output = ctx.run_ui(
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
                output.textures_delta.clear();
            }
        };
        click(&mut app, 30., 28.);
        assert!(app.panel.visible());
        click(&mut app, 600., 270.);
        assert_eq!(app.prefs.interval(), 500);
        click(&mut app, 180., 360.);
        assert!(app.prefs.auto_pause);
        // Keeping less only deletes after the confirmation.
        for hours in [400 * 24, 2 * 24, 1] {
            let at = crate::app::history::now() - f64::from(hours) * 3600.;
            crate::app::database::save_minute(&app.db, (at, 1., 1.)).unwrap();
        }
        let stored = |app: &App| crate::app::database::storage(&app.db).0;
        click(&mut app, 666., 450.);
        assert_eq!((app.prefs.retention, stored(&app)), (0, 3));
        click(&mut app, 322., 450.);
        click(&mut app, 670., 355.);
        assert_eq!((app.prefs.retention, stored(&app)), (0, 3));
        click(&mut app, 390., 450.);
        click(&mut app, 670., 355.);
        assert_eq!((app.prefs.retention, stored(&app)), (1, 2));
        click(&mut app, 211., 137.);
        assert_eq!(app.panel.section, 1);
        click(&mut app, 565., 360.);
        assert!(!app.prefs.opaque);
        click(&mut app, 520., 450.);
        assert_eq!(app.panel.gallery.sheet, Sheet::Palettes);
        assert_eq!(app.prefs.palette, 0);
        click(&mut app, 380., 145.);
        assert_eq!(app.prefs.palette, 1);
        assert_eq!(app.scheme_for(1, false).primary, Palette::FALLBACK.primary);
        click(&mut app, 120., 225.);
        assert_eq!(app.prefs.palette, 2);
        click(&mut app, 660., 70.);
        assert!(app.light);
        assert_eq!(app.prefs.palette, 2);
        // The generated palette previews first and applies on a choice.
        click(&mut app, 600., 145.);
        assert_eq!(app.panel.gallery.sheet, Sheet::Material);
        assert_eq!(app.prefs.palette, 2);
        click(&mut app, 380., 320.);
        assert_eq!(
            (app.prefs.palette, app.prefs.material_variant),
            (MATERIAL, 1)
        );
        click(&mut app, 560., 175.);
        assert!(app.prefs.material_custom);
        assert_ne!(app.prefs.material_color, crate::app::material::DEFAULT_SEED);
        click(&mut app, 70., 70.);
        assert_eq!(app.panel.gallery.sheet, Sheet::Palettes);
        click(&mut app, 70., 70.);
        assert_eq!(app.panel.gallery.sheet, Sheet::Home);
        click(&mut app, 324., 137.);
        click(&mut app, 150., 360.);
        assert!(app.prefs.private);
        click(&mut app, 465., 472.);
        assert_eq!(app.prefs.ram_limit, 10);
        let scale = ProcessScale::new(&[], 10000);
        assert_eq!(scale.memory, 1000);
        assert_eq!(scale.cpu, 3.);
        click(&mut app, 436., 137.);
        assert_eq!(app.panel.section, 3);
        click(&mut app, 600., 270.);
        assert_eq!(app.prefs.tray, 2);
        // Starting with the session needs the icon that stays, in both directions.
        click(&mut app, 380., 270.);
        assert_eq!((app.prefs.tray, app.autostart), (1, false));
        click(&mut app, 600., 196.);
        assert_eq!((app.prefs.tray, app.autostart), (2, true));
        click(&mut app, 380., 270.);
        assert_eq!((app.prefs.tray, app.autostart), (1, false));
        click(&mut app, 600., 270.);
        if !app.gpus.has_dedicated() {
            click(&mut app, 180., 360.);
            assert!(app.prefs.gpu);
        }
        click(&mut app, 549., 137.);
        click(&mut app, 594., 245.);
        assert_eq!(app.panel.section, 4);
        assert_eq!(app.prefs.start, 4);
        click(&mut app, 310., 455.);
        assert!(app.prefs.seconds && !app.prefs.twelve);
        click(&mut app, 560., 455.);
        assert!(!app.prefs.english);
        assert_eq!(pages()[6].2, "Procesos");
        click(&mut app, 520., 360.);
        assert_eq!(app.panel.gallery.sheet, Sheet::Shortcuts);
        click(&mut app, 150., 137.);
        assert_eq!(app.panel.recorder.row, Some(0));
        click(&mut app, 70., 70.);
        click(&mut app, 662., 137.);
        assert_eq!(app.panel.section, 5);
        click(&mut app, 150., 450.);
        assert!(app.prefs.check_updates);
        assert_eq!(Preferences::load(&app.db), app.prefs);
        click(&mut app, 660., 545.);
        assert!(!app.panel.visible());
        activate(previous.0, previous.1);
        crate::app::install_palette(previous.2, previous.0.palette);
    }
}

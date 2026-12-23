//! Material You picker: a source color from the wallpaper or by hand, and nine ways to use it.
use super::{
    controls::{center, control, label, outline, slot},
    current,
    glyphs::{self, Glyph},
};
use crate::app::{
    App,
    material::{self, Preview},
    muted,
    palette::{MATERIAL, rgb},
    primary, secondary, shapes, tertiary, tr, with_alpha,
};
use eframe::egui::{
    self, Color32, IdSalt, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, Vec2, epaint::RectShape,
    pos2, vec2,
};
use std::{f32::consts::TAU, sync::OnceLock};

const HUES: usize = 72;
const PRESETS: [f32; 7] = [25., 62., 100., 150., 215., 265., 330.];

/// The slider track. Solving 72 tones once is cheaper than on every frame.
fn hues() -> &'static [Color32; HUES + 1] {
    static TRACK: OnceLock<[Color32; HUES + 1]> = OnceLock::new();
    TRACK.get_or_init(|| {
        std::array::from_fn(|i| rgb(material::seed_from_hue(i as f32 * 360. / HUES as f32) as u32))
    })
}

fn variant_name(i: usize) -> (&'static str, &'static str) {
    [
        (tr("Equilibrada", "Tonal spot"), "scheme-tonal-spot"),
        (tr("Vibrante", "Vibrant"), "scheme-vibrant"),
        (tr("Expresiva", "Expressive"), "scheme-expressive"),
        (tr("Fiel", "Fidelity"), "scheme-fidelity"),
        (tr("Contenido", "Content"), "scheme-content"),
        (tr("Frutal", "Fruit salad"), "scheme-fruit-salad"),
        (tr("Arcoíris", "Rainbow"), "scheme-rainbow"),
        (tr("Neutra", "Neutral"), "scheme-neutral"),
        (tr("Monocroma", "Monochrome"), "scheme-monochrome"),
    ][i]
}

impl App {
    pub(super) fn material_sheet(&mut self, ui: &Ui, body: Rect) {
        self.sheet_header(
            ui,
            body,
            "Material You",
            tr("Con el motor de matugen", "With the matugen engine"),
            tertiary(),
        );
        self.mode_switch(ui, body);
        let before = (
            self.prefs.palette,
            self.prefs.material_seed(),
            self.prefs.material_variant,
        );
        let source = Rect::from_min_size(body.min + vec2(0., 84.), vec2(body.width(), 150.));
        let mut origin = self.wallpaper_card(ui, slot(source, 0, 2));
        let (picked, dragging) = self.color_card(ui, slot(source, 1, 2));
        origin = origin.or(picked);

        let previews = self
            .material
            .previews(self.prefs.material_seed(), self.light);
        for (i, preview) in previews.into_iter().enumerate() {
            let row = Rect::from_min_size(
                body.min + vec2(0., 246. + (i / 3) as f32 * 96.),
                vec2(body.width(), 86.),
            );
            let r = slot(row, i % 3, 3);
            let selected = self.prefs.palette == MATERIAL && self.prefs.material_variant == i;
            if variant_tile(ui, r, i, preview, selected) {
                self.prefs.palette = MATERIAL;
                self.prefs.material_variant = i;
                origin = Some(r.center());
            }
        }
        let after = (
            self.prefs.palette,
            self.prefs.material_seed(),
            self.prefs.material_variant,
        );
        if before != after {
            match origin {
                // A drag repaints the theme live. A choice spreads from the pointer.
                Some(origin) if !dragging => self.reveal_theme(ui.ctx(), origin),
                _ => {
                    self.theme_pending = true;
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    fn wallpaper_card(&mut self, ui: &Ui, r: Rect) -> Option<Pos2> {
        let title = tr("Tu fondo", "Your wallpaper");
        let selected = self.prefs.palette == MATERIAL && !self.prefs.material_custom;
        let c = tertiary();
        let (resp, h) = control(ui, r, title, Some(selected), c);
        let p = ui.painter();
        let motion = if current().reduce { 0. } else { h };
        let found = match &self.material.wallpaper {
            Some(Some((colors, texture))) => Some((colors.clone(), texture.id())),
            _ => None,
        };
        let mut picked = None;
        if let Some((colors, texture)) = found {
            // Keep the 16:9 thumbnail undistorted and lean in on hover.
            let zoom = 1. - 0.06 * motion;
            let visible = (r.height() / r.width() * 16. / 9.).min(1.) * zoom;
            let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(zoom, visible));
            p.add(RectShape::filled(r, 20., Color32::WHITE).with_texture(texture, uv));
            if resp.clicked() {
                self.prefs.palette = MATERIAL;
                self.prefs.material_custom = false;
                picked = Some(r.center());
            }
            let tray = Rect::from_min_size(
                r.left_bottom() + vec2(10., -46.),
                vec2(colors.len() as f32 * 32. + 8., 36.),
            );
            p.rect_filled(tray, 18., with_alpha(primary(), 214));
            for (i, &(seed, shown)) in colors.iter().enumerate() {
                let at = pos2(tray.left() + 20. + i as f32 * 32., tray.center().y);
                let active = selected && self.prefs.material_wallpaper == seed as usize;
                let name = trf!("Color {} del fondo", "Wallpaper color {}", i + 1);
                if swatch(ui, at, shown, &name, active) {
                    self.prefs.palette = MATERIAL;
                    self.prefs.material_custom = false;
                    self.prefs.material_pick = i;
                    self.prefs.material_wallpaper = seed as usize;
                    picked = Some(at);
                }
            }
        } else {
            p.rect_filled(r, 20., with_alpha(c, 18));
            let missing = self.material.wallpaper.is_some();
            glyphs::paint(
                p,
                Glyph::Picture,
                if missing { muted() } else { c },
                r.center() - vec2(0., 10.),
                34.,
                motion,
            );
            center(
                p,
                r.center() + vec2(0., 28.),
                if missing {
                    tr("No encontré tu fondo", "Wallpaper not found")
                } else {
                    tr("Leyendo tu fondo…", "Reading your wallpaper…")
                },
                13.,
                muted(),
            );
        }
        tag(ui, r, Glyph::Picture, title, c, motion);
        outline(
            p,
            r,
            20.,
            if selected {
                c
            } else {
                with_alpha(secondary(), (40. + 80. * h) as u8)
            },
        );
        picked
    }

    /// Returns where a choice was made and whether the hue is being dragged.
    fn color_card(&mut self, ui: &Ui, r: Rect) -> (Option<Pos2>, bool) {
        let title = tr("Tu color", "Your color");
        let selected = self.prefs.palette == MATERIAL && self.prefs.material_custom;
        let p = ui.painter();
        let c = rgb(self.prefs.material_color as u32);
        p.rect_filled(r, 20., with_alpha(c, 26));
        let track = Rect::from_min_max(
            pos2(r.left() + 24., r.top() + 56.),
            pos2(r.right() - 24., r.top() + 78.),
        );
        let resp = ui
            .interact(
                track.expand2(vec2(14., 6.)),
                ui.scope_id().with(IdSalt::new("hue")),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let mut hue = material::hue(self.prefs.material_color as u32);
        resp.widget_info(|| {
            egui::WidgetInfo::slider(ui.is_enabled(), f64::from(hue), tr("Tono", "Hue"))
        });
        let mut set = None;
        let mut origin = None;
        if let Some(at) = resp.interact_pointer_pos() {
            // Stop short of a full turn, which would jump back to the start.
            hue = ((at.x - track.left()) / track.width()).clamp(0., 0.997) * 360.;
            set = Some(hue);
            origin = Some(pos2(at.x, track.center().y));
            resp.request_focus();
        }
        if resp.has_focus() {
            outline(p, track.expand(5.), 16., with_alpha(secondary(), 120));
            ui.input_mut(|i| {
                for (key, step) in [(Key::ArrowLeft, -6.), (Key::ArrowRight, 6.)] {
                    if i.consume_key(Modifiers::NONE, key) {
                        hue = (hue + step).rem_euclid(360.);
                        set = Some(hue);
                    }
                }
            });
        }
        hue_track(p, track);
        let hot = resp.hovered() || resp.dragged();
        let grip = if current().reduce {
            f32::from(u8::from(hot))
        } else {
            ui.ctx().animate_bool_with_time(resp.id, hot, 0.16)
        };
        // The knob leans in the direction of the drag, like a drop being pulled.
        let pull = if resp.dragged() && !current().reduce {
            (ui.input(|i| i.pointer.velocity().x) / 90.).clamp(-9., 9.)
        } else {
            0.
        };
        let knob = pos2(track.left() + track.width() * hue / 360., track.center().y);
        let size = vec2(20. + pull.abs(), 30. + 6. * grip - pull.abs() * 0.5);
        let shape = Rect::from_center_size(knob - vec2(pull * 0.4, 0.), size);
        p.rect_filled(shape.expand(3.), 16., primary());
        p.rect_filled(shape, 14., c);
        outline(p, shape, 14., secondary());

        let mut preset = false;
        for (i, &tone) in PRESETS.iter().enumerate() {
            let gap = (r.width() - 72.) / (PRESETS.len() - 1) as f32;
            let at = pos2(r.left() + 36. + gap * i as f32, r.bottom() - 32.);
            let seed = material::seed_from_hue(tone);
            let name = trf!("Color {}", "Color {}", i + 1);
            if swatch(
                ui,
                at,
                rgb(seed as u32),
                &name,
                selected && self.prefs.material_color == seed,
            ) {
                set = Some(tone);
                origin = Some(at);
                preset = true;
            }
        }
        if let Some(hue) = set {
            self.prefs.palette = MATERIAL;
            self.prefs.material_custom = true;
            self.prefs.material_color = material::seed_from_hue(hue);
        }
        tag(ui, r, Glyph::Drop, title, c, grip);
        outline(
            p,
            r,
            20.,
            if selected {
                tertiary()
            } else {
                with_alpha(secondary(), 40)
            },
        );
        (origin, set.is_some() && !preset)
    }
}

/// A named pill in the corner of a source card.
fn tag(ui: &Ui, r: Rect, glyph: Glyph, title: &str, c: Color32, motion: f32) {
    let p = ui.painter();
    let galley = p.layout_no_wrap(
        title.to_owned(),
        egui::FontId::proportional(13.),
        secondary(),
    );
    let pill = Rect::from_min_size(r.min + vec2(10., 10.), vec2(galley.size().x + 42., 28.));
    p.rect_filled(pill, 14., with_alpha(primary(), 222));
    glyphs::paint(p, glyph, c, pill.left_center() + vec2(17., 0.), 17., motion);
    p.galley(
        pos2(pill.left() + 31., pill.center().y - galley.size().y / 2.),
        galley,
        secondary(),
    );
}

fn swatch(ui: &Ui, at: Pos2, c: Color32, name: &str, active: bool) -> bool {
    let (resp, h) = control(
        ui,
        Rect::from_center_size(at, Vec2::splat(30.)),
        name,
        Some(active),
        secondary(),
    );
    let t = if current().reduce {
        u8::from(active) as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(resp.id.with(IdSalt::new("active")), active, 0.22)
    };
    let p = ui.painter();
    let turn = if current().reduce {
        0.
    } else {
        (h + t) * TAU / 7.
    };
    // The chosen color blooms from a disc into a flower.
    let press = if resp.is_pointer_button_down_on() {
        1.5
    } else {
        0.
    };
    let radius = 11. + 1.5 * h + 1.5 * t - press;
    if t > 0. {
        p.circle_stroke(
            at,
            radius + 2.5,
            Stroke::new(1.6, with_alpha(secondary(), (230. * t) as u8)),
        );
    }
    shapes::cookie(p, at, radius, 7, turn, c, c);
    if t > 0.5 {
        glyphs::paint(p, Glyph::Check, ink_on(c), at, 15., (t - 0.5) * 2.);
    }
    resp.clicked()
}

fn ink_on(c: Color32) -> Color32 {
    if 3 * u16::from(c.r()) + 6 * u16::from(c.g()) + u16::from(c.b()) > 1280 {
        Color32::from_gray(20)
    } else {
        Color32::WHITE
    }
}

fn hue_track(p: &egui::Painter, r: Rect) {
    let hues = hues();
    let radius = r.height() / 2.;
    let line = r.shrink2(vec2(radius, 0.));
    p.circle_filled(line.left_center(), radius, hues[0]);
    p.circle_filled(line.right_center(), radius, hues[HUES]);
    let mut mesh = egui::Mesh::default();
    for (i, &c) in hues.iter().enumerate() {
        let x = line.left() + line.width() * i as f32 / HUES as f32;
        mesh.colored_vertex(pos2(x, r.top()), c);
        mesh.colored_vertex(pos2(x, r.bottom()), c);
        if i > 0 {
            let n = i as u32 * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    p.add(mesh);
}

fn variant_tile(ui: &Ui, r: Rect, i: usize, preview: Preview, selected: bool) -> bool {
    let (name, id) = variant_name(i);
    let (resp, h) = control(ui, r, name, Some(selected), tertiary());
    let reduce = current().reduce;
    let motion = if reduce { 0. } else { h };
    let t = if reduce {
        u8::from(selected) as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(resp.id.with(IdSalt::new("selected")), selected, 0.26)
    };
    let press = if resp.is_pointer_button_down_on() {
        2.
    } else {
        0.
    };
    let card = r.shrink(press).translate(vec2(0., -2. * motion));
    let p = ui.painter();
    p.rect_filled(card, 20., preview.surface);
    outline(
        p,
        card,
        20.,
        with_alpha(preview.ink, (30. + 60. * h) as u8).lerp_to_gamma(preview.keys[0], t),
    );
    // Three key colors, each with its own shape, gather when the tile is chosen.
    let spread = 23. - 4. * motion;
    let middle = pos2(card.right() - 60., card.center().y);
    for (k, lobes) in [(2, 5), (1, 6), (0, 9)] {
        let offset = (k as f32 - 1.) * spread;
        let radius = [19., 15., 13.][k] + 2.5 * motion;
        shapes::cookie(
            p,
            middle + vec2(offset, 0.),
            radius,
            lobes,
            motion * TAU / lobes as f32 + k as f32 * 0.4,
            preview.keys[k],
            preview.surface,
        );
    }
    if t > 0. {
        glyphs::paint(
            p,
            Glyph::Check,
            ink_on(preview.keys[0]),
            middle - vec2(spread, 0.),
            21.,
            t,
        );
    }
    label(
        p,
        card.left_center() + vec2(16., 0.),
        name,
        14.,
        preview.ink,
    );
    resp.on_hover_text(id).clicked()
}

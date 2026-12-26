use super::{
    App, Instant, Page, Rect, Vec2, database, egui, icons::paint_icon_on, liquid, muted, primary,
    secondary, settings, tertiary, tr, with_alpha,
};
pub fn spring(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3) * (t * 7.6).cos()
}

pub fn age(ui: &egui::Ui) -> f32 {
    ui.ctx()
        .data(|d| d.get_temp::<f32>(egui::Id::unique("page-age")))
        .unwrap_or(1.)
}

#[derive(Default)]
pub struct Indicator {
    from: f32,
    target: f32,
    started: Option<Instant>,
}
impl Indicator {
    fn position(&mut self, ui: &egui::Ui, target: f32) -> liquid::Tab {
        if settings::current().reduce {
            self.started = None;
        }
        let Some(start) = self.started else {
            self.target = target;
            self.from = target;
            self.started = Some(Instant::now());
            return liquid::Tab {
                center: target,
                stretch: 0.,
            };
        };
        let t = start.elapsed().as_secs_f32() / 0.44;
        let y = if t >= 1. {
            self.target
        } else {
            self.from + (self.target - self.from) * spring(t)
        };
        if self.target != target {
            self.from = y;
            self.target = target;
            self.started = Some(Instant::now());
        }
        if (t < 1. && self.from != self.target) || y != target {
            ui.ctx().request_repaint();
        }
        let stretch = (self.target - self.from).abs().min(95.)
            * 0.14
            * (t.min(1.) * std::f32::consts::PI).sin().max(0.);
        liquid::Tab { center: y, stretch }
    }
}

fn links(
    ui: &mut egui::Ui,
    open: f32,
    selected: &mut Page,
    indicator: &mut Indicator,
    label_ink: &egui::Painter,
    gpu: bool,
) -> liquid::Tab {
    let compact = open < 0.48;
    let p = ui.painter().clone();
    // The GPU row slides open instead of making the rest of the rail jump.
    let shown = if settings::current().reduce {
        gpu as u8 as f32
    } else {
        ui.ctx()
            .animate_bool_with_time(egui::Id::unique("gpu-row"), gpu, 0.28)
    };
    // The header and the lower controls need about 300 points.
    let height = ((ui.ctx().content_rect().height() - 300.) / (7. + shown) - 3.).clamp(32., 50.);
    let pages = settings::pages()
        .into_iter()
        .filter(|(page, ..)| *page != Page::Gpu || shown > 0.);
    let rows: Vec<_> = pages
        .map(|(page, kind, label)| {
            let open = if page == Page::Gpu { shown } else { 1. };
            if page == Page::Processes {
                ui.add_space(10.);
            }
            let (r, resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), height * open),
                egui::Sense::click(),
            );
            if resp.clicked() {
                *selected = page;
            }
            (page, kind, label, r, resp)
        })
        .collect();
    // Resolve the destination once, after all hit tests, in either direction.
    let mut target = rows[0].3.center().y;
    let label_ink = label_ink.clone();
    for (page, kind, label, r, resp) in rows {
        let active = page == *selected;
        let hover = ui
            .ctx()
            .animate_bool_with_time(resp.id, resp.hovered(), 0.14);
        // Clip the sliding row so its icon never overlaps the next one.
        let p = p.with_clip_rect(p.clip_rect().intersect(r.expand2(Vec2::new(4., 1.))));
        let label_ink = label_ink.with_clip_rect(p.clip_rect());
        if active {
            target = r.center().y;
        } else if hover > 0. {
            p.rect_filled(
                r.shrink(2.),
                23.,
                with_alpha(secondary(), (19. * hover) as u8),
            );
        }
        let color = if active { tertiary() } else { muted() };
        let center = r.left_center() + Vec2::new(30. - 4. * open + hover * 2., 0.);
        paint_icon_on(
            &p,
            kind,
            color,
            Rect::from_center_size(center, Vec2::splat(21. + hover * 2.)),
        );
        if !compact {
            label_ink.text(
                r.left_center() + Vec2::new(49. + hover * 2., 0.),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(15.),
                color,
            );
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

        if compact {
            resp.on_hover_text(label);
        }
    }
    indicator.position(ui, target)
}

pub fn squash(t: f32) -> (f32, Vec2) {
    let k = t.min(1. - t);
    let stretch = ((k - 0.16) / 0.34).clamp(0., 1.);
    let squash = (std::f32::consts::PI * (k / 0.16).min(1.)).sin().max(0.);
    let offset = 10. * (2. * egui::emath::easing::cubic_in_out(t) - 1.);
    let w = 18. + 11. * stretch - 3. * squash;
    let h = 18. - 5. * stretch + 3. * squash;
    (offset, Vec2::new(w, h))
}

impl App {
    pub fn navigation(&mut self, ui: &mut egui::Ui, open: f32) -> liquid::Tab {
        let compact = open < 0.48;
        let mut label_ink = ui.painter().clone();
        label_ink.multiply_opacity(((open - 0.48) / 0.45).clamp(0., 1.));
        let p = ui.painter().clone();
        let gpu = self.gpu_visible();
        let tab = links(
            ui,
            open,
            &mut self.page,
            &mut self.indicator,
            &label_ink,
            gpu,
        );
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            self.settings_button(ui, open);
            let (r, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.), egui::Sense::click());
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if self.sound {
                    tr("Silenciar sonidos", "Mute sounds")
                } else {
                    tr("Activar sonidos", "Enable sounds")
                });
            if resp.clicked() {
                self.sound = !self.sound;
                if let Err(e) = database::save_flag(&self.db, "sound", self.sound) {
                    self.error = Some(e.to_string());
                }
            }
            let t = if self.prefs.reduce {
                self.sound as u8 as f32
            } else {
                ui.ctx().animate_bool_with_time(resp.id, self.sound, 0.35)
            };
            let c = r.right_center() - Vec2::new(30. - 6. * open, 0.);
            let (shift, size) = squash(t);
            p.rect_filled(
                Rect::from_center_size(c, Vec2::new(44., 24.)),
                12.,
                with_alpha(secondary(), 55).lerp_to_gamma(tertiary(), t),
            );
            p.rect_filled(
                Rect::from_center_size(c + Vec2::new(shift, 0.), size),
                12.,
                secondary().lerp_to_gamma(primary(), t),
            );
            if !compact {
                label_ink.text(
                    r.left_center() + Vec2::new(9., 0.),
                    egui::Align2::LEFT_CENTER,
                    tr("Sonidos", "Sounds"),
                    egui::FontId::proportional(14.),
                    secondary(),
                );
            } else if ui.ctx().content_rect().height() >= 555. {
                p.text(
                    c - Vec2::new(0., 25.),
                    egui::Align2::CENTER_CENTER,
                    "Audio",
                    egui::FontId::proportional(11.),
                    muted(),
                );
            }
            ui.add_space(if compact && ui.ctx().content_rect().height() >= 555. {
                23.
            } else {
                6.
            });
            self.theme_control(ui, open);
        });
        tab
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_navigation_in_both_directions() {
        let pages = [
            Page::General,
            Page::Cpu,
            Page::Gpu,
            Page::Memory,
            Page::Network,
            Page::System,
            Page::Processes,
            Page::Apps,
        ];
        for open in [0., 1.] {
            let ctx = egui::Context::default();
            let mut page = Page::General;
            let mut indicator = Indicator::default();
            for i in [6, 0, 7, 1, 2, 4, 7, 6, 3, 5, 0]
                .into_iter()
                .cycle()
                .take(110)
            {
                let pos =
                    egui::Pos2::new(27., 25. + 53. * i as f32 + if i >= 6 { 10. } else { 0. });
                for pressed in [None, Some(true), Some(false)] {
                    let mut events = vec![egui::Event::PointerMoved(pos)];
                    if let Some(pressed) = pressed {
                        events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        });
                    }
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            ui.set_width(60. + 140. * open);
                            let ink = ui.painter().clone();
                            let tab = links(ui, open, &mut page, &mut indicator, &ink, true);
                            assert!(tab.center.is_finite());
                        },
                    );
                    output.textures_delta.clear();
                }
                assert!(page == pages[i], "destination {i}");
            }
        }
    }
    #[test]
    fn spring_settles() {
        assert_eq!(spring(0.), 0.);
        assert!(spring(0.3) > 1.);
        assert_eq!(spring(1.), 1.);
    }
}

#[cfg(test)]
mod switch_tests {
    use super::*;
    #[test]
    fn audio_knob_stretches_then_lands_round() {
        let (left, start) = squash(0.);
        let (middle, stretch) = squash(0.5);
        let (right, end) = squash(1.);
        assert!(left < middle && middle < right);
        assert_eq!(start, end);
        assert_eq!(end.x, end.y);
        assert!(stretch.x > start.x && stretch.y < start.y);
        for i in 0..=100 {
            let (x, size) = squash(i as f32 / 100.);
            assert!(x.abs() + size.x / 2. <= 22. && size.y <= 24.);
        }
    }
}

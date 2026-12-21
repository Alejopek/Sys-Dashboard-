use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[derive(Clone, Copy)]
pub enum Cue {
    Navigate,
    Open,
    Close,
    Enable,
}

fn tone(cue: Cue) -> Vec<u8> {
    let (hz, end, duration) = match cue {
        Cue::Navigate => (460., 560., 0.095),
        Cue::Open => (520., 720., 0.135),
        Cue::Close => (520., 385., 0.115),
        Cue::Enable => (600., 810., 0.16),
    };
    let mut pcm = Vec::new();
    for i in 0..(48000. * duration) as usize {
        let t = i as f32 / 48000.;
        let u = t / duration;
        let phase = std::f32::consts::TAU * t * (hz + 0.5 * (end - hz) * u);
        let envelope = (1. - (-t * 420.).exp()) * (1. - u).powi(3);
        let wave = phase.sin() + 0.16 * (phase * 2.).sin() + 0.09 * (phase * 1.5).sin();
        pcm.extend_from_slice(&((wave * envelope * 2300.) as i16).to_le_bytes());
    }
    pcm
}

pub fn play(cue: Cue) {
    std::thread::spawn(move || {
        let data = tone(cue);
        for (player, args) in [
            (
                "pw-play",
                &[
                    "--raw",
                    "--rate=48000",
                    "--channels=1",
                    "--format=s16",
                    "--latency=20ms",
                    "--media-role=Notification",
                    "-",
                ][..],
            ),
            (
                "paplay",
                &["--raw", "--rate=48000", "--channels=1", "--format=s16le"][..],
            ),
        ] {
            if let Ok(mut child) = Command::new(player)
                .args(args)
                .stdin(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stream) = child.stdin.take() {
                    let _ = stream.write_all(&data);
                }
                if child.wait().is_ok_and(|s| s.success()) {
                    break;
                }
            }
        }
    });
}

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
    fn position(&mut self, ui: &egui::Ui, target: f32) -> f32 {
        let Some(start) = self.started else {
            self.target = target;
            self.from = target;
            self.started = Some(Instant::now());
            return target;
        };
        let t = start.elapsed().as_secs_f32() / 0.44;
        let y = self.from + (self.target - self.from) * spring(t);
        if self.target != target {
            self.from = y;
            self.target = target;
            self.started = Some(Instant::now());
        }
        if (t < 1. && self.from != self.target) || y != target {
            ui.ctx().request_repaint();
        }
        y
    }
}

impl App {
    pub fn navigation(&mut self, ui: &mut egui::Ui, compact: bool) {
        let p = ui.painter().clone();
        let layer = p.add(egui::Shape::Noop);
        for (page, kind, label) in [
            (Page::General, Icon::Dashboard, "General"),
            (Page::Cpu, Icon::Cpu, "CPU"),
            (Page::Memory, Icon::Memory, "Memoria"),
            (Page::Network, Icon::Network, "Red"),
            (Page::Processes, Icon::Processes, "Procesos"),
        ] {
            if page == Page::Processes && !compact {
                ui.add_space(16.);
                ui.label(egui::RichText::new("SISTEMA").color(muted()).size(12.));
                ui.add_space(8.);
            }
            let (r, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.), egui::Sense::click());
            let active = page == self.page;
            let hover = ui
                .ctx()
                .animate_bool_with_time(resp.id, resp.hovered(), 0.14);
            if active {
                let y = self.indicator.position(ui, r.center().y);
                let cursor = r.translate(Vec2::new(0., y - r.center().y));
                p.set(
                    layer,
                    egui::Shape::rect_filled(cursor, 13., with_alpha(tertiary(), 52)),
                );
                p.rect_filled(
                    Rect::from_center_size(
                        cursor.left_center() + Vec2::new(3., 0.),
                        Vec2::new(3., 19.),
                    ),
                    2.,
                    tertiary(),
                );
            } else if hover > 0. {
                p.rect_filled(r, 13., with_alpha(secondary(), (19. * hover) as u8));
            }
            let color = if active { tertiary() } else { muted() };
            let center = if compact {
                r.center()
            } else {
                r.left_center() + Vec2::new(21. + hover * 2., 0.)
            };
            paint_icon(
                ui,
                kind,
                color,
                Rect::from_center_size(center, Vec2::splat(18. + hover * 2.)),
            );
            if !compact {
                p.text(
                    r.left_center() + Vec2::new(42. + hover * 2., 0.),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(15.),
                    color,
                );
            }
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                self.page = page;
            }
            if compact {
                resp.on_hover_text(label);
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            let (r, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.), egui::Sense::click());
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if self.sound {
                    "Silenciar sonidos"
                } else {
                    "Activar sonidos"
                });
            if resp.clicked() {
                self.sound = !self.sound;
                if self.sound {
                    play(Cue::Enable);
                }
                if let Err(e) = self.db.execute(
                    "INSERT OR REPLACE INTO settings(key,value) VALUES ('sound',?1)",
                    [self.sound],
                ) {
                    self.error = Some(e.to_string());
                }
            }
            let t = ui.ctx().animate_bool_with_time(resp.id, self.sound, 0.16);
            let c = if compact {
                r.center()
            } else {
                r.right_center() - Vec2::new(24., 0.)
            };
            p.rect_filled(
                Rect::from_center_size(c, Vec2::new(38., 22.)),
                11.,
                if self.sound {
                    tertiary()
                } else {
                    with_alpha(secondary(), 55)
                },
            );
            p.circle_filled(
                c + Vec2::new(16. * t - 8., 0.),
                8.,
                if self.sound { primary() } else { secondary() },
            );
            if !compact {
                p.text(
                    r.left_center() + Vec2::new(9., 0.),
                    egui::Align2::LEFT_CENTER,
                    "Sonidos",
                    egui::FontId::proportional(14.),
                    secondary(),
                );
            } else {
                p.text(
                    c - Vec2::new(0., 25.),
                    egui::Align2::CENTER_CENTER,
                    "Audio",
                    egui::FontId::proportional(11.),
                    muted(),
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spring_settles() {
        assert_eq!(spring(0.), 0.);
        assert!(spring(0.3) > 1.);
        assert_eq!(spring(1.), 1.);
    }
    #[test]
    fn cues_are_short_and_quiet() {
        for cue in [Cue::Navigate, Cue::Open, Cue::Close, Cue::Enable] {
            let data = tone(cue);
            let peak = data
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]).abs())
                .max()
                .unwrap();
            assert!((900..3000).contains(&peak));
            assert!(data.len() < 19200);
            assert_eq!(&data[data.len() - 2..], &[0, 0]);
        }
    }
}

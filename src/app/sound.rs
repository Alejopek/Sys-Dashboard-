//! Interface sounds: which one an action deserves, how it is synthesized and who plays it.
use super::{App, Page, ProcessSort, settings};
use std::{
    f32::consts::{FRAC_PI_4, PI, TAU},
    io::Write,
    process::{Command, Stdio},
};

const RATE: f32 = 48_000.;

/// The `bool` is the side the action moved to: open, on, light, running or deeper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    /// Position in the sidebar: every page has its own note.
    Navigate(usize),
    /// Position of the option among its neighbors.
    Step(usize),
    Drawer(bool),
    Settings(bool),
    Sheet(bool),
    Switch(bool),
    Sidebar(bool),
    Theme(bool),
    Monitor(bool),
    /// Sounds were just enabled.
    Hello,
    Paint,
    Copy,
    /// Something opens outside SysDash.
    Launch,
    Key,
    Refuse,
    /// A destructive action waits for its confirmation.
    Arm,
    Kill,
    Clear,
}

/// What can change in a frame with a sound of its own, whichever control or key changed it.
#[derive(Clone, Copy)]
pub struct Scene {
    page: Page,
    paused: bool,
    light: bool,
    drawer: bool,
    collapsed: bool,
    sound: bool,
    memory: bool,
    sort: ProcessSort,
    prefs: settings::Preferences,
}

impl Scene {
    fn cue(&self, old: &Self) -> Option<Cue> {
        if self.sound && !old.sound {
            Some(Cue::Hello)
        } else if self.page != old.page {
            let at = settings::pages().iter().position(|p| p.0 == self.page);
            Some(Cue::Navigate(at.unwrap_or(0)))
        } else if self.paused != old.paused {
            Some(Cue::Monitor(!self.paused))
        } else if self.light != old.light {
            Some(Cue::Theme(self.light))
        } else if self.drawer != old.drawer {
            Some(Cue::Drawer(self.drawer))
        } else if self.collapsed != old.collapsed {
            Some(Cue::Sidebar(!self.collapsed))
        } else if self.memory != old.memory {
            Some(Cue::Step(self.memory as usize))
        } else {
            self.prefs
                .cue(&old.prefs)
                .or((self.sort != old.sort).then_some(Cue::Step(self.sort as usize)))
        }
    }
}

impl App {
    pub(super) fn scene(&self) -> Scene {
        Scene {
            page: self.page,
            paused: self.paused,
            light: self.light,
            drawer: self.process_drawer_open,
            collapsed: self.sidebar_collapsed.unwrap_or(false),
            sound: self.sound,
            memory: self.memory_view,
            sort: self.process_sort,
            prefs: self.prefs,
        }
    }

    /// One sound per frame. A cue set by the action itself says more than what changed.
    pub(super) fn take_cue(&mut self, before: &Scene) -> Option<Cue> {
        let cue = self.cue.take().or_else(|| self.scene().cue(before));
        cue.filter(|_| self.sound)
    }
}

/// Partials of a struck body: ratio to the fundamental and level.
type Body = [(f32, f32)];
const WOOD: &Body = &[(1., 1.), (3.93, 0.24), (9.4, 0.07)];
/// The close pair beats slowly, which is what makes it shimmer.
const GLASS: &Body = &[
    (1., 0.8),
    (1.004, 0.45),
    (2.003, 0.22),
    (4.21, 0.13),
    (6.83, 0.05),
];

/// D major pentatonic from D5, so any two sounds that overlap agree.
fn note(step: i32) -> f32 {
    let semitones = step.div_euclid(5) * 12 + [0, 2, 4, 7, 9][step.rem_euclid(5) as usize];
    587.33 * 2_f32.powf(semitones as f32 / 12.)
}

/// Stereo samples.
#[derive(Default)]
struct Mix(Vec<[f32; 2]>);

impl Mix {
    /// Adds a voice, which receives its own time and progress. `pan` goes from -1 to 1.
    fn add(&mut self, at: f32, length: f32, pan: [f32; 2], mut voice: impl FnMut(f32, f32) -> f32) {
        let (start, count) = ((at * RATE) as usize, (length * RATE) as usize);
        self.0
            .resize(self.0.len().max(start + count), Default::default());
        for (i, out) in self.0[start..start + count].iter_mut().enumerate() {
            let u = i as f32 / count as f32;
            let (right, left) = ((pan[0] + (pan[1] - pan[0]) * u + 1.) * FRAC_PI_4).sin_cos();
            let sample = voice(i as f32 / RATE, u);
            out[0] += sample * left;
            out[1] += sample * right;
        }
    }

    /// A small mallet on `body`. High partials die first, as in the real thing.
    fn strike(&mut self, at: f32, hz: f32, gain: f32, decay: f32, pan: f32, body: &Body) {
        for &(ratio, level) in body {
            let decay = decay / ratio.powf(0.7);
            self.add(at, decay * 7., [pan; 2], |t, u| {
                let envelope = (1. - (-t * 1100.).exp()) * (-t / decay).exp() * (1. - u);
                (TAU * hz * ratio * t).sin() * envelope * level * gain
            });
        }
    }

    /// A tone that glides, soft on both ends: a water drop when short, a tape when long.
    fn glide(&mut self, at: f32, length: f32, [from, to]: [f32; 2], gain: f32, pan: f32) {
        let mut phase = 0.;
        self.add(at, length, [pan; 2], |t, u| {
            phase += TAU * from * (to / from).powf(u) / RATE;
            let envelope = (1. - (-t * 500.).exp()) * (1. - u).powf(1.6);
            (phase.sin() + 0.14 * (phase * 2.).sin()) * envelope * gain
        });
    }

    /// Breath: noise through a resonant band that sweeps.
    fn air(&mut self, at: f32, length: f32, [from, to]: [f32; 2], gain: f32, pan: [f32; 2]) {
        let (mut low, mut band, mut seed) = (0., 0., 0x9E37_79B9_u32);
        self.add(at, length, pan, |_, u| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2. - 1.;
            let f = 2. * (PI * from * (to / from).powf(u) / RATE).sin();
            low += f * band;
            band += f * (noise - low - 0.7 * band);
            band * (PI * u.powf(0.7)).sin().powi(2) * gain
        });
    }

    /// A small bright room, different on each side to open the image.
    fn room(&mut self, amount: f32) {
        const DELAYS: [[usize; 3]; 2] = [[887, 1153, 1459], [941, 1213, 1381]];
        let dry = self.0.len();
        self.0
            .resize(dry + (RATE * 0.22) as usize, Default::default());
        for (side, delays) in DELAYS.into_iter().enumerate() {
            let mut wet = vec![0.; self.0.len()];
            for delay in delays {
                let mut line = vec![0.; delay];
                let mut dull = 0.;
                for (i, wet) in wet.iter_mut().enumerate() {
                    let echo = line[i % delay];
                    dull += 0.55 * (echo - dull);
                    line[i % delay] = self.0[i][side] + dull * 0.62;
                    *wet += echo;
                }
            }
            for (out, wet) in self.0.iter_mut().zip(wet) {
                out[side] += wet * amount;
            }
        }
    }

    /// Interleaved `s16le` with the requested peak and a silent end.
    fn master(self, peak: f32) -> Vec<u8> {
        let loudest = self
            .0
            .iter()
            .flatten()
            .fold(1e-6_f32, |m, s| m.max(s.abs()));
        // Nobody hears the last 55 dB of a tail, but the player would stay open for them.
        let heard = |frame: &[f32; 2]| frame.iter().any(|s| s.abs() > loudest * 0.0018);
        let count = self.0.iter().rposition(heard).map_or(0, |last| last + 1);
        let fade = RATE * 0.03;
        self.0[..count]
            .iter()
            .enumerate()
            .flat_map(|(i, frame)| {
                let end = ((count - 1 - i) as f32 / fade).min(1.);
                frame.map(|s| (s / loudest * peak * end * 32767.) as i16)
            })
            .flat_map(i16::to_le_bytes)
            .collect()
    }
}

fn render(cue: Cue) -> Vec<u8> {
    let mut m = Mix::default();
    let (room, peak) = match cue {
        // A mallet and the drop that jumps from it.
        Cue::Navigate(i) => {
            let hz = note(i as i32);
            m.strike(0., hz, 1., 0.075, 0., WOOD);
            m.glide(0.012, 0.06, [hz, hz * 1.5], 0.3, 0.);
            m.strike(0.05, hz * 2., 0.22, 0.11, 0.3, GLASS);
            (0.16, 0.11)
        }
        // A detent.
        Cue::Step(i) => {
            m.strike(0., note(5 + i as i32), 1., 0.024, 0., WOOD);
            m.air(0., 0.014, [5200., 3800.], 0.5, [0.; 2]);
            (0.07, 0.1)
        }
        // The drawer slides on the right side of the window.
        Cue::Drawer(open) => {
            let (sweep, pan, notes) = if open {
                ([500., 2900.], [0.9, 0.1], [1, 4])
            } else {
                ([2400., 420.], [0.1, 0.9], [3, 0])
            };
            m.air(0., 0.21, sweep, 0.55, pan);
            m.strike(0.025, note(notes[0]), 0.7, 0.07, pan[0] * 0.5, WOOD);
            m.strike(0.095, note(notes[1]), 0.8, 0.12, pan[1] * 0.5, GLASS);
            (0.2, 0.095)
        }
        // A drop of ink that spreads into a chord.
        Cue::Settings(true) => {
            m.glide(0., 0.085, [270., 980.], 0.9, -0.4);
            for (i, step) in [0, 2, 3, 6].into_iter().enumerate() {
                let i = i as f32;
                let pan = i * 0.3 - 0.45;
                m.strike(0.07 + 0.03 * i, note(step), 0.5, 0.17, pan, GLASS);
            }
            (0.24, 0.11)
        }
        // The panel bursts into bubbles.
        Cue::Settings(false) => {
            m.air(0., 0.12, [2600., 700.], 0.5, [0.; 2]);
            for (at, hz, pan) in [
                (0., 1180., 0.),
                (0.042, 930., -0.6),
                (0.071, 1390., 0.55),
                (0.118, 760., 0.3),
                (0.149, 1080., -0.35),
                (0.205, 620., 0.1),
            ] {
                m.glide(at, 0.045, [hz, hz * 1.7], 0.8 - 2.2 * at, pan);
            }
            (0.18, 0.09)
        }
        // The wave between sheets falls when going deeper and rises on the way back.
        Cue::Sheet(deeper) => {
            let drops = if deeper { [1050., 640.] } else { [640., 1050.] };
            for (i, hz) in drops.into_iter().enumerate() {
                let i = i as f32;
                m.glide(0.075 * i, 0.075, [hz, hz * 1.45], 0.9, 0.5 * i - 0.25);
            }
            (0.24, 0.095)
        }
        // The click of the knob, then where it landed.
        Cue::Switch(on) => {
            m.air(0., 0.012, [4200., 3000.], 0.8, [0.; 2]);
            m.strike(0., note(3), 0.6, 0.026, -0.2, WOOD);
            if on {
                m.strike(0.055, note(6), 0.8, 0.09, 0.2, GLASS);
            } else {
                m.strike(0.055, note(0), 0.9, 0.045, -0.2, WOOD);
            }
            (0.12, 0.095)
        }
        // Rubber that stretches or lets go.
        Cue::Sidebar(open) => {
            let mut hz = [310., 620.];
            let mut pan = [-0.8, 0.];
            if !open {
                hz.reverse();
                pan.reverse();
            }
            m.glide(0., 0.15, hz, 0.9, -0.4);
            m.glide(0.06, 0.12, hz.map(|hz| hz * 1.5), 0.35, -0.2);
            m.air(0., 0.16, hz.map(|hz| hz * 3.), 0.25, pan);
            (0.14, 0.09)
        }
        // Dawn: glints that climb.
        Cue::Theme(true) => {
            m.air(0., 0.42, [1500., 7500.], 0.22, [-0.6, 0.6]);
            for i in 0..6 {
                let t = i as f32;
                let pan = if i % 2 == 0 { -0.5 } else { 0.5 };
                m.strike(0.045 * t, note(4 + i), 0.4 + 0.06 * t, 0.13, pan, GLASS);
            }
            (0.26, 0.085)
        }
        // Dusk: warm wood that sinks.
        Cue::Theme(false) => {
            m.air(0., 0.4, [2200., 260.], 0.35, [0.6, -0.6]);
            for (i, step) in [3, 1, 0, -3].into_iter().enumerate() {
                let i = i as f32;
                m.strike(
                    0.07 * i,
                    note(step),
                    0.7,
                    0.1 + 0.03 * i,
                    0.4 - 0.25 * i,
                    WOOD,
                );
            }
            (0.26, 0.115)
        }
        // A tape that starts or stops.
        Cue::Monitor(running) => {
            if running {
                m.glide(0., 0.2, [160., 587.33], 0.9, 0.);
                m.glide(0., 0.2, [240., 880.99], 0.4, 0.);
                m.strike(0.15, note(3), 0.8, 0.12, 0., GLASS);
            } else {
                m.glide(0., 0.38, [587.33, 105.], 0.9, 0.);
                m.glide(0., 0.34, [880.99, 160.], 0.45, 0.);
            }
            (0.14, 0.11)
        }
        // The signature of the application.
        Cue::Hello => {
            for (i, step) in [0, 3, 5, 7, 10].into_iter().enumerate() {
                let i = i as f32;
                m.strike(0.065 * i, note(step), 0.7, 0.22, 0.3 * i - 0.6, GLASS);
                m.strike(0.065 * i, note(step), 0.35, 0.05, 0., WOOD);
            }
            (0.28, 0.11)
        }
        // A wet brush stroke.
        Cue::Paint => {
            m.air(0., 0.24, [900., 3400.], 0.5, [-0.7, 0.7]);
            for (i, step) in [1, 4, 7].into_iter().enumerate() {
                let (i, hz) = (i as f32, note(step));
                m.glide(0.055 * i, 0.12, [hz * 0.75, hz], 0.6, 0.5 * i - 0.5);
            }
            (0.22, 0.09)
        }
        // The same note twice, from the original to its copy.
        Cue::Copy => {
            m.strike(0., note(7), 0.9, 0.03, -0.7, WOOD);
            m.strike(0.08, note(7), 0.9, 0.03, 0.7, WOOD);
            m.strike(0.08, note(7), 0.35, 0.11, 0.7, GLASS);
            (0.14, 0.095)
        }
        // It takes off and gets lost far away.
        Cue::Launch => {
            m.air(0., 0.34, [500., 6200.], 0.7, [-0.5, 0.8]);
            for (at, step, gain) in [(0., 3, 0.7), (0.08, 5, 0.5), (0.16, 8, 0.3)] {
                m.strike(at, note(step), gain, 0.1, at * 5. - 0.3, GLASS);
            }
            (0.3, 0.09)
        }
        // A mechanical key: down, up, and stored.
        Cue::Key => {
            m.air(0., 0.022, [2600., 1200.], 1., [0.; 2]);
            m.strike(0., 235., 0.9, 0.03, 0., WOOD);
            m.air(0.085, 0.014, [4600., 3400.], 0.6, [0.15; 2]);
            m.strike(0.085, 410., 0.4, 0.018, 0.15, WOOD);
            m.strike(0.15, note(5), 0.45, 0.1, 0., GLASS);
            (0.1, 0.11)
        }
        // Knuckles on a door that stays closed.
        Cue::Refuse => {
            m.strike(0., 349.23, 1., 0.045, -0.1, WOOD);
            m.strike(0.105, 311.13, 1., 0.055, 0.1, WOOD);
            (0.09, 0.145)
        }
        // A tritone that asks to be resolved.
        Cue::Arm => {
            for (at, gain) in [(0., 0.9), (0.13, 0.7)] {
                m.strike(at, 440., gain, 0.06, -0.3, GLASS);
                m.strike(at + 0.03, 622.25, gain, 0.06, 0.3, GLASS);
            }
            (0.14, 0.105)
        }
        // It loses its power and hits the floor.
        Cue::Kill => {
            m.air(0., 0.13, [3600., 300.], 0.9, [0.3, 0.]);
            m.glide(0., 0.2, [640., 85.], 0.9, 0.1);
            m.strike(0.13, 147., 1., 0.07, 0., WOOD);
            (0.2, 0.15)
        }
        // A sweep that takes everything with it.
        Cue::Clear => {
            m.air(0., 0.36, [4800., 420.], 0.8, [0.8, -0.8]);
            for (i, step) in [8, 6, 4, 2, 0].into_iter().enumerate() {
                let i = i as f32;
                m.strike(0.045 * i, note(step), 0.4, 0.035, 0.6 - 0.3 * i, WOOD);
            }
            (0.2, 0.095)
        }
    };
    m.room(room);
    m.master(peak)
}

pub fn play(cue: Cue) {
    std::thread::spawn(move || {
        let data = render(cue);
        for (player, args) in [
            (
                "pw-play",
                &[
                    "--raw",
                    "--rate=48000",
                    "--channels=2",
                    "--format=s16",
                    "--latency=20ms",
                    "--media-role=Notification",
                    "-",
                ][..],
            ),
            (
                "paplay",
                &["--raw", "--rate=48000", "--channels=2", "--format=s16le"][..],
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

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Cue> {
        let mut cues = vec![
            Cue::Hello,
            Cue::Paint,
            Cue::Copy,
            Cue::Launch,
            Cue::Key,
            Cue::Refuse,
            Cue::Arm,
            Cue::Kill,
            Cue::Clear,
        ];
        cues.extend((0..8).map(Cue::Navigate));
        cues.extend((0..8).map(Cue::Step));
        for side in [true, false] {
            cues.extend([
                Cue::Drawer(side),
                Cue::Settings(side),
                Cue::Sheet(side),
                Cue::Switch(side),
                Cue::Sidebar(side),
                Cue::Theme(side),
                Cue::Monitor(side),
            ]);
        }
        cues
    }

    #[test]
    fn cues_are_distinct_short_and_quiet() {
        let mut heard = std::collections::HashSet::new();
        for cue in all() {
            let data = render(cue);
            let samples: Vec<_> = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| i16::from_le_bytes(*s).unsigned_abs())
                .collect();
            let peak = *samples.iter().max().unwrap();
            assert!((2500..5000).contains(&peak), "{cue:?}: {peak}");
            // Two channels, and at most 1.25 s with the tail.
            assert!(samples.len() < 2 * 60_000);
            // It answers at once: something is audible in the first 30 ms.
            let start = samples[..2 * 1440].iter().max().unwrap();
            assert!(*start > peak / 10, "{cue:?} starts late: {start}");
            assert_eq!(samples[samples.len() - 2..], [0, 0]);
            assert!(heard.insert(data), "{cue:?} repeats another sound");
        }
    }

    #[test]
    fn every_change_has_its_own_cue() {
        let ctx = eframe::egui::Context::default();
        let mut app = App::new(&ctx);
        app.sound = true;
        let mut check = |change: fn(&mut App), cue: Option<Cue>| {
            let before = app.scene();
            change(&mut app);
            assert_eq!(app.take_cue(&before), cue);
        };
        check(|_| {}, None);
        check(|a| a.page = Page::Apps, Some(Cue::Navigate(7)));
        check(|a| a.paused = true, Some(Cue::Monitor(false)));
        check(|a| a.light = !a.light, Some(Cue::Theme(true)));
        check(|a| a.process_drawer_open = true, Some(Cue::Drawer(true)));
        check(|a| a.prefs.readonly = true, Some(Cue::Switch(true)));
        check(|a| a.prefs.readonly = false, Some(Cue::Switch(false)));
        check(|a| a.prefs.palette = 3, Some(Cue::Paint));
        check(|a| a.prefs.range = 2, Some(Cue::Step(2)));
        // Dragging a slider would start one player per frame.
        check(|a| a.prefs.ram_limit = 9, None);
        // Ending a process also closes the drawer: only the first one is heard.
        check(
            |a| {
                a.cue = Some(Cue::Kill);
                a.process_drawer_open = false;
            },
            Some(Cue::Kill),
        );
        check(|a| a.sound = false, None);
        check(|a| a.page = Page::Cpu, None);
        check(|a| a.sound = true, Some(Cue::Hello));
    }
}

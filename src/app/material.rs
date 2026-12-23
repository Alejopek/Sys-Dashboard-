//! Material You palettes from the wallpaper or a color, using matugen's color engine.
use super::{
    App, Color32, Palette, egui,
    palette::{MATERIAL, accents_for, install_material},
};
use egui::ColorImage;
use material_colors::{
    blend::harmonize,
    color::Argb,
    dynamic_color::DynamicScheme,
    hct::Hct,
    quantize::{Quantizer, QuantizerCelebi},
    scheme::variant::{
        SchemeContent, SchemeExpressive, SchemeFidelity, SchemeFruitSalad, SchemeMonochrome,
        SchemeNeutral, SchemeRainbow, SchemeTonalSpot, SchemeVibrant,
    },
    score::Score,
};
use std::{
    ffi::OsString,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::Duration,
};

/// Order is persisted in settings.
pub const VARIANTS: usize = 9;
/// Used until a wallpaper answers. Google's own fallback for images without a usable color.
pub const DEFAULT_SEED: usize = 0x4285f4;

fn argb(value: u32) -> Argb {
    Argb::from_u32(0xff00_0000 | value)
}
fn color(value: Argb) -> Color32 {
    Color32::from_rgb(value.red, value.green, value.blue)
}

fn scheme(seed: u32, variant: usize, light: bool) -> DynamicScheme {
    let source = Hct::new(argb(seed));
    let dark = !light;
    match variant {
        1 => SchemeVibrant::new(source, dark, None).scheme,
        2 => SchemeExpressive::new(source, dark, None).scheme,
        3 => SchemeFidelity::new(source, dark, None).scheme,
        4 => SchemeContent::new(source, dark, None).scheme,
        5 => SchemeFruitSalad::new(source, dark, None).scheme,
        6 => SchemeRainbow::new(source, dark, None).scheme,
        7 => SchemeNeutral::new(source, dark, None).scheme,
        8 => SchemeMonochrome::new(source, dark, None).scheme,
        _ => SchemeTonalSpot::new(source, dark, None).scheme,
    }
}

/// The active palette with chart colors pulled towards its accent, as Material You does.
pub fn theme(seed: u32, variant: usize, light: bool) -> (Palette, [Color32; 4]) {
    let s = scheme(seed, variant, light);
    let accent = s.primary();
    let accents = accents_for(1, light)
        .map(|c| color(harmonize(Argb::new(255, c.r(), c.g(), c.b()), accent)));
    (
        Palette {
            primary: color(s.surface()),
            secondary: color(s.on_surface()),
            tertiary: color(accent),
        },
        accents,
    )
}

/// What a variant tile shows: surface, text and the three key colors.
#[derive(Clone, Copy)]
pub struct Preview {
    pub surface: Color32,
    pub ink: Color32,
    pub keys: [Color32; 3],
}

fn preview(seed: u32, variant: usize, light: bool) -> Preview {
    let s = scheme(seed, variant, light);
    Preview {
        surface: color(s.surface_container()),
        ink: color(s.on_surface()),
        keys: [
            color(s.primary()),
            color(s.secondary()),
            color(s.tertiary()),
        ],
    }
}

/// A seed with a given hue. Chroma and tone match the usual wallpaper picks.
pub fn seed_from_hue(hue: f32) -> usize {
    let c = Argb::from(Hct::from(f64::from(hue.rem_euclid(360.)), 48., 60.));
    (c.red as usize) << 16 | (c.green as usize) << 8 | c.blue as usize
}
/// Dark and pale seeds look alike on glass. Show their hue at a middle tone.
fn swatch(seed: u32) -> Color32 {
    let hct = Hct::new(argb(seed));
    color(Argb::from(Hct::from(
        hct.get_hue(),
        hct.get_chroma(),
        hct.get_tone().clamp(45., 75.),
    )))
}
pub fn hue(seed: u32) -> f32 {
    Hct::new(argb(seed)).get_hue() as f32
}

pub struct Wallpaper {
    /// Usable colors, best first.
    pub colors: Vec<u32>,
    image: ColorImage,
}

impl Wallpaper {
    fn read(path: &Path) -> Option<Self> {
        let source = image::ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?;
        // Shrinking first keeps the quantizer at a few milliseconds.
        let small = source.thumbnail_exact(128, 128).into_rgba8();
        let pixels: Vec<_> = small
            .pixels()
            .filter(|p| p.0[3] == 255)
            .map(|p| Argb::new(255, p.0[0], p.0[1], p.0[2]))
            .collect();
        if pixels.is_empty() {
            return None;
        }
        let counts = QuantizerCelebi::quantize(&pixels, 128).color_to_count;
        let colors = Score::score(&counts, Some(4), None, None)
            .into_iter()
            .map(|c| u32::from_be_bytes([0, c.red, c.green, c.blue]))
            .collect();
        let thumb = source
            .resize_to_fill(480, 270, image::imageops::FilterType::Triangle)
            .into_rgba8();
        Some(Self {
            colors,
            image: ColorImage::from_rgba_unmultiplied([480, 270], thumb.as_raw()),
        })
    }
}

/// `eDP-1: 1920x1080, scale: 1, currently displaying: image: /path`
fn displayed(output: &str) -> Option<PathBuf> {
    output
        .lines()
        .find_map(|line| line.split_once("image: "))
        .map(|(_, path)| PathBuf::from(path.trim()))
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A stale answer must not hide the next source.
fn existing(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

/// Undo the percent encoding of a `file://` URI. Paths are bytes, not text.
fn decode(uri: &str) -> PathBuf {
    let bytes = uri.as_bytes();
    let mut path = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| uri.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        path.push(escaped.unwrap_or(bytes[i]));
        i += if escaped.is_some() { 3 } else { 1 };
    }
    OsString::from_vec(path).into()
}

/// The wallpaper daemon knows what is on screen. State files are the next best answer.
fn locate() -> Option<PathBuf> {
    let state = |base: Option<PathBuf>, file: &str| {
        let body = std::fs::read_to_string(base?.join(file)).ok()?;
        existing(PathBuf::from(body.trim()))
    };
    let gnome = || {
        std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .filter(|desktop| desktop.contains("GNOME"))?;
        let uri = output(
            "gsettings",
            &["get", "org.gnome.desktop.background", "picture-uri"],
        )?;
        let path = uri.trim().trim_matches('\'').strip_prefix("file://")?;
        existing(decode(path))
    };
    ["awww", "swww"]
        .iter()
        .find_map(|daemon| existing(displayed(&output(daemon, &["query"])?)?))
        .or_else(|| state(dirs::state_dir(), "caelestia/wallpaper/path.txt"))
        .or_else(gnome)
        .or_else(|| state(dirs::cache_dir(), "wal/wal"))
}

/// Follows the wallpaper while something on screen depends on it.
struct Watcher {
    found: Receiver<Option<Wallpaper>>,
    _alive: Arc<()>,
}

impl Watcher {
    fn start(ctx: egui::Context) -> Self {
        let (tx, found) = mpsc::sync_channel(1);
        let alive = Arc::new(());
        let owner = Arc::downgrade(&alive);
        std::thread::spawn(move || {
            let mut last = None;
            while owner.strong_count() > 0 {
                let path = locate();
                let modified = path
                    .as_deref()
                    .and_then(|path| path.metadata().ok()?.modified().ok());
                let current = Some((path, modified));
                if current != last {
                    let path = current.as_ref().and_then(|(path, _)| path.as_deref());
                    if tx.send(path.and_then(Wallpaper::read)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    last = current;
                }
                std::thread::sleep(Duration::from_secs(4));
            }
        });
        Self {
            found,
            _alive: alive,
        }
    }
}

/// Seeds with the color that represents them, and the thumbnail.
type Found = (Vec<(u32, Color32)>, egui::TextureHandle);
type Previews = (u32, bool, [Preview; VARIANTS]);

#[derive(Default)]
pub struct Studio {
    watcher: Option<Watcher>,
    /// `None` while waiting, `Some(None)` when there is nothing to read.
    pub wallpaper: Option<Option<Found>>,
    installed: Option<(u32, usize)>,
    previews: Option<Previews>,
}

impl Studio {
    /// Apply the saved seed before the first frame.
    pub fn install(&mut self, seed: u32, variant: usize) -> bool {
        if self.installed == Some((seed, variant)) {
            return false;
        }
        self.installed = Some((seed, variant));
        install_material([false, true].map(|light| theme(seed, variant, light)));
        true
    }

    pub fn previews(&mut self, seed: u32, light: bool) -> [Preview; VARIANTS] {
        match self.previews {
            Some((s, l, previews)) if (s, l) == (seed, light) => previews,
            _ => {
                let previews = std::array::from_fn(|i| preview(seed, i, light));
                self.previews = Some((seed, light, previews));
                previews
            }
        }
    }
}

impl App {
    /// Keep the generated palette in step with the wallpaper and the preferences.
    pub(super) fn sync_material(&mut self, ctx: &egui::Context) {
        let active = self.prefs.palette == MATERIAL;
        let watching = (active && !self.prefs.material_custom && !self.suspended)
            || self.panel.shows_material();
        if !watching {
            self.material.watcher = None;
        } else if self.material.watcher.is_none() && !cfg!(test) {
            self.material.watcher = Some(Watcher::start(ctx.clone()));
        }
        if let Some(found) = self
            .material
            .watcher
            .as_ref()
            .and_then(|watcher| watcher.found.try_recv().ok())
        {
            self.material.wallpaper = Some(found.map(|w| {
                let texture = ctx.load_texture("wallpaper", w.image, egui::TextureOptions::LINEAR);
                let colors = w.colors.into_iter().map(|c| (c, swatch(c))).collect();
                (colors, texture)
            }));
            if let Some(Some((colors, _))) = &self.material.wallpaper
                && let Some(&(seed, _)) = colors
                    .get(self.prefs.material_pick)
                    .or_else(|| colors.first())
                && self.prefs.material_wallpaper != seed as usize
            {
                // Remembered so the next start does not flash another color.
                self.prefs.material_wallpaper = seed as usize;
                // Only this key: a full save would undo settings changed in another window.
                if let Err(e) =
                    super::database::save_value(&self.db, "material_wallpaper", seed as i64)
                {
                    self.error = Some(e.to_string());
                }
            }
        }
        if self
            .material
            .install(self.prefs.material_seed(), self.prefs.material_variant)
            && active
        {
            self.theme_pending = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{catalog::contrast, palette::rgb};

    #[test]
    fn every_variant_is_readable_in_both_modes() {
        for seed in [
            0x4285f4, 0xb33b15, 0x00ff00, 0x808080, 0, 0xffffff, 0xffde3f,
        ] {
            for variant in 0..VARIANTS {
                for light in [false, true] {
                    let (p, accents) = theme(seed, variant, light);
                    let case = format!("{seed:06x} {variant} {light}");
                    assert_eq!(p.is_light(), light, "{case}");
                    assert!(contrast(p.secondary, p.primary) >= 7., "{case}");
                    assert!(contrast(p.tertiary, p.primary) >= 4.5, "{case}");
                    for (i, accent) in accents.into_iter().enumerate() {
                        assert!(contrast(accent, p.primary) >= 3., "{case}");
                        assert!(!accents[..i].contains(&accent), "{case}");
                    }
                }
            }
        }
    }

    /// Reference roles published by Google for this seed. matugen shares the engine.
    #[test]
    fn tonal_spot_matches_the_reference_scheme() {
        let (dark, _) = theme(0x0000ff, 0, false);
        assert_eq!(dark.tertiary, rgb(0xbec2ff));
        let (light, _) = theme(0x0000ff, 0, true);
        assert_eq!(light.tertiary, rgb(0x555992));
    }

    #[test]
    fn wallpaper_colors_come_from_the_image() {
        let path = std::env::temp_dir().join(format!("sysdash-wall-{}.png", std::process::id()));
        image::RgbImage::from_fn(320, 200, |x, _| {
            image::Rgb(if x < 220 {
                [20, 60, 200]
            } else {
                [210, 60, 30]
            })
        })
        .save(&path)
        .unwrap();
        let wallpaper = Wallpaper::read(&path).unwrap();
        std::fs::write(&path, "not an image").unwrap();
        assert!(Wallpaper::read(&path).is_none());
        std::fs::remove_file(&path).unwrap();
        let near = |c: u32, target: u32| {
            let distance = (hue(c) - hue(target)).abs();
            distance.min(360. - distance) < 12.
        };
        assert!(near(wallpaper.colors[0], 0x143cc8));
        assert!(wallpaper.colors.iter().any(|&c| near(c, 0xd23c1e)));
    }

    #[test]
    fn daemon_output_and_hues_round_trip() {
        assert_eq!(
            decode("/a%20b/%C3%B1%23%25.png%"),
            PathBuf::from("/a b/ñ#%.png%")
        );
        assert_eq!(existing("/no/such/wallpaper.png".into()), None);
        assert_eq!(
            displayed(": eDP-1: 1x1, scale: 1, currently displaying: image: /a b/c.png\n"),
            Some("/a b/c.png".into())
        );
        assert_eq!(
            displayed("eDP-1: currently displaying: color: 000000"),
            None
        );
        for degrees in [0., 45., 200., 330.] {
            let distance = (hue(seed_from_hue(degrees) as u32) - degrees).abs();
            assert!(distance.min(360. - distance) < 4., "{degrees}");
        }
    }
}

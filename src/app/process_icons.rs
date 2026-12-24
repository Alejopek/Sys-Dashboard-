//! Index desktop launchers once and only decode the icons of visible applications.
use super::{ProcessRow, egui};
use std::{
    collections::HashMap,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock, mpsc},
};

#[derive(Default)]
pub(super) struct ProcessIcons {
    worker: Option<Worker>,
    /// By pixel size, then by icon.
    textures: HashMap<u32, HashMap<String, Option<egui::TextureHandle>>>,
}

struct Worker {
    aliases: Arc<OnceLock<HashMap<String, String>>>,
    requests: mpsc::SyncSender<(String, u32)>,
    results: mpsc::Receiver<(String, u32, egui::ColorImage)>,
}

impl ProcessIcons {
    pub(super) fn get(&mut self, ctx: &egui::Context, row: &ProcessRow) -> Option<egui::TextureId> {
        self.collect(ctx);
        let aliases = self.worker.as_ref()?.aliases.get()?;
        let executable = Path::new(&row.executable)
            .file_name()
            .and_then(|n| n.to_str());
        let lookup = |name: &str| {
            aliases.get(name).or_else(|| {
                name.bytes()
                    .any(|b| b.is_ascii_uppercase())
                    .then(|| aliases.get(&name.to_ascii_lowercase()))
                    .flatten()
            })
        };
        let key = executable
            .and_then(lookup)
            .or_else(|| lookup(&row.name))?
            .clone();
        self.request(&key, 48)
    }

    /// The icon `key` in `size` pixels. `None` while it loads and when it does not exist.
    pub(super) fn artwork(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        size: u32,
    ) -> Option<egui::TextureId> {
        self.collect(ctx);
        self.request(key, size)
    }

    fn collect(&mut self, ctx: &egui::Context) {
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(ctx.clone()));
        for (key, size, image) in worker.results.try_iter() {
            let texture = ctx.load_texture(&key, image, egui::TextureOptions::LINEAR);
            self.textures
                .entry(size)
                .or_default()
                .insert(key, Some(texture));
        }
    }

    fn request(&mut self, key: &str, size: u32) -> Option<egui::TextureId> {
        let textures = self.textures.entry(size).or_default();
        if let Some(entry) = textures.get(key) {
            return entry.as_ref().map(egui::TextureHandle::id);
        }
        let worker = self.worker.as_ref()?;
        if worker.requests.try_send((key.to_owned(), size)).is_ok() {
            // A missing icon stays cached as None, so refreshes never retry it.
            textures.insert(key.to_owned(), None);
        }
        None
    }
}

impl Worker {
    fn start(ctx: egui::Context) -> Self {
        let (requests, queue) = mpsc::sync_channel::<(String, u32)>(32);
        let (ready, results) = mpsc::sync_channel(32);
        let aliases = Arc::new(OnceLock::new());
        let index = aliases.clone();
        std::thread::spawn(move || {
            let roots = data_roots();
            let mut apps = HashMap::new();
            for root in &roots {
                for entry in fs::read_dir(root.join("applications"))
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    let path = entry.path();
                    if path.extension().is_some_and(|ext| ext == "desktop")
                        && path
                            .metadata()
                            .is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
                        && let Ok(body) = fs::read_to_string(&path)
                    {
                        register(&mut apps, &path, &body);
                    }
                }
            }
            let dirs = Arc::new(icon_dirs(&roots));
            let _ = index.set(apps);
            ctx.request_repaint();
            // Detailed SVG icons take tens of milliseconds, so a grid fills faster with several.
            let queue = Arc::new(Mutex::new(queue));
            for _ in 1..DECODERS {
                let (queue, dirs) = (queue.clone(), dirs.clone());
                let (ready, ctx) = (ready.clone(), ctx.clone());
                std::thread::spawn(move || decoder(&queue, &dirs, &ready, &ctx));
            }
            decoder(&queue, &dirs, &ready, &ctx);
        });
        Self {
            aliases,
            requests,
            results,
        }
    }
}

const DECODERS: usize = 3;

fn decoder(
    queue: &Mutex<mpsc::Receiver<(String, u32)>>,
    dirs: &[PathBuf],
    ready: &mpsc::SyncSender<(String, u32, egui::ColorImage)>,
    ctx: &egui::Context,
) {
    loop {
        // The lock is released before decoding.
        let next = queue.lock().ok().and_then(|queue| queue.recv().ok());
        let Some((key, size)) = next else { break };
        // One broken file must not take the thread with it.
        let image = std::panic::catch_unwind(|| load(dirs, &key, size));
        if let Some(image) = image.ok().flatten()
            && ready.send((key, size, image)).is_err()
        {
            break;
        }
        // Batch bursts of thumbnails into a frame when scrolling.
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}

fn register(apps: &mut HashMap<String, String>, path: &Path, body: &str) {
    let mut icon = None;
    let mut names = vec![
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default(),
    ];
    let section = body
        .lines()
        .map(str::trim)
        .skip_while(|&s| s != "[Desktop Entry]")
        .skip(1);
    for line in section.take_while(|s| !s.starts_with('[')) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "Hidden" if value == "true" => return,
            "Icon" => icon = Some(value),
            "StartupWMClass" | "Name" => names.push(value),
            "Exec" | "TryExec" => {
                let program = value
                    .strip_prefix('"')
                    .and_then(|s| s.split_once('"').map(|p| p.0))
                    .or_else(|| value.split_whitespace().next())
                    .unwrap_or_default();
                if let Some(name) = Path::new(program).file_name().and_then(|n| n.to_str())
                    && !matches!(
                        name,
                        "env"
                            | "flatpak"
                            | "snap"
                            | "sh"
                            | "bash"
                            | "python"
                            | "python3"
                            | "electron"
                            | "java"
                    )
                {
                    names.push(name);
                }
            }
            _ => {}
        }
    }
    if let Some(icon) = icon.filter(|s| !s.is_empty()) {
        for name in names.into_iter().filter(|n| !n.is_empty()) {
            apps.entry(name.to_ascii_lowercase())
                .or_insert_with(|| icon.to_owned());
        }
    }
}

/// The value of `key` inside `[section]`.
fn setting(body: &str, section: &str, key: &str) -> Option<String> {
    body.lines()
        .map(str::trim)
        .skip_while(|line| {
            line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) != Some(section)
        })
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key && !value.trim().is_empty()).then(|| value.trim().to_owned())
        })
}

/// The icon theme of the session. Every desktop keeps it in a different place.
fn icon_theme() -> Option<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let config = dirs::config_dir();
    let file = |path: &str, section: &str, key: &str| {
        let body = fs::read_to_string(config.as_ref()?.join(path)).ok()?;
        setting(&body, section, key)
    };
    let gtk = || {
        ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"]
            .into_iter()
            .find_map(|path| file(path, "Settings", "gtk-icon-theme-name"))
    };
    if desktop.split(':').any(|name| name == "KDE") {
        // Plasma only writes the theme once it is changed.
        return file("kdeglobals", "Icons", "Theme")
            .or_else(|| file("kdedefaults/kdeglobals", "Icons", "Theme"))
            .or_else(|| Some("breeze".into()));
    }
    let schema = if desktop.contains("Cinnamon") {
        "org.cinnamon.desktop.interface"
    } else {
        "org.gnome.desktop.interface"
    };
    let stored = || {
        let result = Command::new("timeout")
            .args(["-k", "0.1", "1", "gsettings", "get", schema, "icon-theme"])
            .output()
            .ok()
            .filter(|result| result.status.success())?;
        let name = String::from_utf8(result.stdout).ok()?;
        Some(name.trim().trim_matches('\'').to_owned()).filter(|name| !name.is_empty())
    };
    // GNOME and its relatives ignore the file, and without them the file is what users write.
    if ["GNOME", "Unity", "Cinnamon", "Budgie", "Pantheon"]
        .iter()
        .any(|name| desktop.contains(name))
    {
        stored().or_else(gtk)
    } else {
        gtk().or_else(stored)
    }
}

fn icon_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    let theme = icon_theme();
    let icon_roots = dirs::home_dir()
        .map(|home| home.join(".icons"))
        .into_iter()
        .chain(roots.iter().map(|p| p.join("icons")))
        .collect::<Vec<_>>();
    let themes = theme_chain(&icon_roots, theme);
    let mut dirs = Vec::new();
    let add = |dirs: &mut Vec<PathBuf>, categories: &[&str]| {
        for theme in &themes {
            for root in &icon_roots {
                let base = root.join(theme);
                if !base.is_dir() {
                    continue;
                }
                for category in categories {
                    // Shrinking looks better than enlarging, and the hero asks for 192 pixels.
                    for size in [128, 256, 96, 512, 64, 48, 1024, 32, 24, 16] {
                        dirs.push(base.join(format!("{size}x{size}/{category}")));
                        dirs.push(base.join(format!("{category}/{size}")));
                        dirs.push(base.join(format!("{size}/{category}")));
                    }
                    dirs.push(base.join("scalable").join(category));
                }
            }
        }
    };
    add(&mut dirs, &["apps"]);
    let others = dirs.len();
    // Some applications are only drawn as another kind of icon.
    add(
        &mut dirs,
        &[
            "categories",
            "preferences",
            "legacy",
            "places",
            "mimetypes",
            "devices",
        ],
    );
    let pixmaps = roots.iter().map(|p| p.join("pixmaps"));
    dirs.splice(others..others, pixmaps);
    dirs.retain(|p| p.is_dir());
    dirs
}

/// The chosen theme, what it inherits and the two every desktop falls back to.
fn theme_chain(icon_roots: &[PathBuf], chosen: Option<String>) -> Vec<String> {
    let mut themes: Vec<String> = chosen.into_iter().collect();
    let mut next = 0;
    let mut fallbacks = ["Adwaita", "hicolor"].into_iter();
    loop {
        let Some(theme) = themes.get(next) else {
            match fallbacks.next() {
                Some(fallback) if !themes.iter().any(|t| t == fallback) => {
                    themes.push(fallback.into());
                }
                Some(_) => {}
                None => return themes,
            }
            continue;
        };
        let parents = icon_roots.iter().find_map(|root| {
            let index = fs::read_to_string(root.join(theme).join("index.theme")).ok()?;
            index
                .lines()
                .find_map(|line| line.strip_prefix("Inherits=").map(str::to_owned))
        });
        for parent in parents.iter().flat_map(|list| list.split(',')) {
            // The limit keeps a broken chain from multiplying the directories.
            if !parent.is_empty() && themes.len() < 6 && !themes.iter().any(|t| t == parent) {
                themes.push(parent.to_owned());
            }
        }
        next += 1;
    }
}

pub(super) fn data_roots() -> Vec<PathBuf> {
    let mut roots = dirs::data_dir().into_iter().collect::<Vec<_>>();
    let data = std::env::var_os("XDG_DATA_DIRS")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    roots.extend(std::env::split_paths(&data).filter(|p| p.is_absolute()));
    // Sessions started outside a login shell may not list the Flatpak exports.
    let user = dirs::data_dir().map(|data| data.join("flatpak"));
    for base in user.into_iter().chain(["/var/lib/flatpak".into()]) {
        let export = base.join("exports/share");
        if !roots.contains(&export) {
            roots.push(export);
        }
    }
    roots
}

/// Resolve one icon at a larger size. Blocks on disk, so call it from a worker.
pub(super) fn artwork(key: &str, size: u32) -> Option<egui::ColorImage> {
    load(&icon_dirs(&data_roots()), key, size)
}

fn load(dirs: &[PathBuf], key: &str, size: u32) -> Option<egui::ColorImage> {
    let path = Path::new(key);
    if path.is_absolute() {
        return decode(path, size);
    }
    if key.contains('/') {
        return None;
    }
    let key = key
        .strip_suffix(".png")
        .or_else(|| key.strip_suffix(".svg"))
        .unwrap_or(key);
    let filenames = [format!("{key}.png"), format!("{key}.svg")];
    for dir in dirs {
        for filename in &filenames {
            let file = dir.join(filename);
            if file.is_file()
                && let Some(image) = decode(&file, size)
            {
                return Some(image);
            }
        }
    }
    None
}

fn decode(path: &Path, size: u32) -> Option<egui::ColorImage> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    match path.extension()?.to_str()? {
        "png" => {}
        "svg" => return vector(&bytes, size),
        _ => return None,
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    reader.limits(limits);
    let thumbnail = reader.decode().ok()?.thumbnail(size, size).into_rgba8();
    let (w, h) = thumbnail.dimensions();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        thumbnail.as_raw(),
    ))
}

/// Draw an SVG centered in a square. References to other files are never followed.
fn vector(bytes: &[u8], size: u32) -> Option<egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            ..Default::default()
        },
    };
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &resolvers).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let scale = size as f32 / w.max(h);
    let side = size as f32;
    let place = tiny_skia::Transform::from_scale(scale, scale)
        .post_translate((side - w * scale) / 2., (side - h * scale) / 2.);
    let mut pixels = tiny_skia::Pixmap::new(size, size)?;
    resvg::render(&tree, place, &mut pixels.as_mut());
    let side = size as usize;
    Some(egui::ColorImage::from_rgba_premultiplied(
        [side, side],
        pixels.data(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_quoted_executables_and_ignores_actions_and_shared_wrappers() {
        let mut apps = HashMap::new();
        let path = Path::new("org.demo.Editor.desktop");
        register(
            &mut apps,
            path,
            "[Desktop Entry]\nExec=\"/opt/My Editor/bin/editor\" %F\nIcon=editor-icon\n[Desktop Action New]\nExec=other\nIcon=wrong",
        );
        register(
            &mut apps,
            path,
            "[Desktop Entry]\nExec=flatpak run org.demo.Editor\nIcon=overridden",
        );
        assert_eq!(apps["editor"], "editor-icon");
        assert_eq!(apps["org.demo.editor"], "editor-icon");
        assert!(!apps.contains_key("other") && !apps.contains_key("flatpak"));
    }

    #[test]
    fn resolves_and_scales_installed_layout() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/hicolor/256x256/apps");
        let icon = load(&[dir], "sys-dashboard", 48).unwrap();
        assert_eq!(icon.size, [48, 48]);
    }

    #[test]
    fn vectors_are_centered_and_broken_ones_are_skipped() {
        let wide = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="20" height="10" fill="#f00"/><image href="/etc/hostname" width="5" height="5"/></svg>"##;
        let icon = vector(wide, 40).unwrap();
        assert_eq!(icon.size, [40, 40]);
        assert_eq!(icon[(20, 20)], egui::Color32::RED);
        assert_eq!(icon[(20, 4)], egui::Color32::TRANSPARENT);
        assert_eq!(icon[(20, 36)], egui::Color32::TRANSPARENT);
        assert!(vector(b"<svg", 40).is_none());
    }

    #[test]
    fn settings_are_read_from_their_section() {
        let body = "[General]\nTheme=no\n\n[Icons]\nTheme = Papirus \n[Other]\nTheme=no";
        assert_eq!(setting(body, "Icons", "Theme").as_deref(), Some("Papirus"));
        assert_eq!(setting(body, "Missing", "Theme"), None);
        assert_eq!(setting("[Icons]\n[X]\nTheme=a", "Icons", "Theme"), None);
    }

    /// `cargo test vectors_match -- --ignored --nocapture`, with librsvg as the reference.
    #[test]
    #[ignore = "needs rsvg-convert and installed icons"]
    fn vectors_match_librsvg() {
        let dirs = icon_dirs(&data_roots());
        let mut worst = Vec::new();
        let (mut ours, mut slowest) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        let mut files: Vec<_> = dirs
            .iter()
            .flat_map(|dir| fs::read_dir(dir).into_iter().flatten().flatten())
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "svg"))
            .collect();
        files.sort();
        files.dedup();
        let step = files.len().div_ceil(400);
        for path in files.iter().step_by(step) {
            let bytes = fs::read(path).unwrap();
            let start = std::time::Instant::now();
            let mine = vector(&bytes, 96);
            ours += start.elapsed();
            slowest = slowest.max(start.elapsed());
            let reference = Command::new("rsvg-convert")
                .args(["-a", "-w96", "-h96"])
                .arg(path)
                .output()
                .unwrap();
            let Ok(reference) = image::load_from_memory(&reference.stdout) else {
                continue;
            };
            let reference = reference.into_rgba8();
            let Some(mine) = mine else {
                worst.push((255., path));
                continue;
            };
            let (w, h) = reference.dimensions();
            let (dx, dy) = ((96 - w as usize) / 2, (96 - h as usize) / 2);
            let mut sum = 0.;
            for (x, y, pixel) in reference.enumerate_pixels() {
                let [r, g, b, a] = pixel.0;
                let a = egui::Color32::from_rgba_unmultiplied(r, g, b, a).to_array();
                let b = mine[(x as usize + dx, y as usize + dy)].to_array();
                sum += (0..4)
                    .map(|i| (f32::from(a[i]) - f32::from(b[i])).abs())
                    .sum::<f32>();
            }
            worst.push((sum / (w * h * 4) as f32, path));
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        let bad = worst.iter().filter(|w| w.0 > 8.).count();
        eprintln!(
            "{} icons, {bad} differ, {ours:?}, slowest {slowest:?}",
            worst.len()
        );
        for (error, path) in worst.iter().take(12) {
            eprintln!("{error:.1} {}", path.display());
        }
    }
}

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
            // Many SVG icons each wait for a helper process, so a grid fills faster with several.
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
        if let Some(image) = load(dirs, &key, size)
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

fn icon_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    let theme = dirs::config_dir().and_then(|base| {
        ["gtk-4.0", "gtk-3.0"].into_iter().find_map(|gtk| {
            let file = fs::read_to_string(base.join(gtk).join("settings.ini")).ok()?;
            file.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == "gtk-icon-theme-name").then(|| value.trim().to_owned())
            })
        })
    });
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
                for category in categories {
                    // Shrinking looks better than enlarging, and the hero asks for 192 pixels.
                    for size in [128, 256, 96, 512, 64, 48, 1024, 32, 24, 16] {
                        dirs.push(base.join(format!("{size}x{size}/{category}")));
                        dirs.push(base.join(format!("{category}/{size}")));
                    }
                    dirs.push(base.join("scalable").join(category));
                }
            }
        }
    };
    add(&mut dirs, &["apps"]);
    let others = dirs.len();
    // Some applications are only drawn as another kind of icon.
    add(&mut dirs, &["categories", "legacy", "mimetypes", "devices"]);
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
    let bytes = match path.extension()?.to_str()? {
        "png" => fs::read(path).ok()?,
        "svg" => {
            // Optional librsvg helper. Never invoke a shell or the launcher's Exec.
            let result = Command::new("timeout")
                .args([
                    "-k",
                    "0.1",
                    "0.5",
                    "rsvg-convert",
                    "-a",
                    "-w",
                    &size.to_string(),
                    "-h",
                    &size.to_string(),
                    "--",
                ])
                .arg(path)
                .output()
                .ok()?;
            if !result.status.success() {
                return None;
            }
            result.stdout
        }
        _ => return None,
    };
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
}

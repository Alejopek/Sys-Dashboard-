//! Index desktop launchers once and only decode the icons of visible applications.
use super::{ProcessRow, egui};
use std::{
    collections::HashMap,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, OnceLock, mpsc},
};

#[derive(Default)]
pub(super) struct ProcessIcons {
    worker: Option<Worker>,
    textures: HashMap<String, Option<egui::TextureHandle>>,
}

struct Worker {
    aliases: Arc<OnceLock<HashMap<String, String>>>,
    requests: mpsc::SyncSender<String>,
    results: mpsc::Receiver<(String, egui::ColorImage)>,
}

impl ProcessIcons {
    pub(super) fn get(&mut self, ctx: &egui::Context, row: &ProcessRow) -> Option<egui::TextureId> {
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(ctx.clone()));
        for (key, image) in worker.results.try_iter() {
            let texture = ctx.load_texture(&key, image, egui::TextureOptions::LINEAR);
            self.textures.insert(key, Some(texture));
        }
        let aliases = worker.aliases.get()?;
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
        let key = executable.and_then(lookup).or_else(|| lookup(&row.name))?;
        if let Some(entry) = self.textures.get(key) {
            return entry.as_ref().map(egui::TextureHandle::id);
        }
        if worker.requests.try_send(key.clone()).is_ok() {
            // A missing icon stays cached as None, so refreshes never retry it.
            self.textures.insert(key.clone(), None);
        }
        None
    }
}

impl Worker {
    fn start(ctx: egui::Context) -> Self {
        let (requests, queue) = mpsc::sync_channel::<String>(32);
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
            let dirs = icon_dirs(&roots);
            let _ = index.set(apps);
            ctx.request_repaint();
            for key in queue {
                if let Some(image) = load(&dirs, &key, 48)
                    && ready.send((key, image)).is_err()
                {
                    break;
                }
                // Batch bursts of thumbnails into a frame when scrolling.
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
        });
        Self {
            aliases,
            requests,
            results,
        }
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
    let mut dirs = Vec::new();
    let icon_roots = dirs::home_dir()
        .map(|home| home.join(".icons"))
        .into_iter()
        .chain(roots.iter().map(|p| p.join("icons")))
        .collect::<Vec<_>>();
    for theme in theme.as_deref().into_iter().chain(["hicolor", "Adwaita"]) {
        for root in &icon_roots {
            let base = root.join(theme);
            for size in [48, 64, 32, 128, 256, 24, 512, 16] {
                dirs.push(base.join(format!("{size}x{size}/apps")));
                dirs.push(base.join(format!("apps/{size}")));
            }
            dirs.push(base.join("scalable/apps"));
        }
    }
    dirs.extend(roots.iter().map(|p| p.join("pixmaps")));
    dirs.retain(|p| p.is_dir());
    dirs
}

fn data_roots() -> Vec<PathBuf> {
    let mut roots = dirs::data_dir().into_iter().collect::<Vec<_>>();
    let data = std::env::var_os("XDG_DATA_DIRS")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    roots.extend(std::env::split_paths(&data).filter(|p| p.is_absolute()));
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

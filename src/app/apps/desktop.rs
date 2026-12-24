//! Desktop launchers. They are only read, never executed.
use super::{Kind, basename, wrapper};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Launcher {
    /// Desktop file id, with its `.desktop` suffix.
    pub id: String,
    pub name: [String; 2],
    pub about: [String; 2],
    pub keywords: String,
    pub kind: Kind,
    pub icon: Option<String>,
    /// `Exec` without `env`, variables and field codes.
    pub argv: Vec<String>,
    pub try_exec: String,
    pub wm_class: String,
    pub flatpak: Option<String>,
    pub snap: Option<String>,
    pub appimage_version: Option<String>,
}

impl Launcher {
    /// The absolute program it starts, unless that is a shared interpreter or a wrapper.
    pub(super) fn binary(&self) -> Option<&str> {
        self.argv
            .first()
            .map(String::as_str)
            .filter(|p| p.starts_with('/') && !wrapper(basename(p)))
    }

    /// Equal for two launchers that start the same program.
    pub(super) fn identity(&self) -> Vec<String> {
        if let Some(id) = &self.flatpak {
            return vec![id.clone()];
        }
        let Some(program) = self.argv.first() else {
            return vec![self.id.clone()];
        };
        // For an interpreter the arguments say which program it is.
        if wrapper(basename(program)) {
            return self.argv.clone();
        }
        let path = find_program(program).and_then(|p| fs::canonicalize(p).ok());
        vec![path.map_or_else(|| program.clone(), |p| p.to_string_lossy().into_owned())]
    }
}

/// Every visible launcher. `dirs` go from the one that wins to the last fallback.
pub(super) fn scan(dirs: &[PathBuf], desktops: &str) -> Vec<Launcher> {
    let mut seen = HashSet::new();
    let mut launchers = Vec::new();
    for dir in dirs {
        let mut files = Vec::new();
        walk(dir, "", 0, &mut files);
        files.sort();
        for (id, path) in files {
            // The first file with an id wins, even when it hides the application.
            if seen.insert(id.clone())
                && let Some(body) = read(&path)
                && let Some(launcher) = parse(id, &body, desktops)
            {
                launchers.push(launcher);
            }
        }
    }
    launchers
}

fn walk(dir: &Path, prefix: &str, depth: u8, files: &mut Vec<(String, PathBuf)>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if path.is_dir() {
            // The depth limit also ends symlink loops.
            if depth < 4 {
                walk(&path, &format!("{prefix}{name}-"), depth + 1, files);
            }
        } else if name.ends_with(".desktop") {
            files.push((format!("{prefix}{name}"), path));
        }
    }
}

fn read(path: &Path) -> Option<String> {
    let metadata = path.metadata().ok()?;
    (metadata.is_file() && metadata.len() <= 1024 * 1024)
        .then(|| fs::read_to_string(path).ok())
        .flatten()
}

fn parse(id: String, body: &str, desktops: &str) -> Option<Launcher> {
    let mut keys = HashMap::new();
    let section = body
        .lines()
        .map(str::trim)
        .skip_while(|&line| line != "[Desktop Entry]")
        .skip(1);
    for line in section.take_while(|line| !line.starts_with('[')) {
        if let Some((key, value)) = line.split_once('=') {
            keys.entry(key.trim_end()).or_insert(value.trim_start());
        }
    }
    let get = |key: &str| keys.get(key).copied().filter(|v| !v.is_empty());
    let flag = |key| get(key) == Some("true");
    let listed = |key| {
        get(key).map(|list| {
            list.split(';')
                .any(|item| !item.is_empty() && desktops.split(':').any(|d| d == item))
        })
    };
    if get("Type") != Some("Application")
        || flag("NoDisplay")
        || flag("Hidden")
        || listed("OnlyShowIn") == Some(false)
        || listed("NotShowIn") == Some(true)
        || get("TryExec").is_some_and(|p| find_program(&unescape(p)).is_none())
    {
        return None;
    }
    let spanish = |key: &str| {
        get(&format!("{key}[es]")).or_else(|| {
            let prefix = format!("{key}[es_");
            keys.iter()
                .filter(|(k, v)| k.starts_with(&prefix) && !v.is_empty())
                .min_by_key(|(k, _)| **k)
                .map(|(_, v)| *v)
        })
    };
    let text = |key| {
        let english = get(key).map(unescape)?;
        let local = spanish(key).map_or_else(|| english.clone(), unescape);
        Some([local, english])
    };
    Some(Launcher {
        name: text("Name")?,
        about: text("Comment")
            .or_else(|| text("GenericName"))
            .unwrap_or_default(),
        keywords: ["GenericName", "Keywords"]
            .into_iter()
            .filter_map(text)
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        kind: kind(get("Categories").unwrap_or_default()),
        icon: get("Icon").map(unescape),
        argv: command(&unescape(get("Exec").unwrap_or_default())),
        try_exec: get("TryExec").map(unescape).unwrap_or_default(),
        wm_class: get("StartupWMClass").map(unescape).unwrap_or_default(),
        flatpak: get("X-Flatpak").map(unescape),
        snap: get("X-SnapInstanceName").map(unescape),
        appimage_version: get("X-AppImage-Version").map(unescape),
        id,
    })
}

/// The first group that matches wins, so the order settles launchers with several.
fn kind(categories: &str) -> Kind {
    const RULES: [(Kind, &[&str]); 15] = [
        (Kind::Games, &["Game", "Games"]),
        (Kind::Development, &["Development", "IDE"]),
        (Kind::Office, &["Office"]),
        (Kind::Learning, &["Education", "Science"]),
        (Kind::Graphics, &["Graphics"]),
        (Kind::Media, &["AudioVideo", "Audio", "Video"]),
        (
            Kind::Internet,
            &["Network", "WebBrowser", "Email", "InstantMessaging", "Chat"],
        ),
        (
            Kind::System,
            &[
                "System",
                "Settings",
                "TerminalEmulator",
                "PackageManager",
                "Monitor",
                "Security",
                "HardwareSettings",
                "DesktopSettings",
            ],
        ),
        (Kind::Utilities, &["Utility"]),
        // Launchers without a main category often still say what they do.
        (
            Kind::Games,
            &["ArcadeGame", "ActionGame", "Emulator", "LogicGame"],
        ),
        (
            Kind::Development,
            &["WebDevelopment", "Building", "Debugger", "GUIDesigner"],
        ),
        (
            Kind::Media,
            &[
                "Player",
                "Music",
                "Mixer",
                "Recorder",
                "TV",
                "AudioVideoEditing",
            ],
        ),
        (
            Kind::Graphics,
            &["Photography", "2DGraphics", "3DGraphics", "RasterGraphics"],
        ),
        (
            Kind::Internet,
            &[
                "FileTransfer",
                "P2P",
                "RemoteAccess",
                "VideoConference",
                "News",
            ],
        ),
        (
            Kind::Utilities,
            &[
                "Accessibility",
                "Archiving",
                "Calculator",
                "Clock",
                "Documentation",
                "FileManager",
                "FileTools",
                "TextEditor",
                "TextTools",
                "Viewer",
            ],
        ),
    ];
    RULES
        .iter()
        .find(|(_, names)| categories.split(';').any(|c| names.contains(&c.trim())))
        .map_or(Kind::Other, |&(kind, _)| kind)
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s' | 'n' | 't' | 'r') => out.push(' '),
            Some('\\') => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// Split `Exec` into the program and its arguments.
fn command(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match (c, quote) {
            ('\\', Some('"')) => word.extend(chars.next()),
            ('"' | '\'', None) => quote = Some(c),
            (c, Some(q)) if c == q => quote = None,
            (c, None) if c.is_whitespace() => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            (c, _) => word.push(c),
        }
    }
    words.push(word);
    words.retain(|w| !w.is_empty() && !(w.len() == 2 && w.starts_with('%')));
    let mut env = false;
    let mut skip = 0;
    while let Some(word) = words.get(skip) {
        if basename(word) == "env" {
            env = true;
        } else if env && matches!(word.as_str(), "-u" | "--unset") {
            skip += 1;
        } else if !(env && word.starts_with('-') || word.contains('=') && !word.starts_with('/')) {
            break;
        }
        skip += 1;
    }
    words.drain(..skip.min(words.len()));
    words
}

fn find_program(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        let path = PathBuf::from(program);
        return path.is_file().then_some(path);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|path| path.is_file())
}

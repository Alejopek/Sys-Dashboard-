//! Package databases: pacman is read from disk, Flatpak is asked once.
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::Path,
    process::Command,
};

#[derive(Default)]
pub(super) struct Package {
    pub name: String,
    pub version: String,
    pub about: String,
    pub size: u64,
    pub installed: i64,
    pub aur: bool,
    pub explicit: bool,
    /// Names in `usr/bin`.
    pub bins: Vec<String>,
    /// Desktop ids in `usr/share/applications`.
    pub launchers: Vec<String>,
}

#[derive(Default)]
pub(super) struct Pacman {
    pub packages: Vec<Package>,
    /// Which package owns each of the requested paths.
    pub owners: HashMap<String, usize>,
}

/// Read the local database. `wanted` are paths without the leading slash.
pub(super) fn pacman(local: &Path, wanted: &HashSet<&str>) -> Pacman {
    let mut dirs: Vec<_> = fs::read_dir(local)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    dirs.sort_unstable();
    let mut pacman = Pacman::default();
    let mut buffer = Vec::new();
    for dir in dirs {
        if !read(&dir.join("desc"), &mut buffer) {
            continue;
        }
        let mut package = describe(&String::from_utf8_lossy(&buffer));
        if package.name.is_empty() {
            continue;
        }
        if read(&dir.join("files"), &mut buffer) {
            let index = pacman.packages.len();
            let lines = buffer
                .split(|&b| b == b'\n')
                .skip_while(|&line| line != b"%FILES%")
                .skip(1)
                .take_while(|line| !line.is_empty());
            for line in lines.filter(|line| !line.ends_with(b"/")) {
                let Ok(path) = std::str::from_utf8(line) else {
                    continue;
                };
                if let Some(bin) = path.strip_prefix("usr/bin/") {
                    package.bins.push(bin.to_owned());
                } else if let Some(file) = path.strip_prefix("usr/share/applications/")
                    && file.ends_with(".desktop")
                {
                    package.launchers.push(file.replace('/', "-"));
                }
                if wanted.contains(path) {
                    pacman.owners.insert(path.to_owned(), index);
                }
            }
        }
        pacman.packages.push(package);
    }
    pacman
}

/// Replace `buffer` with the file. The largest file lists are a few megabytes.
fn read(path: &Path, buffer: &mut Vec<u8>) -> bool {
    buffer.clear();
    File::open(path).is_ok_and(|file| file.take(32 << 20).read_to_end(buffer).is_ok())
}

fn describe(desc: &str) -> Package {
    let mut package = Package {
        explicit: true,
        ..Package::default()
    };
    let mut lines = desc.lines();
    while let Some(line) = lines.next() {
        if !line.starts_with('%') {
            continue;
        }
        let value = lines.next().unwrap_or_default();
        match line {
            "%NAME%" => package.name = value.to_owned(),
            "%VERSION%" => package.version = value.to_owned(),
            "%DESC%" => package.about = value.to_owned(),
            "%SIZE%" => package.size = value.parse().unwrap_or_default(),
            "%INSTALLDATE%" => package.installed = value.parse().unwrap_or_default(),
            "%REASON%" => package.explicit = value == "0",
            "%VALIDATION%" => package.aur = value == "none",
            _ => {}
        }
    }
    package
}

pub(super) struct Flatpak {
    pub version: String,
    pub size: u64,
}

/// Installed applications by id, from the system and the user installation.
pub(super) fn flatpak() -> HashMap<String, Flatpak> {
    Command::new("timeout")
        .args(["-k", "1", "5", "flatpak", "list", "--app"])
        .arg("--columns=application,version,size")
        // A fixed locale keeps the decimal point.
        .env("LC_ALL", "C.UTF-8")
        .output()
        .ok()
        .filter(|result| result.status.success())
        .map(|result| parse_flatpak(&String::from_utf8_lossy(&result.stdout)))
        .unwrap_or_default()
}

pub(super) fn parse_flatpak(list: &str) -> HashMap<String, Flatpak> {
    list.lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let id = columns.next().filter(|id| !id.is_empty())?;
            let version = columns.next().unwrap_or_default().to_owned();
            let size = bytes(columns.next().unwrap_or_default());
            Some((id.to_owned(), Flatpak { version, size }))
        })
        .collect()
}

/// `"7.9 MB"` to bytes. Flatpak uses decimal units.
fn bytes(text: &str) -> u64 {
    let text = text.trim();
    let split = text
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let scale = match unit.trim_start().chars().next() {
        Some('k' | 'K') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        Some('T') => 1e12,
        _ => 1.,
    };
    (number.parse::<f64>().unwrap_or_default() * scale) as u64
}

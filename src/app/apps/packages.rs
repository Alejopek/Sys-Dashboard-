//! Package databases. They are read from disk, except the ones of rpm and Flatpak, which only
//! their own tools read in every version.
use super::Origin;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(super) struct Package {
    pub name: String,
    /// What it was built from. The pieces of one program share it.
    pub source: String,
    pub version: String,
    pub about: String,
    pub size: u64,
    pub installed: i64,
    pub origin: Origin,
    /// Installed on request, not as a dependency or as part of the base system.
    pub explicit: bool,
    /// Names of its programs.
    pub bins: Vec<String>,
    /// Desktop ids in `usr/share/applications`.
    pub launchers: Vec<String>,
}

impl Package {
    fn new(origin: Origin) -> Self {
        Self {
            name: String::new(),
            source: String::new(),
            version: String::new(),
            about: String::new(),
            size: 0,
            installed: 0,
            origin,
            explicit: false,
            bins: Vec::new(),
            launchers: Vec::new(),
        }
    }
}

/// Every package of the system, whatever manages it.
#[derive(Default)]
pub(super) struct Packages {
    pub all: Vec<Package>,
    /// Which package owns each of the requested paths.
    pub owners: HashMap<String, usize>,
}

impl Packages {
    /// Note one file of the package that is about to be added. `path` has no leading slash.
    fn file(&mut self, package: &mut Package, path: &str, wanted: &HashSet<&str>) {
        let program = ["usr/bin/", "bin/", "usr/games/"]
            .iter()
            .find_map(|dir| path.strip_prefix(dir))
            .filter(|name| !name.is_empty() && !name.contains('/'));
        if let Some(program) = program {
            package.bins.push(program.to_owned());
        } else if let Some(file) = path.strip_prefix("usr/share/applications/")
            && file.ends_with(".desktop")
        {
            package.launchers.push(file.replace('/', "-"));
        }
        if wanted.contains(path) {
            self.owners.insert(path.to_owned(), self.all.len());
        }
    }

    /// Read the local database of pacman. `wanted` are paths without the leading slash.
    pub(super) fn pacman(&mut self, local: &Path, wanted: &HashSet<&str>) {
        let mut dirs: Vec<_> = entries(local).collect();
        dirs.sort_unstable();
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
                let lines = buffer
                    .split(|&b| b == b'\n')
                    .skip_while(|&line| line != b"%FILES%")
                    .skip(1)
                    .take_while(|line| !line.is_empty());
                for path in lines.filter_map(|line| std::str::from_utf8(line).ok()) {
                    self.file(&mut package, path, wanted);
                }
            }
            self.all.push(package);
        }
    }

    /// Read the database of dpkg, and from apt what was installed only as a dependency.
    pub(super) fn dpkg(&mut self, dpkg: &Path, apt: &Path, wanted: &HashSet<&str>) {
        let mut buffer = Vec::new();
        let mut automatic = HashSet::new();
        read(apt, &mut buffer);
        let states = String::from_utf8_lossy(&buffer).into_owned();
        for block in states.split("\n\n") {
            if field(block, "Auto-Installed") == "1" {
                automatic.insert(field(block, "Package"));
            }
        }
        read(&dpkg.join("status"), &mut buffer);
        let status = String::from_utf8_lossy(&buffer).into_owned();
        for block in status.split("\n\n") {
            let name = field(block, "Package");
            if name.is_empty() || !field(block, "Status").ends_with(" installed") {
                continue;
            }
            let mut package = Package {
                name: name.to_owned(),
                source: match field(block, "Source").split_whitespace().next() {
                    Some(source) => source.to_owned(),
                    None => name.to_owned(),
                },
                version: field(block, "Version").to_owned(),
                about: field(block, "Description").to_owned(),
                // In kibibytes.
                size: field(block, "Installed-Size")
                    .parse::<u64>()
                    .unwrap_or_default()
                    * 1024,
                explicit: !automatic.contains(name) && field(block, "Priority") != "required",
                ..Package::new(Origin::Deb)
            };
            let info = dpkg.join("info");
            let mut list = info.join(format!("{name}.list"));
            if !list.is_file() {
                // Libraries that can be installed for several architectures.
                list = info.join(format!("{name}:{}.list", field(block, "Architecture")));
            }
            package.installed = super::modified(&list);
            if read(&list, &mut buffer) {
                let lines = buffer.split(|&b| b == b'\n');
                for path in lines.filter_map(|line| std::str::from_utf8(line).ok()) {
                    self.file(&mut package, path.trim_start_matches('/'), wanted);
                }
            }
            self.all.push(package);
        }
    }

    /// Ask rpm, whose database has had three formats.
    pub(super) fn rpm(&mut self, requested: &HashSet<String>, wanted: &HashSet<&str>) {
        const FORMAT: &str = "\t%{NAME}\t%{VERSION}-%{RELEASE}\t%{LONGSIZE}\t%{INSTALLTIME}\t%{SOURCERPM}\t%{SUMMARY}\n[%{FILENAMES}\n]";
        let child = Command::new("timeout")
            .args(["-k", "1", "20", "rpm", "-qa", "--qf", FORMAT])
            .env("LC_ALL", "C.UTF-8")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        if let Some(output) = child.stdout.take() {
            self.parse_rpm(BufReader::with_capacity(1 << 16, output), requested, wanted);
        }
        let _ = child.wait();
    }

    /// A line that starts with a tab opens a package and the ones after it are its files.
    /// They are read one by one, because all together take tens of megabytes.
    pub(super) fn parse_rpm(
        &mut self,
        mut output: impl BufRead,
        requested: &HashSet<String>,
        wanted: &HashSet<&str>,
    ) {
        let mut package: Option<Package> = None;
        let mut line = Vec::new();
        loop {
            line.clear();
            let ended = !output.read_until(b'\n', &mut line).is_ok_and(|n| n > 0);
            let text = String::from_utf8_lossy(&line);
            let text = text.trim_end_matches('\n');
            if ended || text.starts_with('\t') {
                self.all.extend(package.take());
            }
            if ended {
                return;
            }
            if let Some(header) = text.strip_prefix('\t') {
                let mut values = header.splitn(6, '\t');
                let mut value = || values.next().unwrap_or_default();
                let name = value().to_owned();
                package = Some(Package {
                    explicit: requested.contains(&name),
                    name,
                    version: value().to_owned(),
                    size: value().parse().unwrap_or_default(),
                    installed: value().parse().unwrap_or_default(),
                    source: value().to_owned(),
                    about: value().to_owned(),
                    ..Package::new(Origin::Rpm)
                });
            } else if let Some(package) = &mut package {
                self.file(package, text.trim_start_matches('/'), wanted);
            }
        }
    }

    /// Distributions split a program into pieces such as `vlc-plugin-base`. Their space
    /// belongs to the program that brought them.
    pub(super) fn join_pieces(&mut self) {
        let programs: HashMap<&str, usize> = self
            .all
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.launchers.is_empty() || p.explicit && !p.bins.is_empty())
            .map(|(i, p)| (p.name.as_str(), i))
            .collect();
        let mut extra = vec![0u64; self.all.len()];
        for piece in &self.all {
            if piece.explicit || !piece.launchers.is_empty() || piece.source.is_empty() {
                continue;
            }
            let mut name = piece.name.as_str();
            while let Some((shorter, _)) = name.rsplit_once('-') {
                name = shorter;
                if let Some(&i) = programs.get(name)
                    && self.all[i].source == piece.source
                {
                    extra[i] = extra[i].saturating_add(piece.size);
                    break;
                }
            }
        }
        for (package, extra) in self.all.iter_mut().zip(extra) {
            package.size = package.size.saturating_add(extra);
        }
    }

    /// Read what each snap says about itself. The images are private, but not their size.
    pub(super) fn snap(&mut self, mounts: &Path, images: &Path) {
        let mut dirs: Vec<_> = entries(mounts).collect();
        dirs.sort_unstable();
        for dir in dirs {
            let name = super::basename(&dir.to_string_lossy()).to_owned();
            let current = dir.join("current");
            let Ok(revision) = fs::read_link(&current) else {
                continue;
            };
            let mut buffer = Vec::new();
            if !read(&current.join("meta/snap.yaml"), &mut buffer) {
                continue;
            }
            let yaml = String::from_utf8_lossy(&buffer);
            let mut bins: Vec<String> = Vec::new();
            let apps = yaml
                .lines()
                .skip_while(|line| line.trim_end() != "apps:")
                .skip(1)
                .take_while(|line| line.starts_with(' ') || line.is_empty());
            for line in apps.filter_map(|line| line.strip_prefix("  ")) {
                if !line.starts_with([' ', '#']) {
                    bins.extend(line.trim_end().strip_suffix(':').map(str::to_owned));
                } else if line.trim_start().starts_with("daemon:") {
                    // Services run on their own.
                    bins.pop();
                }
            }
            // Bases and shared content have no programs.
            if bins.is_empty() || matches!(field(&yaml, "type"), "base" | "snapd" | "os") {
                continue;
            }
            let image = images.join(format!("{name}_{}.snap", revision.to_string_lossy()));
            let unquoted = |key| field(&yaml, key).trim_matches(['"', '\'']).to_owned();
            self.all.push(Package {
                version: unquoted("version"),
                about: unquoted("summary"),
                size: image.metadata().map_or(0, |m| m.len()),
                installed: super::modified(&image),
                explicit: true,
                bins,
                name,
                ..Package::new(Origin::Snap)
            });
        }
    }
}

/// What the user asked dnf or zypper for. Empty when neither says it.
// shortcut: dnf 4 (RHEL 9 and older) keeps this in SQLite and lists no terminal programs, read it if someone needs it.
pub(super) fn requested(dnf: &Path) -> HashSet<String> {
    fs::read_to_string(dnf)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains("\"User\"") || line.contains("\"External User\""))
        .filter_map(|line| {
            let name = line.trim_start().strip_prefix('"')?.split_once('"')?.0;
            Some(name.rsplit_once('.')?.0.to_owned())
        })
        .collect()
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

/// The value of `key: value` at the start of a line.
fn field<'a>(block: &'a str, key: &str) -> &'a str {
    block
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
        .unwrap_or_default()
        .trim()
}

/// Replace `buffer` with the file. The largest file lists are a few megabytes.
fn read(path: &Path, buffer: &mut Vec<u8>) -> bool {
    buffer.clear();
    File::open(path).is_ok_and(|file| file.take(32 << 20).read_to_end(buffer).is_ok())
}

fn describe(desc: &str) -> Package {
    let mut package = Package {
        explicit: true,
        ..Package::new(Origin::Repository)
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
            "%BASE%" => package.source = value.to_owned(),
            "%DESC%" => package.about = value.to_owned(),
            "%SIZE%" => package.size = value.parse().unwrap_or_default(),
            "%INSTALLDATE%" => package.installed = value.parse().unwrap_or_default(),
            "%REASON%" => package.explicit = value == "0",
            "%VALIDATION%" if value == "none" => package.origin = Origin::Aur,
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

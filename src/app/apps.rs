//! Installed applications and programs, collected once on a worker and grouped by kind.
mod desktop;
mod packages;

use super::{
    ProcessRow, egui,
    process_groups::{ProcessGroups, shared_runtime},
    process_icons, tr,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant, SystemTime},
};

/// Sections in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Internet,
    Development,
    Office,
    Media,
    Graphics,
    Games,
    Learning,
    System,
    Utilities,
    /// Programs without a launcher that run in a terminal.
    Terminal,
    Other,
}

impl Kind {
    pub(super) const ALL: [Self; 11] = [
        Self::Internet,
        Self::Development,
        Self::Office,
        Self::Media,
        Self::Graphics,
        Self::Games,
        Self::Learning,
        Self::System,
        Self::Utilities,
        Self::Terminal,
        Self::Other,
    ];

    /// Spanish and English.
    pub(super) fn labels(self) -> [&'static str; 2] {
        match self {
            Self::Internet => ["Internet"; 2],
            Self::Development => ["Desarrollo", "Development"],
            Self::Office => ["Oficina", "Office"],
            Self::Media => ["Audio y video", "Audio and video"],
            Self::Graphics => ["Gráficos", "Graphics"],
            Self::Games => ["Juegos", "Games"],
            Self::Learning => ["Educación", "Education"],
            Self::System => ["Sistema", "System"],
            Self::Utilities => ["Utilidades", "Utilities"],
            Self::Terminal => ["Terminal"; 2],
            Self::Other => ["Otras", "Other"],
        }
    }

    pub(super) fn label(self) -> &'static str {
        let [es, en] = self.labels();
        tr(es, en)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// Signed package from a repository.
    Repository,
    /// Built on this machine, which on Arch usually means the AUR.
    Aur,
    Deb,
    Rpm,
    Snap,
    Flatpak,
    AppImage,
    /// A launcher that no package owns.
    Local,
}

#[derive(Clone, Debug)]
pub(super) struct Installed {
    /// Desktop file id, or the package name for terminal programs. Unique and stable.
    pub id: String,
    /// Spanish and English.
    pub name: [String; 2],
    pub about: [String; 2],
    /// Generic names and keywords in both languages, only for the search.
    pub keywords: String,
    pub kind: Kind,
    pub origin: Origin,
    /// Icon name or absolute path for `ProcessIcons::artwork`.
    pub icon: Option<String>,
    pub package: Option<String>,
    pub version: String,
    /// Bytes on disk of the whole package. `0` when unknown.
    pub size: u64,
    /// Unix seconds. `0` when unknown.
    pub installed: i64,
    /// Executable names in lower case, to find the application among the processes.
    pub programs: Vec<String>,
}

/// One section with its members sorted by name.
#[derive(Clone, Debug)]
pub(super) struct Folder {
    pub kind: Kind,
    /// Indices of `Library::apps`.
    pub apps: Vec<usize>,
    /// Bytes on disk, counting a package shared by several launchers once.
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Library {
    pub apps: Vec<Installed>,
    /// Only sections with members, in the order of `Kind::ALL`.
    pub folders: Vec<Folder>,
    pub size: u64,
}

impl Library {
    /// How much each section weighs: its space, or its applications when no size is known.
    pub(super) fn weights(&self) -> Vec<f32> {
        let weight = |folder: &Folder| match self.size {
            0 => folder.apps.len() as f32,
            _ => folder.size as f32,
        };
        self.folders.iter().map(weight).collect()
    }
}

/// What a running application uses right now, helpers included.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Usage {
    pub cpu: f32,
    pub memory: u64,
}

/// Holds the library and refreshes it when something was installed or removed.
#[derive(Default)]
pub(super) struct Shelf {
    library: Option<Library>,
    pending: Option<Receiver<Scan>>,
    usage: Vec<Option<Usage>>,
    /// Lower case executable name to index of `Library::apps`.
    programs: HashMap<String, usize>,
    groups: ProcessGroups,
    checked: Option<Instant>,
    watched: Vec<PathBuf>,
    stamp: Vec<Option<SystemTime>>,
}

const RECHECK: Duration = Duration::from_secs(5);

impl Shelf {
    /// Call on every frame of the page. Starts the worker and picks up its answer.
    pub(super) fn load(&mut self, ctx: &egui::Context) {
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(scan) => self.accept(scan),
                Err(TryRecvError::Empty) => return,
                // The worker died. Keep what we had, or show nothing instead of waiting forever.
                Err(TryRecvError::Disconnected) => {
                    self.library.get_or_insert_default();
                }
            }
            self.pending = None;
        }
        if self.checked.is_some_and(|at| at.elapsed() < RECHECK) {
            return;
        }
        let first = self.checked.is_none();
        self.checked = Some(Instant::now());
        if first {
            self.watched = Sources::system().watched();
        }
        let stamp = stamp(&self.watched);
        if first || stamp != self.stamp {
            // Taken before the scan, so a change during it causes another one.
            self.stamp = stamp;
            let (send, receive) = mpsc::sync_channel(1);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(Sources::system().scan());
                ctx.request_repaint();
            });
            self.pending = Some(receive);
        }
    }

    fn accept(&mut self, scan: Scan) {
        // Indices change with every scan, so carry the running totals over by id.
        let mut running: HashMap<&str, Usage> = self
            .library
            .iter()
            .flat_map(|library| library.apps.iter().zip(&self.usage))
            .filter_map(|(app, usage)| Some((app.id.as_str(), (*usage)?)))
            .collect();
        self.usage = scan
            .library
            .apps
            .iter()
            .map(|app| running.remove(app.id.as_str()))
            .collect();
        self.programs = scan.programs;
        self.library = Some(scan.library);
    }

    /// `None` until the first scan ends.
    pub(super) fn library(&self) -> Option<&Library> {
        self.library.as_ref()
    }

    /// Recompute after a new process snapshot.
    pub(super) fn track(&mut self, rows: &[ProcessRow]) {
        self.usage.fill(None);
        if self.programs.is_empty() {
            return;
        }
        self.groups.invalidate();
        self.groups.update(rows);
        let find = |name: &str| {
            let name = name.to_lowercase();
            (!shared_runtime(&name))
                .then(|| self.programs.get(&name))
                .flatten()
        };
        for group in &self.groups.groups {
            // The root comes first, so helpers are charged to the application that owns them.
            let app = group.members.iter().find_map(|&i| {
                let row = &rows[i];
                // `/usr/lib/libreoffice/program/soffice.bin` only names its application in the path.
                let home = ["/usr/lib/", "/opt/"]
                    .iter()
                    .find_map(|base| row.executable.strip_prefix(base)?.split_once('/'));
                find(basename(&row.executable))
                    .or_else(|| find(&row.name))
                    .or_else(|| find(home?.0))
            });
            if let Some(usage) = app.and_then(|&i| self.usage.get_mut(i)) {
                let usage = usage.get_or_insert_default();
                usage.cpu += group.cpu;
                usage.memory = usage.memory.saturating_add(group.memory);
            }
        }
    }

    /// Usage of `Library::apps[i]`, or `None` when it is not running.
    pub(super) fn usage(&self, i: usize) -> Option<Usage> {
        self.usage.get(i).copied().flatten()
    }
}

fn stamp(paths: &[PathBuf]) -> Vec<Option<SystemTime>> {
    paths
        .iter()
        .map(|path| fs::metadata(path).and_then(|m| m.modified()).ok())
        .collect()
}

struct Scan {
    library: Library,
    programs: HashMap<String, usize>,
}

/// Everything a scan reads, so tests can point it at fixtures.
#[derive(Default)]
struct Sources {
    /// `applications` directories, the one that wins first.
    launchers: Vec<PathBuf>,
    pacman: PathBuf,
    dpkg: PathBuf,
    /// What apt installed on its own.
    apt: PathBuf,
    /// Databases of rpm. Only their date is read here.
    rpm: Vec<PathBuf>,
    /// Why dnf installed each package.
    dnf: PathBuf,
    /// Mounted snaps and their images.
    snap: [PathBuf; 2],
    /// Flatpak installations.
    flatpak: Vec<PathBuf>,
    home: PathBuf,
    /// `XDG_CURRENT_DESKTOP`.
    desktops: String,
}

impl Sources {
    /// Tests must not depend on the machine they run on.
    fn system() -> Self {
        if cfg!(test) {
            Self::default()
        } else {
            Self::machine()
        }
    }

    fn machine() -> Self {
        let mut flatpak = vec![PathBuf::from("/var/lib/flatpak")];
        flatpak.extend(dirs::data_dir().map(|data| data.join("flatpak")));
        Self {
            launchers: process_icons::data_roots()
                .iter()
                .map(|root| root.join("applications"))
                .collect(),
            pacman: "/var/lib/pacman/local".into(),
            dpkg: "/var/lib/dpkg".into(),
            apt: "/var/lib/apt/extended_states".into(),
            rpm: ["/usr/lib/sysimage/rpm", "/var/lib/rpm"]
                .iter()
                .flat_map(|dir| {
                    ["rpmdb.sqlite", "Packages.db", "Packages"].map(|f| Path::new(dir).join(f))
                })
                .filter(|path| path.is_file())
                .collect(),
            dnf: "/usr/lib/sysimage/libdnf5/packages.toml".into(),
            snap: [
                ["/snap", "/var/lib/snapd/snap"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|dir| dir.is_dir())
                    .unwrap_or_default(),
                "/var/lib/snapd/snaps".into(),
            ],
            flatpak,
            home: dirs::home_dir().unwrap_or_default(),
            desktops: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        }
    }

    fn watched(&self) -> Vec<PathBuf> {
        let mut watched = self.launchers.clone();
        if !self.pacman.as_os_str().is_empty() {
            watched.push(self.pacman.clone());
            // A package is described after its folder appears. The lock goes away at the end.
            watched.push(self.pacman.with_file_name("db.lck"));
        }
        watched.push(self.dpkg.join("status"));
        watched.extend(self.rpm.iter().cloned());
        watched.extend(self.snap.iter().cloned());
        watched
    }

    fn scan(&self) -> Scan {
        let exported = self
            .flatpak
            .iter()
            .any(|base| base.join("exports/share").is_dir());
        std::thread::scope(|scope| {
            // `flatpak list` is slow to start, so it runs beside the other readers.
            let flatpaks = exported.then(|| scope.spawn(packages::flatpak));
            let launchers = desktop::scan(&self.launchers, &self.desktops);
            let owned: HashSet<&str> = launchers
                .iter()
                .filter_map(|l| l.binary()?.strip_prefix('/'))
                .collect();
            let mut packages = packages::Packages::default();
            packages.pacman(&self.pacman, &owned);
            packages.dpkg(&self.dpkg, &self.apt, &owned);
            if !self.rpm.is_empty() {
                packages.rpm(&packages::requested(&self.dnf), &owned);
            }
            packages.snap(&self.snap[0], &self.snap[1]);
            packages.join_pieces();
            let flatpaks = flatpaks
                .and_then(|worker| worker.join().ok())
                .unwrap_or_default();
            self.assemble(launchers, &packages, &flatpaks)
        })
    }

    fn assemble(
        &self,
        launchers: Vec<desktop::Launcher>,
        packages: &packages::Packages,
        flatpaks: &HashMap<String, packages::Flatpak>,
    ) -> Scan {
        let by_id: HashMap<&str, usize> = packages
            .all
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.launchers.iter().map(move |id| (id.as_str(), i)))
            .collect();
        let snaps: HashMap<&str, usize> = packages
            .all
            .iter()
            .enumerate()
            .filter(|(_, p)| p.origin == Origin::Snap)
            .map(|(i, p)| (p.name.as_str(), i))
            .collect();
        let mut packaged = HashSet::new();
        let mut same: HashMap<([String; 2], Vec<String>), usize> = HashMap::new();
        let mut entries: Vec<Entry> = Vec::new();
        for launcher in launchers {
            let binary = launcher.binary().map(str::to_owned);
            // A launcher that starts something in the home folder is not the packaged program.
            let private = binary
                .as_deref()
                .is_some_and(|b| !self.home.as_os_str().is_empty() && self.starts_at_home(b));
            let listed = match &launcher.snap {
                Some(name) => snaps.get(name.as_str()).copied(),
                None => by_id.get(launcher.id.as_str()).copied(),
            };
            // The package stays represented by this launcher, even when it replaces it.
            packaged.extend(listed);
            let package = if launcher.flatpak.is_some() || private {
                None
            } else {
                listed.or_else(|| {
                    packages
                        .owners
                        .get(binary.as_deref()?.strip_prefix('/')?)
                        .copied()
                })
            };
            packaged.extend(package);
            let key = (
                launcher.name.clone().map(|n| n.to_lowercase()),
                launcher.identity(),
            );
            let entry = self.entry(launcher, package.map(|i| &packages.all[i]), flatpaks);
            match same.get(&key) {
                Some(&i) => {
                    if entries[i].app.package.is_none() && entry.app.package.is_some() {
                        entries[i] = entry;
                    }
                }
                None => {
                    same.insert(key, entries.len());
                    entries.push(entry);
                }
            }
        }
        for (i, package) in packages.all.iter().enumerate() {
            if package.explicit && !package.bins.is_empty() && !packaged.contains(&i) {
                entries.push(Entry::terminal(package));
            }
        }
        build(entries)
    }

    fn starts_at_home(&self, binary: &str) -> bool {
        Path::new(binary).starts_with(&self.home)
    }

    fn entry(
        &self,
        launcher: desktop::Launcher,
        package: Option<&packages::Package>,
        flatpaks: &HashMap<String, packages::Flatpak>,
    ) -> Entry {
        let program = launcher.argv.first().map_or("", |p| basename(p));
        let appimage = program.to_ascii_lowercase().ends_with(".appimage");
        let mut programs = Vec::new();
        for name in [program, basename(&launcher.try_exec)] {
            if !wrapper(name) {
                programs.push(name.to_owned());
            }
        }
        programs.extend(
            launcher
                .argv
                .iter()
                .find_map(|a| a.strip_prefix("--command="))
                .map(|c| basename(c).to_owned()),
        );
        programs.push(launcher.wm_class.clone());
        let starts = program.to_lowercase();

        let binary = launcher.binary().map(str::to_owned);
        let mut app = Installed {
            id: launcher.id,
            name: launcher.name,
            about: launcher.about,
            keywords: launcher.keywords,
            kind: launcher.kind,
            origin: Origin::Local,
            icon: launcher.icon,
            package: None,
            version: String::new(),
            size: 0,
            installed: 0,
            programs: Vec::new(),
        };
        let mut size_key = app.id.clone();
        if let Some(id) = launcher.flatpak {
            app.origin = Origin::Flatpak;
            if let Some(found) = flatpaks.get(&id) {
                app.version.clone_from(&found.version);
                app.size = found.size;
            }
            app.installed = self
                .flatpak
                .iter()
                .map(|base| modified(&base.join("app").join(&id)))
                .find(|&at| at > 0)
                .unwrap_or_default();
            size_key = format!("flatpak:{id}");
            app.package = Some(id);
        } else if let Some(package) = package {
            app.origin = package.origin;
            app.version.clone_from(&package.version);
            app.size = package.size;
            app.installed = package.installed;
            app.package = Some(package.name.clone());
            size_key = Entry::key(package);
            let stem = package
                .name
                .trim_end_matches("-bin")
                .trim_end_matches("-git");
            programs.push(stem.to_owned());
            programs.extend(
                package
                    .bins
                    .iter()
                    .filter(|b| **b == package.name || *b == stem)
                    .cloned(),
            );
        } else {
            if appimage {
                app.origin = Origin::AppImage;
                for name in &mut app.name {
                    let (bare, version) = split_version(name);
                    if !version.is_empty() {
                        app.version = version.to_owned();
                        *name = bare.to_owned();
                    }
                }
            }
            // The rest of a program in the system folders is elsewhere, so its size says nothing.
            if let Some(path) = binary
                && !["/usr/", "/bin/", "/snap/", "/var/"]
                    .iter()
                    .any(|dir| path.starts_with(dir))
                && let Ok(file) = fs::metadata(&path)
                && file.is_file()
            {
                app.size = file.len();
                app.installed = modified(Path::new(&path));
                size_key = path;
            }
        }
        if appimage {
            if let Some(version) = launcher.appimage_version {
                app.version = version;
            }
            // Its processes run from a temporary mount, so only the name can identify them.
            let name = app.name[1].to_lowercase();
            programs.extend([name.replace(' ', "-"), name.replace(' ', ""), name]);
        }
        for name in &mut programs {
            *name = name.to_lowercase();
        }
        programs.retain(|p| !p.is_empty() && !shared_runtime(p));
        programs.sort_unstable();
        programs.dedup();
        app.programs = programs;
        Entry {
            starts,
            args: launcher.argv.len(),
            app,
            size_key,
        }
    }
}

struct Entry {
    app: Installed,
    /// Launchers with the same key share their bytes on disk.
    size_key: String,
    /// The program in `Exec`, in lower case.
    starts: String,
    /// Arguments in `Exec`. The plain launcher of a program has the fewest.
    args: usize,
}

impl Entry {
    /// The same program can come from the distribution and from Snap.
    fn key(package: &packages::Package) -> String {
        let from = if package.origin == Origin::Snap {
            "snap"
        } else {
            "pkg"
        };
        format!("{from}:{}", package.name)
    }

    fn terminal(package: &packages::Package) -> Self {
        let id = Self::key(package);
        Self {
            size_key: id.clone(),
            starts: String::new(),
            args: usize::MAX,
            app: Installed {
                id,
                name: [package.name.clone(), package.name.clone()],
                about: [package.about.clone(), package.about.clone()],
                keywords: String::new(),
                kind: Kind::Terminal,
                origin: package.origin,
                icon: None,
                package: Some(package.name.clone()),
                version: package.version.clone(),
                size: package.size,
                installed: package.installed,
                programs: package
                    .bins
                    .iter()
                    .take(32)
                    .map(|b| b.to_lowercase())
                    .collect(),
            },
        }
    }
}

/// Not a launcher, does not start it, not named after it, arguments. Lower wins.
type Rank = (bool, bool, bool, usize);

fn build(entries: Vec<Entry>) -> Scan {
    // A program shared by several launchers belongs to one that starts it, then to the one
    // named after it, then to the one with the fewest arguments. Launchers beat packages.
    let mut claims: HashMap<String, (Rank, usize)> = HashMap::new();
    for (i, entry) in entries.iter().enumerate() {
        let app = &entry.app;
        let stem = app.id.trim_end_matches(".desktop");
        let terminal = app.kind == Kind::Terminal;
        for program in &app.programs {
            let rank = (
                terminal,
                entry.starts != *program,
                !stem.eq_ignore_ascii_case(program),
                entry.args,
            );
            let claim = claims.entry(program.clone()).or_insert((rank, i));
            if rank < claim.0 {
                *claim = (rank, i);
            }
        }
    }
    let names: Vec<String> = entries
        .iter()
        .map(|e| e.app.name[0].to_lowercase())
        .collect();
    let mut total = HashSet::new();
    let mut library = Library::default();
    for kind in Kind::ALL {
        let mut apps: Vec<usize> = (0..entries.len())
            .filter(|&i| entries[i].app.kind == kind)
            .collect();
        if apps.is_empty() {
            continue;
        }
        apps.sort_by(|&a, &b| {
            (&names[a], &entries[a].app.id).cmp(&(&names[b], &entries[b].app.id))
        });
        let mut counted = HashSet::new();
        let mut size = 0u64;
        for &i in &apps {
            let entry = &entries[i];
            if counted.insert(&entry.size_key) {
                size = size.saturating_add(entry.app.size);
            }
            if total.insert(&entry.size_key) {
                library.size = library.size.saturating_add(entry.app.size);
            }
        }
        library.folders.push(Folder { kind, apps, size });
    }
    library.apps = entries.into_iter().map(|e| e.app).collect();
    Scan {
        library,
        programs: claims.into_iter().map(|(p, (_, i))| (p, i)).collect(),
    }
}

/// Programs that only start something else.
fn wrapper(name: &str) -> bool {
    shared_runtime(name) || matches!(name, "xdg-open" | "gtk-launch" | "pkexec" | "sudo")
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

/// `Name (1.2.3)` to the name and the version. AppImageLauncher adds the suffix.
fn split_version(name: &str) -> (&str, &str) {
    name.strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(_, version)| {
            version
                .trim_start_matches('v')
                .starts_with(|c: char| c.is_ascii_digit())
        })
        .unwrap_or((name, ""))
}

/// Unix seconds, `0` when unknown.
fn modified(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_secs() as i64)
}

#[cfg(test)]
mod tests;

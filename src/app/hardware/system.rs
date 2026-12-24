//! Static machine details, collected once on a worker because icons and package lists are slow.
use super::{children, file_name, read};
use crate::app::process_icons;
use eframe::egui::{Color32, ColorImage, Context};
use std::{
    collections::HashMap,
    os::unix::fs::MetadataExt,
    path::Path,
    sync::mpsc::{self, Receiver},
};

#[derive(Default)]
pub struct SystemInfo {
    pub distro: String,
    pub brand: Option<Color32>,
    pub logo: Option<ColorImage>,
    pub host: String,
    pub kernel: String,
    pub arch: String,
    pub machine: String,
    pub laptop: bool,
    pub board: String,
    pub firmware: String,
    pub desktop: String,
    pub session: String,
    pub shell: String,
    pub displays: Vec<String>,
    pub packages: Vec<(&'static str, usize)>,
}

impl SystemInfo {
    pub fn collect(ctx: Context) -> Receiver<Self> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Self::read());
            ctx.request_repaint();
        });
        rx
    }

    fn read() -> Self {
        let release = read("/etc/os-release")
            .or_else(|| read("/usr/lib/os-release"))
            .map(|body| os_release(&body))
            .unwrap_or_default();
        let field = |key: &str| release.get(key).cloned().unwrap_or_default();
        let id = field("ID");
        let logo = [
            field("LOGO"),
            format!("{id}-logo"),
            format!("distributor-logo-{id}"),
            format!("{id}-logo-icon"),
            id,
        ]
        .iter()
        .filter(|key| key.len() > 1)
        .find_map(|key| process_icons::artwork(key, 192));
        let dmi = |file: &str| {
            read(Path::new("/sys/class/dmi/id").join(file))
                .filter(|v| {
                    // Generic boards ship with the template text.
                    !v.is_empty() && !v.contains("O.E.M.") && !v.starts_with("System ")
                })
                .unwrap_or_default()
        };
        let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        Self {
            distro: [field("PRETTY_NAME"), field("NAME"), "Linux".into()]
                .into_iter()
                .find(|v| !v.is_empty())
                .unwrap_or_default(),
            brand: ansi_color(&field("ANSI_COLOR")),
            logo,
            host: sysinfo::System::host_name().unwrap_or_default(),
            kernel: sysinfo::System::kernel_version().unwrap_or_default(),
            arch: std::env::consts::ARCH.into(),
            machine: machine(&dmi("sys_vendor"), &dmi("product_name")),
            laptop: matches!(
                dmi("chassis_type").as_str(),
                "8" | "9" | "10" | "14" | "30" | "31" | "32"
            ),
            board: dmi("board_name"),
            firmware: dmi("bios_version"),
            desktop: std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .replace(':', " · "),
            session: match session.as_str() {
                "wayland" => "Wayland".into(),
                "x11" => "X11".into(),
                _ => session,
            },
            shell: login_shell(),
            displays: displays(Path::new("/sys/class/drm")),
            packages: packages(),
        }
    }
}

fn os_release(body: &str) -> HashMap<String, String> {
    body.lines()
        .filter_map(|line| line.trim().split_once('='))
        .filter(|(key, _)| !key.starts_with('#'))
        .map(|(key, value)| (key.to_owned(), value.trim_matches(['"', '\'']).to_owned()))
        .collect()
}

fn ansi_color(code: &str) -> Option<Color32> {
    let mut parts = code.rsplit(';').map_while(|v| v.parse::<u8>().ok());
    let (b, g, r) = (parts.next()?, parts.next()?, parts.next()?);
    // Palette codes such as “0;36” have no RGB triplet.
    (parts.next() == Some(2) && parts.next() == Some(38)).then(|| Color32::from_rgb(r, g, b))
}

/// Laptops often repeat the model twice and always shout the legal company name.
fn machine(vendor: &str, product: &str) -> String {
    let brand = vendor.split([' ', ',']).next().unwrap_or_default();
    let brand = if brand.eq_ignore_ascii_case("ASUSTeK") {
        "ASUS"
    } else {
        brand
    };
    let mut words: Vec<&str> = Vec::new();
    for word in product.split(['_', ' ']).filter(|w| !w.is_empty()) {
        if !words.contains(&word) {
            words.push(word);
        }
    }
    let product = words.join(" ").replace("ASUSLaptop", "Laptop");
    if product
        .to_ascii_lowercase()
        .starts_with(&brand.to_ascii_lowercase())
    {
        product
    } else {
        format!("{brand} {product}").trim().to_owned()
    }
}

fn login_shell() -> String {
    let uid = std::fs::metadata("/proc/self").map(|m| m.uid().to_string());
    uid.ok()
        .and_then(|uid| {
            read("/etc/passwd")?.lines().find_map(|line| {
                let fields: Vec<_> = line.split(':').collect();
                (fields.get(2) == Some(&uid.as_str())).then(|| fields.get(6).map(|s| s.to_string()))
            })?
        })
        .or_else(|| std::env::var("SHELL").ok())
        .map(|path| file_name(Path::new(&path)).to_owned())
        .unwrap_or_default()
}

fn displays(drm: &Path) -> Vec<String> {
    children(drm)
        .into_iter()
        .filter(|output| read(output.join("status")).as_deref() == Some("connected"))
        .filter_map(|output| {
            let name = file_name(&output).split_once('-')?.1.to_owned();
            let modes = read(output.join("modes"))?;
            let mode = modes.lines().next()?.replace('x', "×");
            Some(format!("{name}  {mode}"))
        })
        .collect()
}

fn packages() -> Vec<(&'static str, usize)> {
    let dirs = |path: &Path| children(path).iter().filter(|p| p.is_dir()).count();
    let dpkg = children("/var/lib/dpkg/info")
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "list"))
        .count();
    let rpm = ["/usr/lib/sysimage/rpm", "/var/lib/rpm"]
        .iter()
        .find_map(|dir| rpm_count(&Path::new(dir).join("rpmdb.sqlite")))
        .unwrap_or(0);
    let snap = ["/snap", "/var/lib/snapd/snap"]
        .iter()
        .map(children)
        .find(|snaps| !snaps.is_empty())
        .map_or(0, |snaps| {
            let mounted = snaps.iter().filter(|snap| snap.join("current").is_dir());
            mounted.count()
        });
    let flatpak = dirs(Path::new("/var/lib/flatpak/app"))
        + dirs::data_dir().map_or(0, |data| dirs(&data.join("flatpak/app")));
    [
        ("pacman", dirs(Path::new("/var/lib/pacman/local"))),
        ("dpkg", dpkg),
        ("rpm", rpm),
        ("snap", snap),
        ("flatpak", flatpak),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .collect()
}

/// The folder is not writable, so SQLite must not look for a journal.
fn rpm_count(file: &Path) -> Option<usize> {
    use rusqlite::{Connection, OpenFlags};
    if !file.is_file() {
        return None;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    Connection::open_with_flags(format!("file:{}?immutable=1", file.display()), flags)
        .and_then(|db| {
            db.query_row("SELECT count(*) FROM Packages", [], |row| {
                row.get::<_, i64>(0)
            })
        })
        .ok()
        .map(|count| count as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hardware::Fixture;

    #[test]
    fn parses_release_files_and_brand_colors() {
        let release = os_release("NAME=\"Arch Linux\"\n# note=1\nID=arch\nLOGO='archlinux-logo'\n");
        assert_eq!(release["NAME"], "Arch Linux");
        assert_eq!(release["LOGO"], "archlinux-logo");
        assert_eq!(release.len(), 3);
        assert_eq!(
            ansi_color("38;2;23;147;209"),
            Some(Color32::from_rgb(23, 147, 209))
        );
        for invalid in ["", "0;36", "1;38;5;200", "38;2;300;1;1"] {
            assert_eq!(ansi_color(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn machine_names_read_naturally() {
        assert_eq!(
            machine(
                "ASUSTeK COMPUTER INC.",
                "Vivobook_ASUSLaptop X1504ZA_X1504ZA"
            ),
            "ASUS Vivobook Laptop X1504ZA"
        );
        assert_eq!(machine("LENOVO", "Lenovo Legion 5"), "Lenovo Legion 5");
        assert_eq!(machine("", ""), "");
    }

    #[test]
    fn lists_only_connected_displays() {
        let files = Fixture::new("displays");
        files.write("card1-eDP-1/status", "connected");
        files.write("card1-eDP-1/modes", "1920x1080\n1280x720");
        files.write("card1-HDMI-A-1/status", "disconnected");
        assert_eq!(displays(files.root()), ["eDP-1  1920×1080"]);
    }

    #[test]
    fn reads_the_running_system() {
        let info = SystemInfo::read();
        assert!(!info.distro.is_empty() && !info.kernel.is_empty() && !info.shell.is_empty());
    }
}

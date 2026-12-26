//! Status notifier icon with live CPU and RAM, plus the optional resident mode.
//!
//! The tray samples on its own thread: compositors stop painting hidden windows, so the
//! UI loop cannot keep the icon current. Resident mode replaces the process with a small
//! one that only owns the icon, and replaces it again to reopen the window.
use super::{
    Page, compact_bytes, database,
    hardware::{
        battery::{Battery, Flow},
        gpu,
    },
    heat,
    recorder::Recorder,
    settings, tr,
};
use eframe::egui::{self, Color32};
use ksni::{
    Icon, MenuItem, ToolTip,
    blocking::TrayMethods,
    menu::{CheckmarkItem, StandardItem, SubMenu},
};
use settings::Preferences;
use std::{
    os::unix::{
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

pub const RESIDENT_FLAG: &str = "--tray";
const PAGE_FLAG: &str = "--page=";
const PERIOD: Duration = Duration::from_secs(3);
/// Firmware takes longer to answer than everything else together.
const BATTERY_PERIOD: Duration = Duration::from_secs(30);

/// The user chose Quit in the menu, so closing must not leave a resident behind.
static QUITTING: AtomicBool = AtomicBool::new(false);
/// Set when the window closes and the icon should outlive it.
static STAY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Show,
    Open(Page),
    TogglePause,
    Quit,
}

pub struct Tray {
    control: Sender<(Preferences, bool)>,
    actions: Receiver<Action>,
    /// `gpu` tells whether its page is reachable, not only the saved choice.
    sent: (Preferences, bool),
    /// A notification host is showing this icon right now.
    connected: Arc<AtomicBool>,
}

impl Tray {
    pub fn start(prefs: Preferences, paused: bool, window: Option<egui::Context>) -> Self {
        let (control, updates) = mpsc::channel();
        let (tx, actions) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let shared = connected.clone();
        std::thread::spawn(move || {
            serve(
                Item {
                    prefs,
                    paused,
                    level: Level::default(),
                    drawn: Vec::new(),
                    battery: None,
                    actions: tx,
                    connected: shared,
                    window,
                },
                &updates,
            );
        });
        Self {
            control,
            actions,
            sent: (prefs, paused),
            connected,
        }
    }

    pub fn sync(&mut self, prefs: Preferences, paused: bool) {
        if self.sent != (prefs, paused) {
            self.sent = (prefs, paused);
            let _ = self.control.send(self.sent);
        }
    }

    pub fn try_action(&self) -> Option<Action> {
        self.actions.try_recv().ok()
    }
}

/// Runs until the owner drops its `Tray`.
fn serve(mut item: Item, updates: &Receiver<(Preferences, bool)>) {
    let mut system = sysinfo::System::new().ok();
    let mut battery_read: Option<Instant> = None;
    let mut sample = |item: &mut Item| {
        if let Some(system) = &mut system {
            system.refresh_cpu_usage();
            system.refresh_memory();
            let level = Level {
                cpu: (system.global_cpu_usage() / 5.).round() as u8 * 5,
                ram: (system.used_memory() * 50 / system.total_memory().max(1)) as u8 * 2,
                used: compact_bytes(system.used_memory()),
            };
            // The exact amount alone is not worth drawing the icon and telling the panel.
            if (level.cpu, level.ram) != (item.level.cpu, item.level.ram)
                || item.level.used.is_empty()
            {
                item.level = level;
            }
        }
        if battery_read.is_none_or(|at| at.elapsed() >= BATTERY_PERIOD) {
            item.battery = Battery::read(Path::new("/sys/class/power_supply"));
            battery_read = Some(Instant::now());
        }
    };
    sample(&mut item);
    item.draw();
    let handle = loop {
        match item.clone().spawn() {
            Ok(handle) => break handle,
            // The panel may start later than SysDash. Keep the preferences fresh meanwhile.
            Err(_) => match updates.recv_timeout(PERIOD * 4) {
                Ok((prefs, paused)) => {
                    (item.prefs, item.paused) = (prefs, paused);
                    item.draw();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            },
        }
    };
    // The host only announces later changes, not the first registration.
    item.connected.store(true, Ordering::Relaxed);
    loop {
        let before = item.face();
        match updates.recv_timeout(PERIOD) {
            Ok((prefs, paused)) => (item.prefs, item.paused) = (prefs, paused),
            Err(RecvTimeoutError::Timeout) if item.paused => continue,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        sample(&mut item);
        // Skip the D-Bus round trip while nothing visible changed.
        let now = item.face();
        if now != before {
            if (now.1, now.2, now.3) != (before.1, before.2, before.3) {
                item.draw();
            }
            let next = item.clone();
            if handle.update(|tray| *tray = next).is_none() {
                break;
            }
        }
    }
    item.connected.store(false, Ordering::Relaxed);
    handle.shutdown().wait();
}

#[derive(Clone, Default, PartialEq, Debug)]
struct Level {
    cpu: u8,
    ram: u8,
    used: String,
}

#[derive(Clone)]
struct Item {
    prefs: Preferences,
    paused: bool,
    level: Level,
    /// The icon in every size. The panel asks for it several times per change.
    drawn: Vec<Icon>,
    battery: Option<Battery>,
    actions: Sender<Action>,
    connected: Arc<AtomicBool>,
    /// Absent in resident mode, where there is no window to raise.
    window: Option<egui::Context>,
}

impl Item {
    /// D-Bus calls arrive on another thread, which needs the language for `tr`.
    fn speak(&self) {
        settings::activate(self.prefs, self.paused);
    }

    fn draw(&mut self) {
        self.drawn = [24, 48]
            .map(|size| paint(size, &self.level, self.paused))
            .into();
    }

    fn summary(&self) -> String {
        if self.paused {
            return tr("En pausa", "Paused").into();
        }
        let mut text = format!(
            "CPU {}%  ·  RAM {}% ({})",
            self.level.cpu, self.level.ram, self.level.used
        );
        if let Some(battery) = &self.battery {
            let arrow = match battery.flow {
                Flow::Charging => "↑",
                Flow::Discharging => "↓",
                Flow::Idle => "",
            };
            text.push_str(&trf!(
                "\nBatería {:.0}%",
                "\nBattery {:.0}%",
                battery.percent
            ));
            if let Some(watts) = battery.watts.filter(|_| battery.flow != Flow::Idle) {
                text.push_str(&format!("  {arrow} {watts:.0} W"));
            }
        }
        text
    }

    /// Everything a host can see.
    fn face(&self) -> (Preferences, bool, u8, u8, String) {
        self.speak();
        (
            self.prefs,
            self.paused,
            self.level.cpu,
            self.level.ram,
            self.summary(),
        )
    }

    fn act(&self, action: Action) {
        let _ = self.actions.send(action);
        let Some(ctx) = &self.window else { return };
        match action {
            Action::Quit => {
                QUITTING.store(true, Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ctx.request_repaint();
                // A window on a hidden workspace may never process the request.
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_secs(2));
                    std::process::exit(0);
                });
            }
            Action::Show | Action::Open(_) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
                std::thread::spawn(raise_on_hyprland);
            }
            Action::TogglePause => ctx.request_repaint(),
        }
    }
}

/// Wayland has no way for a client to focus itself without a token, so ask the compositor.
fn raise_on_hyprland() {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return;
    }
    let window = format!("pid:{}", std::process::id());
    // Lua configurations replaced the classic dispatcher syntax.
    for request in [
        format!("hl.dsp.focus({{ window = \"{window}\" }})"),
        format!("focuswindow {window}"),
    ] {
        let mut command = Command::new("hyprctl");
        command.arg("dispatch");
        if request.starts_with("hl.") {
            command.arg(&request);
        } else {
            command.args(request.split(' '));
        }
        if command
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "ok")
        {
            break;
        }
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "sys-dashboard".into()
    }
    fn title(&self) -> String {
        "SysDash".into()
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }
    fn activate(&mut self, _: i32, _: i32) {
        self.act(Action::Show);
    }
    fn secondary_activate(&mut self, _: i32, _: i32) {
        if self.window.is_some() {
            self.act(Action::TogglePause);
        }
    }
    fn watcher_online(&self) {
        self.connected.store(true, Ordering::Relaxed);
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        self.connected.store(false, Ordering::Relaxed);
        true
    }
    fn icon_pixmap(&self) -> Vec<Icon> {
        self.drawn.clone()
    }
    fn tool_tip(&self) -> ToolTip {
        self.speak();
        ToolTip {
            title: "SysDash".into(),
            description: self.summary(),
            ..Default::default()
        }
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        self.speak();
        let mut items = vec![
            StandardItem {
                label: tr("Abrir SysDash", "Open SysDash").into(),
                icon_name: "sys-dashboard".into(),
                activate: Box::new(|tray: &mut Self| tray.act(Action::Show)),
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: tr("Ir a", "Go to").into(),
                submenu: settings::pages()
                    .into_iter()
                    .filter(|(page, ..)| *page != Page::Gpu || self.prefs.gpu)
                    .map(|(page, _, name)| {
                        StandardItem {
                            label: name.into(),
                            activate: Box::new(move |tray: &mut Self| tray.act(Action::Open(page))),
                            ..Default::default()
                        }
                        .into()
                    })
                    .collect(),
                ..Default::default()
            }
            .into(),
        ];
        if self.window.is_some() {
            items.push(
                CheckmarkItem {
                    label: tr("Pausar monitor", "Pause monitoring").into(),
                    checked: self.paused,
                    activate: Box::new(|tray: &mut Self| tray.act(Action::TogglePause)),
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: tr("Salir", "Quit").into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|tray: &mut Self| tray.act(Action::Quit)),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

/// A CPU ring around a drop of liquid whose height is the RAM in use.
fn paint(size: i32, level: &Level, paused: bool) -> Icon {
    let half = size as f32 / 2.;
    let ring = heat(level.cpu as f32 / 100.);
    let liquid = Color32::from_rgb(0x85, 0xba, 0xff);
    let rest = Color32::from_rgb(0xb8, 0xbe, 0xc6);
    // Coverage of an edge at `distance` pixels inside a shape.
    let cover = |distance: f32| (distance + 0.5).clamp(0., 1.);
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            let radius = dx.hypot(dy);
            let width = half * 0.2;
            let on_ring = cover(width / 2. - (radius - (half - width / 2. - 0.5)).abs());
            let turn = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.);
            let (color, alpha) = if paused {
                let bar = cover(half * 0.12 - (dx.abs() - half * 0.24).abs())
                    * cover(half * 0.4 - dy.abs());
                (rest, bar.max(on_ring * 0.5))
            } else if on_ring > 0. {
                if turn * 100. < level.cpu as f32 {
                    (ring, on_ring)
                } else {
                    (rest, on_ring * 0.32)
                }
            } else {
                let drop = half * 0.6;
                let wave = (dx / drop * 3.).sin() * half * 0.06;
                let surface = drop * (1. - 2. * level.ram as f32 / 100.) + wave;
                let inside = cover(drop - radius);
                let filled = cover(dy - surface);
                (liquid, inside * (0.2 + 0.8 * filled))
            };
            data.extend_from_slice(&[(alpha * 255.) as u8, color.r(), color.g(), color.b()]);
        }
    }
    Icon {
        width: size,
        height: size,
        data,
    }
}

/// Remember whether the icon outlives the window that is closing.
pub fn window_closed(prefs: Preferences, tray: Option<&Tray>) {
    STAY.store(
        prefs.tray == 2
            && tray.is_some_and(|tray| tray.connected.load(Ordering::Relaxed))
            && !QUITTING.load(Ordering::Relaxed),
        Ordering::Relaxed,
    );
}

pub fn should_stay() -> bool {
    STAY.load(Ordering::Relaxed)
}

/// Linux marks the path when an update replaced the running binary.
pub fn executable() -> std::io::Result<PathBuf> {
    let path = std::env::current_exe()?;
    Ok(path
        .to_str()
        .and_then(|p| p.strip_suffix(" (deleted)"))
        .map(PathBuf::from)
        .unwrap_or(path))
}

/// Replace this process, which also releases every graphics resource.
pub fn relaunch(args: impl IntoIterator<Item = String>) -> std::io::Error {
    match executable() {
        Ok(path) => Command::new(path).args(args).exec(),
        Err(error) => error,
    }
}

fn socket() -> Option<PathBuf> {
    Some(dirs::runtime_dir()?.join("sys-dashboard-tray.sock"))
}

/// A new window takes the icon over from a resident process.
pub fn retire_resident() {
    if let Some(path) = socket() {
        let _ = UnixStream::connect(path);
    }
}

pub fn requested_page() -> Option<Page> {
    std::env::args().find_map(|arg| Page::from_id(arg.strip_prefix(PAGE_FLAG)?.parse().ok()?))
}

pub fn run_resident() {
    let mut prefs = Preferences::load(&database::open());
    prefs.gpu |= gpu::Gpus::discover(Path::new("/sys")).has_dedicated();
    let path = socket();
    if let Some(path) = &path {
        // Another resident must leave before this one owns the socket.
        retire_resident();
        let _ = std::fs::remove_file(path);
        if let Ok(listener) = UnixListener::bind(path) {
            std::thread::spawn(move || {
                if listener.accept().is_ok() {
                    // Another process took over and may already own the socket path.
                    std::process::exit(0);
                }
            });
        }
    }
    // Lives as long as this process. Nobody here draws what it saves.
    let _recorder = Recorder::start().0;
    let tray = Tray::start(prefs, false, None);
    let action = tray.actions.recv().unwrap_or(Action::Quit);
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
    let error = match action {
        Action::Open(page) => relaunch([format!("{PAGE_FLAG}{}", page.id())]),
        Action::Show => relaunch([]),
        _ => return,
    };
    eprintln!("SysDash: {error}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksni::Tray as _;

    fn item() -> (Item, Receiver<Action>) {
        let (actions, rx) = mpsc::channel();
        (
            Item {
                prefs: Preferences::default(),
                paused: false,
                level: Level {
                    cpu: 40,
                    ram: 60,
                    used: "9.50G".into(),
                },
                drawn: Vec::new(),
                battery: None,
                actions,
                connected: Default::default(),
                window: None,
            },
            rx,
        )
    }

    #[test]
    fn icon_shows_load_and_pause_without_text() {
        let alpha = |icon: &Icon, x: i32, y: i32| icon.data[((y * icon.width + x) * 4) as usize];
        let level = |cpu, ram| Level {
            cpu,
            ram,
            used: String::new(),
        };
        let low = paint(48, &level(10, 10), false);
        let high = paint(48, &level(90, 90), false);
        assert_eq!(low.data.len(), 48 * 48 * 4);
        // The left side of the ring only lights up past 50 %.
        assert!(alpha(&high, 2, 24) > alpha(&low, 2, 24));
        // The top of the drop only fills with a high RAM level.
        assert!(alpha(&high, 24, 16) > alpha(&low, 24, 16));
        assert_eq!(alpha(&high, 0, 0), 0);
        assert_ne!(paint(48, &level(10, 10), true).data, low.data);
    }

    #[test]
    fn menu_speaks_the_selected_language_and_reports_actions() {
        let previous = (settings::current(), settings::paused());
        let (mut tray, rx) = item();
        tray.prefs.english = false;
        tray.activate(0, 0);
        assert_eq!(rx.try_recv(), Ok(Action::Show));
        // Without a window there is nothing to pause.
        tray.secondary_activate(0, 0);
        assert!(rx.try_recv().is_err());
        assert_eq!(tray.menu().len(), 4);
        assert!(tray.tool_tip().description.starts_with("CPU 40%"));
        tray.paused = true;
        assert_eq!(tray.tool_tip().description, "En pausa");
        tray.prefs.english = true;
        assert_eq!(tray.tool_tip().description, "Paused");
        settings::activate(previous.0, previous.1);
    }
}

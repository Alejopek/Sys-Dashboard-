macro_rules! trf {
    ($es:literal,$en:literal $(,$arg:expr)* $(,)?) => {
        if $crate::app::settings::current().english {format!($en $(,$arg)*)} else {format!($es $(,$arg)*)}
    };
}
fn tr(es: &'static str, en: &'static str) -> &'static str {
    if settings::current().english { en } else { es }
}

mod activity;
mod apps;
mod autostart;
mod catalog;
mod charts;
mod clock;
mod dashboard;
mod database;
mod drawer;
mod feedback;
mod format;
mod hardware;
mod history;
mod icons;
mod liquid;
mod material;
mod network_probe;
mod palette;
mod process_columns;
mod process_groups;
mod process_icons;
mod process_pills;
mod process_tree;
mod processes;
mod recorder;
mod sampling;
mod sensors;
mod settings;
mod shapes;
mod shell;
mod shortcuts;
mod sound;
mod theme;
pub(super) mod tray;
mod updates;
mod views;
mod widgets;

use charts::{
    ChartUnits, ceiling, chart, chart_height, chart_scaled, draw_chart, draw_chart_with_height,
    process_history_chart,
};
use clock::clock_widget;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use feedback::{age, spring};
use format::{average, bytes, compact_bytes, format_duration, speed};
use hardware::battery::{Battery, Flow};
use icons::{Icon, icon, paint_icon};
use palette::{
    Palette, accent, amber, apply_egui_palette, blue, glass, glass_border, glass_strong, heat,
    install_palette, muted, palette, parse_system_palette, primary, purple, secondary,
    system_scheme_path, teal, tertiary, with_alpha,
};
use processes::{ProcessScale, process_header, process_row};
use rusqlite::Connection;
use sensors::{process_program, thread_count};
use shortcuts::Action;
use sound::Cue;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::{Duration, Instant, SystemTime},
};
use sysinfo::{Disks, Networks, System, Users};
use widgets::{Summary, area, curve, paint_glass_surface, panel_icon, reveal, tip};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Page {
    General,
    Cpu,
    Memory,
    Network,
    Processes,
    Gpu,
    System,
    Apps,
}
impl Page {
    /// Stable number for SQLite and the command line, independent of the sidebar order.
    fn id(self) -> usize {
        self as usize
    }
    fn from_id(id: usize) -> Option<Self> {
        [
            Self::General,
            Self::Cpu,
            Self::Memory,
            Self::Network,
            Self::Processes,
            Self::Gpu,
            Self::System,
            Self::Apps,
        ]
        .get(id)
        .copied()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ProcessSort {
    Cpu,
    Memory,
    Pid,
    Name,
    Arguments,
    Threads,
    Owner,
}
#[derive(Clone)]
struct ProcessRow {
    started: u64,
    pid: u32,
    name: String,
    executable: String,
    command: String,
    owner: String,
    parent: Option<u32>,
    threads: std::cell::OnceCell<usize>,
    cpu: f32,
    memory: u64,
    status: String,
    read: u64,
    written: u64,
    runtime: u64,
}
impl ProcessRow {
    // Only a visible row, the drawer or an explicit thread sort needs another /proc read.
    fn threads(&self) -> usize {
        *self.threads.get_or_init(|| thread_count(self.pid))
    }

    fn identity(&self) -> (u32, u64) {
        (self.pid, self.started)
    }
}
struct Sample {
    cpu: f32,
    ram_used: f64,
    ram_total: f64,
    composition: hardware::memory::Composition,
    down: u64,
    up: u64,
}
pub(super) struct App {
    prefs: settings::Preferences,
    panel: settings::Panel,
    material: material::Studio,
    updates: updates::Updates,
    /// Focus the process search on the next frame.
    search_requested: bool,
    paused: bool,
    suspended: bool,
    battery: Option<Battery>,
    /// Battery power in watts, whatever its direction.
    battery_history: VecDeque<f32>,
    cpu_sensors: hardware::cpu::CpuSensors,
    temperature_history: VecDeque<f32>,
    watts_history: VecDeque<f32>,
    system_info: views::MachineInfo,
    tray: Option<tray::Tray>,
    boot: u64,
    load: Option<sysinfo::LoadAvg>,
    physical_cores: usize,
    probe: network_probe::Probe,
    confirm: Option<(u32, u64, Instant)>,
    kill_failed: Option<(u32, u64)>,
    sample_times: VecDeque<Instant>,
    light: bool,
    theme_pending: bool,
    scheme: Option<Palette>,
    drawer_motion: liquid::SidebarMotion,
    indicator: feedback::Indicator,
    sidebar_motion: liquid::SidebarMotion,
    sound: bool,
    /// Sound asked for by an action of this frame.
    cue: Option<Cue>,
    core_history: Vec<VecDeque<f32>>,
    latency_history: VecDeque<f32>,
    jitter_history: VecDeque<f32>,
    entered: Option<(Page, Instant)>,
    palette_path: Option<std::path::PathBuf>,
    palette_modified: Option<SystemTime>,
    last_palette_check: Instant,
    system: System,
    networks: Networks,
    disks: Disks,
    gpus: hardware::gpu::Gpus,
    users: Users,
    db: Connection,
    sample: Sample,
    cpu_history: VecDeque<f32>,
    memory_history: VecDeque<(f32, f32)>,
    activity: activity::Activity,
    last_tick: Instant,
    last_frame: Instant,
    last_action: Instant,
    /// Saves the history on its own thread. Absent in tests.
    recorder: Option<(recorder::Recorder, recorder::Saved)>,
    /// SysDash starts in the background with the session.
    autostart: bool,
    memory_view: bool,
    error: Option<String>,
    page: Page,
    sidebar_collapsed: Option<bool>,
    logo: egui::TextureHandle,
    cpu_history_detail: VecDeque<f32>,
    download_history: VecDeque<f32>,
    upload_history: VecDeque<f32>,
    process_tree: process_tree::ProcessTree,
    process_groups: process_groups::ProcessGroups,
    process_motion: Option<Instant>,
    process_category: process_tree::Category,
    process_icons: process_icons::ProcessIcons,
    apps: apps::Shelf,
    apps_view: views::AppsView,
    followed_process: Option<(u32, u64)>,
    process_rows: Vec<ProcessRow>,
    process_sort: ProcessSort,
    process_descending: bool,
    process_filter: String,
    selected_process: Option<(u32, u64)>,
    process_drawer_open: bool,
    drawer_opened_at: Option<Instant>,
    process_history: HashMap<(u32, u64), VecDeque<(f32, f32)>>,
    ping_ms: Option<f32>,
    jitter_ms: Option<f32>,
    interfaces: Vec<String>,
}

impl App {
    fn scheme_for(&self, index: usize, light: bool) -> Palette {
        palette::resolve(self.scheme, index, light)
    }
    /// Integrated graphics stay hidden until the user asks for them.
    fn gpu_visible(&self) -> bool {
        self.prefs.gpu || self.gpus.has_dedicated()
    }
    fn uptime(&self) -> u64 {
        if self.boot == 0 {
            return 0;
        }
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |now| now.as_secs().saturating_sub(self.boot))
    }
    fn save_prefs(&mut self) {
        if let Err(e) = self.prefs.save(&mut self.db, self.sound) {
            self.error = Some(e.to_string());
        }
    }
    pub(super) fn open_page(&mut self, page: Page) {
        self.page = page;
    }
    pub(super) fn new(ctx: &egui::Context) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "roboto-regular".into(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/Roboto-Regular.ttf"))
                .into(),
        );
        fonts.font_data.insert(
            "roboto-bold".into(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/Roboto-Bold.ttf")).into(),
        );
        fonts.families.insert(
            egui::FontFamily::Proportional,
            vec!["roboto-regular".into(), "roboto-bold".into()],
        );
        ctx.set_fonts(fonts);
        let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
        style
            .text_styles
            .iter_mut()
            .for_each(|(_, font)| font.size = (font.size * 1.12).min(22.));
        style.spacing.scroll.fade.strength = 0.;
        ctx.set_style_of(egui::Theme::Dark, style);
        let palette_path = system_scheme_path();
        let palette_modified = palette_path
            .as_deref()
            .and_then(|path| std::fs::metadata(path).ok())
            .and_then(|metadata| metadata.modified().ok());
        let scheme = palette_path.as_deref().and_then(parse_system_palette);
        ctx.add_plugin(theme::Ink::default());
        let system = System::new().expect("No se pudo inicializar sysinfo");
        let networks = Networks::new_with_refreshed_list().expect("No se pudo leer la red");
        let disks =
            Disks::new_with_refreshed_list().unwrap_or_else(|_| Disks::new().expect("Discos"));
        let sys = std::path::Path::new("/sys");
        let users =
            Users::new_with_refreshed_list().unwrap_or_else(|_| Users::new().expect("Usuarios"));
        let db = database::open();
        let light = database::flag(&db, "light", false);
        let sound = database::flag(&db, "sound", true);
        let activity = activity::Activity::load(&db);
        let prefs = settings::Preferences::load(&db);
        settings::activate(prefs, false);
        let mut material = material::Studio::default();
        material.install(prefs.material_seed(), prefs.material_variant);
        install_palette(
            palette::resolve(scheme, prefs.palette, light),
            prefs.palette,
        );
        apply_egui_palette(ctx);
        Self {
            prefs,
            panel: Default::default(),
            material,
            updates: Default::default(),
            search_requested: false,
            paused: false,
            suspended: false,
            battery: None,
            battery_history: VecDeque::new(),
            cpu_sensors: hardware::cpu::CpuSensors::discover(sys),
            temperature_history: VecDeque::new(),
            watts_history: VecDeque::new(),
            system_info: Default::default(),
            tray: None,
            boot: System::boot_time().unwrap_or(0),
            load: None,
            physical_cores: System::physical_core_count().unwrap_or(0),
            probe: network_probe::Probe::start(),
            confirm: None,
            kill_failed: None,
            sample_times: Default::default(),
            light,
            theme_pending: false,
            scheme,
            drawer_motion: Default::default(),
            entered: None,
            sound,
            cue: None,
            indicator: Default::default(),
            sidebar_motion: Default::default(),
            core_history: vec![],
            latency_history: VecDeque::new(),
            jitter_history: VecDeque::new(),
            palette_path,
            palette_modified,
            last_palette_check: Instant::now(),
            system,
            networks,
            disks,
            gpus: hardware::gpu::Gpus::discover(sys),
            users,
            db,
            sample: Sample {
                cpu: 0.,
                ram_used: 0.,
                ram_total: 0.,
                composition: Default::default(),
                down: 0,
                up: 0,
            },
            cpu_history: VecDeque::new(),
            memory_history: VecDeque::new(),
            activity,
            last_tick: Instant::now() - Duration::from_secs(2),
            last_frame: Instant::now(),
            last_action: Instant::now(),
            recorder: (!cfg!(test)).then(recorder::Recorder::start),
            autostart: autostart::enabled(),
            memory_view: false,
            error: None,
            page: Page::from_id(prefs.start).unwrap_or(Page::General),
            sidebar_collapsed: None,
            logo: liquid::load_logo(ctx),
            cpu_history_detail: VecDeque::new(),
            download_history: VecDeque::new(),
            upload_history: VecDeque::new(),
            process_tree: Default::default(),
            process_groups: Default::default(),
            process_motion: None,
            process_category: Default::default(),
            process_icons: Default::default(),
            apps: Default::default(),
            apps_view: Default::default(),
            followed_process: None,
            process_rows: vec![],
            process_sort: ProcessSort::Cpu,
            process_descending: true,
            process_filter: String::new(),
            selected_process: None,
            process_drawer_open: false,
            drawer_opened_at: None,
            process_history: HashMap::new(),
            ping_ms: None,
            jitter_ms: None,
            interfaces: network_probe::interface_addresses(),
        }
    }
}

macro_rules! trf {
    ($es:literal,$en:literal $(,$arg:expr)* $(,)?) => {
        if $crate::app::settings::current().english {format!($en $(,$arg)*)} else {format!($es $(,$arg)*)}
    };
}
fn tr(es: &'static str, en: &'static str) -> &'static str {
    if settings::current().english { en } else { es }
}

mod charts;
mod clock;
mod dashboard;
mod database;
mod drawer;
mod feedback;
mod format;
mod icons;
mod liquid;
mod network_probe;
mod palette;
mod processes;
mod sampling;
mod sensors;
mod settings;
mod shell;
mod theme;
mod views;
mod widgets;

use charts::{
    ChartUnits, chart, chart_height, chart_scaled, draw_chart, history_chart, process_history_chart,
};
use clock::clock_widget;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use feedback::{Cue, age, spring};
use format::{average, bytes, compact_bytes, format_duration, speed};
use icons::{Icon, icon, paint_icon};
use palette::{
    Palette, accent, amber, apply_egui_palette, blue, glass, glass_border, glass_strong, heat,
    install_palette, muted, palette, parse_system_palette, primary, purple, secondary,
    system_scheme_path, teal, tertiary, with_alpha,
};
use processes::{ProcessScale, process_header, process_row};
use rusqlite::Connection;
use sensors::{battery_info, gpu_clock, meminfo_value, process_program, thread_count};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::{Duration, Instant, SystemTime},
};
use sysinfo::{Components, Disks, Gpus, Networks, System, Users};
use widgets::{Summary, area, paint_glass_surface, panel_icon, reveal};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    General,
    Cpu,
    Memory,
    Network,
    Processes,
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
#[derive(Clone)]
struct GpuSample {
    name: String,
    usage: Option<f32>,
    used_memory: Option<u64>,
    total_memory: Option<u64>,
}
struct Sample {
    cpu: f32,
    ram_used: f64,
    ram_total: f64,
    cache: u64,
    down: u64,
    up: u64,
}
pub(super) struct App {
    prefs: settings::Preferences,
    panel: settings::Panel,
    paused: bool,
    suspended: bool,
    battery: (Option<u8>, bool),
    load: Option<sysinfo::LoadAvg>,
    physical_cores: usize,
    probe: network_probe::Probe,
    confirm: Option<(u32, u64, Instant)>,
    sample_times: VecDeque<Instant>,
    light: bool,
    theme_pending: bool,
    scheme: Option<Palette>,
    drawer_motion: liquid::SidebarMotion,
    indicator: feedback::Indicator,
    sidebar_motion: liquid::SidebarMotion,
    sound: bool,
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
    gpus: Gpus,
    components: Components,
    users: Users,
    db: Connection,
    sample: Sample,
    cpu_history: VecDeque<f32>,
    memory_history: VecDeque<(f32, f32)>,
    history: Vec<(f32, f32)>,
    last_tick: Instant,
    last_saved: Instant,
    memory_view: bool,
    error: Option<String>,
    page: Page,
    sidebar_collapsed: Option<bool>,
    logo: egui::TextureHandle,
    cpu_history_detail: VecDeque<f32>,
    gpu_history: VecDeque<f32>,
    gpu_frequency: VecDeque<f32>,
    download_history: VecDeque<f32>,
    upload_history: VecDeque<f32>,
    process_rows: Vec<ProcessRow>,
    process_sort: ProcessSort,
    process_descending: bool,
    process_filter: String,
    selected_process: Option<(u32, u64)>,
    process_drawer_open: bool,
    drawer_opened_at: Option<Instant>,
    process_history: HashMap<(u32, u64), VecDeque<(f32, f32)>>,
    gpu_samples: Vec<GpuSample>,
    ping_ms: Option<f32>,
    jitter_ms: Option<f32>,
    interfaces: Vec<String>,
}

impl App {
    fn active_scheme(&self) -> Palette {
        if self.prefs.builtin {
            Palette::FALLBACK
        } else {
            self.scheme.unwrap_or(Palette::FALLBACK)
        }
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
        let gpus = Gpus::new().expect("GPU");
        let components = Components::new().expect("Sensores");
        let users =
            Users::new_with_refreshed_list().unwrap_or_else(|_| Users::new().expect("Usuarios"));
        let db = database::open();
        let light = database::flag(&db, "light", false);
        let sound = database::flag(&db, "sound", true);
        let history = database::history(&db);
        let prefs = settings::Preferences::load(&db);
        settings::activate(prefs, false);
        install_palette(
            if prefs.builtin {
                Palette::FALLBACK
            } else {
                scheme.unwrap_or(Palette::FALLBACK)
            }
            .for_mode(light),
        );
        apply_egui_palette(ctx);
        Self {
            prefs,
            panel: Default::default(),
            paused: false,
            suspended: false,
            battery: (None, false),
            load: None,
            physical_cores: System::physical_core_count().unwrap_or(0),
            probe: network_probe::Probe::start(),
            confirm: None,
            sample_times: Default::default(),
            light,
            theme_pending: false,
            scheme,
            drawer_motion: Default::default(),
            entered: None,
            sound,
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
            gpus,
            components,
            users,
            db,
            sample: Sample {
                cpu: 0.,
                ram_used: 0.,
                ram_total: 0.,
                cache: 0,
                down: 0,
                up: 0,
            },
            cpu_history: VecDeque::new(),
            memory_history: VecDeque::new(),
            history,
            last_tick: Instant::now() - Duration::from_secs(2),
            last_saved: Instant::now(),
            memory_view: false,
            error: None,
            page: settings::pages()[prefs.start].0,
            sidebar_collapsed: None,
            logo: liquid::load_logo(ctx),
            cpu_history_detail: VecDeque::new(),
            gpu_history: VecDeque::new(),
            gpu_frequency: VecDeque::new(),
            download_history: VecDeque::new(),
            upload_history: VecDeque::new(),
            process_rows: vec![],
            process_sort: ProcessSort::Cpu,
            process_descending: true,
            process_filter: String::new(),
            selected_process: None,
            process_drawer_open: false,
            drawer_opened_at: None,
            process_history: HashMap::new(),
            gpu_samples: vec![],
            ping_ms: None,
            jitter_ms: None,
            interfaces: network_probe::interface_addresses(),
        }
    }
}

macro_rules! trf {
    ($es:literal,$en:literal $(,$arg:expr)* $(,)?) => {
        if settings::current().english {format!($en $(,$arg)*)} else {format!($es $(,$arg)*)}
    };
}
fn tr(es: &'static str, en: &'static str) -> &'static str {
    if settings::current().english { en } else { es }
}
mod feedback;
mod liquid;
mod settings;
mod theme;
mod views;
use chrono::{Datelike, Timelike};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use feedback::{Cue, age, spring};
use rusqlite::{Connection, params};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime},
};
use sysinfo::{Components, Disks, Gpus, Networks, System, Users};

#[derive(Clone, Copy)]
struct Palette {
    primary: Color32,
    secondary: Color32,
    tertiary: Color32,
}

impl Palette {
    const FALLBACK: Self = Self {
        primary: Color32::from_rgb(29, 32, 33),
        secondary: Color32::from_rgb(176, 162, 123),
        tertiary: Color32::from_rgb(118, 173, 188),
    };
}

thread_local! {
    static ACTIVE_PALETTE: std::cell::Cell<Palette> = const { std::cell::Cell::new(Palette::FALLBACK) };
}

fn palette() -> Palette {
    ACTIVE_PALETTE.with(std::cell::Cell::get)
}
fn primary() -> Color32 {
    palette().primary
}
fn secondary() -> Color32 {
    palette().secondary
}
fn tertiary() -> Color32 {
    palette().tertiary
}
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
fn glass() -> Color32 {
    with_alpha(primary(), 174)
}
fn glass_strong() -> Color32 {
    with_alpha(primary(), 222)
}
fn glass_border() -> Color32 {
    with_alpha(secondary(), 47)
}
fn muted() -> Color32 {
    with_alpha(secondary(), 196)
}
fn accent(light: u32, dark: u32) -> Color32 {
    let bg = primary();
    let rgb = if 3 * bg.r() as u16 + 6 * bg.g() as u16 + bg.b() as u16 > 1280 {
        dark
    } else {
        light
    };
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
fn heat(level: f32) -> Color32 {
    let colors = [
        accent(0x57e6a1, 0x00643b),
        accent(0xbade63, 0x4d6600),
        amber(),
        accent(0xff9859, 0xa43f05),
        accent(0xff676f, 0xb5142a),
    ];
    let t = level.clamp(0., 1.) * 4.;
    let i = (t as usize).min(3);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * (t - i as f32)).round() as u8;
    let (a, b) = (colors[i], colors[i + 1]);
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}
fn teal() -> Color32 {
    accent(0x59e5bc, 0x006854)
}
fn blue() -> Color32 {
    accent(0x85baff, 0x1557ae)
}
fn purple() -> Color32 {
    accent(0xc2a3ff, 0x6936ae)
}
fn amber() -> Color32 {
    accent(0xffca78, 0x884900)
}

fn install_palette(next: Palette) {
    ACTIVE_PALETTE.with(|active| active.set(next));
}

fn system_scheme_path() -> Option<std::path::PathBuf> {
    let config = dirs::config_dir()?.join("hypr");
    let lua_config = config.join("hyprland.lua").is_file();
    let extension = if lua_config { "lua" } else { "conf" };
    Some(config.join("scheme").join(format!("current.{extension}")))
}

fn parse_system_palette(path: &std::path::Path) -> Option<Palette> {
    let contents = std::fs::read_to_string(path).ok()?;
    let mut colors = HashMap::<&str, Color32>::new();
    for line in contents.lines() {
        let line = line.trim();
        let Some((key, value)) = line.strip_prefix('$').unwrap_or(line).split_once('=') else {
            continue;
        };
        let value = value
            .trim()
            .trim_end_matches(',')
            .trim()
            .trim_matches('"')
            .trim_start_matches('#');
        if value.len() != 6 {
            continue;
        }
        let Ok(rgb) = u32::from_str_radix(value, 16) else {
            continue;
        };
        colors.insert(
            key.trim(),
            Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
        );
    }
    Some(Palette {
        primary: *colors.get("surface")?,
        secondary: *colors.get("onSurface")?,
        tertiary: *colors.get("primary")?,
    })
}

fn apply_egui_palette(ctx: &egui::Context) {
    let mut visuals = if theme::light() {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    let accent = tertiary();
    let foreground = secondary();
    let border = glass_border();
    visuals.override_text_color = Some(foreground);
    visuals.weak_text_color = Some(muted());
    visuals.hyperlink_color = accent;
    visuals.selection.bg_fill = with_alpha(accent, 70);
    visuals.selection.stroke.color = foreground;
    visuals.panel_fill = primary();
    visuals.window_fill = glass_strong();
    visuals.window_stroke.color = border;
    visuals.extreme_bg_color = primary();
    visuals.faint_bg_color = with_alpha(secondary(), 20);
    visuals.code_bg_color = glass();
    visuals.text_edit_bg_color = Some(glass_strong());
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.fg_stroke.color = foreground;
        widget.bg_stroke.color = border;
    }
    visuals.widgets.hovered.bg_fill = with_alpha(accent, 50);
    visuals.widgets.active.bg_fill = with_alpha(accent, 86);
    ctx.set_visuals(visuals);
}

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
struct App {
    prefs: settings::Preferences,
    panel: settings::Panel,
    paused: bool,
    suspended: bool,
    battery: (Option<u8>, bool),
    load: Option<sysinfo::LoadAvg>,
    physical_cores: usize,
    ping_enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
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
    ping_rx: Receiver<((Option<f32>, Option<f32>), Vec<String>)>,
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
    #[cfg(test)]
    fn open_database() -> Connection {
        Connection::open_in_memory().unwrap()
    }
    #[cfg(not(test))]
    fn open_database() -> Connection {
        let db_path = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("sys-dashboard");
        let _ = std::fs::create_dir_all(&db_path);
        let database_file = db_path.join("database.sqlite");
        if !database_file.exists() {
            if let Some(config) = dirs::config_dir() {
                for legacy in [
                    config.join("dashboard/database.sqlite"),
                    config.join("Sys Dashboard/database.sqlite"),
                ] {
                    if legacy.exists() {
                        let _ = std::fs::copy(legacy, &database_file);
                        break;
                    }
                }
            }
        }
        Connection::open(&database_file)
            .unwrap_or_else(|_| Connection::open_in_memory().expect("SQLite en memoria"))
    }
    fn new(ctx: &egui::Context) -> Self {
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
        let db = Self::open_database();
        let _ = db.execute_batch("CREATE TABLE IF NOT EXISTS stats (id INTEGER PRIMARY KEY AUTOINCREMENT, cpu REAL, ram REAL, timestamp DATETIME DEFAULT CURRENT_TIMESTAMP)");
        let _ = db.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value INTEGER NOT NULL)",
        );
        let light = db
            .query_row("SELECT value FROM settings WHERE key='light'", [], |r| {
                r.get(0)
            })
            .unwrap_or(false);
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
        let sound = db
            .query_row("SELECT value FROM settings WHERE key='sound'", [], |r| {
                r.get(0)
            })
            .unwrap_or(true);
        let history = db
            .prepare("SELECT cpu, ram FROM stats ORDER BY timestamp DESC LIMIT 100")
            .and_then(|mut stmt| {
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
            })
            .unwrap_or_default();
        let history = history.into_iter().rev().collect();
        let (ping_tx, ping_rx) = mpsc::sync_channel(1);

        let ping_enabled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let enabled = std::sync::Arc::downgrade(&ping_enabled);
        std::thread::spawn(move || {
            loop {
                let Some(flag) = enabled.upgrade() else { break };
                if flag.load(std::sync::atomic::Ordering::Relaxed)
                    && ping_tx.send((ping_stats(), interface_addresses())).is_err()
                {
                    break;
                }
                drop(flag);
                std::thread::sleep(Duration::from_secs(5));
            }
        });
        Self {
            prefs,
            panel: Default::default(),
            paused: false,
            suspended: false,
            battery: (None, false),
            load: None,
            physical_cores: System::physical_core_count().unwrap_or(0),
            ping_enabled,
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
            ping_rx,
            interfaces: interface_addresses(),
        }
    }
    fn refresh_gpu(&mut self) {
        self.gpus.refresh(true);
        self.gpu_samples = self
            .gpus
            .iter()
            .map(|gpu| GpuSample {
                name: gpu
                    .model()
                    .or(gpu.vendor())
                    .unwrap_or(tr("GPU desconocida", "Unknown GPU"))
                    .to_owned(),
                usage: gpu.usage(),
                used_memory: gpu.used_memory(),
                total_memory: gpu.total_memory(),
            })
            .collect();
        let gpu_usage = self
            .gpu_samples
            .iter()
            .filter_map(|g| g.usage)
            .next()
            .unwrap_or(0.);
        self.gpu_history.push_back(gpu_usage);
        if self.gpu_samples.iter().all(|g| g.usage.is_none())
            && let Some(mhz) = views::gpu_clock()
        {
            self.gpu_frequency.push_back(mhz);
        } else {
            self.gpu_frequency.clear();
        }
        for h in [&mut self.gpu_history, &mut self.gpu_frequency] {
            if h.len() > 120 {
                h.pop_front();
            }
        }
    }
    fn refresh(&mut self) {
        self.battery = battery_info();
        self.load = System::load_average().ok();
        while let Ok(((ping, jitter), interfaces)) = self.ping_rx.try_recv() {
            self.ping_ms = ping;
            self.jitter_ms = jitter;
            self.interfaces = interfaces;
            for (sample, history) in [
                (ping, &mut self.latency_history),
                (jitter, &mut self.jitter_history),
            ] {
                if let Some(v) = sample {
                    history.push_back(v);
                    if history.len() > 30 {
                        history.pop_front();
                    }
                } else {
                    history.clear();
                }
            }
        }
        self.system.refresh_cpu_all();
        self.core_history
            .resize_with(self.system.cpus().len(), VecDeque::new);
        for (cpu, h) in self.system.cpus().iter().zip(&mut self.core_history) {
            h.push_back(cpu.usage());
            if h.len() > 48 {
                h.pop_front();
            }
        }
        self.system.refresh_memory();
        // Only sample processes. Linux provides the thread count directly in stat.
        let metadata = sysinfo::UpdateKind::OnlyIfNotSet;
        let mut fields = sysinfo::ProcessRefreshKind::nothing()
            .with_memory()
            .with_cpu()
            .with_disk_usage()
            .with_exe(metadata)
            .with_user(metadata)
            .without_tasks();
        if !self.prefs.private {
            fields = fields.with_cmd(metadata);
        }
        self.system
            .refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, fields);
        self.networks.refresh(true);

        self.users.refresh();
        let cpu = self.system.global_cpu_usage();
        let cpu_scale = self.system.cpus().len().max(1) as f32;
        let total = self.system.total_memory() as f64 / 1_073_741_824.;
        let used = self.system.used_memory() as f64 / 1_073_741_824.;
        let totals = self.networks.iter().fold((0u64, 0u64), |a, (_, n)| {
            (a.0 + n.received(), a.1 + n.transmitted())
        });
        let seconds = self.last_tick.elapsed().as_secs_f64().max(0.01);
        let down = (totals.0 as f64 / seconds) as u64;
        let up = (totals.1 as f64 / seconds) as u64;
        self.download_history.push_back(down as f32);
        self.upload_history.push_back(up as f32);
        self.process_rows = self
            .system
            .processes()
            .iter()
            .filter(|(_, process)| process.thread_kind().is_none())
            .map(|(pid, p)| {
                let io = p.disk_usage();
                let owner = p
                    .user_id()
                    .and_then(|id| self.users.get_user_by_id(id))
                    .map(|u| u.name().to_owned())
                    .unwrap_or_else(|| tr("desconocido", "unknown").into());
                ProcessRow {
                    started: p.start_time(),
                    pid: pid.as_u32(),
                    name: process_program(p),
                    executable: p
                        .exe()
                        .map(|path| path.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    command: if self.prefs.private {
                        String::new()
                    } else {
                        p.cmd()
                            .iter()
                            .map(|arg| arg.to_string_lossy())
                            .collect::<Vec<_>>()
                            .join(" ")
                    },
                    owner,
                    parent: p.parent().map(|parent| parent.as_u32()),
                    threads: std::cell::OnceCell::new(),
                    cpu: p.cpu_usage() / cpu_scale,
                    memory: p.memory(),
                    status: format!("{:?}", p.status()),
                    read: io.read_bytes,
                    written: io.written_bytes,
                    runtime: p.run_time(),
                }
            })
            .collect();
        let active_pids: HashSet<_> = self.process_rows.iter().map(ProcessRow::identity).collect();
        let total_memory = self.system.total_memory().max(1) as f32;
        for process in &self.process_rows {
            let history = self.process_history.entry(process.identity()).or_default();
            history.push_back((process.cpu, process.memory as f32 * 100. / total_memory));
            if history.len() > 120 {
                history.pop_front();
            }
        }
        self.process_history
            .retain(|pid, _| active_pids.contains(pid));
        self.sample = Sample {
            cpu,
            ram_used: used,
            ram_total: total,
            cache: meminfo_value("Cached").unwrap_or(0),
            down,
            up,
        };
        self.cpu_history.push_back(cpu);
        self.cpu_history_detail.push_back(cpu);
        self.memory_history
            .push_back((used as f32, self.system.used_swap() as f32 / 1_073_741_824.));
        if self.memory_history.len() > 120 {
            self.memory_history.pop_front();
        }
        if self.cpu_history.len() > 60 {
            self.cpu_history.pop_front();
        }
        for values in [
            &mut self.cpu_history_detail,
            &mut self.download_history,
            &mut self.upload_history,
        ] {
            if values.len() > 120 {
                values.pop_front();
            }
        }
        if self.last_saved.elapsed() >= Duration::from_secs(60) {
            let ram = if total > 0. { used * 100. / total } else { 0. };
            if let Err(e) = self.db.execute(
                "INSERT INTO stats (cpu,ram) VALUES (?1,?2)",
                params![cpu, ram],
            ) {
                self.error = Some(e.to_string());
            } else {
                self.history.push((cpu, ram as f32));
                if self.history.len() > 100 {
                    self.history.remove(0);
                }
            }
            self.last_saved = Instant::now();
        }
    }
}

impl App {
    fn render_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt(self.page as u8)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .inner_margin(24.)
                    .show(ui, |ui| match self.page {
                        Page::Cpu => self.cpu_page(ui),
                        Page::Memory => self.memory_page(ui),
                        Page::Network => self.network_page(ui),
                        Page::Processes => self.processes_page(ui),
                        Page::General => {}
                    });
            });
    }

    fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.heading(
                    egui::RichText::new(title)
                        .color(secondary())
                        .size(24.)
                        .strong(),
                );
                if settings::paused() {
                    ui.colored_label(amber(), tr("En pausa  ·  Ctrl + P", "Paused  ·  Ctrl + P"));
                } else {
                    ui.label(egui::RichText::new(subtitle).color(muted()).size(12.));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clock_widget(ui);
            });
        });
        ui.add_space(16.);
    }

    fn processes_page(&mut self, ui: &mut egui::Ui) {
        Self::page_title(
            ui,
            tr("Procesos", "Processes"),
            tr(
                "Filtrá, ordená y seleccioná un proceso para abrir sus detalles",
                "Filter, sort or select a process to see details",
            ),
        );
        let narrow = ui.available_width() < 720.;
        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                [
                    if narrow {
                        ui.available_width()
                    } else {
                        (ui.available_width() - 480.).clamp(180., 300.)
                    },
                    40.,
                ],
                egui::TextEdit::singleline(&mut self.process_filter)
                    .hint_text(if !narrow && ui.available_width() < 790. {
                        tr("Buscar procesos", "Search processes")
                    } else if self.prefs.private {
                        tr("Buscar PID, programa o usuario", "Search PID, app or user")
                    } else {
                        tr(
                            "Buscar PID, programa, comando o usuario",
                            "Search PID, app, command or user",
                        )
                    })
                    .align(egui::Align2::LEFT_CENTER)
                    .frame(
                        egui::Frame::new()
                            .fill(glass_strong())
                            .stroke(Stroke::new(1., glass_border()))
                            .corner_radius(14.)
                            .inner_margin(egui::Margin::symmetric(12, 7)),
                    ),
            );
            ui.add_space(4.);
            for (sort, label) in [
                (ProcessSort::Cpu, "CPU"),
                (ProcessSort::Memory, "RAM"),
                (ProcessSort::Pid, "PID"),
                (ProcessSort::Name, tr("Programa", "App")),
                (ProcessSort::Arguments, tr("Comando", "Command")),
                (ProcessSort::Threads, tr("Hilos", "Threads")),
                (ProcessSort::Owner, tr("Usuario", "User")),
            ] {
                if self.prefs.private && sort == ProcessSort::Arguments {
                    continue;
                }
                let selected = self.process_sort == sort;
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(label).size(13.))
                            .selected(selected)
                            .fill(if selected {
                                with_alpha(tertiary(), 78)
                            } else {
                                with_alpha(secondary(), 20)
                            })
                            .stroke(Stroke::new(
                                1.,
                                if selected {
                                    with_alpha(tertiary(), 110)
                                } else {
                                    with_alpha(secondary(), 38)
                                },
                            ))
                            .corner_radius(14.)
                            .min_size(Vec2::new(50., 38.)),
                    )
                    .clicked()
                {
                    if self.process_sort == sort {
                        self.process_descending = !self.process_descending;
                    } else {
                        self.process_sort = sort;
                        self.process_descending = matches!(
                            sort,
                            ProcessSort::Cpu | ProcessSort::Memory | ProcessSort::Threads
                        );
                    }
                }
            }
        });
        let filter = self.process_filter.to_lowercase();
        let mut rows: Vec<_> = self
            .process_rows
            .iter()
            .filter(|p| {
                filter.is_empty()
                    || p.pid.to_string().contains(&filter)
                    || p.name.to_lowercase().contains(&filter)
                    || p.command.to_lowercase().contains(&filter)
                    || p.executable.to_lowercase().contains(&filter)
                    || p.owner.to_lowercase().contains(&filter)
            })
            .collect();
        rows.sort_by(|a, b| {
            let sort = match self.process_sort {
                ProcessSort::Cpu => a
                    .cpu
                    .total_cmp(&b.cpu)
                    .then_with(|| a.memory.cmp(&b.memory))
                    .then_with(|| b.pid.cmp(&a.pid)),
                ProcessSort::Memory => a
                    .memory
                    .cmp(&b.memory)
                    .then_with(|| a.cpu.total_cmp(&b.cpu))
                    .then_with(|| b.pid.cmp(&a.pid)),
                ProcessSort::Pid => a.pid.cmp(&b.pid),
                ProcessSort::Name => a.name.cmp(&b.name),
                ProcessSort::Arguments => a.command.cmp(&b.command),
                ProcessSort::Threads => a.threads().cmp(&b.threads()),
                ProcessSort::Owner => a.owner.cmp(&b.owner),
            };
            if self.process_descending {
                sort.reverse()
            } else {
                sort
            }
        });
        ui.add_space(12.);
        panel_icon(
            ui,
            tr("Procesos activos", "Active processes"),
            Icon::Processes,
            blue(),
            |ui| {
                let table_width = ui.available_width();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(trf!(
                            "{} procesos  ·  Rojo desde 3% de CPU",
                            "{} processes  ·  Red at 3% CPU",
                            rows.len()
                        ))
                        .color(muted())
                        .size(12.),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(if self.process_descending {
                                "↓"
                            } else {
                                "↑"
                            })
                            .color(teal())
                            .size(13.),
                        );
                        ui.label(
                            egui::RichText::new(sort_label(self.process_sort))
                                .color(muted())
                                .size(12.),
                        );
                    });
                });
                if rows.is_empty() {
                    ui.label(tr(
                        "No hay procesos que coincidan con el filtro.",
                        "No matching processes.",
                    ));
                }
                process_header(ui, table_width, true);
                let scale = ProcessScale::new(&rows, self.system.total_memory());
                // Preserve the scroll extent without constructing widgets for offscreen rows.
                let stride = process_height(true) + ui.spacing().item_spacing.y;
                let top = ui.cursor().top();
                let start =
                    (((ui.clip_rect().top() - top) / stride).floor() as usize).min(rows.len());
                let end = (((ui.clip_rect().bottom() - top) / stride).ceil() as usize)
                    .clamp(start, rows.len());
                ui.add_space(start as f32 * stride);
                for row in &rows[start..end] {
                    ui.push_id(row.pid, |ui| {
                        if process_row(
                            ui,
                            row,
                            true,
                            self.selected_process == Some(row.identity()),
                            scale,
                            self.process_history.get(&row.identity()),
                        ) {
                            self.selected_process = Some(row.identity());
                            self.confirm = None;
                            self.process_drawer_open = true;
                            self.drawer_opened_at = Some(Instant::now());
                        }
                    });
                }
                ui.add_space((rows.len() - end) as f32 * stride);
            },
        );
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        input.max_texture_side = Some(input.max_texture_side.unwrap_or(2048).min(2048));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0., 0., 0., 0.]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.theme_pending {
            install_palette(self.active_scheme().for_mode(self.light));
            apply_egui_palette(&ctx);
            self.theme_pending = false;
        }
        let drawer_before = self.process_drawer_open;
        if self.last_palette_check.elapsed() >= Duration::from_millis(500) {
            self.last_palette_check = Instant::now();
            if let Some(path) = self.palette_path.as_deref() {
                let modified = std::fs::metadata(path)
                    .ok()
                    .and_then(|metadata| metadata.modified().ok());
                if modified != self.palette_modified {
                    self.scheme = modified.and_then(|_| parse_system_palette(path));
                    self.palette_modified = modified;
                    if !self.prefs.builtin {
                        install_palette(self.active_scheme().for_mode(self.light));
                        apply_egui_palette(&ctx);
                        ctx.request_repaint();
                    }
                }
            }
        }

        self.settings_shortcuts(&ctx);
        self.suspended = self.paused
            || (self.prefs.auto_pause
                && ctx.input(|i| !i.focused || i.viewport().minimized.unwrap_or(false)));
        settings::activate(self.prefs, self.suspended);
        self.ping_enabled
            .store(!self.suspended, std::sync::atomic::Ordering::Relaxed);
        let interval = Duration::from_millis(self.prefs.interval());
        let due = self.sample_times.is_empty()
            || (!self.suspended && self.last_tick.elapsed() >= interval);
        if due {
            self.refresh();
            self.last_tick = Instant::now();
            self.sample_times.push_back(self.last_tick);
            if self.sample_times.len() > 120 {
                self.sample_times.pop_front();
            }
            settings::record_times(&self.sample_times);
        }

        ctx.request_repaint_after(if self.suspended {
            Duration::from_secs(1)
        } else {
            interval.saturating_sub(self.last_tick.elapsed())
        });
        let viewport = ui.max_rect();
        ui.painter().rect_filled(
            viewport,
            0.,
            with_alpha(
                primary(),
                if self.prefs.opaque {
                    255
                } else if theme::light() {
                    208
                } else {
                    130
                },
            ),
        );
        let collapsed =
            liquid::compact_window(viewport.size()) || self.sidebar_collapsed.unwrap_or(false);
        let (position, velocity) = self
            .sidebar_motion
            .advance(ctx.input(|i| i.time), collapsed);
        if velocity != 0. || position != if collapsed { 0. } else { 1. } {
            ctx.request_repaint();
        }
        let openness = position.clamp(0., 1.);
        let travel = (viewport.width() - 680.).clamp(100., 140.);
        let sidebar_width = 80. + (travel * position).clamp(-12., travel + 20.);
        let background = ui.painter().clone();
        let frame = background.add(egui::Shape::Noop);
        egui::Panel::left("sidebar")
            .size_range(sidebar_width..=sidebar_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.inner_margin(10.))
            .show(ui, |ui| {
                if let Some(next) = liquid::sidebar_header(ui, self.logo.id(), openness, collapsed)
                {
                    self.sidebar_collapsed = Some(next);
                    ui.ctx().request_repaint();
                }
                let mut tab = self.navigation(ui, openness);
                // The neck of the active tab widens while the rail is moving.
                tab.stretch += (velocity.abs() * 1.45).min(14.);
                background.set(frame, liquid::frame(viewport, sidebar_width, tab));
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .inner_margin(egui::Margin {
                        left: 0,
                        top: 10,
                        bottom: 10,
                        right: 10,
                    }),
            )
            .show(ui, |ui| {
                let entering = self.entered.is_none_or(|(p, _)| p != self.page);
                if !self.suspended && (entering || due) {
                    match self.page {
                        Page::Cpu => {
                            if entering {
                                self.gpu_history.clear();
                                self.gpu_frequency.clear();
                            }
                            self.components.refresh(true);
                            self.refresh_gpu();
                        }
                        Page::Memory => self.disks.refresh(true),
                        _ => {}
                    }
                }
                if entering {
                    if self.entered.is_some() && self.sound {
                        feedback::play(Cue::Navigate);
                    }
                    self.entered = Some((self.page, Instant::now()));
                }
                let age = if self.prefs.reduce {
                    1.
                } else {
                    self.entered.unwrap().1.elapsed().as_secs_f32()
                };
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("page-age"), age));
                if age < 0.85 {
                    ctx.request_repaint();
                }
                let fade = reveal(ui, 0., 0.32);
                ui.set_opacity(fade);
                ui.add_space(22. * (1. - spring(age / 0.48)));
                if self.page != Page::General {
                    self.render_page(ui);
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .inner_margin(24.)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.heading(
                                            egui::RichText::new(tr("Panel general","Overview"))
                                                .color(secondary())
                                                .size(22.)
                                                .strong(),
                                        );
                                        ui.label(
                                            egui::RichText::new(if self.suspended {
                                                tr("En pausa  ·  Ctrl + P","Paused  ·  Ctrl + P")
                                            } else {
                                                tr("Actividad del sistema en tiempo real","Live system activity")
                                            })
                                            .color(muted())
                                            .size(11.),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            clock_widget(ui);
                                        },
                                    );
                                });
                                ui.add_space(16.);
                                self.overview_cards(ui);
                                ui.add_space(16.);
                                let width = ui.available_width();
                                let chart_row_height = 250.;
                                let stacked = width < 690.;
                                let layout = if stacked {
                                    egui::Layout::top_down(egui::Align::Min)
                                } else {
                                    egui::Layout::left_to_right(egui::Align::Min)
                                };
                                ui.with_layout(layout, |ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(
                                            if stacked { width } else { width * 0.62 },
                                            chart_row_height,
                                        ),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            panel_icon(ui, tr("Uso de CPU","CPU usage"), Icon::Cpu, teal(), |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(trf!("Media  {:.1}%    ·    Pico  {:.1}%","Avg  {:.1}%    ·    Peak  {:.1}%",
                                                            average(&self.cpu_history),
                                                            self.cpu_history
                                                                .iter()
                                                                .copied()
                                                                .fold(0., f32::max)
                                                        ))
                                                        .color(muted())
                                                        .size(12.),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.colored_label(
                                                                teal(),
                                                                if self.suspended {
                                                                    tr("En pausa","Paused")
                                                                } else {
                                                                    tr("En vivo","Live")
                                                                },
                                                            );
                                                        },
                                                    );
                                                });
                                                chart(ui, &self.cpu_history, "CPU", teal());
                                            });
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(
                                            if stacked { width } else { width * 0.38 - 8. },
                                            chart_row_height,
                                        ),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            panel_icon(
                                                ui,
                                                tr("Historial","History"),
                                                Icon::Chart,
                                                purple(),
                                                |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            egui::RichText::new(
                                                                tr("CPU y RAM  ·  Muestras por minuto","CPU and RAM  ·  Per minute"),
                                                            )
                                                            .color(muted())
                                                            .size(12.),
                                                        );
                                                    });
                                                    history_chart(ui, &self.history);
                                                },
                                            );
                                        },
                                    );
                                });
                                ui.add_space(16.);
                                panel_icon(ui, tr("Procesos","Processes"), Icon::Processes, blue(), |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(trf!("Top 5 de {}  ·  Rojo desde 3% de CPU","Top 5 of {}  ·  Red at 3% CPU",
                                                self.process_rows.len()
                                            ))
                                            .color(muted())
                                            .size(12.),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(tr("Ver todos","View all"))
                                                            .corner_radius(12.)
                                                            .fill(with_alpha(tertiary(), 35))
                                                            .min_size(Vec2::new(86., 26.)),
                                                    )
                                                    .clicked()
                                                {
                                                    self.page = Page::Processes;
                                                }
                                                liquid::resource_selector(
                                                    ui,
                                                    &mut self.memory_view,
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(8.);
                                    let mut list: Vec<_> = self.process_rows.iter().collect();
                                    let rank=|a:&&ProcessRow,b:&&ProcessRow|{
                                        let cpu=b.cpu.total_cmp(&a.cpu);
                                        let ram=b.memory.cmp(&a.memory);
                                        (if self.memory_view{ram.then(cpu)}else{cpu.then(ram)}).then(a.pid.cmp(&b.pid))
                                    };
                                    if list.len()>5{
                                        list.select_nth_unstable_by(5,rank);
                                        list.truncate(5);
                                    }
                                    list.sort_unstable_by(rank);
                                    process_header(ui, ui.available_width(), false);
                                    let scale =
                                        ProcessScale::new(&list, self.system.total_memory());
                                    for row in list {
                                        if process_row(
                                            ui,
                                            row,
                                            false,
                                            self.selected_process == Some(row.identity()),
                                            scale,
                                            self.process_history.get(&row.identity()),
                                        ) {
                                            self.selected_process = Some(row.identity());
                                            self.confirm = None;
                                            self.process_drawer_open = true;
                                            self.drawer_opened_at = Some(Instant::now());
                                        }
                                    }
                                });
                                if let Some(err) = &self.error {
                                    ui.colored_label(Color32::LIGHT_RED, format!("SQLite: {err}"));
                                }
                            });
                    });
            });
        if self.process_drawer_open && !drawer_before {
            self.drawer_motion.start_opening(ctx.input(|i| i.time));
        }
        self.draw_process_drawer(ui.ctx(), viewport);
        self.show_settings(&ctx);
        if drawer_before != self.process_drawer_open && self.sound {
            feedback::play(if self.process_drawer_open {
                Cue::Open
            } else {
                Cue::Close
            });
        }
    }
}

impl App {
    fn draw_process_drawer(&mut self, ctx: &egui::Context, viewport: Rect) {
        let backdrop_id = egui::Id::NULL.with(egui::IdSalt::new("process-drawer-backdrop"));
        let drawer_area_id = egui::Id::NULL.with(egui::IdSalt::new("process-drawer-area"));
        let drawer_animation_id = egui::Id::NULL.with(egui::IdSalt::new("process-drawer-slide"));
        let drawer_age = if self.prefs.reduce {
            1.
        } else {
            self.drawer_opened_at
                .map(|opened| opened.elapsed().as_secs_f32())
                .unwrap_or(1.)
        };
        if !self.panel.visible() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.process_drawer_open = false;
        }
        let (progress, velocity) = self
            .drawer_motion
            .advance(ctx.input(|i| i.time), !self.process_drawer_open);
        if velocity != 0.
            || (self.process_drawer_open && (drawer_age < 0.8 || progress != 1.))
            || (!self.process_drawer_open && progress != 0.)
        {
            ctx.request_repaint();
        }
        let stage = |name: &'static str, delay: f32| {
            if self.prefs.reduce {
                return 1.;
            }
            let animated = ctx.animate_bool_with_time(
                drawer_animation_id.with(egui::IdSalt::new(name)),
                self.process_drawer_open && drawer_age >= delay * 0.27,
                0.18,
            );
            if !self.process_drawer_open && progress > 0.001 {
                1.
            } else {
                animated
            }
        };
        let title_alpha = stage("process-drawer-title", 0.54);
        let metrics_alpha = [
            stage("process-drawer-metrics-1", 0.56),
            stage("process-drawer-metrics-2", 0.66),
            stage("process-drawer-metrics-3", 0.76),
        ];
        let details_alpha = stage("process-drawer-details", 0.85);
        let io_alpha = stage("process-drawer-io", 0.95);
        let chart_alpha = stage("process-drawer-chart", 1.04);
        let action_alpha = stage("process-drawer-action", 1.14);
        if !self.process_drawer_open && progress <= 0.001 {
            self.selected_process = None;
            return;
        }
        let Some(row) = self
            .selected_process
            .and_then(|key| self.process_rows.iter().find(|row| row.identity() == key))
            .cloned()
        else {
            self.process_drawer_open = false;
            self.selected_process = None;
            return;
        };

        egui::Area::new(backdrop_id)
            .order(egui::Order::Foreground)
            .fixed_pos(viewport.min)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_min_size(viewport.size());
                let (rect, response) =
                    ui.allocate_exact_size(viewport.size(), egui::Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(
                    rect,
                    0.,
                    with_alpha(primary(), (progress.clamp(0., 1.) * 134.) as u8),
                );
                // Continue the drawer caps across the entire frame, including its margins.
                let cap = primary().lerp_to_gamma(tertiary(), 0.105);
                for y in [viewport.top(), viewport.bottom() - 10.] {
                    painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(viewport.left(), y),
                            Vec2::new(viewport.width(), 10.),
                        ),
                        0.,
                        with_alpha(cap, (255. * progress.clamp(0., 1.)) as u8),
                    );
                }
                if response.clicked() {
                    self.process_drawer_open = false;
                }
            });

        let drawer_width = (viewport.width() * 0.36)
            .clamp(410., 520.)
            .min(viewport.width() - 36.);
        let drawer_height = viewport.height();
        let reveal = progress.clamp(0., 1.) * drawer_width + (progress - 1.).max(0.) * 130.;
        let drawer_position = Pos2::new(
            viewport.right() + 36. - reveal - 36. * progress.clamp(0., 1.),
            viewport.top(),
        );
        egui::Area::new(drawer_area_id)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(drawer_position)
            .constrain(false)
            .movable(false)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(drawer_width, drawer_height),
                    egui::Sense::hover(),
                );
                let rail = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right().max(viewport.right()), rect.bottom()),
                );
                liquid::drawer(ui, rail, velocity);
                let inner = rect.shrink(24.);
                let action_size = Vec2::new(inner.width(), 42.);
                let action_rect = Rect::from_min_size(
                    Pos2::new(inner.left(), inner.bottom() - action_size.y),
                    action_size,
                );
                let content_rect = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.right(), action_rect.top() - 12.),
                );
                let mut panel = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min))
                        .id_salt(("process-drawer-content", row.pid)),
                );
                panel.set_clip_rect(content_rect);
                egui::ScrollArea::vertical()
                    .id_salt(("process-body", row.pid))
                    .auto_shrink([false, false])
                    .show(&mut panel, |panel| {
                        panel.scope(|ui| {
                            ui.set_opacity(title_alpha);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(&row.name)
                                            .size(22.)
                                            .strong()
                                            .color(secondary()),
                                    );
                                    ui.label(
                                        egui::RichText::new(trf!(
                                            "Proceso {} · {}",
                                            "Process {} · {}",
                                            row.pid,
                                            row.status
                                        ))
                                        .size(13.)
                                        .color(muted()),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Min),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×").size(22.),
                                                )
                                                .corner_radius(18.)
                                                .min_size(Vec2::splat(38.)),
                                            )
                                            .clicked()
                                        {
                                            self.process_drawer_open = false;
                                        }
                                    },
                                );
                            });
                        });
                        panel.add_space(14.);
                        let col_width = (inner.width() - 20.) / 2.;
                        let scale = ProcessScale::from_iter(
                            self.process_rows.iter(),
                            self.system.total_memory(),
                        );
                        let metrics = [
                            ("CPU", format!("{:.1}%", row.cpu), heat(row.cpu / scale.cpu)),
                            (
                                tr("Memoria", "Memory"),
                                compact_bytes(row.memory),
                                heat(row.memory as f32 / scale.memory as f32),
                            ),
                            (tr("Hilos", "Threads"), row.threads().to_string(), purple()),
                            (tr("Usuario", "User"), row.owner.clone(), muted()),
                            (
                                tr("Padre", "Parent"),
                                row.parent
                                    .map(|pid| pid.to_string())
                                    .unwrap_or_else(|| "—".into()),
                                muted(),
                            ),
                            (
                                tr("Activo", "Uptime"),
                                format_duration(row.runtime),
                                muted(),
                            ),
                        ];
                        for row_index in 0..3 {
                            panel.scope(|ui| {
                                ui.set_opacity(metrics_alpha[row_index]);
                                ui.horizontal(|ui| {
                                    let (left, right) =
                                        (&metrics[row_index * 2], &metrics[row_index * 2 + 1]);
                                    process_detail_chip(
                                        ui,
                                        col_width,
                                        left.0,
                                        left.1.clone(),
                                        left.2,
                                    );
                                    ui.add_space(12.);
                                    process_detail_chip(
                                        ui,
                                        col_width,
                                        right.0,
                                        right.1.clone(),
                                        right.2,
                                    );
                                });
                            });
                            panel.add_space(8.);
                        }
                        panel.scope(|ui| {
                            ui.set_opacity(details_alpha);
                            ui.separator();
                            detail_section(
                                ui,
                                tr("Ejecutable", "Executable"),
                                if row.executable.is_empty() {
                                    tr("No disponible", "Unavailable")
                                } else {
                                    &row.executable
                                },
                            );
                            detail_section(
                                ui,
                                tr("Comando", "Command"),
                                if self.prefs.private {
                                    tr("Oculto por privacidad", "Hidden for privacy")
                                } else if row.command.is_empty() {
                                    tr("No disponible", "Unavailable")
                                } else {
                                    &row.command
                                },
                            );
                        });
                        panel.scope(|ui| {
                            ui.set_opacity(io_alpha);
                            ui.add_space(12.);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(tr("Lectura", "Read"))
                                            .color(muted())
                                            .size(12.),
                                    );
                                    ui.label(
                                        egui::RichText::new(bytes(row.read))
                                            .color(secondary())
                                            .strong(),
                                    );
                                });
                                ui.add_space(28.);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(tr("Escritura", "Written"))
                                            .color(muted())
                                            .size(12.),
                                    );
                                    ui.label(
                                        egui::RichText::new(bytes(row.written))
                                            .color(secondary())
                                            .strong(),
                                    );
                                });
                            });
                        });
                        panel.scope(|ui| {
                            ui.set_opacity(chart_alpha);
                            ui.add_space(12.);
                            ui.label(
                                egui::RichText::new(tr(
                                    "Historial de CPU y memoria",
                                    "CPU and memory history",
                                ))
                                .color(secondary())
                                .size(14.)
                                .strong(),
                            );
                            let history = self.process_history.get(&row.identity());
                            if let Some(history) = history {
                                let graph_height = (content_rect.height() - 475.).clamp(156., 280.);
                                process_history_chart(ui, history, graph_height);
                            } else {
                                ui.label(
                                    egui::RichText::new(tr(
                                        "Recopilando datos…",
                                        "Collecting data…",
                                    ))
                                    .color(muted()),
                                );
                            }
                        });
                    });
                let mut footer = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(action_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min))
                        .id_salt(("process-drawer-action", row.pid)),
                );
                footer.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.scope(|ui| {
                        ui.set_opacity(action_alpha);
                        let blocked = self.prefs.readonly || self.suspended;
                        let confirmed = self.confirm.is_some_and(|(pid, start, t)| {
                            pid == row.pid
                                && start == row.started
                                && t.elapsed() < Duration::from_secs(4)
                        });
                        if blocked || !self.process_drawer_open || action_alpha < 0.95 {
                            ui.disable();
                        }
                        if ui
                            .add_sized(
                                [action_size.x, action_size.y],
                                egui::Button::new(
                                    egui::RichText::new(if self.prefs.readonly {
                                        tr("Solo lectura", "Read-only")
                                    } else if self.suspended {
                                        tr("Monitor en pausa", "Monitoring paused")
                                    } else if confirmed {
                                        tr("Confirmar finalización", "Confirm termination")
                                    } else {
                                        tr("Terminar proceso", "End process")
                                    })
                                    .color(accent(0xff9e9e, 0x9c1632))
                                    .strong(),
                                )
                                .fill(Color32::from_rgba_unmultiplied(173, 54, 66, 58))
                                .stroke(Stroke::new(
                                    1.,
                                    Color32::from_rgba_unmultiplied(255, 130, 140, 85),
                                ))
                                .corner_radius(14.),
                            )
                            .clicked()
                        {
                            if self.prefs.confirm && !confirmed {
                                self.confirm = Some((row.pid, row.started, Instant::now()));
                                return;
                            }
                            self.confirm = None;
                            let pid = sysinfo::Pid::from(row.pid as usize);
                            self.system
                                .refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
                            if let Some(process) = self
                                .system
                                .process(pid)
                                .filter(|p| p.start_time() == row.started)
                            {
                                if !process.kill() {
                                    self.error = Some(trf!(
                                        "No se pudo finalizar el proceso {}",
                                        "Could not end process {}",
                                        row.pid
                                    ));
                                } else {
                                    self.process_drawer_open = false;
                                }
                            }
                        }
                    });
                });
            });
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, drawer_area_id));
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Clock,
    Sound,
    Lock,
    Pause,
    Motion,
    Shield,
    Dashboard,
    SidebarCollapse,
    Cpu,
    Memory,
    Network,
    Processes,
    Battery,
    Download,
    Upload,
    Chart,
    Gpu,
    Temperature,
    Disk,
}

fn panel_icon(
    ui: &mut egui::Ui,
    title: &str,
    kind: Icon,
    color: Color32,
    add: impl FnOnce(&mut egui::Ui),
) {
    let width = ui.available_width();
    egui::Frame::new()
        .inner_margin(16.)
        .corner_radius(22.)
        .fill(glass())
        .stroke(Stroke::new(1.2, glass_border()))
        .show(ui, |content| {
            content.set_width((width - 34.4).max(1.));
            content.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .color(secondary())
                        .size(17.)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    icon(ui, kind, color, 16.);
                });
            });
            content.add_space(10.);
            add(content);
        });
}

fn paint_glass_surface(ui: &egui::Ui, rect: Rect, rounding: f32) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, rounding, glass());
    painter.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.2, glass_border()),
        egui::StrokeKind::Inside,
    );
}

#[derive(Clone, Copy)]
struct ProcessScale {
    cpu: f32,
    memory: u64,
    total: u64,
}
impl ProcessScale {
    fn new(rows: &[&ProcessRow], total: u64) -> Self {
        Self::from_iter(rows.iter().copied(), total)
    }
    fn from_iter<'a>(rows: impl Iterator<Item = &'a ProcessRow>, total: u64) -> Self {
        let limit = settings::current().ram_limit;
        let memory = if limit == 0 {
            rows.map(|p| p.memory).max().unwrap_or(1)
        } else {
            total / 100 * limit as u64
        };
        Self {
            cpu: 3.,
            memory: memory.max(1),
            total: total.max(1),
        }
    }
}

fn process_header(ui: &mut egui::Ui, width: f32, full: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 24.), egui::Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let header = |x: f32, label: &str, color| {
        ui.painter().text(
            r.left_center() + Vec2::new(x * width, 0.),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(12.),
            color,
        )
    };
    header(0.01, tr("Programa  /  PID", "App  /  PID"), muted());
    if full {
        header(0.31, tr("Usuario", "User"), muted());
        header(0.45, tr("Hilos", "Threads"), purple());
    } else {
        header(0.31, tr("Actividad de CPU", "CPU activity"), muted());
    }
    header(0.56, "CPU", secondary());
    header(0.79, tr("Memoria", "Memory"), secondary());
}

fn process_height(full: bool) -> f32 {
    if settings::current().compact {
        40.
    } else if full {
        55.
    } else {
        46.
    }
}
fn process_row(
    ui: &mut egui::Ui,
    row: &ProcessRow,
    full: bool,
    selected: bool,
    scale: ProcessScale,
    history: Option<&VecDeque<(f32, f32)>>,
) -> bool {
    let w = ui.available_width();
    let (r, resp) =
        ui.allocate_exact_size(Vec2::new(w, process_height(full)), egui::Sense::click());
    if ui.is_sizing_pass() || !ui.is_rect_visible(r) {
        return false;
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.14);
    let p = ui.painter_at(r);
    p.rect_filled(
        r,
        11.,
        if selected {
            with_alpha(tertiary(), 45)
        } else {
            with_alpha(secondary(), (8. + hover * 16.) as u8)
        },
    );
    let center = |x: f32| r.left_center() + Vec2::new(w * x, 0.);
    let colors = [teal(), blue(), purple(), amber(), tertiary()];
    let tint = colors[row.name.bytes().fold(0usize, |n, b| n + b as usize) % colors.len()];
    let badge = Rect::from_center_size(center(0.01) + Vec2::new(16., 0.), Vec2::splat(32.));
    p.rect_filled(badge, 10., with_alpha(tint, 36));
    p.text(
        badge.center(),
        egui::Align2::CENTER_CENTER,
        row.name.chars().next().unwrap_or('?').to_ascii_uppercase(),
        egui::FontId::proportional(17.),
        tint,
    );
    let left = badge.right() + 10.;
    let line = |y, text, size, color| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
        job.wrap =
            egui::text::TextWrapping::truncate_at_width((center(0.30).x - left - 4.).max(1.));
        let galley = p.layout_job(job);
        p.galley(
            Pos2::new(left, r.center().y + y - galley.size().y * 0.5),
            galley,
            color,
        );
    };
    line(-8., row.name.clone(), 14., secondary());
    let detail = if full && !row.command.is_empty() {
        row.command.chars().take(90).collect::<String>()
    } else {
        row.owner.clone()
    };
    line(9., format!("PID {}  ·  {}", row.pid, detail), 11., muted());
    if full {
        p.with_clip_rect(Rect::from_min_max(
            r.min,
            Pos2::new(center(0.44).x, r.bottom()),
        ))
        .text(
            center(0.31),
            egui::Align2::LEFT_CENTER,
            &row.owner,
            egui::FontId::proportional(13.),
            secondary(),
        );
        p.text(
            center(0.45),
            egui::Align2::LEFT_CENTER,
            row.threads(),
            egui::FontId::monospace(13.),
            purple(),
        );
    }
    let delay = ((r.top() - ui.clip_rect().top()) / ui.clip_rect().height().max(1.)).clamp(0., 1.);
    let rise = reveal(ui, 0.06 + 0.24 * delay, 0.48);
    if !full && let Some(samples) = history {
        let count = (w * 0.19 / 6.).floor() as usize;
        let max = samples
            .iter()
            .rev()
            .take(count)
            .map(|s| s.0)
            .fold(5., f32::max);
        for (i, s) in samples.iter().rev().take(count).enumerate() {
            let h = 3. + rise * 25. * s.0 / max;
            let x = center(0.31).x + 6. * (count - 1 - i) as f32;
            p.rect_filled(
                Rect::from_min_size(Pos2::new(x, r.center().y + 13. - h), Vec2::new(4., h)),
                2.,
                with_alpha(heat(s.0 / scale.cpu), (85. + 165. * s.0 / max) as u8),
            );
        }
    }
    for (x, v, text) in [
        (0.56, row.cpu / scale.cpu, format!("{:.1}%", row.cpu)),
        (
            0.79,
            row.memory as f32 / scale.memory as f32,
            bytes(row.memory),
        ),
    ] {
        let color = heat(v);
        let pos = center(x);
        let width = w * 0.19;
        let bar = Rect::from_min_size(pos + Vec2::new(0., 7.), Vec2::new(width, 5.));
        p.rect_filled(bar, 3., with_alpha(color, 30));
        let progress = v.clamp(0., 1.);
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(width * progress * rise, 5.)),
            3.,
            color,
        );
        p.text(
            pos - Vec2::new(0., 6.),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::monospace(14.),
            color,
        );
        if x > 0.7 && width > 140. {
            p.text(
                pos + Vec2::new(width, -6.),
                egui::Align2::RIGHT_CENTER,
                format!("{:.1}%", 100. * row.memory as f32 / scale.total as f32),
                egui::FontId::monospace(12.),
                muted(),
            );
        }
    }
    resp.clicked()
}

fn sort_label(sort: ProcessSort) -> &'static str {
    match sort {
        ProcessSort::Cpu => tr("CPU total", "Total CPU"),
        ProcessSort::Memory => tr("Memoria", "Memory"),
        ProcessSort::Pid => "PID",
        ProcessSort::Name => tr("Programa", "App"),
        ProcessSort::Arguments => tr("Comando", "Command"),
        ProcessSort::Threads => tr("Hilos", "Threads"),
        ProcessSort::Owner => tr("Usuario", "User"),
    }
}

fn thread_count(pid: u32) -> usize {
    // Field 20 follows the parenthesized executable name, which may contain spaces or ")".
    std::fs::read(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            let end = stat.iter().rposition(|&b| b == b')')?;
            std::str::from_utf8(&stat[end + 1..])
                .ok()?
                .split_ascii_whitespace()
                .nth(17)?
                .parse()
                .ok()
        })
        .unwrap_or(1)
}
fn process_program(process: &sysinfo::Process) -> String {
    let name = process.name().to_string_lossy().trim().to_owned();
    if !name.is_empty() {
        return name;
    }
    process
        .exe()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| tr("proceso desconocido", "unknown process").into())
}

fn compact_bytes(bytes: u64) -> String {
    let mut value = bytes as f64;
    let units = ["B", "K", "M", "G", "T"];
    let mut unit = 0;
    while value >= 1024. && unit < units.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0}{}", units[unit])
    } else {
        format!("{value:.2}{}", units[unit])
    }
}

fn format_duration(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds / 3_600) % 24;
    let minutes = (seconds / 60) % 60;
    if days > 0 {
        format!("{days}d {hours:02}h {minutes:02}m")
    } else {
        format!("{hours:02}h {minutes:02}m")
    }
}

fn process_detail_chip(ui: &mut egui::Ui, width: f32, label: &str, value: String, color: Color32) {
    let size = Vec2::new(width.max(72.), 68.);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let fill = if response.hovered() {
        with_alpha(tertiary(), 44)
    } else {
        with_alpha(secondary(), 28)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 16., fill);
    painter.rect_stroke(
        rect,
        16.,
        Stroke::new(1., with_alpha(secondary(), 48)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.center().y - 10.),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.),
        muted(),
    );
    painter.text(
        Pos2::new(rect.center().x, rect.center().y + 12.),
        egui::Align2::CENTER_CENTER,
        value,
        egui::FontId::proportional(17.),
        color,
    );
}

fn detail_section(ui: &mut egui::Ui, title: &str, value: &str) {
    ui.add_space(6.);
    ui.label(egui::RichText::new(title).color(muted()).size(12.));
    ui.label(
        egui::RichText::new(value)
            .monospace()
            .color(secondary())
            .size(12.),
    );
}
fn reveal(ui: &egui::Ui, delay: f32, duration: f32) -> f32 {
    let age = age(ui);
    1. - (1. - ((age - delay) / duration).clamp(0., 1.)).powi(3)
}

fn area(p: &egui::Painter, points: &[Pos2], base: f32, color: Color32) {
    let mut mesh = egui::Mesh::default();
    for (i, pt) in points.iter().enumerate() {
        mesh.colored_vertex(*pt, with_alpha(color, 82));
        mesh.colored_vertex(Pos2::new(pt.x, base), with_alpha(color, 3));
        let k = i as u32 * 2;
        if k > 0 {
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k, k - 1, k + 1);
        }
    }
    if let Some(last) = points.last() {
        p.add(mesh);
        p.add(egui::Shape::line(points.to_vec(), Stroke::new(2., color)));
        p.circle_filled(*last, 6., with_alpha(color, 48));
        p.circle_filled(*last, 3., color);
    }
}

struct Summary {
    title: &'static str,
    icon: Icon,
    color: Color32,
    value: String,
    caption: String,
    samples: Vec<f32>,
    level: f32,
    page: Option<Page>,
}

impl App {
    fn overview_cards(&mut self, ui: &mut egui::Ui) {
        let (battery, charging) = self.battery;
        let ram = (self.sample.ram_used / self.sample.ram_total.max(0.001)) as f32;
        let cpu = self.sample.cpu;
        let cards = [
            Summary {
                title: "CPU",
                icon: Icon::Cpu,
                color: teal(),
                value: format!("{cpu:.1}%"),
                caption: trf!("Media  {:.1}%", "Avg  {:.1}%", average(&self.cpu_history)),
                samples: self.cpu_history.iter().copied().collect(),
                level: cpu / 100.,
                page: Some(Page::Cpu),
            },
            Summary {
                title: tr("Memoria", "Memory"),
                icon: Icon::Memory,
                color: blue(),
                value: format!("{:.1} GB", self.sample.ram_used),
                caption: trf!(
                    "{:.0}% de {:.1} GB",
                    "{:.0}% of {:.1} GB",
                    100. * ram,
                    self.sample.ram_total
                ),
                samples: self.memory_history.iter().map(|v| v.0).collect(),
                level: ram,
                page: Some(Page::Memory),
            },
            Summary {
                title: tr("Descarga", "Download"),
                icon: Icon::Network,
                color: purple(),
                value: speed(self.sample.down),
                caption: trf!("Subida  {}", "Upload  {}", speed(self.sample.up)),
                samples: self.download_history.iter().copied().collect(),
                level: 0.,
                page: Some(Page::Network),
            },
            if let Some(b) = battery {
                Summary {
                    title: tr("Batería", "Battery"),
                    icon: Icon::Battery,
                    color: amber(),
                    value: format!("{b}%"),
                    caption: if charging {
                        tr("Cargando", "Charging")
                    } else if b == 100 {
                        tr("Completa", "Full")
                    } else {
                        tr("En uso", "In use")
                    }
                    .into(),
                    samples: vec![],
                    level: b as f32 / 100.,
                    page: None,
                }
            } else {
                Summary {
                    title: tr("Procesos", "Processes"),
                    icon: Icon::Processes,
                    color: amber(),
                    value: self.process_rows.len().to_string(),
                    caption: tr("Ver actividad", "View activity").into(),
                    samples: vec![],
                    level: 0.,
                    page: Some(Page::Processes),
                }
            },
        ];
        self.summary_cards(ui, cards);
    }
    fn summary_cards(&mut self, ui: &mut egui::Ui, cards: [Summary; 4]) {
        let count = if ui.available_width() < 740. { 2 } else { 4 };
        for (row, chunk) in cards.chunks(count).enumerate() {
            if row > 0 {
                ui.add_space(8.);
            }
            ui.columns(count, |cols| {
                for (col, (ui, c)) in cols.iter_mut().zip(chunk).enumerate() {
                    let i = row * count + col;
                    let t = reveal(ui, i as f32 * 0.055, 0.36);
                    let (r, resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 120.),
                        if c.page.is_some() {
                            egui::Sense::click()
                        } else {
                            egui::Sense::hover()
                        },
                    );
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let hover = ui.ctx().animate_bool_with_time(
                        resp.id,
                        c.page.is_some() && resp.hovered(),
                        0.16,
                    );
                    let r = r.translate(Vec2::new(
                        0.,
                        (1. - spring((age(ui) - i as f32 * 0.055) / 0.5)) * 32. - hover * 4.,
                    ));
                    ui.multiply_opacity(t);
                    paint_glass_surface(ui, r, 20.);
                    let p = ui.painter_at(r);
                    p.rect_filled(r, 20., with_alpha(c.color, (10. + hover * 15.) as u8));
                    let pos = |x, y| r.min + Vec2::new(x, y);
                    let badge = Rect::from_min_size(pos(14., 12.), Vec2::splat(28.));
                    p.rect_filled(badge, 9., with_alpha(c.color, 35));
                    paint_icon(ui, c.icon, c.color, badge.shrink(6.));
                    let label = |x, y, text: &str, size, color| {
                        p.text(
                            pos(x, y),
                            egui::Align2::LEFT_CENTER,
                            text,
                            egui::FontId::proportional(size),
                            color,
                        )
                    };
                    label(51., 26., c.title, 14., secondary());
                    label(
                        15.,
                        61.,
                        &c.value,
                        if r.width() < 175. {
                            18.
                        } else if r.width() < 270. {
                            21.
                        } else if r.width() > 335. {
                            32.
                        } else {
                            26.
                        },
                        secondary(),
                    );
                    label(15., 89., &c.caption, 12., c.color);
                    let w = r.width() - 32.;
                    if c.samples.len() > 1 && r.width() > 270. {
                        let max = c.samples.iter().copied().fold(0.01, f32::max);
                        let points: Vec<_> = c
                            .samples
                            .iter()
                            .enumerate()
                            .map(|(j, v)| {
                                pos(
                                    r.width()
                                        - 19.
                                        - (w * 0.36)
                                            * (1. - j as f32 / (c.samples.len() - 1).max(1) as f32),
                                    88. - 44. * t * v / max,
                                )
                            })
                            .collect();
                        area(&p, &points, r.top() + 94., c.color);
                    }
                    if c.level >= 0. && !matches!(c.icon, Icon::Network | Icon::Processes) {
                        let progress = c.level;
                        p.rect_filled(
                            Rect::from_min_size(pos(16., 105.), Vec2::new(w, 4.)),
                            2.,
                            with_alpha(c.color, 32),
                        );
                        p.rect_filled(
                            Rect::from_min_size(pos(16., 105.), Vec2::new(w * progress * t, 4.)),
                            2.,
                            c.color,
                        );
                    }
                    if let Some(page) = c.page {
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.page = page;
                        }
                    }
                }
            });
        }
    }
}

fn icon(ui: &mut egui::Ui, kind: Icon, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui, kind, color, rect);
}

fn paint_icon(ui: &egui::Ui, kind: Icon, color: Color32, rect: Rect) {
    let p = ui.painter();
    let size = rect.width();
    let stroke = Stroke::new((size / 11.).max(1.25), color);
    let c = rect.center();
    let l = rect.left() + size * 0.16;
    let r = rect.right() - size * 0.16;
    let t = rect.top() + size * 0.16;
    let b = rect.bottom() - size * 0.16;
    match kind {
        Icon::Clock => {
            p.circle_stroke(c, size * 0.36, stroke);
            p.line_segment([c, Pos2::new(c.x, t + size * 0.09)], stroke);
            p.line_segment([c, c + Vec2::new(size * 0.17, size * 0.08)], stroke);
        }
        Icon::Sound => {
            let v = |x, y| c + Vec2::new(x, y) * size;
            p.add(egui::Shape::convex_polygon(
                vec![
                    v(-0.38, -0.13),
                    v(-0.22, -0.13),
                    v(-0.03, -0.32),
                    v(-0.03, 0.32),
                    v(-0.22, 0.13),
                    v(-0.38, 0.13),
                ],
                color,
                Stroke::NONE,
            ));
            for radius in [0.21, 0.38] {
                p.add(egui::Shape::line(
                    (-6..=6)
                        .map(|i| c + Vec2::angled(i as f32 * 0.14) * size * radius)
                        .collect(),
                    stroke,
                ));
            }
        }
        Icon::Pause => {
            for x in [-0.17, 0.17] {
                p.rect_filled(
                    Rect::from_center_size(
                        c + Vec2::new(size * x, 0.),
                        Vec2::new(size * 0.18, size * 0.65),
                    ),
                    2.,
                    color,
                );
            }
        }
        Icon::Motion => {
            for i in -1..=1 {
                let v = c + Vec2::new(0., i as f32 * size * 0.23);
                p.line_segment(
                    [
                        v - Vec2::new(size * 0.36, 0.),
                        v + Vec2::new(size * if i == 0 { 0.12 } else { 0.35 }, 0.),
                    ],
                    stroke,
                );
            }
        }
        Icon::Lock => {
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(l, c.y - size * 0.08), Pos2::new(r, b)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.add(egui::Shape::line(
                (0..=12)
                    .map(|i| {
                        c + Vec2::new(0., -size * 0.08)
                            + Vec2::angled(-i as f32 * std::f32::consts::PI / 12.) * size * 0.21
                    })
                    .collect(),
                stroke,
            ));
        }
        Icon::Shield => {
            let v = |x, y| c + Vec2::new(x, y) * size;
            p.add(egui::Shape::closed_line(
                vec![
                    v(0., -0.38),
                    v(0.32, -0.25),
                    v(0.28, 0.16),
                    v(0., 0.38),
                    v(-0.28, 0.16),
                    v(-0.32, -0.25),
                ],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![v(-0.15, 0.), v(-0.04, 0.11), v(0.15, -0.1)],
                stroke,
            ));
        }
        Icon::Dashboard => {
            for (x, y) in [
                (l, t),
                (c.x + size * 0.06, t),
                (l, c.y + size * 0.06),
                (c.x + size * 0.06, c.y + size * 0.06),
            ] {
                p.rect_stroke(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::splat(size * 0.28)),
                    2.,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        Icon::SidebarCollapse => {
            let left = l + size * 0.08;
            let right = r - size * 0.08;
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(left, t), Pos2::new(right, b)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            let divider = left + size * 0.32;
            p.line_segment([Pos2::new(divider, t), Pos2::new(divider, b)], stroke);
            let (tip, direction) = (left + size * 0.19, 1.);
            p.line_segment(
                [
                    Pos2::new(tip - direction * size * 0.06, c.y - size * 0.12),
                    Pos2::new(tip, c.y),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(tip, c.y),
                    Pos2::new(tip - direction * size * 0.06, c.y + size * 0.12),
                ],
                stroke,
            );
        }
        Icon::Cpu => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(size * 0.58)),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(size * 0.23)),
                1.,
                stroke,
                egui::StrokeKind::Inside,
            );
            for x in [c.x - size * 0.2, c.x + size * 0.2] {
                p.line_segment([Pos2::new(x, t), Pos2::new(x, t - size * 0.10)], stroke);
                p.line_segment([Pos2::new(x, b), Pos2::new(x, b + size * 0.10)], stroke);
            }
        }
        Icon::Memory => {
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(l, t + size * 0.20), Pos2::new(r, b - size * 0.05)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment([Pos2::new(l, c.y), Pos2::new(r, c.y)], stroke);
            for x in [l + size * 0.18, c.x, r - size * 0.18] {
                p.line_segment(
                    [Pos2::new(x, b - size * 0.05), Pos2::new(x, b + size * 0.10)],
                    stroke,
                );
            }
        }
        Icon::Network => {
            p.circle_stroke(c, size * 0.34, stroke);
            p.line_segment([Pos2::new(l, c.y), Pos2::new(r, c.y)], stroke);
            p.line_segment([Pos2::new(c.x, t), Pos2::new(c.x, b)], stroke);
        }
        Icon::Processes => {
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [t + size * 0.25, c.y, b - size * 0.25] {
                p.line_segment(
                    [Pos2::new(l + size * 0.22, y), Pos2::new(r - size * 0.14, y)],
                    stroke,
                );
            }
        }
        Icon::Battery => {
            p.rect_stroke(
                Rect::from_min_max(
                    Pos2::new(l, t + size * 0.24),
                    Pos2::new(r - size * 0.13, b - size * 0.24),
                ),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    Pos2::new(r - size * 0.13, c.y - size * 0.10),
                    Pos2::new(r, c.y - size * 0.10),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(r - size * 0.13, c.y + size * 0.10),
                    Pos2::new(r, c.y + size * 0.10),
                ],
                stroke,
            );
        }
        Icon::Download | Icon::Upload => {
            let up = matches!(kind, Icon::Upload);
            let (from, to) = if up {
                (b - size * 0.18, t + size * 0.18)
            } else {
                (t + size * 0.18, b - size * 0.18)
            };
            p.line_segment([Pos2::new(c.x, from), Pos2::new(c.x, to)], stroke);
            let d = if up { 1. } else { -1. };
            p.line_segment(
                [
                    Pos2::new(c.x, to),
                    Pos2::new(c.x - size * 0.16, to + d * size * 0.16),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, to),
                    Pos2::new(c.x + size * 0.16, to + d * size * 0.16),
                ],
                stroke,
            );
        }
        Icon::Chart => {
            p.line_segment([Pos2::new(l, b), Pos2::new(l, t)], stroke);
            p.line_segment([Pos2::new(l, b), Pos2::new(r, b)], stroke);
            p.line_segment(
                [
                    Pos2::new(l + size * 0.14, b - size * 0.18),
                    Pos2::new(c.x, c.y + size * 0.04),
                ],
                stroke,
            );
            p.line_segment(
                [
                    Pos2::new(c.x, c.y + size * 0.04),
                    Pos2::new(r - size * 0.10, t + size * 0.14),
                ],
                stroke,
            );
        }
        Icon::Gpu => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(size * 0.70, size * 0.46)),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.circle_stroke(c, size * 0.13, stroke);
            for y in [c.y - size * 0.14, c.y + size * 0.14] {
                p.line_segment([Pos2::new(l, y), Pos2::new(l - size * 0.10, y)], stroke);
            }
        }
        Icon::Temperature => {
            p.line_segment([Pos2::new(c.x, t), Pos2::new(c.x, b - size * 0.20)], stroke);
            p.circle_stroke(Pos2::new(c.x, b - size * 0.10), size * 0.16, stroke);
            p.line_segment(
                [
                    Pos2::new(c.x - size * 0.12, t),
                    Pos2::new(c.x + size * 0.12, t),
                ],
                stroke,
            );
        }
        Icon::Disk => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(size * 0.72, size * 0.58)),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    Pos2::new(l + size * 0.12, c.y),
                    Pos2::new(r - size * 0.12, c.y),
                ],
                stroke,
            );
            p.circle_filled(
                Pos2::new(r - size * 0.16, b - size * 0.16),
                size * 0.05,
                color,
            );
        }
    }
}

fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = value as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}
fn average(values: &VecDeque<f32>) -> f32 {
    if values.is_empty() {
        0.
    } else {
        values.iter().sum::<f32>() / values.len() as f32
    }
}
fn chart_scaled(ui: &mut egui::Ui, data: &VecDeque<f32>, color: Color32) {
    let values: Vec<_> = data.iter().copied().collect();
    let max = values.iter().copied().fold(1., f32::max) * 1.08;
    draw_chart(
        ui,
        &[(tr("Tráfico", "Traffic"), &values, color)],
        max,
        1,
        ChartUnits::Bytes,
    );
}
fn interface_addresses() -> Vec<String> {
    std::process::Command::new("ip")
        .args(["-o", "-4", "addr", "show", "scope", "global"])
        .output()
        .ok()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|line| {
                    let parts: Vec<_> = line.split_whitespace().collect();
                    let inet = parts.iter().position(|p| *p == "inet")?;
                    let iface = *parts.get(1)?;
                    let kind = if iface.starts_with("tailscale")
                        || iface.starts_with("tun")
                        || iface.starts_with("wg")
                        || iface.starts_with("vpn")
                    {
                        "VPN"
                    } else {
                        "Local"
                    };
                    Some(format!("{kind} · {iface} · {}", parts.get(inet + 1)?))
                })
                .collect()
        })
        .unwrap_or_default()
}
fn meminfo_value(key: &str) -> Option<u64> {
    std::fs::read_to_string("/proc/meminfo")
        .ok()?
        .lines()
        .find_map(|line| {
            let (label, value) = line.split_once(':')?;
            if label != key {
                return None;
            }
            value
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
                .map(|kb| kb * 1024)
        })
}
fn ping_stats() -> (Option<f32>, Option<f32>) {
    let output = std::process::Command::new("ping")
        .args(["-n", "-c", "2", "-W", "1", "1.1.1.1"])
        .output();
    let text = output
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    let stats = text.lines().find(|line| line.contains("min/avg/max"));
    let Some(stats) = stats else {
        return (None, None);
    };
    let values = stats
        .split('=')
        .nth(1)
        .unwrap_or("")
        .trim()
        .split_whitespace()
        .next()
        .unwrap_or("");
    let nums: Vec<f32> = values
        .split('/')
        .filter_map(|value| value.parse().ok())
        .collect();
    (nums.get(1).copied(), nums.get(3).copied())
}

#[derive(Clone, Copy)]
enum ChartUnits {
    Percent,
    Bytes,
    Memory { floor: f32 },
    Frequency,
}

fn chart(ui: &mut egui::Ui, data: &VecDeque<f32>, label: &str, color: Color32) {
    let values: Vec<_> = data.iter().copied().collect();

    draw_chart(ui, &[(label, &values, color)], 100., 1, ChartUnits::Percent);
}

fn history_chart(ui: &mut egui::Ui, data: &[(f32, f32)]) {
    let cpu: Vec<_> = data.iter().map(|sample| sample.0).collect();
    let ram: Vec<_> = data.iter().map(|sample| sample.1).collect();
    draw_chart(
        ui,
        &[("CPU", &cpu, teal()), ("RAM", &ram, blue())],
        100.,
        60,
        ChartUnits::Percent,
    );
}

fn process_history_chart(ui: &mut egui::Ui, data: &VecDeque<(f32, f32)>, height: f32) {
    let cpu: Vec<_> = data.iter().map(|sample| sample.0).collect();
    let ram: Vec<_> = data.iter().map(|sample| sample.1).collect();
    draw_chart_with_height(
        ui,
        &[("CPU", &cpu, teal()), ("RAM", &ram, blue())],
        100.,
        1,
        ChartUnits::Percent,
        height,
    );
}

fn memory_tick(v: f32) -> String {
    if v < 1. {
        format!("{:.1} MB", v * 1024.)
    } else {
        format!("{v:.2} GB")
    }
}
fn chart_height(ui: &egui::Ui) -> f32 {
    (ui.ctx().content_rect().height() - 772.).clamp(180., 340.)
}
fn draw_chart(
    ui: &mut egui::Ui,
    series: &[(&str, &[f32], Color32)],
    y_max: f32,
    sample_interval_seconds: u64,
    units: ChartUnits,
) {
    let height = chart_height(ui);
    draw_chart_with_height(ui, series, y_max, sample_interval_seconds, units, height);
}

fn draw_chart_with_height(
    ui: &mut egui::Ui,
    series: &[(&str, &[f32], Color32)],
    y_max: f32,
    sample_interval_seconds: u64,
    units: ChartUnits,
    height: f32,
) {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::hover(),
    );
    if ui.is_sizing_pass() || !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 12., with_alpha(primary(), 108));

    let gutter = if matches!(units, ChartUnits::Bytes) {
        82.
    } else {
        59.
    };
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + gutter, rect.top() + 24.),
        Pos2::new(rect.right() - 18., rect.bottom() - 31.),
    );
    for tick in 0..=4 {
        let ratio = tick as f32 / 4.;
        let y = plot.bottom() - plot.height() * ratio;
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(
                if tick == 0 { 1.2 } else { 0.8 },
                with_alpha(secondary(), if tick == 0 { 62 } else { 34 }),
            ),
        );
        let label = match units {
            ChartUnits::Percent => format!("{:.0}%", y_max * ratio),
            ChartUnits::Bytes => speed((y_max * ratio).max(0.) as u64),
            ChartUnits::Memory { floor } => memory_tick(floor + (y_max - floor) * ratio),
            ChartUnits::Frequency => format!("{:.0} MHz", y_max * ratio),
        };
        painter.text(
            Pos2::new(plot.left() - 8., y),
            egui::Align2::RIGHT_CENTER,
            label,
            egui::FontId::proportional(10.),
            muted(),
        );
    }
    for tick in 0..=4 {
        let ratio = tick as f32 / 4.;
        let x = plot.left() + plot.width() * ratio;
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(0.7, with_alpha(secondary(), 22)),
        );
    }

    let floor = if let ChartUnits::Memory { floor } = units {
        floor
    } else {
        0.
    };
    let sample_count = series
        .iter()
        .map(|(_, values, _)| values.len())
        .max()
        .unwrap_or(0);
    let mut plotted = Vec::new();
    let rise = reveal(ui, 0.12, 0.62);
    for (name, values, color) in series {
        if values.is_empty() {
            continue;
        }
        let points: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let t = if values.len() == 1 {
                    1.
                } else {
                    settings::time_fraction(i, values.len(), sample_interval_seconds)
                };
                Pos2::new(
                    plot.left() + plot.width() * t,
                    plot.bottom()
                        - plot.height()
                            * ((v - floor) / (y_max - floor).max(f32::EPSILON)).clamp(0., 1.)
                            * rise,
                )
            })
            .collect();
        area(&painter, &points, plot.bottom(), *color);
        plotted.push((*name, *values, *color, points));
    }

    let total_seconds = settings::span(sample_count, sample_interval_seconds);
    for (ratio, elapsed) in [(0., total_seconds), (0.5, total_seconds / 2), (1., 0)] {
        if elapsed == 0 && ratio < 1. {
            continue;
        }
        let x = plot.left() + plot.width() * ratio;
        let label = if elapsed == 0 {
            if settings::paused() {
                tr("Pausa", "Paused")
            } else {
                tr("Ahora", "Now")
            }
            .to_owned()
        } else if elapsed >= 60 {
            format!("−{} min", elapsed / 60)
        } else {
            format!("−{} s", elapsed)
        };
        painter.text(
            Pos2::new(x, plot.bottom() + 16.),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(10.),
            muted(),
        );
    }
    if plotted.len() > 1 {
        let legend_y = rect.top() + 3.;
        let mut legend_x = plot.left();
        for (name, _, color, _) in &plotted {
            painter.circle_filled(Pos2::new(legend_x + 4., legend_y + 7.), 3.5, *color);
            painter.text(
                Pos2::new(legend_x + 12., legend_y + 7.),
                egui::Align2::LEFT_CENTER,
                *name,
                egui::FontId::proportional(10.),
                muted(),
            );
            legend_x += 58.;
        }
    }

    if let Some(pointer) = response
        .hover_pos()
        .filter(|pointer| plot.contains(*pointer))
    {
        let x_ratio = ((pointer.x - plot.left()) / plot.width()).clamp(0., 1.);
        let x = plot.left() + plot.width() * x_ratio;
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1., Color32::from_white_alpha(145)),
        );
        let mut selected = Vec::new();
        for (name, values, color, points) in &plotted {
            if values.is_empty() {
                continue;
            }
            let right = points.partition_point(|p| p.x < x);
            let index = if right == points.len()
                || (right > 0 && x - points[right - 1].x < points[right].x - x)
            {
                right - 1
            } else {
                right
            };
            if let (Some(value), Some(point)) = (values.get(index), points.get(index)) {
                painter.circle_filled(*point, 5., *color);
                painter.circle_stroke(*point, 7., Stroke::new(1., secondary()));
                selected.push((*name, *value, *color));
            }
        }
        let elapsed = total_seconds.saturating_sub((x_ratio * total_seconds as f32).round() as u64);
        response.on_hover_ui_at_pointer(|ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(
                    egui::RichText::new(if elapsed == 0 {
                        if settings::paused() {
                            tr("Pausa", "Paused")
                        } else {
                            tr("Ahora", "Now")
                        }
                        .to_owned()
                    } else if elapsed >= 60 {
                        trf!("Hace {} min", "{} min ago", elapsed / 60)
                    } else {
                        trf!("Hace {elapsed} s", "{elapsed} s ago")
                    })
                    .strong(),
                );
                for (name, value, color) in selected {
                    let label = match units {
                        ChartUnits::Percent => format!("{value:.2}%"),
                        ChartUnits::Bytes => speed(value.max(0.) as u64),
                        ChartUnits::Memory { .. } => memory_tick(value),
                        ChartUnits::Frequency => format!("{value:.0} MHz"),
                    };
                    ui.colored_label(color, format!("{name}: {label}"));
                }
            });
        });
    }
}
fn speed(n: u64) -> String {
    if settings::current().bits {
        let bits = n as f64 * 8.;
        return if bits >= 1e6 {
            format!("{:.1} Mb/s", bits / 1e6)
        } else if bits >= 1e3 {
            format!("{:.1} kb/s", bits / 1e3)
        } else {
            format!("{bits:.0} b/s")
        };
    }
    let (v, u) = if n >= 1_048_576 {
        (n as f64 / 1_048_576., "MB/s")
    } else if n >= 1024 {
        (n as f64 / 1024., "KB/s")
    } else {
        (n as f64, "B/s")
    };
    format!("{v:.1} {u}")
}
fn rolling_time(
    ui: &egui::Ui,
    rect: Rect,
    previous: chrono::NaiveTime,
    current: chrono::NaiveTime,
    phase: f32,
) {
    let twelve = settings::current().twelve;
    let fmt = if twelve { "%I:%M:%S" } else { "%H:%M:%S" };
    if twelve {
        ui.painter().text(
            rect.right_center(),
            egui::Align2::RIGHT_CENTER,
            current.format("%p"),
            egui::FontId::proportional(12.),
            tertiary(),
        );
    }
    let rect = if twelve {
        rect.shrink2(Vec2::new(12., 0.))
            .translate(Vec2::new(-12., 0.))
    } else {
        rect
    };
    let old = previous.format(fmt).to_string();
    let new = current.format(fmt).to_string();
    if !ui.is_rect_visible(rect) {
        return;
    }
    let t = if settings::current().reduce
        || settings::paused()
        || !ui.input(|i| i.focused)
        || ui.ctx().memory(|m| m.top_modal_layer().is_some())
    {
        1.
    } else {
        (phase / 0.24).min(1.)
    };
    let drop = 1. - (1. - t).powi(3);
    if t < 1. {
        ui.ctx().request_repaint_after(Duration::from_millis(32));
    } else {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f32((1. - phase).max(0.001)));
    }
    let p = ui.painter_at(rect);
    for (i, (a, b)) in old.chars().zip(new.chars()).enumerate() {
        let x = rect.left() + (i as f32 + 0.5) * rect.width() / 8.;
        let draw = |digit: char, offset: f32| {
            p.text(
                Pos2::new(x, rect.center().y + offset * rect.height()),
                egui::Align2::CENTER_CENTER,
                digit,
                egui::FontId::monospace(if twelve { 25. } else { 30. }),
                secondary(),
            )
        };
        if a != b && t < 1. {
            draw(a, drop);
            draw(b, drop - 1.);
        } else {
            draw(b, 0.);
        }
    }
}

fn clock_widget(ui: &mut egui::Ui) {
    let now = chrono::Local::now();
    if ui.available_width() < 320. {
        if ui.available_width() >= 158. {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(156., 42.), egui::Sense::hover());
            rolling_time(
                ui,
                rect,
                (now - chrono::TimeDelta::seconds(1)).time(),
                now.time(),
                now.nanosecond() as f32 / 1e9,
            );
        }
        return;
    }
    let month = [
        tr("ENERO", "JANUARY"),
        tr("FEBRERO", "FEBRUARY"),
        tr("MARZO", "MARCH"),
        tr("ABRIL", "APRIL"),
        tr("MAYO", "MAY"),
        tr("JUNIO", "JUNE"),
        tr("JULIO", "JULY"),
        tr("AGOSTO", "AUGUST"),
        tr("SEPTIEMBRE", "SEPTEMBER"),
        tr("OCTUBRE", "OCTOBER"),
        tr("NOVIEMBRE", "NOVEMBER"),
        tr("DICIEMBRE", "DECEMBER"),
    ][now.month0() as usize];
    let weekday = match now.weekday() {
        chrono::Weekday::Mon => tr("Lunes", "Monday"),
        chrono::Weekday::Tue => tr("Martes", "Tuesday"),
        chrono::Weekday::Wed => tr("Miércoles", "Wednesday"),
        chrono::Weekday::Thu => tr("Jueves", "Thursday"),
        chrono::Weekday::Fri => tr("Viernes", "Friday"),
        chrono::Weekday::Sat => tr("Sábado", "Saturday"),
        chrono::Weekday::Sun => tr("Domingo", "Sunday"),
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(316., 66.), egui::Sense::hover());
    paint_glass_surface(ui, rect, 18.);
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(14.))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    content.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let (clock, _) = ui.allocate_exact_size(Vec2::new(153., 38.), egui::Sense::hover());
        let previous = now - chrono::TimeDelta::seconds(1);
        let phase = now.nanosecond() as f32 / 1e9;
        rolling_time(ui, clock, previous.time(), now.time(), phase);
        ui.add_space(8.);
        ui.separator();
        ui.add_space(12.);
        ui.allocate_ui_with_layout(
            Vec2::new(101., 38.),
            egui::Layout::top_down(egui::Align::Min).with_main_align(egui::Align::Center),
            |ui| {
                ui.add_space(2.);
                ui.label(
                    egui::RichText::new(format!("{} {month}", now.format("%d")))
                        .size(12.)
                        .strong()
                        .color(secondary()),
                );
                ui.label(egui::RichText::new(weekday).size(14.).color(muted()));
            },
        );
    });
}
fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("sys-dashboard")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../assets/hicolor/256x256/apps/sys-dashboard.png"
                ))
                .expect("icono PNG"),
            )
            .with_transparent(true)
            .with_inner_size([1100., 820.])
            .with_min_inner_size([760., 600.]),
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.power_preference =
            wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
    }
    let use_gl = std::env::var_os("SYSDASH_OPENGL").is_some();
    if use_gl {
        options.renderer = eframe::Renderer::Glow;
    }
    let result = eframe::run_native(
        "Sys Dashboard",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    );
    // winit only allows one event loop per process. Retry once with a fresh one.
    if !use_gl && matches!(result, Err(eframe::Error::Wgpu(_))) {
        use std::os::unix::process::CommandExt;
        if let Ok(path) = std::env::current_exe() {
            let error = std::process::Command::new(path)
                .args(std::env::args_os().skip(1))
                .env("SYSDASH_OPENGL", "1")
                .exec();
            eprintln!("OpenGL fallback failed: {error}");
        }
    }
    result
}

fn battery_info() -> (Option<u8>, bool) {
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return (None, false);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = std::fs::read_to_string(path.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }
        let capacity = std::fs::read_to_string(path.join("capacity"))
            .ok()
            .and_then(|v| v.trim().parse().ok());
        let status = std::fs::read_to_string(path.join("status")).unwrap_or_default();
        return (capacity, status.trim() == "Charging");
    }
    (None, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_rolls_changed_digits_at_midnight() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(10., 40.), Vec2::new(153., 38.));
        let prev = chrono::NaiveTime::from_hms_opt(23, 59, 59).unwrap();
        let next = chrono::NaiveTime::from_hms_opt(0, 0, 0).unwrap();
        for (phase, count) in [(0.07, 14), (0.5, 8)] {
            let output = ctx.run_ui(Default::default(), |ui| {
                rolling_time(ui, rect, prev, next, phase)
            });
            let digits: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        Some(t)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(digits.len(), count);
            if phase < 0.24 {
                assert!(digits[1].pos.y < digits[0].pos.y);
            }
        }
    }

    #[test]
    fn process_heat_has_distinct_endpoints_and_midpoint() {
        assert_eq!(heat(-1.), heat(0.));
        assert_eq!(heat(2.), heat(1.));
        assert_eq!(heat(0.5), amber());
        assert!(heat(0.).g() > heat(0.).r());
        assert!(heat(1.).r() > heat(1.).g());
    }

    #[test]
    fn refresh_tracks_process_identity_and_privacy() {
        let mut app = App::new(&egui::Context::default());
        let pid = std::process::id();
        app.prefs.private = true;
        app.refresh();
        let me = app.process_rows.iter().find(|r| r.pid == pid).unwrap();
        assert!(me.command.is_empty());
        assert!(me.threads.get().is_none());
        assert!(me.threads() > 1);
        let key = me.identity();
        let stale = (pid, key.1.saturating_sub(1));
        app.process_history
            .insert(stale, VecDeque::from([(42., 1.)]));
        app.prefs.private = false;
        app.refresh();
        let me = app.process_rows.iter().find(|r| r.pid == pid).unwrap();
        assert!(!me.command.is_empty());
        assert!(!app.process_history.contains_key(&stale));
        assert_eq!(app.process_history[&key].len(), 2);
    }
    #[test]
    fn empty_process_list_has_safe_scales() {
        let scale = ProcessScale::new(&[], 0);
        assert!(scale.cpu > 0. && scale.memory > 0 && scale.total > 0);
    }

    #[test]
    fn chart_handles_startup_and_full_history() {
        let ctx = egui::Context::default();
        for n in [0, 1, 60, 120] {
            let samples = vec![42.; n];
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(315.);
                draw_chart_with_height(
                    ui,
                    &[("CPU", &samples, teal()), ("RAM", &samples, blue())],
                    100.,
                    1,
                    ChartUnits::Percent,
                    180.,
                );
            });
            assert!(!out.shapes.is_empty());
            for primitive in ctx.tessellate(out.shapes, out.pixels_per_point) {
                if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                    assert!(mesh.is_valid());
                    assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                }
            }
        }
    }

    #[test]
    fn accents_respond_to_scheme_brightness() {
        let initial = palette();
        for bg in [Color32::BLACK, Color32::WHITE] {
            install_palette(Palette {
                primary: bg,
                ..initial
            });
            let colors = [teal(), blue(), purple(), amber()];
            assert_eq!(colors.into_iter().collect::<HashSet<_>>().len(), 4);
            for c in colors {
                assert_eq!(c.g() > 128, bg == Color32::BLACK);
            }
        }
        install_palette(initial);
    }
}

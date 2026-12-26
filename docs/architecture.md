# Architecture

This document describes the current implementation of **SysDash** (`sys-dashboard` `1.9.2`) in `src/` so maintainers can reason about data flow, invariants, UI behavior, persistence, and safe extensions.

## System Overview

`sys-dashboard` is a single-binary native Linux desktop application built on `eframe`/`egui` `0.37`, `wgpu` `30` (Vulkan only, with OpenGL/`glow` fallback), `sysinfo` `0.40`, `rusqlite` `0.38` (bundled SQLite), `chrono` `0.4` (`clock` feature only), `dirs` `6`, and `resvg` `0.51` (SVG application icons).

```mermaid
flowchart LR
    Main["src/main.rs (Viewport & GPU)"] --> Shell["shell.rs (Frame loop & routing)"]
    Shell --> Sampling["sampling.rs (Tick & history buffers)"]
    Sampling --> Sensors["sensors.rs, hardware/ (/proc & /sys)"]
    Shell --> Tray["tray.rs (D-Bus thread)"]
    Shell --> Probe["network_probe.rs (Background thread)"]
    Pages --> Apps["apps.rs (Scan worker)"]
    Sampling --> Probe
    Recorder["recorder.rs (Minute thread)"] --> DB["database.rs (SQLite)"]
    Recorder --> Sampling
    Shell --> Pages["dashboard.rs, views/, processes.rs"]
    Shell --> Overlays["drawer.rs, settings.rs"]
    Shell --> Visuals["liquid.rs, theme.rs, palette.rs, feedback.rs"]
    Settings["settings/preferences.rs & timeline.rs"] -. "thread_local!" .-> Pages
    Visuals -. "thread_local! ACTIVE_PALETTE" .-> Pages
```

### Module Map

| File | Responsibility |
| --- | --- |
| `src/main.rs` | `eframe::NativeOptions`, viewport sizing/transparency, `LowPower` `wgpu` preference, rejection of software Vulkan, small GPU memory blocks, one-shot `exec` fallback to `SYSDASH_OPENGL=1` |
| `src/app.rs` | `tr` / `trf!` localization helpers, `Page`, `ProcessSort`, `ProcessRow`, `Sample`, `App` struct, font/sysinfo/DB initialization |
| `src/app/shell.rs` | `eframe::App` impl (`raw_input_hook`, `clear_color`, `ui`), palette mtime polling, pause/focus handling, sampling schedule, page-scoped refreshes, sidebar & central panel layout |
| `src/app/sampling.rs` | `App::refresh()` plus the page-scoped `refresh_cpu_sensors()` and `refresh_gpus()`, history ring-buffer caps, PID-reuse-safe process history pruning, collection of the minutes saved by the recorder |
| `src/app/sensors.rs` | `/proc/<pid>/stat` thread count and process display name fallback |
| `src/app/hardware.rs`, `src/app/hardware/` | Sysfs readers with an injectable root: `battery`, `cpu` (hwmon per core, RAPL and its polkit unlock), `gpu` (DRM cards, `nvidia-smi` worker), `memory` (composition), `system` (distribution, DMI, packages) |
| `src/app/recorder.rs` | Thread that saves the average CPU and RAM of every minute, in the window and in the resident process |
| `src/app/autostart.rs` | Start with the session through a systemd user unit or an XDG autostart entry |
| `src/app/tray.rs` | Status notifier icon with its own sampling thread, menu actions and the resident `--tray` mode |
| `src/app/material.rs` | Generated palettes (`material-colors`, the engine of matugen), wallpaper lookup and watcher thread |
| `src/app/shortcuts.rs` | `Action`, `Shortcuts`, validation, storage format, key capture and dispatch |
| `src/app/updates.rs` | AUR version check through `curl`, `xdg-open` links and the prefilled issue |
| `src/app/shapes.rs` | Scalloped badges, liquid fills, thermometers, tick dials, chips and the 30 fps `settle` easing |
| `src/app/network_probe.rs` | Detached worker thread polling `ping` and `ip` every 5 s, only while the Network page is open, over a bounded `sync_channel(1)` |
| `src/app/database.rs` | SQLite path resolution, legacy config-dir copy migration, schema creation, `stats` and `settings` queries (in-memory under `#[cfg(test)]` or open failure) |
| `src/app/dashboard.rs` | Overview page: 4 summary cards (CPU, Memory, Download, Battery or Process count), the Activity panel, Top 5 processes |
| `src/app/activity.rs` | Activity panel: one CPU and RAM chart, the range ribbon, the zoom between ranges and the drawings that stand for spans of time |
| `src/app/history.rs` | Live CPU/RAM ring (15 min), stored minutes for longer ranges, grouping into averages and peaks, and the `RANGES` and `RETENTION` stops |
| `src/app/settings/retention.rs` | Retention timeline in the Monitor tab and its delete confirmation |
| `src/app/views.rs` | Shared `stat()`, responsive `grid()`, and `tile()` helpers for hardware pages |
| `src/app/views/cpu.rs` | CPU page: load, temperature and power cards, per-core tiles with thermometer, activity and power/temperature charts, button that reveals a hidden GPU |
| `src/app/views/gpu.rs` | GPU page: activity die and dial, clock, temperature, power and VRAM for each card |
| `src/app/views/system.rs` | System page: distribution logo, uptime dial, battery draw and health, component sheet |
| `src/app/views/composition.rs` | Memory composition bar and its linked legend |
| `src/app/views/memory.rs` | Memory & disks page: RAM/free/cache/swap cards, dynamically bounded RAM/swap charts (`memory_bounds`), writable disk radial gauges, collapsible read-only mounts |
| `src/app/views/network.rs` | Network page: download/upload/ping/jitter cards, scaled traffic charts, IPv4 interface cards with click-to-copy IP |
| `src/app/processes.rs` | Fixed search and filter controls, tree/list/application switch, virtualized rows and `ProcessScale` heat normalization |
| `src/app/process_tree.rs` | Cached category counts, filtered RAM peak, sibling sorting, iterative traversal and folding |
| `src/app/process_groups.rs` | Snapshot-local app membership, summed CPU, RSS, disk counters and lazy thread counts |
| `src/app/process_columns.rs` | Independently configurable fields, units and responsive column widths |
| `src/app/process_pills.rs` | Accent silhouettes and finite hover and selection transitions |
| `src/app/process_icons.rs` | Background XDG launcher index and icon decoding, with cached textures and monogram fallback |
| `src/app/apps.rs` | `Shelf`: installed applications and terminal programs, scanned on a worker and grouped into `Kind` folders, with the usage of the running ones |
| `src/app/apps/{desktop,packages}.rs` | `.desktop` parser and sections; pacman, dpkg, RPM and Snap readers, and `flatpak list` |
| `src/app/views/applications.rs` | Applications page: folders that open into a grid, selection and search |
| `src/app/views/applications/` | `layout` (shelf and grid), `motion` (springs and the icons in flight), `order` (search and sorting), `hero`, `controls` and `paint` |
| `vendor/eframe/` | eframe 0.37.0 patched to skip frames that are already on screen |
| `src/app/drawer.rs` | Right-edge process detail drawer: staged opacity reveal, chips, executable/command, disk I/O, per-process history chart, guarded kill action |
| `src/app/settings.rs` | `pages()` registry, `Panel` state, sidebar settings button, modal ink-open/shard-burst animations, transactional save on diff |
| `src/app/settings/preferences.rs` | `Preferences` struct, defaults, `load()` validation, transactional `save()`, thread-local `PREFS`/`PAUSED`, `temperature()` formatter |
| `src/app/settings/controls.rs` | Custom painted controls (`control`, `button`, `tile`, `switch`, `ram_slider`, `slot`, `gear`) with `WidgetInfo` and focus outlines |
| `src/app/settings/gallery.rs` | Palette picker, preview tiles and bidirectional ink transition |
| `src/app/settings/sections.rs` | Contents for Monitor, Appearance, Processes, and General tabs |
| `src/app/settings/timeline.rs` | Thread-local `TIMES` queue converting real sample `Instant`s into x-axis fractions and elapsed chart spans |
| `src/app/charts.rs` | Shared `draw_chart` / `draw_chart_with_height` renderer (`Percent`, `Bytes`, `Memory { floor }`, `Frequency`), grid ticks, hover crosshair/tooltip |
| `src/app/clock.rs` | Rolling-digit clock (12/24 h, seconds optional and off by default) and localized date card. It requests a frame only when a visible digit changes |
| `src/app/widgets.rs` | `panel_icon`, `paint_glass_surface`, `reveal`, gradient `area`, and `summary_cards` |
| `src/app/icons.rs` | Procedural vector icons (`enum Icon`, `icon`, `paint_icon`) |
| `src/app/format.rs` | `bytes`, `compact_bytes`, `format_duration`, `average`, `speed` |
| `src/app/catalog.rs` | 20 paired themes in persistent ID order, each with four chart colors per mode |
| `src/app/palette.rs` | `Palette`, `ACTIVE_PALETTE` thread-local, Caelestia scheme parser, luminance-aware accents, 5-stop `heat()` ramp, `apply_egui_palette` |
| `src/app/theme.rs` | `Palette::for_mode(light)`, sidebar dark/light toggle, `Ink` `egui::Plugin` performing non-overlapping radial theme reveal |
| `src/app/liquid.rs` | `SidebarMotion` analytical damped spring, embedded logo loader, `compact_window`, continuous sidebar/content contour mesh, `resource_selector`, drawer contour mesh |
| `src/app/sound.rs` | `Cue`, the frame comparison that picks it (`Scene`), stereo synthesis (`Mix`) and playback via `pw-play`/`paplay` |
| `src/app/feedback.rs` | `spring()`, `age()`, `Indicator`, sidebar `navigation()` and sound toggle |

## Startup & Frame Lifecycle

### Startup (`src/main.rs`, `App::new`)

1. Builds `NativeOptions` with `app_id = "sys-dashboard"`, window title `"Sys Dashboard"`, transparency enabled, initial inner size `1100×820`, minimum inner size `760×600`, and embedded icon `assets/hicolor/256x256/apps/sys-dashboard.png`.
2. In `WgpuSetup::CreateNew`, sets `power_preference` to `wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower)`, and asks for `MemoryHints::MemoryUsage`. The default reserves blocks of 64 and 128 MB, which integrated graphics take from system memory.
3. Uses `eframe::Renderer::Glow` if `SYSDASH_OPENGL` is set to any value in the environment; otherwise uses Vulkan (`wgpu`). `pick_card` never accepts a software adapter (`DeviceType::Cpu`), so a machine without a Vulkan card reaches the next step.
4. Because `winit` allows only one event loop per process, if `run_native` returns `Err(eframe::Error::Wgpu(_))` and `SYSDASH_OPENGL` was not set, `main()` replaces the current process once via `CommandExt::exec` with `SYSDASH_OPENGL=1`, forwarding CLI arguments.
5. `App::new(&cc.egui_ctx)`:
   - Embeds `Roboto-Regular.ttf` and `Roboto-Bold.ttf` into `FontFamily::Proportional`, scales Dark theme `text_styles` by `1.12` (capped at `22.`), and disables scroll fade (`scroll.fade.strength = 0.`).
   - Resolves the Caelestia scheme path and modification timestamp, and parses it if present.
   - Registers the `theme::Ink` plugin on `egui::Context`.
   - Initializes `sysinfo::{System, Networks, Disks, Users}` and discovers `hardware::{cpu::CpuSensors, gpu::Gpus}` (calling `new_with_refreshed_list()` for networks, disks, and users, with empty fallback for disks/users).
   - Opens SQLite (`database::open()`), loads `light`, `sound`, the minutes of the last quarter of an hour, and `Preferences`, then activates thread-local preferences and palette and applies `egui::Visuals`.
   - Spawns `network_probe::Probe::start()` and performs one initial `network_probe::interface_addresses()` read.
   - Loads `assets/logo.png` as a linear texture handle and sets the initial page to `Page::from_id(prefs.start)`, or to the page in `--page=<id>`.
   - Sets `last_tick = Instant::now() - Duration::from_secs(2)` with empty `sample_times`, ensuring the first frame collects an immediate sample.

### Per-Frame Loop (`src/app/shell.rs`)

1. `raw_input_hook` clamps `max_texture_side` to at most `2048`.
2. `clear_color` returns `[0., 0., 0., 0.]` so compositor transparency works behind the viewport fill.
3. If `theme_pending` is set, installs the resolved palette and reapplies `egui::Visuals` before rendering.
4. Every `500 ms`, checks `metadata.modified()` on the Caelestia scheme path; if changed, re-parses it and reapplies immediately before rendering when `prefs.palette == 0`.
5. Before the palette swap, `sync_material` applies wallpaper or preference changes. After it, `run_shortcuts` dispatches `prefs.shortcuts`, so a theme shortcut captures the outgoing colors for the radial reveal. While a row records, every key goes to the recorder.
6. Computes `suspended = paused || (prefs.auto_pause && (!focused || minimized))`, updates `settings::activate(prefs, suspended)`, and calls `probe.set_enabled(!suspended && page == Page::Network)`.
7. Runs `self.refresh()` when `sample_times.is_empty()` or `(!suspended && last_tick.elapsed() >= interval)`. Keeps up to `120` sample `Instant`s and mirrors them into `settings::timeline`.
8. Requests repaint after `1 s` when suspended, or `interval.saturating_sub(last_tick.elapsed())` when active.
9. Renders sidebar (`liquid::frame` continuous contour + `SidebarMotion`), central scrollable page (with scrollbars hidden), page-scoped hardware refreshes, right-edge process drawer, Settings modal, and transition audio cues (`Cue::Navigate`, `Cue::Open`, `Cue::Close`).

### Pointer frames

egui runs the whole interface for every pointer move, and most of those frames look the same as the previous one. Two steps keep that cheap:

1. `raw_input_hook` waits until 33 ms have passed since the last frame, unless there was a click, a key or a scroll in the last 1.5 s. Transitions keep the full rate.
2. The patched eframe (`vendor/eframe/src/native/unchanged.rs`) compares the shapes with the ones on screen and skips tessellation and presentation when they match. It only applies to frames caused by the pointer, after the same picture was painted twice, and never for more than one second, so a lost frame heals by itself.

## Data Flow & Metrics

| Metric | Source & Refresh Cadence | In-Memory Buffer | Display / Units / Fallback |
| --- | --- | --- | --- |
| Global CPU % | `System::refresh_cpu_all()` per tick | `cpu_history` (60), `cpu_history_detail` (120) | `0..=100%` |
| Per-core CPU % & freq | `System::cpus()` per tick | `core_history[i]` (48; UI renders latest 32) | `%` and `GHz` (`N/A` if freq is 0) |
| Load average | `System::load_average()` per tick | Current only | 1m / 5m / 15m (`N/A` on error) |
| Physical cores | `System::physical_core_count()` once at startup | Scalar (`0` on failure) | Shown in CPU page subtitle |
| CPU temperature | `CpuSensors::refresh()` on the CPU and GPU pages | `temperature_history` (120) | hwmon package sensor. Cores match `Core N` labels through `topology/core_id` and `physical_package_id`; AMD exposes only the die |
| CPU / integrated GPU power | RAPL `package-*` and `uncore` energy deltas on the CPU and GPU pages | `watts_history` (120) | `energy_uj` is root-only: the unlock button runs `pkexec chown <uid>` until reboot |
| GPU sensors | `Gpus::refresh()` on the GPU page only | Four series (120) per card, cleared on entering | amdgpu/i915/xe sysfs, or `nvidia-smi` on a worker. Suspended cards are never read. Without a usage counter, usage is the time outside RC6 |
| Memory composition | `/proc/meminfo` per tick | `sample.composition` | Six parts that always add up to `MemTotal` |
| RAM, Swap, Cache | `System::refresh_memory()` + `/proc/meminfo` `"Cached"` (KiB × 1024) per tick | `memory_history` `(ram_gb, swap_gb)` (120) | `memory_bounds()` pads by 15% (min `0.0625` GB), snaps to `1/16` GB ticks, clamps to `[0, capacity]` |
| Disks | `Disks::refresh(true)` on Memory page only | Direct from `self.disks` | Partitioned by `is_read_only()`: writable radial gauge tiles, read-only collapsible list |
| Network throughput | `Networks::refresh(true)` per tick, summed across all interfaces ÷ `elapsed.max(0.01)` | `download_history`, `upload_history` (120) | `B/s`, `KB/s`, `MB/s` (1024-based) or `b/s`, `kb/s`, `Mb/s` (1000-based when `prefs.bits`) |
| Ping & jitter | Background `ping -n -c 2 -W 1 1.1.1.1` every 5 s | `latency_history`, `jitter_history` (30) | Parses `min/avg/max` fields 1 (avg) and 3 (mdev/jitter); clears history if a reading is `None` |
| IPv4 interfaces | Background `ip -o -4 addr show scope global` every 5 s (plus once at startup) | `interfaces: Vec<String>` | Prefixed `VPN` for `tailscale*`, `tun*`, `wg*`, `vpn*`; otherwise `Local`. Click copies IP without CIDR suffix |
| Battery | `Battery::read()` (one `uevent` read per supply) per tick | `battery_history` (120, watts) | Adds several packs, derives watts from current × voltage when needed, ignores peripherals; falls back to the Process count card if absent |
| Processes | `refresh_processes_specifics(All, true, ...)` per tick (`UpdateKind::OnlyIfNotSet` for `exe`/`user`/`cmd`, `.without_tasks()`) | `process_rows`, `process_history` `(cpu%, ram%)` (120 per identity) | Threads excluded (`thread_kind().is_none()`); CPU normalized by logical core count |
| Installed applications | A worker reads `.desktop` launchers and the pacman, dpkg and Snap data directly, and runs `rpm -qa` and `flatpak list` once per scan. It never executes a launcher. It rescans only while the page is visible and something changed | `apps::Library` | Icons are decoded on demand. Sizes, versions and terminal programs need one of those sources. With any other package manager the launchers still appear by section, with an unknown size |
| Process thread count | `sensors::thread_count(pid)` reading `/proc/<pid>/stat` (18th whitespace token after last `)`, field 20) | Lazy `OnceCell<usize>` per `ProcessRow` | Read only for visible rows, open drawer, or explicit `Threads` sort; defaults to `1` on read error |
| CPU and RAM history | Each tick goes to the live ring. `recorder.rs` saves the average of each minute in SQLite `minutes`, even when the window is hidden, unless the user pauses | `activity.history` (15 min) | Ranges up to 15 min read the ring and longer ones query `minutes` when the range changes or a minute is saved. About 180 points with average and peak. A silence over 150 s breaks the line |
| SysDash self-usage | Looked up in `process_rows` by `std::process::id()` | Current only | Shown next to the refresh rate in the Monitor tab |

### Tray and resident mode

`tray::Tray::start` runs one thread that registers the icon, samples CPU and RAM every 3 s and the battery every 30 s, and only talks to D-Bus when something visible changed. It does not depend on `App::ui`, because compositors stop painting hidden windows. `App::sync_tray` sends preferences and receives `Action`s.

With `prefs.tray == 2`, closing the window makes `main()` replace the process with `--tray` through `exec`, which frees every graphics resource. Opening it again replaces the process once more, optionally with `--page=<id>`. A resident owns `$XDG_RUNTIME_DIR/sys-dashboard-tray.sock` and exits when a new window connects to it. The window never stays resident without a registered notification host, so it cannot become unreachable.

### Recording in the background

`recorder::Recorder` runs one thread that wakes once a minute, in the window and in the resident process. The kernel counters give the exact average between two reads, so nothing has to be sampled in between. It has its own SQLite connection and reports each saved minute to the window, which adds the ones it did not draw to the live ring. `save_minute` skips a minute that another window saved. Only a manual pause stops it: **Pause in background** rests the window alone.

**Settings → Hardware → Start at login** runs the resident process with the session. `autostart::set` writes a systemd user unit wanted by `graphical-session.target` when that target is active, which covers compositors that ignore `~/.config/autostart`, and an XDG entry otherwise. The files are the only record of the choice. It selects **Stay on close**, and choosing another option turns it off.

### Power counters

Linux restricts `energy_uj` to root because it enables side-channel attacks. SysDash never elevates itself: the user presses the lock and polkit runs `/usr/bin/chown <uid>` on the package and `uncore` counters. Ownership, instead of a world-readable mode, keeps them hidden from other users. sysfs resets the owner on reboot.

### Hardware page motion

Live gauges use `shapes::settle`: 0.3 s at 30 fps, and changes under 3 % land directly. Do not replace it with `animate_value_with_time`. Drawing raises GPU activity, so an uncapped transition feeds the gauge that it animates.

### Process navigation

The tree is the default. SQLite stores the layout in `process_tree` and `process_grouped` and hidden controls in `process_filters` (bits 0–6 in `ProcessSort` order, then Apps, Services and System). Search temporarily reveals folded matches. A filtered child whose parent is absent becomes a root. Categories use heuristics based on executable, process name, parent and owner, independently of command collection.

By app groups processes by owner, executable and helper relationships. Shared runtimes use ancestry to distinguish independent applications. Matching any member keeps the entire group in the totals. Expanding the summary exposes the individual processes. RSS totals can count shared pages more than once. Individual history uses a shared, adaptive percentage axis for CPU and RAM.

The ten bits of `process_columns` toggle the default visibility of fields independently of sorting. PID and command belong to individual rows. Privacy mode always suppresses commands.

The drawer can pin one process to the top of the page until it exits or the user stops following it. Pins and folds use the process identity and only live for the current session. Refresh invalidates the cached order. Scrolling only builds visible rows. PNG icons are decoded directly. SVG icons are drawn by `resvg` inside the process, with external files disabled. Three background threads decode both. Icons come from the theme the desktop uses (`kdeglobals` in Plasma, `gsettings` in GNOME and its relatives, the GTK settings elsewhere).

### Installed applications

`Shelf::load` runs on every frame of the page. The first call starts a worker, and later ones compare the dates of the launcher and package database folders at most every 5 s. The old library stays on screen until the new one arrives. pacman's `db.lck` is watched too, because a package folder appears before its description.

A launcher takes its section from `Categories`; the first matching rule in `desktop.rs` wins. Its package is the one that owns the `.desktop` file or the absolute program in `Exec`. Packages installed on purpose that bring commands and no visible launcher become terminal programs. `%VALIDATION%` `none` means that the package was built on this machine, which SysDash shows as AUR. A package shared by several launchers counts once in every total.

`Shelf::track` runs once per process snapshot while the page is open. It charges each `ProcessGroups` group to the application whose program, or folder in `/usr/lib` or `/opt`, matches.

`motion.rs` keeps one sprite per icon in flight. Every icon chases its current place from where it is, so opening, closing and sorting can be interrupted at any moment, and the page stops repainting when all of them land.

### Process Heat Scaling (`ProcessScale`)

- CPU bars reach full red at **`3%` of total system CPU capacity** (hardcoded `cpu: 3.`).
- RAM bars reach full red at `prefs.ram_limit`% of total system RAM (`1..=50`). When `ram_limit == 0` (**Auto**), the ceiling is the maximum memory usage among the rows passed to `ProcessScale` (top 5 on Overview, filtered rows on Processes, all processes in the drawer).

## Core Invariants

1. **Process identity is `(pid, start_time)`.** Never key selection, confirmation, or history by bare PID. `sampling.rs` prunes `process_history` to active `(pid, start_time)` pairs every tick, and `drawer.rs` re-refreshes the target PID and verifies `p.start_time() == row.started` before calling `process.kill()`.
2. **UI thread stays non-blocking for periodic probes and audio.** `network_probe::Probe` uses a detached thread, `mpsc::sync_channel(1)`, and `Arc::downgrade(&enabled)` so it stops automatically when `App` drops. `feedback::play` spawns a short-lived thread per cue to synthesize 48 kHz mono `s16le` PCM and pipe it to `pw-play` or `paplay`.
3. **Thread-local UI state is refreshed before drawing.** `palette::ACTIVE_PALETTE`, `settings::preferences::{PREFS, PAUSED}`, and `settings::timeline::TIMES` are `thread_local!` cells. `shell.rs` calls `settings::activate(self.prefs, self.suspended)` every frame and `settings::record_times(&self.sample_times)` on each sample. Unit tests exercising non-default preferences must call `activate(...)` on their thread.
4. **Pause suspends collection and destructive actions.** The recorder is the exception: it only stops for a manual pause. While `suspended` is true, system/GPU/disk/sensor refreshes stop, `probe.set_enabled(false)` pauses background probes, and the process kill button is disabled. The clock still reads wall time but skips its `0.24 s` digit-roll animation (same when unfocused, reduced motion, or a modal is open).
5. **Privacy and termination safeguards.** When `prefs.private` is enabled, `sampling.rs` omits `.with_cmd(...)`, `settings.rs` clears `process_filter`, existing `row.command` strings, and resets `ProcessSort::Arguments` to `ProcessSort::Cpu`, the Command sort pill is hidden, and the drawer displays "Hidden for privacy". Process termination is disabled when `prefs.readonly` or `suspended`, and defaults to a two-click confirmation within `4 s` tied to `(pid, start_time)`.
6. **Non-overlapping radial theme reveal (`theme::Ink`).** `set_light` defers palette mutation via `theme_pending` instead of changing colors mid-frame. `Ink` snapshots `out.shapes`, re-lays out text galleys from `galley.job` in `on_end_pass` (avoiding stale font-atlas UVs), and clips tessellated triangles against a shared 96-sided radial mask. Whole shapes, batches and triangles outside the moving boundary take fast paths. The old and new regions are complementary so translucent glass composites once. Run `cargo test --release --locked benchmark_gallery -- --ignored --nocapture` to measure CPU time and geometry counts. Any viewport resize cancels the active reveal.
7. **Continuous elastic geometry and damped spring stability.** `SidebarMotion` is an analytical damped spring (`ω = 16`, decay `10`, `dt` clamped to `<= 1.0 s`) that preserves velocity on mid-flight reversal and snaps at `|delta| < 0.001 && |velocity| < 0.035`. `liquid::frame` clamps the active-tab center inside the rail so inner seam coordinates remain monotonic even if a compositor shrinks the window below `760×600`.
8. **Real-time chart spacing.** When `sample_interval_seconds == 1` (live charts), `settings::timeline::{time_fraction, span}` compute positions from real recorded `Instant`s so changing between `3 s`, `1 s`, and `0.5 s` keeps horizontal spacing proportional to elapsed time. The Activity panel does not use them: its points carry Unix times.
9. **Virtualized process table.** `processes_page` calculates visible `[start..end]` indices from `ui.clip_rect()` and fixed row `stride`, adding spacer gaps above/below so offscreen rows allocate no widgets and trigger no `/proc/<pid>/stat` thread reads (unless sorting by `Threads`).
10. **Bounded time-series buffers and fault-tolerant DB.** All in-memory history vectors are capped (`30`/`48`/`60`/`100`/`120`). `database::open()` never panics on disk failure (falls back to in-memory SQLite), and `Preferences::load()` ignores invalid/out-of-range values per field.

## UI & Visual Design

### Palette & Theme

- A `Palette` defines three base colors: `primary` (surface), `secondary` (foreground ink), and `tertiary` (accent).
- Brightness heuristic `3 * R + 6 * G + B > 1280` selects dark vs. light accent variants for `teal()`, `blue()`, `purple()`, `amber()`, and the 5-stop `heat(level)` ramp.
- **Caelestia integration** (`palette.rs`): checks `<config_dir>/hypr/scheme/current.lua` if `<config_dir>/hypr/hyprland.lua` exists, otherwise `current.conf` (via `dirs::config_dir()`). Parses `key = value` lines (stripping leading `$`, quotes, `#`, and trailing commas) for 6-digit hex `surface`, `onSurface`, and `primary`.
- **Material You** (`material.rs`): `palette::MATERIAL` (`1000`) reads two looks (dark and light) from a thread-local that `Studio::install` fills when the seed or the variant changes. `surface`, `on_surface` and `primary` become the three base colors, and the four chart accents are harmonized towards `primary`.
- **Wallpaper lookup**: `awww query` or `swww query`, then Caelestia's state file, GNOME's `gsettings`, and pywal's cache. PNG, JPEG and WebP are supported. A worker checks every 4 s, decodes only when the path or its time changes, and stops when neither the palette nor its page needs it. The last seed is saved so the next start does not flash another color.
- **Built-in fallback**: `primary #1d2021`, `secondary #b0a27b`, `tertiary #76adbc`.
- **Palette selection**. The gallery switches pages under an accent wave lasting 560 ms. Selection and mode changes share the radial reveal. IDs 2–21 resolve directly to dark or light variants in `catalog::THEMES`. Keep existing IDs stable.
- **Light/dark synthesis for Caelestia and SysDash**. `Palette::for_mode(light)` returns the scheme verbatim if brightness already matches, or mixes `tertiary` into white (`255`) / near-black (`11`) base surfaces with ink `25` / `245` while preserving the theme's accent.
- **Glass surfaces**: viewport fill alpha is `130` (dark), `208` (light), or `255` (`prefs.opaque`). Cards use `glass()` (alpha `174`), inputs/popups `glass_strong()` (alpha `222`), and borders `glass_border()` (`secondary` alpha `47`).

### Responsive Breakpoints

| Condition | Behavior |
| --- | --- |
| Window minimum / initial | `760×600` minimum, `1100×820` initial |
| `viewport.width < 960` or `height < 570` | `liquid::compact_window` auto-collapses sidebar and disables manual expand |
| `content_rect.height < 555` | Compact sidebar row height (`39` vs `50`), tighter header spacing |
| `available_width < 740` | Summary cards switch from 4 columns to 2×2 |
| `available_width < 690` | Overview CPU and History charts stack vertically |
| `available_width < 720` / `< 790` | Process filter input spans full width / uses shorter placeholder text when not narrow |
| Clock `available_width` | Full date+time card `>= 320`, rolling time only `158..320`, hidden `< 158` |
| Process drawer width | `(viewport.width * 0.36).clamp(410., 520.).min(viewport.width - 36.)` |
| Settings modal size | `(content.width - 32.).clamp(700., 824.) × 550.` (clipped to `content.size() - 16.` with scrollbars when smaller) |
| Live chart height | `(content.height - 772.).clamp(180., 340.)` |

### Motion, Sound & Accessibility

- Animations: `SidebarMotion` (sidebar & drawer), `feedback::spring` (page entry & cards), `feedback::squash` (toggle knobs), `resource_selector` stretch pill, Settings `ink` open (`0.67 s`) and 74-shard `burst` close (`0.52 s`; instant if `reduce` or opened `< 0.43 s`), and `theme::Ink` radial reveal (`0.57 s`). Page/panel transitions, springs, toggles, and theme reveals check `prefs.reduce` (some micro-hover fades still animate).
- Audio cues (`sound.rs`): at the end of each frame `App::take_cue` plays at most one sound, only when `self.sound` is enabled. An action can set `self.cue` (copy, end process, refused shortcut); otherwise `Scene::cue` and `Preferences::cue` compare the state before and after the frame. All cues share a D major pentatonic scale, except the warnings, and pages climb it in sidebar order.
- Accessibility: custom controls in `settings/controls.rs` expose `egui::WidgetInfo` roles/labels/states and draw visible focus outlines.

## Settings & Persistence

### SQLite Location & Migration

- Runtime path: `dirs::data_local_dir()/sys-dashboard/database.sqlite` (typically `~/.local/share/sys-dashboard/database.sqlite`; falls back to `std::env::temp_dir()` if `data_local_dir()` is `None`).
- Legacy migration: if the target file does not exist, copies the first existing file from `<config_dir>/dashboard/database.sqlite` or `<config_dir>/Sys Dashboard/database.sqlite`.
- Test / error fallback: `#[cfg(test)]` always uses in-memory SQLite; runtime open errors also fall back to in-memory SQLite.

### Schema

```sql
CREATE TABLE IF NOT EXISTS minutes (
    at INTEGER PRIMARY KEY, -- Unix time
    cpu INTEGER NOT NULL,   -- tenths of a percent
    ram INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS shortcuts (
    action TEXT PRIMARY KEY,
    keys TEXT NOT NULL
);
```

`database::open` moves the rows of `stats`, the table of releases up to 1.9.2, into `minutes` and drops it in one transaction. An older release opened afterwards starts with an empty history.

### Persisted Keys (`settings` table)

`shortcuts` stores combinations such as `ctrl+shift+F5`. An empty text means that the user removed the shortcut, and an invalid one keeps the default. In `settings`, all values are stored as integers (`0`/`1` for booleans):

| Key | Field | Default | Valid Range |
| --- | --- | --- | --- |
| `english` | `prefs.english` | `true` (English) | `0..=1` |
| `palette` | `prefs.palette` | `0` (follow Caelestia) | `0..=21` or `1000` (Material You), migrated from `builtin` when absent |
| `material_custom` | `prefs.material_custom` | `false` (wallpaper) | `0..=1` |
| `material_color`, `material_wallpaper` | Chosen and last extracted seeds | `0x4285f4` | `0..=0xffffff` |
| `material_pick` | Wallpaper color to use | `0` | `0..=3` |
| `material_variant` | Scheme, in `material::scheme` order | `0` (tonal spot) | `0..=8` |
| `check_updates` | `prefs.check_updates` | `false` | `0..=1` |
| `opaque` | `prefs.opaque` | `true` | `0..=1` |
| `auto_pause` | `prefs.auto_pause` | `false` | `0..=1` |
| `reduce_motion` | `prefs.reduce` | `false` | `0..=1` |
| `compact` | `prefs.compact` | `false` | `0..=1` |
| `private` | `prefs.private` | `false` | `0..=1` |
| `confirm` | `prefs.confirm` | `true` | `0..=1` |
| `readonly` | `prefs.readonly` | `false` | `0..=1` |
| `twelve` | `prefs.twelve` | `false` | `0..=1` |
| `bits` | `prefs.bits` | `false` | `0..=1` |
| `fahrenheit` | `prefs.fahrenheit` | `false` | `0..=1` |
| `start` | `prefs.start` | `0` (`Overview`) | A stable `Page::id()`, not a sidebar position |
| `tray` | `prefs.tray` | `1` | `0` off, `1` icon while the window is open, `2` stay after closing |
| `gpu_integrated` | `prefs.gpu` | `false` | `0..=1`. Dedicated cards ignore it |
| `gpu_parked` | `prefs.gpu_parked` | `false` | `0..=1`. Page numbers in `shortcuts` are arranged for a hidden GPU page |
| `rate` | `prefs.rate` | `1` (`1000 ms`) | `0`=`3000 ms`, `1`=`1000 ms`, `2`=`500 ms` |
| `ram_limit` | `prefs.ram_limit` | `0` (`Auto`) | `0..=50` |
| `sound` | `app.sound` | `true` | `0..=1` |
| `light` | `app.light` | `false` | `0..=1` |

### Save & Reset Behavior

- Changing anything inside the Settings modal commits all `Preferences` keys plus `sound` in a single SQLite transaction when `(self.prefs, self.sound)` differs from the pre-frame snapshot.
- Sidebar toggles for `light` and `sound` write immediately via `database::save_flag`.
- **Reset** (confirmed in modal footer) restores `Preferences::default()`, `sound = true`, `paused = false`, and `light = false` (via `set_light`). It also turns off starting at login and **preserves** the `minutes` history table.
- **Session-only (not persisted)**: `paused`, `sidebar_collapsed`, `memory_view` (Overview top-5 CPU/RAM switch), `process_sort`, `process_descending`, `process_filter`, `selected_process`, `process_drawer_open`, and current `page`.

## Extension Recipes

### 1. Add a Persisted Setting

1. In `src/app/settings/preferences.rs`, add the field to `Preferences` and `Default`, and register it in `Preferences::flags()` (updating the array length `[(&'static str, &mut bool); N]`). For integer settings, validate and write it explicitly in `load()` and `save()`.
2. In `src/app/settings/sections.rs`, render it inside the appropriate tab using `switch(...)`, `tile(...)`, or `slot(...)` with `tr(...)` / `trf!(...)`.
3. Read it anywhere on the UI thread via `settings::current().your_field`. Saving is handled automatically by `show_settings`.
4. Extend `preferences_round_trip_and_ignore_invalid_values` in `src/app/settings/preferences.rs` if you added range validation.

### 2. Add a Navigation Page

1. Append a variant to `enum Page` in `src/app.rs`. Applications, the latest one, has id `7`.
2. Add `(Page::YourPage, Icon::..., tr("...", "..."))` to `settings::pages()` in `src/app/settings.rs` update its array length, and append the page to `Page` and `Page::from_id()`. Never reorder `Page`: its number is saved in SQLite.
3. Check the startup-view tiles (`general_options` in `src/app/settings/sections.rs`). They share one row and shrink the names to fit, so verify them at `760×600`. Check the sidebar rows in `src/app/feedback.rs` too.
4. Create `src/app/views/<name>.rs`, declare `mod <name>;` in `src/app/views.rs`, and dispatch `Page::YourPage => self.<name>_page(ui)` inside `render_page` in `src/app/shell.rs`.
5. If the page needs an expensive `sysinfo` refresh (such as `disks`), trigger it in `shell.rs` inside `if !self.suspended && (entering || due)`.
6. Update the navigation test in `src/app/feedback.rs` (and click coordinates in `src/app/settings.rs` if the startup-view layout shifts).

### 3. Add a Linux Metric or Background Probe

1. Put raw `/proc` or `/sys` parsing in `src/app/hardware/`, take the root as a parameter so tests can use `Fixture`, returning `Option<T>` or a safe default so missing hardware never panics.
2. Add the field and bounded `VecDeque` history (e.g., cap at `120`) to `App` in `src/app.rs`.
3. Update it in `App::refresh()` (`src/app/sampling.rs`), or only while its page is active in `src/app/shell.rs`.
4. Render using `stat(...)`, `panel_icon(...)`, and `draw_chart(...)` with formatters from `format.rs` or `settings::temperature`.
5. If collection can block (subprocess, DNS, network I/O), follow `src/app/network_probe.rs`: spawn a detached thread holding `Weak<AtomicBool>` and send readings over `mpsc::sync_channel(1)`.

### 4. Add a Keyboard Shortcut

1. Add a variant to `Action` and append it to `ACTIONS` with a stable name. Increase `COUNT` and add the default to `Shortcuts::default()`.
2. Handle it in `App::run_action` and describe it in `describe` (`src/app/settings/keyboard.rs`). The sheet has two columns that share its height, and the restore button takes a last line when the cells are odd. Past 18 cells the rows get too short.

## Architectural Limitations

- **Wallpaper sources**: hyprpaper, swaybg, KDE and animated wallpapers are not detected. A color can be chosen by hand.

- **Linux-specific collectors**: `sensors.rs` reads `/proc` and `/sys` directly, and `network_probe.rs` / `feedback.rs` invoke `ip`, `ping`, `pw-play`, and `paplay` with no cross-platform abstraction.
- **Synchronous initial interface lookup**: `App::new` calls `network_probe::interface_addresses()` once on the UI thread before the periodic worker takes over.
- **Hardcoded ping target**: `ping_stats()` probes `1.1.1.1` (2 ICMP packets, 1 s timeout every 5 s). Offline or ICMP-filtered environments display `N/A` and clear latency/jitter history.
- **`minutes` grows by default**: A row is appended every 60 s while SysDash runs and is not paused by hand, about 8 MB a year. `prefs.retention` limits it and starts at `Forever`, so nothing is deleted until the user chooses a period.
- **Sensor coverage depends on the driver**: AMD CPUs have no per-core temperature, Intel integrated graphics share the package sensor, and `nouveau` reports little more than temperature.
- **Untested hardware paths**: AMD and NVIDIA readers are covered by fixtures, not by real cards.
- **Shared RSS is separate from composition**: the composition counts physical pages once, while process and application rows add resident memory.
- **Single-shot OpenGL fallback**: `main.rs` can replace the process once on `eframe::Error::Wgpu(_)`, but does not retry again if OpenGL/`glow` also fails.
- **Static `OnlyIfNotSet` process metadata**: `exe`, `user`, and `cmd` are fetched once per PID; post-exec changes are not re-read.
- **Coordinate-coupled UI tests**: `settings::tests::minimum_window_supports_clicks_on_all_sections`, `feedback::tests::repeated_navigation_in_both_directions`, and `liquid::tests::logo_expands_and_only_the_extended_button_collapses` send hardcoded pointer positions; layout adjustments require updating those test coordinates.

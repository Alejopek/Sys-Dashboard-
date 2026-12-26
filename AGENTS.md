# AGENTS.md

Actionable guidance for coding agents working in **SysDash** (`sys-dashboard` `1.9.2`), a native Linux desktop system monitor written in Rust (edition `2024`). It runs directly via `eframe`/`wgpu`/`glow`—there is no Electron, Node.js, or web server.

For workflow and conventions, see [CONTRIBUTING.md](CONTRIBUTING.md). For design details, data flow, and extension recipes, see [docs/architecture.md](docs/architecture.md). Release steps live in [docs/releasing.md](docs/releasing.md).

## Commands

Use `--locked` so `Cargo.lock` stays deterministic. Locked `eframe`/`egui` `0.37.0` and `sysinfo` `0.40.4` require `rustc` 1.95+:

```sh
cargo fmt --check
cargo clippy --locked --all-targets
cargo test --locked
cargo run --release --locked
```

Runtime graphics overrides ([src/main.rs](src/main.rs)):

- `SYSDASH_OPENGL=1 sys-dashboard` — setting `SYSDASH_OPENGL` to any value forces the `glow` (OpenGL) backend instead of Vulkan.
- `WGPU_POWER_PREF=...` — override `wgpu::PowerPreference` (defaults to `LowPower`).

User-local install (separate from system packaging):

- `./install-local.sh` — runs `cargo build --locked --release`, atomically replaces `~/.local/lib/sys-dashboard/sys-dashboard`, copies icons under `${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/`, writes a user desktop launcher that overrides any system entry, and refreshes caches when tools are available.

## File Boundaries

- `src/main.rs` — viewport setup (`app_id = "sys-dashboard"`, transparent, min `760×600`, default `1100×820`), graphics backend selection, and one-shot OpenGL re-exec fallback.
- `src/app.rs` — `App` state, font embedding, `tr`/`trf!` localization helpers, and core types (`Page`, `ProcessSort`, `ProcessRow`, `Sample`).
- `src/app/` — focused submodules (shell loop, sampling, sensors, network probe, SQLite, settings, theme/palette, charts, views, drawer, feedback).
- `src/app/apps.rs`, `src/app/views/applications.rs` — installed applications: the scan worker and its page.
- `assets/` — fonts (`Roboto-Regular.ttf`, `Roboto-Bold.ttf`), `logo.png`, and `hicolor/` icons. Fonts, `logo.png`, and the `256x256` icon are embedded at compile time via `include_bytes!`.
- `sys-dashboard.desktop` — launcher template consumed by both `install-local.sh` and `PKGBUILD`.
- `vendor/eframe/` — eframe 0.37.0 with one patch, selected through `[patch.crates-io]`. Read [vendor/README.md](vendor/README.md) before updating eframe, and keep the patch inside the lines marked `SysDash patch`.
- `PKGBUILD` — Arch Linux recipe pinned to a specific commit and checksum.
- **Do not edit, rely on, or commit**:
  - `dist/` — gitignored legacy Electron/AppImage artifacts.
  - `*.sqlite` — gitignored runtime databases.
  - `target/` — build output.
  - Untracked scratch or log files.

## Project-Specific Invariants

1. **Process identity uses `(pid, start_time)`**, never bare `pid`. Use `ProcessRow::identity()` for `selected_process`, `process_history`, and kill confirmation (`confirm`) so PID reuse cannot leak history or kill the wrong process. Before calling `process.kill()` in [src/app/drawer.rs](src/app/drawer.rs), refresh that single PID and verify `process.start_time() == row.started`.
2. **Process termination safeguards**: killing is disabled when `prefs.readonly` or `suspended` is true (and while closing), and when `prefs.confirm` is true it requires a second click within 4 seconds.
3. **Privacy mode (`prefs.private`)** omits command-line arguments at collection time (`with_cmd` is skipped in [src/app/sampling.rs](src/app/sampling.rs)), hides the `Command` sort option, clears the filter and cached commands (and resets `ProcessSort::Arguments` to `ProcessSort::Cpu`) when enabled, and displays a placeholder in the drawer. Preserve this end-to-end when touching process rows or UI.
4. **Scoped sampling and lazy `/proc` reads**:
   - `App::refresh()` uses `ProcessRefreshKind::without_tasks()` and `UpdateKind::OnlyIfNotSet` for `exe`/`user`/`cmd`.
   - `ProcessRow::threads()` lazily reads `/proc/{pid}/stat` via `OnceCell` only when displayed in a visible row, the open drawer, or an explicit `Threads` sort.
   - `cpu_sensors` refresh only on `Page::Cpu` and `Page::Gpu`, and `gpus` only on `Page::Gpu`. Never read a card whose `power/runtime_status` is `suspended`: it wakes up; `disks` refreshes only on `Page::Memory` ([src/app/shell.rs](src/app/shell.rs)). Do not move these into the global tick without measuring cost.
5. **Suspension (`self.suspended`)** is `self.paused || (self.prefs.auto_pause && (!focused || minimized))`. It halts the sampling of the window and disables the background network probe, while the clock continues reading wall time without digit-roll animations.
6. **Background network probe** ([src/app/network_probe.rs](src/app/network_probe.rs)) runs `ip` and `ping` on a single worker thread behind `mpsc::sync_channel(1)` and a `Weak<AtomicBool>` stop flag, polling every 5 s while enabled, which is only on `Page::Network` while not suspended. Keep periodic blocking subprocesses off the UI thread (`App::new` performs one initial `ip` read at startup).
7. **SQLite persistence** ([src/app/database.rs](src/app/database.rs)):
   - `#[cfg(test)]` always opens an in-memory database—never touch a real user DB in tests.
   - At runtime, data lives in `<data_local_dir>/sys-dashboard/database.sqlite` (fallback: `std::env::temp_dir()`) with one-time copy migration from legacy `<config_dir>/{dashboard,Sys Dashboard}/database.sqlite`, falling back to in-memory on open failure.
   - [src/app/recorder.rs](src/app/recorder.rs) saves CPU/RAM minute averages every 60 s on its own thread, in the window and in the `--tray` process, unless `paused`. `auto_pause` must not stop it, and `App::refresh` never writes the history. Rows are deleted only by `database::prune` with `prefs.retention`, which defaults to forever. Shortening it must keep the explicit confirmation. The indices of `history::RANGES` and `history::RETENTION` are persisted: append, never reorder. Settings keys are integers; `Preferences::load` must ignore out-of-range values and retain defaults (`start` is a stable `Page::id()`, `tray` ∈ `0..=2`, `rate` ∈ `0..3` for `[3000, 1000, 500]` ms, `ram_limit` ∈ `0..=50` where `0` = auto).
8. **Localization**: all user-facing strings use `tr(es, en)` or `trf!(es, en, ...)` with Spanish first and English second. Keep both languages concise and aligned.
9. **Graphics & theming**:
   - `clear_color` returns `[0., 0., 0., 0.]` for compositor transparency; `raw_input_hook` caps `max_texture_side` to `2048`.
   - Palette reads `<config_dir>/hypr/scheme/current.{lua,conf}` (`lua` when `hyprland.lua` exists), polled by mtime every 500 ms. Luminance threshold `3*r + 6*g + b > 1280` governs light/dark detection and accents.
   - Mode switches (`set_light`) and `prefs.palette` changes set `self.theme_pending = true` so the palette swap applies cleanly on the next frame; external scheme mtime changes reapply before rendering in `shell.rs`.
10. **Motion & layout**: respect `prefs.reduce` in animations and transitions; guard custom painters and virtualized rows with `ui.is_sizing_pass()` and `ui.is_rect_visible(r)`.
11. **Audio feedback** ([src/app/sound.rs](src/app/sound.rs)) is gated by `self.sound` (independent of `prefs.reduce`). Never call `sound::play` from an action: set `self.cue`, or let `Scene::cue` and `Preferences::cue` notice the change, so a frame makes one sound at most. Values that follow a drag stay silent. Playback spawns a detached thread piping synthesized 48 kHz stereo `s16le` PCM to `pw-play`, falling back to `paplay`. Errors must be ignored silently when neither is installed.

12. **Tray** ([src/app/tray.rs](src/app/tray.rs)): D-Bus callbacks run on other threads, so call `Item::speak()` before `tr`. Closing with `prefs.tray == 2` re-execs as `--tray`; only do it while a notification host is registered. Tests never start the tray.
    The resident process must stay cheap: no new periodic read there without measuring it.
    **Autostart** ([src/app/autostart.rs](src/app/autostart.rs)): the entry on disk is the only record, never a setting in SQLite. It requires `prefs.tray == 2`. Tests never write the real configuration folder.
13. **RAPL power** ([src/app/hardware/cpu.rs](src/app/hardware/cpu.rs)): elevation happens only after a click, through `pkexec chown` of the exact counters. Never widen the mode or persist the permission.
14. **Hidden GPU**: `App::gpu_visible()` decides whether `Page::Gpu` is reachable. `Page` numbers are persisted; append new pages instead of reordering.
15. **Shortcuts** ([src/app/shortcuts.rs](src/app/shortcuts.rs)): every global key goes through `ACTIONS` and `prefs.shortcuts`. Never call `consume_key` for a new global action or print a fixed combination in the UI: use `Shortcuts::hint` or `caps`. Action names are SQLite keys.
16. **Generated palette**: `palette == MATERIAL` (`1000`) resolves from the thread-local installed by `Studio::install`. Variant order is persisted. The wallpaper watcher runs on its own thread and only while the palette or its page needs it.
17. **Network requests**: only [src/app/updates.rs](src/app/updates.rs) talks to a server, after a click or with `prefs.check_updates` (off by default). Diagnostics must not include the host name, user name or paths.
18. **Gauge motion**: use `shapes::settle`, not `animate_value_with_time`, for values that change with every sample.
19. **Applications** ([src/app/apps.rs](src/app/apps.rs)): read launchers and the pacman, dpkg and Snap data as files, run only `rpm -qa` and `flatpak list`, and never execute a launcher. A size nobody reports is unknown, never `0 B`. Scan on a worker, and rescan only while `Page::Apps` is visible and something changed.
20. **Pointer frames**: `raw_input_hook` in [src/app/shell.rs](src/app/shell.rs) draws at 30 fps unless there was a click, key or scroll in the last 1.5 s. The patched eframe then skips the frames that look the same. Anything drawn from a clock or a random value in every frame defeats it: painters must give the same shapes for the same state.
21. **GPU memory**: `main` asks wgpu for `MemoryHints::MemoryUsage`. `PSS` does not show this memory. Read `drm-resident-*` in `/proc/PID/fdinfo` instead.

## Pitfalls

- **Software Vulkan is rejected**: `pick_card` in `src/main.rs` skips `DeviceType::Cpu` adapters because llvmpipe under Vulkan costs several times more than OpenGL. With no other card, startup takes the fallback below.
- **Vulkan fallback re-execs the process**: `winit` allows only one event loop per process, so on `eframe::Error::Wgpu(_)` when `SYSDASH_OPENGL` is unset, `main()` calls `Command::exec()` on `current_exe()` with `SYSDASH_OPENGL=1`. Preserve CLI argument forwarding and avoid infinite exec loops.
- **Thread-local state in tests**: three modules use `thread_local!`—[src/app/palette.rs](src/app/palette.rs) (`ACTIVE_PALETTE`), [src/app/settings/preferences.rs](src/app/settings/preferences.rs) (`PREFS`, `PAUSED`), and [src/app/settings/timeline.rs](src/app/settings/timeline.rs) (`TIMES`). Restore or reset thread-local state if a unit test mutates it (see `accents_respond_to_scheme_brightness`).
- **Linux `/proc/{pid}/stat` parsing**: executable names in field 2 can contain spaces and `)`. Always slice after `rposition(b')')` before indexing fields (see `thread_count` in [src/app/sensors.rs](src/app/sensors.rs)).
- **`Ink` radial theme reveal** ([src/app/theme.rs](src/app/theme.rs)): a palette switch can repack the font atlas. `Ink::on_end_pass` must re-layout cached `galley.job` entries rather than reusing previous frames' texture coordinates.
- **Coordinate-coupled UI tests**: `settings::tests::minimum_window_supports_clicks_on_all_sections` ([src/app/settings.rs](src/app/settings.rs)), `feedback::tests::repeated_navigation_in_both_directions` ([src/app/feedback.rs](src/app/feedback.rs)), and `liquid::tests::logo_expands_and_only_the_extended_button_collapses` ([src/app/liquid.rs](src/app/liquid.rs)) drive fixed pointer coordinates. Layout changes to the sidebar or settings modal can break them.
- **Compact/minimum breakpoints**: sidebar auto-collapses when `size.x < 960. || size.y < 570.` ([src/app/liquid.rs](src/app/liquid.rs)), Overview charts stack below `690.` width, and the window minimum is `760×600`.
- **UI API version**: the repo targets `eframe`/`egui` `0.37` (e.g., `ctx.run_ui`, `egui::Panel::left`, `egui::IdSalt::new`, `egui::Id::unique`, `ui.scope_id()`) and Rust edition `2024` (let-chains are used). Do not downgrade patterns to older `egui` APIs.

## Release Separation

- Follow [docs/releasing.md](docs/releasing.md) for release cuts and version bumps.
- Keep normal code and docs changes **separate** from `PKGBUILD` updates (`pkgver`, `pkgrel`, `_commit`, `sha256sums`). Do not bump `PKGBUILD` or `Cargo.toml` versions during feature or refactor work, and preserve `options=('!lto')` and `cargo build --release --locked` in `PKGBUILD`.
- Do not confuse `./install-local.sh` (user-local developer install) with an Arch package release.
- Never commit or push unless explicitly requested.

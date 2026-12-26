# Contributing

This guide covers day-to-day development, checks, conventions, and troubleshooting for **SysDash** (`sys-dashboard` `1.6.0`, window title `Sys Dashboard`). For architecture, data flow, invariants, and extension recipes, see [docs/architecture.md](docs/architecture.md). For release cutting and AUR packaging, see [docs/releasing.md](docs/releasing.md).

## Requirements

- **Rust 1.95+ and Cargo** (edition `2024`). `Cargo.toml` does not declare `rust-version`, but the locked dependencies (`eframe`/`egui` `0.37.0`, `sysinfo` `0.40.4`) require `rustc` 1.95 or newer.
- **Linux** with Wayland or X11 and Vulkan or OpenGL.
- **Native libraries** (matching `PKGBUILD`):
  - Runtime: `gcc-libs`, `libglvnd`, `libx11`, `libxcb`, `libxkbcommon`, `wayland`.
  - Build: `pkgconf`, `wayland-protocols`.
- **Optional runtime CLI tools**:
  - `ip` (`iproute2`) for listing global IPv4 interface addresses.
  - `ping` (`iputils`) for latency and jitter probes to `1.1.1.1`.
  - `pw-play` (PipeWire) or `paplay` (PulseAudio) for UI sound cues.

No Node.js, Electron, or local web server is used.

## Local Build & Run

```sh
# Debug build and run
cargo run --locked

# Release build and run
cargo run --release --locked

# Force OpenGL (Glow) instead of Vulkan (wgpu)
SYSDASH_OPENGL=1 cargo run --release --locked
```

To install or refresh a user-local binary, icons, and desktop entry:

```sh
./install-local.sh
```

`install-local.sh` runs `cargo build --locked --release`, atomically installs `${CARGO_TARGET_DIR:-target}/release/sys-dashboard` to `~/.local/lib/sys-dashboard/sys-dashboard`, copies `assets/hicolor/*` into `${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/`, writes `${XDG_DATA_HOME:-$HOME/.local/share}/applications/sys-dashboard.desktop` (which shadows any system-wide desktop entry), and runs `gtk-update-icon-cache` and `update-desktop-database` if installed.

## Development Checks

The repository has no CI workflows; run these locally before submitting changes:

```sh
cargo fmt --check
cargo clippy --locked --all-targets
cargo test --locked
```

- Keep `--locked` so checks verify against the committed `Cargo.lock`. Update `Cargo.lock` intentionally when modifying `Cargo.toml`.
- Unit tests live alongside the code in `#[cfg(test)]` modules.
- Under `#[cfg(test)]`, `database::connect()` uses in-memory SQLite instead of touching the user's database file.

| Module | What is tested |
| --- | --- |
| `src/app/sampling.rs` | Process identity tracking, privacy mode clearing `command`, lazy thread reads, stale PID history pruning |
| `src/app/processes.rs` | Safe `ProcessScale` bounds on an empty process list |
| `src/app/hardware/` | Energy counter wraparound, battery firmware variants, hybrid and multi-socket core mapping, integrated/dedicated GPU classification, sleeping cards, `nvidia-smi` parsing, memory parts adding up, release files |
| `src/app/recorder.rs`, `src/app/database.rs` | Retention, one row per minute, migration of older histories |
| `src/app/autostart.rs` | Unit and desktop entry, and the way back to the program |
| `src/app/tray.rs` | Icon pixels for load and pause, menu language and actions |
| `src/app/material.rs` | Contrast of the nine variants, reference scheme, colors read from an image |
| `src/app/shortcuts.rs` | Storage, swaps, exact dispatch and recording |
| `src/app/updates.rs` | AUR answers, version order and issue links |
| `src/app/settings/glyphs.rs` | Animated icons stay inside their box |
| `src/app/shapes.rs` | Liquid bounds, wave limits, gauge easing that comes to rest |
| `src/app/views/memory.rs` | `memory_bounds` floor/ceiling invariants without flat scales |
| `src/app/charts.rs` | Chart mesh validity and finite coordinates for 0, 1, 60, and 120 samples |
| `src/app/clock.rs` | Rolling digit rendering across midnight transition |
| `src/app/settings/gallery.rs` | Ink coverage, bounds and direction on entry and exit |
| `src/app/catalog.rs` | Contrast and distinct chart colors in both modes for all 20 themes |
| `src/app/palette.rs` | Heat-ramp endpoints/midpoint and accent adaptation to background brightness |
| `src/app/theme.rs` | `Palette::for_mode` inversion and non-overlapping radial reveal partitioning |
| `src/app/liquid.rs` | Compact window detection, frame contour monotonicity/bounds, damped spring dynamics, logo/collapse hit tests |
| `src/app/feedback.rs` | Repeated navigation across all pages, spring endpoints, audio cue amplitude/length, toggle knob squash geometry |
| `src/app/settings.rs` | Click-through test across all six settings tabs and their pages at the minimum `760×600` window size |
| `src/app/settings/preferences.rs` | SQLite round-trip and rejection of out-of-range values |
| `src/app/settings/timeline.rs` | Live chart span and proportional spacing across refresh-rate changes |

## Manual Smoke Checklist

When changing UI, rendering, or platform interactions, verify manually:

- Resize down to `760×600` and above `960×570` (sidebar auto-collapse/expand, stacked Overview charts below `690` width, 2×2 summary cards below `740` width).
- Switch across every page, including GPU after revealing it and open/close the process detail drawer (`Esc`, `×`, or backdrop click).
- Open/close Settings (`Ctrl + ,`, `Esc`, `Done`, or backdrop click) and toggle Spanish/English.
- In Settings → General → Keyboard shortcuts, record a free key, a taken one and a bare letter. Remove one with `Del`.
- In Appearance → Active palette → Material You, drag the hue, pick a wallpaper color and change the wallpaper.
- In Settings → About, check for updates with and without network, and copy the diagnostics.
- Toggle dark/light mode from the sidebar button (radial reveal) and from Settings → Appearance.
- Press `Ctrl + P` to pause/resume sampling (clock keeps wall time without digit roll; kill button disables).
- Toggle **Hide arguments** and **Read-only** in Settings → Processes and verify command hiding and action lockout.
- Test `SYSDASH_OPENGL=1` if touching `src/main.rs`, `src/app/theme.rs`, `src/app/liquid.rs`, or custom `egui::Mesh` rendering.

## Code Conventions

- **Structure**: Single binary crate (`src/main.rs`, `src/app.rs`, and focused modules under `src/app/`). Prefer `pub(super)` / `pub(crate)` visibility matching neighboring modules.
- **Bilingual copy**: Route every user-facing string through `tr(es, en)` or `trf!(es, en, ...)` (defined at the top of `src/app.rs`), Spanish literal first, English second.
- **Motion & safety flags**: Respect `settings::current().reduce` in new animations, `settings::current().private` for process commands, and `readonly` / `suspended` for destructive actions.
- **Non-blocking UI**: Do not run periodic blocking subprocesses, audio playback, or network I/O on the UI thread. Follow `src/app/network_probe.rs` or `src/app/feedback.rs`.
- **Tests**: Place new unit tests in the module they verify. Note that `src/app/settings.rs`, `src/app/feedback.rs`, and `src/app/liquid.rs` contain fixed pointer-coordinate UI tests; update those coordinates if you reposition controls or change sidebar/header geometry.
- **Ignored files**: `*.sqlite`, `dist/`, and `target/` are gitignored—never commit local database files or build artifacts.

## Where to Start

| Task | Start in |
| --- | --- |
| Window creation, GPU/OpenGL fallback | `src/main.rs` |
| Shared `App` state, `tr`/`trf!`, font setup | `src/app.rs` |
| Frame loop, shortcuts, page dispatch | `src/app/shell.rs` |
| Sampling loop and per-process history | `src/app/sampling.rs`, `src/app/sensors.rs`, `src/app/network_probe.rs` |
| Temperature, power, GPU, battery and system details | `src/app/hardware/` |
| Keyboard shortcuts | `src/app/shortcuts.rs`, `src/app/settings/keyboard.rs` |
| Generated palettes and wallpaper | `src/app/material.rs`, `src/app/settings/material.rs` |
| Update check, links and diagnostics | `src/app/updates.rs`, `src/app/settings/about.rs` |
| Notification icon and resident mode | `src/app/tray.rs` |
| Background history and start at login | `src/app/recorder.rs`, `src/app/autostart.rs` |
| SQLite schema and persistence | `src/app/database.rs` |
| Settings modal, tabs, prefs, timeline | `src/app/settings.rs`, `src/app/settings/` |
| Overview and hardware pages | `src/app/dashboard.rs`, `src/app/views.rs`, `src/app/views/` |
| Process table and detail drawer | `src/app/processes.rs`, `src/app/drawer.rs` |
| Charts, widgets, clock, icons, formatting | `src/app/charts.rs`, `src/app/widgets.rs`, `src/app/clock.rs`, `src/app/icons.rs`, `src/app/format.rs` |
| Theme, Caelestia palette, motion, sound | `src/app/palette.rs`, `src/app/theme.rs`, `src/app/liquid.rs`, `src/app/feedback.rs`, `src/app/sound.rs` |

## Troubleshooting

- **`rustc 1.94.x is not supported ... requires rustc 1.95`**: Upgrade your default toolchain (`rustup update stable`) or invoke a newer installed toolchain with `cargo +<toolchain> test --locked`.
- **Vulkan/wgpu startup error**: `src/main.rs` re-execs once with `SYSDASH_OPENGL=1` on `eframe::Error::Wgpu(_)`. To skip Vulkan directly, launch with `SYSDASH_OPENGL=1 sys-dashboard`. GPU selection defaults to `wgpu::PowerPreference::LowPower` and respects `WGPU_POWER_PREF`.
- **Ping/jitter shows `N/A` or no IPv4 interfaces appear**: Confirm `ping` and `ip` are on `PATH`, and test `ping -n -c 2 -W 1 1.1.1.1` and `ip -o -4 addr show scope global`.
- **No sound cues**: Confirm the sidebar/settings sound toggle is enabled and either `pw-play` or `paplay` is on `PATH`. Playback errors are ignored silently on the worker thread.
- **There is no GPU section**: only integrated graphics were detected. Use the button at the end of the CPU page or Settings → Hardware.
- **CPU power shows a lock**: Linux keeps `/sys/class/powercap/*/energy_uj` for root. Press the lock to grant your user access until the next reboot. It needs `pkexec` and a running polkit agent.
- **The notification icon does not appear**: the panel must implement `org.kde.StatusNotifierWatcher`. Check it with `busctl --user list | grep StatusNotifier`. GNOME needs an extension.
- **No battery card on Overview**: No entry in `/sys/class/power_supply/*` reports `type` as `Battery`; the fourth Overview card intentionally shows process count instead.
- **Caelestia palette changes do not apply**: Check that **Active palette** in Settings → Appearance is set to **Caelestia** (`prefs.palette == 0`). SysDash watches `<config_dir>/hypr/scheme/current.lua` (when `hyprland.lua` exists) or `current.conf` every 500 ms and requires 6-digit hex `surface`, `onSurface`, and `primary` keys.
- **SQLite error shown on Overview**: If opening `<data_local_dir>/sys-dashboard/database.sqlite` fails at startup, SysDash falls back to in-memory SQLite without failing startup; later write failures populate `app.error` and display at the bottom of Overview.
- **User install ignores system package updates**: `./install-local.sh` writes `${XDG_DATA_HOME:-$HOME/.local/share}/applications/sys-dashboard.desktop`, which takes precedence over `/usr/share/applications/sys-dashboard.desktop`.

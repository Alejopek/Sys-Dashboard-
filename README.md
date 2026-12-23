# SysDash

A native Linux desktop system monitor written in Rust with a Material You-inspired fluid glass interface. It supports light and dark modes, English and Spanish UI, and colors from Caelestia, your wallpaper or 20 built-in themes.

Open **Settings → Appearance → Active palette** to preview 20 themes in light or dark mode. Your choice is saved locally. Choose **Caelestia** to follow the system scheme automatically, or **SysDash** for the original colors. **Material You** generates a palette from your wallpaper or a color you pick, with the nine schemes of [matugen](https://github.com/InioX/matugen). It uses the same color engine, so matugen does not need to be installed. Caelestia uses SysDash colors when the scheme is unavailable.

The catalog adapts colors from [Tinted Theming](https://github.com/tinted-theming/schemes), GNOME Adwaita and KDE Breeze. Dracula and Monokai include custom light variants.

![SysDash overview](./screenshots/dashboard.png)

## Installation

### Arch Linux (AUR)

Install the [sys-dashboard](https://aur.archlinux.org/packages/sys-dashboard) package:

```sh
yay -S sys-dashboard
```

### From source

Requires recent stable Rust (1.95+) and Wayland or X11 with Vulkan or OpenGL.

```sh
git clone https://github.com/Alejopek/Sys-Dashboard-.git
cd Sys-Dashboard-
./install-local.sh
```

To run directly without installing, use `cargo run --release --locked`.

### Launching

Open **Sys Dashboard** from your application launcher, run `sys-dashboard` (AUR), or run `~/.local/lib/sys-dashboard/sys-dashboard` (local install). Vulkan is preferred with automatic OpenGL fallback; set `SYSDASH_OPENGL=1` to force OpenGL.

## Features

- **Overview**: Live CPU chart, persistent per-minute CPU/RAM history, clock, battery (when present), and top processes.
- **CPU**: Usage, clock and temperature of each core, load averages, and package power in watts after you allow it.
- **GPU**: Activity, clock, temperature, power and VRAM of each card. Integrated graphics stay hidden until you ask for them.
- **System**: Distribution and hardware details, uptime, and battery draw, health and remaining time.
- **Notification icon**: Live CPU ring and RAM level, quick actions, and an optional mode that keeps only the icon after you close the window.
- **Memory and disks**: RAM and swap charts, what fills the memory, and writable and read-only mounts.
- **Network**: Live throughput, ping and jitter to `1.1.1.1`, cumulative totals, and click-to-copy IPv4 addresses.
- **Processes**: Search, sort, detail drawer with I/O and history, privacy mode, and guarded termination.

## Notes

- **Shortcuts**: `Ctrl + ,` toggles Settings, `Ctrl + P` pauses sampling, `Ctrl + F` searches processes and `Ctrl + 1` to `7` change page. Change any of them in **Settings → General → Keyboard shortcuts**. `Esc` closes the active drawer or dialog.
- **Updates**: **Settings → About** compares your version with the AUR when you press the button. Checking on startup is optional and off by default. The same page links to the source, the changes and a prefilled bug report.
- **Defaults**: new installations start in English with a solid background. Saved preferences are kept.
- **Optional tools**: `pw-play` or `paplay` for interface sounds; `ip` and `ping` for interface listing and latency checks; `curl` for the update check; `xdg-open` for links.
- **Data path**: Preferences and history are saved to `~/.local/share/sys-dashboard/database.sqlite` (respects `$XDG_DATA_HOME`).

## Contributing and License

See [CONTRIBUTING.md](./CONTRIBUTING.md) for contribution guidelines. Licensed under the [ISC License](./LICENSE).

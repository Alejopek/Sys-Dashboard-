# SysDash

A fast, native system monitor for Linux. See what your computer is doing, from each CPU core to each process, in a fluid glass interface that follows your colors. No Electron, no browser, no web server.

![SysDash overview](./screenshots/dashboard.png)

## What you get

- **Overview**: CPU and RAM from the last minute to the last 30 days on one chart, plus battery, clock and the busiest processes.
- **CPU**: usage, clock and temperature of every core, load averages and package power in watts once you allow it.
- **GPU**: activity, clock, temperature, power and VRAM of each card. Integrated graphics stay hidden until you ask for them.
- **Memory and disks**: RAM and swap charts, what fills the memory, and your mounts.
- **Network**: live throughput, ping and jitter to `1.1.1.1`, totals and click-to-copy IPv4 addresses.
- **System**: distribution and hardware details, uptime, and battery draw, health and remaining time.
- **Processes**: group by application, search, sort, inspect, and end processes with a confirmation step.
- **Applications**: everything you have installed, in folders by kind that fill up with the space they take. Search by name or by purpose, and see what is running and how much it uses.
- **Notification icon**: live CPU ring and RAM level, with the option to stay there after you close the window or to start with your session. It keeps recording with about 7 MB of memory.

![Installed applications in folders by kind](./screenshots/applications.png)

## Make it yours

- **Colors**: generate a Material You palette from your wallpaper or a color you pick, follow Caelestia, or choose one of 20 built-in themes. Light and dark, under **Settings → Appearance**.
- **Language and clock**: English or Spanish, 12 or 24 hours, with optional seconds.
- **Shortcuts**: record your own under **Settings → General → Keyboard shortcuts**.
- **Privacy**: hide command-line arguments, or switch to read-only so nothing can be ended.
- **History**: recorded every minute, even while the window is hidden. Choose how long measurements are kept, from one day to forever, under **Settings → Monitor**.
- **Calm**: reduce motion, mute sounds, and pause sampling when the window is not focused.

## Install

### Arch Linux (AUR)

```sh
yay -S sys-dashboard-bin   # prebuilt, ready in seconds
yay -S sys-dashboard       # or build it from source
```

### Other distributions

Download the AppImage from the [latest release](https://github.com/Alejopek/Sys-Dashboard-/releases/latest), then:

```sh
chmod +x SysDash-*-x86_64.AppImage
./SysDash-*-x86_64.AppImage
```

It needs x86_64, glibc 2.34 or newer, Wayland or X11, and Vulkan or OpenGL drivers.

## Using it

Open **Sys Dashboard** from your application launcher.

| Shortcut | Action |
| --- | --- |
| `Ctrl + 1` to `8` | Change page (up to `7` while the GPU page is hidden) |
| `Ctrl + F` | Search processes or applications |
| `Ctrl + P` | Pause sampling |
| `Ctrl + ,` | Open settings |
| `Esc` | Close the panel or dialog |

SysDash only goes online to compare your version with the AUR, when you press the button in **Settings → About** or if you turn on the startup check. While the Network page is open it also pings `1.1.1.1`.

## Good to know

- **Optional tools**: `ip` and `ping` (network page), `pw-play` or `paplay` (sounds), `curl` (update check), `xdg-open` (links), `flatpak` (Flatpak applications).
- **Applications page**: sizes, versions and terminal programs come from pacman, dpkg, RPM, Snap and Flatpak. With any other package manager the page lists launchers only.
- **Your data** stays in `~/.local/share/sys-dashboard/database.sqlite` (respects `$XDG_DATA_HOME`).
- **Graphics trouble?** SysDash uses OpenGL by itself when there is no graphics card with Vulkan. Set `SYSDASH_OPENGL=1` to force it.

## Build from source

Requires Rust 1.95 or newer.

```sh
git clone https://github.com/Alejopek/Sys-Dashboard-.git
cd Sys-Dashboard-
./install-local.sh            # install for your user
cargo run --release --locked  # or just run it
```

The local install lives in `~/.local/lib/sys-dashboard/` and its launcher takes priority over a system package.

## Contributing and License

See [CONTRIBUTING.md](./CONTRIBUTING.md) for contribution guidelines. Licensed under the [ISC License](./LICENSE).

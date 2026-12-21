<div align="center">

<img src="assets/icon-on.svg" alt="CPS Limiter" width="128" />

# CPS Limiter

A small Linux and Windows 11 app that caps your mouse clicks per second, with a Discord-style window and a tray icon.

<a href="https://github.com/kuraiwtf/cps-limiter/releases/latest"><img src="https://img.shields.io/github/v/release/kuraiwtf/cps-limiter?style=for-the-badge&label=version&color=5865F2&labelColor=18181B" alt="Latest version" /></a>
<a href="https://github.com/kuraiwtf/cps-limiter/commits/main"><img src="https://img.shields.io/github/commit-activity/t/kuraiwtf/cps-limiter?style=for-the-badge&label=commits&color=5865F2&labelColor=18181B" alt="Commits" /></a>
<a href="https://github.com/kuraiwtf/cps-limiter/graphs/contributors"><img src="https://img.shields.io/github/contributors/kuraiwtf/cps-limiter?style=for-the-badge&color=5865F2&labelColor=18181B" alt="Contributors" /></a>
<a href="https://github.com/kuraiwtf/cps-limiter/stargazers"><img src="https://img.shields.io/github/stars/kuraiwtf/cps-limiter?style=for-the-badge&color=5865F2&labelColor=18181B" alt="Stars" /></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-5865F2?style=for-the-badge&labelColor=18181B" alt="MIT" /></a>
<br/>
<img src="https://img.shields.io/badge/Rust-CE412B?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
<img src="https://img.shields.io/badge/Linux-FCC624?style=for-the-badge&logo=linux&logoColor=black" alt="Linux" />
<img src="https://img.shields.io/badge/Windows_11-0078D4?style=for-the-badge&logo=windows11&logoColor=white" alt="Windows 11" />
<img src="https://img.shields.io/badge/Wayland_%26_X11-5865F2?style=for-the-badge&labelColor=18181B" alt="Wayland and X11" />
<img src="https://img.shields.io/badge/iced_0.14-5865F2?style=for-the-badge&labelColor=18181B" alt="iced 0.14" />

<br/>

<img src=".github/assets/screenshot.png" alt="CPS Limiter window" width="640" />

</div>

---

Clicks above the limit are dropped before any application sees them. It works below the desktop (at the input device level on Linux, through a system-wide mouse hook on Windows), so it doesn't depend on the game. The interface is in French.

## What's inside

- **Separate limits**: left and right click each have their own threshold, from 1 to 30 CPS, and can be turned off individually.
- **Strict cap**: never more than the limit over any sliding second, with drops spread out instead of bunched at the end.
- **Live counters**: clicks received, sent and blocked over the last second.
- **Tray icon**: closing the window keeps the app running.
- **Autostart**: optional, starts straight in the tray.
- **Hotplug**: mice plugged in later are picked up automatically.

## How it works

```mermaid
flowchart LR
    M([Mouse]) -->|evdev, exclusive grab| L[CPS Limiter]
    L -->|uinput| V[Virtual mouse]
    V --> D([Desktop and games])
    L -.->|over the limit| X[Dropped]

    style L fill:#5865F2,stroke:#5865F2,color:#fff
    style V fill:#5865F2,stroke:#5865F2,color:#fff
    style X fill:#F23F43,stroke:#F23F43,color:#fff
```

The virtual mouse keeps the name and IDs of the real one, so per-device speed and acceleration settings should carry over. Turning the limiter off or quitting gives the real mouse back to the system.

On Windows, a low-level mouse hook (`WH_MOUSE_LL`) sees every click before it is dispatched and swallows the ones over the limit. No driver is installed and no administrator rights are needed; the hook is removed as soon as the limiter is turned off or the app quits.

| Module | What it is |
| --- | --- |
| `limiter` | The limiting algorithm, independent of the hardware. |
| `ui`, `style` | The window and its theme. |
| `config` | Settings, stored in `~/.config/cps-limiter/config.toml` (`%APPDATA%\cps-limiter\config.toml` on Windows). |
| `linux/`, `windows/` | Per-platform `engine` (mouse capture and filtering), `tray` (tray icon and menu) and `platform` (single instance, autostart, udev rule). |

## Installing

### Windows 11

Two versions are available in the [latest release](https://github.com/kuraiwtf/cps-limiter/releases/latest); neither needs administrator rights:

- **Installer**: run `cps-limiter-<version>-x86_64-windows-setup.exe`. It installs the app for the current user, with a Start menu shortcut and an uninstaller. To update, quit the app from the tray and run the newer installer.
- **Portable**: download `cps-limiter-<version>-x86_64-windows-portable.exe`, put it anywhere and run it. Nothing to extract or install.

Both keep their settings in `%APPDATA%\cps-limiter`. The files aren't signed, so SmartScreen may ask for confirmation on first launch ("More info", then "Run anyway").

### Linux

Download `cps-limiter-<version>-x86_64-linux.tar.gz` from the [latest release](https://github.com/kuraiwtf/cps-limiter/releases/latest), then extract it to `~/.local`, no root needed:

```sh
mkdir -p ~/.local
tar -xzf cps-limiter-*-x86_64-linux.tar.gz -C ~/.local --strip-components=1
```

`~/.local/bin` must be in your `PATH` for the application menu entry to work. The binary requires glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40...); on older systems, [build it from source](#building).

## Usage

The limiter is off on first launch. Turn it on from the window or the tray.

| Action | Effect |
| --- | --- |
| Click the tray icon | Open the window |
| Middle-click the tray icon | Turn the limiter on or off |
| `cps-limiter --hidden` | Start in the tray, without a window |

On Windows, the tray icon may land in the hidden icons overflow (`^`); drag it onto the taskbar to keep it visible. Autostart adds an entry to `HKCU\...\CurrentVersion\Run`, which shows up in Task Manager's startup apps.

> [!NOTE]
> On Linux, the app needs access to the mouse and to `/dev/uinput`. If the system denies it, an "Autoriser" button installs [a udev rule](packaging/70-cps-limiter.rules) through polkit.

## Building

Requires a recent stable Rust toolchain.

```sh
./install.sh            # Linux: build and install to ~/.local, no root needed
cargo run --release     # or run it directly (Linux or Windows)
```

On Windows, the MSVC toolchain is needed (Visual Studio Build Tools with the "Desktop development with C++" workload); the executable ends up in `target\release\cps-limiter.exe`.

Tests:

```sh
cargo test
cargo test -- --ignored   # Linux only: end to end, on an isolated virtual mouse
```

## Limitations

- Touchpads and virtual mice (created by remapping tools, for example) are not limited. On Windows, clicks injected by software (macros, autoclickers) are not limited either.
- On Windows, clicks aimed at a window running as administrator are not seen by the hook; run CPS Limiter as administrator too if a game needs it.
- GNOME needs the AppIndicator extension to show the tray icon. Without a tray, closing the window quits the app.

## Contributors

<a href="https://github.com/kuraiwtf/cps-limiter/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=kuraiwtf/cps-limiter" alt="Contributors" />
</a>

## Star history

<a href="https://star-history.com/#kuraiwtf/cps-limiter&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=kuraiwtf/cps-limiter&type=Date&theme=dark" />
    <img src="https://api.star-history.com/svg?repos=kuraiwtf/cps-limiter&type=Date" alt="Star history" width="600" />
  </picture>
</a>

## License

[MIT](LICENSE).

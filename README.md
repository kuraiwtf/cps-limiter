<div align="center">

<img src="assets/icon-on.svg" alt="CPS Limiter" width="128" />

# CPS Limiter

A small Linux app that caps your mouse clicks per second, with a Discord-style window and a tray icon.

<a href="https://github.com/kuraiwtf/cps-limiter/releases/latest"><img src="https://img.shields.io/github/v/release/kuraiwtf/cps-limiter?style=for-the-badge&label=version&color=5865F2&labelColor=18181B" alt="Latest version" /></a>
<a href="https://github.com/kuraiwtf/cps-limiter/commits/main"><img src="https://img.shields.io/github/commit-activity/t/kuraiwtf/cps-limiter?style=for-the-badge&label=commits&color=5865F2&labelColor=18181B" alt="Commits" /></a>
<a href="https://github.com/kuraiwtf/cps-limiter/graphs/contributors"><img src="https://img.shields.io/github/contributors/kuraiwtf/cps-limiter?style=for-the-badge&color=5865F2&labelColor=18181B" alt="Contributors" /></a>
<a href="https://github.com/kuraiwtf/cps-limiter/stargazers"><img src="https://img.shields.io/github/stars/kuraiwtf/cps-limiter?style=for-the-badge&color=5865F2&labelColor=18181B" alt="Stars" /></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-5865F2?style=for-the-badge&labelColor=18181B" alt="MIT" /></a>
<br/>
<img src="https://img.shields.io/badge/Rust-CE412B?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
<img src="https://img.shields.io/badge/Linux-FCC624?style=for-the-badge&logo=linux&logoColor=black" alt="Linux" />
<img src="https://img.shields.io/badge/Wayland_%26_X11-5865F2?style=for-the-badge&labelColor=18181B" alt="Wayland and X11" />
<img src="https://img.shields.io/badge/iced_0.14-5865F2?style=for-the-badge&labelColor=18181B" alt="iced 0.14" />

<br/>

<img src=".github/assets/screenshot.png" alt="CPS Limiter window" width="640" />

</div>

---

Clicks above the limit are dropped before any application sees them. It works at the input device level, so it doesn't depend on the desktop or the game. The interface is in French.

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

| Module | What it is |
| --- | --- |
| `limiter` | The limiting algorithm, independent of the hardware. |
| `engine` | Mouse detection, capture and filtered output. |
| `ui`, `style` | The window and its theme. |
| `tray` | Tray icon and menu. |
| `platform` | Single instance, autostart and udev rule installation. |
| `config` | Settings, stored in `~/.config/cps-limiter/config.toml`. |

## Installing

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

> [!NOTE]
> The app needs access to the mouse and to `/dev/uinput`. If the system denies it, an "Autoriser" button installs [a udev rule](packaging/70-cps-limiter.rules) through polkit.

## Building

Requires a recent stable Rust toolchain.

```sh
./install.sh            # build and install to ~/.local, no root needed
cargo run --release     # or run it directly
```

Tests:

```sh
cargo test
cargo test -- --ignored   # end to end, on an isolated virtual mouse
```

## Limitations

- Touchpads and virtual mice (created by remapping tools, for example) are not limited.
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

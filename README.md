<div align="center">

# Ichigo

**A Linux launcher for anime games, distributed as a Flatpak and built with Rust, GTK 4 and libadwaita.**

[![Please do not theme this app](https://stopthemingmy.app/badge.svg)](https://stopthemingmy.app) 

![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg) ![Rust](https://img.shields.io/badge/Rust-stable-orange?logo=rust) ![GTK](https://img.shields.io/badge/GTK-4-4a86cf?logo=gtk)

</div>

> [!IMPORTANT]
> **AI-assisted project.** AI tools helped develop features, write documentation and optimize code. Please review the source code, and report any problems through the issue tracker.

Ichigo is an independent Linux desktop application. It helps you install, manage and launch anime games. It runs them through Proton-based compatibility runners and gives each game its own settings.

[![Architecture diagram](https://gitdiagram.com/diagram-badge.svg)](https://gitdiagram.com/fragolateam/ichigo?utm_source=readme&utm_medium=badge)

Current release: **1.0.0**

## Quick start

Ichigo is for Linux players who want one app to install and run supported anime games. To try it with the Flatpak bundle:

1. Download `ichigo.flatpak` from the [release page](https://github.com/FragolaTeam/Ichigo/releases). To build it yourself, follow [Building the Flatpak bundle](build-aux/README.md#distributable-bundle-flatpak).
2. Install it:

   ```sh
   flatpak install --user ./ichigo.flatpak
   ```

3. Start it:

   ```sh
   flatpak run io.github.FragolaTeam.Ichigo
   ```

4. Open the store, pick a game and install it.
5. If a game needs a different compatibility runner, change it in the game's settings.

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/game-main-page.png" alt="Game page"><br>
      <sub>Game page</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/store-page.png" alt="Store"><br>
      <sub>Store</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/game-settings.png" alt="Game settings"><br>
      <sub>Game settings</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/runners-page.png" alt="Runners"><br>
      <sub>Compatibility runners</sub>
    </td>
  </tr>
</table>

## Features

- **Game library and store:** browse and manage supported games.
- **Installation and maintenance:** install, update and repair game files.
- **Compatibility runners:** manage supported Proton-based runners.
- **Per-game settings:** configure runners, GameMode, DXVK HUD, FSR, native Wayland, Gamescope, MangoHud, environment variables (paste `A=1 B=2` or Steam-style `A=1;B=2 %command%` into the variable box and it becomes one row per variable) and launch options.
- **Launch management:** configure window behavior and game execution.
- **Wish history export:** in a game's General settings, copy the link of your Genshin Impact, Honkai: Star Rail or Zenless Zone Zero history so you can import it into a wish tracker. The game only creates the link after you open its history in game; Ichigo explains this when the link is not there yet.
- **GNOME integration:** GTK 4, libadwaita, desktop entries and application metadata.
- **Localization:** translations powered by Project Fluent, with English as the fallback.

## Supported games

The built-in catalog currently includes:

| Game | Developer | Publisher |
| --- | --- | --- |
| [Genshin Impact](https://genshin.hoyoverse.com/) | miHoYo | HoYoverse |
| [Honkai: Star Rail](https://hsr.hoyoverse.com/) | miHoYo | HoYoverse |
| [Zenless Zone Zero](https://zenless.hoyoverse.com/) | miHoYo | HoYoverse |
| [Honkai Impact 3rd](https://honkaiimpact3.hoyoverse.com/) | miHoYo | HoYoverse |
| [Petit Planet](https://planet.hoyoverse.com/home) | miHoYo | HoYoverse |
| [Wuthering Waves](https://wutheringwaves.kurogames.com/) | Kuro Games | Kuro Games |

Whether a game works can depend on the game itself, the runner, your graphics stack and upstream changes. Ichigo is not a publisher-provided launcher.

## Compatibility runners

A *runner* is a Proton-based tool that lets Windows games run on Linux. Ichigo currently offers these runner providers:

| Provider in Ichigo | Upstream source |
| --- | --- |
| DWProton | [dawn-winery/dwproton](https://dawn.wine/dawn-winery/dwproton) |
| CachyOS Proton | [CachyOS/proton-cachyos](https://github.com/CachyOS/proton-cachyos) |
| Proton Wineland | [nanomatters/proton-cachyos](https://github.com/nanomatters/proton-cachyos) |
| GE-Proton | [GloriousEggroll/proton-ge-custom](https://github.com/GloriousEggroll/proton-ge-custom) |

Runners are third-party projects with their own licenses and terms. For release notes, compatibility information and support, see each upstream repository.

## Installation

The current Flatpak release is distributed as `ichigo.flatpak`. Download it from the [release page](https://github.com/FragolaTeam/Ichigo/releases), then install and start it like this:

```sh
flatpak install --user ./ichigo.flatpak
flatpak run io.github.FragolaTeam.Ichigo
```

Releases also carry `ichigo-linux-x86_64.tar.zst` for extra-data packaging, see [docs/PACKAGING.md](docs/PACKAGING.md). To build the bundle yourself, see [Building the Flatpak bundle](build-aux/README.md#distributable-bundle-flatpak).

### Flatpak sandbox

The Flatpak build runs games **only inside its own sandbox**; nothing is started on the host system.

gamescope comes from the Flatpak extension, which has to be installed: `flatpak install flathub org.freedesktop.Platform.VulkanLayer.gamescope`. Binaries of the host cannot run inside the sandbox (different glibc, Mesa and Xwayland).

MangoHud follows the same rule. It is not a switch: you ask for it by writing `mangohud` in the game's **Command prefix** (for example `mangohud`, `mangohud --dlsym` or `/usr/bin/mangohud`). Its extension is installed with `flatpak install flathub org.freedesktop.Platform.VulkanLayer.MangoHud`.

Ichigo never runs the `mangohud` script (its `LD_PRELOAD` crashes the Steam Linux Runtime at startup). It removes the word from the prefix and enables MangoHud as a Vulkan layer with `MANGOHUD=1`, which is what DXVK and VKD3D games use and what AAGL does. Configure it as usual, for example with `MANGOHUD_CONFIG` in the game's environment variables or in the prefix (`MANGOHUD_CONFIG=fps_only mangohud`). Inside Flatpak the launcher can read `~/.config/MangoHud` (read-only).

### Wayland (instead of XWayland)

**Graphics → Use Wayland instead of XWayland** runs Proton with its native Wayland driver by setting `PROTON_ENABLE_WAYLAND=1`, the same idea as AAGL's option. It is experimental and off by default. It needs the sandbox's copy of the Wayland socket, which comes with the `--socket=wayland` permission: `flatpak override --user --socket=wayland io.github.FragolaTeam.Ichigo` (or "Wayland windowing system" in Flatseal).

When the socket is missing the switch is disabled and the row says what to do; if a launch happens anyway the game starts with XWayland and the log says so. Other cases:

- **Proton Wineland** already uses Wayland by default, so the switch is locked on and shows a note: there is nothing to enable. Your stored choice is kept for other runners.
- **gamescope** gives its game a display of its own, so the option only applies when `--expose-wayland` is among gamescope's extra arguments; otherwise XWayland is used.
- A `PROTON_ENABLE_WAYLAND` set in the game's environment variables or in the command prefix always wins over the switch.

### Command prefix and launch arguments

Both fields are split into words like a shell would (quotes group words, `\` escapes), but **no shell is involved**: nothing is expanded, so `$HOME`, `~`, `&&`, `|` or `;` are plain text.

**Command prefix** is what goes in front of the whole launch (in front of gamemode, gamescope and Proton):

| Typed | What happens |
| --- | --- |
| `taskset -c 0-7` | Runs the whole launch on CPUs 0-7. |
| `nice -n 5` | Starts the game with lower CPU priority. |
| `mangohud` | Removed; MangoHud overlay through `MANGOHUD=1`. |
| `MANGOHUD_CONFIG=fps_only,no_display mangohud` | Leading `NAME=value` words are set as environment variables of the game; same overlay, configured. |
| `mangohud taskset -c 0-7` | The MangoHud word can sit anywhere; the rest keeps working. |
| `gamemoderun` | Removed; the launcher's own GameMode support is used (same as the GameMode switch). |
| `DXVK_ASYNC=1` | Only environment: there is no program to run in front. |
| `systemd-run --user --scope -p MemoryMax=12G` | Runs the launch in a scope with a memory limit. |
| `mangohud %command% -windowed` | `%command%` is where the game goes, as in Steam. Words after it are extra arguments for the game. |

If the first program of the prefix cannot be found where the game runs (a typo, a missing package), the game is not started and the message names the program.

**Launch arguments** are appended after the game executable, after the launcher's own arguments for that game, so they can override them:

| Typed | What happens |
| --- | --- |
| `-screen-fullscreen 0 -popupwindow` | Borderless window (Hoyoverse games). |
| `-window-mode exclusive` | Exclusive fullscreen (Hoyoverse games). |
| `-screen-width 1280 -screen-height 720 -screen-fullscreen 0` | Windowed at 1280x720. |
| `-dx11` / `-dx12` | Graphics API (Wuthering Waves; it already has its own selector). |

Things that are not safe in the prefix: any other script that works through `LD_PRELOAD` (`libstrangle`, `obs-gamecapture`, ...). Put those in the game's environment variables only if you know the runner copes with them; MangoHud and GameMode already have their safe path above.

For permissions and build configuration, see the Flatpak manifests: [`io.github.FragolaTeam.Ichigo.json`](io.github.FragolaTeam.Ichigo.json) (development) and [`build-aux/flatpak/io.github.FragolaTeam.Ichigo.release.json`](build-aux/flatpak/io.github.FragolaTeam.Ichigo.release.json) (release).

## Building from source

### Requirements

- Rust (stable) and Cargo
- Meson 1.0 or newer, and Ninja
- Python 3
- GTK 4 and libadwaita development libraries
- A C toolchain and native dependencies, including OpenSSL and xz
- WebKitGTK 6, libwebp and dav1d development libraries (these are what the project's CI installs; see [`.github/workflows/ci.yml`](.github/workflows/ci.yml))

### Build

`crates/ichigo-installer` is a git submodule, so clone with submodules:

```sh
git clone --recurse-submodules https://github.com/FragolaTeam/Ichigo.git
cd Ichigo
```

If you already cloned without `--recurse-submodules`, run `git submodule update --init`.

Meson drives the desktop application build. It calls Cargo and compiles the GResource bundle (the file that packs the app's images into the binary):

```sh
meson setup build
meson compile -C build
```

For code checks, tests, release steps and dependency notes, see [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). For the project structure, see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Data and configuration

Ichigo stores your data in `~/.var/app/io.github.FragolaTeam.Ichigo/data/Ichigo/`.

Inside that folder you will find `runners/`, `prefixes/`, `extras/`, `logs/` and `preferences.ini`.

> [!WARNING]
> Back up your data before you change or delete files by hand. Removing a game from the library may delete its managed directory.

## Localization

Translations use [Project Fluent](https://projectfluent.org/). The files live in `crates/ichigo-locale/i18n/<language-code>/ichigo.ftl`. Use the English file as your reference, and keep message IDs, variables and selectors unchanged.

For the full guide, see the [`ichigo-locale` README](crates/ichigo-locale/README.md).

## Troubleshooting

- **A game fails to launch:** try another runner, and read `logs/<game-id>.log` in the data directory.
- **A runner download fails:** check your network connection and the upstream release page.
- **Installation problems:** use the repair option and check that you have enough disk space.
- **Graphics problems:** check Vulkan support, your GPU drivers and runner compatibility.

To report a bug, open an [issue](https://github.com/FragolaTeam/Ichigo/issues) and attach the relevant game log. Remove any sensitive information first.

## Frequently asked questions

**Is Ichigo official?**
No. It is an independent community project and is not affiliated with any game publisher.

**Was AI used?**
Yes. AI assisted with feature development, documentation and code optimization. See the note at the top of this page.

**Where are games and settings stored?**
See [Data and configuration](#data-and-configuration).

**How do I add or fix a translation?**
See [Localization](#localization).

## Contributing

Issues and pull requests are welcome.

- Follow the existing Rust style.
- Run `cargo fmt --check` and the relevant tests. See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for the full list of checks.
- Keep Fluent message IDs and variables unchanged.
- Do not commit game data, downloaded runners, credentials or build artifacts.
- For larger changes, open an issue first to discuss them.

## Related projects

- [Twintail Launcher](https://github.com/TwintailTeam/TwintailLauncher): multi-platform launcher for anime games.
- [Anime Games Launcher](https://github.com/an-anime-team/anime-games-launcher): community launcher for anime games on Linux.
- [UMU](https://github.com/Open-Wine-Components/umu-launcher): unified launcher/runtime integration for running Windows games on Linux.
- [Proton](https://github.com/ValveSoftware/Proton): Valve's compatibility tool for Windows games.

## License and disclaimer

Ichigo is licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).

`ichigo-installer` is a separate repository, linked here as a git submodule (`crates/ichigo-installer`). It is original code. Its design and its knowledge of the server protocol come from `fischl-rs` (GPL-3.0; see the `LICENSE` of that repository).

This is an independent community project. It is not affiliated with or endorsed by HoYoverse, Kuro Games, Valve or the game developers. All trademarks and game assets belong to their respective owners. You are responsible for following the applicable terms of service and laws.

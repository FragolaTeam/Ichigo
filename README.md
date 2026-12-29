<div align="center">

# Ichigo

**A Linux launcher for anime games, distributed as a Flatpak and built with Rust, GTK 4 and libadwaita.**

[![Get it on FlatPark](https://flatpark.org/badges/get-it-on-flatpark.svg)](https://flatpark.org/apps/io.github.FragolaTeam.Ichigo)

[![Please do not theme this app](https://stopthemingmy.app/badge.svg)](https://stopthemingmy.app)

![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg) ![Rust](https://img.shields.io/badge/Rust-stable-orange?logo=rust) ![GTK](https://img.shields.io/badge/GTK-4-4a86cf?logo=gtk)

</div>

> [!IMPORTANT]
> **AI-assisted project.** AI tools helped develop features, write documentation and optimize code. Please review the source code, and report any problems through the issue tracker.

Ichigo installs, updates and launches anime games on Linux through Proton-based runners, with separate settings for each game. It is an independent community project, not an official launcher.

[![Architecture diagram](https://gitdiagram.com/diagram-badge.svg)](https://gitdiagram.com/fragolateam/ichigo?utm_source=readme&utm_medium=badge)

## Installation

Ichigo is distributed through [FlatPark](https://flatpark.org/apps/io.github.FragolaTeam.Ichigo) and needs Flatpak 1.16 or newer.

```sh
flatpak --user remote-add --if-not-exists flatpark https://dl.flatpark.org/flatpark.flatpakrepo
flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak --user install flatpark io.github.FragolaTeam.Ichigo
```

Then open the store, pick a game and install it. You can change its runner in the game's settings.

<details>
<summary><b>Alternative: standalone bundle</b></summary>

Download `ichigo.flatpak` from the [releases page](https://github.com/FragolaTeam/Ichigo/releases) and install it:

```sh
flatpak install --user ./ichigo.flatpak
```

Both packages share the same app ID and data. To switch, uninstall without `--delete-data` and install the other one.

</details>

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

- **Library and store:** the catalog is loaded from [game-manifests](https://github.com/FragolaTeam/game-manifests) and cached for offline use.
- **Install and maintain:** install, update, pre-download and repair games, with selectable voice packs where available.
- **Per-game settings:** runner, GameMode, DXVK HUD, FSR, Gamescope, MangoHud, native Wayland, environment variables and launch options.
- **Screenshots:** take them with a [shortcut key](docs/SCREENSHOTS.md); each game has its own folder.
- **Wish history:** copy the history link for Genshin Impact, Honkai: Star Rail or Zenless Zone Zero from the game's General settings. Open the history in game first.
- **Localization:** English and Spanish.

## Supported games

[Genshin Impact](https://genshin.hoyoverse.com/) · [Honkai: Star Rail](https://hsr.hoyoverse.com/) · [Zenless Zone Zero](https://zenless.hoyoverse.com/) · [Honkai Impact 3rd](https://honkaiimpact3.hoyoverse.com/) · [Petit Planet](https://planet.hoyoverse.com/home) · [Wuthering Waves](https://wutheringwaves.kurogames.com/)

Compatibility depends on the game, the runner, your graphics stack and upstream changes.

## Compatibility runners

| Runner | Upstream |
| --- | --- |
| DWProton | [dawn-winery/dwproton](https://dawn.wine/dawn-winery/dwproton) |
| CachyOS Proton | [CachyOS/proton-cachyos](https://github.com/CachyOS/proton-cachyos) |
| Proton Wineland | [nanomatters/proton-cachyos](https://github.com/nanomatters/proton-cachyos) |
| GE-Proton | [GloriousEggroll/proton-ge-custom](https://github.com/GloriousEggroll/proton-ge-custom) |

Runners are third-party projects with their own licenses and support.

## Sandbox and permissions

Games run **only inside the Flatpak sandbox**, so host programs are not available to them. See [permissions](docs/PERMISSIONS.md) for the full list.

- **Game folders:** choose them with the folder button, or share one permanently:

  ```sh
  flatpak override --user --filesystem=<folder> io.github.FragolaTeam.Ichigo
  ```

- **Controllers:** Ichigo does not ask for `--device=all`, so features that need `hidraw` or `uinput` (such as virtual controllers or some gyroscopes) are unavailable. To allow them:

  ```sh
  flatpak override --user --device=all io.github.FragolaTeam.Ichigo
  ```

- **Gamescope and MangoHud:** install the Flatpak extensions.

  ```sh
  flatpak --user install flathub org.freedesktop.Platform.VulkanLayer.gamescope//26.08
  flatpak --user install flathub org.freedesktop.Platform.VulkanLayer.MangoHud//26.08
  ```

## Advanced launch options

**MangoHud:** add `mangohud` to the game's **Command prefix**. Ichigo enables it as a Vulkan layer (`MANGOHUD=1`); configure it with `MANGOHUD_CONFIG` or `~/.config/MangoHud`.

**Native Wayland:** enable **Graphics → Use Wayland instead of XWayland** (experimental). Proton Wineland already uses it. With Gamescope, also add `--expose-wayland` to its arguments. A `PROTON_ENABLE_WAYLAND` variable overrides the switch.

<details>
<summary><b>Command prefix and launch arguments</b></summary>

Fields are split into words (quotes and `\` work), but no shell is involved: `$HOME`, `~`, `|`, `&&` and `;` are not expanded.

| Command prefix | Effect |
| --- | --- |
| `taskset -c 0-7` | Run on CPUs 0-7 |
| `nice -n 5` | Lower CPU priority |
| `DXVK_ASYNC=1` | Set an environment variable |
| `mangohud %command% -windowed` | `%command%` marks the game; later words are its arguments |

`gamemoderun` is replaced by the built-in GameMode support. Avoid other `LD_PRELOAD` wrappers in the prefix, such as `libstrangle` or `obs-gamecapture`.

| Launch arguments | Effect |
| --- | --- |
| `-screen-fullscreen 0 -popupwindow` | Borderless window (HoYoverse games) |
| `-window-mode exclusive` | Exclusive fullscreen (HoYoverse games) |
| `-screen-width 1280 -screen-height 720 -screen-fullscreen 0` | 1280x720 window |

</details>

## Building from source

A native Meson build requires stable Rust, Meson 1.0+, Ninja, Python 3, a C toolchain and the development files for GTK 4, libadwaita, WebKitGTK 6, libwebp, dav1d, OpenSSL and xz.

```sh
git clone --recurse-submodules https://github.com/FragolaTeam/Ichigo.git
cd Ichigo
```

### Build

```sh
meson setup build
meson compile -C build
```

To build the Flatpak, see the [packaging notes](build-aux/README.md).

## Data and troubleshooting

Data is stored in `~/.var/app/io.github.FragolaTeam.Ichigo/data/Ichigo/` (runners, prefixes, logs and settings).

> [!WARNING]
> Back up your data before editing it by hand. Removing a game from the library may delete its managed directory.

- **Game does not launch:** try another runner and check `logs/<game-id>.log`.
- **Runner download fails:** check your connection and the upstream release page.
- **Installation problems:** use repair and check free disk space.
- **Graphics problems:** check Vulkan support, GPU drivers and the runner.

To report a bug, open an [issue](https://github.com/FragolaTeam/Ichigo/issues) with the game log, after removing sensitive information.

## Documentation and contributing

[Architecture](docs/ARCHITECTURE.md) · [Development](docs/DEVELOPMENT.md) · [Packaging](docs/PACKAGING.md) · [Permissions](docs/PERMISSIONS.md) · [Translations](crates/ichigo-locale/README.md)

Issues and pull requests are welcome; open an issue first for larger changes. Run `build-aux/check.sh` before submitting, and do not commit game data, runners, credentials or build artifacts.

## Related projects

[Twintail Launcher](https://github.com/TwintailTeam/TwintailLauncher) · [Anime Games Launcher](https://github.com/an-anime-team/anime-games-launcher) · [UMU](https://github.com/Open-Wine-Components/umu-launcher) · [Proton](https://github.com/ValveSoftware/Proton)

## License and disclaimer

Ichigo is licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).

[`ichigo-installer`](https://github.com/FragolaTeam/ichigo-installer) is a separate repository, included as a git submodule. It is original code; its design and knowledge of the server protocol come from `fischl-rs` (GPL-3.0).

This project is not affiliated with or endorsed by HoYoverse, Kuro Games, Valve or the game developers. All trademarks and game assets belong to their respective owners. You are responsible for following the applicable terms of service and laws.

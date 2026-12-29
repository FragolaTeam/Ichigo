# Game folders and Flatpak permissions

Inside the Flatpak sandbox the launcher, and every game it starts, only see the folders the
sandbox shares. A game folder outside them does not exist for the launcher. This page explains
how Ichigo detects that, stores the folder, and helps the user fix it.
The code is in `ichigo_core::access`, `ichigo_games::library`,
`ichigo_launcher::location` and `ichigo_ui::location`.

## The probe decides

`access::diagnose(path)` looks at the folder like the sandboxed process does: it reads the
metadata, lists the folder and asks the kernel (`access(W_OK)`, which honours read-only mounts)
whether it can be written. Nothing is created. The result is a `Status`:

| Status | Meaning |
| --- | --- |
| `Ready` | Exists, readable, writable. |
| `ReadOnly` | Readable, not writable (read-only mount, or a `:ro` permission). |
| `OutsideSandbox` | Flatpak: no permission shares it, so it is invisible. |
| `OtherAppData` | Flatpak: it is `~/.var/app/<other app>`, which `home` and `host` never open. |
| `PermissionDenied`, `Missing`, `NotADirectory`, `Empty`, `NotAbsolute` | Ordinary problems. |

The permission list of the sandbox (`[Context] filesystems` in `/.flatpak-info`, already merged
with the user's overrides) is read only to *explain* a failure and to build the fix. A folder that
the probe can use is usable even if the list does not mention it.

## Where the check runs

* **Choosing a folder** (game settings): the chosen folder is diagnosed before it is taken. A
  folder that cannot work opens a dialog: choose another, keep it anyway, or copy the fix.
* **Game page**: a banner appears as soon as the page opens when the stored folder cannot work.
* **Play, install, resume, update, pre-download, repair**: refused up front with the reason and
  the fix. `GameLauncher::validate` repeats the check as the last line of defence.
* **Launch log**: records the install folder on the host and its access status.

Playing needs a folder that exists and is writable (the game writes its own files). Installing
also accepts a folder that does not exist yet, if the closest existing folder above it can be
written.

## How a folder is stored

The file chooser of a sandboxed app returns, for a folder the sandbox does not share, a path in
the *document portal*: `/run/user/<uid>/doc/<id>/<name>`. That path is tied to one portal entry
and means nothing on the host. Versions before this change stored it as the game folder.

`access::Location` keeps two paths, saved as `path` and `portal_path` in
`game-settings/<game>.ini`:

* `path`: the real folder on the host, resolved through the portal's
  `user.document-portal.host-path` attribute. It is what the user sees and what starts working by
  itself once a permission is added.
* `portal_path`: the portal path, used only while `path` cannot be reached.

`GameSettings::path` is the path to open *now* (host path if reachable, else portal path). Change
the folder with `GameSettings::set_location`. Settings saved by older versions are upgraded when
the launcher starts (`migrate_stored_locations`). If the portal cannot say where the folder is,
the portal path is kept as it is and the folder is shown as shared through the file chooser.

## Fixes offered

* Choose the folder with the folder button (the portal shares it).
* `flatpak override --user --filesystem=<folder> io.github.FragolaTeam.Ichigo`, shown with a
  Copy button, for a permanent, normal share. Start the launcher again afterwards.

## Flatpak permissions

`ichigo.flatpak`, the FlatPark package and the GNOME Builder build have the same permissions
([PACKAGING.md](PACKAGING.md#one-configuration-for-every-build)). All need Flatpak 1.16 or newer.
The reasons come from the code and from Flatpak's documented behaviour; no grant has been verified
by removing it and playing.

| Permission | Why |
| --- | --- |
| `--share=network` | Game and runner downloads, game portal |
| `--share=ipc` | X11 shared memory |
| `--socket=x11` | Games run through XWayland; `fallback-x11` would remove it on Wayland |
| `--socket=wayland` | The launcher, and Proton's optional Wayland driver |
| `--socket=pulseaudio` | Game audio |
| `--device=dri` | OpenGL and Vulkan, including the NVIDIA nodes |
| `--device=input` | Controllers through `/dev/input` |
| `--allow=devel` | `ptrace`, used by Wine |
| `--allow=multiarch` | 32-bit programs inside Wine |
| `--allow=per-app-dev-shm` | Shared `/dev/shm` between the app's instances |
| `--talk-name=com.feralinteractive.GameMode` | GameMode |
| `--filesystem=/run/udev:ro` | Controller enumeration |
| `--filesystem=xdg-pictures` | Screenshots are saved without a dialog |
| `--filesystem=xdg-config/MangoHud:ro` | The user's MangoHud configuration |

Not granted: `--device=all`, `/media`, `/run/media` and `/mnt`. Bundles up to 1.0.0 had them.

Known consequences of the narrow grants:

- **Controllers:** anything that needs `hidraw` (for some pads: gyroscope, touchpad, adaptive
  triggers) or `uinput` (virtual controllers) is not available. Which controllers this affects in
  these games is not tested.
- **NTSYNC:** Flatpak 1.18 exposes `/dev/ntsync` to every sandbox. Older versions expose it only
  with `--device=all`, so there Ichigo reports it missing and Proton uses its other sync methods.
- **Other drives:** the folder button shares a folder through the portal; a permanent share is
  `flatpak override --user --filesystem=<folder> io.github.FragolaTeam.Ichigo`.

`flatpak override --user --device=all io.github.FragolaTeam.Ichigo` restores access to all devices.

gamescope and MangoHud come from `org.freedesktop.Platform.VulkanLayer` extensions; programs of
the host cannot run in the sandbox. Proton, the runners and Vulkan run inside it; none of them,
nor gamescope, MangoHud or GameMode, was tested for this document.

## Where Ichigo writes

Settings, runners, prefixes, logs and caches of the portal are under `XDG_DATA_HOME/Ichigo`, which
Flatpak redirects to `~/.var/app/io.github.FragolaTeam.Ichigo/data/Ichigo`. Nothing is written
inside `/app`. Game folders and screenshots go where the user chooses.

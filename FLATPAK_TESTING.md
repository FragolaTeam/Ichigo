# Flatpak testing checklist

Manual checks for the two installable packages: the FlatPark package and `ichigo.flatpak`. Run
them before a release and after any change to the recipe
([PACKAGING.md](docs/PACKAGING.md#one-configuration-for-every-build)). Automated checks do not
replace them.

Mark each item **PASS** (every expected result seen), **FAIL** (anything else: note the command,
output and log) or **N/T** (not tested: say why, for example no NVIDIA GPU). N/T is never PASS.

```sh
ID=io.github.FragolaTeam.Ichigo
DATA=~/.var/app/$ID/data/Ichigo          # settings, runners, prefixes, extras, logs
```

Test record: version ___ · package ___ · `flatpak --version` (1.16+) ___ · distro ___ ·
desktop/session ___ · GPU and driver ___ · tester and date ___

Start from no user overrides, or results are not comparable:

```sh
flatpak override --user --show $ID      # per-user; save the output before resetting
flatpak override --show $ID             # system-wide
flatpak override --user --reset $ID
```

## 1. Clean install

Use a new user account or a spare machine. `--delete-data` **erases games, runners and prefixes**
stored under `~/.var/app`; never run it on a profile you care about.

```sh
flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
# FlatPark:
flatpak --user remote-add --if-not-exists flatpark https://dl.flatpark.org/flatpark.flatpakrepo
flatpak --user install flatpark $ID
# or the bundle:
flatpak --user install ./ichigo.flatpak
flatpak info --user $ID
```

- [ ] **1.1 Install.** PASS: exit status 0, `Branch: stable`, one launcher entry with its icon.
- [ ] **1.2 First start.** PASS: the window opens and the store lists games, with no error dialog.

## 2. Permissions

`--show-permissions` is what the package declares. Overrides are what the user added. The sandbox
gets both, as listed in `/.flatpak-info`.

```sh
flatpak info --user --show-permissions $ID            # package
flatpak override --user --show $ID                    # user additions
flatpak run --user --command=cat $ID /.flatpak-info   # effective
```

- [ ] **2.1 Package grants.** PASS: devices are `dri` and `input` only, no `all`; no `/media`,
      `/run/media` or `/mnt`; matches [PERMISSIONS.md](docs/PERMISSIONS.md#flatpak-permissions).
- [ ] **2.2 Both packages alike.** Save `--show-permissions` with the bundle installed, switch to
      FlatPark (uninstall **without** `--delete-data`), save again and `diff`. PASS: no difference
      (same release or same recipe).
- [ ] **2.3 Overrides stay separate.** `flatpak override --user --filesystem=/mnt $ID`, repeat the
      three commands. PASS: `/mnt` is in the override and in `/.flatpak-info`, not in the package
      grants. Then `flatpak override --user --reset $ID` and restore what you saved.

## 3. Start, close and activation

- [ ] **3.1 Close.** Close the window with no game or download. PASS: `flatpak ps` stops listing
      Ichigo within 10 s.
- [ ] **3.2 Close during a download.** PASS: the process ends; reopening offers to continue and
      does not start from zero.
- [ ] **3.3 Close with a game running.** PASS: the game keeps running; launching Ichigo again
      opens one window.
- [ ] **3.4 Second start.** With a window open, run `flatpak run $ID` again. PASS: the same window
      is presented; no second window.
- [ ] **3.5 D-Bus activation.** With Ichigo closed:
      `gdbus call --session --dest $ID --object-path /io/github/FragolaTeam/Ichigo --method org.freedesktop.Application.Activate "{}"`.
      PASS: it starts and shows a window. (After installing, log out and in if the name is unknown.)
- [ ] **3.6 GNOME grouping.** Start from the app grid, pin it, start again, on Wayland and on an
      X11 backend (5.2). PASS: one dock icon with the Ichigo icon and name, no generic duplicate.

## 4. Library, games and persistence

- [ ] **4.1 Add games.** Add one with an existing install folder and install another. PASS: both
      appear; the existing one is recognised without downloading it again.
- [ ] **4.2 Folder outside the sandbox.** Type a path on another drive, without an override. PASS:
      Ichigo explains it cannot see it and offers the folder button or an override command; both
      fixes work (the override after a restart).
- [ ] **4.3 Persistence.** Change preferences and one game's settings, close, `flatpak kill $ID`,
      start, then reboot and start. PASS: library, folders, runner and every setting are unchanged.

## 5. Display

- [ ] **5.1 Wayland session.** PASS: launcher renders and resizes; a game starts through XWayland.
      With **Use Wayland instead of XWayland** (experimental) record the result separately.
- [ ] **5.2 X11 backend.** `flatpak run --env=GDK_BACKEND=x11 $ID`, and once in an Xorg session if
      available. PASS: same behaviour as 5.1.

## 6. Proton runners

- [ ] **6.1 Download.** Download at least one runner per provider. PASS: progress completes, the
      runner is listed and survives a restart (`ls "$DATA/runners"`).
- [ ] **6.2 Launch.** Start a game with each runner. PASS: reaches the title screen; no missing
      file or permission error in `$DATA/logs`.
- [ ] **6.3 Interrupted download.** Cut the network mid-download, then restore it. PASS: a clear
      error, and a retry succeeds with no half-installed runner listed.

## 7. FPS Unlocker

Only for games that offer it.

- [ ] **7.1 Download.** Enable it with `$DATA/extras/fps_unlock` absent, and play. PASS: that
      folder holds `ichigo-unlock.exe`.
- [ ] **7.2 Effect.** PASS: the in-game counter passes the game's normal cap up to the target.
      Check `$DATA/extras/fps_unlock/last-run.log`.
- [ ] **7.3 Exit and disable.** PASS: after quitting, no `ichigo-unlock` process remains; disabled,
      the cap returns.

## 8. Screenshots (F12) and Pictures

- [ ] **8.1 F12.** With a game focused, press the key (the desktop may ask to bind it). PASS: a PNG
      appears in `Pictures/Ichigo/<game>/`, a notification shows its path, and no second copy is
      left in `Pictures`.
- [ ] **8.2 No early folder.** On a clean profile, before the first screenshot. PASS:
      `Pictures/Ichigo` does not exist.
- [ ] **8.3 Folder not shared.** Choose a screenshot folder outside the sandbox. PASS: a failure
      that names the reason; nothing is silently lost.
- [ ] **8.4 No GlobalShortcuts portal** (if you have such a desktop). PASS: the preferences say the
      key is unavailable.

## 9. Vulkan extensions, MangoHud, Gamescope, GameMode

```sh
flatpak --user install flathub org.freedesktop.Platform.VulkanLayer.MangoHud//26.08
flatpak --user install flathub org.freedesktop.Platform.VulkanLayer.gamescope//26.08
flatpak list --runtime --columns=application,branch | grep VulkanLayer
flatpak run --command=sh $ID -c 'command -v gamescope mangohud; ls /usr/lib/extensions/vulkan'
```

- [ ] **9.1 Without extensions.** PASS: games start; missing tools cause no crash.
- [ ] **9.2 MangoHud.** PASS: overlay visible; a setting in `~/.config/MangoHud` takes effect.
- [ ] **9.3 Gamescope.** PASS: the game opens inside it at the chosen size, and input works.
- [ ] **9.4 Only 25.08 installed.** PASS: the tool is reported absent, no crash (25.08 extensions
      are not loaded).
- [ ] **9.5 GameMode** (host daemon installed). PASS: `gamemoded -s` reports active during play.
- [ ] **9.6 Controllers.** USB and Bluetooth, default grants. PASS: buttons, sticks and triggers
      work. Note any gyro, touchpad or adaptive trigger difference with `--device=all`.

## 10. Update without losing anything

Install the previous release, install a game and a runner, take one screenshot, then record:

```sh
(cd "$DATA" && find games game-settings preferences.ini -type f -exec sha256sum {} + 2>/dev/null) > ~/ichigo-before.txt
ls "$DATA/runners" "$DATA/prefixes" > ~/ichigo-dirs-before.txt
# FlatPark:
flatpak --user update $ID
# bundle (--reinstall keeps ~/.var/app):
flatpak --user install --reinstall ./ichigo.flatpak
(cd "$DATA" && sha256sum -c ~/ichigo-before.txt)
ls "$DATA/runners" "$DATA/prefixes" | diff ~/ichigo-dirs-before.txt -
```

- [ ] **10.1 Data kept.** Check before starting the new version. PASS: every checksum is OK and no
      folder is missing.
- [ ] **10.2 Games work.** PASS: each installed game is detected, asks for no re-download, starts,
      and keeps its login and settings.
- [ ] **10.3 From a bundle with `/mnt`, `/media` or `--device=all`** (1.0.0). PASS: a library on
      such a drive shows the folder notice (no data lost), and works after the suggested override.
- [ ] **10.4 Switch packages** (uninstall without `--delete-data`, install the other). PASS: as
      10.1 and 10.2.

Rolling back a FlatPark update, if needed:

```sh
flatpak remote-info --user --log flatpark $ID
flatpak --user update --commit=<commit> $ID
```

## Logs for a failure report

```sh
flatpak run --env=RUST_LOG=debug $ID 2>&1 | tee ichigo.log
ls -t "$DATA/logs" | head
journalctl --user -b | grep -i -E 'flatpak|ichigo'
```

Remove tokens, account names and wish-history links before sharing a log.

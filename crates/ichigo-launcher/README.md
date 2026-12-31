# ichigo-launcher

Everything that happens when you press Play. The main type is `GameLauncher`.

`GameLauncher::prefix_name` tells which prefix folder a runner uses: its own name by default, or the version-less `<provider>-rolling` when the *updatable runners* preference is on. `launch` creates that prefix the first time it is needed.

## Modules

- `codecs`: in-game videos in the Flatpak sandbox. Reports whether the sandbox has an H.264 decoder (`org.freedesktop.Platform.codecs-extra`) and gives Wine the sandbox's `libgstlibav.so` through `GST_PLUGIN_PATH_1_0`, because the one bundled with the runner cannot load there.
- `env`: Wine/Proton environment variables, locale, sync mode, and DXVK/FSR settings.
- `gamescope`: the gamescope wrapper and its arguments.
- `prefix`: parses the command prefix (leading `NAME=value` words, `%command%`, replaces the `mangohud` and `gamemoderun` preload scripts).
- `mangohud`: checks that MangoHud exists (system or Flatpak extension), refuses the launch when it is missing and enables it as a Vulkan layer (`MANGOHUD=1`).
- `wayland`: decides whether the game runs on Proton's native Wayland driver (`PROTON_ENABLE_WAYLAND=1`) instead of XWayland: Wayland socket probe, runners that already use it (Wineland), gamescope.
- `sync`: detects the sync primitive that Wine reports at runtime.
- `ticket`: for a game whose manifest has `launch.launcher_ticket`, writes the drive link in the prefix, builds the encrypted ticket and starts the game through `helper/ichigo-ticket.exe`, which puts the ticket in shared memory. The helper is built from `helper/ticket.c` with `helper/build.sh` (mingw-w64) and committed; rebuild and commit both together.
- `handoff`: hands the FPS unlocker process from the thread that starts it to the one that stops it, so it cannot outlive the game (see the module comment for the rule).
- `fps_unlock`: downloads the FPS unlocker and sets the FPS value in the registry.
- `report`: the diagnostic header written at the top of each game log.

## Dependencies

`ichigo-core`, `ichigo-games`, `ichigo-runners`, `ichigo-installer`, `ichigo-downloads` and `ichigo-locale`. It uses no GUI toolkit.

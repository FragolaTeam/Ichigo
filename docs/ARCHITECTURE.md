# Architecture

This page explains how Ichigo is organized: which crate does what, how they depend on each other, and which UI conventions the app follows. It is written for new contributors. For build and release steps, see [DEVELOPMENT.md](DEVELOPMENT.md). Coding agents: start with [AGENTS.md](../AGENTS.md).

## Application diagram

[![Architecture diagram of FragolaTeam/ichigo](https://gitdiagram.com/FragolaTeam/ichigo/diagram.png)](https://gitdiagram.com/FragolaTeam/ichigo?utm_source=readme&utm_medium=picture)

## How the application flows

The project is a Cargo workspace. A *crate* is one Rust package. Each crate has one job:

- The UI hands catalogue and library state to `ichigo-games`.
- It hands network and install jobs to `ichigo-downloads` and the shared `ichigo-installer` engine.
- It hands Proton/Wine management to `ichigo-runners`.
- `ichigo-launcher` coordinates launching a game. It builds the runner environment, the optional Gamescope and FPS controls, and the diagnostics.
- `ichigo-media` supplies artwork, backgrounds and screenshots.
- `ichigo-locale` owns the English and Spanish Fluent catalogues.

The root `ichigo` package only holds `main.rs` and the Meson-generated `config.rs`.

### Crates at a glance

| Crate | Purpose | Internal dependencies |
| --- | --- | --- |
| [`ichigo-core`](../crates/ichigo-core/README.md) | Shared foundation: paths, preferences, sandbox probes | none |
| [`ichigo-games`](../crates/ichigo-games/README.md) | Game registry (read from the game portal) and per-game library data | `ichigo-core` |
| [`ichigo-locale`](../crates/ichigo-locale/README.md) | Localization | none |
| [`ichigo-runners`](../crates/ichigo-runners/README.md) | Wine/Proton runners | `ichigo-core` |
| [`ichigo-downloads`](../crates/ichigo-downloads/README.md) | Install, update and repair jobs | `ichigo-core`, `ichigo-games`, `ichigo-locale`, `ichigo-installer` |
| [`ichigo-launcher`](../crates/ichigo-launcher/README.md) | Everything that happens when you press Play | `ichigo-core`, `ichigo-games`, `ichigo-runners`, `ichigo-installer`, `ichigo-downloads`, `ichigo-locale` |
| [`ichigo-media`](../crates/ichigo-media/README.md) | Game artwork and images | `ichigo-core`, `ichigo-games`, `ichigo-locale` |
| [`ichigo-ui`](../crates/ichigo-ui/README.md) | GTK 4 / libadwaita interface | every `ichigo-*` crate above except `ichigo-installer` |

No other crate in `crates/` depends on `ichigo-ui`. Only the root `ichigo` package does.

## Window and dialog conventions

- The main window is an `adw::ApplicationWindow`.
- Preferences use an `adw::PreferencesDialog`.
- Game settings, Gamescope settings, download details and the full runner list use `adw::Dialog`. They are presented inside the main window, so they are not separate top-level windows.
- Confirmation and error prompts use `adw::AlertDialog`, not GTK top-level alert dialogs.
- Transient utility views are modal and are destroyed with their parent window. Download details follow the same convention as game settings.
- Dialogs that edit settings save when their `closed` signal fires. The save path therefore follows the dialog lifecycle, not a window close request.

## Launch behavior preference

The launch behavior preference is stored as one of three values:

| Value | Meaning |
| --- | --- |
| `hide` (default) | After a successful launch, the main window is hidden. It is shown again when the game exits. |
| `keep-open` | Keep the main window open. |
| `close` | Close the main window. |

When you change this preference or its UI, keep the enum order and index mapping in `crates/ichigo-core/src/settings.rs` aligned with `crates/ichigo-ui/src/menu.rs`. Update both Fluent catalogs as well. See [DEVELOPMENT.md](DEVELOPMENT.md#launch-behavior-and-translations).

## Runner modes

The launcher keeps runners and Wine prefixes in one of two ways. The choice is the **Updatable runners** switch in the launcher preferences (`rolling_runners` in `settings.rs`; on by default).

| | Updatable runners (default) | Versioned prefixes |
| --- | --- | --- |
| Prefix of a game | One per runner version: `prefixes/<game>/<runner name>` | One per runner kind: `prefixes/<game>/<provider>-rolling` (for example `dwproton-rolling`) |
| Runners kept | As many versions as you install | A single one of each kind (one DWProton, one Proton Wineland, ...) |
| New runner version | New prefix, starts from scratch | Same prefix, carried over |
| Advantages | A new runner cannot break a game that works with the old one. You can go back to an older runner. A problem in one prefix never affects the others. | The newest runner features and fixes are available without setting up new prefixes. Less disk space. Prefix settings and shader cache survive updates. |
| Drawbacks | Every new runner creates a new prefix and old ones pile up. | A prefix upgraded by a newer runner cannot go back. The previous runners are deleted, so there is no version to fall back to. A prefix upgraded many times can accumulate problems. |

How the updatable mode works:

1. The first time a game is launched with a runner of a kind, `GameLauncher::launch` creates the `<provider>-rolling` prefix.
2. `RunnerService::fetch` remembers the newest release of each provider. The game page (`runner_update.rs` in `ichigo-ui`) compares it with the game's runner every second, and asks the lists again every 30 minutes.
3. When the game's runner is older, the game page shows **Update runner** (icon `application-x-addon-symbolic`) instead of **Play**. The progress (download, unpacking, clean-up) uses the same panel at the bottom left that installs and updates of the game use.
4. `RunnerService::update_runner` installs the new runner and deletes every other version of its provider. `ichigo_games::library::replace_runner` then points every game that used a deleted runner at the new one.

Turning the switch on shows a confirmation that explains this, because the previous runners are deleted on the first update. Prefixes of the other mode are never deleted by the switch; each mode keeps its own.

## State machines

The life cycles of the app (the game page's main button, download operations, runner updates, launching) are named and drawn in [STATE_MACHINES.md](STATE_MACHINES.md). The game page's button is decided by one pure function, `ichigo_downloads::derive_page`, and drawn by `ichigo-ui`'s `apply_action`. Do not write that button's look from a click handler.

## Global state

Process-wide state is kept in `static` items (`OnceLock`, `Mutex`) and, for the interface, in `thread_local!` items. This table lists every one, so that you know who owns it before you read or change it. Add a row when you add one.

**Registries** (mutable, shared between threads; reach them only through the owning module's functions):

| Item | Crate / file | Holds | Notes |
| --- | --- | --- | --- |
| `OPERATIONS` | `ichigo-downloads/src/state.rs` | Per game: the worker's stop flag and the UI state of its operation | The source of truth for machine 2 (`op_phase`). One lock, so readers never see a half-updated slot. |
| `DETAILS` | `ichigo-downloads/src/details.rs` | Per game: the report of the running or last operation | A report for the details window. Nothing decides from it. |
| `LATEST` | `ichigo-runners/src/service.rs` | Newest release of each runner provider | Filled by `RunnerService::fetch`, read by the runner-update check. |
| `RUNNING_GAMES` | `ichigo-launcher/src/lib.rs` | Games whose process is running: whether each needs the launcher alive (Flatpak) and its launch order (which game a screenshot belongs to) | Inserted before `launch` returns, removed before `Exited` is sent (see machine 7). |
| `SERVICE` (`thread_local!`) | `ichigo-ui/src/screenshot_service.rs` | The screenshot shortcut registered with the desktop: its phase, session and subscription | Main thread only. Created on first use; the shortcut is registered when a game starts (`ensure_started`) and again when the key changes. |
| `REFRESH_LOCK` | `ichigo-media/src/screenshots.rs` | Nothing; serializes screenshot refreshes | |
| `ACTIVE_UPDATES` | `ichigo-media/src/backgrounds.rs` | Games whose background is being updated, plus a `Condvar` | At most one updater per game. |
| `UNLOCKER_DOWNLOAD` | `ichigo-launcher/src/fps_unlock.rs` | Nothing; serializes downloads of the FPS unlocker | Single-flight: the startup prefetch and a Play pressed meanwhile never unpack into the same folder at once. |
| `TURN` | `ichigo-games/src/http_cache.rs` | Nothing; one request to the portal host at a time | Single-flight: a second caller for the same file waits, then finds it current instead of asking again. |
| `REGISTRY`, `LANGUAGE` | `ichigo-games/src/catalog.rs` | The game registry (the leaked snapshot built from the portal's manifests) and the language their texts are shown in | Replaced as a whole by `install`; readers copy the `'static` reference out and release the lock. `text` never holds both locks. |
| `STATUS` | `ichigo-games/src/portal_source.rs` | Loading / ready / failed state of the registry, for the interface's empty states | Short read or write; set by `init` and `refresh`. |
| `GATE` | `ichigo-core/src/net_policy.rs` | Per host: until when it must not be asked again after a `429`, and how many in a row | Loaded from `<data dir>/portal/rate-limits` on first use and rewritten after the lock is released, so a restart does not start another burst. |
| `FAILED` | `ichigo-games/src/http_cache.rs` | Portal images that failed in the last seconds | A picture that failed is not asked for again for 15 s, however often a widget redraws. |
| `INDEX` | `ichigo-games/src/portal_source.rs` | The catalog last read (from the network or the disk cache), for the revision of each portal file | Kept apart from `REGISTRY`: a portal whose games did not change can still carry new images. |
| `ONCE` | `ichigo-games/src/fixtures.rs` | Nothing; installs the test registry once | Tests and the `test-fixtures` feature only. |
| `SKIP_QUIT_CONFIRMATION` | `ichigo-ui/src/window.rs` | One `AtomicBool` latch, set by `close_without_confirmation` right before the window closes on purpose | Never reset: the window it belongs to is gone afterwards. Not a registry; no lock. |

**Write-once values** (set on first use, never changed afterwards): `STATE` (`ichigo-locale`, the Fluent loader), `CLIENT` (`ichigo-downloads/src/sources/mod.rs`, `ichigo-media/src/backgrounds.rs` and `ichigo-games/src/http_cache.rs`, one blocking HTTP client each), `SECTION` (`ichigo-launcher/src/report.rs`, the system section of the launch report) and `CURRENT` (`ichigo-core/src/access.rs`, the probed sandbox permissions).

**Main-thread state** (`thread_local!`, only touched from the GTK main thread; never read it from a worker thread):

| Item | File | Holds |
| --- | --- | --- |
| `CACHE` | `ichigo-media/src/images.rs` | Weak references to already loaded paintables |
| `LISTENERS` | `ichigo-ui/src/portal_loader.rs` | Callbacks of the pages that redraw when the portal brings changes |
| `OPEN_WINDOWS` | `ichigo-ui/src/download_details.rs` | The open details dialog of each game |
| `LIBRARY_ORDER`, `STORE_ORDER` | `ichigo-ui/src/sorting.rs` | Current sort order of each page |
| `TRACKERS`, `CANCELS` | `ichigo-ui/src/pages/runners.rs` | Progress and cancel flag of every runner installation; a cancel entry exists exactly while that runner is installing |
| `FULL_LISTS` | `ichigo-ui/src/pages/runners.rs` | Weak references to the list and scroll area of an open "Show all" runners dialog, per provider, so the main refresh can rebuild its rows |

`python3 build-aux/check-contracts.py` fails when a `static` or `thread_local!` item of non-test code is missing from these tables (it looks for the item's name in backticks), so the list cannot silently go stale.

Rules, checked against the code as it is today:

- **Two kinds of lock.** *Registry locks* (`OPERATIONS`, `DETAILS`, `LATEST`, `RUNNING_GAMES`, `ACTIVE_UPDATES`, `REGISTRY`, `LANGUAGE`, `STATUS`, `GATE`, `FAILED`, `INDEX`) are held only for a short read or write: the accessors copy what they need (`op_phase`, `download_details`, `is_running`) and release the lock before returning. *Single-flight locks* (`REFRESH_LOCK`, `HOYO_INFO`, `UNLOCKER_DOWNLOAD`, `TURN`, the installer's `LOCK`) are held across slow work on purpose, so that concurrent callers wait for one result instead of repeating it (`hoyoverse_game_info` says so in its doc comment). Do not turn one kind into the other without reading why it is what it is.
- **No code path holds two of these locks at once** (checked in `ichigo-downloads`, `ichigo-launcher`, `ichigo-runners` and `ichigo-media`). Keep it that way: never take a registry lock while holding another, and never hold a registry lock while doing I/O or sending on a channel. If you ever need two locks together, write their order here first.
- **Poisoned locks are handled in two ways.** `ichigo-downloads` and `ichigo-media` recover the data (`state::lock`, `details::store`, `unwrap_or_else(PoisonError::into_inner)`). `ichigo-launcher` and `ichigo-runners` treat a poisoned lock as "nothing there" (`is_running` becomes `false`, the cache is skipped). Both work today but they are not unified; do not change one without the other in mind.
- **Reach a registry only through its module.** The statics are private; the public functions of the owning crate are the API.

## Game folders and permissions

How the launcher checks, stores and fixes game folders (Flatpak sandbox, document portal) is described in [PERMISSIONS.md](PERMISSIONS.md).

## Application icon

For the icon file, its size and how it is installed, see the [`data/` README](../data/README.md#application-icon).

## Dependencies

All internal crates and shared third-party versions are declared once, in `[workspace.dependencies]` of the root `Cargo.toml`. Member crates use `name.workspace = true`.

`ichigo-installer` is the exception. It is a git submodule (`crates/ichigo-installer`, from `github.com/FragolaTeam/ichigo-installer`) and it manages its own versions. For example, it uses reqwest 0.13, while the workspace uses reqwest 0.12. To update it, see [DEVELOPMENT.md](DEVELOPMENT.md#the-ichigo-installer-dependency).

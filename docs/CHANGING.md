# Changing things: what else must change

Rules that the compiler does not enforce, by kind of change. Each entry says what breaks if you forget a step and what catches it. If a step is caught by `python3 build-aux/check-contracts.py .`, you find out in seconds without GTK; if it says "nothing catches it", the review (yours) is the only guard.

Before you start, run `build-aux/check.sh` once to know your baseline; after, run it again.

## Add a game

**You do not change the launcher.** A game exists in the launcher when its manifest is published in FragolaTeam/game-manifests (`games/<id>/game.json`, listed in `catalog.json`; the format is that repository's `docs/GAME_FORMAT.md`) and disappears when it is retired. The publisher is irrelevant to the launcher: it decides how to download from `download_mode`, `source.live`, `install.version_file`, `launch.disabled_dlls` and the features. Everything a game has comes from there: name, description and tags in every language, icon and poster (raw GitHub URLs), folder name, executables, Wine/Steam launch settings, voice packs, wish-history and FPS-unlock support, and the extra options (graphics API, resource tier...) with their launch arguments and constraints. The settings window draws those options from the manifest (`ichigo-ui/src/option_controls.rs`); the launch applies them through `ichigo-games/src/options.rs`.

The launcher reads the portal at start (cache first, network in the background; see [DEVELOPMENT.md](DEVELOPMENT.md#game-portal)). To see a new game locally, publish its manifest or refresh the portal; no build is needed.

What still needs code, because it is a *new kind of thing* and not a new game:

| New... | Where |
| --- | --- |
| Download format (besides `DOWNLOAD_MODE_CHUNK` and `DOWNLOAD_MODE_RAW`) or live-catalogue protocol (besides `branch-build`) | `ichigo-downloads/src/sources/` (`repository.rs`, `live.rs`), `portal.rs` (`parse_source`), an `ichigo-installer` method |
| Feature the settings window must offer (like `fps_unlock`) | `ichigo-games/src/portal.rs` (parse it), the page that offers it |
| Option kind (besides `choice`, `toggle`, `number`, `text`) | `portal.rs` (`OptionKind`), `options.rs`, `option_controls.rs` |
| Kind of launcher ticket (besides AES-CBC text in a shared-memory mapping) | `ichigo-games/src/ticket.rs` (parse it), `ichigo-launcher/src/ticket.rs` and `helper/ticket.c` (hand it over) |
| Common setting a constraint can disable | `option_controls.constrain_common("<id>", ...)` in `game_settings.rs` |

Guard rails: the `game-catalog` rule of `check-contracts.py` fails if a game id or `biz` of the portal's fixtures appears as a literal in non-test code, or if per-game text (`catalog-*`, `tag-*`, `voice-pack-*`) comes back to the Fluent files. The tests use `crates/ichigo-games/fixtures` (copies of real manifests; refresh with `build-aux/sync-fixtures.sh <game-manifests checkout>` and keep the list in `fixtures.rs` in step).

## Add or change a launcher preference

`Preferences` (`crates/ichigo-core/src/settings.rs`) is stored in a key file by hand-written string keys. The round-trip test in the same file lists every field in a struct literal, so adding a field stops it from compiling until you give the field a non-default test value; it then fails if `save_preferences_to` or `load_preferences_from` forgets the field. Touch all of:

1. the struct and its `Default`;
2. `load_preferences` (key and fallback) and `save_preferences` (same key);
3. the dialog in `crates/ichigo-ui/src/menu.rs` (the screenshot fields live in their own group, `screenshot_settings.rs`, and return a `ScreenshotChoice` that `menu.rs` reads when the dialog closes): the widget, its initial value from `preferences`, and where the dialog builds the `Preferences` it saves. For an enum, keep the index mapping equal to the enum order;
4. both Fluent catalogs for any new label (`check-contracts.py` fails on a missing id);
5. whoever reads it (`load_preferences().<field>` at the point of use; there is no change notification, so a value read once at startup is stale until the next start).

The test catches a missing step 1 or 2. Nothing catches a missing step 3 (the dialog never reads or writes the field) or step 5.

## Add a state, a button mode or a progress phase

Read [STATE_MACHINES.md](STATE_MACHINES.md) first. The pure `derive` function and its truth-table test live in a GTK-free crate (`ichigo-downloads/src/page_state.rs`, `ichigo-runners/src/states.rs`); the widgets only draw what `apply_action` is told. Add the variant, extend the truth table until it fails, then make it pass; update the diagram in STATE_MACHINES.md. Do not renumber `UiPhase`. Nothing catches a diagram that was not updated.

## Add a background thread, a timer or a global

- A thread that outlives its caller needs a stop condition (an `AtomicBool`, a channel closing, a widget that is gone). Timers (`glib::timeout_add_local`) hold a weak reference to their widget and return `ControlFlow::Break` once it is gone; copy that shape.
- Two threads handing a resource to each other (a process started by one, stopped by the other) must use `ichigo-launcher/src/handoff.rs`, not a flag check followed by a store.
- A `static` or `thread_local!` needs a row in [ARCHITECTURE.md](ARCHITECTURE.md#global-state) (checked). Decide first whether it is a registry lock (short) or a single-flight lock (held across slow work); the page explains the difference.
- Never hold two of those locks at once.

## Add a runner provider

Add the variant to `RunnerProvider` and to `RunnerProvider::ALL` (`crates/ichigo-runners/src/model.rs`; `ALL` is also the order the UI lists them). Every `match` over the enum is exhaustive, so the compiler lists the remaining places. A new provider also needs the release source in `ichigo-runners/src/service.rs`.

## Add a symbolic icon, a dependency, a crate

- Icon: `src/resources/icons/scalable/actions/<name>-symbolic.svg` (checked by `check-icons.py`).
- Dependency: declare it once in the root `[workspace.dependencies]`; member crates say `name.workspace = true`.
- Crate: add its row to the table in [ARCHITECTURE.md](ARCHITECTURE.md#crates-at-a-glance); `check-contracts.py` (rule `crate-deps`) fails when the table and the `Cargo.toml` files disagree.

## Touch `crates/ichigo-installer`

It is a separate repository. Commit and push it first, then bump the gitlink here, and say so in your summary. See [DEVELOPMENT.md](DEVELOPMENT.md#the-ichigo-installer-dependency).

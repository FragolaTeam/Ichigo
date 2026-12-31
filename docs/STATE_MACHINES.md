# State machines

Ichigo is full of small life cycles: an install that can pause, a game that can be starting or running, a runner that can be updating. Most of them used to live only in boolean flags and in the text of a button. This page names them, draws them, and says where each one is decided in the code.

Read it before changing any button, progress bar or life-cycle logic. It is written for contributors and for coding agents: state names below are the exact identifiers to search for.

## At a glance

| # | Machine | States live in | Explicit in code? |
| --- | --- | --- | --- |
| 1 | [Game page main button](#1-game-page-main-button) | `ichigo_downloads::ActionState` | Yes: pure `derive_page`, drawn by `apply_action`, covered by tests |
| 2 | [Download operation](#2-download-operation) | `ichigo_downloads::OpPhase` | Yes: one lock, one `op_phase()` |
| 3 | [Progress phase](#3-progress-phase) | `ichigo_downloads::UiPhase` | Yes: typed enum, numbers unchanged |
| 4 | [Update and pre-download offers](#4-update-and-pre-download-offers) | `update_offer`, `preload_offer` + `PreloadDiskState` in `library_game.rs` | Yes for visibility (`PageView::update_visible` / `preload_visible`), for when to ask again (`offer_check`) and for whether a pre-download is worth offering (`preload_worth_offering`); the answers themselves stay in the page |
| 5 | [Runner update](#5-runner-update) | `ichigo_runners::RunnerUpdateState` | Yes: pure `derive`, drawn by `RunnerUpdate`; feeds machine 1 through `RunnerButton` |
| 6 | [Runners page install / remove](#6-runners-page-install--remove) | `ichigo_runners::RunnerRowState` | Yes: pure `derive` over `installed`, `busy` and the install tracker |
| 7 | [Launch and running](#7-launch-and-running) | `launching` flag + `RUNNING_GAMES` | Through machine 1: `Starting` and `Running` are `ActionState`s; the flag and the launcher registry are its inputs |
| 8 | [Screenshot key button](#8-screenshot-key-button) | `ichigo_core::screenshot::KeyCapture` | Yes: pure `step`, drawn by `KeyControl` in `screenshot_settings.rs`, covered by a truth-table test |
| 9 | [Screenshot shortcut](#9-screenshot-shortcut) | `ichigo_core::screenshot::ShortcutPhase` | Yes: pure `shortcut_step`, fed by `screenshot_service.rs`, covered by a truth-table test |

Already explicit and unchanged: the on-disk `GameState` / `Unfinished` and `InstallState` of `ichigo-installer`, its `Phase`, `Outcome` / `StepState` of the details window, and `RunnerStage`.

## 1. Game page main button

One button on the game page, seven looks. The decision is a pure function in `crates/ichigo-downloads/src/page_state.rs`:

```rust
derive_page(&PageInputs) -> PageView { action: ActionState, runner: RunnerButton }
```

`PageInputs` is plain data: the operation phase, whether unfinished work is on disk, whether the game is complete, whether a launch is under way, whether the game runs, and the runner-update flags. The page tick (every 250 ms) fills it in, and `crates/ichigo-ui/src/action_button.rs::apply_action` is the only code that writes the button's label, icon, tooltip and sensitivity. `apply_action` also stores the state's name as the widget name, so the tick can tell what is shown, and the GTK inspector shows it too.

```mermaid
stateDiagram-v2
    [*] --> Install: nothing on disk
    [*] --> Play: game complete
    [*] --> Resume: unfinished work on disk
    Install --> Pause: click (install starts)
    Resume --> Pause: click (resume starts)
    Play --> Pause: update / pre-download starts
    Pause --> Pausing: click
    Pausing --> Resume: worker stopped
    Pause --> Applying: patches start
    Applying --> Play: finished
    Pause --> Play: finished
    Play --> Starting: click
    Starting --> Running: process started
    Starting --> Play: launch failed
    Running --> Play: game exits
```

| State | Label | Interactive | Chosen when |
| --- | --- | --- | --- |
| `Install` | Install | yes | idle, nothing on disk |
| `Resume` | Resume | yes | `OpPhase::Paused`, or idle with unfinished work on disk |
| `Pause` | Pause | yes | `OpPhase::Running` |
| `Pausing` | Pausing… | no | `OpPhase::Pausing`: pause requested, worker not stopped yet |
| `Applying` | Applying | no | `OpPhase::Patching` |
| `Play` | Play | yes | idle, game complete |
| `Starting` | Starting… | no | idle, `launching` |
| `Running` | Running | no | idle, game process running |

The first matching row wins, top to bottom: operation phase, then unfinished work, then launching, then running, then complete, then install.

`RunnerButton` is a second output of the same function. `Update` replaces "Play" only while the page is idle (complete, no operation, nothing to resume, not launching, not running). `Cancel` shows for as long as a runner update runs, whatever else is going on.

Invariants (all asserted in the tests of `page_state.rs`, over every one of the 1280 input combinations):

- A running, pausing, paused or patching operation always decides the main button.
- "Update runner" is never shown over a main button that is not "Play".
- "Play" and "Install" are never offered while unfinished work is on disk.
- The game *update* and *pre-download* buttons are shown only on a complete game that is idle with nothing to resume, and only while an offer exists.
- The result agrees with the page's previous logic, except that "Resume" while the worker was still stopping is now "Pausing…", and that "Update runner" waits for a launch to finish.
- The pre-download button's rule matches the expression it replaced in every reachable world.

### Changing it

1. Add the state to `ActionState` (and `name()` / `is_interactive()`).
2. Decide when it applies in `derive_page` and add the input it needs to `PageInputs`.
3. Draw it in `apply_action` and add its strings to `i18n/en` and `i18n/es`.
4. Extend the truth-table tests. They fail on any combination you forgot.

Never write the button's look from a click handler directly: call `apply_action`.

## 2. Download operation

An install, update, repair or pre-download of one game. The registry in `crates/ichigo-downloads/src/state.rs` keeps the worker's stop flag and the UI state of every game in one map behind one lock, and `op_phase(game_id)` reads them together.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Running: worker registered
    Running --> Patching: patches start
    Patching --> Idle: finished
    Running --> Idle: finished or failed
    Running --> Pausing: pause_game()
    Pausing --> Paused: worker stopped, files kept
    Paused --> Running: resume (a new worker)
    Paused --> Idle: operation cleared
```

- `Patching` cannot be paused. `pause_game` refuses and logs `[pause] ignored`.
- `Pausing` is the stretch between asking and the worker really stopping. Before this state existed the page showed "Resume" during it, and pressing it did nothing.
- A failure clears the state (no phantom "paused"); the `.ichigo-installing` marker still allows a retry.
- `is_downloading`, `is_patching`, `ui_state`, `pause_game` and `shutdown` are thin readers of the same registry.

The details window has its own record of the same run (`Outcome::Running / Completed / Paused / Failed`, `StepState` per phase) in `details.rs`. It is a report, not a second source of truth: nothing decides from it.

## 3. Progress phase

`DownloadProgress.phase` used to be a bare `u8` (`PATCHING_PHASE = 6`). It is now `UiPhase`, with the same numbers, so nothing stored or compared by number changes.

| `UiPhase` | Value | From `ichigo_installer::Phase` |
| --- | --- | --- |
| `Preparing` | 0 | `Resolving` |
| `Verifying` | 1 | `Verifying` |
| `Downloading` | 2 | `Downloading` |
| `Installing` | 3 | `Extracting` |
| `Validating` | 4 | (no installer phase maps here; kept for its label) |
| `Finishing` | 5 | `Finalizing` |
| `Patching` | 6 | `Patching` |

The numbers are not in the installer's order (patching is 6 although it comes before finalizing). Do not renumber them: they are part of the old API.

## 4. Update and pre-download offers

Two small round buttons sit beside "Play": *Update game* and *Pre-download*. Whether each is on offer is learned from the servers, off the UI thread, and kept in the page: `update_offer` (a bool) and `preload_offer` (the published version, if any) plus `PreloadDiskState { fully_downloaded, installed, cached }`. Whether each is *shown* is decided by `derive_page` (`PageView::update_visible`, `preload_visible`) from one rule: the game is complete, idle (`OpPhase::Idle`) and has nothing to resume, and an offer exists. A paused pre-download therefore hides the button and leaves the main button to offer "Resume".

```mermaid
stateDiagram-v2
    [*] --> Unknown
    Unknown --> NoOffer: lookup says nothing is published
    Unknown --> Offered: lookup says version V
    NoOffer --> Offered: re-check finds one
    Offered --> NoOffer: re-check finds none
    Offered --> Hidden: V installed or already cached
    Offered --> Downloading: button pressed
    Downloading --> Unknown: operation ended, ask again
```

Two pure functions in `crates/ichigo-downloads/src/page_state.rs` decide the rest, both covered by tests that also compare them with the inline rules they replaced:

- `offer_check(was_active, active, since_last_check, recheck_every) -> OfferCheck` (`Keep`, `Ask`, `ForgetAndAsk`) is called once per tick by the page. `ForgetAndAsk` is returned right after an operation ends; `Ask` once the interval has passed while idle; never while an operation is active.
- `preload_worth_offering(offered, installed, cached)` feeds `PageInputs::preload_offered`: a published pre-download is worth offering only if it is neither the installed version nor the one already in the pre-download cache.

In the code `Unknown` and `NoOffer` are not told apart: `update_offer == false` and `preload_offer == None` both mean "show nothing", before the first answer as well as after an answer of "nothing published". The diagram keeps `Unknown` because it explains why the button is absent right after an operation. Do not rely on telling them apart.

The lookups run when the page opens, after every operation ends (the old answer is dropped first, so no stale button shows) and every 30 minutes while idle. Before this change the update lookup ran once, at page open, so the update button stayed hidden after an install and could not appear while the launcher stayed open. A failed lookup keeps the previous answer, and only one lookup of each kind runs at a time.

## 5. Runner update

`RunnerUpdateState` in `crates/ichigo-runners/src/states.rs` (no GTK, no I/O), used by `RunnerUpdate` in `crates/ichigo-ui/src/runner_update.rs` in the updatable-runners mode. `RunnerUpdateState::derive(pending, updating, cancel_requested)` is the only place that decides it; `RunnerUpdate::state()` feeds it.

```mermaid
stateDiagram-v2
    [*] --> Hidden
    Hidden --> Available: newer runner than the game's
    Available --> Hidden: game's runner is current
    Available --> Updating: click (no game running)
    Updating --> Cancelling: click Cancel
    Updating --> Available: failed (error shown)
    Updating --> Hidden: finished
    Cancelling --> Available: stopped
```

| State | Button | Interactive |
| --- | --- | --- |
| `Hidden` | not shown | – |
| `Available` | Update runner | yes |
| `Updating` | Cancel | yes |
| `Cancelling` | Cancelling… | no |

`Updating` has three visible steps (`RunnerStage`: downloading, extracting, removing old). Once the new runner is installed the clean-up is not interrupted, because the previous runners are only deleted after it. `Cancelling` used to be implicit (the button was only greyed out); it now has its own label and tooltip. The machine feeds machine 1 through `runner_updating` and `runner_update_pending`.

## 6. Runners page install / remove

`RunnerRowState::derive(installed, busy, installing)` in `crates/ichigo-runners/src/states.rs` decides each row's single button. `installing` is `None` when the runner is not installing, otherwise whether the stop was already requested; it comes from the page's tracker and cancel registries (`TRACKERS`, `CANCELS` in `pages/runners.rs`). The code states the invariant itself: a cancel entry exists exactly while that runner is installing.

```mermaid
stateDiagram-v2
    [*] --> NotInstalled
    NotInstalled --> Installing: Install
    Installing --> Installed: finished
    Installing --> Cancelling: Cancel
    Cancelling --> NotInstalled: stopped (partial files removed)
    Installing --> NotInstalled: failed
    Installed --> Removing: Remove
    Removing --> NotInstalled: done
```

| State | Button | Interactive |
| --- | --- | --- |
| `NotInstalled` | download | yes |
| `Installing` | cancel | yes |
| `Cancelling` | cancel | no |
| `Installed` | remove | yes |
| `Removing` | remove | no |
| `Settling` | download | no (marked busy while the row is about to be rebuilt) |

The row button's widget name is the state's name (`installing`, `cancelling`, ...), visible in the GTK inspector.

## 7. Launch and running

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Starting: Play pressed (launching = true)
    Starting --> Running: LaunchEvent::Started(Ok)
    Starting --> Idle: LaunchEvent::Started(Err), error shown
    Running --> Idle: LaunchEvent::Exited
```

`GameLauncher::launch` registers the game in `RUNNING_GAMES` before it returns, so `is_running` is already true when `Started(Ok)` arrives, and `Exited` is sent after the game is removed from it. The page therefore needs only one local flag (`launching`, between the click and `Started`); "running" is read from the launcher. While running, a game inside the Flatpak sandbox holds the application alive (`application.hold()`) until it exits, and the launch-behavior preference decides whether the window is hidden, kept or closed.

## 8. Screenshot key button

The button in the preferences that records the key which takes a screenshot (click it, press a key), as Minecraft does. The behavior is a pure function in `crates/ichigo-core/src/screenshot.rs`:

```rust
step(KeyCapture, &CaptureEvent) -> CaptureStep { state, assigned: Option<String>, consumed: bool }
```

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Listening: Clicked
    Listening --> Idle: Clicked (cancel)
    Listening --> Idle: Escape without modifiers (cancel)
    Listening --> Listening: only a modifier key
    Listening --> Idle: any other key (stored)
    Listening --> Idle: focus lost
```

`Idle` shows the current key (`Ctrl+F12`); `Listening` shows "Press a key…". `consumed` tells the dialog's key controller (capture phase) to stop the key press, so that Escape does not also close the dialog and Enter or Space can be chosen as the key. Escape together with a modifier is a real choice (`CTRL+Escape`). Whatever is stored passes `is_valid_trigger`, and so does the value read back from the preferences file (anything else becomes `F12`).

## 9. Screenshot shortcut

Whether the desktop has been asked for the screenshot key (GlobalShortcuts portal), and what it answered. Pure function in `crates/ichigo-core/src/screenshot.rs`, performed by `crates/ichigo-ui/src/screenshot_service.rs`:

```rust
shortcut_step(&ShortcutPhase, &ShortcutEvent) -> ShortcutPhase
```

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Registering: Start
    Registering --> Active: Registered
    Registering --> Unavailable: Failed
    Active --> Registering: Start (key changed)
    Unavailable --> Registering: Start
    Registering --> Registering: Start
    Idle --> Idle: Stop
    Registering --> Idle: Stop
    Active --> Idle: Stop
    Unavailable --> Idle: Stop
```

`Idle` is the state until a game starts (the launcher asks the desktop for nothing before that), and again after `Stop`, when screenshots are turned off in the preferences. When to send `Start` or `Stop` is `shortcut_change`. `Registering` is the portal call in flight (the desktop may ask the user to confirm). `Active` holds the key as the desktop describes it, which can differ from the one chosen in the preferences (the desktop owns the binding); the preferences show it. `Unavailable` means the desktop has no global shortcuts or the user refused; it is not final, the next `Start` tries again. An answer that arrives outside `Registering` is stale and changes nothing; the service also drops answers of an older registration with a generation number, because two registrations can overlap.

## Logs

Every change of the main button is logged once:

```text
[game-page] genshin-impact: play -> pause (operation: Running)
[game-page] genshin-impact: pause -> pausing (operation: Pausing)
[game-page] genshin-impact: pausing -> resume (operation: Paused)
```

Runner updates log `[runner-update] available -> updating`, `updating -> cancelling` and `finished (now <state>)`.

`[pause]` lines come from the registry (`requested`, `ignored: patches are being applied`), and the worker logs `paused after …` when it really stops. Together they show the whole stop latency of a pause.

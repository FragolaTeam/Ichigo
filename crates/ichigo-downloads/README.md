# ichigo-downloads

Install, update and repair jobs for games.

## Modules

- `sources`: decides what to download and whether an update exists, from the game's download manifest (`repository.rs`) and, when declared, its live catalogue (`live.rs`).
- `worker` and `operation`: run a job on a worker thread through `ichigo-installer`, with cancel and pause.
- `state`: progress and UI state for each game, shared with the interface. One registry behind one lock; `op_phase()` reports `OpPhase` (`Idle`, `Running`, `Patching`, `Pausing`, `Paused`) and `UiPhase` types the progress phase.
- `page_state`: the game page's main button as a pure state machine (`derive_page`, `ActionState`, `RunnerButton`) plus the offer rules (`offer_check`, `preload_worth_offering`). No GTK, no I/O, tested as truth tables.
- `metadata`: install markers and version files written next to the game.

## Public API

The public API is in `lib.rs`: `install_game`, `update_game`, `repair_game`, `is_downloading`, `ui_state`, `op_phase`, `derive_page` and more.

The state machines are described in [docs/STATE_MACHINES.md](../../docs/STATE_MACHINES.md).

## Notes

This crate has no GTK dependency. Progress travels over `async-channel`.

# ichigo-runners

Wine/Proton runners.

## Modules

- `model`: `Runner`, `RunnerProvider`, `RunnerStage` (the steps an install or update reports) and `prefix_name`, which picks the prefix folder of a runner (see below).
- `service`: `RunnerService`. It lists, downloads, installs and removes runners, and extracts archives. Installs take a cancel flag, and a cancelled install leaves nothing behind. It also remembers the newest release of each provider (`latest`, `pending_update`) and can update to it (`update_runner`).
- `states`: `RunnerUpdateState` (the game page's "Update runner" button) and `RunnerRowState` (a row of the runners list) as pure functions of the flags the interface keeps. No GTK, no I/O. See [STATE_MACHINES.md](../../docs/STATE_MACHINES.md).

## Updatable runners

The launcher has two ways to keep runners and prefixes (see [ARCHITECTURE.md](../../docs/ARCHITECTURE.md#runner-modes)). In the default one, each runner version has its own prefix, named after the runner. In the *updatable runners* mode, `prefix_name` returns `<provider>-rolling` (for example `dwproton-rolling`) whatever the version, so the prefix carries over to every new runner.

`RunnerService::update_runner` installs the newest release and then deletes every other version of its provider (`remove_other_versions`). It never deletes anything unless the new runner is installed, so a cancelled or failed update leaves the old runner usable.

## Dependencies

`ichigo-core`. It uses no GTK.

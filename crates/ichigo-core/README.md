# ichigo-core

The shared foundation of Ichigo. It has no UI and no game logic.

## Modules

| Module | Purpose |
| --- | --- |
| `datadir` | Where the installed data is, relative to the running binary, so a tree can be moved (`resolve_pkgdatadir`) |
| `screenshot` | Rules for screenshots, without GTK: the per-game folder and file names, the default folder, the stored key (`format_trigger`, `is_valid_trigger`), `store` (the only code that creates the folders), `latest_launched`, and the pure machines of the key button (`KeyCapture`, `step`) and of the registered shortcut (`ShortcutPhase`, `shortcut_step`) |
| `settings` | Data directories (`data_dir`, `runners_dir`, `prefixes_dir`, ...), launcher preferences, and Flatpak detection |
| `format` | Pure text formatting of sizes and durations (`size_label`, `clock_duration`), tested without a display |
| `fs` | Filesystem helpers (`find_file`, `dir_size`) |
| `http` | User-agent strings and the addresses of the game portal |
| `net_policy` | How to be a polite client of a host that rate-limits (GitHub): when a cached copy can be used without a request (`Validators`, `Want`, `is_current`), what a `429` and its `Retry-After` mean (`parse_retry_after`, `block_duration`) and the per-host gate that remembers it, on disk, across restarts. No sockets: the HTTP code is `ichigo-games::http_cache` |
| `system` | Host probes (`/dev/ntsync`) |

## Dependencies

It depends only on `glib` (for GKeyFile and XDG directories) and `anyhow`.

Every other `ichigo-*` crate may depend on `ichigo-core`. It must not depend on any of them.

- `access`: whether a folder is reachable from the Flatpak sandbox, and how a chosen folder is stored (see [docs/PERMISSIONS.md](../../docs/PERMISSIONS.md)).

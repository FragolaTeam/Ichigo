# ichigo-games

The game registry (filled from the game portal at runtime) and the per-game library data.

## Modules

- `portal`: pure parser of the portal's files (`catalog.json`, `game.json`, vocabularies, common settings): text in, typed data out. Invalid games are errors, unknown features/options are ignored.
- `portal_source`: updates the portal's files on disk (asking for a file only when the catalog's `revisions` say it changed), keeps the last good copy, assembles a registry snapshot with per-game error isolation (`init`, `refresh`, `status`, `revision_of`).
- `http_cache`: the one way portal files and manifests are fetched: a current copy costs no request, `ETag` revalidation, one request at a time, `429` obeyed through `ichigo_core::net_policy`, a body validated before it replaces the copy.
- `manifest`: the download manifests (`<biz>.json`) shared by the artwork, the update checks and the installs (`game_manifest`, `Freshness`).
- `catalog`: the registry the rest of the launcher reads (`games()`, `by_id`, `GameCatalogEntry`). Empty until the portal has been read; names no game.
- `ticket`: the `launch.launcher_ticket` block (`TicketSpec`) declared by a game's manifest.
- `options`: what the manifest-declared options mean for a game: effective values, launch arguments, disabled settings, report lines.
- `fixtures` (tests / feature `test-fixtures`): a registry built from copies of real manifests in `fixtures/`.
- `environment`: reads environment variables out of pasted text (`parse_assignments`): `A=1 B=2;C=3 %command%` gives three pairs, anything that is not a list of assignments gives `None`. The rules are in the module doc.
- `library`: library membership, per-game settings (`GameSettings`, loaded and saved as a GKeyFile), the settings enums (`SyncMode`, `FsrQuality`, `DxvkHud`, ...) and `split_command`.
- `wishes`: finds the wish-history link of the games whose manifest declares `features.wish_history`, in the game's web cache (`find_wish_link`, `WishLinkError`). `GameCatalogEntry::wish_history` says which games support it.

## No translated text here

This crate holds no translations of its own. Texts that belong to the launcher's settings enums are Fluent message IDs (`label_id()`) translated by the application in `src/labels.rs`; texts that belong to a game (title, description, tags, option labels, voice languages) arrive already translated per language from its manifest and are picked with `catalog::text`. This keeps the crate free of the UI and i18n layer, so the launcher, downloads and UI crates can all share it.

## Dependencies

`ichigo-core`, `glib`, `anyhow`, `reqwest` (blocking, portal files and manifests only) and `serde_json`.


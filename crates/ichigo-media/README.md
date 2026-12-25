# ichigo-media

Game artwork and images.

## Modules

- `backgrounds`: downloads and caches the background, animated background and overlay of each game. Their addresses come from the `assets` of the game's manifest (see "Game manifests" in DEVELOPMENT.md), read through `ichigo_games::manifest` so the manifest is shared with the update checks instead of downloaded again, in the launcher's language (`en` or `es`, `en` when missing); this crate does not build or look up any artwork address itself.
- `screenshots`: game screenshot gallery data and refresh.
- `portal_media`: images the portal references by URL (icons, posters, tag icons): downloaded once into the data directory and then asked about only when the catalog's revision of the picture changes (or, with no revision, once a day with its `ETag`); offline-safe, and it stops asking while the host says `429`. The HTTP side is `ichigo_games::http_cache`. No decoding, no GTK.
- `images`: AVIF and WebP decoding, plus `gdk::Paintable` and `gdk::Texture` helpers (GTK), including `url_paintable` for the pictures of `portal_media`.

## Dependencies

`ichigo-core`, `ichigo-games`, `ichigo-locale` and GTK 4.

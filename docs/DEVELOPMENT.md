# Development

This page is for contributors. Coding agents should read [AGENTS.md](../AGENTS.md) first. It covers the checks CI runs, the external `ichigo-installer` dependency, the release version rules, and the dependency-audit notes. For the project layout, see [ARCHITECTURE.md](ARCHITECTURE.md). For how to build from source, see the [README](../README.md#building-from-source). For Flatpak packaging, see [build-aux/README.md](../build-aux/README.md).

## Run the checks

Run these commands from the repository root. They are the same checks CI runs. `build-aux/check.sh` runs all that this machine can and lists the ones it had to skip (`--strict` fails on a skip).

```sh
cargo fmt --all -- --check
cargo build --workspace --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
python3 build-aux/check-version.py <meson version> Cargo.toml data/io.github.FragolaTeam.Ichigo.metainfo.xml.in
python3 build-aux/check-icons.py .
python3 build-aux/check-contracts.py .
```

`check-contracts.py` needs only python3 and runs in under a second. It turns the architectural rules of [ARCHITECTURE.md](ARCHITECTURE.md) and [AGENTS.md](../AGENTS.md) into checks, one output line per rule: i18n parity, dependency boundaries (`crate-deps`, `gtk-free`, `workspace-deps`), global state, game catalog completeness, state enums documented, documentation links, test presence for logic files, file size, and a few code-quality bans (`unwrap`, debug output, unapproved lint suppression, public statics). The header of the script documents every rule and what is deliberately not checked. A line can opt out of a line-level rule with a trailing `// contracts: allow <reason>`; the reason is mandatory.

`<meson version>` is the `version:` value in `meson.build` (for example `1.0.0`).

Two shorter commands are handy while you work:

```sh
cargo fmt --check
cargo check --workspace
```

To iterate on a single crate:

```sh
cargo check -p ichigo-launcher
cargo test -p ichigo-downloads
```

### Run the tests without GTK

`ichigo-media` and `ichigo-ui` need GTK 4 and libadwaita to compile. The other crates only need the glib development files, so on a machine without the GTK stack you can still run their tests:

```sh
cargo test -p ichigo-core -p ichigo-games -p ichigo-locale -p ichigo-runners -p ichigo-downloads -p ichigo-launcher
cargo test -p ichigo-installer   # its git dependency (ichigo-patcher) must be fetchable once
```

This is why decision logic (the state machines in [STATE_MACHINES.md](STATE_MACHINES.md)) lives in these crates as pure functions: it can be tested without a display. Tests must not need the network or a display; the CI step `cargo test --workspace --locked` runs all of them.

Before a release, run the same checks and also inspect `git diff --check`. Run `cargo tree --workspace` when you audit dependencies. Remove a dependency only after you have checked all feature-gated and target-specific uses of it.

### Generate `src/config.rs`

Meson generates `src/config.rs`. If you build without Meson, create the file by hand:

```sh
printf 'pub static VERSION: &str = "1.0.0";\npub static PKGDATADIR: &str = "/usr/share";\n' > src/config.rs
```

### Known build issue: JavaScriptCoreGTK

`cargo check --workspace --all-targets` can stop before it reaches any project code. It fails while building `javascriptcore6-sys` because `pkg-config` cannot find `javascriptcoregtk-6.0.pc`. Install the matching JavaScriptCoreGTK development package for your distribution (CI uses the Ubuntu packages listed in `.github/workflows/ci.yml`), then run the check again.

If you cannot install it, the workspace is not compile-verified on your machine. Run the GTK-free tests above, and say in your pull request or summary which checks you could not run.

## The `ichigo-installer` dependency

The install engine lives in its own repository, <https://github.com/FragolaTeam/ichigo-installer>. It is linked as a git submodule at `crates/ichigo-installer`, and the root `Cargo.toml` declares it once, as a path dependency in `[workspace.dependencies]`. The commit recorded in the submodule (the gitlink) is the pin, so builds are reproducible until someone bumps it on purpose.

Clone with `git clone --recurse-submodules`, or run `git submodule update --init` in an existing clone. CI checks out submodules recursively. The workflow is [`ci.yml`](../.github/workflows/ci.yml).

To update it, move the submodule to the commit you want and commit the new gitlink:

```sh
git submodule update --remote crates/ichigo-installer   # take the newest commit of the submodule's tracked branch
git add crates/ichigo-installer
```

Dependabot (`gitsubmodule` ecosystem, see [`dependabot.yml`](../.github/dependabot.yml)) also opens pull requests for this pin. If the update changes the installer's dependencies, `Cargo.lock` changes too, so refresh the offline Flatpak sources and commit both files:

```sh
build-aux/update-cargo-sources.sh
```

To work on the installer and the launcher together, edit files directly in `crates/ichigo-installer`: it is a normal git checkout. Commit and push inside the submodule first, then commit the new gitlink in this repository.

## Release a version

The current version is the `version:` in `meson.build` (this page does not repeat it, so it cannot go stale). It lives in four places, and `check-version.py` fails when they differ:

1. `version` in `meson.build`
2. `version` under `[package]` in the root `Cargo.toml`
3. `version` under `[workspace.package]` in the root `Cargo.toml`
4. The newest `<release>` entry in `data/io.github.FragolaTeam.Ichigo.metainfo.xml.in`

`Cargo.lock` also lists the workspace crates at that version.

To release: bump the version in `meson.build` and `Cargo.toml`, and add a `<release>` entry to the metainfo file. `meson test` fails if they disagree. For the Flatpak steps, see [build-aux/README.md](../build-aux/README.md).

## Launch behavior and translations

The launch behavior preference takes the values `hide` (default), `keep-open` and `close`. See [ARCHITECTURE.md](ARCHITECTURE.md#launch-behavior-preference) for what each one does.

If you add translations or change the preference UI:

- Update both the English and the Spanish Fluent catalogs.
- Keep the enum order and index mapping in `crates/ichigo-core/src/settings.rs` aligned with `crates/ichigo-ui/src/menu.rs`.

For the application icon, see the [`data/` README](../data/README.md#application-icon).

## Dependency audit (release preparation)

Run `cargo machete` before you remove a direct dependency. The audit for the 1.0.0 release reported no unused dependencies.

Before you change the manifest or the lockfile, inspect:

```sh
cargo tree --workspace --edges normal
cargo tree --workspace --edges build
cargo tree --workspace --duplicates
```

Duplicate transitive versions are not automatically removable. This is especially true when `ichigo-installer` pulls them in.

## Visibility

Items that no other crate uses are `pub(crate)`, so the compiler reports them when they become dead code. The last pass tightened `resolve_update` and `update_available` (`ichigo-downloads`), `prefetch_for_runner` and `required_runtime` (`ichigo-runners`), the `EXTENSION_ID` constants and the `GamescopeSource` / `MangohudSource` enums (`ichigo-launcher`), `ensure_games_dir`, `games_dir` and `settings_path` (`ichigo-games`), `background_dir`, `find_catalog_resource`, `texture_from_bytes` and `webp_dimensions` (`ichigo-media`) and `preferences_path` (`ichigo-core`).

Before tightening something else, search the whole workspace for its name (`grep -rnw name crates src`) and check that no `pub use`, doc test or integration test in `tests/` reaches it.

`ichigo_media::backgrounds::BackgroundAssets` stays `pub` on purpose: it is returned by the public `cached_backgrounds` and `update_background`, which `ichigo-ui` calls and whose fields it reads. A type that appears in a public signature must be at least as visible as the function (the same goes for `Backend`, `DownloadJob` and `InstallPlan`): tighten the functions first, then the type.


## ichigo-patcher (LDiff pre-downloads and updates)

`ichigo-installer` applies HoYoverse LDiff patches with
[`ichigo-patcher`](https://github.com/FragolaTeam/ichigo-patcher), our fork of TwintailTeam's
`hdiffpatch-rs`. It is a plain git dependency of `crates/ichigo-installer/Cargo.toml`, pinned by
`rev`, so there is no adapter crate and no vendoring script any more (`crates/hdiffpatch-rs` and
`scripts/vendor-hdiffpatch.sh` are gone).

To take a newer ichigo-patcher, bump `rev` in the installer, then refresh the lock file and the
offline Flatpak sources (the git source is part of `Cargo.lock`, so Flathub builds need it):

```bash
# in crates/ichigo-installer/Cargo.toml: rev = "<new commit>"
cargo update -p ichigo-patcher
cargo check -p ichigo-installer
./build-aux/update-cargo-sources.sh  # refresh Flatpak's offline Cargo source cache
```

`crates/ichigo-installer` is a submodule: commit and push the `Cargo.toml` change inside it first,
then commit the new gitlink here together with `Cargo.lock` and `cargo-sources.json`.

HoYoverse LDiff pre-downloads fetch the LDiff protobuf manifest, then download each required
patch range with HTTP Range requests from `<file_path>/<patch_id>`. Ranges are persisted under
`<game>/.ichigo-preload/ldiff`; they are not applied during pre-download, so the live installation
remains launchable until the user performs the update. The ranges are streamed to disk and progress is
reported live (bytes counted as they arrive, smoothed network speed every 250 ms, same `SpeedMeter` as the
Sophon engine), so the UI shows real traffic during the pre-download instead of 0 B/s.
`ichigo-installer::ldiff::apply_cached_manifest_for_url`
provides the verified HDiff application step for the subsequent update flow.

A live update (`ichigo-downloads/src/operation.rs`) runs its jobs one after the other and patches
every LDiff job **as soon as it is downloaded**, before the next job downloads anything
(game data, then each voice pack: download, patch, download, patch...). Patching therefore has
priority over fetching more content, and a later job failing never leaves the game half-updated:
a voice pack whose LDiff cannot be downloaded or applied falls back to its own full Sophon
manifest while the already patched game stays as it is; only a failure of the game's own LDiff
redoes the whole plan through Sophon. Before downloading an LDiff job the update asks
`ldiff::is_cached_for_url` (local, no network) whether the manifest and every patch range are
already in `.ichigo-preload/ldiff`: that is the case after a pre-download, and then the job is
applied straight away without any download. The status line (and the details window) names each
step with the job's position: "Downloading game data (1/2)", "Patching game data (1/2)",
"Downloading ja-jp voice pack (2/2)", "Patching ja-jp voice pack (2/2)".

Applying those patches is local disk work, not a download, so it has its own `Phase::Patching`
(the launcher treats it as non-abortable, see below) and announces every patch through `Reporter::patch`
(`PatchStep`: position, size of the resulting file, bytes done / total). The launcher shows it as
follows: the operation details window turns its network speed monitor into a square wave with one
fixed-width step per patch, as tall as the patch is heavy, with patch-based stats; the main action
button becomes a locked "play" button (`downloads::is_patching`; `pause_game` refuses meanwhile);
and closing the launcher shows a dedicated warning instead of the download one.

### How the launcher honours a stop during Patching

ichigo-installer's `Phase::is_critical()` is only `Finalizing`. `Patching` is cooperative there:
`ldiff::apply_cached_manifest_with` checks the cancel flag **between files** and returns
`InstallError::Cancelled`; a single HDiff application cannot be interrupted. The launcher keeps its
own policy in `operation.rs` (`holds_cancel`: `Patching` or `Finalizing`): it does not drop the job
future in those phases (that would orphan the blocking patch thread), it waits for the installer to
stop on its own, which takes at most one file. The typed `Cancelled` is recognised with
`was_cancelled` and becomes the launcher's `Cancelled(kind)`, so a stop during patching is a stop,
never a reason to fall back to a full Sophon download.

### What the launcher relies on from the installer

- Job inputs are validated by `SophonJob::validate` / `KuroJob::validate` before any I/O: the slot
  must not be blank and every URL must be `http(s)://`. `sophon_slot` and the source resolvers
  always produce such values; keep it that way when adding a source.
- Operations on the same `(game dir, slot)` serialise inside the installer (`exclusive`), so a
  second job for the same slot waits instead of racing; the launcher already runs one operation per
  game at a time.
- On-disk names (`.ichigo-preload/`, journals, stored manifests) belong to `layout.rs`; the launcher
  does not build those paths by hand and goes through `game::*` and `ldiff::*`.
- `InstallError::category()` (`ErrorCategory`) is the stable way to classify an error; do not match
  on message text. Contract details: `crates/ichigo-installer/docs/CONTRACTS.md` and
  `crates/ichigo-installer/docs/STATE_MACHINES.md`.
- The installer's `ichigo-patcher` pin lives in `crates/ichigo-installer/Cargo.toml` (`rev`).

## Game manifests

Which version of a game is current, which LDiff diffs exist for it, (for Wuthering Waves) where
its index lives and the artwork of its library page (see below) come from [FragolaTeam/game-manifests](https://github.com/FragolaTeam/game-manifests),
one `<biz>.json` per game, fetched from the `manifests` branch of `raw.githubusercontent.com/FragolaTeam/game-manifests` (the portal, `catalog.json` and `games/`, comes from `main`). The URL is built in one
place, `ichigo-core/src/http.rs` (`game_manifest_url`). The files have the same structure
as TwintailTeam's: `latest_version`, `game_versions[]` and an optional `extra.preload`.

| Game | `biz` | Live update | Pre-download |
| --- | --- | --- | --- |
| Genshin Impact | `hk4e_global` | LDiff matching the installed version, else Sophon | `extra.preload` only |
| Honkai: Star Rail | `hkrpg_global` | same | same |
| Zenless Zone Zero | `nap_global` | same | same |
| Honkai Impact 3rd | `bh3_global` | never has LDiff, so always Sophon | `extra.preload` if published |
| Petit Planet | `hyg_global` | same (the manifest publishes no diffs yet, so Sophon) | `extra.preload` if published |
| Wuthering Waves | `wuwa_global` | Kuro index (`index_file`, `res_list_url`) | none |

### Artwork

The background, animated background and overlay of every game (HoYoverse and Kuro alike) are read from the
`assets` of the manifest's current version (`latest_version`, else the last entry); the launcher builds and
scrapes nothing. `assets` has the same shape in every manifest:

```json
"assets": {
  "game_icon": "https://...",
  "en": { "game_background": "...", "game_live_background": "...", "background_overlay": "..." },
  "es": { "game_background": "...", "game_live_background": "...", "background_overlay": "..." }
}
```

The language key is the `manifest-language` message of `ichigo-locale` (`en`, `es`); a language the manifest does
not publish uses `en`. `game_icon` is not read yet. The reader is `artwork_urls` in
`ichigo-media/src/backgrounds.rs` (pure, tested with the shape above); the downloaded file is kept while the address
stored next to it (`background.url`, `background.video.url`, `background-overlay.url`) is still the manifest's.

All HoYoverse games share one code path (`ichigo-downloads/src/sources/hoyo.rs`); nothing is
per-game. `extra.preload` is the **only** source of a pre-download: its `game.diff` entry matching the installed
version, plus the full voice packs the user selected. The pre-download button stays hidden until that entry is
published in FragolaTeam/game-manifests, even when HoYoverse has already announced its own `pre_download`
branch: that branch and Sophon's `getBuild` only describe a full build and a pre-download has no full-download
fallback (it must be an HDiff). A manifest with no `extra.preload` (absent, `null` or `{}`) simply publishes no
pre-download; one that is present but has no diff for the installed version is an error. The unit tests in
`hoyo.rs` cover those shapes without the network.

### Game portal

The launcher is a portal: the list of games and everything about each one is read from game-manifests, never
compiled in. Flow (`ichigo-games/src/portal.rs` parses, `portal_source.rs` fetches and caches, `catalog.rs` is the
registry the rest reads):

1. `catalog.json` (raw GitHub URL, `ichigo_core::http::portal_catalog_url`) lists the games and the URLs of the
   shared files (tag and audio-language vocabularies, common settings).
2. Each `games/<id>/game.json` is fetched only when the catalog's `revisions` say it changed (a launcher whose
   copies are current makes **one** request, for `catalog.json`, at most once an hour); the last good copy of every
   file is kept in `<data dir>/portal/` (`catalog.json`, `tags.json`, `audio_languages.json`,
   `common_settings.json`, `games/<id>.json`, each with a `.meta` file holding its `ETag`, revision and check
   time). Start-up installs that copy before the window exists, so the launcher works offline; the network refresh
   follows in the background and the pages redraw only if something changed.
3. Images (library icon, store poster, tag icons) are downloaded on first use into `<data dir>/portal/media/` and,
   like the portal files, asked about again only when their revision changed (`ichigo-media/src/portal_media.rs`).
   Nothing is bundled.
   The download manifests (`<biz>.json`) are shared by the artwork, the update checks and the installs through
   `ichigo-games/src/manifest.rs`: background checks trust a copy for 30 minutes, an install, update or repair
   always revalidates it.

   **Request policy** (all in `ichigo-games/src/http_cache.rs`, rules in `ichigo-core/src/net_policy.rs`): a current
   copy costs no request; a changed one is asked for with `If-None-Match`; requests go one at a time; a `429`
   (or a `503` with `Retry-After`) is never retried: the host is left alone for as long as it asked (a minute,
   doubling, when it did not say), remembered in `<data dir>/portal/rate-limits` across restarts, and every
   caller keeps its cached copy. A picture that failed is not asked for again for 15 seconds. Do not add a
   `reqwest` call to GitHub anywhere else.
4. Errors stay local. A game whose manifest is missing, invalid or from a different `schema` is skipped with a log
   line and the others load; a file that fails to fetch or validate keeps its cached copy; a missing vocabulary
   only leaves tags/voice labels empty; only an unreadable `catalog.json` with no cache means "no games", which
   the pages show as loading / error (with retry) / empty states (`portal_status.rs`). Unknown features, option
   kinds and keys are ignored, as the format requires.
5. Texts are picked in the interface language (`manifest-language` of the locale), falling back to the portal's
   `default_language`.

Settings the user changed for a game's options are stored as `[Options] <option id>=<value>` in the game's
settings file (only values that differ from the manifest's default). Files from before the portal kept the
Graphics API as `[Game] graphics_api`; it is adopted once under the same option id.

What is still not manifest-driven, on purpose: the HoYoverse audio-pack marker file names
(`Audio_English(US)_pkg_version`...) in `ichigo-downloads/src/voice.rs`, which are a property of the Sophon install
layout, and the Kuro-specific `KRSDKExternal.exe=d` Wine DLL override in `ichigo-launcher/src/env.rs`, which is
applied to every game today. Neither names a game.

### Voice-over packs

Which games offer voice-over packs, and in which languages (`en-us`, `ja-jp`, `ko-kr`, `zh-cn`...), is declared by
the manifest's `features.voice_packs` (`GameCatalogEntry::voice_packs`); the language names come from the portal's
`audio_languages` vocabulary. Installing a game with voice packs first shows a
dialog with one switch per language (English on by default; all off is allowed and installs no
voice pack, so the game downloads its own default on first start). The choice is stored in
`<game>/.ichigo-voice-packs` (`ichigo-downloads/src/voice.rs`) and used by every later install,
resume, update, pre-download and repair; installs without that file keep English.

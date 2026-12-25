//! Getting the portal: from the network, from the copy kept on disk, or both.
//!
//! `catalog.json` is the entry point; everything else is found through the URLs it holds. The
//! last good copy of every file is kept under `<data dir>/portal/`, so the launcher starts with
//! its games even offline, and a game whose file cannot be fetched or no longer validates keeps
//! showing its previous copy while the others update. Nothing here is specific to a game.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use ichigo_core::net_policy::Want;

use crate::catalog::{self, Snapshot};
use crate::http_cache::{self, FetchError, Kind, Source, Spec};
use crate::portal::{self, CatalogIndex};

/// Largest file the portal may serve (the biggest, a game's description, is a few kilobytes).
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
/// How long `catalog.json` (and any portal file the catalog gives no revision for) is trusted
/// without asking again. A portal that changes rarely is asked about once an hour at most.
const PORTAL_TTL: Duration = Duration::from_secs(3600);

/// The texts of the portal files, as fetched or read from the cache, before any parsing.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct RawPortal {
    pub index: String,
    pub tags: Option<String>,
    pub audio_languages: Option<String>,
    pub common_settings: Option<String>,
    /// `(id, text or the reason it could not be read)`, in the index's order.
    pub games: Vec<(String, Result<String, String>)>,
}

/// Parses `raw` into a registry snapshot. Only an unreadable `catalog.json` is an error; every
/// other problem leaves out the one thing it affects and is listed in `Snapshot::skipped`.
pub fn assemble(raw: &RawPortal) -> Result<Snapshot, String> {
    let index = portal::parse_index(&raw.index)?;
    let mut skipped = Vec::new();
    let tags = lenient("tags", &raw.tags, portal::parse_tags, &mut skipped);
    let audio = lenient(
        "audio languages",
        &raw.audio_languages,
        portal::parse_audio_languages,
        &mut skipped,
    );
    let common = lenient(
        "common settings",
        &raw.common_settings,
        portal::parse_common_settings,
        &mut skipped,
    );

    let mut manifests = Vec::new();
    for entry in &index.games {
        let Some((_, text)) = raw.games.iter().find(|(id, _)| *id == entry.id) else {
            skipped.push(format!("{}: not fetched", entry.id));
            continue;
        };
        let parsed = text
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|text| portal::parse_game(text, &entry.id));
        match parsed {
            Ok(mut manifest) => {
                // The catalog's order is the display order; a game.json that disagrees follows it.
                manifest.order = entry.order;
                manifests.push(manifest);
            }
            Err(error) => skipped.push(format!("{}: {error}", entry.id)),
        }
    }
    Ok(Snapshot::build(
        index.default_language,
        manifests,
        tags,
        audio,
        common,
        skipped,
    ))
}

/// A side file (vocabulary, common settings) that may be missing or invalid: the games still
/// load, only what depends on it is empty, and the reason is recorded.
fn lenient<T: Default>(
    what: &str,
    text: &Option<String>,
    parse: fn(&str) -> Result<T, String>,
    skipped: &mut Vec<String>,
) -> T {
    match text {
        None => {
            skipped.push(format!("{what}: not available"));
            T::default()
        }
        Some(text) => parse(text).unwrap_or_else(|error| {
            skipped.push(error);
            T::default()
        }),
    }
}

// ---------------------------------------------------------------------------------------------
// disk cache
// ---------------------------------------------------------------------------------------------

pub fn cache_dir() -> PathBuf {
    ichigo_core::settings::data_dir().join("portal")
}

fn read_cache(dir: &Path) -> Option<RawPortal> {
    let index = fs::read_to_string(dir.join("catalog.json")).ok()?;
    let parsed = portal::parse_index(&index).ok()?;
    let read = |name: &str| fs::read_to_string(dir.join(name)).ok();
    Some(RawPortal {
        games: parsed
            .games
            .iter()
            .map(|entry| {
                let text = fs::read_to_string(dir.join("games").join(format!("{}.json", entry.id)))
                    .map_err(|error| format!("no cached copy: {error}"));
                (entry.id.clone(), text)
            })
            .collect(),
        index,
        tags: read("tags.json"),
        audio_languages: read("audio_languages.json"),
        common_settings: read("common_settings.json"),
    })
}

/// A game of an earlier catalog that the current one no longer lists must not come back from the
/// cache: its file and the validators next to it are removed.
fn prune_retired(dir: &Path, index: &CatalogIndex) {
    let Ok(entries) = fs::read_dir(dir.join("games")) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let id = name
            .strip_suffix(".json.meta")
            .or_else(|| name.strip_suffix(".json"));
        if id.is_some_and(|id| !index.games.iter().any(|game| game.id == id)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// network
// ---------------------------------------------------------------------------------------------

/// Whether `url` may be fetched at all (see `http_cache`).
pub use crate::http_cache::is_https;

fn utf8(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes).map_err(|_| "not UTF-8 text".to_owned())
}

/// Brings the copy of `url` at `path` up to date, asking the web only when the catalog's revision
/// (or, without one, the time to live) says the copy may be out of date. `check` must accept a
/// body before it replaces the copy.
fn refresh_file(
    index: &CatalogIndex,
    url: &str,
    path: &Path,
    check: &dyn Fn(&str) -> Result<(), String>,
) -> Result<Source, FetchError> {
    let validate = |bytes: &[u8]| utf8(bytes).and_then(check);
    http_cache::fetch(&Spec {
        url,
        path,
        want: index
            .revision_of(url)
            .map_or(Want::Within(PORTAL_TTL), Want::Revision),
        kind: Kind::Text,
        max_bytes: MAX_BYTES,
        timeout: TIMEOUT,
        validate: Some(&validate),
    })
}

/// Updates the portal's files in `dir` and reads them back. Only `catalog.json` is asked about
/// when nothing changed; a file whose fetch fails or does not validate keeps its previous copy,
/// so one broken file never removes a game that used to work.
fn fetch_portal(dir: &Path) -> Result<RawPortal, String> {
    let index_url = ichigo_core::http::portal_catalog_url();
    let index_path = dir.join("catalog.json");
    let no_index = CatalogIndex::default();
    let source = refresh_file(&no_index, &index_url, &index_path, &|text| {
        portal::parse_index(text).map(|_| ())
    })
    .map_err(|error| format!("{index_url}: {error}"))?;
    // The network cannot be used (offline, or told to stop): the files on disk are all there is,
    // and asking for each of them would only repeat the failure.
    let offline = match &source {
        Source::Kept(reason) => {
            tracing::warn!("portal: {reason}; using the cached copy");
            true
        }
        _ => false,
    };
    let index_text = fs::read_to_string(&index_path)
        .map_err(|error| format!("{}: {error}", index_path.display()))?;
    let index = portal::parse_index(&index_text)?;
    set_index(Some(index.clone()));

    let update = |url: &str, path: &Path, check: &dyn Fn(&str) -> Result<(), String>| {
        if offline {
            return;
        }
        if let Err(error) = refresh_file(&index, url, path, check) {
            tracing::warn!("portal: {error}; keeping the previous copy");
        }
    };
    let side = |name: &str| fs::read_to_string(dir.join(name)).ok();
    for (url, name, check) in [
        (
            &index.tags_url,
            "tags.json",
            (|text: &str| portal::parse_tags(text).map(|_| ())) as fn(&str) -> Result<(), String>,
        ),
        (&index.audio_languages_url, "audio_languages.json", |text| {
            portal::parse_audio_languages(text).map(|_| ())
        }),
        (&index.common_settings_url, "common_settings.json", |text| {
            portal::parse_common_settings(text).map(|_| ())
        }),
    ] {
        if let Some(url) = url {
            update(url, &dir.join(name), &check);
        }
    }

    let mut games = Vec::new();
    for entry in &index.games {
        let path = dir.join("games").join(format!("{}.json", entry.id));
        update(&entry.manifest, &path, &|text| {
            portal::parse_game(text, &entry.id).map(|_| ())
        });
        let text = fs::read_to_string(&path).map_err(|error| {
            if offline {
                format!("no cached copy: {error}")
            } else {
                format!(
                    "{}: no copy could be fetched or read ({error})",
                    entry.manifest
                )
            }
        });
        games.push((entry.id.clone(), text));
    }
    prune_retired(dir, &index);
    Ok(RawPortal {
        tags: side("tags.json"),
        audio_languages: side("audio_languages.json"),
        common_settings: side("common_settings.json"),
        index: index_text,
        games,
    })
}

// ---------------------------------------------------------------------------------------------
// state shared with the interface
// ---------------------------------------------------------------------------------------------

/// Where the registry stands, for the interface's loading / empty / error states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Nothing loaded yet and a fetch is running.
    Loading,
    /// The registry holds the games of a snapshot (possibly an empty portal).
    Ready,
    /// There is no registry and the last attempt failed.
    Failed(String),
}

static STATUS: Mutex<Status> = Mutex::new(Status::Loading);

pub fn status() -> Status {
    STATUS.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn set_status(status: Status) {
    *STATUS.lock().unwrap_or_else(|p| p.into_inner()) = status;
}

// The catalog the launcher last read (from the network or from disk). Kept apart from the registry
// because a portal whose games did not change can still carry new images: their revisions must
// be known whether or not the registry was reinstalled. Short lock, never held across I/O.
static INDEX: Mutex<Option<CatalogIndex>> = Mutex::new(None);

fn set_index(index: Option<CatalogIndex>) {
    *INDEX.lock().unwrap_or_else(|p| p.into_inner()) = index;
}

/// The revision the catalog announces for the portal file at `url` (an image, say), if any. Used
/// by the media cache to skip the request for a picture that has not changed.
pub fn revision_of(url: &str) -> Option<String> {
    INDEX
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|index| index.revision_of(url).map(str::to_owned))
}

/// Start-up: sets the language of the texts and installs the cached portal, if there is one.
/// Cheap (a few small files); call it before the first window is built. Returns whether the
/// registry has games to show already.
pub fn init(language: &str) -> bool {
    catalog::set_language(language);
    let raw = read_cache(&cache_dir());
    set_index(
        raw.as_ref()
            .and_then(|raw| portal::parse_index(&raw.index).ok()),
    );
    let cached = raw.and_then(|raw| assemble(&raw).ok());
    match cached {
        Some(snapshot) => {
            log_skipped(&snapshot);
            catalog::install(snapshot);
            set_status(Status::Ready);
            true
        }
        None => {
            set_status(Status::Loading);
            false
        }
    }
}

fn log_skipped(snapshot: &Snapshot) {
    for line in &snapshot.skipped {
        tracing::warn!("portal: {line}");
    }
}

/// Result of a refresh, handed to the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// The registry now holds different games or data than before: redraw.
    pub changed: bool,
    /// Why the portal could not be reached or read (the registry keeps what it had).
    pub error: Option<String>,
}

/// Fetches the portal, caches it and installs it when it differs from the registry. Blocking:
/// run it on a thread (see [`refresh_in_background`]).
pub fn refresh() -> Outcome {
    let result = fetch_portal(&cache_dir()).and_then(|raw| assemble(&raw).map(|s| (raw, s)));
    match result {
        Ok((_, snapshot)) => {
            log_skipped(&snapshot);
            let changed = catalog::games().is_empty()
                || !catalog::same_content_as(&snapshot)
                || status() != Status::Ready;
            if changed {
                catalog::install(snapshot);
            }
            set_status(Status::Ready);
            Outcome {
                changed,
                error: None,
            }
        }
        Err(error) => {
            tracing::warn!("portal: {error}");
            // Having games from an earlier run, the registry stays as it is: a failed refresh is
            // not a reason to hide them.
            if catalog::games().is_empty() {
                set_status(Status::Failed(error.clone()));
            }
            Outcome {
                changed: false,
                error: Some(error),
            }
        }
    }
}

/// Runs [`refresh`] on its own thread and hands the outcome to `done` (on that thread).
pub fn refresh_in_background(done: impl FnOnce(Outcome) + Send + 'static) {
    if catalog::games().is_empty() {
        set_status(Status::Loading);
    }
    std::thread::spawn(move || done(refresh()));
}

/// Every URL of images the interface will want for the current registry (icons, posters and tag
/// icons), without duplicates: what the media cache prefetches.
pub fn image_urls() -> Vec<&'static str> {
    let mut urls: BTreeSet<&'static str> = BTreeSet::new();
    for game in catalog::games() {
        urls.insert(game.logo);
        urls.insert(game.poster);
        for tag in game.tags() {
            if let Some(icon) = tag.icon_url {
                urls.insert(icon);
            }
        }
    }
    urls.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn the_fixture_portal_assembles_without_problems() {
        let snapshot = assemble(&fixtures::raw()).unwrap();
        assert!(snapshot.skipped.is_empty(), "{:?}", snapshot.skipped);
    }

    #[test]
    fn a_broken_game_does_not_stop_the_others() {
        let mut raw = fixtures::raw();
        raw.games[0].1 = Ok("{ broken".into());
        raw.games[1].1 = Err("HTTP 404".into());
        let snapshot = assemble(&raw).unwrap();
        assert_eq!(snapshot.skipped.len(), 2, "{:?}", snapshot.skipped);
        let fresh = assemble(&fixtures::raw()).unwrap();
        assert!(!snapshot.same_content_as(&fresh));
    }

    #[test]
    fn missing_vocabulary_leaves_games_without_tags_only() {
        let mut raw = fixtures::raw();
        raw.tags = None;
        raw.audio_languages = Some("nope".into());
        let snapshot = assemble(&raw).unwrap();
        assert_eq!(snapshot.skipped.len(), 2);
        assert_eq!(snapshot.games().len(), 6);
    }

    #[test]
    fn an_unreadable_index_is_the_only_fatal_error() {
        let mut raw = fixtures::raw();
        raw.index = "[]".into();
        assert!(assemble(&raw).is_err());
    }

    #[test]
    fn a_game_missing_from_the_fetch_is_reported() {
        let mut raw = fixtures::raw();
        raw.games.pop();
        let snapshot = assemble(&raw).unwrap();
        assert_eq!(snapshot.games().len(), 5);
        assert_eq!(snapshot.skipped.len(), 1);
    }

    /// Writes `raw` the way `fetch_portal` leaves it on disk.
    fn write_raw(dir: &Path, raw: &RawPortal) {
        let write = |name: &str, text: &str| {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().expect("a file below the cache directory"))
                .expect("create");
            fs::write(path, text).expect("write");
        };
        write("catalog.json", &raw.index);
        for (name, text) in [
            ("tags.json", &raw.tags),
            ("audio_languages.json", &raw.audio_languages),
            ("common_settings.json", &raw.common_settings),
        ] {
            if let Some(text) = text {
                write(name, text);
            }
        }
        for (id, text) in &raw.games {
            if let Ok(text) = text {
                write(&format!("games/{id}.json"), text);
                write(&format!("games/{id}.json.meta"), "checked=1\n");
            }
        }
    }

    #[test]
    fn cache_round_trip_and_retired_games_are_removed() {
        let dir = std::env::temp_dir().join(format!("ichigo-portal-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut raw = fixtures::raw();
        write_raw(&dir, &raw);
        assert_eq!(read_cache(&dir).unwrap(), raw);
        // The portal retires its last game: its cached copy, and what is kept next to it, must
        // not come back.
        let retired = raw.games.pop().unwrap().0;
        let index = crate::portal::parse_index(&raw.index).unwrap();
        let mut index = index;
        index.games.retain(|game| game.id != retired);
        prune_retired(&dir, &index);
        assert!(!dir.join("games").join(format!("{retired}.json")).exists());
        assert!(!dir
            .join("games")
            .join(format!("{retired}.json.meta"))
            .exists());
        let kept = &raw.games[0].0;
        assert!(dir.join("games").join(format!("{kept}.json")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_catalogs_revisions_are_known_to_the_media_cache() {
        let mut index = CatalogIndex {
            base_url: Some("https://h/raw".into()),
            ..CatalogIndex::default()
        };
        index
            .revisions
            .insert("games/a/logo.avif".into(), "r1".into());
        set_index(Some(index));
        assert_eq!(
            revision_of("https://h/raw/games/a/logo.avif").as_deref(),
            Some("r1")
        );
        assert_eq!(revision_of("https://h/raw/games/a/poster.avif"), None);
        assert_eq!(revision_of("https://other/raw/games/a/logo.avif"), None);
        set_index(None);
        assert_eq!(revision_of("https://h/raw/games/a/logo.avif"), None);
    }
}

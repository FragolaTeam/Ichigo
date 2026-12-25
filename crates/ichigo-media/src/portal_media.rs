//! Images the game portal references by URL (library icons, store posters, tag icons).
//!
//! Each is downloaded once into `<data dir>/portal/media/` and served from there, so the
//! launcher does not ship a copy of what game-manifests already hosts, and works offline after
//! the first run. Whether a copy is still good is decided by `ichigo_games::http_cache`: the
//! catalog's revision of the picture when it names one (an unchanged picture costs no request at
//! all), otherwise a day since it was last confirmed with its `ETag`. A host that answered
//! `429` is left alone for as long as it asked, and a picture that failed is not asked for again
//! for a moment, however often a widget redraws.
//! No decoding here (see `images`), nothing GTK: the functions can run on any thread.

use std::path::PathBuf;
use std::time::Duration;

use ichigo_core::net_policy::Want;
use ichigo_games::http_cache::{self, FetchError, Kind, Spec};

/// A poster is a few hundred kilobytes; this only stops a runaway response.
const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// How long a picture the catalog gives no revision for is trusted without asking.
const UNVERSIONED_TTL: Duration = Duration::from_secs(24 * 3600);
const TIMEOUT: Duration = Duration::from_secs(30);

fn dir() -> PathBuf {
    ichigo_core::settings::data_dir()
        .join("portal")
        .join("media")
}

/// FNV-1a: a stable name for a URL (std's hashers promise no stability between releases).
fn fingerprint(url: &str) -> u64 {
    url.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Where the copy of `url` lives. The file name keeps the URL's own. An SVG is always stored as
/// `<name>-symbolic.svg`: the portal only publishes SVGs as monochrome icons (a tag's), and GTK
/// recolours an icon with the text colour only when its file name says it is symbolic. The
/// manifest's own names (`rpg.svg`) do not, so without this the icon kept its original colour.
pub fn path_for(url: &str) -> PathBuf {
    let mut base = url
        .rsplit('/')
        .next()
        .unwrap_or("image")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect::<String>();
    if let Some(stem) = base.strip_suffix(".svg") {
        if !stem.ends_with("-symbolic") {
            base = format!("{stem}-symbolic.svg");
        }
    }
    dir().join(format!("{:016x}-{base}", fingerprint(url)))
}

/// The copy of `url` on disk, if it has been downloaded.
pub fn cached(url: &str) -> Option<PathBuf> {
    Some(path_for(url)).filter(|path| path.is_file())
}

/// Result of [`fetch`].
pub struct Fetched {
    pub path: PathBuf,
    /// The file was downloaded or replaced just now.
    pub updated: bool,
}

/// Makes sure the copy of `url` is on disk and up to date; blocking. Falls back to the existing
/// copy when the network fails, so an offline start keeps its pictures.
pub fn fetch(url: &str) -> Result<Fetched, FetchError> {
    let path = path_for(url);
    let revision = ichigo_games::portal_source::revision_of(url);
    let source = http_cache::fetch(&Spec {
        url,
        path: &path,
        want: revision
            .as_deref()
            .map_or(Want::Within(UNVERSIONED_TTL), Want::Revision),
        kind: Kind::Image,
        max_bytes: MAX_BYTES,
        timeout: TIMEOUT,
        validate: None,
    })?;
    Ok(Fetched {
        path,
        updated: source.changed(),
    })
}

/// Brings every URL up to date and reports whether any file is new or changed. Failures are
/// logged and skipped: a missing picture never blocks the others. When the host asks to be left
/// alone the rest are not even tried.
pub fn prefetch(urls: &[&str]) -> bool {
    let mut changed = false;
    for url in urls {
        match fetch(url) {
            Ok(fetched) => changed |= fetched.updated,
            Err(error @ FetchError::RateLimited(_)) => {
                tracing::warn!("portal media: {error}; the remaining pictures wait");
                break;
            }
            Err(error) => tracing::warn!("portal media: {error}"),
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_name_is_stable_and_keeps_the_symbolic_suffix() {
        let url = "https://raw.githubusercontent.com/FragolaTeam/game-manifests/main/vocabulary/tag-icons/tag-rpg-symbolic.svg";
        assert_eq!(path_for(url), path_for(url));
        assert!(path_for(url)
            .to_string_lossy()
            .ends_with("-tag-rpg-symbolic.svg"));
        assert_ne!(path_for(url), path_for(&format!("{url}?x")));
    }

    #[test]
    fn an_svg_is_always_cached_under_a_symbolic_name_so_gtk_recolours_it() {
        let url = "https://raw.githubusercontent.com/FragolaTeam/game-manifests/main/vocabulary/tag-icons/rpg.svg";
        assert!(path_for(url)
            .to_string_lossy()
            .ends_with("-rpg-symbolic.svg"));
        assert!(!path_for(url)
            .to_string_lossy()
            .ends_with("-symbolic-symbolic.svg"));
        // Pictures other than SVG keep their name.
        assert!(path_for("https://h/games/a/logo.avif")
            .to_string_lossy()
            .ends_with("-logo.avif"));
    }

    #[test]
    fn a_hostile_url_cannot_leave_the_cache_directory() {
        let path = path_for("https://x/../../etc/passwd");
        assert_eq!(path.parent(), Some(dir().as_path()));
    }

    #[test]
    fn plain_http_is_refused_without_touching_the_network() {
        assert!(fetch("http://example.invalid/a.png").is_err());
    }
}

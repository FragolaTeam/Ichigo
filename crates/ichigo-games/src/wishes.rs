//! Finds the link of a game's in-game wish history.
//!
//! Genshin Impact, Honkai: Star Rail and Zenless Zone Zero show their history in an embedded web
//! page. The page is requested with a temporary `authkey`, and the browser keeps the request in
//! its cache: `<Game>_Data/webCaches/<version>/Cache/Cache_Data/data_2`. Wish trackers import
//! from that link, so reading it back from the cache is all that "export" has to do. This is
//! what an-anime-game-launcher, the-honkers-railway-launcher and sleepy-launcher do as well.
//!
//! The cache only holds the link after the player has opened the history in the game, and the
//! `authkey` expires after a while, so the callers have to explain both.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::catalog::GameCatalogEntry;

/// Why no link could be produced. The UI picks the explanation for each case.
#[derive(Debug)]
pub enum WishLinkError {
    /// The game has no history link to export.
    Unsupported,
    /// The game, or its `<Game>_Data` folder, is not in the installation folder.
    NotInstalled,
    /// The game has not created its web cache yet: it never opened a web page.
    NoCache,
    /// The web cache exists, but it holds no history link (the history was never opened).
    NoLink,
    /// A cache file exists but could not be read.
    Io(std::io::Error),
}

impl std::fmt::Display for WishLinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => f.write_str("the game has no wish history link"),
            Self::NotInstalled => f.write_str("the game is not installed in this folder"),
            Self::NoCache => f.write_str("the game has not created its web cache yet"),
            Self::NoLink => f.write_str("the web cache holds no wish history link"),
            Self::Io(error) => write!(f, "could not read the web cache: {error}"),
        }
    }
}

impl std::error::Error for WishLinkError {}

/// The wish-history link of `game`, read from the web cache below the installation folder
/// `root`. The newest link of the newest cache wins, because older ones have expired.
///
/// This reads files of several megabytes: call it off the UI thread.
pub fn find_wish_link(game: &GameCatalogEntry, root: &Path) -> Result<String, WishLinkError> {
    let support = game.wish_history().ok_or(WishLinkError::Unsupported)?;
    let data_dir = game
        .find_executable(root)
        .and_then(|exe| data_dir_of(&exe))
        .ok_or(WishLinkError::NotInstalled)?;

    let mut caches = cache_files(&data_dir.join("webCaches"));
    if caches.is_empty() {
        return Err(WishLinkError::NoCache);
    }
    // Newest first: a game update leaves the caches of older versions behind.
    caches.sort_by_key(|(_, modified)| std::cmp::Reverse(*modified));

    let mut read_any = false;
    let mut last_error = None;
    for (file, _) in caches {
        match std::fs::read(&file) {
            Ok(bytes) => {
                read_any = true;
                if let Some(link) = extract_link(&bytes, support.biz_prefix) {
                    return Ok(link);
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    match last_error {
        Some(error) if !read_any => Err(WishLinkError::Io(error)),
        _ => Err(WishLinkError::NoLink),
    }
}

/// The `<Executable>_Data` folder next to the game executable (`GenshinImpact_Data`...).
fn data_dir_of(exe: &Path) -> Option<PathBuf> {
    let wanted = format!("{}_Data", exe.file_stem()?.to_str()?);
    let parent = exe.parent()?;
    let direct = parent.join(&wanted);
    if direct.is_dir() {
        return Some(direct);
    }
    // Same folder with another capitalisation.
    std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(&wanted))
        })
}

/// Every `data_2` cache file below `web_caches`, with its modification time. Games keep one
/// per game version (`webCaches/<version>/Cache/Cache_Data/data_2`); old versions of the games
/// used a single `webCaches/Cache/Cache_Data/data_2`.
fn cache_files(web_caches: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut bases = vec![web_caches.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(web_caches) {
        bases.extend(
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir()),
        );
    }
    bases
        .into_iter()
        .filter_map(|base| {
            let file = base.join("Cache").join("Cache_Data").join("data_2");
            let modified = file.metadata().and_then(|meta| meta.modified()).ok()?;
            Some((file, modified))
        })
        .collect()
}

/// Longest link taken from the cache. Real ones have about a thousand characters.
const MAX_LINK_LEN: usize = 4096;
/// An `authkey` shorter than this is a truncated entry, not a usable key.
const MIN_AUTHKEY_LEN: usize = 16;

/// The last wish-history link of the game whose `game_biz` starts with `biz_prefix` in the raw
/// bytes of a browser cache file.
///
/// The cache is a binary file, but the links in it are plain ASCII and end at the first byte
/// that cannot be part of one. A link counts when it carries an `authkey` and the game's
/// `game_biz`, and mentions gacha (the history page `.../e2019…gacha-v3/index.html` or the API
/// `.../getGachaLog`). Matching on that, and not on the id of the event page, is what keeps it
/// working when HoYoverse renames the page. The history page is preferred over the API call.
/// The page link gets the `#/log` that makes it open the history list.
pub fn extract_link(data: &[u8], biz_prefix: &str) -> Option<String> {
    const SCHEME: &[u8] = b"https://";
    let biz = format!("game_biz={biz_prefix}_");
    let mut last_page = None;
    let mut last_api = None;

    let mut position = 0;
    while let Some(offset) = find(&data[position..], SCHEME) {
        let start = position + offset;
        let mut end = start
            + data[start..]
                .iter()
                .take(MAX_LINK_LEN)
                .take_while(|byte| is_link_byte(**byte))
                .count();
        // Two links stored one after the other, with nothing between them.
        if let Some(next) = find(&data[start + SCHEME.len()..end], SCHEME) {
            end = start + SCHEME.len() + next;
        }
        position = end.max(start + SCHEME.len());

        let Ok(link) = std::str::from_utf8(&data[start..end]) else {
            continue;
        };
        if !is_history_link(link, &biz) {
            continue;
        }
        if link.contains("index.html") {
            last_page = Some(link);
        } else {
            last_api = Some(link);
        }
    }

    last_page
        .map(|link| {
            let without_fragment = link.split('#').next().unwrap_or(link);
            format!("{without_fragment}#/log")
        })
        .or_else(|| last_api.map(str::to_owned))
}

fn is_history_link(link: &str, biz: &str) -> bool {
    link.contains(biz)
        && link.to_ascii_lowercase().contains("gacha")
        && authkey(link).is_some_and(|key| key.len() >= MIN_AUTHKEY_LEN)
}

/// The value of the `authkey` parameter of `link`.
fn authkey(link: &str) -> Option<&str> {
    let query = link.split('#').next()?.split_once('?')?.1;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("authkey="))
}

/// Printable ASCII that can be part of a link. Quotes, brackets and backslashes are left out:
/// they end a link that sits inside JSON or HTML.
fn is_link_byte(byte: u8) -> bool {
    byte.is_ascii_graphic() && !matches!(byte, b'"' | b'\'' | b'<' | b'>' | b'\\' | b'`')
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::by_id as catalog_by_id;

    fn by_id(id: &str) -> Option<&'static GameCatalogEntry> {
        crate::fixtures::install();
        catalog_by_id(id)
    }

    const KEY: &str = "authkey=Zm9vYmFyYmF6cXV4MTIzNDU2Nzg5MA%3D%3D";

    fn page(event: &str, biz: &str, stamp: u32) -> String {
        format!("https://gs.hoyoverse.com/x/{event}/index.html?t={stamp}&{KEY}&game_biz={biz}")
    }

    /// A cache file: binary noise around keys shaped like the browser's (`1/0/<url>`).
    fn cache<S: AsRef<str>>(entries: &[S]) -> Vec<u8> {
        let mut data = vec![0xf1, 0x00, 0x7f, 0x10];
        for entry in entries {
            data.extend_from_slice(b"\x00\x00\xffoise 1/0/");
            data.extend_from_slice(entry.as_ref().as_bytes());
            data.extend_from_slice(&[0, 0, 0xfe, 0x01]);
        }
        data
    }

    #[test]
    fn the_newest_link_wins_and_opens_the_history_list() {
        let old = page("e20190909gacha-v3", "hk4e_global", 1);
        let new = page("e20190909gacha-v3", "hk4e_global", 2);
        let link = extract_link(&cache(&[&old, &new]), "hk4e").unwrap();
        assert_eq!(link, format!("{new}#/log"));
    }

    #[test]
    fn it_does_not_depend_on_the_id_of_the_event_page() {
        let renamed = page("e20250101gacha-v9", "hkrpg_global", 5);
        assert!(extract_link(&cache(&[&renamed]), "hkrpg").is_some());
    }

    #[test]
    fn links_of_other_games_are_ignored() {
        let other = page("e20190909gacha-v3", "hkrpg_global", 1);
        assert_eq!(extract_link(&cache(&[&other]), "hk4e"), None);
        assert_eq!(extract_link(&cache(&[&other]), "nap"), None);
    }

    #[test]
    fn the_chinese_edition_is_found_too() {
        let cn = page("e20190909gacha-v3", "hk4e_cn", 1);
        assert!(extract_link(&cache(&[&cn]), "hk4e").is_some());
    }

    #[test]
    fn pages_without_authkey_or_with_a_truncated_one_are_ignored() {
        let none = "https://gs.hoyoverse.com/x/e1gacha/index.html?lang=en&game_biz=hk4e_global";
        let short = "https://gs.hoyoverse.com/x/e1gacha/index.html?authkey=a&game_biz=hk4e_global";
        assert_eq!(extract_link(&cache(&[none, short]), "hk4e"), None);
    }

    #[test]
    fn pages_that_are_not_about_gacha_are_ignored() {
        let other = format!("https://example.org/news/index.html?{KEY}&game_biz=hk4e_global");
        assert_eq!(extract_link(&cache(&[&other]), "hk4e"), None);
    }

    #[test]
    fn the_history_page_is_preferred_to_the_api_call() {
        let api = format!(
            "https://api.hoyoverse.com/gacha_info/api/getGachaLog?{KEY}&game_biz=hk4e_global&n=20"
        );
        let page = page("e20190909gacha-v3", "hk4e_global", 1);
        // The API call is the newest entry, and the page is still the one that is returned.
        let link = extract_link(&cache(&[&page, &api]), "hk4e").unwrap();
        assert_eq!(link, format!("{page}#/log"));
        // Without a page, the API link is returned as it is.
        assert_eq!(extract_link(&cache(&[&api]), "hk4e").unwrap(), api);
    }

    #[test]
    fn an_existing_fragment_is_replaced() {
        let with_fragment = format!("{}#/other", page("e20190909gacha-v3", "hk4e_global", 1));
        let link = extract_link(&cache(&[&with_fragment]), "hk4e").unwrap();
        assert!(link.ends_with("game_biz=hk4e_global#/log"), "{link}");
    }

    #[test]
    fn two_links_stored_back_to_back_are_told_apart() {
        let first = page("e20190909gacha-v3", "hk4e_global", 1);
        let second = page("e20190909gacha-v3", "hk4e_global", 2);
        let glued = format!("{first}{second}");
        let link = extract_link(&cache(&[&glued]), "hk4e").unwrap();
        assert_eq!(link, format!("{second}#/log"));
    }

    #[test]
    fn an_empty_or_noisy_cache_has_no_link() {
        assert_eq!(extract_link(&[], "hk4e"), None);
        assert_eq!(extract_link(&[0u8, 255, 12, 7].repeat(1000), "hk4e"), None);
    }

    #[test]
    fn the_link_is_read_from_the_newest_cache_below_the_game_folder() {
        let root = std::env::temp_dir().join(format!("ichigo-wish-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let game = by_id("genshin-impact").unwrap();

        // Nothing installed yet.
        std::fs::create_dir_all(&root).unwrap();
        assert!(matches!(
            find_wish_link(game, &root),
            Err(WishLinkError::NotInstalled)
        ));

        // Installed, but the game never opened a web page.
        std::fs::write(root.join("GenshinImpact.exe"), b"").unwrap();
        std::fs::create_dir_all(root.join("GenshinImpact_Data")).unwrap();
        assert!(matches!(
            find_wish_link(game, &root),
            Err(WishLinkError::NoCache)
        ));

        // A cache without the history.
        let cache_dir = root.join("GenshinImpact_Data/webCaches/2.46.0.0/Cache/Cache_Data");
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::write(cache_dir.join("data_2"), cache(&["https://example.org/"])).unwrap();
        assert!(matches!(
            find_wish_link(game, &root),
            Err(WishLinkError::NoLink)
        ));

        // The history was opened.
        let link = page("e20190909gacha-v3", "hk4e_global", 9);
        std::fs::write(cache_dir.join("data_2"), cache(&[&link])).unwrap();
        assert_eq!(find_wish_link(game, &root).unwrap(), format!("{link}#/log"));

        // Games that have no history link are refused.
        let wuwa = by_id("wuthering-waves").unwrap();
        assert!(matches!(
            find_wish_link(wuwa, &root),
            Err(WishLinkError::Unsupported)
        ));

        let _ = std::fs::remove_dir_all(&root);
    }
}
